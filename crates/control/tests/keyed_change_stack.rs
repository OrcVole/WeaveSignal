// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Keyed shows one after another (1.4): `tests/keyed/run-stack.sh` starts the stack (as for
//! `keyed_stack.rs`); this starts the control plane and plays three keyed shows, each one minute,
//! each with its own key and its own tone at the stand-in desk:
//!
//! - A (1000 Hz) at `t0`;
//! - B (1300 Hz) six seconds after A ends: its window does not touch A's (A's tail is 3 s, B's
//!   lead 2 s); A's holders, still connected while they hear A to its end, must never hear B
//!   (until 1.4 the keyed feed was silenced only when windows touched, and they did);
//! - C (1600 Hz) right after B: their windows touch, the keyed feed is silenced across the change
//!   (`keyed.mute`), and no stream of C starts while B's holders are still on (`changing_show`).
//!
//! Each show's holders: one joins as early as the station lets them (trying from its window's
//! lead), one late (25 s into the show). Every holder must hear their own show's tone and never
//! another keyed show's. The listener process runs 8 to 13 s behind playout (its server holds
//! each mount about 12 s; `MOUNT_LAG_MS`); on r140 (1.4's first candidate, Liquidsoap 2.5.0-rc2,
//! about 9 to 11 s behind) A's holders heard B's start and this test failed.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STATION: &str = "5b1e7c2a-3d4f-4a6b-8c9d-0e1f2a3b4c5d";
const ADMIN: &str = "keyed-stack-test-keyed-stack-test";
const TOKEN_KEY: &str = "keyed-stack-token-key-keyed-stack-token-key";
/// The slate (fallback files), the public desk, and the three keyed shows' desks (A, B, C).
const TONES: [f32; 5] = [440.0, 660.0, 1000.0, 1300.0, 1600.0];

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

struct Api {
    base: String,
    agent: ureq::Agent,
}

impl Api {
    fn send(
        &self,
        method: &str,
        path: &str,
        bearer: Option<&str>,
        body: serde_json::Value,
    ) -> (u16, serde_json::Value) {
        let url = format!("{}{path}", self.base);
        let auth = bearer.map(|b| format!("Bearer {b}"));
        let r = match (method, &auth) {
            ("GET", Some(a)) => self.agent.get(&url).header("Authorization", a).call(),
            ("GET", None) => self.agent.get(&url).call(),
            ("PUT", Some(a)) => self
                .agent
                .put(&url)
                .header("Authorization", a)
                .send_json(body),
            ("POST", Some(a)) => self
                .agent
                .post(&url)
                .header("Authorization", a)
                .send_json(body),
            (_, _) => self
                .agent
                .post(&url)
                .header("X-Forwarded-For", "203.0.113.7")
                .send_json(body),
        };
        // Not answering (yet) is a code of 0, so `wait` can try again.
        let Ok(mut r) = r else {
            return (0, serde_json::Value::Null);
        };
        let code = r.status().as_u16();
        (code, r.body_mut().read_json().unwrap_or_default())
    }
}

/// One 20 ms Opus packet heard: when, how loud, and each tone's share of its energy.
#[derive(Clone, Copy, Debug)]
struct Heard {
    at: i64,
    rms: f32,
    share: [f32; 5],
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

/// Follow one Ogg Opus stream until it ends (or `stop`), decoding every packet.
fn listen(
    url: String,
    heard: Arc<Mutex<Vec<Heard>>>,
    ended: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(None)
        .http_status_as_error(false)
        .build()
        .into();
    let res = loop {
        match agent.get(&url).call() {
            Ok(r) if r.status() == 200 => break r,
            _ if stop.load(Ordering::SeqCst) => return,
            _ => std::thread::sleep(Duration::from_millis(300)),
        }
    };
    let mut body = res.into_body().into_reader();
    let mut decoder: Option<opus_decoder::OpusDecoder> = None;
    let mut channels = 2usize;
    let mut pcm = vec![0f32; 5760 * 2];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let mut head = [0u8; 27];
        if body.read_exact(&mut head).is_err() {
            ended.store(true, Ordering::SeqCst);
            return;
        }
        assert_eq!(&head[..4], b"OggS", "the stream is Ogg");
        let mut table = vec![0u8; usize::from(head[26])];
        if body.read_exact(&mut table).is_err() {
            ended.store(true, Ordering::SeqCst);
            return;
        }
        let mut data = vec![0u8; table.iter().map(|&l| usize::from(l)).sum()];
        if body.read_exact(&mut data).is_err() {
            ended.store(true, Ordering::SeqCst);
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
            let mut sh = [0f32; 5];
            for (i, f) in TONES.iter().enumerate() {
                sh[i] = share(s, channels, *f);
            }
            heard.lock().unwrap().push(Heard { at, rms, share: sh });
        }
    }
}

