// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The Library tab's routes and publishing an episode as a podcast (1.5) through the control
//! plane, against a real PostgreSQL and the real media worker (this crate's binary): a track
//! uploaded without its words takes them from its tags, the list's search and filters, a change
//! of words and switch, listening with ranges and a ticket, who may do what; an aired episode
//! published from an MP3, replaced by an M4A, held back while keyed, refused with callers where
//! nothing is kept, taken down when the time callers agreed to ends, and unpublished. Ignored
//! unless asked for (`just test-db`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use weavesignal_control::app::{AppState, RoomState, router};
use weavesignal_control::carts::CartsLink;
use weavesignal_control::config::{CartsConfig, JoinConfig, PublishingConfig, RoomConfig};
use weavesignal_control::desk::DeskClient;
use weavesignal_control::hub::Hub;
use weavesignal_control::shows::{self, ShowsState};
use weavesignal_control::studio::Studio;
use weavesignal_model::staff::Role;
use weavesignal_model::{Station, StationId, ensure_station};
use weavesignal_proto::Keys;

const ADMIN: &str = "library-db-test";

struct Plane {
    app: Router,
    /// The shows' routes again, over the same station, with `publishing.listen_public` on.
    shows_public: Router,
    pool: sqlx::PgPool,
    station: Station,
    staff: Arc<weavesignal_control::staff::Staff>,
    library: PathBuf,
    episodes: PathBuf,
}

