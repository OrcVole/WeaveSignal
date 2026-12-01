// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The list on the desk against the stand-in desk (`desk::fake`), with the lists in memory as
//! the database would give them: Next and the mark, two presses at once, the same cart twice,
//! rows passed over, a busy desk, a desk that started again or stopped answering, Stop, Cue,
//! and the show changing.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use weavesignal_model::carts::{Bank, Cart, CartMode};
use weavesignal_model::playlists::{Playlist, PlaylistRow, PlaylistRun};
use weavesignal_model::{Station, StationId};

use crate::app::{AppState, router};
use crate::carts::CartsLink;
use crate::config::{CartsConfig, JoinConfig};
use crate::desk::DeskClient;
use crate::desk::fake::{self, FakeDesk};
use crate::hub::Hub;
use crate::playlists::{ListState, OnDesk, PlaylistProblem};
use crate::studio::{StepFacts, StepShow, StepView, Studio};

const ADMIN: &str = "playlist-run-test-key";

/// The carts on the wall: (label, mode, the show whose own it is, its file on the disk).
const WALL: [(&str, CartMode, Option<&str>, bool); 7] = [
    ("Low Tide", CartMode::OneShot, None, true),
    ("Steeped ident", CartMode::Sweeper, None, true),
    ("Salt Road", CartMode::OneShot, None, true),
    ("Haul Away", CartMode::OneShot, None, true),
    ("Back-anno bed", CartMode::Bed, None, true),
    ("Show close", CartMode::OneShot, None, false),
    ("Harbour Reel", CartMode::OneShot, Some("steeped"), true),
];

