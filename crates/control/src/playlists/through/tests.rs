// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Play-through: the decision with made-up ends, then against the stand-in desk with ends it
//! makes up (`ran_out`, `stopped`, `failed`, a cue's, another play's), the slot's end, a stop in
//! the last moment, an end followed once, a late end, missed events, a lost end, a handover, and
//! the follower task on its own.
//!
//! Without a database the show on air is the step's; the schedule's own rule
//! (`steps::show_on_air`) is the one the stack test and a station read.

use std::time::Duration;

use uuid::Uuid;
use weavesignal_model::playlists::PlaylistRun;

use super::*;
use crate::desk::PlayEvent;
use crate::playlists::run::tests::{World, list_of, world};
use crate::playlists::run::{Finished, ListPlay};
use crate::playlists::{ListState, PlaylistProblem};

const LIST: Uuid = Uuid::from_u128(1);
const SHOW: Uuid = Uuid::from_u128(2);
const OTHER: Uuid = Uuid::from_u128(3);

fn ended(end: &str) -> Finished {
    Finished {
        play: ListPlay {
            owner: None,
            playlist: LIST,
            row: Uuid::from_u128(10),
            cart: Uuid::from_u128(20),
            label: "Salt Road".into(),
            play: 7,
            desk_started_ms: 1,
            started_ms: 0,
            ends_ms: Some(3_000),
            show_on_air: Some(SHOW),
            through: false,
            stop_asked: false,
        },
        end: end.into(),
        at_ms: 10_000,
    }
}

fn facts() -> Facts {
    Facts {
        now_ms: 10_100,
        desk_started_ms: 1,
        run: Some(PlaylistRun {
            show_id: None,
            show: None,
            playlist: LIST,
            next: Some(Uuid::from_u128(11)),
        }),
        play_through: true,
        held: false,
        on_air: Some(SHOW),
        auto: false,
    }
}

fn held(t: Through) -> String {
    match t {
        Through::Hold(words) => words,
        other => panic!("not held: {other:?}"),
    }
}

#[test]
fn only_a_row_that_ran_out_of_the_list_on_the_desk_in_its_slot_starts_the_next() {
    assert_eq!(decide(&ended("ran_out"), &facts()), Through::Start);
    // The other ends, and a stop asked in the last moment.
    for end in ["stopped", "failed", ""] {
        assert_eq!(decide(&ended(end), &facts()), Through::Nothing, "{end}");
    }
    let mut f = ended("ran_out");
    f.play.stop_asked = true;
    assert_eq!(decide(&f, &facts()), Through::Nothing);
    // Another desk numbered that play.
    let mut x = facts();
    x.desk_started_ms = 2;
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
    // No list on the desk; another list; another owner's (a handover): nothing, and no hold.
    let mut x = facts();
    x.run = None;
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
    let mut x = facts();
    x.run.as_mut().unwrap().playlist = Uuid::from_u128(4);
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
    let mut x = facts();
    x.run.as_mut().unwrap().show_id = Some(OTHER);
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
    // Waits for Next; already HELD.
    let mut x = facts();
    x.play_through = false;
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
    let mut x = facts();
    x.held = true;
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
}

#[test]
fn the_slot_rule_holds_between_shows_after_the_slot_and_under_another_show() {
    // The slot has ended: no show on air.
    let mut x = facts();
    x.on_air = None;
    assert_eq!(
        held(decide(&ended("ran_out"), &x)),
        "HELD: the show's time has ended, so the list waits for Next."
    );
    // Started between shows: still between shows.
    let mut f = ended("ran_out");
    f.play.show_on_air = None;
    assert_eq!(
        held(decide(&f, &x)),
        "HELD: no show is on air, so the list waits for Next."
    );
    // Started between shows, and a show has come on air since: not its row.
    assert!(held(decide(&f, &facts())).contains("another show"));
    // Another show has the air (back to back).
    let mut x = facts();
    x.on_air = Some(OTHER);
    assert!(held(decide(&ended("ran_out"), &x)).contains("another show"));
    // A show's own list plays through only while that show is on air.
    let mut f = ended("ran_out");
    f.play.owner = Some(SHOW);
    let mut x = facts();
    x.run.as_mut().unwrap().show_id = Some(SHOW);
    assert_eq!(decide(&f, &x), Through::Start);
    f.play.show_on_air = Some(OTHER);
    x.on_air = Some(OTHER);
    assert!(held(decide(&f, &x)).contains("another show"));
}

#[test]
fn while_automation_has_the_air_an_end_starts_nothing_and_holds() {
    let mut x = facts();
    x.auto = true;
    assert_eq!(held(decide(&ended("ran_out"), &x)), AUTOMATION_HELD);
    // Not a row of the list on the desk, or play-through off: nothing, as before.
    x.play_through = false;
    assert_eq!(decide(&ended("ran_out"), &x), Through::Nothing);
}

