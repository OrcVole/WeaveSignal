// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! A key's personal stream address (1.5): `tests/keyed/run-stack.sh` starts the stack (as for
//! `keyed_stack.rs`; `ONLY=address` runs only this); this starts the control plane and plays one
//! keyed show of a minute, with keys whose addresses a radio app would play:
//!
//! - before the window every address is refused (`not_on_now`), `HEAD` and `GET` alike, a wrong
//!   address is `not_recognised`, and none of it uses a device or a listen;
//! - in the window key A's address (a device limit of one) plays the keyed show and never the
//!   public tone; `HEAD` counts nothing; the same app reconnecting is the same device (one listen,
//!   one device), another app is refused `too_many_devices` and counts nothing;
//! - key B is revoked, key C paused, key D ends on its own: each open stream ends within
//!   [`ENDS_WITHIN_MS`], and the next connection is refused; C resumed plays again;
//! - key A's address is replaced: its open stream ends within [`REPLACED_WITHIN_MS`], the old
//!   address is `not_recognised`, the new one plays; the MP3 address carries MP3;
//! - after the show every stream has ended and every address is refused again;
//! - the show's own slate (a cart named in its rule) is what playout plays for the public in the
//!   window, told by the control plane (`keyed.status`'s `show_slate`);
//! - the public listener hears none of the keyed show.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STATION: &str = "5b1e7c2a-3d4f-4a6b-8c9d-0e1f2a3b4c5d";
const ADMIN: &str = "keyed-stack-test-keyed-stack-test";
const TOKEN_KEY: &str = "keyed-stack-token-key-keyed-stack-token-key";
/// The slate (fallback files), the public desk, and the keyed show's desk.
const TONES: [f32; 3] = [440.0, 660.0, 1000.0];
const KEYED: usize = 2;
/// Revoked, paused or ended: the stream ends within this (the revoked list is read every 2 s,
/// the stream looks every second).
const ENDS_WITHIN_MS: i64 = 5_000;
/// The address replaced: the stream re-reads its key every 15 s.
const REPLACED_WITHIN_MS: i64 = 18_000;
const VLC: &str = "VLC/3.0.20 LibVLC/3.0.20";
const APP_TWO: &str = "Lavf/61.7.100";

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set: run tests/keyed/run-stack.sh"))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn agent(timeout: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(timeout)
        .http_status_as_error(false)
        .build()
        .into()
}

struct Api {
    base: String,
    agent: ureq::Agent,
}

impl Api {
    fn send(&self, method: &str, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        let url = format!("{}{path}", self.base);
        let auth = format!("Bearer {ADMIN}");
        let r = match method {
            "GET" => self.agent.get(&url).header("Authorization", &auth).call(),
            "PUT" => self
                .agent
                .put(&url)
                .header("Authorization", &auth)
                .send_json(body),
            "DELETE" => self
                .agent
                .delete(&url)
                .header("Authorization", &auth)
                .call(),
            _ => self
                .agent
                .post(&url)
                .header("Authorization", &auth)
                .send_json(body),
        };
        let Ok(mut r) = r else {
            return (0, serde_json::Value::Null);
        };
        let code = r.status().as_u16();
        (code, r.body_mut().read_json().unwrap_or_default())
    }
}