pub(crate) struct World {
    pub hub: Arc<Hub>,
    pub fake: Arc<Mutex<FakeDesk>>,
    pub app: axum::Router,
    dir: PathBuf,
    /// The wall's carts, in the order of [`WALL`].
    pub carts: Vec<Cart>,
    /// The station's list on the desk, and its rows in order.
    pub list: Uuid,
    pub rows: Vec<Uuid>,
    /// Steeped's id, for its show's own list.
    pub steeped: Uuid,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl World {
    /// The cart of [`WALL`] with this label.
    pub fn cart(&self, label: &str) -> Uuid {
        self.carts.iter().find(|c| c.label == label).unwrap().id
    }

    pub fn on_desk(&self) -> OnDesk {
        self.hub
            .playlists_view()
            .on_desk
            .expect("a list on the desk")
    }

    /// The carts the desk was asked to fire, on air, in order.
    pub fn fired(&self) -> Vec<Uuid> {
        self.fake
            .lock()
            .unwrap()
            .lines
            .iter()
            .filter(|l| l["op"] == "cart_fire" && l["cue"] == false)
            .map(|l| Uuid::parse_str(l["cart"].as_str().unwrap()).unwrap())
            .collect()
    }

    pub fn ops(&self) -> Vec<String> {
        self.fake.lock().unwrap().ops()
    }

    /// Put a show on air by the schedule (`None`: between shows, no show ever on air).
    pub fn on_air(&self, show: Option<(Uuid, &str)>) {
        let _ = self.hub.with_studio(|s, _| {
            s.set_step(StepFacts {
                view: StepView {
                    step: crate::steps::Step::Full,
                    show: show.map(|(_, slug)| StepShow {
                        slug: slug.into(),
                        name: slug.into(),
                    }),
                    on_air: show.is_some(),
                    next: None,
                    may_change: false,
                },
                show_id: show.map(|(id, _)| id),
                presenter_account: None,
            })
        });
    }

    /// Put lists on the desk as the database would give them.
    pub fn lists(&self, lists: Vec<Playlist>, runs: Vec<PlaylistRun>) {
        self.hub.with_inner(|i| i.playlists.replace(lists, runs));
    }
}

pub(crate) fn list_of(id: Uuid, show: Option<(Uuid, &str)>, carts: &[Option<&Cart>]) -> Playlist {
    Playlist {
        id,
        show_id: show.map(|(s, _)| s),
        show: show.map(|(_, slug)| slug.to_owned()),
        name: "Friday set".into(),
        play_through: false,
        version: 1,
        changed_by: String::new(),
        rows: carts
            .iter()
            .map(|c| PlaylistRow {
                id: Uuid::new_v4(),
                cart: c.map(|c| c.id),
                label: c.map_or("Harbour Reel".into(), |c| c.label.clone()),
            })
            .collect(),
    }
}

/// A station whose desk is the stand-in, with the wall above and the station's list on the desk
/// holding `rows` (labels of [`WALL`]; `None` a REMOVED row), the mark on its first row.
pub(crate) async fn world(rows: &[Option<&str>], play_through: bool) -> World {
    let dir = crate::desk::tests::tempdir();
    let fake = fake::spawn(&dir.join("desk.sock"));
    fake.lock().unwrap().started_ms = Some(1);
    let cfg = CartsConfig {
        media_dir: dir.join("carts"),
        ..CartsConfig::default()
    };
    std::fs::create_dir_all(&cfg.media_dir).unwrap();
    let hub = Hub::new(
        "Kettle FM",
        Studio::new("Steeped", vec![]),
        DeskClient::new(Some(&dir.join("desk.sock"))),
        None,
        Duration::from_millis(250),
        CartsLink::new(cfg.clone(), None),
    );
    let carts: Vec<Cart> = WALL
        .iter()
        .enumerate()
        .map(|(i, (label, mode, show, present))| {
            let file = format!("{}.flac", Uuid::new_v4());
            if *present {
                std::fs::write(cfg.media_dir.join(&file), b"fLaC").unwrap();
            }
            Cart {
                id: Uuid::new_v4(),
                bank: 1,
                slot: i as u8 + 1,
                label: (*label).into(),
                detail: "Firth Lights".into(),
                mode: *mode,
                file: Some(file),
                duration_ms: 3_000,
                gain_db: -6.0,
                loudness_lufs: Some(-10.0),
                true_peak_dbtp: Some(-1.0),
                ramp_ms: None,
                origin: String::new(),
                licence: String::new(),
                show: show.map(str::to_owned),
            }
        })
        .collect();
    let banks = vec![
        Bank {
            number: 1,
            name: "Friday set".into(),
            colour_slot: 3,
            show: None,
        },
        Bank {
            number: 1,
            name: "Steeped set".into(),
            colour_slot: 4,
            show: Some("steeped".into()),
        },
    ];
    hub.with_inner(|i| i.carts.replace(banks, carts.clone(), &cfg.media_dir));
    let by_label = |l: &str| carts.iter().find(|c| c.label == l).unwrap();
    let mut list = list_of(
        Uuid::new_v4(),
        None,
        &rows.iter().map(|r| r.map(by_label)).collect::<Vec<_>>(),
    );
    list.play_through = play_through;
    let (id, row_ids) = (list.id, list.rows.iter().map(|r| r.id).collect::<Vec<_>>());
    let run = PlaylistRun {
        show_id: None,
        show: None,
        playlist: id,
        next: row_ids.first().copied(),
    };
    hub.with_inner(|i| i.playlists.replace(vec![list], vec![run]));
    let state = Arc::new(AppState {
        station: Station::new(StationId::new_random(), "Kettle FM").unwrap(),
        db: None,
        room: None,
        admin_token: Some(ADMIN.into()),
        staff: Default::default(),
        hub: hub.clone(),
        join: JoinConfig::default(),
        video: Default::default(),
        joins: Default::default(),
        turn_tls_port: 5349,
        steering: Default::default(),
    });
    hub.poll_once().await;
    World {
        hub,
        fake,
        app: router(state),
        dir,
        carts,
        list: id,
        rows: row_ids,
        steeped: Uuid::new_v4(),
    }
}

async fn post(app: &axum::Router, body: Value) -> (StatusCode, Value) {
    let req = Request::post("/api/v1/carts/commands")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {ADMIN}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let code = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (code, serde_json::from_slice(&bytes).unwrap_or_default())
}

#[tokio::test]
async fn next_plays_the_next_row_moves_the_mark_and_fades_the_row_before() {
    let w = world(
        &[Some("Low Tide"), Some("Salt Road"), Some("Haul Away")],
        false,
    )
    .await;
    assert_eq!(w.on_desk().state, ListState::WaitsForNext);
    assert_eq!(w.on_desk().next, Some(w.rows[0]));

    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.fired(), [w.cart("Low Tide")]);
    let d = w.on_desk();
    assert_eq!(d.next, Some(w.rows[1]), "the mark moved down one");
    let playing = d.playing.expect("the row sounds");
    assert_eq!((playing.row, playing.cart), (w.rows[0], w.cart("Low Tide")));
    // The cart's length, give or take the millisecond the two times are rounded to.
    let length = playing.ends_ms.unwrap() - playing.started_ms;
    assert!((2_999..=3_001).contains(&length), "{length}");
    let last = d.last.unwrap();
    assert_eq!((last.by.as_str(), last.through), ("Finlay Grant", false));

