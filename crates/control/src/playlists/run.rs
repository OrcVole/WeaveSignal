// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The list on the desk (1.4; design note sections 2, 4 and 6): Next, Stop and Cue, the mark,
//! rows passed over, the same cart twice, a desk that went away or started again, and the show
//! changing.
//!
//! **Which list.** Next acts on the show's own list if the show the station's step comes from
//! (the show on air, or between shows the show last on air: the show whose own carts fire) has
//! one on the desk, else on the station's. So at a handover the desk moves to the next show's
//! list at the post, with its mark where its DJ left it while preparing, and no sound starts
//! because the show changed.
//!
//! **One at a time.** Every start, stop and cue of a list, and every change of what is on a desk,
//! is made behind the hub's playlist gate. A press of Next says which row it expects to play;
//! behind the gate, a second press finds the mark moved and starts nothing ("Shona Campbell
//! already pressed Next"). A press with no row named is taken as a second press if a row started
//! less than a second ago, as is any press within a second of a start by play-through.
//!
//! **Nothing starts after anything unexpected.** A row that will not start stays NEXT, and the
//! list is HELD; a desk that starts again cuts off the row, and the list is HELD; a desk that
//! misses a status request holds play-through (the row may still be playing, so it stays the
//! list's); a row that fails part-way leaves it HELD with a serious notice. HELD is cleared only by
//! the next Next (or by putting another list on the desk). Which row is sounding is kept in memory
//! only: after the control plane starts again nothing is known to sound, so nothing follows.
//!
//! **What the desk does not do.** The desk stops carts by cart, not by play: Next fades the row
//! before it by asking the desk to stop that row's cart, which also fades that cart if a key
//! fired it as well. And `fire` refuses a cart already on air, so a row whose cart is on air is
//! stopped first and started again from the top (the same cart twice running).

use uuid::Uuid;
use weavesignal_model::playlists::{self, Mark, PlaylistRun};

use super::{PlaylistBook, PlaylistProblem};
use crate::carts::{CartCommand, Owner};
use crate::desk::PlayEvent;
use crate::hub::{Hub, now_ms};
use crate::studio::Tone;

/// A press of Next this soon after a start is a second press, not a new one.
pub(crate) const DOUBLE_PRESS_MS: u64 = 1_000;
/// A row the desk has not reported for this long after it started, with no end read, was lost.
/// Longer than the wall's own grace for a fire the desk has not reported yet (1 s).
pub(crate) const LOST_AFTER_MS: u64 = 2_000;

/// A row a list started that is sounding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListPlay {
    /// The owner of the list (`None`: the station's).
    pub owner: Option<Uuid>,
    pub playlist: Uuid,
    pub row: Uuid,
    pub cart: Uuid,
    pub label: String,
    /// The desk's number for this play, and when that desk started: play numbers start again
    /// with the desk.
    pub play: u64,
    pub desk_started_ms: u64,
    pub started_ms: u64,
    pub ends_ms: Option<u64>,
    /// The schedule's show on air when it started (`None`: between shows); play-through needs
    /// the same show still on air.
    pub show_on_air: Option<Uuid>,
    /// Started by play-through.
    pub through: bool,
    /// A key asked for it to stop (Stop, its own key, Fade all, End show): whatever end the desk
    /// then reports, nothing follows it.
    pub stop_asked: bool,
}

/// How the last row that was playing ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finished {
    pub play: ListPlay,
    /// `ran_out`, `stopped` or `failed`, as the desk said.
    pub end: String,
    /// When its end was read.
    pub at_ms: u64,
}

/// The last start a list made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LastStart {
    pub row: Uuid,
    pub label: String,
    /// Who pressed Next, by name; empty for play-through.
    pub by: String,
    pub through: bool,
    pub at_ms: u64,
}

/// Who starts a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Key,
    Through,
}

/// The first row from the mark that can play, and the rows passed over on the way: a row whose
/// cart is off the wall (REMOVED) or whose file is not on the disk (FILE MISSING).
pub(crate) fn first_playable(
    wall: &crate::carts::CartWall,
    list: &playlists::Playlist,
    from: usize,
) -> (Option<(usize, weavesignal_model::carts::Cart)>, Vec<Uuid>) {
    let mut skipped = Vec::new();
    for (at, r) in list.rows.iter().enumerate().skip(from) {
        let cart = r.cart.and_then(|c| wall.carts.iter().find(|w| w.id == c));
        match cart {
            Some(c) if !wall.missing.contains(&c.id) => return (Some((at, c.clone())), skipped),
            _ => skipped.push(r.id),
        }
    }
    (None, skipped)
}

