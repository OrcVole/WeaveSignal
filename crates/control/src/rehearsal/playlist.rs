// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The playlist in the rehearsal studio (1.4; the design note `1-4-dj-playlist.md`, section 6's
//! Rehearsal row and step 9): Next, Stop and Cue through `POST /api/v1/rehearsal/commands`.
//!
//! - **Which list.** The one the live desk would play for the rehearsed show: its own list on
//!   its desk, else the station's ([`crate::playlists::PlaylistBook::on_desk`] with the
//!   session's show).
//! - **Its own mark.** The rehearsal keeps a mark of its own, in memory, for the session: it
//!   starts where the live mark stands when the session first reads the list (or when another
//!   list is put on the desk), and it ends with the session. Nothing here writes the live mark,
//!   the list's run or the database.
//! - **Nothing logged.** The rows fire at the rehearsal desk, whose plays are never read for the
//!   per-play log (see the module above).
//! - **No play-through.** Nothing follows a row that runs out: the list says
//!   [`REHEARSAL_WORDS`], whatever its setting.
//! - **A move to the live studio carries no mark.** The move ends the session, and the mark
//!   goes with it.

use uuid::Uuid;
use weavesignal_model::playlists::{Playlist, PlaylistRun};

use super::{Inner, Rehearsal, Session};
use crate::desk::DeskStatus;
use crate::hub::{Hub, now_ms};
use crate::playlists::run::{DOUBLE_PRESS_MS, first_playable, passed_over};
use crate::playlists::{LastStartView, ListState, OnDesk, PlaylistProblem, RowPlayed, RowPlaying};

/// What the rehearsal's list says of play-through, which does not run there in 1.4.
pub const REHEARSAL_WORDS: &str = "In rehearsal the list waits for Next.";

/// A row the rehearsal's list started, at the rehearsal desk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RehearsalPlay {
    pub row: Uuid,
    pub cart: Uuid,
    pub label: String,
    /// The rehearsal desk's number for this play.
    pub play: u64,
    pub started_ms: u64,
    pub ends_ms: Option<u64>,
    /// Stop was pressed for it.
    pub stopped: bool,
}

/// The rehearsal's own place in the list, for one session.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RehearsalMark {
    pub session: Uuid,
    pub list: Playlist,
    /// Where the live mark stood when this was taken: a list put on the desk anew starts the
    /// rehearsal's mark there again.
    pub run_next: Option<Uuid>,
    pub next: Option<Uuid>,
    pub playing: Option<RehearsalPlay>,
    pub played: Vec<RowPlayed>,
    pub last: Option<LastStartView>,
    pub skipped: Vec<Uuid>,
}

impl RehearsalMark {
    fn new(session: Uuid, run: &PlaylistRun, list: Playlist) -> Self {
        RehearsalMark {
            session,
            run_next: run.next,
            next: run.next,
            list,
            playing: None,
            played: Vec::new(),
            last: None,
            skipped: Vec::new(),
        }
    }

    /// The list as the rehearsal view shows it, `desk` the rehearsal desk's last answer.
    pub(crate) fn on_desk(&self, desk: Option<&DeskStatus>) -> OnDesk {
        let state = if self.next.is_none() && !self.list.rows.is_empty() {
            ListState::Ended
        } else {
            ListState::WaitsForNext
        };
        let playing = self.playing.as_ref().map(|p| {
            let sounding = desk
                .and_then(|d| d.carts.as_ref())
                .and_then(|c| c.sounding.iter().find(|s| s.play == p.play && !s.cue));
            RowPlaying {
                row: p.row,
                cart: p.cart,
                play: p.play,
                started_ms: p.started_ms,
                ends_ms: match sounding {
                    Some(s) if !s.looping => s.remaining_ms.map(|r| now_ms() + r).or(p.ends_ms),
                    Some(_) => None,
                    None => p.ends_ms,
                },
                stopping: p.stopped || sounding.is_some_and(|s| s.stopping),
            }
        });
        OnDesk {
            playlist: self.list.id,
            show: self.list.show.clone(),
            name: self.list.name.clone(),
            play_through: self.list.play_through,
            state,
            next: self.next,
            playing,
            held: None,
            played: self.played.clone(),
            last: self.last.clone(),
            skipped: self.skipped.clone(),
        }
    }

    /// The row the list started is no longer at the rehearsal desk (it ran out, or was
    /// stopped): it is no longer playing. Nothing follows it.
    fn forget_ended(&mut self, desk: &DeskStatus, now: u64) {
        let Some(p) = &self.playing else {
            return;
        };
        let sounding = desk
            .carts
            .as_ref()
            .is_some_and(|c| c.sounding.iter().any(|s| s.play == p.play && !s.cue));
        // A moment's grace for a fire the desk has not reported yet.
        if !sounding && now.saturating_sub(p.started_ms) >= 1_000 {
            self.playing = None;
        }
    }
}