/// One address tried once: its status, its `code` when refused, its content type.
fn try_address(url: &str, method: &str, ua: &str) -> (u16, String, String) {
    let a = agent(Some(Duration::from_secs(5)));
    let r = if method == "HEAD" {
        a.head(url).header("User-Agent", ua).call()
    } else {
        a.get(url).header("User-Agent", ua).call()
    };
    let Ok(mut r) = r else {
        return (0, String::new(), String::new());
    };
    let status = r.status().as_u16();
    let ty = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let code = if status == 200 {
        String::new()
    } else {
        r.body_mut()
            .read_json::<serde_json::Value>()
            .ok()
            .and_then(|v| v["code"].as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    (status, code, ty)
}

#[derive(Clone, Copy, Debug)]
struct Heard {
    rms: f32,
    share: [f32; 3],
}

fn share(s: &[f32], channels: usize, f: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * f / 48_000.0;
    let (mut s1, mut s2, mut energy, mut n) = (0f32, 0f32, 0f32, 0usize);
    for frame in s.chunks(channels) {
        let x = frame[0];
        energy += x * x;
        n += 1;
        let s0 = x + 2.0 * w.cos() * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2;
    if energy > 0.0 {
        (2.0 * power / (n.max(1) as f32 * energy)).min(1.0)
    } else {
        0.0
    }
}

/// A listener on one stream: what it heard, when its stream ended (0 while it runs), and the
/// status it was first answered with.
#[derive(Clone)]
struct Ear {
    heard: Arc<Mutex<Vec<Heard>>>,
    ended_at: Arc<AtomicI64>,
    status: Arc<AtomicI64>,
}

impl Ear {
    fn ended(&self) -> Option<i64> {
        match self.ended_at.load(Ordering::SeqCst) {
            0 => None,
            t => Some(t),
        }
    }
    fn keyed_seconds(&self) -> f64 {
        self.heard
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.rms > 0.003 && p.share[KEYED] > 0.5)
            .count() as f64
            * 0.02
    }
    fn keyed_packets(&self) -> usize {
        self.heard
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.rms > 0.003 && p.share[KEYED] > 0.1)
            .count()
    }
    fn packets(&self) -> usize {
        self.heard.lock().unwrap().len()
    }
}

/// Follow `url` as `ua` from `at`: try until it answers 200 (or `deadline`), then decode every
/// Ogg Opus packet until the stream ends or `stop`.
fn ear(url: String, ua: &'static str, at: i64, deadline: i64, stop: Arc<AtomicBool>) -> Ear {
    let e = Ear {
        heard: Arc::new(Mutex::new(Vec::new())),
        ended_at: Arc::new(AtomicI64::new(0)),
        status: Arc::new(AtomicI64::new(0)),
    };
    let me = e.clone();
    std::thread::spawn(move || {
        sleep_until(at);
        let a = agent(None);
        let res = loop {
            match a.get(&url).header("User-Agent", ua).call() {
                Ok(r) if r.status() == 200 => break r,
                Ok(r) if now_ms() > deadline || stop.load(Ordering::SeqCst) => {
                    me.status
                        .store(i64::from(r.status().as_u16()), Ordering::SeqCst);
                    return;
                }
                _ if now_ms() > deadline || stop.load(Ordering::SeqCst) => return,
                _ => std::thread::sleep(Duration::from_millis(300)),
            }
        };
        me.status.store(200, Ordering::SeqCst);
        let mut body = res.into_body().into_reader();
        let mut decoder: Option<opus_decoder::OpusDecoder> = None;
        let mut channels = 2usize;
        let mut pcm = vec![0f32; 5760 * 2];
        let mut carry: Vec<u8> = Vec::new();
        let end = |me: &Ear| me.ended_at.store(now_ms(), Ordering::SeqCst);
        loop {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let mut head = [0u8; 27];
            if body.read_exact(&mut head).is_err() {
                return end(&me);
            }
            assert_eq!(&head[..4], b"OggS", "the stream is Ogg");
            let mut table = vec![0u8; usize::from(head[26])];
            if body.read_exact(&mut table).is_err() {
                return end(&me);
            }
            let mut data = vec![0u8; table.iter().map(|&l| usize::from(l)).sum()];
            if body.read_exact(&mut data).is_err() {
                return end(&me);
            }
            let mut off = 0;
            for &lace in &table {
                carry.extend_from_slice(&data[off..off + usize::from(lace)]);
                off += usize::from(lace);
                if lace == 255 {
                    continue;
                }
                let packet = std::mem::take(&mut carry);
                if packet.starts_with(b"OpusHead") {
                    channels = usize::from(packet[9]);
                    decoder = Some(opus_decoder::OpusDecoder::new(48_000, channels).unwrap());
                    continue;
                }
                if packet.starts_with(b"OpusTags") {
                    continue;
                }
                let Some(d) = decoder.as_mut() else { continue };
                let n = d.decode_float(&packet, &mut pcm, false).unwrap_or(0);
                let s = &pcm[..n * channels];
                let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt();
                let mut sh = [0f32; 3];
                for (i, f) in TONES.iter().enumerate() {
                    sh[i] = share(s, channels, *f);
                }
                me.heard.lock().unwrap().push(Heard { rms, share: sh });
            }
        }
    });
    e
}

fn wait<T>(what: &str, secs: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn sleep_until(ms: i64) {
    let d = ms - now_ms();
    if d > 0 {
        std::thread::sleep(Duration::from_millis(d as u64));
    }
}

/// One line from playout's socket.
fn playout_say(sock: &std::path::Path, command: &str) -> String {
    use std::io::Write;
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(sock) else {
        return "no socket".into();
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.write_all(format!("{command}\nquit\n").as_bytes());
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out.lines().next().unwrap_or("").trim().to_owned()
}

async fn counts(pool: &sqlx::PgPool, key: uuid::Uuid) -> (i32, i64) {
    let (listens,): (i32,) = sqlx::query_as("SELECT listens_used FROM listener_key WHERE id = $1")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap();
    let (devices,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM listener_key_device WHERE key_id = $1")
            .bind(key)
            .fetch_one(pool)
            .await
            .unwrap();
    (listens, devices)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs the stack: tests/keyed/run-stack.sh"]
async fn a_personal_stream_address_plays_its_keyed_show_only_while_its_key_works() {
    if std::env::var("WEAVESIGNAL_KEYED_STACK").is_err() {
        eprintln!("skipped: run tests/keyed/run-stack.sh");
        return;
    }
    let run = std::path::PathBuf::from(env("WEAVESIGNAL_KEYED_RUN"));
    let port = env("WEAVESIGNAL_KEYED_CONTROL_PORT");
    let listeners_port = env("WEAVESIGNAL_KEYED_LISTENERS_PORT");
    let db_url = env("WEAVESIGNAL_TEST_DATABASE_URL");
    let config = run.join("control-address.toml");
    std::fs::write(
        &config,
        format!(
            "[station]\nid = \"{STATION}\"\nname = \"Kettle FM\"\n\n[ports]\ncontrol = {port}\nlisteners = {listeners_port}\n\n\
             [playout]\nsocket = \"{sock}\"\nlisteners_socket = \"{lsock}\"\nlibrary_dir = \"{lib}\"\npoll_ms = 100\n\n\
             [studio]\nlistener_delay_ms = 0\n\n\
             [keys]\nwindow_lead_s = 2\nwindow_tail_s = 3\nhls_lag_s = 120\n\n\
             [publishing]\npublic_url = \"http://127.0.0.1:{port}\"\ncards_dir = \"{cards}\"\n\n[join]\nstream_url = \"http://127.0.0.1:{listeners_port}/programme.opus\"\n\
             mp3 = [ {{ enabled = true, mount = \"programme.mp3\", kbps = 128 }} ]\n\n\
             [log]\nformat = \"json\"\n",
            sock = run.join("sock/playout.sock").display(),
            lsock = run.join("sock/listeners.sock").display(),
            lib = run.join("library").display(),
            cards = run.join("cards").display(),
        ),
    )
    .unwrap();
    let log = std::fs::File::create(run.join("control-address.log")).unwrap();
    let _control = Kill(
        Command::new(env("WEAVESIGNAL_CONTROL_BIN"))
            .args(["--config", config.to_str().unwrap(), "serve"])
            .env("WEAVESIGNAL_DATABASE_URL", &db_url)
            .env("WEAVESIGNAL_CONTROL_ADMIN_TOKEN", ADMIN)
            .env("WEAVESIGNAL_CONTROL_TOKEN_KEY", TOKEN_KEY)
            .env(
                "RUST_LOG",
                "info,weavesignal_control::keyed=debug,weavesignal_control::access_address=debug",
            )
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap(),
    );
    let api = Api {
        base: format!("http://127.0.0.1:{port}"),
        agent: agent(Some(Duration::from_secs(30))),
    };
    wait("the control plane", 90, || {
        (api.send("GET", "/api/v1/playout", serde_json::Value::Null)
            .0
            == 200)
            .then_some(())
    });
    let clock = "11111111-2222-4333-8444-555555555555";
    let (code, body) = api.send(
        "PUT",
        &format!("/api/v1/schedule/clocks/{clock}"),
        serde_json::json!({"name": "Tones", "slots": [{"category": "a"}]}),
    );
    assert_eq!(code, 200, "{body}");
    let (code, body) = api.send(
        "PUT",
        "/api/v1/playout/settings",
        serde_json::json!({"time_zone": "UTC", "artist_separation_min": 0, "title_separation_min": 0,
                           "album_separation_min": 0, "mode": "live", "default_clock": clock}),
    );
    assert_eq!(code, 200, "{body}");
    let public_url = format!("http://127.0.0.1:{listeners_port}/programme.opus");
    wait("the public mount", 120, || {
        ureq::get(&public_url)
            .config()
            .timeout_global(Some(Duration::from_secs(2)))
            .build()
            .call()
            .ok()
            .map(|_| ())
    });

    // One keyed show of a minute.
    let t0 = (now_ms() / 1000 + 50) * 1000;
    let end = t0 + 60_000;
    let slug = "address-show";
    let (code, body) = api.send(
        "PUT",
        &format!("/api/v1/shows/{slug}"),
        serde_json::json!({"name": "The Members' Hour", "colour_slot": 4}),
    );
    assert!(code == 200 || code == 201, "{code} {body}");
    let (code, body) = api.send(
        "PUT",
        &format!("/api/v1/shows/{slug}/access"),
        serde_json::json!({"rule": "key", "slate": "fallback"}),
    );
    assert_eq!(code, 200, "{body}");
    let pool = sqlx::PgPool::connect(&db_url).await.unwrap();
    let station = uuid::Uuid::parse_str(STATION).unwrap();
    let (show_id,): (uuid::Uuid,) =
        sqlx::query_as("SELECT id FROM show WHERE station_id = $1 AND slug = $2")
            .bind(station)
            .bind(slug)
            .fetch_one(&pool)
            .await
            .unwrap();
    let series = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO series (id, station_id, show_id, number) VALUES ($1, $2, $3, 1)")
        .bind(series)
        .bind(station)
        .bind(show_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO episode (id, station_id, series_id, number, air_at, minutes)
         VALUES ($1, $2, $3, 1, to_timestamp($4::float8 / 1000), 1)",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(station)
    .bind(series)
    .bind(t0 as f64)
    .execute(&pool)
    .await
    .unwrap();

    // The show's own slate (1.5): a cart in the show's bank whose recording is in playout's
    // library, named in the show's rule; the control plane tells playout, and playout says so.
    let slate_file = format!("{}.flac", uuid::Uuid::new_v4());
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=3100:duration=10:sample_rate=48000",
            "-ac",
            "2",
        ])
        .arg(run.join("library").join(&slate_file))
        .status()
        .unwrap();
    assert!(made.success(), "ffmpeg made no slate recording");
    let (bank,): (uuid::Uuid,) = sqlx::query_as(
        "INSERT INTO cart_bank (id, station_id, number, name, colour_slot, show_id)
         VALUES (gen_random_uuid(), $1, 1, 'Members', 1, $2) RETURNING id",
    )
    .bind(station)
    .bind(show_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let slate_cart = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO cart (id, station_id, bank, slot, label, mode, file, gain_db, bank_id)
         VALUES ($1, $2, 1, 1, 'Members only', 'one_shot', $3, -3.5, $4)",
    )
    .bind(slate_cart)
    .bind(station)
    .bind(&slate_file)
    .bind(bank)
    .execute(&pool)
    .await
    .unwrap();
    let (code, body) = api.send(
        "PUT",
        &format!("/api/v1/shows/{slug}/access"),
        serde_json::json!({"rule": "key", "slate": "announcement", "slate_cart": slate_cart}),
    );
    assert_eq!(code, 200, "{body}");

    // The keys (people from the Tartan National Names list), each with its address.
    let make = |label: &str, extra: serde_json::Value| -> (uuid::Uuid, String, Option<String>) {
        let mut spec = serde_json::json!({"label": label, "shows": [slug], "media": "sound"});
        for (k, v) in extra.as_object().unwrap() {
            spec[k] = v.clone();
        }
        let (code, made) = api.send("POST", "/api/v1/listener-keys", spec);
        assert_eq!(code, 201, "{made}");
        let id = uuid::Uuid::parse_str(made["key"]["id"].as_str().unwrap()).unwrap();
        assert_eq!(made["key"]["has_address"], false, "{made}");
        let (code, addr) = api.send(
            "POST",
            &format!("/api/v1/listener-keys/{id}/address"),
            serde_json::Value::Null,
        );
        assert_eq!(code, 200, "{addr}");
        let opus = addr["opus"].as_str().unwrap().to_owned();
        assert!(
            opus.starts_with(&format!("{}/members/", api.base)),
            "{opus}"
        );
        assert!(opus.ends_with(".opus"), "{opus}");
        (id, opus, addr["mp3"].as_str().map(str::to_owned))
    };
    let (a_id, a_url, _) = make("Isla Fraser", serde_json::json!({"max_devices": 1}));
    let (b_id, b_url, b_mp3) = make("Hamish Wallace", serde_json::json!({}));
    let (c_id, c_url, _) = make("Morag Fraser", serde_json::json!({}));
    let d_until = t0 + 40_000;
    let (_d_id, d_url, _) = make(
        "Shona Campbell",
        serde_json::json!({"valid_until_ms": d_until}),
    );
    let (code, k) = api.send(
        "GET",
        &format!("/api/v1/listener-keys/{a_id}"),
        serde_json::Value::Null,
    );
    assert_eq!(code, 200, "{k}");
    let has = k
        .get("has_address")
        .or_else(|| k["key"].get("has_address"))
        .cloned();
    let mut failures: Vec<String> = Vec::new();
    let mut fail = |what: String| {
        eprintln!("FAIL  {what}");
        failures.push(what);
    };
    if has != Some(serde_json::json!(true)) {
        fail(format!("the key says it has an address: {k}"));
    }
    // Showing it again gives the same address.
    let (code, again) = api.send(
        "POST",
        &format!("/api/v1/listener-keys/{a_id}/address/show"),
        serde_json::Value::Null,
    );
    if code != 200 || again["opus"].as_str() != Some(a_url.as_str()) {
        fail(format!("shown again: {code} {again}"));
    }

    // ---- Before the window: refused, counting nothing ----
    let wrong = format!(
        "{}/members/{}.opus",
        api.base, "0123456789abcdef0123456789abcdef"
    );
    for (what, url, method, want) in [
        (
            "A before the window (GET)",
            a_url.as_str(),
            "GET",
            "not_on_now",
        ),
        ("A before the window (HEAD)", a_url.as_str(), "HEAD", ""),
        ("B before the window", b_url.as_str(), "GET", "not_on_now"),
        ("a wrong address", wrong.as_str(), "GET", "not_recognised"),
        (
            "a key's text in the address's place",
            &format!("{}/members/KETM-7QMP-2D4X.opus", api.base),
            "GET",
            "not_recognised",
        ),
    ] {
        for _ in 0..3 {
            let (status, code, _) = try_address(url, method, VLC);
            // HEAD has no body: its code is not read.
            if status != 403 || (method == "GET" && code != want) {
                fail(format!("{what}: {status} {code}, wanted 403 {want}"));
                break;
            }
        }
    }
    for (name, id) in [("A", a_id), ("B", b_id)] {
        let c = counts(&pool, id).await;
        if c != (0, 0) {
            fail(format!(
                "{name}'s refused tries counted: listens {}, devices {}",
                c.0, c.1
            ));
        }
    }

    // ---- The window ----
    let stop = Arc::new(AtomicBool::new(false));
    let public = ear(public_url.clone(), "public", t0 - 10_000, t0, stop.clone());
    let until = end + 30_000;
    let stop_a = Arc::new(AtomicBool::new(false));
    let a1 = ear(a_url.clone(), VLC, t0 - 3_000, until, stop_a.clone());
    // B and C connect a second or so before they are revoked and paused, so that the stream's
    // own re-read of the key (every 15 s from its start) is far off: their streams must end on
    // the revoked list, within ENDS_WITHIN_MS, not at that re-read.
    let b1 = ear(b_url.clone(), VLC, t0 + 23_500, until, stop.clone());
    let c1 = ear(c_url.clone(), VLC, t0 + 23_500, until, stop.clone());
    let d1 = ear(d_url.clone(), VLC, t0 - 3_000, until, stop.clone());
    let _ = std::fs::remove_file(run.join("desk-keyed"));
    sleep_until(t0);
    std::fs::write(run.join("desk-keyed"), "").unwrap();

    // HEAD counts nothing; another app on A (one device) is refused and counts nothing.
    sleep_until(t0 + 5_000);
    let before = counts(&pool, a_id).await;
    if before != (1, 1) {
        fail(format!(
            "A's first connection: listens {}, devices {} (wanted 1, 1)",
            before.0, before.1
        ));
    }
    let (status, _, ty) = try_address(&a_url, "HEAD", VLC);
    if status != 200 || ty != "audio/ogg" {
        fail(format!("HEAD in the window: {status} {ty}"));
    }
    let (status, code, _) = try_address(&a_url, "GET", APP_TWO);
    if status != 403 || code != "too_many_devices" {
        fail(format!(
            "another app on A: {status} {code}, wanted 403 too_many_devices"
        ));
    }
    let after = counts(&pool, a_id).await;
    if after != before {
        fail(format!(
            "HEAD and a refused app counted: {before:?} to {after:?}"
        ));
    }

    // Playout plays the show's own slate, as the control plane told it (asked until 9.5 s in).
    let want = format!("cart {slate_file} -3.5");
    let mut status = String::new();
    let mut played = false;
    while !played && now_ms() < t0 + 9_500 {
        status = playout_say(&run.join("sock/playout.sock"), "keyed.status");
        played = serde_json::from_str::<serde_json::Value>(&status)
            .is_ok_and(|v| v["show_slate"] == want.as_str() && v["slate"] == "show");
        if !played {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    if played {
        eprintln!("ok    playout plays the show's own slate ({want})");
    } else {
        fail(format!(
            "playout's keyed.status in the window: {status} (wanted show_slate {want}, slate show)"
        ));
    }

    // The same app reconnecting is the same device, on the same listen.
    sleep_until(t0 + 10_000);
    stop_a.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(1500));
    let a2 = ear(a_url.clone(), VLC, now_ms(), until, stop.clone());
    let reconnected = wait("A again", 10, || match a2.status.load(Ordering::SeqCst) {
        0 => None,
        s => Some(s),
    });
    if reconnected != 200 {
        fail(format!("the same app reconnecting to A: {reconnected}"));
    }
    let c = counts(&pool, a_id).await;
    if c != (1, 1) {
        fail(format!(
            "A after reconnecting: listens {}, devices {} (wanted 1, 1)",
            c.0, c.1
        ));
    }

    // MP3.
    sleep_until(t0 + 15_000);
    match &b_mp3 {
        None => fail("B has no MP3 address with the station's MP3 on".into()),
        Some(u) => {
            let r = agent(Some(Duration::from_secs(4)))
                .get(u)
                .header("User-Agent", VLC)
                .call();
            match r {
                Ok(r) if r.status() == 200 => {
                    let ty = r
                        .headers()
                        .get("content-type")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    let mut got = Vec::new();
                    let _ = r
                        .into_body()
                        .into_reader()
                        .take(64 * 1024)
                        .read_to_end(&mut got);
                    if ty != "audio/mpeg" || got.len() < 8 * 1024 {
                        fail(format!("B's MP3 address: {ty}, {} bytes", got.len()));
                    }
                }
                Ok(r) => fail(format!("B's MP3 address: {}", r.status())),
                Err(e) => fail(format!("B's MP3 address: {e}")),
            }
        }
    }

    // B revoked, C paused: their streams end, and the next connection is refused.
    sleep_until(t0 + 25_000);
    for (name, e) in [("B", &b1), ("C", &c1)] {
        let s = wait(&format!("{name} connected"), 10, || {
            match e.status.load(Ordering::SeqCst) {
                0 => None,
                s => Some(s),
            }
        });
        if s != 200 {
            fail(format!("{name} before its revoke or pause: {s}"));
        }
    }
    let revoked_at = now_ms();
    let (code, body) = api.send(
        "POST",
        &format!("/api/v1/listener-keys/{b_id}/revoke"),
        serde_json::json!({"reason": "a test"}),
    );
    assert_eq!(code, 200, "{body}");
    let paused_at = now_ms();
    let (code, body) = api.send(
        "POST",
        &format!("/api/v1/listener-keys/{c_id}/pause"),
        serde_json::json!({"reason": "a test"}),
    );
    assert_eq!(code, 200, "{body}");
    sleep_until(t0 + 33_000);
    for (name, e, at) in [
        ("B (revoked)", &b1, revoked_at),
        ("C (paused)", &c1, paused_at),
    ] {
        match e.ended() {
            Some(t) if t - at <= ENDS_WITHIN_MS => {
                eprintln!("ok    {name}'s stream ended {} ms after", t - at)
            }
            Some(t) => fail(format!("{name}'s stream ended {} ms after", t - at)),
            None => fail(format!("{name}'s stream was still playing 8 s after")),
        }
    }
    for (name, url, want) in [("B", &b_url, "revoked"), ("C", &c_url, "paused")] {
        let (status, code, _) = try_address(url, "GET", VLC);
        if status != 403 || code != want {
            fail(format!("{name} after: {status} {code}, wanted 403 {want}"));
        }
    }
    let (code, body) = api.send(
        "POST",
        &format!("/api/v1/listener-keys/{c_id}/resume"),
        serde_json::json!({"reason": "a test"}),
    );
    assert_eq!(code, 200, "{body}");
    let c2 = ear(c_url.clone(), VLC, now_ms(), until, stop.clone());

    // D ends on its own at t0 + 40 s.
    sleep_until(d_until + ENDS_WITHIN_MS + 1_000);
    match d1.ended() {
        Some(t) if t - d_until <= ENDS_WITHIN_MS && t >= d_until - 1_000 => {
            eprintln!("ok    D's stream ended {} ms after its key", t - d_until)
        }
        Some(t) => fail(format!(
            "D's stream ended {} ms after its key's end",
            t - d_until
        )),
        None => fail("D's stream outlived its key".into()),
    }
    let (status, code, _) = try_address(&d_url, "GET", VLC);
    if status != 403 || code != "ended" {
        fail(format!(
            "D after its end: {status} {code}, wanted 403 ended"
        ));
    }

    // A's address replaced: the old one stops, the new one plays.
    sleep_until(t0 + 47_000);
    let replaced_at = now_ms();
    let (code, fresh) = api.send(
        "POST",
        &format!("/api/v1/listener-keys/{a_id}/address"),
        serde_json::Value::Null,
    );
    assert_eq!(code, 200, "{fresh}");
    let a_new = fresh["opus"].as_str().unwrap().to_owned();
    if a_new == a_url {
        fail("a new address is the old one".into());
    }
    let (status, code, _) = try_address(&a_url, "GET", VLC);
    if status != 403 || code != "not_recognised" {
        fail(format!(
            "A's old address: {status} {code}, wanted 403 not_recognised"
        ));
    }
    wait(
        "A's old stream to end",
        (REPLACED_WITHIN_MS / 1000 + 5) as u64,
        || a2.ended(),
    );
    let t = a2.ended().unwrap();
    if t - replaced_at > REPLACED_WITHIN_MS {
        fail(format!(
            "A's old stream ended {} ms after the new address",
            t - replaced_at
        ));
    } else {
        eprintln!(
            "ok    A's old stream ended {} ms after the new address",
            t - replaced_at
        );
    }
    let a3 = ear(a_new.clone(), VLC, now_ms(), until, stop.clone());

    // The show ends; the desk goes public. Every stream ends by the end of serving.
    sleep_until(end);
    let _ = std::fs::remove_file(run.join("desk-keyed"));
    sleep_until(end + 3_000 + 13_500 + 1_000 + 3_000);
    for (name, e) in [("A (new address)", &a3), ("C (resumed)", &c2)] {
        if e.status.load(Ordering::SeqCst) != 200 {
            fail(format!("{name} never played"));
        } else if e.ended().is_none() {
            fail(format!("{name}'s stream outlived its show"));
        }
    }
    for (name, url) in [("A", &a_new), ("C", &c_url)] {
        let (status, code, _) = try_address(url, "GET", VLC);
        if status != 403 || code != "not_on_now" {
            fail(format!(
                "{name} after the show: {status} {code}, wanted 403 not_on_now"
            ));
        }
    }
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(500));

    // What each heard.
    let mut report = serde_json::json!({"t0_ms": t0});
    for (name, e) in [
        ("a1", &a1),
        ("a2", &a2),
        ("a3", &a3),
        ("b1", &b1),
        ("c1", &c1),
        ("c2", &c2),
        ("d1", &d1),
        ("public", &public),
    ] {
        report[name] = serde_json::json!({
            "status": e.status.load(Ordering::SeqCst), "packets": e.packets(),
            "keyed_s": e.keyed_seconds(), "ended_s_after_t0": e.ended().map(|t| (t - t0) as f64 / 1000.0),
        });
    }
    // Not a1: it is stopped 10 s into the show, before the show reaches the keyed mount (about
    // 13 s behind playout); a2, the same app reconnecting, hears it. Not b1: it plays only a
    // second or two before B is revoked.
    for (name, e) in [("a2", &a2), ("d1", &d1)] {
        if e.keyed_seconds() < 3.0 {
            fail(format!(
                "{name} heard only {:.1} s of the keyed show",
                e.keyed_seconds()
            ));
        }
    }
    if public.packets() < 1_000 {
        fail(format!(
            "the public listener heard {} packets",
            public.packets()
        ));
    }
    if public.keyed_packets() > 0 {
        fail(format!(
            "the public listener heard the keyed show: {} packets",
            public.keyed_packets()
        ));
    }
    std::fs::write(
        run.join("report-address.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    eprintln!("{report:#}");
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
