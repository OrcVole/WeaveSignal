// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The DJ's playlists' routes against a real PostgreSQL (1.4, migration 0076): who may make,
//! change and delete a station's list and a show's, a preparing window among them; a save at an
//! old version refused; whose carts a list may hold; a replaced sound staying in its rows and a
//! removed one leaving a REMOVED row; and an API token that changes the station's lists only,
//! through the gate as `serve` builds it. Ignored unless asked for (`just test-db`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use weavesignal_control::api::{Api, ApiConfig, layer};
use weavesignal_control::apikey::ApiKey;
use weavesignal_control::app::{AppState, router};
use weavesignal_control::carts::CartsLink;
use weavesignal_control::config::{CartsConfig, JoinConfig};
use weavesignal_control::desk::DeskClient;
use weavesignal_control::hub::Hub;
use weavesignal_control::staff::Staff;
use weavesignal_control::studio::Studio;
use weavesignal_model::carts::{self, Bank, Cart, CartMode};
use weavesignal_model::staff::{self, Role};
use weavesignal_model::{Station, StationId, ensure_station};

const KEY: &str = "playlists-db-test-station-key";
const TOKEN_KEY: &str = "0123456789abcdef0123456789abcdef";

struct Plane {
    app: Router,
    hub: Arc<Hub>,
    pool: sqlx::PgPool,
    station: Station,
    /// Each member of staff's session, by username.
    tokens: HashMap<&'static str, String>,
    /// The carts on the wall, by label.
    carts: HashMap<&'static str, Uuid>,
}

fn cart(bank: u8, slot: u8, label: &str, mode: CartMode) -> Cart {
    Cart {
        id: Uuid::new_v4(),
        bank,
        slot,
        label: label.into(),
        detail: "Firth Lights".into(),
        mode,
        file: Some(format!("{}.flac", Uuid::new_v4())),
        duration_ms: 222_000,
        gain_db: -6.0,
        loudness_lufs: Some(-10.0),
        true_peak_dbtp: Some(-1.0),
        ramp_ms: None,
        origin: "upload".into(),
        licence: String::new(),
        show: None,
    }
}

/// A station with four members of staff signed in (Finlay Grant presents Steeped, Eilidh
/// Fraser-MacLeod The Morning Kettle; Calum Robertson produces; Shona Campbell screens), a wall
/// with a station bank and each show's own, and the control plane as `serve` builds it.
async fn plane(name: &str) -> Plane {
    let url =
        std::env::var("WEAVESIGNAL_TEST_DATABASE_URL").expect("WEAVESIGNAL_TEST_DATABASE_URL");
    let pool = sqlx::PgPool::connect(&url).await.expect("connect");
    let station = ensure_station(&pool, &Station::new(StationId::new_random(), name).unwrap())
        .await
        .unwrap();
    let mut tokens = HashMap::new();
    let mut ids = HashMap::new();
    for (username, full, role) in [
        ("finlay", "Finlay Grant", Role::Presenter),
        ("eilidh", "Eilidh Fraser-MacLeod", Role::Presenter),
        ("calum", "Calum Robertson", Role::Producer),
        ("shona", "Shona Campbell", Role::Screener),
    ] {
        let account = staff::create_account(
            &pool,
            station.id,
            username,
            full,
            role,
            &staff::hash_password("a long enough phrase").unwrap(),
        )
        .await
        .unwrap();
        let token = staff::new_token();
        staff::create_session(
            &pool,
            station.id,
            account.id,
            &staff::token_hash(&token),
            weavesignal_control::hub::now_ms() + 3_600_000,
        )
        .await
        .unwrap();
        tokens.insert(username, token);
        ids.insert(username, account.id);
    }
    let mut shows = HashMap::new();
    for (slug, show, presenter) in [
        ("steeped", "Steeped", "finlay"),
        ("morning-kettle", "The Morning Kettle", "eilidh"),
    ] {
        let input: weavesignal_model::shows::ShowInput = serde_json::from_value(
            json!({"name": show, "colour_slot": 2, "presenter_account": ids[presenter]}),
        )
        .unwrap();
        let made = weavesignal_model::shows::put_show(&pool, station.id, slug, &input)
            .await
            .unwrap();
        shows.insert(slug, made.id);
    }
    let mut carts_by = HashMap::new();
    for (owner, labels) in [
        (None, vec!["Top of hour ID"]),
        (
            Some(shows["steeped"]),
            vec!["Salt Road", "Haul Away", "Back-anno bed"],
        ),
        (Some(shows["morning-kettle"]), vec!["Kettle sting"]),
    ] {
        carts::put_bank(
            &pool,
            station.id,
            owner,
            &Bank {
                number: 1,
                name: "Set".into(),
                colour_slot: 2,
                show: None,
            },
        )
        .await
        .unwrap();
        for (i, label) in labels.into_iter().enumerate() {
            let mode = if label.ends_with("bed") {
                CartMode::Bed
            } else {
                CartMode::OneShot
            };
            let c = cart(1, i as u8 + 1, label, mode);
            carts::put_cart(&pool, station.id, owner, &c).await.unwrap();
            carts_by.insert(label, c.id);
        }
    }
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("playlists-{}", Uuid::new_v4()));
    let hub = Hub::new(
        &station.name,
        Studio::default(),
        DeskClient::new(None),
        None,
        Duration::from_millis(250),
        CartsLink::new(
            CartsConfig {
                media_dir: dir,
                ..CartsConfig::default()
            },
            Some((pool.clone(), station.id)),
        ),
    );
    hub.start_carts().await;
    let api = Arc::new(Api::new(
        Some(pool.clone()),
        station.id,
        Some(ApiKey::parse(TOKEN_KEY).unwrap()),
        ApiConfig {
            public_per_minute: 0,
            token_per_minute: 0,
            streams_per_address: 0,
            ..ApiConfig::default()
        },
        true,
    ));
    let staff = Arc::new(Staff::new(Some(pool.clone())).with_api(api));
    staff.restore(station.id).await;
    staff.api.restore().await;
    let app = router(Arc::new(AppState {
        station: station.clone(),
        db: Some(pool.clone()),
        room: None,
        admin_token: Some(KEY.into()),
        staff: staff.clone(),
        hub: hub.clone(),
        join: JoinConfig::default(),
        video: Default::default(),
        joins: Default::default(),
        turn_tls_port: 5349,
        steering: Default::default(),
    }));
    Plane {
        app: layer(app, staff),
        hub,
        pool,
        station,
        tokens,
        carts: carts_by,
    }
}

