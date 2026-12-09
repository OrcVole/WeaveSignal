// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Keyed sound through an edge's relay (1.5): `tests/keyed/run-stack.sh` starts the stack (as for
//! `keyed_stack.rs`; `ONLY=relay` runs only this, with `EDGE_IMAGE` and `RELAY_IMAGE`); this starts
//! the control plane, a relay (the relay image) that carries the keyed mount with a machine key's
//! stream address, and an edge (the edge image) in front of it that checks each listener's token,
//! then plays two keyed shows of a minute back to back, each with its own tone:
//!
//! - A (1000 Hz) from `t0`, B (1300 Hz) from `t0 + 60 s`: their windows touch, and the relay's one
//!   keyed mount carries A, then B;
//! - A's holder listens through the edge, and after A tries again every second with A's token,
//!   which lasts longer than A for the show's HLS: it must never hear B (the token's `l`, and the
//!   station holding B back from the relay until every edge has stopped passing A's tokens);
//! - B's holder, trying from before B's start, hears B through the edge and never the end of A
//!   (B's token's `f`); a third key for B is revoked while it
//!   listens: its stream through the edge ends within [`REVOKED_WITHIN_MS`];
//! - a token for A on B's path, a garbled one, and none are refused (403), and the edge's answer
//!   is never cacheable;
//! - a relay told to carry keyed mounts on any address but loopback refuses to start.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STATION: &str = "5b1e7c2a-3d4f-4a6b-8c9d-0e1f2a3b4c5d";
const ADMIN: &str = "keyed-stack-test-keyed-stack-test";
const TOKEN_KEY: &str = "keyed-stack-token-key-keyed-stack-token-key";
/// The slate (fallback files), the public desk, A's desk and B's.
const TONES: [f32; 4] = [440.0, 660.0, 1000.0, 1300.0];
const A: usize = 2;
const B: usize = 3;
/// A revoked key's stream through the edge ends within this: the edge reads the revoked list
/// every 2 s here (`EDGE_KEYED_REVOKED_EVERY`), and the station's own list is 2 s fresh.
const REVOKED_WITHIN_MS: i64 = 6_000;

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