#[test]
fn an_end_read_too_long_ago_holds() {
    let mut x = facts();
    x.now_ms = 10_000 + FOLLOW_WITHIN_MS;
    assert_eq!(decide(&ended("ran_out"), &x), Through::Start);
    x.now_ms += 1_000;
    assert_eq!(
        held(decide(&ended("ran_out"), &x)),
        "HELD: Salt Road ended 6 s ago, too long ago to follow it."
    );
}

/// Run the list's playing row out at the stand-in desk and read its end: the event.
async fn run_out(w: &World) -> PlayEvent {
    end(w, "ran_out").await
}

async fn end(w: &World, how: &str) -> PlayEvent {
    let play = w
        .hub
        .read_inner(|i| i.playlists.playing.as_ref().map(|p| p.play))
        .expect("a row playing");
    w.hub.poll_once().await;
    w.fake.lock().unwrap().end_play(play, how);
    w.hub.poll_once().await;
    w.hub
        .cart_plays()
        .into_iter()
        .rev()
        .find(|e| e.play == play && e.event == "ended")
        .expect("its end")
}

/// A station list playing through, with Steeped on air.
async fn playing(rows: &[Option<&str>]) -> World {
    let w = world(rows, true).await;
    w.on_air(Some((w.steeped, "steeped")));
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    w
}

#[tokio::test]
async fn a_row_that_runs_out_starts_the_next_and_a_window_that_missed_it_is_told() {
    let w = playing(&[Some("Low Tide"), Some("Salt Road"), Some("Haul Away")]).await;
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired(), [w.cart("Low Tide"), w.cart("Salt Road")]);
    let d = w.on_desk();
    assert_eq!(d.state, ListState::PlaysThrough);
    assert_eq!(d.playing.unwrap().row, w.rows[1]);
    assert_eq!(d.next, Some(w.rows[2]));
    let last = d.last.unwrap();
    assert_eq!((last.through, last.by.as_str()), (true, ""));
    // The window still showed Salt Road as NEXT: its press starts nothing and says why.
    match w.hub.playlist_next(Some(w.rows[1]), "Finlay Grant").await {
        Err(PlaylistProblem::Moved(words)) => {
            assert_eq!(words, "Play-through already started Salt Road.")
        }
        other => panic!("{other:?}"),
    }
    // A press for the next row within a second of a start by itself is the same press.
    assert!(matches!(
        w.hub.playlist_next(Some(w.rows[2]), "Finlay Grant").await,
        Err(PlaylistProblem::TooSoon(_))
    ));
    assert_eq!(w.fired().len(), 2);
    // Followed once: the same end again starts nothing.
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 2);
}

#[tokio::test]
async fn stopped_failed_cued_and_another_plays_ends_start_nothing() {
    // Stopped by Stop.
    let w = playing(&[Some("Low Tide"), Some("Salt Road"), Some("Haul Away")]).await;
    w.hub.poll_once().await;
    w.hub.playlist_stop().await.unwrap();
    w.fake.lock().unwrap().finish_fades();
    w.hub.poll_once().await;
    let e = w.hub.cart_plays().last().cloned().unwrap();
    assert_eq!(e.end.as_deref(), Some("stopped"));
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);
    assert_eq!(
        w.on_desk().state,
        ListState::PlaysThrough,
        "not held: stopped"
    );

    // Failed part-way: held, with a serious notice.
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    let e = end(&w, "failed").await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 2);
    let d = w.on_desk();
    assert_eq!(d.state, ListState::Held);
    assert!(d.held.unwrap().starts_with("Salt Road failed part-way"));
    assert!(
        w.hub
            .view()
            .notices
            .iter()
            .any(|n| n.kind == "playlist.failed")
    );

    // A cue's end, and another play's (a cart fired by its own key).
    let w = world(&[Some("Low Tide"), Some("Salt Road")], true).await;
    w.on_air(Some((w.steeped, "steeped")));
    w.hub.playlist_cue().await.unwrap();
    w.hub.poll_once().await;
    let cue = w.fake.lock().unwrap().last_play();
    w.fake.lock().unwrap().end_play(cue, "ran_out");
    w.hub.poll_once().await;
    let e = w.hub.cart_plays().last().cloned().unwrap();
    assert!(e.cue);
    w.hub.follow(&e).await;
    w.hub
        .cart_command(&crate::carts::CartCommand::Fire {
            cart: w.cart("Steeped ident"),
        })
        .await
        .unwrap();
    w.hub.poll_once().await;
    let other = w.fake.lock().unwrap().last_play();
    w.fake.lock().unwrap().end_play(other, "ran_out");
    w.hub.poll_once().await;
    let e = w.hub.cart_plays().last().cloned().unwrap();
    w.hub.follow(&e).await;
    assert_eq!(
        w.fired(),
        [w.cart("Steeped ident")],
        "nothing of the list started"
    );
    assert_eq!(w.on_desk().next, Some(w.rows[0]));
}

