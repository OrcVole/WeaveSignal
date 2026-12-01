// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The cart wall on the real stack: `tests/carts/run-carts.sh` starts the desk (a release
//! build, its profanity delay at 3 s), Liquidsoap (playout and icecast.server) and PostgreSQL,
//! then runs this. It starts the control plane (the release build) with the demo pack as its
//! banks, listens to the listener stream as a player would, fires carts over HTTP, and finds
//! them there (ADR-0117: carts sound in the desk); it times key press to stream; it checks a
//! bed ducks under a sweeper, that a cued cart never reaches listeners, that a cart dumped
//! from the delay never does either, and FILE MISSING when a file goes.
//!
//! The second test (1.4) is the DJ's playlist on the same stack: a show on air in the
//! schedule (the slot rule reads it from the database), a list that plays through, its rows
//! heard in the listener stream in order, the silence between rows measured at the desk and in
//! the stream over many changes, and the list held when the show's slot ends under it.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STATION: &str = "5b2f7c0e-8d1a-4e63-9f0b-2a7c4d6e8f10";
const ADMIN: &str = "carts-stack-test";

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set: run tests/carts/run-carts.sh"))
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
    fn get(&self, path: &str) -> Option<serde_json::Value> {
        let mut r = self
            .agent
            .get(format!("{}{path}", self.base))
            .header("Authorization", &format!("Bearer {ADMIN}"))
            .call()
            .ok()?;
        r.body_mut().read_json().ok()
    }

    fn send(&self, method: &str, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        let url = format!("{}{path}", self.base);
        let auth = format!("Bearer {ADMIN}");
        let r = match method {
            "PUT" => self
                .agent
                .put(url)
                .header("Authorization", &auth)
                .send_json(body),
            "PATCH" => self
                .agent
                .patch(url)
                .header("Authorization", &auth)
                .send_json(body),
            _ => self
                .agent
                .post(url)
                .header("Authorization", &auth)
                .send_json(body),
        };
        let mut r = r.expect("the control plane answers");
        let code = r.status().as_u16();
        (code, r.body_mut().read_json().unwrap_or_default())
    }

    fn post(&self, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        let mut r = self
            .agent
            .post(format!("{}{path}", self.base))
            .header("Authorization", &format!("Bearer {ADMIN}"))
            .send_json(body)
            .expect("the control plane answers");
        let code = r.status().as_u16();
        (code, r.body_mut().read_json().unwrap_or_default())
    }
}

/// One Opus packet heard: when its page arrived, how loud it is, and how much of it is a 1 kHz
/// tone.
#[derive(Clone, Copy, Debug)]
struct Heard {
    at: Instant,
    rms: f32,
    tone: f32,
}

/// Listen to the stream as a player does: HTTP, Ogg pages, Opus decoded to samples.
fn listen(url: &str, heard: Arc<Mutex<Vec<Heard>>>) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(None)
        .build()
        .into();
    let res = agent.get(url).call().expect("the listener stream answers");
    let mut body = res.into_body().into_reader();
    let mut decoder: Option<opus_decoder::OpusDecoder> = None;
    let mut channels = 2usize;
    let mut pcm = vec![0f32; 5760 * 2];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let mut head = [0u8; 27];
        if body.read_exact(&mut head).is_err() {
            return;
        }
        assert_eq!(&head[..4], b"OggS", "the stream is Ogg");
        let mut table = vec![0u8; usize::from(head[26])];
        body.read_exact(&mut table).unwrap();
        let mut data = vec![0u8; table.iter().map(|&l| usize::from(l)).sum()];
        body.read_exact(&mut data).unwrap();
        let at = Instant::now();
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
            // Goertzel at 1 kHz on the first channel, as a share of the packet's energy.
            let w = 2.0 * std::f32::consts::PI * 1000.0 / 48_000.0;
            let (mut s1, mut s2) = (0f32, 0f32);
            let mut energy = 0f32;
            for frame in s.chunks(channels) {
                let x = frame[0];
                energy += x * x;
                let s0 = x + 2.0 * w.cos() * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let power = s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2;
            let tone = if energy > 0.0 {
                (2.0 * power / (n.max(1) as f32 * energy)).min(1.0)
            } else {
                0.0
            };
            heard.lock().unwrap().push(Heard { at, rms, tone });
        }
    }
}

/// The desk's status straight from its socket.
fn desk_status(sock: &std::path::Path) -> Option<serde_json::Value> {
    use std::io::{BufRead, Write};
    let mut s = std::os::unix::net::UnixStream::connect(sock).ok()?;
    s.write_all(b"{\"op\":\"status\"}\n").ok()?;
    let mut r = std::io::BufReader::new(s.try_clone().ok()?);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    serde_json::from_str(line.trim()).ok()
}

