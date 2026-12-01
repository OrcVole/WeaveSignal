// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Play-through (1.4; design note sections 2 and 7): when a row the list started runs out, the
//! next row starts by itself. It is the only part of the playlists that starts sound with nobody
//! pressing a key, so it does so only when every one of these holds ([`decide`]):
//!
//! - the desk said the row **ran out** (`ran_out`), not `stopped` or `failed`, and no key asked
//!   for it to stop (Stop, its own key, Fade all, End show), even a moment before it ran out;
//! - it is the very play the list started, on the same desk (a desk that started again numbers
//!   its plays from 1), not a cue, and its end was read less than [`FOLLOW_WITHIN_MS`] ago;
//! - its list is still the one on the desk, with play-through on, and not HELD;
//! - **the show's slot**: the schedule has the same show on air as when the row started, and for
//!   a show's own list, that show. Between shows, once the slot has ended, or once another show
//!   has the air, it starts nothing: the list says HELD and waits for Next. The desk outranks
//!   automation while it makes sound, so a list left playing would otherwise hold the air into
//!   the next show's time, or into public time after a keyed show.
//!
//! The show on air is read from the schedule at that moment when there is a database (the
//! step's own rule, [`crate::steps::show_on_air`]), so it is exact at the slot's end; without
//! one, from the step, which is looked at every 3 s.
//!
//! A follower task listens to the play events the per-play log listens to. Each end is taken
//! once, behind the playlists' gate, whether or not anything then starts. If the follower misses
//! events, the list holds.
//!
//! **Automation.** Handing the air to automation stops a list that is playing on by itself
//! (ADR-0304 point 9): the change of mode fades the list's sounding row and holds the list
//! ([`Hub::playlist_to_automation`]), and while automation has the air no end starts a row.

use std::sync::Arc;

use uuid::Uuid;
use weavesignal_model::playlists::PlaylistRun;

use super::run::{Finished, Origin};
use crate::desk::PlayEvent;
use crate::hub::{Hub, now_ms};

/// An end read longer ago than this starts nothing: the list holds instead.
pub(crate) const FOLLOW_WITHIN_MS: u64 = 5_000;

/// Why a list holds once the air is handed to automation (ADR-0304 point 9).
pub(crate) const AUTOMATION_HELD: &str =
    "HELD: the air was handed to automation, so the list waits for Next.";

/// What is true when a row's end comes to be followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    pub now_ms: u64,
    /// When the desk now answering started.
    pub desk_started_ms: u64,
    /// The run on the desk now (by the step's show), if any.
    pub run: Option<PlaylistRun>,
    /// Its list's play-through, read now.
    pub play_through: bool,
    /// Its owner is HELD.
    pub held: bool,
    /// The schedule's show on air now; `None` between shows.
    pub on_air: Option<Uuid>,
    /// Automation has the air (the station's mode is `auto`).
    pub auto: bool,
}

/// What play-through does with a row's end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Through {
    /// Start the NEXT row.
    Start,
    /// Start nothing, and hold the list with these words.
    Hold(String),
    /// Start nothing; the list stays as it is.
    Nothing,
}

/// Whether a row's end starts the next row. Pure: everything it reads is in its arguments.
pub(crate) fn decide(f: &Finished, x: &Facts) -> Through {
    let p = &f.play;
    if f.end != "ran_out" || p.stop_asked {
        return Through::Nothing;
    }
    if x.desk_started_ms != p.desk_started_ms {
        return Through::Nothing;
    }
    let Some(run) = &x.run else {
        return Through::Nothing;
    };
    // Another list on the desk, or another owner's (the next show's, at its post): nothing
    // follows the old row, and the new list is not held for it.
    if run.show_id != p.owner || run.playlist != p.playlist {
        return Through::Nothing;
    }
    if !x.play_through || x.held {
        return Through::Nothing;
    }
    if x.auto {
        return Through::Hold(AUTOMATION_HELD.into());
    }
    if x.now_ms.saturating_sub(f.at_ms) > FOLLOW_WITHIN_MS {
        return Through::Hold(format!(
            "HELD: {} ended {} s ago, too long ago to follow it.",
            p.label,
            x.now_ms.saturating_sub(f.at_ms) / 1_000
        ));
    }
    let Some(now) = x.on_air else {
        return Through::Hold(if p.show_on_air.is_some() {
            "HELD: the show's time has ended, so the list waits for Next.".into()
        } else {
            "HELD: no show is on air, so the list waits for Next.".into()
        });
    };
    if p.show_on_air != Some(now) || p.owner.is_some_and(|o| o != now) {
        return Through::Hold("HELD: another show has the air, so the list waits for Next.".into());
    }
    Through::Start
}