#[tokio::test]
async fn a_stop_in_the_last_moment_wins_over_the_end() {
    // The cart's own key, a moment before the desk says it ran out.
    let w = playing(&[Some("Low Tide"), Some("Salt Road"), Some("Haul Away")]).await;
    w.hub.poll_once().await;
    w.hub
        .cart_command(&crate::carts::CartCommand::Toggle {
            cart: w.cart("Low Tide"),
        })
        .await
        .unwrap();
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);

    // Stop a moment after it ran out, before play-through got to it.
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    let e = run_out(&w).await;
    w.hub.playlist_stop().await.unwrap();
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 2);

    // Fade all (and so End show) the same.
    w.hub
        .playlist_next(Some(w.rows[2]), "Finlay Grant")
        .await
        .unwrap();
    let e = run_out(&w).await;
    w.hub
        .cart_command(&crate::carts::CartCommand::FadeAll)
        .await
        .unwrap();
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 3);
}

#[tokio::test]
async fn the_slot_ending_or_another_show_holds_the_list_and_next_carries_on() {
    let w = playing(&[Some("Low Tide"), Some("Salt Road"), Some("Haul Away")]).await;
    // Steeped's slot ends while Low Tide plays.
    w.on_air(None);
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1, "nothing starts after the slot");
    let d = w.on_desk();
    assert_eq!(d.state, ListState::Held);
    assert_eq!(
        d.held.as_deref(),
        Some("HELD: the show's time has ended, so the list waits for Next.")
    );
    assert_eq!(d.next, Some(w.rows[1]));
    // Next by key works there.
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.fired().len(), 2);
    // Another show takes the air while it plays: held again.
    w.on_air(Some((Uuid::new_v4(), "morning-kettle")));
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 2);
    assert!(w.on_desk().held.unwrap().contains("another show"));

    // Between shows from the start: Next works, play-through does not.
    let w = world(&[Some("Low Tide"), Some("Salt Road")], true).await;
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);
    assert_eq!(
        w.on_desk().held.as_deref(),
        Some("HELD: no show is on air, so the list waits for Next.")
    );
}

#[tokio::test]
async fn a_list_waiting_for_next_waits_and_the_last_row_ends_the_list() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], false).await;
    w.on_air(Some((w.steeped, "steeped")));
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);
    assert_eq!(w.on_desk().state, ListState::WaitsForNext);

    let w = playing(&[Some("Low Tide")]).await;
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);
    assert_eq!(w.on_desk().state, ListState::Ended, "ended, not held");
}

#[tokio::test]
async fn a_late_end_missed_events_and_a_lost_end_hold_the_list() {
    // An end followed too late.
    let w = playing(&[Some("Low Tide"), Some("Salt Road")]).await;
    let e = run_out(&w).await;
    w.hub.with_inner(|i| {
        if let Some(f) = i.playlists.finished.as_mut() {
            f.at_ms -= FOLLOW_WITHIN_MS + 1_000;
        }
    });
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);
    assert!(w.on_desk().held.unwrap().contains("too long ago"));

    // The follower missed events.
    let w = playing(&[Some("Low Tide"), Some("Salt Road")]).await;
    w.hub.poll_once().await;
    w.hub.missed_plays(3);
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 1);
    assert!(w.on_desk().held.unwrap().contains("were missed"));

    // The row went from the desk and its end was never read.
    let w = playing(&[Some("Low Tide"), Some("Salt Road")]).await;
    w.hub.poll_once().await;
    w.fake.lock().unwrap().sounding.clear();
    w.hub.with_inner(|i| {
        i.carts
            .sounding
            .iter_mut()
            .for_each(|s| s.started_ms -= 3_000);
        if let Some(p) = i.playlists.playing.as_mut() {
            p.started_ms -= 3_000;
        }
    });
    w.hub.poll_once().await;
    let d = w.on_desk();
    assert!(d.playing.is_none());
    assert_eq!(
        d.held.as_deref(),
        Some("HELD: Low Tide stopped at the desk, and its end was not read.")
    );
    for _ in 0..3 {
        w.hub.poll_once().await;
    }
    assert_eq!(w.fired().len(), 1);
}