    // The next press plays the next row, and the row before fades as it starts: fire, then stop.
    w.hub.poll_once().await;
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.ops(), ["cart_fire", "cart_fire", "cart_stop"]);
    let stop = w
        .fake
        .lock()
        .unwrap()
        .lines
        .iter()
        .rfind(|l| l["op"] == "cart_stop")
        .cloned()
        .unwrap();
    assert_eq!(stop["cart"], w.cart("Low Tide").to_string());
    let d = w.on_desk();
    assert_eq!(d.next, Some(w.rows[2]));
    assert_eq!(
        d.played.iter().map(|p| p.row).collect::<Vec<_>>(),
        [w.rows[0], w.rows[1]]
    );
    // The last row: then the list has ended, and Next says so without asking the desk.
    w.hub
        .playlist_next(Some(w.rows[2]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.on_desk().state, ListState::Ended);
    assert_eq!(w.on_desk().next, None);
    let fires = w.fired().len();
    assert!(matches!(
        w.hub.playlist_next(None, "Finlay Grant").await,
        Err(PlaylistProblem::TooSoon(_)) | Err(PlaylistProblem::Ended)
    ));
    assert_eq!(w.fired().len(), fires);
}

#[tokio::test]
async fn two_presses_at_once_start_one_row_and_the_second_is_told_whose_came_first() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], false).await;
    let (a, b) = tokio::join!(
        w.hub.playlist_next(Some(w.rows[0]), "Finlay Grant"),
        w.hub.playlist_next(Some(w.rows[0]), "Shona Campbell"),
    );
    assert_eq!(w.fired(), [w.cart("Low Tide")], "one start");
    let refused = match (a, b) {
        (Ok(()), Err(e)) => (e, "Finlay Grant"),
        (Err(e), Ok(())) => (e, "Shona Campbell"),
        other => panic!("one press must start the row: {other:?}"),
    };
    match refused.0 {
        PlaylistProblem::Moved(words) => assert_eq!(
            words,
            format!("{} already pressed Next: Low Tide is playing.", refused.1)
        ),
        other => panic!("{other:?}"),
    }
    // A press that names no row, a moment after a start, is the same press.
    assert!(matches!(
        w.hub.playlist_next(None, "Shona Campbell").await,
        Err(PlaylistProblem::TooSoon(_))
    ));
    assert_eq!(w.fired().len(), 1);
    assert_eq!(w.on_desk().next, Some(w.rows[1]));
}

#[tokio::test]
async fn the_route_takes_next_with_the_row_it_expects_and_refuses_a_second_press() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], false).await;
    let next = json!({"op": "playlist_next", "expect": w.rows[0]});
    let (code, view) = post(&w.app, next.clone()).await;
    assert_eq!(code, StatusCode::OK, "{view}");
    assert_eq!(view["playlist"]["on_desk"]["next"], w.rows[1].to_string());
    assert_eq!(view["playlist"]["on_desk"]["state"], "waits_for_next");
    assert_eq!(
        view["playlist"]["on_desk"]["playing"]["row"],
        w.rows[0].to_string()
    );
    let (code, body) = post(&w.app, next).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert_eq!(
        body["error"],
        "the station key already pressed Next: Low Tide is playing."
    );
    assert_eq!(w.fired().len(), 1);
    // Stop and Cue are words of the same route.
    let (code, view) = post(&w.app, json!({"op": "playlist_stop"})).await;
    assert_eq!(code, StatusCode::OK, "{view}");
    assert_eq!(view["playlist"]["on_desk"]["playing"]["stopping"], true);
}

#[tokio::test]
async fn the_same_cart_twice_running_is_stopped_and_started_again_from_the_top() {
    let w = world(&[Some("Salt Road"), Some("Salt Road")], false).await;
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    w.hub.poll_once().await;
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    // Stopped first (the wall refuses to fire a cart on air), then fired; never stopped after,
    // which would fade the new play too.
    assert_eq!(w.ops(), ["cart_fire", "cart_stop", "cart_fire"]);
    assert_eq!(w.fired(), [w.cart("Salt Road"), w.cart("Salt Road")]);
    let d = w.on_desk();
    assert_eq!(d.playing.unwrap().row, w.rows[1]);
    assert_eq!(d.state, ListState::Ended);
}