/// The desk's play events (fired and ended, with the desk's own times), from its socket.
fn desk_plays(sock: &std::path::Path) -> Vec<serde_json::Value> {
    use std::io::{BufRead, Write};
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(sock) else {
        return Vec::new();
    };
    let _ = s.write_all(b"{\"op\":\"cart_plays\",\"after\":0}\n");
    let mut r = std::io::BufReader::new(s.try_clone().unwrap());
    let mut line = String::new();
    let _ = r.read_line(&mut line);
    serde_json::from_str::<serde_json::Value>(line.trim())
        .ok()
        .and_then(|v| v["plays"].as_array().cloned())
        .unwrap_or_default()
}

/// The runs of sound the listener heard after `from`: (start, end) of each stretch louder than
/// `loud`, a stretch ending at the first packet below it. Packets are 20 ms.
fn loud_runs(heard: &[Heard], loud: f32) -> Vec<(Instant, Instant, f32)> {
    let mut runs = Vec::new();
    let mut cur: Option<(Instant, Instant, usize, usize)> = None;
    for h in heard {
        if h.rms >= loud {
            cur = Some(match cur {
                Some((a, _, n, t)) => (a, h.at, n + 1, t + usize::from(h.tone > 0.8)),
                None => (h.at, h.at, 1, usize::from(h.tone > 0.8)),
            });
        } else if let Some((a, b, n, t)) = cur.take() {
            runs.push((a, b, t as f32 / n as f32));
        }
    }
    if let Some((a, b, n, t)) = cur {
        runs.push((a, b, t as f32 / n as f32));
    }
    runs
}

/// Wait until the listener has heard sound after packet `from` (up to a minute: the delay and
/// the listener server's buffer), then 3 s of quiet: everything in flight has arrived.
fn heard_then_quiet(heard: &Mutex<Vec<Heard>>, from: usize) {
    wait("sound in the listener stream", 60, || {
        heard.lock().unwrap()[from..]
            .iter()
            .any(|h| h.rms >= 0.01)
            .then_some(())
    });
    wait_quiet(heard, Duration::from_secs(3), Duration::from_secs(120));
}