#[tokio::test]
async fn at_a_handover_the_old_shows_row_runs_out_and_nothing_starts() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], true).await;
    let kettle = Uuid::new_v4();
    let haul = w
        .carts
        .iter()
        .find(|c| c.label == "Haul Away")
        .unwrap()
        .clone();
    let theirs = list_of(Uuid::new_v4(), Some((w.steeped, "steeped")), &[Some(&haul)]);
    let station = w.hub.read_inner(|i| i.playlists.lists[0].clone());
    w.lists(
        vec![station, theirs.clone()],
        vec![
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
                next: Some(theirs.rows[0].id),
            },
        ],
    );
    // Eilidh's show has the air and no list of its own: the station's list plays through.
    w.on_air(Some((kettle, "morning-kettle")));
    w.hub
        .playlist_next(Some(w.rows[0]), "Eilidh Fraser-MacLeod")
        .await
        .unwrap();
    // The post: Steeped's list is on the desk.
    w.on_air(Some((w.steeped, "steeped")));
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(
        w.fired().len(),
        1,
        "no sound starts because the show changed"
    );
    let d = w.on_desk();
    assert_eq!(d.playlist, theirs.id);
    assert_eq!(
        d.state,
        ListState::WaitsForNext,
        "his list is not held for her row"
    );
}

#[tokio::test]
async fn the_follower_task_follows_on_its_own() {
    let w = playing(&[Some("Low Tide"), Some("Salt Road")]).await;
    w.hub.spawn_play_through();
    run_out(&w).await;
    let mut waited = Duration::ZERO;
    while w.fired().len() < 2 && waited < Duration::from_secs(3) {
        tokio::time::sleep(Duration::from_millis(20)).await;
        waited += Duration::from_millis(20);
    }
    assert_eq!(w.fired(), [w.cart("Low Tide"), w.cart("Salt Road")]);
    assert!(w.on_desk().last.unwrap().through);
}

// ADR-0304 point 9: handing the air to automation stops a playlist that is playing on by
// itself. Before 1.4's fix the mode changed nothing here: the row played on, and when it ran
// out play-through started the next one, so this test fails there at the stop.
#[tokio::test]
async fn handing_the_air_to_automation_stops_a_list_playing_through_and_holds_it() {
    let w = playing(&[
        Some("Low Tide"),
        Some("Salt Road"),
        Some("Haul Away"),
        Some("Low Tide"),
    ])
    .await;
    w.hub.poll_once().await;
    w.hub.set_mode(crate::desk::StationMode::Auto).await;
    // The row fades as Stop fades it.
    w.fake.lock().unwrap().finish_fades();
    w.hub.poll_once().await;
    let e = w.hub.cart_plays().last().cloned().expect("Low Tide's end");
    assert_eq!(
        e.end.as_deref(),
        Some("stopped"),
        "the row was not stopped: {e:?}"
    );
    w.hub.follow(&e).await;
    assert_eq!(w.fired(), [w.cart("Low Tide")], "nothing follows it");
    let d = w.on_desk();
    assert_eq!(d.state, ListState::Held);
    assert_eq!(
        d.held.as_deref(),
        Some("HELD: the air was handed to automation, so the list waits for Next.")
    );
    assert_eq!(d.next, Some(w.rows[1]), "the mark stays");

    // Saying auto again (the settings are read every few seconds) changes nothing more.
    w.hub.set_mode(crate::desk::StationMode::Auto).await;
    assert_eq!(w.fired().len(), 1);

    // Next still plays, unheard while automation has the air; its end starts nothing.
    w.hub
        .playlist_next(Some(w.rows[1]), "Finlay Grant")
        .await
        .unwrap();
    let e = run_out(&w).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired().len(), 2, "nothing starts by itself in auto");
    assert_eq!(w.on_desk().state, ListState::Held);

    // The air taken back: Next plays, and play-through follows again.
    w.hub.set_mode(crate::desk::StationMode::Live).await;
    w.hub
        .playlist_next(Some(w.rows[2]), "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(w.on_desk().state, ListState::PlaysThrough);
}

#[tokio::test]
async fn a_row_that_ran_out_a_moment_before_the_air_went_to_automation_is_not_followed() {
    let w = playing(&[Some("Low Tide"), Some("Salt Road")]).await;
    let e = run_out(&w).await;
    w.hub.set_mode(crate::desk::StationMode::Auto).await;
    w.hub.follow(&e).await;
    assert_eq!(w.fired(), [w.cart("Low Tide")]);
    assert_eq!(w.on_desk().state, ListState::Held);
}

#[tokio::test]
async fn a_list_that_waits_for_next_is_left_as_it_is_when_the_air_goes_to_automation() {
    let w = world(&[Some("Low Tide"), Some("Salt Road")], false).await;
    w.on_air(Some((w.steeped, "steeped")));
    w.hub
        .playlist_next(Some(w.rows[0]), "Finlay Grant")
        .await
        .unwrap();
    w.hub.poll_once().await;
    w.hub.set_mode(crate::desk::StationMode::Auto).await;
    let d = w.on_desk();
    assert_eq!(d.state, ListState::WaitsForNext);
    assert!(d.playing.is_some(), "its row plays on, unheard");
}