async fn send_raw(
    app: &Router,
    bearer: Option<&str>,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Body,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(b) = bearer {
        req = req.header(header::AUTHORIZATION, format!("Bearer {b}"));
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let (parts, body) = res.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes().to_vec();
    (parts.status, parts.headers, bytes)
}

async fn send(
    app: &Router,
    bearer: Option<&str>,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Value) {
    let b = if body.is_null() {
        Body::empty()
    } else {
        Body::from(body.to_string())
    };
    let (code, _, bytes) = send_raw(
        app,
        bearer,
        method,
        uri,
        &[("content-type", "application/json")],
        b,
    )
    .await;
    (code, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn upload(
    app: &Router,
    bearer: &str,
    method: &str,
    uri: &str,
    file: Vec<u8>,
) -> (StatusCode, Value) {
    let len = file.len().to_string();
    let (code, _, bytes) = send_raw(
        app,
        Some(bearer),
        method,
        uri,
        &[("content-length", len.as_str())],
        Body::from(file),
    )
    .await;
    (code, serde_json::from_slice(&bytes).unwrap_or_default())
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The station, with `publishing.listen_public` as given for the library and the main router's
/// shows (the public address being `https://kettle.example`).
async fn plane(listen_public: bool) -> Plane {
    let url =
        std::env::var("WEAVESIGNAL_TEST_DATABASE_URL").expect("WEAVESIGNAL_TEST_DATABASE_URL");
    let pool = sqlx::PgPool::connect(&url).await.expect("connect");
    let station = ensure_station(
        &pool,
        &Station::new(StationId::new_random(), "Kettle FM").unwrap(),
    )
    .await
    .unwrap();
    let staff = Arc::new(weavesignal_control::staff::Staff::new(Some(pool.clone())));
    staff.restore(station.id).await;
    let carts = CartsConfig {
        worker: Some(env!("CARGO_BIN_EXE_weavesignal-control").into()),
        ..CartsConfig::default()
    };
    let hub = Hub::new(
        &station.name,
        Studio::default(),
        DeskClient::new(None),
        None,
        Duration::from_millis(250),
        CartsLink::new(carts, Some((pool.clone(), station.id))),
    );
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("library-{}", uuid::Uuid::new_v4()));
    let (library, episodes) = (dir.join("library"), dir.join("episodes"));
    std::fs::create_dir_all(&library).unwrap();
    std::fs::create_dir_all(&episodes).unwrap();
    let state = Arc::new(AppState {
        station: station.clone(),
        db: Some(pool.clone()),
        room: Some(RoomState {
            config: RoomConfig::default(),
            keys: Keys {
                api_key: "weavesignal".into(),
                api_secret: "check-only-check-only-check-only-0".into(),
            },
        }),
        admin_token: Some(ADMIN.into()),
        staff: staff.clone(),
        hub,
        join: JoinConfig::default(),
        video: Default::default(),
        joins: Default::default(),
        turn_tls_port: 5349,
        steering: Default::default(),
    });
    let onair = weavesignal_control::onair::OnAir::new(
        station.id,
        pool.clone(),
        weavesignal_control::onair::Links {
            playout: weavesignal_control::playout::PlayoutClient::new(None),
            listeners: weavesignal_control::playout::PlayoutClient::new(None),
            status_url: String::new(),
            library_dir: library.clone(),
            logger_dir: PathBuf::from("/nonexistent"),
            listener_delay: Duration::ZERO,
            library_lufs: -16.0,
            library_max_seconds: 600.0,
            library_min_free_mb: 0,
            listen_base: if listen_public {
                "https://kettle.example".into()
            } else {
                String::new()
            },
        },
        &state.hub,
    );
    state.hub.onair.set(onair).ok().unwrap();
    let shows_state = |listen_public: bool| {
        Arc::new(ShowsState {
            station: station.clone(),
            db: Some(pool.clone()),
            admin_token: Some(ADMIN.into()),
            staff: staff.clone(),
            publishing: PublishingConfig {
                public_url: "https://kettle.example".into(),
                place: "Dunfermline".into(),
                owner_email: "podcasts@kettle.example".into(),
                copyright: "2026 Kettle FM".into(),
                cards_dir: dir.join("cards"),
                episodes_dir: episodes.clone(),
                listen_public,
                ..PublishingConfig::default()
            },
            zone: Arc::new(weavesignal_control::zone::StationZone::new("Europe/London")),
            live: None,
            hub: Some(state.hub.clone()),
            video: None,
        })
    };
    let app = router(state.clone()).merge(shows::router(shows_state(listen_public)));
    let shows_public = shows::router(shows_state(true));
    Plane {
        app,
        shows_public,
        pool,
        station,
        staff,
        library,
        episodes,
    }
}

/// A signed-in member of staff: their account's id and session token.
async fn staff_member(p: &Plane, username: &str, name: &str, role: Role) -> (uuid::Uuid, String) {
    let account = weavesignal_model::staff::create_account(
        &p.pool,
        p.station.id,
        username,
        name,
        role,
        &weavesignal_model::staff::hash_password("a long enough phrase").unwrap(),
    )
    .await
    .unwrap();
    let token = weavesignal_model::staff::new_token();
    weavesignal_model::staff::create_session(
        &p.pool,
        p.station.id,
        account.id,
        &weavesignal_model::staff::token_hash(&token),
        weavesignal_control::hub::now_ms() + 3_600_000,
    )
    .await
    .unwrap();
    p.staff.restore(p.station.id).await;
    (account.id, token)
}

fn sine(secs: f64) -> Vec<u8> {
    weavesignal_media::wav_sine(48_000, 2, secs, 440.0, 0.3)
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn the_library_lists_changes_and_plays_its_tracks_to_staff_only() {
    // With `publishing.listen_public` on: Listen's ticket is a whole address on the public one.
    let p = plane(true).await;
    let (_, producer) = staff_member(&p, "shona", "Shona Campbell", Role::Producer).await;
    let (_, presenter) = staff_member(&p, "eilidh", "Eilidh Fraser-MacLeod", Role::Presenter).await;
    let (_, screener) = staff_member(&p, "moira", "Moira Ross", Role::Screener).await;

    // A file with no tags and no words: nothing kept, and the refusal says so by its kind.
    let (code, body) = upload(
        &p.app,
        &producer,
        "PUT",
        "/api/v1/library/tracks?category=gold",
        sine(3.0),
    )
    .await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["kind"], "needs-details");
    let left: Vec<_> = std::fs::read_dir(&p.library).unwrap().collect();
    assert!(left.is_empty(), "nothing kept: {left:?}");

    // An MP3 whose tags carry a title and an artist: added without them, by its tags.
    let tagged = p.library.parent().unwrap().join("tagged.mp3");
    std::fs::copy(root().join("crates/feeds/tests/fixtures/tone.mp3"), &tagged).unwrap();
    let art = std::fs::read(root().join("assets/stills-demo/kettle-fm.png")).ok();
    let wrote = art.as_ref().map(|art| {
        weavesignal_feeds::tags::write(
            &tagged,
            &weavesignal_feeds::tags::EpisodeTags {
                title: "Harbour Road".into(),
                show: "Firth Lights".into(),
                hosts: vec!["Firth Lights".into()],
                station: "Kettle FM".into(),
                series: None,
                episode: None,
                date: None,
                description: String::new(),
                copyright: None,
                url: None,
            },
            art,
        )
    });
    let read = weavesignal_feeds::tags::read(&tagged).unwrap();
    let (code, body) = upload(
        &p.app,
        &producer,
        "PUT",
        "/api/v1/library/tracks?category=gold",
        std::fs::read(&tagged).unwrap(),
    )
    .await;
    if matches!(wrote, Some(Ok(()))) && read.title.is_some() && read.artist.is_some() {
        assert_eq!(code, StatusCode::CREATED, "{body}");
        assert_eq!(body["title"].as_str(), read.title.as_deref());
        assert_eq!(body["artist"].as_str(), read.artist.as_deref());
        assert_eq!(body["added_by"], "Shona Campbell");
    } else {
        // No way to tag here: the words are sent instead.
        assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    // Two more with their words: one long, one short, in two categories.
    let (code, long) = upload(
        &p.app,
        ADMIN,
        "PUT",
        "/api/v1/library/tracks?category=gold&title=Loch%20Lomond&artist=Iain%20Stewart",
        sine(70.0),
    )
    .await;
    assert_eq!(code, StatusCode::CREATED, "{long}");
    assert_eq!(long["added_by"], "station key");
    assert!(long["added_ms"].as_i64().unwrap() > 0);
    let (code, short) = upload(
        &p.app,
        &producer,
        "PUT",
        "/api/v1/library/tracks?category=idents&title=Kettle%20ident&artist=Kettle%20FM",
        sine(5.0),
    )
    .await;
    assert_eq!(code, StatusCode::CREATED, "{short}");
    // A presenter and a screener may not add.
    let (code, _) = upload(
        &p.app,
        &presenter,
        "PUT",
        "/api/v1/library/tracks?category=gold&title=A&artist=B",
        sine(2.0),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // The list: filters, search, sort, pages and totals; a presenter sees it, a screener not.
    let (code, all) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks",
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{all}");
    let n = all["all"].as_u64().unwrap();
    assert!(n >= 2, "{all}");
    let (code, _) = send(
        &p.app,
        Some(&screener),
        "GET",
        "/api/v1/library/tracks",
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (_, idents) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?category=idents",
        Value::Null,
    )
    .await;
    assert_eq!(idents["matching"], 1);
    assert_eq!(idents["tracks"][0]["title"], "Kettle ident");
    let (_, longs) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?length=mid",
        Value::Null,
    )
    .await;
    assert_eq!(longs["matching"], 1, "{longs}");
    let (_, found) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?q=loch%20STEW",
        Value::Null,
    )
    .await;
    assert_eq!(found["matching"], 1);
    let (_, page) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?sort=length&limit=1",
        Value::Null,
    )
    .await;
    assert_eq!(page["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(page["matching"].as_u64(), Some(n));
    let (_, all) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?sort=length",
        Value::Null,
    )
    .await;
    let lengths: Vec<i64> = all["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["duration_ms"].as_i64().unwrap())
        .collect();
    assert!(
        lengths.windows(2).all(|w| w[0] <= w[1]),
        "shortest first: {lengths:?}"
    );
    assert_eq!(
        page["tracks"][0]["id"], all["tracks"][0]["id"],
        "a page of the same order"
    );
    let (code, _) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?length=huge",
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);

    // A change of words keeps the plan; a switch off replans; a presenter may not.
    let id = long["id"].as_str().unwrap();
    let (code, body) = send(
        &p.app,
        Some(&producer),
        "PATCH",
        &format!("/api/v1/library/tracks/{id}"),
        json!({"album": "Recovery", "enabled": false}),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["track"]["album"], "Recovery");
    assert_eq!(body["track"]["enabled"], false);
    assert_eq!(body["replanned"], true);
    let (code, _) = send(
        &p.app,
        Some(&presenter),
        "PATCH",
        &format!("/api/v1/library/tracks/{id}"),
        json!({"enabled": true}),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (_, off) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/tracks?playing=off",
        Value::Null,
    )
    .await;
    assert_eq!(off["matching"], 1);
    assert_eq!(off["switched_off"], 1);

    // Listening: the FLAC with ranges for staff; a screener and no bearer are refused; a ticket
    // opens that one file without a bearer.
    let audio = format!("/api/v1/library/tracks/{id}/audio");
    let (code, h, bytes) = send_raw(
        &p.app,
        Some(&presenter),
        "GET",
        &audio,
        &[("range", "bytes=0-99")],
        Body::empty(),
    )
    .await;
    assert_eq!(code, StatusCode::PARTIAL_CONTENT);
    assert_eq!(bytes.len(), 100);
    assert_eq!(&bytes[..4], b"fLaC");
    assert!(
        h[header::CONTENT_RANGE]
            .to_str()
            .unwrap()
            .starts_with("bytes 0-99/")
    );
    assert_eq!(h[header::CACHE_CONTROL], "private, no-store");
    let (code, _, _) = send_raw(&p.app, Some(&screener), "GET", &audio, &[], Body::empty()).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _, _) = send_raw(&p.app, None, "GET", &audio, &[], Body::empty()).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let (code, t) = send(
        &p.app,
        Some(&presenter),
        "POST",
        &format!("/api/v1/library/tracks/{id}/listen"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{t}");
    // `publishing.listen_public` (1.5): the whole address on the public address, which the
    // studio gives the audio element as it is; the station serves its path.
    let whole = t["path"].as_str().unwrap();
    let public = format!("https://kettle.example/api/v1/library/tracks/{id}/audio?ticket=");
    assert!(
        whole.starts_with(&public) && whole.len() == public.len() + 48,
        "the ticket is on the public address: {whole}"
    );
    let path = whole.strip_prefix("https://kettle.example").unwrap();
    // On the public address the ticket is the only credential: a wrong one, and none, open
    // nothing, and a wrong one says nothing of which tracks exist.
    for uri in [
        format!("/api/v1/library/tracks/{id}/audio?ticket=0000"),
        format!("/api/v1/library/tracks/{id}/audio?ticket="),
        format!(
            "/api/v1/library/tracks/{}/audio?ticket=0000",
            uuid::Uuid::new_v4()
        ),
    ] {
        let (code, _, bytes) = send_raw(&p.app, None, "GET", &uri, &[], Body::empty()).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED, "{uri}");
        assert!(!bytes.starts_with(b"fLaC"), "{uri}");
    }
    let (code, _, bytes) = send_raw(
        &p.app,
        None,
        "GET",
        path,
        &[("range", "bytes=0-3")],
        Body::empty(),
    )
    .await;
    assert_eq!(
        (code, &bytes[..]),
        (StatusCode::PARTIAL_CONTENT, &b"fLaC"[..])
    );
    let other = short["id"].as_str().unwrap();
    let ticket = path.split("ticket=").nth(1).unwrap();
    let (code, _, _) = send_raw(
        &p.app,
        None,
        "GET",
        &format!("/api/v1/library/tracks/{other}/audio?ticket={ticket}"),
        &[],
        Body::empty(),
    )
    .await;
    assert_eq!(
        code,
        StatusCode::UNAUTHORIZED,
        "a ticket opens its own file only"
    );
    let (code, _) = send(
        &p.app,
        Some(&screener),
        "POST",
        &format!("/api/v1/library/tracks/{id}/listen"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // Space and Play between shows.
    let (code, space) = send(
        &p.app,
        Some(&presenter),
        "GET",
        "/api/v1/library/space",
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{space}");
    assert!(space["used_bytes"].as_u64().unwrap() > 0);
    assert!(space["disk_bytes"].as_u64().unwrap() >= space["free_bytes"].as_u64().unwrap());
    let (code, _) = send(
        &p.app,
        Some(&producer),
        "PUT",
        "/api/v1/library/between-shows",
        json!({"categories": ["gold"]}),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "an admin's");
    let (code, b) = send(
        &p.app,
        Some(ADMIN),
        "PUT",
        "/api/v1/library/between-shows",
        json!({"categories": ["gold", "idents"]}),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{b}");
    assert_eq!(b["clock"], b["default_clock"]);
    assert_eq!(b["default_set_elsewhere"], false);
    let gold = b["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "gold")
        .unwrap();
    assert_eq!(gold["ticked"], true);
    assert_eq!(gold["clocks"], json!(["Between shows"]));

    // Delete: the file goes with the row.
    let file = p.library.join(long["file"].as_str().unwrap());
    assert!(file.exists());
    let (code, _) = send(
        &p.app,
        Some(&presenter),
        "DELETE",
        &format!("/api/v1/library/tracks/{id}"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _) = send(
        &p.app,
        Some(&producer),
        "DELETE",
        &format!("/api/v1/library/tracks/{id}"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, _, _) = send_raw(&p.app, Some(&presenter), "GET", &audio, &[], Body::empty()).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

/// The episode's routes.
fn ep(path: &str) -> String {
    format!("/api/v1/shows/saturday-night/series/3/episodes/14{path}")
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn an_aired_episode_is_published_replaced_held_back_taken_down_and_unpublished() {
    let p = plane(false).await;
    let (eilidh_id, eilidh) =
        staff_member(&p, "eilidh", "Eilidh Fraser-MacLeod", Role::Presenter).await;
    let (_, catriona) = staff_member(
        &p,
        "catriona",
        "Catriona MacKenzie-Buchanan",
        Role::Presenter,
    )
    .await;
    let (_, moira) = staff_member(&p, "moira", "Moira Ross", Role::Screener).await;
    let (code, body) = send(
        &p.app,
        Some(ADMIN),
        "PUT",
        "/api/v1/shows/saturday-night",
        json!({
            "name": "Saturday Night Kettle", "colour_slot": 3, "layout": "poster",
            "hosts": ["Eilidh Fraser-MacLeod"], "presenter_account": eilidh_id
        }),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let (code, body) = send(
        &p.app,
        Some(ADMIN),
        "PUT",
        "/api/v1/shows/saturday-night/series/3",
        json!({}),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    for _ in 0..14 {
        let (code, body) = send(
            &p.app,
            Some(ADMIN),
            "POST",
            "/api/v1/shows/saturday-night/series/3/episodes",
            json!({}),
        )
        .await;
        assert_eq!(code, StatusCode::CREATED, "{body}");
    }
    let (code, body) = send(
        &p.app,
        Some(ADMIN),
        "PATCH",
        &ep(""),
        json!({"title": "The Forth's lost ferries", "minutes": 60}),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let mp3 = std::fs::read(root().join("crates/feeds/tests/fixtures/tone.mp3")).unwrap();
    let m4a = std::fs::read(root().join("crates/feeds/tests/fixtures/tone.m4a")).unwrap();
    let opus = std::fs::read(root().join("assets/carts-demo/ding-1.opus")).unwrap();

    // Not aired: refused before the body, and said so.
    let (code, v) = send(&p.app, Some(&eilidh), "GET", &ep("/podcast"), Value::Null).await;
    assert_eq!(code, StatusCode::OK, "{v}");
    assert_eq!(
        (v["state"].as_str(), v["refusal"]["kind"].as_str()),
        (Some("not-aired"), Some("not-aired"))
    );
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=no"),
        mp3.clone(),
    )
    .await;
    assert_eq!(
        (code, v["kind"].as_str()),
        (StatusCode::CONFLICT, Some("not-aired")),
        "{v}"
    );
    let (code, body) = send(&p.app, Some(ADMIN), "POST", &ep("/air"), Value::Null).await;
    assert_eq!(code, StatusCode::OK, "{body}");

    // Who may: the show's presenter yes; another presenter sees but may not; a screener nothing.
    let (code, v) = send(&p.app, Some(&catriona), "GET", &ep("/podcast"), Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(
        (v["state"].as_str(), v["may_change"].as_bool()),
        (Some("not-published"), Some(false))
    );
    let (code, _) = upload(
        &p.app,
        &catriona,
        "PUT",
        &ep("/podcast?caller=no"),
        mp3.clone(),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _) = send(&p.app, Some(&moira), "GET", &ep("/podcast"), Value::Null).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // The caller question must be answered; under No retention a caller is refused.
    let (code, v) = upload(&p.app, &eilidh, "PUT", &ep("/podcast"), mp3.clone()).await;
    assert_eq!(
        (code, v["kind"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("caller-answer"))
    );
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=yes"),
        mp3.clone(),
    )
    .await;
    assert_eq!(
        (code, v["kind"].as_str()),
        (StatusCode::CONFLICT, Some("callers-not-kept")),
        "{v}"
    );
    // Not an MP3 or an M4A: refused, nothing kept.
    let (code, v) = upload(&p.app, &eilidh, "PUT", &ep("/podcast?caller=no"), sine(2.0)).await;
    assert_eq!(
        (code, v["kind"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("not-podcast")),
        "{v}"
    );
    assert_eq!(std::fs::read_dir(&p.episodes).unwrap().count(), 0);

    // Published from the MP3, with the tags and the card written in.
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=no"),
        mp3.clone(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{v}");
    assert_eq!(v["state"], "published");
    assert_eq!(v["enclosure"]["mime"], "audio/mpeg");
    assert_eq!(v["published_by"], "Eilidh Fraser-MacLeod");
    assert_eq!(v["caller_heard"], false);
    assert!(v["comes_down_ms"].is_null());
    let first = v["enclosure"]["file"].as_str().unwrap().to_owned();
    let back = weavesignal_feeds::tags::read(&p.episodes.join(&first)).unwrap();
    assert_eq!(back.title.as_deref(), Some("The Forth's lost ferries"));
    assert!(back.cover.is_some(), "the card is in it");
    let (code, _, xml) = send_raw(
        &p.app,
        None,
        "GET",
        "/feeds/saturday-night.xml",
        &[],
        Body::empty(),
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    assert!(
        String::from_utf8_lossy(&xml).contains(&first),
        "in the feed"
    );
    // The Opus copy beside it.
    let (code, v) = upload(&p.app, &eilidh, "PUT", &ep("/podcast/opus"), opus.clone()).await;
    assert_eq!(code, StatusCode::OK, "{v}");
    let first_opus = v["opus"]["file"].as_str().unwrap().to_owned();

    // Listening, with a ticket and ranges.
    let (code, t) = send(
        &p.app,
        Some(&catriona),
        "POST",
        &ep("/podcast/listen"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{t}");
    // `publishing.listen_public` off (the default): the path alone, as before.
    assert!(
        t["path"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{}?ticket=", ep("/podcast/audio"))),
        "{t}"
    );
    // On: the whole address on the public address, which serves the same path.
    let (code, tp) = send(
        &p.shows_public,
        Some(&catriona),
        "POST",
        &ep("/podcast/listen?file=opus"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{tp}");
    let whole = tp["path"].as_str().unwrap();
    let public = format!(
        "https://kettle.example{}?file=opus&ticket=",
        ep("/podcast/audio")
    );
    assert!(whole.starts_with(&public), "{whole}");
    let (code, _, bytes) = send_raw(
        &p.app,
        None,
        "GET",
        whole.strip_prefix("https://kettle.example").unwrap(),
        &[("range", "bytes=0-3")],
        Body::empty(),
    )
    .await;
    assert_eq!(
        (code, &bytes[..]),
        (StatusCode::PARTIAL_CONTENT, &b"OggS"[..])
    );
    // A wrong ticket opens nothing, and says nothing of which episodes exist: 401 for this
    // episode and for one that does not exist alike.
    for uri in [
        format!("{}?ticket=0000", ep("/podcast/audio")),
        "/api/v1/shows/saturday-night/series/3/episodes/99/podcast/audio?ticket=0000".to_owned(),
        "/api/v1/shows/no-such-show/series/1/episodes/1/podcast/audio?ticket=0000".to_owned(),
    ] {
        let (code, _, _) = send_raw(&p.app, None, "GET", &uri, &[], Body::empty()).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED, "{uri}");
    }
    let (code, h, bytes) = send_raw(
        &p.app,
        None,
        "GET",
        t["path"].as_str().unwrap(),
        &[("range", "bytes=0-9")],
        Body::empty(),
    )
    .await;
    assert_eq!((code, bytes.len()), (StatusCode::PARTIAL_CONTENT, 10));
    assert_eq!(h[header::CONTENT_TYPE], "audio/mpeg");
    let (code, _, _) = send_raw(
        &p.app,
        None,
        "GET",
        &ep("/podcast/audio"),
        &[],
        Body::empty(),
    )
    .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);

    // Replaced by an M4A: the old files are deleted once the new one is in.
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=no"),
        m4a.clone(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{v}");
    assert_eq!(v["enclosure"]["mime"], "audio/mp4");
    assert!(v["opus"].is_null());
    assert!(!p.episodes.join(&first).exists() && !p.episodes.join(&first_opus).exists());
    let second = v["enclosure"]["file"].as_str().unwrap().to_owned();

    // Keyed: held back; nothing new; the file stays, served to staff and to nobody else.
    weavesignal_model::listener_keys_db::set_access(
        &p.pool,
        p.station.id,
        &weavesignal_model::listener_keys_db::Access {
            show_id: show_id(&p).await,
            rule: "key".into(),
            opens_at_ms: None,
            slate: "announcement".into(),
            slate_note: String::new(),
            slate_cart: None,
            updated_ms: 0,
            updated_by: String::new(),
        },
        "Heather Douglas",
    )
    .await
    .unwrap();
    let (_, v) = send(&p.app, Some(&eilidh), "GET", &ep("/podcast"), Value::Null).await;
    assert_eq!(
        (v["state"].as_str(), v["refusal"]["kind"].as_str()),
        (Some("held-back"), Some("keyed"))
    );
    assert!(v["enclosure"].is_object());
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=no"),
        mp3.clone(),
    )
    .await;
    assert_eq!(
        (code, v["kind"].as_str()),
        (StatusCode::CONFLICT, Some("keyed"))
    );
    let (code, _, _) = send_raw(
        &p.app,
        None,
        "GET",
        &format!("/media/episodes/{second}"),
        &[],
        Body::empty(),
    )
    .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _, _) = send_raw(
        &p.app,
        Some(&eilidh),
        "GET",
        &ep("/podcast/audio"),
        &[],
        Body::empty(),
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    sqlx::query("DELETE FROM show_access WHERE station_id = $1")
        .bind(p.station.id.as_uuid())
        .execute(&p.pool)
        .await
        .unwrap();

    // A caller on air while it aired: counted, and kept even when their consent goes.
    let consent: (i64,) = sqlx::query_as(
        "INSERT INTO caller_consent (station_id, identity, name, topic, given_by, words, words_version, accepted_at)
         VALUES ($1, 'caller-ab12', 'Hamish', 'ferries', 'caller', 'You agree...', '0123456789abcdef', now())
         RETURNING id",
    )
    .bind(p.station.id.as_uuid())
    .fetch_one(&p.pool)
    .await
    .unwrap();
    weavesignal_model::retention::sync_on_air(&p.pool, p.station.id, &["caller-ab12".into()], 0)
        .await
        .unwrap();
    sqlx::query("DELETE FROM caller_consent WHERE id = $1")
        .bind(consent.0)
        .execute(&p.pool)
        .await
        .unwrap();
    let (_, v) = send(&p.app, Some(&eilidh), "GET", &ep("/podcast"), Value::Null).await;
    assert_eq!(v["callers_seen"], 1, "{v}");
    // Under No retention it cannot be published again, whatever is answered.
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=no"),
        mp3.clone(),
    )
    .await;
    assert_eq!(
        (code, v["kind"].as_str()),
        (StatusCode::CONFLICT, Some("callers-not-kept")),
        "{v}"
    );
    // Under UK, Ofcom-licensed, it may: with a caller, and a date it comes down.
    weavesignal_model::retention::save_setting(
        &p.pool,
        p.station.id,
        &weavesignal_model::retention::Setting {
            preset: "uk_ofcom".into(),
            ..weavesignal_model::retention::Setting::default()
        },
        "Heather Douglas",
    )
    .await
    .unwrap();
    let (code, v) = upload(
        &p.app,
        &eilidh,
        "PUT",
        &ep("/podcast?caller=no"),
        mp3.clone(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{v}");
    assert_eq!(v["caller_heard"], true, "the station saw a caller: {v}");
    let days = v["caller_days"].as_u64().unwrap();
    assert!(days > 0, "{v}");
    assert!(v["comes_down_ms"].as_i64().unwrap() > weavesignal_control::hub::now_ms() as i64);
    let third = v["enclosure"]["file"].as_str().unwrap().to_owned();
    assert!(!p.episodes.join(&second).exists());

    // Its time is up (aired that many days ago): taken down and deleted by the station.
    assert_eq!(
        weavesignal_control::podcast::take_down_due(&p.pool, p.station.id, &p.episodes)
            .await
            .unwrap(),
        0
    );
    sqlx::query("UPDATE episode SET aired_at = aired_at - make_interval(days => $2) WHERE station_id = $1 AND aired_at IS NOT NULL")
        .bind(p.station.id.as_uuid())
        .bind(days as i32 + 1)
        .execute(&p.pool)
        .await
        .unwrap();
    assert_eq!(
        weavesignal_control::podcast::take_down_due(&p.pool, p.station.id, &p.episodes)
            .await
            .unwrap(),
        1
    );
    let (_, v) = send(&p.app, Some(&eilidh), "GET", &ep("/podcast"), Value::Null).await;
    assert_eq!(v["state"], "taken-down", "{v}");
    assert_eq!(
        v["taken_down_reason"],
        "the time callers agreed to had ended"
    );
    assert!(!p.episodes.join(&third).exists());
    let (_, _, xml) = send_raw(
        &p.app,
        None,
        "GET",
        "/feeds/saturday-night.xml",
        &[],
        Body::empty(),
    )
    .await;
    assert!(
        !String::from_utf8_lossy(&xml).contains("<item>"),
        "out of the feed"
    );

    // Published again, then unpublished by its presenter: the file goes.
    let (code, v) = upload(&p.app, &eilidh, "PUT", &ep("/podcast?caller=yes"), m4a).await;
    assert_eq!(code, StatusCode::OK, "{v}");
    let fourth = v["enclosure"]["file"].as_str().unwrap().to_owned();
    let (code, _) = send(
        &p.app,
        Some(&catriona),
        "DELETE",
        &ep("/podcast"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, v) = send(
        &p.app,
        Some(&eilidh),
        "DELETE",
        &ep("/podcast"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{v}");
    assert_eq!(v["state"], "not-published");
    assert!(!p.episodes.join(&fourth).exists());
    let left: Vec<_> = std::fs::read_dir(&p.episodes)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(left.is_empty(), "nothing left behind: {left:?}");

    // A file attached through the older route before the episode aired has no caller answer;
    // a caller then on air counts, and it comes down with the period like any other. Switching
    // to No retention takes it down at the next sweep.
    let e13 = "/api/v1/shows/saturday-night/series/3/episodes/13";
    std::fs::copy(
        root().join("crates/feeds/tests/fixtures/tone.mp3"),
        p.episodes.join("older-route-e13.mp3"),
    )
    .unwrap();
    let (code, body) = send(
        &p.app,
        Some(ADMIN),
        "PUT",
        &format!("{e13}/files"),
        json!({"enclosure": "older-route-e13.mp3"}),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let (code, body) = send(
        &p.app,
        Some(ADMIN),
        "POST",
        &format!("{e13}/air"),
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    sqlx::query(
        "INSERT INTO caller_consent (station_id, identity, name, topic, given_by, words, words_version, accepted_at)
         VALUES ($1, 'caller-cd34', 'Hamish', 'ferries', 'caller', 'You agree...', '0123456789abcdef', now())",
    )
    .bind(p.station.id.as_uuid())
    .execute(&p.pool)
    .await
    .unwrap();
    weavesignal_model::retention::sync_on_air(&p.pool, p.station.id, &["caller-cd34".into()], 0)
        .await
        .unwrap();
    let (_, v) = send(
        &p.app,
        Some(&eilidh),
        "GET",
        &format!("{e13}/podcast"),
        Value::Null,
    )
    .await;
    assert_eq!(
        (v["state"].as_str(), v["caller_heard"].as_bool()),
        (Some("published"), Some(true)),
        "{v}"
    );
    weavesignal_model::retention::save_setting(
        &p.pool,
        p.station.id,
        &weavesignal_model::retention::Setting::default(),
        "Heather Douglas",
    )
    .await
    .unwrap();
    assert_eq!(
        weavesignal_control::podcast::take_down_due(&p.pool, p.station.id, &p.episodes)
            .await
            .unwrap(),
        1,
        "No retention: a published episode with a caller comes down"
    );
    assert!(!p.episodes.join("older-route-e13.mp3").exists());
}

async fn show_id(p: &Plane) -> uuid::Uuid {
    let (id,): (uuid::Uuid,) =
        sqlx::query_as("SELECT id FROM show WHERE station_id = $1 AND slug = 'saturday-night'")
            .bind(p.station.id.as_uuid())
            .fetch_one(&p.pool)
            .await
            .unwrap();
    id
}