/// Wait until the listener has heard `quiet` of silence in a row (what was in flight through
/// the delay, playout and the listener server has passed).
fn wait_quiet(heard: &Mutex<Vec<Heard>>, quiet: Duration, limit: Duration) {
    let t0 = Instant::now();
    loop {
        let calm = {
            let h = heard.lock().unwrap();
            let last_loud = h.iter().rev().find(|h| h.rms >= 0.001).map(|h| h.at);
            let newest = h.last().map(|h| h.at);
            match (last_loud, newest) {
                (Some(l), Some(n)) => n.duration_since(l) >= quiet,
                (None, Some(_)) => true,
                _ => false,
            }
        };
        if calm {
            return;
        }
        assert!(t0.elapsed() < limit, "the listener stream never went quiet");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The loudest packet the listener heard after `from`, until `until` after `at`.
fn loudest_after(heard: &Mutex<Vec<Heard>>, from: usize, at: Instant, until: Duration) -> f32 {
    heard.lock().unwrap()[from..]
        .iter()
        .filter(|h| h.at >= at && h.at < at + until)
        .map(|h| h.rms)
        .fold(0.0, f32::max)
}

fn wait<T>(what: &str, secs: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn cart_id(cat: &serde_json::Value, demo: &str) -> String {
    cat["carts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["origin"] == format!("demo:{demo}"))
        .unwrap_or_else(|| panic!("no demo cart {demo}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Start the control plane (the release build) on the stack, with the demo pack as its banks.
/// `poll_ms` is how often it asks the desk; `None` leaves the station's default (250 ms).
fn control_plane(
    run: &std::path::Path,
    bin: &str,
    port: &str,
    poll_ms: Option<u64>,
) -> (Kill, Api) {
    let pack = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/carts-demo");
    let config = run.join("control.toml");
    let poll = poll_ms.map_or(String::new(), |ms| format!("poll_ms = {ms}\n"));
    std::fs::write(
        &config,
        format!(
            "[station]\nid = \"{STATION}\"\nname = \"Kettle FM\"\n\n[ports]\ncontrol = {port}\n\n\
             [desk]\nsocket = \"{sock}\"\n{poll}\n\
             [carts]\nmedia_dir = \"{media}\"\ndemo_pack = \"{pack}\"\nworker = \"{bin}\"\n\n\
             [log]\nformat = \"json\"\n",
            sock = run.join("sock/desk.sock").display(),
            media = run.join("carts").display(),
        ),
    )
    .unwrap();
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(run.join("control.log"))
        .unwrap();
    let control = Kill(
        Command::new(bin)
            .args(["--config", config.to_str().unwrap(), "serve"])
            .env(
                "WEAVESIGNAL_DATABASE_URL",
                env("WEAVESIGNAL_TEST_DATABASE_URL"),
            )
            .env("WEAVESIGNAL_CONTROL_ADMIN_TOKEN", ADMIN)
            .env_remove("RUST_LOG")
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap(),
    );
    let api = Api {
        base: format!("http://127.0.0.1:{port}"),
        agent: ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build()
            .into(),
    };
    (control, api)
}

#[test]
#[ignore = "needs the stack: tests/carts/run-carts.sh"]
fn carts_fire_into_the_listener_stream() {
    // Only the stack script sets this: an `--ignored` run elsewhere (just test-db) skips it.
    if std::env::var("WEAVESIGNAL_CARTS_STACK").is_err() {
        eprintln!("skipped: run tests/carts/run-carts.sh");
        return;
    }
    let run = std::path::PathBuf::from(env("WEAVESIGNAL_CARTS_RUN"));
    let bin = env("WEAVESIGNAL_CONTROL_BIN");
    let port = env("WEAVESIGNAL_CARTS_CONTROL_PORT");
    let (_control, api) = control_plane(&run, &bin, &port, Some(100));

    // The demo pack loads through the media worker at first start: 50 carts in 4 banks.
    let loading = Instant::now();
    let cat = wait("the demo pack", 300, || {
        let view = api.get("/api/v1/studio")?;
        let cat = api.get("/api/v1/carts")?;
        (view["carts"]["importing"].is_null()
            && view["carts"]["desk"] == true
            && cat["carts"].as_array()?.len() == 50)
            .then_some(cat)
    });
    let pack_s = loading.elapsed().as_secs_f64();
    eprintln!("demo pack loaded in {pack_s:.1} s");
    assert_eq!(cat["banks"].as_array().unwrap().len(), 4);
    assert!(
        cat["carts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["missing"] == false)
    );
    let lufs: Vec<f64> = cat["carts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["loudness_lufs"].as_f64().unwrap() + c["gain_db"].as_f64().unwrap())
        .collect();
    // A new station's target (1.3.3): its settings set none and its database is new.
    let target = cat["loudness_lufs"].as_f64().unwrap();
    assert_eq!(
        target, -16.0,
        "a new station's carts are brought to -16 LUFS"
    );
    let at_target = lufs.iter().filter(|l| (**l - target).abs() < 0.1).count();
    eprintln!("{at_target} of 50 carts sound at {target} LUFS; the rest are held under -1 dBTP");

    // A listener, from now on.
    let heard = Arc::new(Mutex::new(Vec::<Heard>::new()));
    let h = heard.clone();
    let url = env("WEAVESIGNAL_CARTS_LISTENER_URL");
    std::thread::spawn(move || listen(&url, h));
    wait("the listener's first audio", 30, || {
        (heard.lock().unwrap().len() > 100).then_some(())
    });
    // Let the listener's burst of past (silent) audio pass.
    std::thread::sleep(Duration::from_secs(2));
    let quiet = heard.lock().unwrap().iter().all(|h| h.rms < 0.001);
    assert!(quiet, "the programme is silent before any cart fires");

    // The 1 kHz bleep: fire it as its key does, and find it in the stream.
    let bleep = cart_id(&cat, "bleep-1");
    let before = heard.lock().unwrap().len();
    let pressed = Instant::now();
    let (code, view) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "toggle", "cart": bleep}),
    );
    let answered = pressed.elapsed();
    assert_eq!(code, 200, "{view}");
    assert_eq!(view["carts"]["sounding"][0]["cart"], bleep.as_str());
    // The desk's own share: ask it until its player has started; the key's time less the
    // player's elapsed time is when the sound entered the desk's mix.
    let sock = run.join("sock/desk.sock");
    let desk_start = wait("the desk to start the bleep", 5, || {
        let st = desk_status(&sock)?;
        let s = st["carts"]["sounding"]
            .as_array()?
            .iter()
            .find(|s| s["cart"] == bleep.as_str())?
            .clone();
        let elapsed = s["elapsed_ms"].as_u64()?;
        (elapsed > 0).then(|| {
            pressed
                .elapsed()
                .saturating_sub(Duration::from_millis(elapsed))
        })
    });
    let delay_ms = desk_status(&sock).unwrap()["delay"]["delay_ms"]
        .as_u64()
        .unwrap();
    let onset = wait("the bleep in the listener stream", 40, || {
        heard.lock().unwrap()[before..]
            .iter()
            .find(|h| h.rms > 0.01)
            .copied()
    });
    let latency = onset.at.duration_since(pressed);
    // It is the bleep: a 1 kHz tone, about 0.9 s of it.
    std::thread::sleep(Duration::from_secs(3));
    let (tone_packets, loud_samples) = {
        let all = heard.lock().unwrap();
        let loud: Vec<&Heard> = all[before..].iter().filter(|h| h.rms > 0.01).collect();
        let tonal = loud.iter().filter(|h| h.tone > 0.8).count();
        (tonal as f64 / loud.len() as f64, loud.len() as u64 * 960)
    };
    eprintln!(
        "bleep: HTTP answer {answered:?}; heard in the stream {latency:?} after the key; \
         {:.2} s loud, {:.0} % of it a 1 kHz tone",
        loud_samples as f64 / 48_000.0,
        tone_packets * 100.0
    );
    assert!(tone_packets > 0.8, "the sound heard is the 1 kHz bleep");
    assert!((0.6..1.3).contains(&(loud_samples as f64 / 48_000.0)));
    assert!(answered < Duration::from_millis(500));

    eprintln!(
        "the desk started the bleep {desk_start:?} after the key; the delay holds {delay_ms} ms; \
         the rest, {:?}, is playout, the listener server's buffer and the stream",
        latency
            .saturating_sub(desk_start)
            .saturating_sub(Duration::from_millis(delay_ms))
    );

    // A bed loops and keeps sounding; a sweeper ducks it, and it comes back after.
    let bed = cart_id(&cat, "bed-1");
    let whoosh = cart_id(&cat, "whoosh-1");
    let (code, _) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "toggle", "cart": bed}),
    );
    assert_eq!(code, 200);
    std::thread::sleep(Duration::from_millis(500));
    let view = api.get("/api/v1/studio").unwrap();
    assert_eq!(view["carts"]["ducked"], false, "{}", view["carts"]);
    let (code, _) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "toggle", "cart": whoosh}),
    );
    assert_eq!(code, 200);
    wait("the beds to duck under the sweeper", 3, || {
        (api.get("/api/v1/studio")?["carts"]["ducked"] == true).then_some(())
    });
    wait("the beds to come back after the sweeper", 10, || {
        (api.get("/api/v1/studio")?["carts"]["ducked"] == false).then_some(())
    });
    let view = api.get("/api/v1/studio").unwrap();
    let sounding = view["carts"]["sounding"].as_array().unwrap();
    assert_eq!(sounding.len(), 1, "only the bed sounds now");
    assert!(sounding[0]["ends_ms"].is_null(), "a bed has no end");
    // Space: the cart started last fades.
    let (code, _) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "stop_last"}),
    );
    assert_eq!(code, 200);
    wait("the bed to stop", 3, || {
        api.get("/api/v1/studio")?["carts"]["sounding"]
            .as_array()?
            .is_empty()
            .then_some(())
    });
    // Its tail through the delay and the stream (the bleep's own latency, nearly all of it
    // the delay and icecast.server's buffer), then quiet.
    std::thread::sleep(latency + Duration::from_secs(1));
    wait_quiet(&heard, Duration::from_secs(3), Duration::from_secs(90));
    // Whatever left the desk reaches the listener within the bleep's own latency.
    let watch = latency + Duration::from_secs(4);

    // A cued cart (⇧ and its key) is in the presenter's ear only: listeners never hear it.
    let before = heard.lock().unwrap().len();
    let cued_at = Instant::now();
    let (code, view) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "cue", "cart": bleep}),
    );
    assert_eq!(code, 200, "{view}");
    assert_eq!(view["carts"]["sounding"][0]["cue"], true);
    std::thread::sleep(watch);
    let cue_heard = loudest_after(&heard, before, cued_at, Duration::from_secs(60));
    eprintln!("cued bleep: loudest packet at the listener {cue_heard:.5} RMS");
    assert!(
        cue_heard < 0.001,
        "listeners heard a cued cart: {cue_heard}"
    );

    // A cart fired on air and dumped from the delay before it airs never reaches listeners.
    wait("the delay to be full", 30, || {
        (desk_status(&sock)?["delay"]["rebuilding"] == false).then_some(())
    });
    let before = heard.lock().unwrap().len();
    let fired_at = Instant::now();
    let (code, _) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "fire", "cart": bleep}),
    );
    assert_eq!(code, 200);
    std::thread::sleep(Duration::from_millis(1_400));
    let (code, body) = api.post("/api/v1/desk/commands", serde_json::json!({"op": "dump"}));
    assert_eq!(code, 200, "the dump: {body}");
    std::thread::sleep(watch);
    let dumped_heard = loudest_after(&heard, before, fired_at, Duration::from_secs(60));
    let plays = desk_status(&sock).unwrap()["carts"]["play_seq"].clone();
    eprintln!(
        "dumped bleep: loudest packet at the listener {dumped_heard:.5} RMS; desk play events {plays}"
    );
    let flowing = heard.lock().unwrap()[before..].len();
    assert!(
        flowing > 250,
        "the stream stopped after the dump: {flowing} packets"
    );
    assert!(
        dumped_heard < 0.001,
        "listeners heard a dumped cart: {dumped_heard}"
    );

    // FILE MISSING: a cart's file goes; the wall says so within its look at the disk, and the
    // key does nothing; the file back, the cart is back.
    let ding = cat["carts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["origin"] == "demo:ding-1")
        .unwrap()
        .clone();
    let file = run.join("carts").join(ding["file"].as_str().unwrap());
    let aside = run.join("ding-aside.flac");
    std::fs::rename(&file, &aside).unwrap();
    wait("FILE MISSING", 10, || {
        let v = api.get("/api/v1/studio")?;
        v["carts"]["missing"]
            .as_array()?
            .iter()
            .any(|m| m == &ding["id"])
            .then_some(())
    });
    let (code, body) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "toggle", "cart": ding["id"]}),
    );
    assert_eq!(code, 409, "{body}");
    assert!(body["error"].as_str().unwrap().starts_with("FILE MISSING"));
    std::fs::rename(&aside, &file).unwrap();
    wait("the cart back", 10, || {
        let v = api.get("/api/v1/studio")?;
        v["carts"]["missing"].as_array()?.is_empty().then_some(())
    });

    let report = serde_json::json!({
        "demo_pack_load_s": pack_s,
        "carts_at_target": at_target,
        "fire_http_ms": answered.as_secs_f64() * 1000.0,
        "key_to_listener_stream_ms": latency.as_secs_f64() * 1000.0,
        "key_to_desk_start_ms": desk_start.as_secs_f64() * 1000.0,
        "delay_ms": delay_ms,
        "cued_loudest_rms_at_listener": cue_heard,
        "dumped_loudest_rms_at_listener": dumped_heard,
        "bleep_tone_share": tone_packets,
    });
    eprintln!("{report}");
    if let Ok(path) = std::env::var("WEAVESIGNAL_CARTS_REPORT") {
        std::fs::write(path, report.to_string()).unwrap();
    }
}