/// The run and list the live desk would play for `show`.
fn list_for(hub: &Hub, show: &str) -> Option<(PlaylistRun, Playlist)> {
    hub.read_inner(|i| {
        let run = i.playlists.on_desk(Some(show))?.clone();
        let list = i.playlists.list(run.playlist)?.clone();
        Some((run, list))
    })
}

/// Bring the rehearsal's mark up to date with the session and the lists: none without a
/// session or a list; a new one, from the live mark, for a new session or another list; else
/// the list's rows as they stand, the mark kept (a row of it removed: the live mark's place).
fn sync(i: &mut Inner, found: Option<(PlaylistRun, Playlist)>) {
    let session = i.session.as_ref().map(|s| s.id);
    let (Some(session), Some((run, list))) = (session, found) else {
        i.mark = None;
        return;
    };
    match &mut i.mark {
        Some(m) if m.session == session && m.list.id == list.id => {
            if m.next.is_some_and(|n| !list.rows.iter().any(|r| r.id == n)) {
                m.next = run.next;
            }
            m.run_next = run.next;
            m.list = list;
        }
        _ => i.mark = Some(RehearsalMark::new(session, &run, list)),
    }
}

impl Rehearsal {
    /// Follow the lists: the mark is kept up to date at each look at the rehearsal desk.
    pub fn sync_playlist(&self, hub: &Hub) {
        let show = self.lock().session.as_ref().map(|s| s.show_slug.clone());
        let found = show.and_then(|s| list_for(hub, &s));
        self.change(|i| {
            sync(i, found);
            if let (Some(m), Some(d)) = (i.mark.as_mut(), i.desk.as_ref()) {
                m.forget_ended(d, now_ms());
            }
        });
    }

    /// The mark as it stands, after bringing it up to date.
    fn mark_now(&self, hub: &Hub) -> Result<RehearsalMark, PlaylistProblem> {
        self.sync_playlist(hub);
        self.lock().mark.clone().ok_or(PlaylistProblem::NotOnDesk)
    }

    /// `F8` in rehearsal: play the NEXT row (past the rows that cannot play) at the rehearsal
    /// desk, fade the row of the list that sounds, and move the rehearsal's mark down one.
    /// `expect`, the row the window shows as NEXT: if the mark has moved since, nothing starts.
    pub(crate) async fn playlist_next(
        &self,
        hub: &Hub,
        session: &Session,
        expect: Option<Uuid>,
        by: &str,
    ) -> Result<(), PlaylistProblem> {
        let _gate = self.list_gate.lock().await;
        let now = now_ms();
        let mark = self.mark_now(hub)?;
        let label_of = |row: Uuid| {
            mark.list
                .rows
                .iter()
                .find(|r| r.id == row)
                .map(|r| r.label.clone())
                .unwrap_or_default()
        };
        if let Some(e) = expect
            && mark.next != Some(e)
        {
            return Err(PlaylistProblem::Moved(match (&mark.last, mark.next) {
                (Some(l), _) if l.row == e => {
                    format!(
                        "{} already pressed Next: {} is playing.",
                        l.by,
                        label_of(l.row)
                    )
                }
                (_, Some(n)) => format!(
                    "The list moved on since this window read it: NEXT is now {}.",
                    label_of(n)
                ),
                (_, None) => "The list moved on since this window read it, and has ended.".into(),
            }));
        }
        if expect.is_none()
            && let Some(l) = &mark.last
            && now.saturating_sub(l.at_ms) < DOUBLE_PRESS_MS
        {
            return Err(PlaylistProblem::TooSoon(format!(
                "{} started a moment ago; this press of Next was taken as the same press.",
                label_of(l.row)
            )));
        }
        let Some(from) = mark
            .next
            .and_then(|n| mark.list.rows.iter().position(|r| r.id == n))
        else {
            return Err(PlaylistProblem::Ended);
        };
        let (found, skipped) = hub.read_inner(|i| first_playable(&i.carts, &mark.list, from));
        let Some((at, cart)) = found else {
            let words = hub.read_inner(|i| passed_over(&i.carts, &mark.list, &skipped));
            return Err(PlaylistProblem::NothingCanPlay(format!(
                "No row from NEXT on can play: {words}."
            )));
        };
        let (cart, file) = hub.rehearsal_cart(cart.id, &session.show_slug)?;
        let row = mark.list.rows[at].clone();
        let next = mark.list.rows.get(at + 1).map(|r| r.id);
        // A cart sounding at the rehearsal desk cannot be fired again: stop it first.
        let sounding = self.lock().desk.as_ref().is_some_and(|d| {
            d.carts.as_ref().is_some_and(|c| {
                c.sounding
                    .iter()
                    .any(|s| s.cart == cart.id.hyphenated().to_string() && !s.cue && !s.stopping)
            })
        });
        if sounding {
            self.desk
                .cart_stop(cart.id)
                .await
                .map_err(crate::carts::CartProblem::from)?;
        }
        let fired = self
            .desk
            .cart_fire(
                cart.id,
                &file,
                cart.gain_db,
                cart.mode,
                false,
                cart.duration_ms,
            )
            .await
            .map_err(crate::carts::CartProblem::from)?;
        let before = mark.playing.clone().filter(|p| !p.stopped);
        let ends_ms = (cart.mode != weavesignal_model::carts::CartMode::Bed)
            .then_some(now + u64::from(cart.duration_ms));
        self.change(|i| {
            if let Some(m) = i.mark.as_mut()
                && m.session == mark.session
                && m.list.id == mark.list.id
            {
                m.playing = Some(RehearsalPlay {
                    row: row.id,
                    cart: cart.id,
                    label: cart.label.clone(),
                    play: fired.play,
                    started_ms: now,
                    ends_ms,
                    stopped: false,
                });
                m.played.retain(|p| p.row != row.id);
                m.played.push(RowPlayed {
                    row: row.id,
                    started_ms: now,
                });
                m.last = Some(LastStartView {
                    row: row.id,
                    by: by.to_owned(),
                    through: false,
                    at_ms: now,
                });
                m.skipped = skipped;
                m.next = next;
            }
        });
        tracing::info!(playlist = %mark.list.id, row = %row.id, cart = %cart.id, "a playlist row started in rehearsal");
        if let Some(b) = before
            && b.cart != cart.id
            && let Err(e) = self.desk.cart_stop(b.cart).await
        {
            tracing::warn!(cart = %b.cart, error = %e, "the rehearsal list's row before could not be faded");
        }
        Ok(())
    }