/// A container, removed (its log kept) when the test ends.
struct Container {
    name: String,
    log: std::path::PathBuf,
}
impl Drop for Container {
    fn drop(&mut self) {
        if let Ok(out) = Command::new("podman").args(["logs", &self.name]).output() {
            let mut all = out.stdout;
            all.extend_from_slice(&out.stderr);
            let _ = std::fs::write(&self.log, all);
        }
        let _ = Command::new("podman")
            .args(["rm", "-f", &self.name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn podman_run(name: &str, log: std::path::PathBuf, args: &[String]) -> Container {
    let _ = Command::new("podman")
        .args(["rm", "-f", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let mut cmd = Command::new("podman");
    cmd.args(["run", "-d", "--name", name, "--network", "host"]);
    cmd.args(args);
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "podman run {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Container {
        name: name.to_owned(),
        log,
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
            "REDEEM" => self.agent.post(&url).send_json(body),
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

#[derive(Clone, Copy, Debug)]
struct Heard {
    at: i64,
    rms: f32,
    share: [f32; 4],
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

/// A holder through the edge: every packet heard, each connection's answer and when each ended.
#[derive(Clone, Default)]
struct Ear {
    heard: Arc<Mutex<Vec<Heard>>>,
    /// (when, status, cache-control) of every try.
    tries: Arc<Mutex<Vec<(i64, u16, String)>>>,
    /// When each stream that was answered 200 ended.
    ends: Arc<Mutex<Vec<i64>>>,
}

impl Ear {
    fn tone_packets(&self, t: usize, after: i64) -> Vec<Heard> {
        self.heard
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.at >= after && p.rms > 0.003 && p.share[t] > 0.1)
            .copied()
            .collect()
    }
    fn tone_seconds(&self, t: usize) -> f64 {
        self.heard
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.rms > 0.003 && p.share[t] > 0.5)
            .count() as f64
            * 0.02
    }
    fn statuses(&self) -> Vec<u16> {
        let mut v: Vec<u16> = self.tries.lock().unwrap().iter().map(|t| t.1).collect();
        v.dedup();
        v
    }
}

/// Decode one Ogg Opus stream into `ear` until it ends or `stop`.
fn follow(body: &mut dyn Read, ear: &Ear, stop: &AtomicBool) {
    let mut decoder: Option<opus_decoder::OpusDecoder> = None;
    let mut channels = 2usize;
    let mut pcm = vec![0f32; 5760 * 2];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let mut head = [0u8; 27];
        if body.read_exact(&mut head).is_err() || &head[..4] != b"OggS" {
            return;
        }
        let mut table = vec![0u8; usize::from(head[26])];
        if body.read_exact(&mut table).is_err() {
            return;
        }
        let mut data = vec![0u8; table.iter().map(|&l| usize::from(l)).sum()];
        if body.read_exact(&mut data).is_err() {
            return;
        }
        let at = now_ms();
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
            let mut sh = [0f32; 4];
            for (i, f) in TONES.iter().enumerate() {
                sh[i] = share(s, channels, *f);
            }
            ear.heard.lock().unwrap().push(Heard { at, rms, share: sh });
        }
    }
}

/// From `from` to `until`, connect to `url` again and again (once a second while refused, at
/// once after a stream ends), following every stream it is given.
fn holder(url: String, from: i64, until: i64, stop: Arc<AtomicBool>) -> Ear {
    let ear = Ear::default();
    let me = ear.clone();
    std::thread::spawn(move || {
        sleep_until(from);
        let a = agent(None);
        while now_ms() < until && !stop.load(Ordering::SeqCst) {
            let at = now_ms();
            match a.get(&url).call() {
                Ok(r) => {
                    let status = r.status().as_u16();
                    let cc = r
                        .headers()
                        .get("cache-control")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    me.tries.lock().unwrap().push((at, status, cc));
                    if status == 200 {
                        let mut body = r.into_body().into_reader();
                        follow(&mut body, &me, &stop);
                        me.ends.lock().unwrap().push(now_ms());
                        continue;
                    }
                }
                Err(_) => me.tries.lock().unwrap().push((at, 0, String::new())),
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
    ear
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

fn code_of(url: &str) -> (u16, String) {
    match agent(Some(Duration::from_secs(5))).get(url).call() {
        Ok(r) => (
            r.status().as_u16(),
            r.headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned(),
        ),
        Err(_) => (0, String::new()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs the stack: tests/keyed/run-stack.sh"]
async fn keyed_sound_through_an_edges_relay_reaches_only_its_shows_holders() {
    if std::env::var("WEAVESIGNAL_KEYED_STACK").is_err() {
        eprintln!("skipped: run tests/keyed/run-stack.sh");
        return;
    }
    let run = std::path::PathBuf::from(env("WEAVESIGNAL_KEYED_RUN"));
    let port = env("WEAVESIGNAL_KEYED_CONTROL_PORT");
    let listeners_port = env("WEAVESIGNAL_KEYED_LISTENERS_PORT");
    let db_url = env("WEAVESIGNAL_TEST_DATABASE_URL");
    let edge_image = env("WEAVESIGNAL_KEYED_EDGE_IMAGE");
    let relay_image = env("WEAVESIGNAL_KEYED_RELAY_IMAGE");
    let prefix = env("WEAVESIGNAL_KEYED_PREFIX");
    let edge_port = env("WEAVESIGNAL_KEYED_EDGE_PORT");
    let relay_port = env("WEAVESIGNAL_KEYED_RELAY_PORT");
    let config = run.join("control-relay.toml");
    std::fs::write(
        &config,
        format!(
            "[station]\nid = \"{STATION}\"\nname = \"Kettle FM\"\n\n[ports]\ncontrol = {port}\nlisteners = {listeners_port}\n\n\
             [playout]\nsocket = \"{sock}\"\nlisteners_socket = \"{lsock}\"\nlibrary_dir = \"{lib}\"\npoll_ms = 100\n\n\
             [studio]\nlistener_delay_ms = 0\n\n\
             [keys]\nwindow_lead_s = 2\nwindow_tail_s = 3\nhls_lag_s = 120\nredeem_per_minute = 0\nfailures_per_ten_minutes = 0\n\n\
             [publishing]\npublic_url = \"http://127.0.0.1:{port}\"\ncards_dir = \"{cards}\"\n\n[join]\nstream_url = \"http://127.0.0.1:{listeners_port}/programme.opus\"\n\n\
             [log]\nformat = \"json\"\n",
            sock = run.join("sock/playout.sock").display(),
            lsock = run.join("sock/listeners.sock").display(),
            lib = run.join("library").display(),
            cards = run.join("cards").display(),
        ),
    )
    .unwrap();
    let log = std::fs::File::create(run.join("control-relay.log")).unwrap();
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
    let mut failures: Vec<String> = Vec::new();
    let mut fail = |what: String| {
        eprintln!("FAIL  {what}");
        failures.push(what);
    };

    // A relay with keyed mounts on every address refuses to start.
    let refused = Command::new("podman")
        .args([
            "run",
            "--rm",
            "--network",
            "host",
            "-e",
            "RELAY_ORIGIN_HOST=127.0.0.1",
            "-e",
            "RELAY_ORIGIN_SCHEME=http",
            "-e",
            &format!("RELAY_ORIGIN_PORT={port}"),
            "-e",
            "RELAY_KEYED_ADDRESS=0123456789abcdef0123456789abcdef",
            "-e",
            "RELAY_PORT=26499",
            &relay_image,
        ])
        .output()
        .unwrap();
    if refused.status.code() != Some(2)
        || !String::from_utf8_lossy(&refused.stderr).contains("loopback")
    {
        fail(format!(
            "a relay with keyed mounts on every address: exit {:?}, {}",
            refused.status.code(),
            String::from_utf8_lossy(&refused.stderr)
        ));
    }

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

    // Two keyed shows of a minute, back to back.
    let t0 = (now_ms() / 1000 + 50) * 1000;
    let starts = [t0, t0 + 60_000];
    let pool = sqlx::PgPool::connect(&db_url).await.unwrap();
    let station = uuid::Uuid::parse_str(STATION).unwrap();
    let mut show_ids = Vec::new();
    for (i, (slug, name)) in [
        ("relay-a", "The Ceilidh Hour"),
        ("relay-b", "The Late Reel"),
    ]
    .iter()
    .enumerate()
    {
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/shows/{slug}"),
            serde_json::json!({"name": name, "colour_slot": 3 + i}),
        );
        assert!(code == 200 || code == 201, "{code} {body}");
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/shows/{slug}/access"),
            serde_json::json!({"rule": "key", "slate": "fallback"}),
        );
        assert_eq!(code, 200, "{body}");
        let (id,): (uuid::Uuid,) =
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
            .bind(id)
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
        .bind(starts[i] as f64)
        .execute(&pool)
        .await
        .unwrap();
        show_ids.push(id);
    }

    // The machine key for the relay, with its stream address.
    let (code, made) = api.send(
        "POST",
        "/api/v1/listener-keys",
        serde_json::json!({"label": "Partner relay", "kind": "machine", "media": "sound", "all_shows": true}),
    );
    assert_eq!(code, 201, "{made}");
    let machine = made["key"]["id"].as_str().unwrap().to_owned();
    let (code, addr) = api.send(
        "POST",
        &format!("/api/v1/listener-keys/{machine}/address"),
        serde_json::Value::Null,
    );
    assert_eq!(code, 200, "{addr}");
    let address = addr["opus"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .trim_end_matches(".opus")
        .to_owned();
    let (code, signing) = api.send(
        "GET",
        "/api/v1/listener-keys/signing",
        serde_json::Value::Null,
    );
    assert_eq!(code, 200, "{signing}");
    let public_key = signing["public_key"].as_str().unwrap().to_owned();

    let _relay = podman_run(
        &format!("{prefix}-relay"),
        run.join("relay.log"),
        &[
            "-e".into(),
            "RELAY_ORIGIN_HOST=127.0.0.1".into(),
            "-e".into(),
            "RELAY_ORIGIN_SCHEME=http".into(),
            "-e".into(),
            format!("RELAY_ORIGIN_PORT={port}"),
            "-e".into(),
            format!("RELAY_KEYED_ADDRESS={address}"),
            "-e".into(),
            format!("RELAY_PORT={relay_port}"),
            "-e".into(),
            "RELAY_BIND=127.0.0.1".into(),
            relay_image.clone(),
        ],
    );
    let _edge = podman_run(
        &format!("{prefix}-edge"),
        run.join("edge-relay.log"),
        &[
            "--tmpfs".into(),
            "/var/cache/weavesignal-edge".into(),
            "-e".into(),
            format!("EDGE_ORIGIN=http://127.0.0.1:{port}"),
            "-e".into(),
            format!("EDGE_HTTP_PORT={edge_port}"),
            "-e".into(),
            "EDGE_BIND=127.0.0.1".into(),
            "-e".into(),
            format!("EDGE_RELAY=127.0.0.1:{relay_port}"),
            "-e".into(),
            format!("EDGE_KEYED_PUBLIC_KEY={public_key}"),
            "-e".into(),
            "EDGE_KEYED_SKEW=5".into(),
            "-e".into(),
            format!("EDGE_KEYED_REVOKED_URL=http://127.0.0.1:{port}/api/v1/keyed/revoked"),
            "-e".into(),
            "EDGE_KEYED_REVOKED_EVERY=2s".into(),
            edge_image.clone(),
        ],
    );
    let edge = format!("http://127.0.0.1:{edge_port}");
    wait("the edge", 30, || {
        (code_of(&format!("{edge}/hls/k/x/y/z")).0 != 0).then_some(())
    });

    // The holders' keys and their tokens (redeemed now: each for its show's window).
    let token = |slug: &str, label: &str| -> (String, String) {
        let (code, made) = api.send(
            "POST",
            "/api/v1/listener-keys",
            serde_json::json!({"label": label, "shows": [slug], "media": "sound"}),
        );
        assert_eq!(code, 201, "{made}");
        let text = made["text"].as_str().unwrap().to_owned();
        // The windows are read again within 15 s: wait until the redeem sees this one.
        let g = wait("a token for the show's window", 30, || {
            let (code, g) = api.send(
                "REDEEM",
                "/api/v1/keyed/redeem",
                serde_json::json!({"key": text}),
            );
            if code != 200 {
                eprintln!("redeem: {code} {g}");
            }
            (code == 200).then_some(g)
        });
        (
            made["key"]["id"].as_str().unwrap().to_owned(),
            g["urls"]["opus"].as_str().unwrap().to_owned(),
        )
    };
    let (_, a_path) = token("relay-a", "Isla Fraser");
    let (_, b_path) = token("relay-b", "Hamish Wallace");
    let (r_id, r_path) = token("relay-b", "Morag Fraser");
    // The token says until when it opens the stream (`l`), sooner than its end (`exp`).
    let claims = |path: &str| -> serde_json::Value {
        use base64::Engine;
        let t = path.split('/').nth(4).unwrap();
        let c = t.split('.').nth(1).unwrap();
        serde_json::from_slice(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(c)
                .unwrap(),
        )
        .unwrap()
    };
    let ca = claims(&a_path);
    match (ca["l"].as_i64(), ca["exp"].as_i64()) {
        (Some(l), Some(exp)) if l < exp => {}
        _ => fail(format!("A's token has no listen end before its end: {ca}")),
    }

    // B's token opens the stream only once A has left the relay (`f`, after B's own start).
    let cb = claims(&b_path);
    match (cb["f"].as_i64(), cb["nbf"].as_i64()) {
        (Some(f), Some(nbf)) if f > nbf && f * 1000 > starts[1] => {}
        _ => fail(format!(
            "B's token opens the stream no later than its window: {cb}"
        )),
    }

    // Refused through the edge whatever the time: A's token on B's path, a garbled one, none.
    let b_show = show_ids[1].to_string();
    let a_token = a_path.split('/').nth(4).unwrap().to_owned();
    let mut garbled = a_token.clone();
    let at = garbled.len() - 10;
    let c = if &garbled[at..=at] == "A" { "B" } else { "A" };
    garbled.replace_range(at..=at, c);
    for (what, path) in [
        (
            "A's token on B's path",
            format!("/listen/k/{b_show}/{a_token}/programme-keyed.opus"),
        ),
        ("a garbled token", a_path.replace(&a_token, &garbled)),
        (
            "no token",
            format!("/listen/k/{b_show}/x/programme-keyed.opus"),
        ),
    ] {
        let (status, _) = code_of(&format!("{edge}{path}"));
        if status != 403 {
            fail(format!("{what} through the edge: {status}, wanted 403"));
        }
    }

    // The holders, through the edge.
    let stop = Arc::new(AtomicBool::new(false));
    let end_all = starts[1] + 60_000 + 25_000;
    let ha = holder(
        format!("{edge}{a_path}"),
        starts[0] - 2_000,
        end_all,
        stop.clone(),
    );
    let hb = holder(
        format!("{edge}{b_path}"),
        starts[1] - 2_000,
        end_all,
        stop.clone(),
    );
    let hr = holder(
        format!("{edge}{r_path}"),
        starts[1] - 2_000,
        end_all,
        stop.clone(),
    );

    // The desk: A's tone, then B's.
    for f in ["desk-keyed", "desk-keyed-b"] {
        let _ = std::fs::remove_file(run.join(f));
    }
    sleep_until(starts[0]);
    std::fs::write(run.join("desk-keyed"), "").unwrap();
    sleep_until(starts[1]);
    let _ = std::fs::remove_file(run.join("desk-keyed"));
    std::fs::write(run.join("desk-keyed-b"), "").unwrap();

    // Revoke R once it has heard B for a few seconds. Not heard at all is a failure, and the run
    // goes on so that the report and the logs say why.
    let deadline = now_ms() + 100_000;
    let heard_b = loop {
        if let Some(p) = hr.tone_packets(B, 0).get(150) {
            break Some(p.at);
        }
        if now_ms() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let mut revoked_at = 0;
    if heard_b.is_none() {
        fail("R never heard B through the edge (100 s after B's start)".into());
    } else {
        revoked_at = now_ms();
        let (code, body) = api.send(
            "POST",
            &format!("/api/v1/listener-keys/{r_id}/revoke"),
            serde_json::json!({"reason": "a test"}),
        );
        assert_eq!(code, 200, "{body}");
        sleep_until(revoked_at + REVOKED_WITHIN_MS + 2_000);
        let after_revoke = hr.tone_packets(B, revoked_at + REVOKED_WITHIN_MS);
        let last_before: Option<i64> = hr
            .ends
            .lock()
            .unwrap()
            .iter()
            .copied()
            .find(|t| *t >= revoked_at);
        match last_before {
            Some(t) if t - revoked_at <= REVOKED_WITHIN_MS => {
                eprintln!(
                    "ok    R's stream through the edge ended {} ms after the revoke",
                    t - revoked_at
                )
            }
            Some(t) => fail(format!(
                "R's stream through the edge ended {} ms after the revoke",
                t - revoked_at
            )),
            None => fail("R's stream through the edge did not end after the revoke".into()),
        }
        if !after_revoke.is_empty() {
            fail(format!(
                "R heard B {} packets after its revoke",
                after_revoke.len()
            ));
        }
    }

    sleep_until(starts[1] + 60_000);
    let _ = std::fs::remove_file(run.join("desk-keyed-b"));
    sleep_until(end_all);
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(500));

    // What each heard.
    let a_heard_b = ha.tone_packets(B, 0);
    let b_heard_a = hb.tone_packets(A, 0);
    if !a_heard_b.is_empty() {
        fail(format!(
            "A's holder heard B through the edge: {} packets, the first {:.1} s after B's start",
            a_heard_b.len(),
            (a_heard_b[0].at - starts[1]) as f64 / 1000.0
        ));
    }
    if !b_heard_a.is_empty() {
        fail(format!(
            "B's holder heard A through the edge: {} packets",
            b_heard_a.len()
        ));
    }
    if ha.tone_seconds(A) < 5.0 {
        fail(format!(
            "A's holder heard only {:.1} s of A through the edge",
            ha.tone_seconds(A)
        ));
    }
    if hb.tone_seconds(B) < 5.0 {
        fail(format!(
            "B's holder heard only {:.1} s of B through the edge",
            hb.tone_seconds(B)
        ));
    }
    // Every answer of the edge's keyed stream is never cacheable.
    for (name, e) in [("A", &ha), ("B", &hb), ("R", &hr)] {
        for (_, status, cc) in e.tries.lock().unwrap().iter() {
            if *status == 200 && !cc.contains("no-store") {
                fail(format!(
                    "{name}'s stream through the edge was cacheable: {cc:?}"
                ));
                break;
            }
        }
    }
    let first_ok = |e: &Ear| {
        e.tries
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.1 == 200)
            .map(|t| (t.0 - t0) as f64 / 1000.0)
    };
    let report = serde_json::json!({
        "t0_ms": t0, "b_start_ms": starts[1],
        "a": {"a_s": ha.tone_seconds(A), "b_packets": a_heard_b.len(), "statuses": ha.statuses(), "first_200_s": first_ok(&ha),
              "tries": ha.tries.lock().unwrap().len(), "ends_s": ha.ends.lock().unwrap().iter().map(|t| (t - t0) as f64 / 1000.0).collect::<Vec<_>>()},
        "b": {"b_s": hb.tone_seconds(B), "a_packets": b_heard_a.len(), "statuses": hb.statuses(), "first_200_s": first_ok(&hb)},
        "r": {"heard_b_at_s": heard_b.map(|h| (h - t0) as f64 / 1000.0), "revoked_at_s": (revoked_at - t0) as f64 / 1000.0,
              "ends_s": hr.ends.lock().unwrap().iter().map(|t| (t - t0) as f64 / 1000.0).collect::<Vec<_>>(), "statuses": hr.statuses()},
    });
    std::fs::write(
        run.join("report-relay.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    eprintln!("{report:#}");
    // The machine key's address never in the relay's own words (the edge's log is not the
    // relay's; Icecast's configuration holds it without the hop, as documented).
    drop(_edge);
    drop(_relay);
    let relay_log = std::fs::read_to_string(run.join("relay.log")).unwrap_or_default();
    if relay_log.contains(&address) {
        eprintln!(
            "note  the relay's log names the machine key's address (plain-HTTP pull, no hop)"
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