impl Plane {
    /// A request as `who` (a username, or anything else for the station key, or a token).
    async fn send(&self, who: &str, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let bearer = self.tokens.get(who).cloned().unwrap_or_else(|| {
            if who.starts_with("rsa_") {
                who.to_owned()
            } else {
                KEY.to_owned()
            }
        });
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json");
        if body.is_null() {
            req = req.header("content-length", "0");
        }
        let body = if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        };
        let res = self
            .app
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let code = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (code, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    /// An API token with these scopes, made with the station key: its secret.
    async fn token(&self, name: &str, scopes: Value) -> String {
        let (code, made) = self
            .send(
                "key",
                "POST",
                "/api/v1/tokens",
                json!({"name": name, "scopes": scopes}),
            )
            .await;
        assert_eq!(code, StatusCode::CREATED, "{made}");
        made["secret"].as_str().unwrap().to_owned()
    }

    fn list<'a>(cat: &'a Value, name: &str) -> &'a Value {
        cat["playlists"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["name"] == name)
            .unwrap_or_else(|| panic!("no list {name} in {cat}"))
    }
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn lists_are_made_changed_and_deleted_by_their_people() {
    let p = plane("Kettle FM").await;
    let view_before = p.hub.view().playlist.version;

    // Any member of staff makes a station list; Shona screens.
    let (code, made) = p
        .send(
            "shona",
            "POST",
            "/api/v1/playlists",
            json!({"name": "Idents"}),
        )
        .await;
    assert_eq!(code, StatusCode::CREATED, "{made}");
    assert_eq!(made["catalogue"]["show"], Value::Null);
    let idents = made["id"].as_str().unwrap().to_owned();
    assert_eq!(
        Plane::list(&made["catalogue"], "Idents")["changed_by"],
        "Shona Campbell"
    );
    // Not a show's: that is its presenter's, a producer's or an admin's.
    let (code, _) = p
        .send(
            "shona",
            "POST",
            "/api/v1/playlists",
            json!({"show": "steeped", "name": "Friday set"}),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // Finlay prepares Steeped in a preparing window: his show's list is his to make.
    let (code, _) = p
        .send(
            "finlay",
            "PUT",
            "/api/v1/sessions/me/mode",
            json!({"preparing": true}),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, made) = p
        .send(
            "finlay",
            "POST",
            "/api/v1/playlists",
            json!({"show": "steeped", "name": "Friday set"}),
        )
        .await;
    assert_eq!(code, StatusCode::CREATED, "{made}");
    assert_eq!(made["catalogue"]["show"], "steeped");
    let friday = made["id"].as_str().unwrap().to_owned();
    let listed = Plane::list(&made["catalogue"], "Friday set");
    assert_eq!(
        (&listed["play_through"], &listed["version"], &listed["show"]),
        (&json!(false), &json!(1), &json!("steeped")),
        "play-through is off when a list is made"
    );
    assert_eq!(made["catalogue"]["max_rows"], 200);
    assert_eq!(made["catalogue"]["max_lists"], 20);
    // The station's lists come with every show's.
    assert!(
        made["catalogue"]["playlists"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["name"] == "Idents")
    );
    // A name used once by each owner.
    let (code, _) = p
        .send(
            "finlay",
            "POST",
            "/api/v1/playlists",
            json!({"show": "steeped", "name": "friday SET"}),
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT);

    // Rows: his own carts and the station's, the same cart twice; never another show's.
    let c = &p.carts;
    let uri = format!("/api/v1/playlists/{friday}");
    let save = |version: u64, rows: Value| json!({"version": version, "name": "Friday set", "play_through": true, "rows": rows});
    let (code, body) = p
        .send(
            "finlay",
            "PUT",
            &uri,
            save(1, json!([{"cart": c["Kettle sting"]}])),
        )
        .await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let rows = json!([
        {"cart": c["Salt Road"]}, {"cart": c["Top of hour ID"]}, {"cart": c["Haul Away"]},
        {"cart": c["Back-anno bed"]}, {"cart": c["Salt Road"]}
    ]);
    let (code, cat) = p.send("finlay", "PUT", &uri, save(1, rows)).await;
    assert_eq!(code, StatusCode::OK, "{cat}");
    let listed = Plane::list(&cat, "Friday set");
    let labels: Vec<&str> = listed["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Salt Road",
            "Top of hour ID",
            "Haul Away",
            "Back-anno bed",
            "Salt Road"
        ]
    );
    assert_eq!(listed["rows"][3]["mode"], "bed");
    assert_eq!(listed["rows"][0]["detail"], "Firth Lights");
    assert_eq!(listed["version"], 2);
    assert_eq!(listed["changed_by"], "Finlay Grant");
    // A row that names neither or both of id and cart is refused.
    let (code, _) = p
        .send(
            "finlay",
            "PUT",
            &uri,
            save(
                2,
                json!([{"id": listed["rows"][0]["id"], "cart": c["Salt Road"]}]),
            ),
        )
        .await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);
    // Eilidh presents another show: not hers.
    let (code, _) = p.send("eilidh", "PUT", &uri, save(2, json!([]))).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // Calum produces: he may, but he read it at version 1. Refused, naming who changed it.
    let (code, body) = p.send("calum", "PUT", &uri, save(1, json!([]))).await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .starts_with("Finlay Grant changed this playlist"),
        "{body}"
    );
    // Every window is told to read the lists again.
    assert!(p.hub.view().playlist.version > view_before);
    // The wall says how many lists hold each cart.
    let (code, wall) = p
        .send("finlay", "GET", "/api/v1/carts?show=steeped", Value::Null)
        .await;
    assert_eq!(code, StatusCode::OK);
    let uses = |label: &str| {
        wall["carts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["label"] == label)
            .unwrap()["playlists"]
            .clone()
    };
    assert_eq!(uses("Salt Road"), 1, "one list, though twice in it");
    assert_eq!(uses("Top of hour ID"), 1);

    // The sound of Salt Road is replaced: a new cart in its slot. Both rows play the new one.
    let steeped: Uuid =
        sqlx::query_scalar("SELECT id FROM show WHERE slug = 'steeped' AND station_id = $1")
            .bind(p.station.id.as_uuid())
            .fetch_one(&p.pool)
            .await
            .unwrap();
    let new_sound = cart(1, 1, "Salt Road (radio edit)", CartMode::OneShot);
    carts::put_cart(&p.pool, p.station.id, Some(steeped), &new_sound)
        .await
        .unwrap();
    p.hub.reload_carts().await.unwrap();
    let (_, cat) = p
        .send(
            "finlay",
            "GET",
            "/api/v1/playlists?show=steeped",
            Value::Null,
        )
        .await;
    let rows = &Plane::list(&cat, "Friday set")["rows"];
    for i in [0, 4] {
        assert_eq!(rows[i]["cart"], new_sound.id.to_string());
        assert_eq!(rows[i]["label"], "Salt Road (radio edit)");
        assert_eq!(rows[i]["removed"], false);
    }
    // Haul Away is taken off the wall: its row stays, REMOVED, with its name.
    let (code, _) = p
        .send(
            "finlay",
            "DELETE",
            "/api/v1/shows/steeped/carts/banks/1/slots/2",
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (_, cat) = p
        .send(
            "finlay",
            "GET",
            "/api/v1/playlists?show=steeped",
            Value::Null,
        )
        .await;
    let listed = Plane::list(&cat, "Friday set");
    assert_eq!(
        (
            &listed["rows"][2]["removed"],
            &listed["rows"][2]["cart"],
            &listed["rows"][2]["label"]
        ),
        (&json!(true), &Value::Null, &json!("Haul Away"))
    );
    // The station's list alone without `show`; a show's never leaks into it.
    let (_, cat) = p
        .send("shona", "GET", "/api/v1/playlists", Value::Null)
        .await;
    assert_eq!(cat["playlists"].as_array().unwrap().len(), 1);

    // Deleting: at an old version refused, at the current one done; then 404.
    let v = listed["version"].as_u64().unwrap();
    let (code, _) = p
        .send(
            "finlay",
            "DELETE",
            &format!("{uri}?version={}", v - 1),
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT);
    let (code, cat) = p
        .send(
            "finlay",
            "DELETE",
            &format!("{uri}?version={v}"),
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{cat}");
    assert!(
        cat["playlists"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["id"] != friday.as_str())
    );
    let (code, _) = p
        .send(
            "finlay",
            "DELETE",
            &format!("{uri}?version={v}"),
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    // The station's list is any member of staff's to delete.
    let (code, _) = p
        .send(
            "eilidh",
            "DELETE",
            &format!("/api/v1/playlists/{idents}?version=1"),
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn an_api_token_changes_the_stations_playlists_and_never_a_shows() {
    let p = plane("Token FM").await;
    let writer = p
        .token("Stream deck", json!(["carts:read", "carts:write"]))
        .await;
    let reader = p.token("Rota board", json!(["carts:read"])).await;

    let (code, made) = p
        .send(
            &writer,
            "POST",
            "/api/v1/playlists",
            json!({"name": "Idents"}),
        )
        .await;
    assert_eq!(code, StatusCode::CREATED, "{made}");
    assert_eq!(
        Plane::list(&made["catalogue"], "Idents")["changed_by"],
        "API token Stream deck"
    );
    let idents = made["id"].as_str().unwrap().to_owned();
    let (code, _) = p
        .send(
            &writer,
            "PUT",
            &format!("/api/v1/playlists/{idents}"),
            json!({"version": 1, "name": "Idents", "play_through": false,
                   "rows": [{"cart": p.carts["Top of hour ID"]}]}),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    // A show's list: not with a token, to make, change or delete.
    let (code, body) = p
        .send(
            &writer,
            "POST",
            "/api/v1/playlists",
            json!({"show": "steeped", "name": "Friday set"}),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("API token"),
        "{body}"
    );
    let (code, made) = p
        .send(
            "key",
            "POST",
            "/api/v1/playlists",
            json!({"show": "steeped", "name": "Friday set"}),
        )
        .await;
    assert_eq!(code, StatusCode::CREATED);
    let friday = made["id"].as_str().unwrap().to_owned();
    let (code, _) = p
        .send(
            &writer,
            "PUT",
            &format!("/api/v1/playlists/{friday}"),
            json!({"version": 1, "name": "Friday set", "play_through": true, "rows": []}),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _) = p
        .send(
            &writer,
            "DELETE",
            &format!("/api/v1/playlists/{friday}?version=1"),
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // Reading a show's lists is `carts:read`'s; writing is not.
    let (code, cat) = p
        .send(
            &reader,
            "GET",
            "/api/v1/playlists?show=steeped",
            Value::Null,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(cat["playlists"].as_array().unwrap().len(), 2);
    let (code, _) = p
        .send(
            &reader,
            "POST",
            "/api/v1/playlists",
            json!({"name": "Beds"}),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn the_desk_takes_its_owners_list_and_the_live_desk_a_live_window() {
    let p = plane("Desk FM").await;
    let make = |show: Option<&str>, name: &str| {
        let mut body = json!({"name": name});
        if let Some(s) = show {
            body["show"] = json!(s);
        }
        body
    };
    let (_, made) = p
        .send("key", "POST", "/api/v1/playlists", make(None, "Idents"))
        .await;
    let idents = made["id"].as_str().unwrap().to_owned();
    let (_, made) = p
        .send(
            "key",
            "POST",
            "/api/v1/playlists",
            make(Some("steeped"), "Friday set"),
        )
        .await;
    let friday = made["id"].as_str().unwrap().to_owned();
    let (code, cat) = p
        .send(
            "key",
            "PUT",
            &format!("/api/v1/playlists/{friday}"),
            json!({"version": 1, "name": "Friday set", "play_through": false,
                   "rows": [{"cart": p.carts["Salt Road"]}, {"cart": p.carts["Haul Away"]}]}),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{cat}");
    let rows: Vec<String> = Plane::list(&cat, "Friday set")["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect();

    // Finlay prepares Steeped (not on air): he chooses its list and where NEXT is.
    p.send(
        "finlay",
        "PUT",
        "/api/v1/sessions/me/mode",
        json!({"preparing": true}),
    )
    .await;
    let (code, cat) = p
        .send(
            "finlay",
            "PUT",
            "/api/v1/playlists/run",
            json!({"show": "steeped", "playlist": friday, "next": rows[1]}),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{cat}");
    assert_eq!(
        cat["runs"],
        json!([{"show": "steeped", "playlist": friday, "next": rows[1]}])
    );
    // Not the station's desk from a preparing window: it is the live one.
    let (code, _) = p
        .send(
            "finlay",
            "PUT",
            "/api/v1/playlists/run",
            json!({"playlist": idents}),
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT);
    // Shona, live, puts the station's list on the desk; Next would play it now.
    let (code, _) = p
        .send(
            "shona",
            "PUT",
            "/api/v1/playlists/run",
            json!({"playlist": idents}),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let desk = p.hub.view().playlist.on_desk.clone().expect("on the desk");
    assert_eq!(desk.playlist.to_string(), idents);
    assert_eq!(desk.next, None, "an empty list has no mark");
    // The list Next plays is changed from a live window only.
    let (code, _) = p
        .send(
            "finlay",
            "PUT",
            &format!("/api/v1/playlists/{idents}"),
            json!({"version": 1, "name": "Idents", "play_through": false,
                   "rows": [{"cart": p.carts["Top of hour ID"]}]}),
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT);
    let (code, _) = p
        .send(
            "shona",
            "PUT",
            &format!("/api/v1/playlists/{idents}"),
            json!({"version": 1, "name": "Idents", "play_through": false,
                   "rows": [{"cart": p.carts["Top of hour ID"]}]}),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    // Its first rows: the first is NEXT.
    let desk = p.hub.view().playlist.on_desk.clone().unwrap();
    assert!(desk.next.is_some());

    // Another owner's list, another list's row, or a mark with no list: refused.
    for body in [
        json!({"playlist": friday}),
        json!({"show": "steeped", "playlist": friday, "next": idents}),
        json!({"show": "steeped", "next": rows[0]}),
    ] {
        let (code, _) = p
            .send("key", "PUT", "/api/v1/playlists/run", body.clone())
            .await;
        assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    // Eilidh may not choose Steeped's list.
    let (code, _) = p
        .send(
            "eilidh",
            "PUT",
            "/api/v1/playlists/run",
            json!({"show": "steeped", "playlist": friday}),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // A token: the station's desk, never a show's.
    let writer = p.token("Stream deck", json!(["carts:write"])).await;
    let (code, _) = p
        .send(
            &writer,
            "PUT",
            "/api/v1/playlists/run",
            json!({"playlist": idents, "restart": true}),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _) = p
        .send(
            &writer,
            "PUT",
            "/api/v1/playlists/run",
            json!({"show": "steeped", "playlist": friday}),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // Off the desk: Steeped's list is no longer there, and its mark is kept in the database
    // only while it is.
    let (code, cat) = p
        .send(
            "finlay",
            "PUT",
            "/api/v1/playlists/run",
            json!({"show": "steeped", "playlist": null}),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert!(
        cat["runs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["show"] != "steeped")
    );
    // After a restart of the control plane the list on the desk and its mark are read again.
    p.hub.reload_playlists().await.unwrap();
    assert_eq!(
        p.hub
            .view()
            .playlist
            .on_desk
            .clone()
            .unwrap()
            .playlist
            .to_string(),
        idents
    );
}