/// Run after the wall's test (tests run in name order, one at a time): the DJ's playlist (1.4) on the real stack: the slot rule read from the schedule in the
/// database, play-through heard in the listener stream, the silence between rows measured over
/// many changes (ADR-0304 point 4, ADR-0306 point 4: over 0.5 s is shortened first, over 1 s
/// stops the release), and the list held when the show's slot ends under a playing row. The
/// control plane asks the desk at the station's default (250 ms), as a station does.
#[test]
#[ignore = "needs the stack: tests/carts/run-carts.sh"]
fn then_a_playlist_plays_through_into_the_listener_stream() {
    if std::env::var("WEAVESIGNAL_CARTS_STACK").is_err() {
        eprintln!("skipped: run tests/carts/run-carts.sh");
        return;
    }
    let run = std::path::PathBuf::from(env("WEAVESIGNAL_CARTS_RUN"));
    let bin = env("WEAVESIGNAL_CONTROL_BIN");
    let port = env("WEAVESIGNAL_CARTS_CONTROL_PORT");
    let (_control, api) = control_plane(&run, &bin, &port, None);
    let sock = run.join("sock/desk.sock");
    let cat = wait("the demo pack", 300, || {
        let view = api.get("/api/v1/studio")?;
        let cat = api.get("/api/v1/carts")?;
        (view["carts"]["importing"].is_null()
            && view["carts"]["desk"] == true
            && cat["carts"].as_array()?.len() == 50)
            .then_some(cat)
    });

    // A show on air in the schedule: an episode from a minute ago for an hour.
    let zone = jiff::tz::TimeZone::get("Europe/London").unwrap();
    let air_at = |from_now_s: i64| {
        (jiff::Timestamp::now() + jiff::SignedDuration::from_secs(from_now_s))
            .to_zoned(zone.clone())
            .to_string()
    };
    let (code, body) = api.send(
        "PUT",
        "/api/v1/shows/tea-break",
        serde_json::json!({"name": "Tea Break", "colour_slot": 2}),
    );
    assert_eq!(code, 200, "{body}");
    let (code, body) = api.send(
        "PUT",
        "/api/v1/shows/tea-break/series/1",
        serde_json::json!({}),
    );
    assert!((200..300).contains(&code), "{body}");
    let (code, body) = api.post(
        "/api/v1/shows/tea-break/series/1/episodes",
        serde_json::json!({"count": 1}),
    );
    assert_eq!(code, 201, "{body}");
    let (code, body) = api.send(
        "PATCH",
        "/api/v1/shows/tea-break/series/1/episodes/1",
        serde_json::json!({"air_at": air_at(-60), "minutes": 60}),
    );
    assert_eq!(code, 200, "{body}");
    wait("Tea Break on air by the schedule", 30, || {
        let v = api.get("/api/v1/studio")?;
        (v["step"]["show"]["slug"] == "tea-break" && v["step"]["on_air"] == true).then_some(())
    });

    // The station's list, playing through: a bleep (a 1 kHz tone), a whoosh, a bleep.
    let bleep = cart_id(&cat, "bleep-1");
    let whoosh = cart_id(&cat, "whoosh-2");
    let make = |name: &str, rows: &[&str]| -> String {
        let (code, made) = api.post(
            "/api/v1/playlists",
            serde_json::json!({"name": name, "play_through": true}),
        );
        assert_eq!(code, 201, "{made}");
        let id = made["id"].as_str().unwrap().to_owned();
        let version = made["catalogue"]["playlists"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == id.as_str())
            .unwrap()["version"]
            .clone();
        let rows: Vec<serde_json::Value> = rows
            .iter()
            .map(|c| serde_json::json!({"cart": c}))
            .collect();
        let (code, body) = api.send(
            "PUT",
            &format!("/api/v1/playlists/{id}"),
            serde_json::json!({"version": version, "name": name, "play_through": true, "rows": rows}),
        );
        assert_eq!(code, 200, "{body}");
        id
    };
    let three = make("Three rows", &[&bleep, &whoosh, &bleep]);
    let (code, body) = api.send(
        "PUT",
        "/api/v1/playlists/run",
        serde_json::json!({"playlist": three}),
    );
    assert_eq!(code, 200, "{body}");

    let heard = Arc::new(Mutex::new(Vec::<Heard>::new()));
    let h = heard.clone();
    let url = env("WEAVESIGNAL_CARTS_LISTENER_URL");
    std::thread::spawn(move || listen(&url, h));
    wait("the listener's first audio", 30, || {
        (heard.lock().unwrap().len() > 100).then_some(())
    });
    std::thread::sleep(Duration::from_secs(2));
    wait_quiet(&heard, Duration::from_secs(3), Duration::from_secs(90));

    let on_desk = |api: &Api| {
        api.get("/api/v1/studio")
            .map(|v| v["playlist"]["on_desk"].clone())
    };
    let before = heard.lock().unwrap().len();
    let plays_before = desk_plays(&sock).len();
    let (code, body) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "playlist_next"}),
    );
    assert_eq!(code, 200, "{body}");
    wait("the three rows to play through", 60, || {
        (on_desk(&api)?["state"] == "ended").then_some(())
    });
    // Through the delay and the listener server's buffer (the wall's test measures it, about
    // 18 s here), then quiet.
    heard_then_quiet(&heard, before);
    let runs = loud_runs(&heard.lock().unwrap()[before..], 0.01);
    eprintln!(
        "three rows: {} runs of sound heard: {:?}",
        runs.len(),
        runs.iter()
            .map(|(a, b, t)| (b.duration_since(*a).as_millis(), (t * 100.0) as u32))
            .collect::<Vec<_>>()
    );
    // A bleep (tonal), the whoosh (not), a bleep, in that order. The whoosh may break into
    // more than one run of sound; the bleeps are one each.
    let tonal: Vec<usize> = runs
        .iter()
        .enumerate()
        .filter(|(_, r)| r.2 > 0.8)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(tonal.len(), 2, "two bleeps heard: {runs:?}");
    assert_eq!(tonal[0], 0, "the first row heard first");
    assert_eq!(
        *tonal.last().unwrap(),
        runs.len() - 1,
        "the third row heard last"
    );
    assert!(
        tonal[1] - tonal[0] >= 2,
        "the whoosh between them: {runs:?}"
    );
    let plays: Vec<serde_json::Value> = desk_plays(&sock)[plays_before..].to_vec();
    let fired: Vec<&str> = plays
        .iter()
        .filter(|e| e["event"] == "fired")
        .map(|e| e["cart"].as_str().unwrap())
        .collect();
    assert_eq!(fired, [bleep.as_str(), whoosh.as_str(), bleep.as_str()]);

    // The silence between rows, over many changes: a list of bleeps playing through. At the
    // desk: a row's start less the end of the row before (the control plane hears of the end
    // at its next look at the desk, then starts the next). In the stream: the quiet between
    // two bleeps less the bleep's own quiet (its file's length less the sound heard of it).
    let rows = 16usize;
    let many = make("Many rows", &vec![bleep.as_str(); rows]);
    let (code, body) = api.send(
        "PUT",
        "/api/v1/playlists/run",
        serde_json::json!({"playlist": many}),
    );
    assert_eq!(code, 200, "{body}");
    let before = heard.lock().unwrap().len();
    let plays_before = desk_plays(&sock).len();
    let (code, body) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "playlist_next"}),
    );
    assert_eq!(code, 200, "{body}");
    wait("the bleeps to play through", 120, || {
        (on_desk(&api)?["state"] == "ended").then_some(())
    });
    heard_then_quiet(&heard, before);
    let plays: Vec<serde_json::Value> = desk_plays(&sock)[plays_before..].to_vec();
    let mut desk_gaps = Vec::new();
    let mut played = Vec::new();
    let mut last_end: Option<u64> = None;
    for e in &plays {
        let at = e["at_ms"].as_u64().unwrap();
        if e["event"] == "fired" {
            if let Some(end) = last_end.take() {
                desk_gaps.push(at.saturating_sub(end));
            }
        } else {
            assert_eq!(e["end"], "ran_out", "{e}");
            played.push(e["played_ms"].as_u64().unwrap_or(0));
            last_end = Some(at);
        }
    }
    assert_eq!(desk_gaps.len(), rows - 1, "{plays:?}");
    // In the stream: from the first bleep's onset to the last one's end, every 20 ms packet
    // below the threshold is quiet; the longest quiet stretch inside that span is the longest
    // silence heard between rows (the bleep's file has almost none of its own: a single bleep is
    // heard for about its whole length, above).
    let (span_ms, quiet_packets, longest_quiet_ms, loud_runs_n) = {
        let h = heard.lock().unwrap();
        let after = &h[before..];
        let first = after
            .iter()
            .position(|p| p.rms >= 0.01)
            .expect("the bleeps heard");
        let last = after.iter().rposition(|p| p.rms >= 0.01).unwrap();
        let span = &after[first..=last];
        let mut longest = 0usize;
        let mut cur = 0usize;
        let mut quiet = 0usize;
        for p in span {
            if p.rms < 0.01 {
                quiet += 1;
                cur += 1;
                longest = longest.max(cur);
            } else {
                cur = 0;
            }
        }
        (
            span.len() as u64 * 20,
            quiet,
            longest as u64 * 20,
            loud_runs(span, 0.01).len(),
        )
    };
    let file_ms = played.iter().sum::<u64>() as f64 / played.len() as f64;
    let stats = |v: &[f64]| {
        let mut s = v.to_vec();
        s.sort_by(f64::total_cmp);
        (
            s.iter().sum::<f64>() / s.len() as f64,
            s[s.len() / 2],
            s[s.len() - 1],
        )
    };
    let desk = stats(&desk_gaps.iter().map(|g| *g as f64).collect::<Vec<_>>());
    // The span against the bleeps' own lengths: what the stream holds beyond them, per change.
    let stream_mean = (span_ms as f64 - rows as f64 * file_ms) / (rows - 1) as f64;
    eprintln!(
        "silence between rows over {} changes: at the desk (a row's start less the end of the one \
         before, as the desk timed them) mean {:.0} ms, median {:.0}, max {:.0} ({desk_gaps:?}); in \
         the stream: {rows} bleeps of {file_ms:.0} ms span {span_ms} ms, so {stream_mean:.0} ms a \
         change on average; {quiet_packets} quiet 20 ms packets in the span, the longest quiet \
         stretch {longest_quiet_ms} ms, {loud_runs_n} separate runs of sound",
        rows - 1,
        desk.0,
        desk.1,
        desk.2,
    );
    // The same at the desk with rows of unequal lengths, none a multiple of the 250 ms the control
    // plane asks the desk at, so the ends fall at every phase of its look (the bleeps, all 1.00 s,
    // could keep one phase).
    let mixed_carts: Vec<String> = ["ding-1", "buzzer-1", "boing-1", "whoosh-2", "rimshot-1"]
        .iter()
        .map(|d| cart_id(&cat, d))
        .collect();
    let mixed_rows: Vec<&str> = (0..15).map(|i| mixed_carts[i % 5].as_str()).collect();
    let mixed = make("Mixed rows", &mixed_rows);
    let (code, body) = api.send(
        "PUT",
        "/api/v1/playlists/run",
        serde_json::json!({"playlist": mixed}),
    );
    assert_eq!(code, 200, "{body}");
    let plays_before = desk_plays(&sock).len();
    let (code, body) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "playlist_next"}),
    );
    assert_eq!(code, 200, "{body}");
    wait("the mixed rows to play through", 120, || {
        (on_desk(&api)?["state"] == "ended").then_some(())
    });
    std::thread::sleep(Duration::from_secs(1));
    let mut mixed_gaps = Vec::new();
    let mut last_end: Option<u64> = None;
    for e in &desk_plays(&sock)[plays_before..] {
        let at = e["at_ms"].as_u64().unwrap();
        if e["event"] == "fired" {
            if let Some(end) = last_end.take() {
                mixed_gaps.push(at.saturating_sub(end));
            }
        } else {
            assert_eq!(e["end"], "ran_out", "{e}");
            last_end = Some(at);
        }
    }
    assert_eq!(mixed_gaps.len(), 14, "{mixed_gaps:?}");
    let mixed_stats = stats(&mixed_gaps.iter().map(|g| *g as f64).collect::<Vec<_>>());
    eprintln!(
        "rows of unequal lengths, 14 changes, at the desk: mean {:.0} ms, median {:.0}, max {:.0} ({mixed_gaps:?})",
        mixed_stats.0, mixed_stats.1, mixed_stats.2
    );

    // The slot ends under a playing row: the episode moved so that it ended a moment ago. When
    // the row runs out, nothing follows and the list is HELD: the schedule's own rule, read at
    // that moment from the database.
    let slot = make("Slot end", &[&bleep, &bleep]);
    let (code, body) = api.send(
        "PUT",
        "/api/v1/playlists/run",
        serde_json::json!({"playlist": slot}),
    );
    assert_eq!(code, 200, "{body}");
    let plays_before = desk_plays(&sock).len();
    let (code, body) = api.post(
        "/api/v1/carts/commands",
        serde_json::json!({"op": "playlist_next"}),
    );
    assert_eq!(code, 200, "{body}");
    let (code, body) = api.send(
        "PATCH",
        "/api/v1/shows/tea-break/series/1/episodes/1",
        serde_json::json!({"air_at": air_at(-3_660), "minutes": 60}),
    );
    assert_eq!(code, 200, "{body}");
    let held = wait("the list held at the slot's end", 20, || {
        let d = on_desk(&api)?;
        (d["state"] == "held").then(|| d["held"].as_str().unwrap_or("").to_owned())
    });
    eprintln!("slot ended under a row: {held}");
    assert!(held.contains("time has ended"), "{held}");
    std::thread::sleep(Duration::from_secs(2));
    let fired = desk_plays(&sock)[plays_before..]
        .iter()
        .filter(|e| e["event"] == "fired")
        .count();
    assert_eq!(fired, 1, "nothing followed the row once the slot had ended");

    let report = serde_json::json!({
        "rows_heard_in_order": true,
        "changes": rows - 1,
        "desk_gap_ms": {"mean": desk.0, "median": desk.1, "max": desk.2, "all": desk_gaps},
        "mixed_desk_gap_ms": {"mean": mixed_stats.0, "median": mixed_stats.1, "max": mixed_stats.2, "all": mixed_gaps},
        "stream": {"span_ms": span_ms, "bleep_ms": file_ms, "per_change_ms": stream_mean,
                   "quiet_packets": quiet_packets, "longest_quiet_ms": longest_quiet_ms,
                   "loud_runs": loud_runs_n},
        "slot_end_held": held,
    });
    eprintln!("{report}");
    std::fs::write(run.join("playlists-report.json"), report.to_string()).unwrap();
    assert!(
        desk.2 <= 1_000.0 && mixed_stats.2 <= 1_000.0 && longest_quiet_ms <= 1_000,
        "a silence between rows over 1 s: stop and ask (ADR-0306 point 4): {report}"
    );
}
