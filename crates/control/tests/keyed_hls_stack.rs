// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The public picture after a desk that started inside a keyed window (1.3.4; the fault is
//! `tools/1.3.3/hls-fault` in the project folder). `tests/keyed/run-stack.sh` starts the stack
//! (playout and the listener process in Liquidsoap, PostgreSQL) and runs this after
//! `keyed_stack.rs`; this starts its own control plane, with a short HLS lag, a stand-in desk on
//! the desk's control socket and the stand-in's HLS directory.
//!
//! **The desk here is a stand-in**: a thread that writes files by hand, with the names and the
//! order the desk's writer uses (`build_hls` in `crates/desk/src/video.rs`, `hlscmafsink`): the
//! two multivariant playlists and each rendition's `init00000.mp4` once, at its start; then a
//! segment per rendition every two seconds and the media playlists rewritten after it. Its
//! control socket says the HLS is running from that start. The real writer's names are checked
//! by the desk's own tests, not here.
//!
//! Two keyed shows, each 20 s long (a one-minute episode that opens to everyone after 20 s): A,
//! with the desk started six seconds in, then B. The test proves, against the times the control
//! plane recorded as each show's shut time:
//!
//! - the start-up files were written inside A's recorded shut time (the reproduction holds);
//! - during A: A's key holders get every file; the public is refused the playlists and the init
//!   segments (`keyed`);
//! - between A and B, and after B: the public gets `live.m3u8`, `audio.m3u8` and both
//!   `init00000.mp4`, the media playlists and a segment written after the lag, over the station's
//!   own HTTP, and is still refused every segment written in either window (`keyed`);
//! - during B: B's key holders get the four start-up files and B's segments, and are refused A's
//!   segments (`other_show`); the public is refused the playlists.
//!
//! On 1.3.3 (`d990cacc`) the four start-up files answer 403 between and after the windows
//! (`keyed`), and 403 to B's key holders (`other_show`).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

const STATION: &str = "5b1e7c2a-3d4f-4a6b-8c9d-0e1f2a3b4c5d";
const ADMIN: &str = "keyed-stack-test-keyed-stack-test";
const TOKEN_KEY: &str = "keyed-stack-token-key-keyed-stack-token-key";
/// `keys.hls_lag_s` here: short, so the public picture is back within seconds of a window.
const LAG_MS: i64 = 5_000;
/// The four files the desk writes once, as its HLS starts.
const START_UP: [&str; 4] = [
    "live.m3u8",
    "audio.m3u8",
    "v0/init00000.mp4",
    "audio/init00000.mp4",
];

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set: run tests/keyed/run-stack.sh"))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn sleep_until(ms: i64) {
    let d = ms - now_ms();
    if d > 0 {
        std::thread::sleep(Duration::from_millis(d as u64));
    }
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
                .header("X-Forwarded-For", "203.0.113.8")
                .send_json(body),
        };
        let Ok(mut r) = r else {
            return (0, serde_json::Value::Null);
        };
        let code = r.status().as_u16();
        (code, r.body_mut().read_json().unwrap_or_default())
    }

    /// A GET's status and, when refused, the refusal's `code`.
    fn file(&self, path: &str) -> (u16, Option<String>) {
        let (code, body) = self.send("GET", path, None, serde_json::Value::Null);
        (code, body["code"].as_str().map(str::to_owned))
    }

    fn text(&self, path: &str) -> String {
        let mut r = self
            .agent
            .get(format!("{}{path}", self.base))
            .call()
            .unwrap();
        assert_eq!(r.status().as_u16(), 200, "{path}");
        r.body_mut().read_to_string().unwrap()
    }
}

fn written_ms(p: &std::path::Path) -> i64 {
    std::fs::metadata(p)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Write as the desk's writer does: to a hidden name beside it, then renamed over it.
fn write_replacing(dir: &std::path::Path, name: &str, bytes: &[u8]) {
    let path = dir.join(name);
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        path.file_name().unwrap().to_string_lossy()
    ));
    std::fs::write(&tmp, bytes).unwrap();
    std::fs::rename(&tmp, &path).unwrap();
}