#[tokio::test]
async fn rows_that_cannot_play_are_passed_over_and_named() {
    // FILE MISSING, then REMOVED, then a row that plays.
    let w = world(&[Some("Show close"), None, Some("Haul Away")], false).await;
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.fired(), [w.cart("Haul Away")]);
    let d = w.on_desk();
    assert_eq!(d.skipped, [w.rows[0], w.rows[1]]);
    assert_eq!(d.playing.unwrap().row, w.rows[2]);
    assert_eq!(d.next, None);

    // Nothing from the mark on can play: nothing starts, the mark stays, and the words say why.
    let w = world(&[Some("Show close"), None], false).await;
    match w.hub.playlist_next(Some(w.rows[0]), "Finlay Grant").await {
        Err(PlaylistProblem::NothingCanPlay(words)) => assert_eq!(
            words,
            "No row from NEXT on can play: Show close (FILE MISSING), Harbour Reel (REMOVED)."
        ),
        other => panic!("{other:?}"),
    }
    assert!(w.fired().is_empty());
    assert_eq!(w.on_desk().next, Some(w.rows[0]));
}

#[tokio::test]
async fn a_row_that_will_not_start_stays_next_and_the_list_holds() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], true).await;
    // Every one-shot player sounds.
    {
        let mut f = w.fake.lock().unwrap();
        for n in 1..=8u8 {
            f.sounding.push((
                Uuid::new_v4().to_string(),
                "shot".into(),
                n,
                "one_shot".into(),
                false,
                900 + u64::from(n),
                false,
            ));
        }
    }
    let e = w
        .hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("every one-shot player"), "{e}");
    let d = w.on_desk();
    assert_eq!(d.state, ListState::Held);
    assert_eq!(d.next, Some(w.rows[0]), "the row stays NEXT");
    assert!(d.playing.is_none());
    assert!(d.held.unwrap().starts_with("Low Tide did not start"));
    assert!(w.fired().len() == 1, "asked once; nothing else was tried");
    assert!(
        w.hub
            .view()
            .notices
            .iter()
            .any(|n| n.kind == "playlist.held"),
        "a notice says why"
    );
    // A player comes free; the next press plays it and the list no longer holds.
    w.fake.lock().unwrap().sounding.clear();
    w.hub.poll_once().await;
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    let d = w.on_desk();
    assert_eq!(d.state, ListState::PlaysThrough);
    assert_eq!(d.playing.unwrap().row, w.rows[0]);

    // A file the desk cannot find: FILE MISSING, and the same hold.
    let w = world(&[Some("Low Tide")], false).await;
    let file = w.carts[0].file.clone().unwrap();
    w.fake.lock().unwrap().missing.push(file);
    assert!(matches!(
        w.hub.playlist_next(Some(w.rows[0]), "Finlay Grant").await,
        Err(PlaylistProblem::Cart(crate::carts::CartProblem::Missing(_)))
    ));
    assert_eq!(w.on_desk().state, ListState::Held);
}

#[tokio::test]
async fn a_desk_that_started_again_or_went_away_cuts_the_row_off_and_the_list_holds() {
    let w = world(
        &[Some("Low Tide"), Some("Salt Road"), Some("Haul Away")],
        true,
    )
    .await;
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    w.hub.poll_once().await;
    w.fake.lock().unwrap().restart(2);
    w.hub.poll_once().await;
    let d = w.on_desk();
    assert_eq!(d.state, ListState::Held);
    assert_eq!(
        d.held.as_deref(),
        Some("HELD: the desk restarted. Low Tide was cut off.")
    );
    assert!(d.playing.is_none());
    assert_eq!(d.next, Some(w.rows[1]), "the mark stays where it was");
    assert!(
        w.hub
            .view()
            .notices
            .iter()
            .any(|n| n.kind == "playlist.cut_off")
    );
    // Nothing starts by itself when the desk is back.
    for _ in 0..3 {
        w.hub.poll_once().await;
    }
    assert_eq!(w.fired().len(), 1);
    // Next carries on.
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.on_desk().state, ListState::PlaysThrough);

    // The desk misses a status request: it may still be playing Salt Road, so the row stays
    // the list's (Stop still fades it), and only play-through holds.
    w.hub
        .carts_lost("the desk is not answering: no answer in 2 s");
    let d = w.on_desk();
    assert_eq!(
        d.held.as_deref(),
        Some("HELD: the desk is not answering, so play-through waits for Next.")
    );
    assert_eq!(d.playing.unwrap().row, w.rows[1]);
    // Missed again at the next poll: said once.
    let notices = w.hub.view().notices.len();
    w.hub
        .carts_lost("the desk is not answering: no answer in 2 s");
    assert_eq!(w.hub.view().notices.len(), notices);
}