    /// `F9` in rehearsal: fade the row the list started. The mark stays.
    pub(crate) async fn playlist_stop(&self, hub: &Hub) -> Result<(), PlaylistProblem> {
        let _gate = self.list_gate.lock().await;
        let mark = self.mark_now(hub)?;
        let Some(p) = mark.playing.filter(|p| !p.stopped) else {
            return Err(PlaylistProblem::NothingSounding);
        };
        self.desk
            .cart_stop(p.cart)
            .await
            .map_err(crate::carts::CartProblem::from)?;
        self.change(|i| {
            if let Some(q) = i.mark.as_mut().and_then(|m| m.playing.as_mut())
                && q.play == p.play
            {
                q.stopped = true;
            }
        });
        Ok(())
    }

    /// `⇧F8` in rehearsal: cue the NEXT row into the presenters' ears at the rehearsal desk, or
    /// take the cue out. The mark does not move.
    pub(crate) async fn playlist_cue(
        &self,
        hub: &Hub,
        session: &Session,
    ) -> Result<(), PlaylistProblem> {
        let _gate = self.list_gate.lock().await;
        let mark = self.mark_now(hub)?;
        let Some(from) = mark
            .next
            .and_then(|n| mark.list.rows.iter().position(|r| r.id == n))
        else {
            return Err(PlaylistProblem::Ended);
        };
        let (found, skipped) = hub.read_inner(|i| first_playable(&i.carts, &mark.list, from));
        let Some((_, cart)) = found else {
            let words = hub.read_inner(|i| passed_over(&i.carts, &mark.list, &skipped));
            return Err(PlaylistProblem::NothingCanPlay(format!(
                "No row from NEXT on can play: {words}."
            )));
        };
        let (cart, file) = hub.rehearsal_cart(cart.id, &session.show_slug)?;
        let cued = self.lock().desk.as_ref().is_some_and(|d| {
            d.carts.as_ref().is_some_and(|c| {
                c.sounding
                    .iter()
                    .any(|s| s.cart == cart.id.hyphenated().to_string() && s.cue)
            })
        });
        let sent = if cued {
            self.desk.cart_stop_all(Some(true)).await.map(|_| ())
        } else {
            self.desk
                .cart_fire(
                    cart.id,
                    &file,
                    cart.gain_db,
                    cart.mode,
                    true,
                    cart.duration_ms,
                )
                .await
                .map(|_| ())
        };
        sent.map_err(|e| PlaylistProblem::Cart(e.into()))
    }
}