/// The stand-in desk's control socket: the status (with the HLS running once `hls` is set),
/// and `ok` to anything else, one JSON line per line.
fn stand_in_desk(socket: std::path::PathBuf, hls: Arc<AtomicBool>) {
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let hls = hls.clone();
            std::thread::spawn(move || {
                let mut w = stream.try_clone().unwrap();
                for line in BufReader::new(stream).lines() {
                    let Ok(line) = line else { return };
                    let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                    let answer = if v["op"] == "status" {
                        let video = hls.load(Ordering::SeqCst).then(|| {
                            serde_json::json!({"mode": {"mode": "auto"}, "shot": "slate",
                                "cameras": [], "hls": true, "room": true, "still": false})
                        });
                        serde_json::json!({"ok": true, "people": [],
                            "playout": {"connected": true, "for_ms": 10}, "video": video})
                    } else {
                        serde_json::json!({"ok": true})
                    };
                    if w.write_all(format!("{answer}\n").as_bytes()).is_err() {
                        return;
                    }
                }
            });
        }
    });
}

/// The stand-in desk's HLS, from its start: the start-up files once, then a segment per
/// rendition every two seconds, each followed by its media playlist. Each segment's name and
/// write time go into `segments`.
fn stand_in_hls(
    dir: std::path::PathBuf,
    segments: Arc<Mutex<Vec<(u32, i64)>>>,
    stop: Arc<AtomicBool>,
) {
    for r in ["v0", "audio"] {
        std::fs::create_dir_all(dir.join(r)).unwrap();
    }
    // What the desk's `video::multivariant` writes for one 480p20 rung and 96 kbit/s Opus.
    write_replacing(
        &dir,
        "live.m3u8",
        b"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n\
          #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"Programme\",LANGUAGE=\"und\",DEFAULT=YES,AUTOSELECT=YES,CHANNELS=\"2\",URI=\"audio/index.m3u8\"\n\
          #EXT-X-STREAM-INF:BANDWIDTH=825600,AVERAGE-BANDWIDTH=696000,CODECS=\"av01.0.04M.08,opus\",RESOLUTION=854x480,FRAME-RATE=20.000,AUDIO=\"aud\"\nv0/index.m3u8\n",
    );
    write_replacing(
        &dir,
        "audio.m3u8",
        b"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n\
          #EXT-X-STREAM-INF:BANDWIDTH=105600,CODECS=\"opus\"\naudio/index.m3u8\n",
    );
    write_replacing(&dir, "v0/init00000.mp4", b"\0\0\0\x10ftypcmfc stand-in");
    write_replacing(&dir, "audio/init00000.mp4", b"\0\0\0\x10ftypcmfc stand-in");
    let mut n = 0u32;
    while !stop.load(Ordering::SeqCst) {
        for r in ["v0", "audio"] {
            write_replacing(
                &dir,
                &format!("{r}/seg{n:05}.m4s"),
                format!("moof {n}").as_bytes(),
            );
        }
        let at = written_ms(&dir.join(format!("v0/seg{n:05}.m4s")));
        segments.lock().unwrap().push((n, at));
        let first = n.saturating_sub(5);
        let mut list = format!(
            "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{first}\n#EXT-X-MAP:URI=\"init00000.mp4\"\n"
        );
        for i in first..=n {
            list.push_str(&format!("#EXTINF:2.000,\nseg{i:05}.m4s\n"));
        }
        for r in ["v0", "audio"] {
            write_replacing(&dir, &format!("{r}/index.m3u8"), list.as_bytes());
        }
        n += 1;
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// A show's last recorded shut time, `(start, end)` in ms.
async fn shut_time(pool: &sqlx::PgPool, show: uuid::Uuid) -> Option<(i64, Option<i64>)> {
    sqlx::query_as(
        "SELECT (extract(epoch FROM start_at) * 1000)::bigint,
                (extract(epoch FROM end_at) * 1000)::bigint
         FROM keyed_interval WHERE station_id = $1 AND show_id = $2
         ORDER BY start_at DESC LIMIT 1",
    )
    .bind(uuid::Uuid::parse_str(STATION).unwrap())
    .bind(show)
    .fetch_optional(pool)
    .await
    .unwrap()
}

/// When a show's shut time closed, waiting up to 40 s for it.
async fn closed(pool: &sqlx::PgPool, show: uuid::Uuid, name: &str) -> i64 {
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        if let Some((_, Some(end))) = shut_time(pool, show).await {
            return end;
        }
        assert!(
            Instant::now() < deadline,
            "{name}'s shut time did not close"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The files of `a` and then those of `b`.
fn and<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<&'a str> {
    a.iter().chain(b).copied().collect()
}

/// Wait until both media playlists were last written after `at` (they are rewritten every two
/// seconds, and one written before the lag ended is still judged by it).
fn playlists_after(dir: &std::path::Path, at: i64) {
    for f in ["v0/index.m3u8", "audio/index.m3u8"] {
        wait(&format!("{f} written after {at}"), 5, || {
            (written_ms(&dir.join(f)) > at).then_some(())
        });
    }
}

/// A segment written within `[from, to)`, waiting for one when `wait_s` allows.
fn segment_in(segments: &Mutex<Vec<(u32, i64)>>, from: i64, to: i64, wait_s: u64) -> String {
    let n = wait(
        &format!("a segment written in [{from}, {to})"),
        wait_s,
        || {
            segments
                .lock()
                .unwrap()
                .iter()
                .find(|(_, at)| from <= *at && *at < to)
                .map(|(n, _)| *n)
        },
    );
    format!("v0/seg{n:05}.m4s")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs the stack: tests/keyed/run-stack.sh"]
async fn a_desk_started_inside_a_keyed_window_leaves_the_public_its_picture_after_it() {
    if std::env::var("WEAVESIGNAL_KEYED_STACK").is_err() {
        eprintln!("skipped: run tests/keyed/run-stack.sh");
        return;
    }
    if std::env::var("WEAVESIGNAL_KEYED_NEGATIVE").is_ok_and(|v| v == "1") {
        eprintln!("skipped: the negative control is the sound's (keyed_stack.rs)");
        return;
    }
    let run = std::path::PathBuf::from(env("WEAVESIGNAL_KEYED_RUN"));
    let port = env("WEAVESIGNAL_KEYED_CONTROL_PORT");
    let listeners_port = env("WEAVESIGNAL_KEYED_LISTENERS_PORT");
    let db_url = env("WEAVESIGNAL_TEST_DATABASE_URL");
    let hls_dir = run.join("hls");
    let _ = std::fs::remove_dir_all(&hls_dir);
    std::fs::create_dir_all(&hls_dir).unwrap();
    let desk_socket = run.join("hls-desk.sock");
    let hls_on = Arc::new(AtomicBool::new(false));
    stand_in_desk(desk_socket.clone(), hls_on.clone());

    let config = run.join("control-hls.toml");
    std::fs::write(
        &config,
        format!(
            "[station]\nid = \"{STATION}\"\nname = \"Kettle FM\"\n\n[ports]\ncontrol = {port}\nlisteners = {listeners_port}\n\n\
             [playout]\nsocket = \"{sock}\"\nlisteners_socket = \"{lsock}\"\nlibrary_dir = \"{lib}\"\npoll_ms = 100\n\n\
             [desk]\nsocket = \"{desk}\"\npoll_ms = 100\n\n\
             [studio]\nlistener_delay_ms = 0\n\n\
             [keys]\nwindow_lead_s = 2\nwindow_tail_s = 3\nhls_lag_s = {lag}\nredeem_per_minute = 0\nfailures_per_ten_minutes = 0\n\n\
             [join]\nforwarded_for = true\nstream_url = \"http://127.0.0.1:{listeners_port}/programme.opus\"\nhls_dir = \"{hls}\"\n\n\
             [log]\nformat = \"json\"\n",
            sock = run.join("sock/playout.sock").display(),
            lsock = run.join("sock/listeners.sock").display(),
            lib = run.join("library").display(),
            desk = desk_socket.display(),
            lag = LAG_MS / 1000,
            hls = hls_dir.display(),
        ),
    )
    .unwrap();
    let log = std::fs::File::create(run.join("control-hls.log")).unwrap();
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
    // Video is off until the stand-in desk says its HLS runs.
    assert_eq!(api.file("/hls/live.m3u8").0, 404, "video is off");

    // Two keyed shows, each keyed for 20 s of a one-minute episode: A from t0, B from t0 + 45 s.
    let t0 = (now_ms() / 1000 + 45) * 1000;
    let pool = sqlx::PgPool::connect(&db_url).await.unwrap();
    let station = uuid::Uuid::parse_str(STATION).unwrap();
    let mut shows = Vec::new();
    for (slug, name, start) in [
        ("hls-dawn", "Dawn Keys", t0),
        ("hls-dusk", "Dusk Keys", t0 + 45_000),
    ] {
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/shows/{slug}"),
            Some(ADMIN),
            serde_json::json!({"name": name, "colour_slot": 3}),
        );
        assert!(code == 200 || code == 201, "{code} {body}");
        let (id,): (uuid::Uuid,) =
            sqlx::query_as("SELECT id FROM show WHERE station_id = $1 AND slug = $2")
                .bind(station)
                .bind(slug)
                .fetch_one(&pool)
                .await
                .expect("the show");
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/shows/{slug}/access"),
            Some(ADMIN),
            serde_json::json!({"rule": "key", "slate": "fallback", "opens_at_ms": start + 20_000}),
        );
        assert_eq!(code, 200, "{body}");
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
        .bind(start as f64)
        .execute(&pool)
        .await
        .unwrap();
        shows.push((slug, id));
    }
    let ((a_slug, a), (b_slug, b)) = (shows[0], shows[1]);

    // A key with the picture for each, redeemed before the shows: tokens for their windows.
    let mut tokens = Vec::new();
    for (slug, label) in [
        (a_slug, "Eilidh Fraser-MacLeod"),
        (b_slug, "Niall Anderson"),
    ] {
        let (code, made) = api.send(
            "POST",
            "/api/v1/listener-keys",
            Some(ADMIN),
            serde_json::json!({"label": label, "shows": [slug], "media": "video"}),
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
        let hls = granted["urls"]["hls"].as_str().unwrap().to_owned();
        assert!(hls.ends_with("/live.m3u8"), "{hls}");
        tokens.push(hls.trim_end_matches("live.m3u8").to_owned());
    }
    let (k_a, k_b) = (tokens[0].clone(), tokens[1].clone());
    assert!(k_a.contains(&a.to_string()) && k_b.contains(&b.to_string()));

    // The desk starts six seconds into A's window.
    sleep_until(t0 + 6_000);
    let segments = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let (d, s, st) = (hls_dir.clone(), segments.clone(), stop.clone());
        std::thread::spawn(move || stand_in_hls(d, s, st))
    };
    wait("the first segment", 10, || {
        (!segments.lock().unwrap().is_empty()).then_some(())
    });
    hls_on.store(true, Ordering::SeqCst);
    let ok = (200, None);
    let keyed = (403, Some("keyed".to_owned()));
    let other_show = (403, Some("other_show".to_owned()));

    // ---- During A ----
    wait("the picture for A's key holders", 10, || {
        (api.file(&format!("{k_a}live.m3u8")) == ok).then_some(())
    });
    let (a_from, a_end) = shut_time(&pool, a)
        .await
        .expect("A's shut time is recorded");
    assert!(a_end.is_none(), "A's window is open");
    // The reproduction holds: the start-up files were written inside A's shut time.
    for f in START_UP {
        let at = written_ms(&hls_dir.join(f));
        assert!(
            a_from <= at,
            "{f} was written at {at}, before A's shut time ({a_from})"
        );
    }
    sleep_until(t0 + 10_000);
    let in_a = segment_in(&segments, a_from, now_ms(), 5);
    for f in and(
        &START_UP,
        &["v0/index.m3u8", "audio/index.m3u8", in_a.as_str()],
    ) {
        assert_eq!(api.file(&format!("{k_a}{f}")), ok, "A's key, during A: {f}");
    }
    for f in and(&START_UP, &["v0/index.m3u8"]) {
        assert_eq!(
            api.file(&format!("/hls/{f}")),
            keyed,
            "public, during A: {f}"
        );
    }
    eprintln!("during A: A's key holders get every file; the public is held back");

    // ---- Between A and B ----
    let a_to = closed(&pool, a, "A").await;
    sleep_until(a_to + LAG_MS + 2_500);
    let after_a = segment_in(&segments, a_to + LAG_MS + 500, i64::MAX, 5);
    playlists_after(&hls_dir, a_to + LAG_MS + 500);
    for f in and(
        &START_UP,
        &["v0/index.m3u8", "audio/index.m3u8", after_a.as_str()],
    ) {
        assert_eq!(api.file(&format!("/hls/{f}")), ok, "public, after A: {f}");
    }
    assert!(
        api.text("/hls/live.m3u8").contains("v0/index.m3u8"),
        "the multivariant playlist as the desk wrote it"
    );
    assert_eq!(
        api.file(&format!("/hls/{in_a}")),
        keyed,
        "public, A's segment"
    );
    assert!(
        now_ms() < t0 + 45_000 - 2_000,
        "the checks between the windows ran into B's lead: the timing needs room"
    );
    eprintln!("between A and B: the public gets the start-up files, never A's segments");

    // ---- During B ----
    sleep_until(t0 + 52_000);
    let (b_from, b_end) = shut_time(&pool, b)
        .await
        .expect("B's shut time is recorded");
    assert!(b_end.is_none(), "B's window is open");
    let in_b = segment_in(&segments, b_from, now_ms(), 5);
    for f in and(&START_UP, &["v0/index.m3u8", in_b.as_str()]) {
        assert_eq!(api.file(&format!("{k_b}{f}")), ok, "B's key, during B: {f}");
    }
    assert_eq!(
        api.file(&format!("{k_b}{in_a}")),
        other_show,
        "B's key, A's segment"
    );
    for f in START_UP {
        assert_eq!(
            api.file(&format!("/hls/{f}")),
            keyed,
            "public, during B: {f}"
        );
    }
    eprintln!("during B: B's key holders get the start-up files, never A's segments");

    // ---- After B ----
    let b_to = closed(&pool, b, "B").await;
    sleep_until(b_to + LAG_MS + 2_500);
    let after_b = segment_in(&segments, b_to + LAG_MS + 500, i64::MAX, 5);
    playlists_after(&hls_dir, b_to + LAG_MS + 500);
    for f in and(
        &START_UP,
        &["v0/index.m3u8", "audio/index.m3u8", after_b.as_str()],
    ) {
        assert_eq!(api.file(&format!("/hls/{f}")), ok, "public, after B: {f}");
    }
    for f in [&in_a, &in_b] {
        assert_eq!(
            api.file(&format!("/hls/{f}")),
            keyed,
            "public, a window's segment: {f}"
        );
    }
    eprintln!("after B: the public gets the start-up files and today's, never a window's");
    stop.store(true, Ordering::SeqCst);
    let _ = writer.join();
}