impl Hub {
    /// The schedule's show on air now: from the schedule when there is a database, else from
    /// the step. `Err` with the words when the schedule cannot be read.
    pub(crate) async fn show_on_air_now(&self) -> Result<Option<Uuid>, String> {
        match &self.carts.db {
            Some((pool, station)) => {
                let now_s = i64::try_from(now_ms() / 1_000).unwrap_or(i64::MAX);
                crate::steps::show_on_air(pool, *station, now_s)
                    .await
                    .map(|s| s.map(|s| s.id))
                    .map_err(|e| {
                        format!(
                            "HELD: the schedule cannot be read ({e}), so the list waits for Next."
                        )
                    })
            }
            None => Ok(self.read_studio(|s| s.step_show_on_air())),
        }
    }

    /// Follow a play's end: if it is the end of the row the list started, take it (once) and
    /// start the next row when [`decide`] says so, behind the gate.
    pub(crate) async fn follow(&self, e: &PlayEvent) {
        if e.event != "ended" || e.cue {
            return;
        }
        let _gate = self.playlist_gate.lock().await;
        let cart = Uuid::parse_str(&e.cart).ok();
        let Some(f) = self.with_inner(|i| {
            let ours = i
                .playlists
                .finished
                .as_ref()
                .is_some_and(|f| f.play.play == e.play && Some(f.play.cart) == cart);
            if ours {
                i.playlists.finished.take()
            } else {
                None
            }
        }) else {
            return;
        };
        let on_air = self.show_on_air_now().await;
        let facts = self.read_inner(|i| {
            let step = i.studio.step_show().map(|s| s.slug.clone());
            let run = i.playlists.on_desk(step.as_deref()).cloned();
            let play_through = run
                .as_ref()
                .and_then(|r| i.playlists.list(r.playlist))
                .is_some_and(|l| l.play_through);
            let held = run
                .as_ref()
                .is_some_and(|r| i.playlists.held.contains_key(&r.show_id));
            Facts {
                now_ms: now_ms(),
                desk_started_ms: i.carts.desk_started_ms,
                run,
                play_through,
                held,
                on_air: on_air.as_ref().ok().copied().flatten(),
                auto: i.studio.station_mode() == Some(crate::desk::StationMode::Auto),
            }
        });
        let decided = match on_air {
            // The schedule cannot be read: nothing starts, if anything would have.
            Err(words) if decide(&f, &facts) == Through::Start => Through::Hold(words),
            _ => decide(&f, &facts),
        };
        match decided {
            Through::Nothing => {}
            Through::Hold(words) => {
                tracing::info!(row = %f.play.row, %words, "play-through held");
                self.hold(f.play.owner, &words);
            }
            Through::Start => match self.start_next(None, "", Origin::Through).await {
                Ok(()) => {}
                // The last row ran out: the list has ended, and says so.
                Err(super::PlaylistProblem::Ended | super::PlaylistProblem::NotOnDesk) => {}
                // A row that would not start, or none could: already HELD, with the reason.
                Err(e) => {
                    tracing::info!(error = %e, "play-through started nothing")
                }
            },
        }
    }

    /// The air was handed to automation (ADR-0304 point 9): a list playing on by itself stops.
    /// Its sounding row fades as Stop fades it (so nothing follows it), a row that ran out a
    /// moment ago is not followed, and the list is HELD until the next Next. Only a list that
    /// plays through is stopped (it is the one that would play on by itself); a list that waits
    /// for Next, or has nothing sounding, is left as it is.
    pub(crate) async fn playlist_to_automation(&self) {
        let owner = self.read_inner(|i| {
            let p = &i.playlists;
            p.playing
                .as_ref()
                .map(|p| (p.owner, p.playlist))
                .or_else(|| p.finished.as_ref().map(|f| (f.play.owner, f.play.playlist)))
                .filter(|(_, list)| p.list(*list).is_some_and(|l| l.play_through))
                .map(|(owner, _)| owner)
        });
        let Some(owner) = owner else {
            return;
        };
        match self.playlist_stop().await {
            Ok(()) | Err(super::PlaylistProblem::NothingSounding) => {}
            Err(e) => {
                tracing::warn!(error = %e, "the playlist's row was not stopped when the air went to automation")
            }
        }
        tracing::info!("the air went to automation: the playlist stops and holds");
        self.hold(owner, AUTOMATION_HELD);
    }

    /// The follower missed `n` play events: the list holds.
    pub(crate) fn missed_plays(&self, n: u64) {
        tracing::warn!(missed = n, "play-through missed the desk's play events");
        self.with_inner(|i| {
            if let Some(words) = i.playlists.missed(n) {
                i.studio.playlist_notice(
                    now_ms(),
                    crate::studio::Tone::Warning,
                    "playlist.held",
                    "Playlist held".into(),
                    words,
                );
            }
        });
    }

    /// Follow every play's end from now on, until the process ends: play-through. Started once,
    /// beside the wall (`start_carts`).
    pub fn spawn_play_through(self: &Arc<Self>) {
        let hub = self.clone();
        let mut plays = self.subscribe_plays();
        tokio::spawn(async move {
            loop {
                match plays.recv().await {
                    Ok(e) => hub.follow(&e).await,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => hub.missed_plays(n),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        });
    }
}

#[cfg(test)]
mod tests;