/// The words for rows passed over: `Low Tide (FILE MISSING), Haul Away (REMOVED)`.
pub(crate) fn passed_over(
    wall: &crate::carts::CartWall,
    list: &playlists::Playlist,
    rows: &[Uuid],
) -> String {
    rows.iter()
        .filter_map(|id| list.rows.iter().find(|r| r.id == *id))
        .map(|r| {
            let on_wall = r.cart.is_some_and(|c| wall.carts.iter().any(|w| w.id == c));
            format!(
                "{} ({})",
                r.label,
                if on_wall { "FILE MISSING" } else { "REMOVED" }
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Why a press that named the row it expected starts nothing.
fn moved_words(last: Option<&LastStart>, expected: Uuid, next: Option<String>) -> String {
    match last {
        Some(l) if l.row == expected && l.through => {
            format!("Play-through already started {}.", l.label)
        }
        Some(l) if l.row == expected && !l.by.is_empty() => {
            format!("{} already pressed Next: {} is playing.", l.by, l.label)
        }
        _ => match next {
            Some(n) => format!("The list moved on since this window read it: NEXT is now {n}."),
            None => "The list moved on since this window read it, and has ended.".into(),
        },
    }
}

impl PlaylistBook {
    /// A key asked for `cart` (`None`: everything on air) to stop: the list's row, if that is
    /// it, ends as stopped, so nothing follows it.
    pub(crate) fn stop_asked(&mut self, cart: Option<Uuid>) {
        if let Some(p) = &mut self.playing
            && cart.is_none_or(|c| c == p.cart)
        {
            p.stop_asked = true;
        }
        // A row that ran out a moment ago, before play-through got to it: nothing follows it.
        if self
            .finished
            .as_ref()
            .is_some_and(|f| cart.is_none_or(|c| c == f.play.cart))
        {
            self.finished = None;
        }
    }

    /// The follower missed play events: whatever the list started may have ended unseen. The
    /// list holds; the words, if a row was playing or had just ended.
    pub(crate) fn missed(&mut self, n: u64) -> Option<String> {
        let owner = match (&self.playing, &self.finished) {
            (Some(p), _) => p.owner,
            (None, Some(f)) => f.play.owner,
            (None, None) => return None,
        };
        self.finished = None;
        let words = format!(
            "HELD: {n} of the desk's play events were missed, so play-through waits for Next."
        );
        self.held.insert(owner, words.clone());
        Some(words)
    }

    /// The row the list started is no longer at the desk, and its end was never read (the
    /// events could not be read, or were lost): it is no longer playing, and the list holds.
    pub(crate) fn lost_end(&mut self, wall: &crate::carts::CartWall, now: u64) -> Option<String> {
        let p = self.playing.as_ref()?;
        if now.saturating_sub(p.started_ms) < LOST_AFTER_MS
            || wall.sounding.iter().any(|s| s.play == p.play && !s.cue)
        {
            return None;
        }
        let p = self.playing.take()?;
        let words = format!(
            "HELD: {} stopped at the desk, and its end was not read.",
            p.label
        );
        self.held.insert(p.owner, words.clone());
        Some(words)
    }

    /// The desk did not answer a status request (one timeout is enough). It may well be playing
    /// the row still, so the row stays the list's (Stop and the next Next still fade it); only
    /// play-through holds, once. The words, if this held the list.
    pub(crate) fn desk_silent(&mut self) -> Option<String> {
        let owner = self.playing.as_ref()?.owner;
        if self.held.contains_key(&owner) {
            return None;
        }
        let words = "HELD: the desk is not answering, so play-through waits for Next.".to_owned();
        self.held.insert(owner, words.clone());
        Some(words)
    }

    /// The desk started again, and its carts stopped with it: the row the list started was cut
    /// off. The list is HELD; the words, if a row was playing.
    pub(crate) fn desk_gone(&mut self, why: &str) -> Option<String> {
        let p = self.playing.take()?;
        self.finished = None;
        let words = format!("{why}. {} was cut off.", p.label);
        self.held.insert(p.owner, words.clone());
        Some(words)
    }

    /// A play event the desk reported, from the desk that started at `desk_started_ms`. The end
    /// of the row the list started is kept for play-through; a row that failed part-way leaves
    /// the list HELD, and the words are returned for a serious notice.
    pub(crate) fn play_event(&mut self, e: &PlayEvent, desk_started_ms: u64) -> Option<String> {
        if e.event != "ended" || e.cue {
            return None;
        }
        let p = self.playing.as_ref()?;
        if p.play != e.play
            || p.desk_started_ms != desk_started_ms
            || Uuid::parse_str(&e.cart).ok() != Some(p.cart)
        {
            return None;
        }
        let p = self.playing.take()?;
        let end = e.end.clone().unwrap_or_default();
        let words = (end == "failed").then(|| {
            let words = match &e.error {
                Some(why) => format!("{} failed part-way: {why}.", p.label),
                None => format!("{} failed part-way.", p.label),
            };
            self.held.insert(p.owner, words.clone());
            words
        });
        self.finished = Some(Finished {
            play: p,
            end,
            at_ms: now_ms(),
        });
        words
    }

    /// Forget which rows of a list have played: it starts again.
    fn forget_played(&mut self, list: Uuid) {
        let rows: Vec<Uuid> = self
            .list(list)
            .map(|l| l.rows.iter().map(|r| r.id).collect())
            .unwrap_or_default();
        self.played.retain(|r, _| !rows.contains(r));
    }
}

impl Hub {
    /// A command of the wall's route, by whoever sent it: a playlist's (1.4) or a cart's.
    pub async fn command_as(&self, cmd: &CartCommand, by: &str) -> Result<(), PlaylistProblem> {
        match cmd {
            CartCommand::PlaylistNext { expect } => self.playlist_next(*expect, by).await,
            CartCommand::PlaylistStop => self.playlist_stop().await,
            CartCommand::PlaylistCue => self.playlist_cue().await,
            other => self
                .cart_command(other)
                .await
                .map_err(PlaylistProblem::from),
        }
    }

    /// `F8`: play the list's NEXT row, fading the row of the list that sounds; `expect` is the
    /// row the window showed as NEXT.
    pub async fn playlist_next(
        &self,
        expect: Option<Uuid>,
        by: &str,
    ) -> Result<(), PlaylistProblem> {
        let _gate = self.playlist_gate.lock().await;
        self.start_next(expect, by, Origin::Key).await
    }

    /// The list on the desk, its run and what the list last did, read at once.
    fn desk_list(
        &self,
    ) -> Option<(
        PlaylistRun,
        playlists::Playlist,
        Option<LastStart>,
        Option<ListPlay>,
    )> {
        self.read_inner(|i| {
            let step = i.studio.step_show().map(|s| s.slug.clone());
            let run = i.playlists.on_desk(step.as_deref())?.clone();
            let list = i.playlists.list(run.playlist)?.clone();
            Some((
                run,
                list,
                i.playlists.last.clone(),
                i.playlists.playing.clone(),
            ))
        })
    }

    /// Start the NEXT row. Called behind the gate.
    pub(crate) async fn start_next(
        &self,
        expect: Option<Uuid>,
        by: &str,
        origin: Origin,
    ) -> Result<(), PlaylistProblem> {
        let now = now_ms();
        let Some((run, list, last, playing)) = self.desk_list() else {
            return Err(PlaylistProblem::NotOnDesk);
        };
        let label_of = |row: Uuid| {
            list.rows
                .iter()
                .find(|r| r.id == row)
                .map(|r| r.label.clone())
                .unwrap_or_default()
        };
        if origin == Origin::Key {
            if let Some(e) = expect
                && run.next != Some(e)
            {
                return Err(PlaylistProblem::Moved(moved_words(
                    last.as_ref(),
                    e,
                    run.next.map(label_of),
                )));
            }
            if let Some(l) = &last
                && now.saturating_sub(l.at_ms) < DOUBLE_PRESS_MS
                && (expect.is_none() || l.through)
            {
                return Err(PlaylistProblem::TooSoon(format!(
                    "{} started a moment ago; this press of Next was taken as the same press.",
                    l.label
                )));
            }
        }
        let Some(mark) = run.next else {
            return Err(PlaylistProblem::Ended);
        };
        let Some(from) = list.rows.iter().position(|r| r.id == mark) else {
            return Err(PlaylistProblem::Ended);
        };
        let (found, skipped) = self.read_inner(|i| first_playable(&i.carts, &list, from));
        let Some((at, cart)) = found else {
            let words = self.read_inner(|i| passed_over(&i.carts, &list, &skipped));
            let words = format!("No row from NEXT on can play: {words}.");
            if origin == Origin::Through {
                self.hold(run.show_id, &words);
            }
            return Err(PlaylistProblem::NothingCanPlay(words));
        };
        let row = list.rows[at].clone();
        let next = list.rows.get(at + 1).map(|r| r.id);
        // The row before, of this list, if it still sounds: it fades as this one starts.
        let before = playing.filter(|p| p.playlist == list.id && !p.stop_asked);
        // A cart on air cannot be fired again: stop it first, and start it from the top.
        let on_air = self.read_inner(|i| {
            i.carts
                .sounding
                .iter()
                .any(|s| s.cart == cart.id && !s.cue && !s.stopping)
        });
        let fired = if on_air {
            match self.stop_cart(cart.id).await {
                Ok(()) => self.fire_play(cart.id, false).await,
                Err(e) => Err(e),
            }
        } else {
            self.fire_play(cart.id, false).await
        };
        let fired = match fired {
            Ok(f) => f,
            Err(e) => {
                // Nothing else is tried: the row stays NEXT (past the rows passed over), and
                // nothing follows by itself until the next press.
                let words = format!("{} did not start: {e}", cart.label);
                self.hold(run.show_id, &words);
                self.with_inner(|i| {
                    i.playlists.skipped = skipped.clone();
                    if let Some(r) = i
                        .playlists
                        .runs
                        .iter_mut()
                        .find(|r| r.show_id == run.show_id && r.playlist == list.id)
                    {
                        r.next = Some(row.id);
                    }
                });
                if row.id != mark {
                    self.save_mark(&run, list.id, Some(row.id)).await;
                }
                tracing::warn!(playlist = %list.id, row = %row.id, cart = %cart.id, error = %e, "a playlist row did not start");
                return Err(PlaylistProblem::Cart(e));
            }
        };
        // The new row is the list's from the desk's answer on, before anything else is awaited:
        // a poll in between must find its end.
        let ends_ms = (cart.mode != weavesignal_model::carts::CartMode::Bed)
            .then_some(now + u64::from(cart.duration_ms));
        let through = origin == Origin::Through;
        self.with_inner(|i| {
            let show_on_air = i.studio.step_show_on_air();
            let desk_started_ms = i.carts.desk_started_ms;
            let p = &mut i.playlists;
            p.playing = Some(ListPlay {
                owner: run.show_id,
                playlist: list.id,
                row: row.id,
                cart: cart.id,
                label: cart.label.clone(),
                play: fired.play,
                desk_started_ms,
                started_ms: now,
                ends_ms,
                show_on_air,
                through,
                stop_asked: false,
            });
            p.finished = None;
            p.played.insert(row.id, now);
            p.last = Some(LastStart {
                row: row.id,
                label: cart.label.clone(),
                by: if through {
                    String::new()
                } else {
                    by.to_owned()
                },
                through,
                at_ms: now,
            });
            p.skipped = skipped;
            p.held.remove(&run.show_id);
            if let Some(r) = p
                .runs
                .iter_mut()
                .find(|r| r.show_id == run.show_id && r.playlist == list.id)
            {
                r.next = next;
            }
        });
        tracing::info!(
            playlist = %list.id, row = %row.id, cart = %cart.id, play = fired.play, through,
            by = %by, "a playlist row started"
        );
        // The show on air by the schedule itself, which play-through compares at the row's end:
        // the step read above can be 3 s behind at the start of a slot.
        if let Ok(on_air) = self.show_on_air_now().await {
            self.with_inner(|i| {
                if let Some(p) = i.playlists.playing.as_mut()
                    && p.play == fired.play
                {
                    p.show_on_air = on_air;
                }
            });
        }
        // Then the row before fades (its stop is not the new row's: another cart).
        if let Some(b) = &before
            && b.cart != cart.id
            && let Err(e) = self.stop_cart(b.cart).await
        {
            tracing::warn!(cart = %b.cart, error = %e, "the playlist's row before could not be faded");
        }
        self.save_mark(&run, list.id, next).await;
        Ok(())
    }

    /// Hold an owner's list, with the words why and a notice for the desk.
    pub(crate) fn hold(&self, owner: Option<Uuid>, words: &str) {
        self.with_inner(|i| {
            i.playlists.held.insert(owner, words.to_owned());
            i.studio.playlist_notice(
                now_ms(),
                Tone::Warning,
                "playlist.held",
                "Playlist held".into(),
                words.to_owned(),
            );
        });
    }

    /// Keep the mark in the database, while the list is still the one on that desk. A mark that
    /// cannot be kept stays in memory until the lists are next read.
    async fn save_mark(&self, run: &PlaylistRun, list: Uuid, next: Option<Uuid>) {
        let Some((pool, station)) = &self.carts.db else {
            return;
        };
        match playlists::move_mark(pool, *station, run.show_id, list, next).await {
            Ok(true) => {}
            Ok(false) => {
                tracing::info!(playlist = %list, "the mark was not kept: the list left the desk or its row went")
            }
            Err(e) => {
                tracing::warn!(playlist = %list, error = %e, "the playlist's mark was not kept in the database")
            }
        }
    }

    /// `F9`: fade the row the list started. The mark stays, and nothing follows it.
    pub async fn playlist_stop(&self) -> Result<(), PlaylistProblem> {
        let _gate = self.playlist_gate.lock().await;
        let (playing, just_ended) = self.with_inner(|i| {
            // A row that ran out a moment ago and that play-through has not followed yet: Stop
            // means nothing follows it.
            let just_ended = i.playlists.finished.take().is_some();
            (i.playlists.playing.clone(), just_ended)
        });
        let Some(p) = playing else {
            return if just_ended {
                Ok(())
            } else {
                Err(PlaylistProblem::NothingSounding)
            };
        };
        self.stop_cart(p.cart).await?;
        // A play the desk no longer has will never report its end.
        self.with_inner(|i| {
            if !i.carts.sounding.iter().any(|s| s.play == p.play) {
                i.playlists.playing = None;
            }
        });
        Ok(())
    }

    /// `⇧F8`: cue the NEXT row (past rows that cannot play) into the presenters' ears, or take
    /// it out of the cue. The mark does not move.
    pub async fn playlist_cue(&self) -> Result<(), PlaylistProblem> {
        let _gate = self.playlist_gate.lock().await;
        let Some((run, list, _, _)) = self.desk_list() else {
            return Err(PlaylistProblem::NotOnDesk);
        };
        let Some(from) = run
            .next
            .and_then(|m| list.rows.iter().position(|r| r.id == m))
        else {
            return Err(PlaylistProblem::Ended);
        };
        let (found, skipped) = self.read_inner(|i| first_playable(&i.carts, &list, from));
        let Some((_, cart)) = found else {
            let words = self.read_inner(|i| passed_over(&i.carts, &list, &skipped));
            return Err(PlaylistProblem::NothingCanPlay(format!(
                "No row from NEXT on can play: {words}."
            )));
        };
        self.cart_command(&CartCommand::Cue { cart: cart.id })
            .await
            .map_err(PlaylistProblem::from)
    }

    /// Put one of an owner's lists on the desk, with the mark where `mark` says, or (`None`)
    /// take the owner's list off the desk. Nothing starts.
    pub async fn set_playlist_run(
        &self,
        owner: &Owner,
        playlist: Option<Uuid>,
        mark: Mark,
    ) -> Result<(), PlaylistProblem> {
        let (pool, station) = self.playlist_db()?;
        let _gate = self.playlist_gate.lock().await;
        let before = self.read_inner(|i| {
            i.playlists
                .runs
                .iter()
                .find(|r| r.show_id == owner.id())
                .map(|r| r.playlist)
        });
        let next = playlists::set_run(pool, station, owner.id(), playlist, mark).await?;
        tracing::info!(show = ?owner.slug(), playlist = ?playlist, next = ?next, "a playlist's place on the desk");
        self.load_playlists().await?;
        self.with_inner(|i| {
            let p = &mut i.playlists;
            if before != playlist {
                // Another list, or none: what held the old one is no longer news.
                p.held.remove(&owner.id());
            }
            if let Some(list) = playlist
                && (before != playlist || mark == Mark::First)
            {
                p.forget_played(list);
            }
        });
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