/// Packets in which `tone` (an index of [`TONES`]) is present: loud enough and more than a
/// tenth of the packet's energy (a 20 ms packet that holds 5 ms of it is caught).
fn with_tone(h: &[Heard], tone: usize) -> Vec<Heard> {
    h.iter()
        .filter(|p| p.rms > 0.003 && p.share[tone] > 0.1)
        .copied()
        .collect()
}

/// Packets in which `tone` leads (over half the energy), as seconds.
fn seconds_of(h: &[Heard], tone: usize) -> f64 {
    h.iter()
        .filter(|p| p.rms > 0.003 && p.share[tone] > 0.5)
        .count() as f64
        * 0.02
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

fn ms_to_s(ms: i64) -> f64 {
    ms as f64 / 1000.0
}

/// A holder: from `join_ms` on, follow the keyed stream at `url` (trying again until it opens).
fn holder(
    url: String,
    join_ms: i64,
    stop: Arc<AtomicBool>,
) -> (Arc<Mutex<Vec<Heard>>>, Arc<AtomicBool>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let ended = Arc::new(AtomicBool::new(false));
    let (h, e) = (heard.clone(), ended.clone());
    std::thread::spawn(move || {
        sleep_until(join_ms);
        listen(url, h, e, stop)
    });
    (heard, ended)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs the stack: tests/keyed/run-stack.sh"]
async fn keyed_shows_one_after_another_never_reach_each_others_holders() {
    if std::env::var("WEAVESIGNAL_KEYED_STACK").is_err() {
        eprintln!("skipped: run tests/keyed/run-stack.sh");
        return;
    }
    let run = std::path::PathBuf::from(env("WEAVESIGNAL_KEYED_RUN"));
    let port = env("WEAVESIGNAL_KEYED_CONTROL_PORT");
    let listeners_port = env("WEAVESIGNAL_KEYED_LISTENERS_PORT");
    let db_url = env("WEAVESIGNAL_TEST_DATABASE_URL");
    let config = run.join("control-change.toml");
    std::fs::write(
        &config,
        format!(
            "[station]\nid = \"{STATION}\"\nname = \"Kettle FM\"\n\n[ports]\ncontrol = {port}\nlisteners = {listeners_port}\n\n\
             [playout]\nsocket = \"{sock}\"\nlisteners_socket = \"{lsock}\"\nlibrary_dir = \"{lib}\"\npoll_ms = 100\n\n\
             [studio]\nlistener_delay_ms = 0\n\n\
             [keys]\nwindow_lead_s = 2\nwindow_tail_s = 3\nhls_lag_s = 120\nredeem_per_minute = 0\nfailures_per_ten_minutes = 0\n\n\
             [join]\nforwarded_for = true\nstream_url = \"http://127.0.0.1:{listeners_port}/programme.opus\"\n\n\
             [log]\nformat = \"json\"\n",
            sock = run.join("sock/playout.sock").display(),
            lsock = run.join("sock/listeners.sock").display(),
            lib = run.join("library").display(),
        ),
    )
    .unwrap();
    let log = std::fs::File::create(run.join("control-change.log")).unwrap();
    let _control = Kill(
        Command::new(env("WEAVESIGNAL_CONTROL_BIN"))
            .args(["--config", config.to_str().unwrap(), "serve"])
            .env("WEAVESIGNAL_DATABASE_URL", &db_url)
            .env("WEAVESIGNAL_CONTROL_ADMIN_TOKEN", ADMIN)
            .env("WEAVESIGNAL_CONTROL_TOKEN_KEY", TOKEN_KEY)
            .env("RUST_LOG", "info,weavesignal_control::keyed=debug")
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap(),
    );
    let api = Api {
        base: format!("http://127.0.0.1:{port}"),
        agent: ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into(),
    };
    wait("the control plane", 90, || {
        let (c, _) = api.send(
            "GET",
            "/api/v1/playout",
            Some(ADMIN),
            serde_json::Value::Null,
        );
        (c == 200).then_some(())
    });

    // The desk on air: live, so the stand-in desk is the programme.
    let clock = "11111111-2222-4333-8444-555555555555";
    let (code, body) = api.send(
        "PUT",
        &format!("/api/v1/schedule/clocks/{clock}"),
        Some(ADMIN),
        serde_json::json!({"name": "Tones", "slots": [{"category": "a"}]}),
    );
    assert_eq!(code, 200, "{body}");
    let (code, body) = api.send(
        "PUT",
        "/api/v1/playout/settings",
        Some(ADMIN),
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

    // Three keyed shows, one minute each (whole seconds: the schedule's unit).
    let t0 = (now_ms() / 1000 + 45) * 1000;
    let starts = [t0, t0 + 66_000, t0 + 126_000];
    let shows = [
        ("change-a", "The Ceilidh Hour", "Ishbel"),
        ("change-b", "The Late Reel", "Morag Fraser"),
        ("change-c", "The Small Hours", "Hamish Wallace"),
    ];
    let pool = sqlx::PgPool::connect(&db_url).await.unwrap();
    let station = uuid::Uuid::parse_str(STATION).unwrap();
    let mut keyed_urls = Vec::new();
    for (i, (slug, name, holder_name)) in shows.iter().enumerate() {
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/shows/{slug}"),
            Some(ADMIN),
            serde_json::json!({"name": name, "colour_slot": 3 + i}),
        );
        assert!(code == 200 || code == 201, "{code} {body}");
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/shows/{slug}/access"),
            Some(ADMIN),
            serde_json::json!({"rule": "key", "slate": "fallback"}),
        );
        assert_eq!(code, 200, "{body}");
        let (show_id,): (uuid::Uuid,) =
            sqlx::query_as("SELECT id FROM show WHERE station_id = $1 AND slug = $2")
                .bind(station)
                .bind(slug)
                .fetch_one(&pool)
                .await
                .expect("the show");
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
        .bind(starts[i] as f64)
        .execute(&pool)
        .await
        .unwrap();
        let (code, made) = api.send(
            "POST",
            "/api/v1/listener-keys",
            Some(ADMIN),
            serde_json::json!({"label": holder_name, "shows": [slug], "media": "sound"}),
        );
        assert_eq!(code, 201, "{made}");
        let text = made["text"].as_str().unwrap().to_owned();
        let granted = wait("a token for the show's window", 30, || {
            let (code, r) = api.send(
                "POST",
                "/api/v1/keyed/redeem",
                None,
                serde_json::json!({"key": text}),
            );
            (code == 200).then_some(r)
        });
        assert_eq!(granted["show"]["id"], show_id.to_string().as_str());
        keyed_urls.push(format!(
            "{}{}",
            api.base,
            granted["urls"]["opus"].as_str().unwrap()
        ));
    }

    // Each show's holders: one as early as they may (from the window's lead on), one late.
    let stop = Arc::new(AtomicBool::new(false));
    let mut holders = Vec::new();
    for (i, url) in keyed_urls.iter().enumerate() {
        holders.push((
            i,
            "early",
            holder(url.clone(), starts[i] - 2_000, stop.clone()),
        ));
        holders.push((
            i,
            "late",
            holder(url.clone(), starts[i] + 25_000, stop.clone()),
        ));
    }

    // The desk: each show's tone from its start to its end, the public tone between.
    let tone_files = ["desk-keyed", "desk-keyed-b", "desk-keyed-c"];
    for f in tone_files {
        let _ = std::fs::remove_file(run.join(f));
    }
    for (i, f) in tone_files.iter().enumerate() {
        sleep_until(starts[i]);
        std::fs::write(run.join(f), "").unwrap();
        sleep_until(starts[i] + 60_000);
        let _ = std::fs::remove_file(run.join(f));
    }
    // C's holders hear C to its end (13 s behind), then are dropped.
    sleep_until(starts[2] + 60_000 + 20_000);
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(500));

    // Which keyed tone index (in TONES) belongs to which show: A 2, B 3, C 4.
    let mut report = Vec::new();
    let mut failures = Vec::new();
    for (i, when, (heard, ended)) in &holders {
        let h = heard.lock().unwrap().clone();
        let own = seconds_of(&h, 2 + i);
        // When this holder's own show first reached them and when its last packet did, against
        // its start and end: for an early holder, the first is the keyed mount's delay behind
        // playout (the desk's tone starts at the show's start).
        let own_packets: Vec<Heard> = h
            .iter()
            .filter(|p| p.rms > 0.003 && p.share[2 + i] > 0.5)
            .copied()
            .collect();
        let mut entry = serde_json::json!({
            "show": shows[*i].0, "join": when, "own_tone_s": own, "packets": h.len(),
            "ended": ended.load(Ordering::SeqCst),
            "own_first_s_after_its_start": own_packets.first().map(|p| ms_to_s(p.at - starts[*i])),
            "own_last_s_after_its_end": own_packets.last().map(|p| ms_to_s(p.at - starts[*i] - 60_000)),
            "last_packet_s_after_its_end": h.last().map(|p| ms_to_s(p.at - starts[*i] - 60_000)),
        });
        for j in 0..3 {
            if j == *i {
                continue;
            }
            let other = with_tone(&h, 2 + j);
            entry[format!("heard_{}", shows[j].0)] = serde_json::json!({
                "packets": other.len(),
                "first_s_after_its_start": other.first().map(|p| ms_to_s(p.at - starts[j])),
            });
            if !other.is_empty() {
                failures.push(format!(
                    "{}'s {when} holder heard {} ({} packets, the first {:.1} s after its start)",
                    shows[*i].0,
                    shows[j].0,
                    other.len(),
                    ms_to_s(other[0].at - starts[j])
                ));
            }
        }
        if own < 5.0 {
            failures.push(format!(
                "{}'s {when} holder heard only {own:.1} s of their own show",
                shows[*i].0
            ));
        }
        report.push(entry);
    }
    let report = serde_json::json!({"t0_ms": t0, "starts_ms": starts, "holders": report});
    std::fs::write(
        run.join("report-change.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    eprintln!("{report:#}");
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