#[tokio::test]
async fn stop_fades_the_lists_row_keeps_the_mark_and_a_cart_key_counts_as_stop() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], false).await;
    assert!(matches!(
        w.hub.playlist_stop().await,
        Err(PlaylistProblem::NothingSounding)
    ));
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    w.hub.poll_once().await;
    w.hub.playlist_stop().await.unwrap();
    assert_eq!(w.ops(), ["cart_fire", "cart_stop"]);
    let d = w.on_desk();
    assert!(d.playing.unwrap().stopping, "ENDING");
    assert_eq!(d.next, Some(w.rows[1]), "the mark stays");
    // The fade ends: the row is no longer playing.
    w.fake.lock().unwrap().finish_fades();
    w.hub.poll_once().await;
    assert!(w.on_desk().playing.is_none());
    let finished = w.hub.read_inner(|i| i.playlists.finished.clone()).unwrap();
    assert_eq!(finished.end, "stopped");

    // The cart's own key stops a row too, and says so to the list.
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    w.hub
        .cart_command(&crate::carts::CartCommand::Toggle {
            cart: w.cart("Salt Road"),
        })
        .await
        .unwrap();
    let asked = w
        .hub
        .read_inner(|i| i.playlists.playing.as_ref().map(|p| p.stop_asked));
    assert_eq!(asked, Some(true));
    // And Fade all.
    let w = world(&[Some("Low Tide")], false).await;
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    w.hub
        .cart_command(&crate::carts::CartCommand::FadeAll)
        .await
        .unwrap();
    let asked = w
        .hub
        .read_inner(|i| i.playlists.playing.as_ref().map(|p| p.stop_asked));
    assert_eq!(asked, Some(true));
}

#[tokio::test]
async fn cue_puts_the_next_row_in_the_headphones_and_again_takes_it_out() {
    let w = world(&[Some("Show close"), Some("Salt Road")], false).await;
    w.hub.playlist_cue().await.unwrap();
    let cue = w
        .fake
        .lock()
        .unwrap()
        .lines
        .iter()
        .find(|l| l["op"] == "cart_fire")
        .cloned()
        .unwrap();
    // Past the row that cannot play, as Next would.
    assert_eq!(
        (cue["cart"].as_str(), cue["cue"].as_bool()),
        (Some(w.cart("Salt Road").to_string().as_str()), Some(true))
    );
    assert_eq!(w.on_desk().next, Some(w.rows[0]), "the mark does not move");
    assert!(w.on_desk().playing.is_none(), "a cue is not the list's row");
    w.hub.poll_once().await;
    w.hub.playlist_cue().await.unwrap();
    assert_eq!(w.ops(), ["cart_fire", "cart_stop"]);
}

#[tokio::test]
async fn the_desk_follows_the_show_and_no_sound_starts_because_the_show_changed() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], true).await;
    // Steeped has a list of its own, its mark where Finlay left it while preparing.
    let harbour = w
        .carts
        .iter()
        .find(|c| c.label == "Harbour Reel")
        .unwrap()
        .clone();
    let haul = w
        .carts
        .iter()
        .find(|c| c.label == "Haul Away")
        .unwrap()
        .clone();
    let theirs = list_of(
        Uuid::new_v4(),
        Some((w.steeped, "steeped")),
        &[Some(&haul), Some(&harbour)],
    );
    let station_list = w.hub.read_inner(|i| i.playlists.lists[0].clone());
    let runs = vec![
        PlaylistRun {
            show_id: None,
            show: None,
            playlist: w.list,
            next: Some(w.rows[0]),
        },
        PlaylistRun {
            show_id: Some(w.steeped),
            show: Some("steeped".into()),
            playlist: theirs.id,
            next: Some(theirs.rows[1].id),
        },
    ];
    w.lists(vec![station_list, theirs.clone()], runs);
    // Between shows, no show ever on air: the station's list is on the desk.
    assert_eq!(w.on_desk().playlist, w.list);
    w.hub
        .playlist_next(Some(w.rows[0]), "Eilidh Fraser-MacLeod")
        .await
        .unwrap();
    // Steeped takes the air: the desk shows its list, and her row is not its row.
    w.on_air(Some((w.steeped, "steeped")));
    let d = w.on_desk();
    assert_eq!((d.playlist, d.next), (theirs.id, Some(theirs.rows[1].id)));
    assert!(d.playing.is_none());
    w.hub.poll_once().await;
    let fires = w.fired().len();
    // Her row plays out; nothing follows it.
    let play = w.fake.lock().unwrap().last_play();
    w.fake.lock().unwrap().end_play(play, "ran_out");
    w.hub.poll_once().await;
    w.hub.poll_once().await;
    assert_eq!(w.fired().len(), fires);
    // His Next plays his own show's cart.
    w.hub
        .playlist_next(Some(theirs.rows[1].id), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.fired().last(), Some(&harbour.id));
}
