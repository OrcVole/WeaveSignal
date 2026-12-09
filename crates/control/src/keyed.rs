// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Keyed shows enforced (1.3.2, PLAN 19b; the spike `research/2026-11-24-keyed-spike.md` in the
//! project folder): the control plane's side of keeping a keyed show from the public.
//!
//! **Windows.** A keyed show's *window* is the part of an episode's air time its show's rule
//! keys: from the episode's start to its end, or to the show's `opens_at` when that comes first.
//! Around it go the **margins**: `keys.window_lead_s` before (opening early is harmless), and
//! after it `keys.window_tail_s` plus the desk's profanity delay (the desk sends playout what it
//! took that long ago, so the show's last words reach playout after its scheduled end). A
//! keyed show that overruns its slot is not followed: what the desk sends after the end and the
//! tail is the next show's, and public. When a window runs out at its scheduled end while the
//! station is live and someone is on air at the desk, the studio is warned (`keyed.overrun`),
//! unless another show's slot starts then (ADR-0306 point 5: a real overrun there goes
//! unwarned); no gate changes for it.
//!
//! **The driver** ([`Driver`]) runs a few times a second. While any margined window holds the
//! clock it keeps playout's public gate shut (`keyed.window on`; the spike's gate), writing the
//! window's state beside playout's socket first, so a playout that restarts mid-show starts
//! shut. Each show's shut time is recorded in the database (`keyed_interval`) *before* the gate
//! is told, so the public HLS can be judged by it after a restart. At a change of keyed show it
//! silences the keyed feed for a moment (`keyed.mute`, the spike's question 6), and at each
//! show's end it takes the listener process's keyed mounts down and up (`keyed.stop`,
//! `keyed.start`), which drops every keyed listener there. Every couple of seconds it asks
//! playout how the gate stands and says it again when they differ; a refusal is an alarm in the
//! studio, never skipped.
//!
//! **What the routes read** ([`Live`]): the windows (for a token's life and the show it is
//! for), the shows on now (for the origin's keyed streams), whether the public HLS and RTMP out
//! are held back, how an HLS segment is classified, and the keys revoked or paused lately.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use uuid::Uuid;
use weavesignal_keyed::{Segment, Shut};
use weavesignal_model::StationId;
use weavesignal_model::listener_keys_db as db;

use crate::desk::StationMode;
use crate::hub::{Hub, now_ms};
use crate::playout::PlayoutClient;
use crate::studio::Tone;

/// How far ahead the windows are read: a key redeemed now gets a token for its show's next
/// window within this.
pub const AHEAD_MS: i64 = 14 * 86_400_000;
/// How far back: an episode that started up to a day ago may still be on.
const BEHIND_MS: i64 = 86_400_000;
/// The windows are read again this often (and at once after a rule changes): an episode put
/// on the schedule, moved or put on air is seen within this, which is less than the lead. A
/// station with no keyed show reads only its rules.
const RELOAD_MS: i64 = 2_000;
/// Keys revoked or paused within this long are on the revoked list: longer than any window a
/// whole-window token can cover (an episode lasts at most a day) and its margins.
pub const REVOKED_FOR_MS: i64 = 2 * 86_400_000;

/// An HLS file of the desk's programme (a media playlist or a segment) written longer ago than
/// this is served by no route, public or keyed (ADR-0306 O4). A file is judged by the time it
/// was last written. The station keeps the shut times it judges a file by for a day after they
/// end ([`BEHIND_MS`]; the windows are read by episode start, so they alone do not cover it),
/// so an older file could hold a keyed show the station no longer knows of. The code allows
/// such files where a desk keeps running with video on while its picture has stopped being
/// written (a writer that hangs, a picture thread that died): read in the code, not seen. A
/// stopped desk serves nothing (video is off without its status), and a desk empties its HLS
/// folder when its video starts. Half the day leaves room for any HLS lag; a live stream never
/// needs a file this old. The desk's start-up files
/// ([`weavesignal_keyed::hls_start_up`]) carry no programme and are not judged by age.
pub const JUDGED_FOR_MS: i64 = BEHIND_MS / 2;

/// Whether an HLS programme file written at `written_ms` is too old for the station to judge at
/// `now` (see [`JUDGED_FOR_MS`]): refused, as a file that may hold a keyed show is.
pub fn too_old_to_judge(written_ms: i64, now: i64) -> bool {
    now.saturating_sub(written_ms) > JUDGED_FOR_MS
}

/// What now playing says while a keyed show's window is open and the show's name cannot be read.
const UNNAMED_SHOW: &str = "A show for people with a key";

/// A keyed show's scheduled window, in milliseconds since the Unix epoch, `[start, end)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub show: Uuid,
    pub start_ms: i64,
    pub end_ms: i64,
    /// The window ends because the show opens to everyone then (its rule's `opens_at`, at or
    /// before the episode's end): planned, so the desk is neither counted down to it nor warned.
    pub to_opening: bool,
    /// Another show's episode starts as this window ends (at or before its end, and on after it):
    /// someone on air at the desk then is likely that show's presenter, so the end is not warned
    /// of (ADR-0306 point 5). The desk still counts down to it, and a real overrun of the keyed
    /// show there goes unwarned.
    pub handed_on: bool,
}

/// The margins around every window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Margins {
    /// Shut this long before a window starts.
    pub lead_ms: i64,
    /// Kept shut this long after it ends: the tail setting plus the desk's profanity delay.
    pub tail_ms: i64,
    /// The HLS written this long after a moment may still hold it (`keys.hls_lag_s`): the public
    /// HLS stays held back this long after a window, and a segment is judged by it.
    pub hls_lag_ms: i64,
    /// RTMP out stops this long before a window (`keys.rtmp_lead_s`).
    pub rtmp_lead_ms: i64,
}

impl Window {
    fn shut_from(&self, m: &Margins) -> i64 {
        self.start_ms - m.lead_ms
    }
    fn shut_until(&self, m: &Margins) -> i64 {
        self.end_ms + m.tail_ms
    }
    /// Whether the gate must be shut for this window at `now`.
    pub fn shut_at(&self, m: &Margins, now: i64) -> bool {
        self.shut_from(m) <= now && now < self.shut_until(m)
    }
}

/// The keyed windows of these episodes (`(start_ms, end_ms, show)`) under these rules: an
/// episode whose show's rule is `key` is keyed from its start to its end, or to the show's
/// `opens_at` when that is sooner (from then it is public). Sorted by start. `episodes` is the
/// whole schedule around now, public shows' too: a window is [`Window::handed_on`] when another
/// show's episode starts as it ends.
pub fn windows_of(episodes: &[(i64, i64, Uuid)], access: &[db::Access]) -> Vec<Window> {
    let mut out: Vec<Window> = episodes
        .iter()
        .filter_map(|&(start, end, show)| {
            let a = access.iter().find(|a| a.show_id == show)?;
            if a.rule != "key" {
                return None;
            }
            let opening = a.opens_at_ms.filter(|&at| at <= end);
            let end = opening.unwrap_or(end);
            let handed_on = episodes
                .iter()
                .any(|&(s, e, other)| other != show && start < s && s <= end && e > end);
            (end > start).then_some(Window {
                show,
                start_ms: start,
                end_ms: end,
                to_opening: opening.is_some(),
                handed_on,
            })
        })
        .collect();
    out.sort_by_key(|w| (w.start_ms, w.show));
    out
}

/// Read the keyed windows around `now` from the schedule and the rules.
pub async fn load_windows(
    pool: &sqlx::PgPool,
    station: StationId,
    now: i64,
) -> Result<Vec<Window>, sqlx::Error> {
    let access = db::list_access(pool, station).await?;
    if !access.iter().any(|a| a.rule == "key") {
        return Ok(Vec::new());
    }
    let eps = weavesignal_model::shows::episodes_between(
        pool,
        station,
        (now - BEHIND_MS).div_euclid(1000),
        (now + AHEAD_MS).div_euclid(1000),
    )
    .await?;
    let spans: Vec<(i64, i64, Uuid)> = eps
        .iter()
        .filter_map(|(show, series, ep)| {
            weavesignal_model::shows::air_window(show, series, ep)
                .map(|(s, e)| (s * 1000, e * 1000, show.id))
        })
        .collect();
    Ok(windows_of(&spans, &access))
}

/// What the routes read; kept by the [`Driver`] (and loaded on demand where none runs).
#[derive(Default)]
pub struct Live {
    s: Mutex<LiveState>,
}

#[derive(Default)]
struct LiveState {
    windows: Vec<Window>,
    loaded_ms: Option<i64>,
    margins: Margins,
    /// Each show's recorded shut time (the driver's, and those read back at start).
    intervals: Vec<Shut>,
    revoked: HashSet<String>,
}

impl Live {
    pub fn new(margins: Margins) -> Self {
        let live = Self::default();
        live.s.lock().unwrap().margins = margins;
        live
    }

    pub fn margins(&self) -> Margins {
        self.s.lock().unwrap().margins
    }

    /// The desk's profanity delay now joins the tail (the configured tail plus it).
    pub fn set_margins(&self, m: Margins) {
        self.s.lock().unwrap().margins = m;
    }

    pub fn set_windows(&self, w: Vec<Window>, now: i64) {
        let mut s = self.s.lock().unwrap();
        s.windows = w;
        s.loaded_ms = Some(now);
    }

    /// Read again at the next look (a rule or the schedule changed).
    pub fn stale(&self) {
        self.s.lock().unwrap().loaded_ms = None;
    }

    pub fn needs_load(&self, now: i64) -> bool {
        self.s
            .lock()
            .unwrap()
            .loaded_ms
            .is_none_or(|t| now - t >= RELOAD_MS)
    }

    /// Load the windows when they are older than a few seconds.
    pub async fn refresh(&self, pool: &sqlx::PgPool, station: StationId) {
        let now = now_ms() as i64;
        if !self.needs_load(now) {
            return;
        }
        match load_windows(pool, station, now).await {
            Ok(w) => self.set_windows(w, now),
            Err(e) => tracing::error!(error = %e, "keyed shows: cannot read the windows"),
        }
    }

    pub fn windows(&self) -> Vec<Window> {
        self.s.lock().unwrap().windows.clone()
    }

    /// The shows whose margined window holds `now`.
    pub fn active(&self, now: i64) -> Vec<Uuid> {
        let s = self.s.lock().unwrap();
        let mut v: Vec<Uuid> = s
            .windows
            .iter()
            .filter(|w| w.shut_at(&s.margins, now))
            .map(|w| w.show)
            .collect();
        v.dedup();
        v
    }

    /// The shows whose keyed listeners are still being served at `now`: from a window's lead to
    /// its tail and the time its listeners take to hear it to the end (they are
    /// [`MOUNT_LAG_MS`] behind) and the keyed mounts to be taken down and up again. While two
    /// are, the keyed mounts' buffer may hold the first one's end: no new keyed stream starts.
    pub fn serving(&self, now: i64) -> Vec<Uuid> {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        let mut v: Vec<Uuid> = s
            .windows
            .iter()
            .filter(|w| w.shut_from(&m) <= now && now < w.shut_until(&m) + DROP_AFTER_MS + DOWN_MS)
            .map(|w| w.show)
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// [`Live::serving`] with each show's end held `guard_ms` longer (1.5). A personal stream
    /// address starts no stream while two shows are in this, so a show's stream never reaches a
    /// relay before every edge, whatever its clock, has stopped letting the previous show's
    /// tokens through to that relay (they are good until their show's serving ends, plus the
    /// clock skew, on a clock up to the skew apart).
    pub fn serving_guarded(&self, now: i64, guard_ms: i64) -> Vec<Uuid> {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        let mut v: Vec<Uuid> = s
            .windows
            .iter()
            .filter(|w| {
                w.shut_from(&m) <= now
                    && now < w.shut_until(&m) + DROP_AFTER_MS + DOWN_MS + guard_ms.max(0)
            })
            .map(|w| w.show)
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// When a relay may carry the sound of `show`'s window that starts its margins at
    /// `shut_from_ms` (1.5): after every other show's window that began before it has left the
    /// relay's one keyed mount, `guard_ms` after that window's listeners are dropped (the guard
    /// [`Live::serving_guarded`] keeps). `shut_from_ms` when no such window is that close.
    pub fn listen_from(&self, show: Uuid, shut_from_ms: i64, guard_ms: i64) -> i64 {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        s.windows
            .iter()
            .filter(|w| w.show != show && w.shut_from(&m) < shut_from_ms)
            .map(|w| w.shut_until(&m) + DROP_AFTER_MS + DOWN_MS + guard_ms.max(0))
            .fold(shut_from_ms, i64::max)
    }

    /// The window of `show` that a token made at `now` is for: the one whose margins hold
    /// `now`, else the next. `(nbf_ms, exp_ms)`: from its lead to its tail and the HLS lag.
    pub fn token_window(&self, show: Uuid, now: i64) -> Option<(i64, i64)> {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        s.windows
            .iter()
            .filter(|w| w.show == show && now < w.shut_until(&m))
            .min_by_key(|w| w.start_ms)
            .map(|w| (w.shut_from(&m), w.shut_until(&m) + m.hls_lag_ms))
    }

    /// The first show `opens` says yes to: on now, else the soonest to start.
    pub fn first_for(&self, opens: impl Fn(Uuid) -> bool, now: i64) -> Option<Uuid> {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        s.windows
            .iter()
            .filter(|w| now < w.shut_until(&m) && opens(w.show))
            .min_by_key(|w| (!w.shut_at(&m, now), w.start_ms))
            .map(|w| w.show)
    }

    /// Whether the public HLS is held back at `now`: a window's margins hold it, or one ended
    /// less than the HLS lag ago, or a recorded shut time is open or that recent.
    pub fn public_hls_held(&self, now: i64) -> bool {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        s.windows
            .iter()
            .any(|w| w.shut_from(&m) <= now && now < w.shut_until(&m) + m.hls_lag_ms)
            || s.intervals
                .iter()
                .any(|i| i.start <= now && i.end.is_none_or(|e| now < e + m.hls_lag_ms))
    }

    /// Whether RTMP out is held back at `now`: from `keys.rtmp_lead_s` before a window to its
    /// tail and the HLS lag after (the desk's RTMP carries the same picture and sound).
    pub fn rtmp_held(&self, now: i64) -> bool {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        s.windows.iter().any(|w| {
            w.shut_from(&m) - m.rtmp_lead_ms <= now && now < w.shut_until(&m) + m.hls_lag_ms
        }) || s
            .intervals
            .iter()
            .any(|i| i.start <= now && i.end.is_none_or(|e| now < e + m.hls_lag_ms))
    }

    /// What an HLS file written at `written_ms` may be served as: judged against every
    /// recorded shut time and every margined window, with the picture and sound it holds taken
    /// to be from up to the HLS lag before it was written (an unmeasured bound: see the docs).
    pub fn classify(&self, written_ms: i64) -> Segment {
        let s = self.s.lock().unwrap();
        let m = s.margins;
        let mut shut: Vec<Shut> = s.intervals.clone();
        shut.extend(s.windows.iter().map(|w| Shut {
            show: w.show.to_string(),
            start: w.shut_from(&m),
            end: Some(w.shut_until(&m)),
        }));
        weavesignal_keyed::classify(written_ms, 0, 0, m.hls_lag_ms, &shut)
    }

    pub fn is_revoked(&self, key: &str) -> bool {
        self.s.lock().unwrap().revoked.contains(key)
    }

    pub fn revoked(&self) -> Vec<String> {
        let mut v: Vec<String> = self.s.lock().unwrap().revoked.iter().cloned().collect();
        v.sort();
        v
    }

    pub fn set_revoked(&self, ids: Vec<String>) {
        self.s.lock().unwrap().revoked = ids.into_iter().collect();
    }

    pub fn set_intervals(&self, v: Vec<Shut>) {
        self.s.lock().unwrap().intervals = v;
    }

    fn open_interval(&self, show: Uuid, at: i64) {
        self.s.lock().unwrap().intervals.push(Shut {
            show: show.to_string(),
            start: at,
            end: None,
        });
    }

    fn close_interval(&self, show: Uuid, at: i64) {
        let id = show.to_string();
        let mut s = self.s.lock().unwrap();
        for i in s.intervals.iter_mut() {
            if i.show == id && i.end.is_none() {
                i.end = Some(at);
            }
        }
        // Keep a day of them.
        s.intervals
            .retain(|i| i.end.is_none_or(|e| at - e < BEHIND_MS));
    }
}

// ---- the recorded shut times ----

/// Record that `show`'s gate is shut from `at`.
async fn record_open(
    pool: &sqlx::PgPool,
    station: StationId,
    show: Uuid,
    at: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO keyed_interval (station_id, show_id, start_at) VALUES ($1, $2, to_timestamp($3::float8 / 1000))",
    )
    .bind(station.as_uuid())
    .bind(show)
    .bind(at as f64)
    .execute(pool)
    .await?;
    Ok(())
}

async fn record_close(
    pool: &sqlx::PgPool,
    station: StationId,
    show: Uuid,
    at: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE keyed_interval SET end_at = to_timestamp($3::float8 / 1000)
         WHERE station_id = $1 AND show_id = $2 AND end_at IS NULL",
    )
    .bind(station.as_uuid())
    .bind(show)
    .bind(at as f64)
    .execute(pool)
    .await?;
    Ok(())
}

/// The shut times of the last day, the open ones included (a control plane that stopped with
/// a window open left it open: it is judged shut until the driver closes it).
pub async fn read_intervals(
    pool: &sqlx::PgPool,
    station: StationId,
) -> Result<Vec<Shut>, sqlx::Error> {
    let rows: Vec<(Uuid, i64, Option<i64>)> = sqlx::query_as(
        "SELECT show_id, (extract(epoch FROM start_at) * 1000)::bigint,
                (extract(epoch FROM end_at) * 1000)::bigint
         FROM keyed_interval
         WHERE station_id = $1 AND (end_at IS NULL OR end_at > now() - interval '1 day')
         ORDER BY start_at",
    )
    .bind(station.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(show, start, end)| Shut {
            show: show.to_string(),
            start,
            end,
        })
        .collect())
}

/// The keys revoked or paused within [`REVOKED_FOR_MS`], and those whose own window ended within
/// it (a key shortened after its token was made): what edges refuse at once, and the origin's
/// keyed streams end on.
pub async fn read_revoked(
    pool: &sqlx::PgPool,
    station: StationId,
) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM listener_key
         WHERE station_id = $1
           AND ((state <> 'active'
                 AND coalesce(state_at, updated_at) > now() - make_interval(secs => $2::float8 / 1000))
             OR (valid_until <= now()
                 AND valid_until > now() - make_interval(secs => $2::float8 / 1000)))
         ORDER BY id",
    )
    .bind(station.as_uuid())
    .bind(REVOKED_FOR_MS as f64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id.to_string()).collect())
}

// ---- a keyed show that overruns ----

/// A window that ran out longer ago than this is old news: a control plane that comes back
/// after a show has ended says nothing about it.
const OVERRUN_RECENT_MS: i64 = 60_000;

/// The scheduled end the desk counts down to while `show`'s window is open at `now`, if what
/// the desk sends after it is public by surprise. `None` when the window ends because the show
/// opens to everyone, when another keyed window keeps the gate shut straight after it, and when
/// `show` has no window open.
fn warn_end(windows: &[Window], m: &Margins, show: Uuid, now: i64) -> Option<i64> {
    let w = windows
        .iter()
        .filter(|w| w.show == show && w.shut_at(m, now))
        .max_by_key(|w| w.end_ms)?;
    let followed = windows
        .iter()
        .any(|n| n.end_ms > w.end_ms && n.shut_from(m) <= w.shut_until(m));
    (!w.to_opening && !followed).then_some(w.end_ms)
}

/// For a gate that opens at `now`: the show and scheduled end of the keyed time that has just
/// run out, if it ran out at its slot's end. `gone` are the shows whose shut time closes now.
/// `None` for a planned opening, for a window that is no longer on the schedule (the show was
/// made public, or the episode removed, which somebody chose), for one that ran out a while
/// ago, and for one another show's slot starts at (ADR-0306 point 5: whoever is on air then is
/// taken to be that show's; a real overrun there goes unwarned).
fn ran_out(windows: &[Window], m: &Margins, gone: &[Uuid], now: i64) -> Option<(Uuid, i64)> {
    let last = windows
        .iter()
        .filter(|w| w.shut_until(m) <= now && now - w.shut_until(m) < OVERRUN_RECENT_MS)
        .max_by_key(|w| w.end_ms)?;
    (!last.to_opening && !last.handed_on && gone.contains(&last.show))
        .then_some((last.show, last.end_ms))
}

/// Whether to warn that `ended` ran out with the studio still on air: the station is live,
/// someone is on air at the desk, and this window has not been warned of already (a tail that
/// grows can open a window again for a moment).
fn warns_of_overrun(
    ended: (Uuid, i64),
    mode: Option<StationMode>,
    someone_on_air: bool,
    told: Option<(Uuid, i64)>,
) -> bool {
    mode == Some(StationMode::Live) && someone_on_air && told != Some(ended)
}

// ---- the driver ----

/// The file beside playout's socket that says where the window stands, for a playout that
/// starts again (its data's `keyed.window_file`).
pub fn window_file(playout_socket: &Path) -> PathBuf {
    playout_socket.with_file_name("keyed-window")
}

/// Where the control plane records the keyed show's own slate for playout (1.5): beside the
/// window's file, as playout's script expects (`keyed-slate`, the argument of `keyed.slate`).
pub fn slate_file(window_file: &Path) -> PathBuf {
    window_file.with_file_name("keyed-slate")
}

/// The argument of `keyed.slate` for a show's slate: `station` (no slate of its own),
/// `fallback`, or `cart <file> <gain dB>`.
pub fn slate_command(slate: Option<&db::Slate>) -> String {
    match slate {
        None => "station".to_owned(),
        Some(db::Slate::Fallback) => "fallback".to_owned(),
        Some(db::Slate::Cart { file, gain_db }) => {
            format!("cart {file} {:.1}", gain_db.clamp(-40.0, 20.0))
        }
    }
}

fn write_window_file(path: &Path, on: bool) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, if on { "on\n" } else { "off\n" })?;
    std::fs::rename(&tmp, path)
}

/// How far behind playout a listener of the listener process is, at most: icecast.server holds
/// each mount about 12 s (its source input's pre-buffer), plus the feed's cushion. Measured by the
/// keyed stack tests: 13 s on Liquidsoap 2.5.0-rc1 (2026-11-23). Liquidsoap 2.5.0-rc2 skipped the
/// pre-buffer (the 10.9 s first read there was the feed's backlog, since fixed); our engine image
/// restores it (deploy/images/liquidsoap/patches/0002), and test-hold keeps each mount between 8 and
/// 25 s (12.5-13.9 s, 2026-11-30). A key holder is dropped only after this, so they hear their show to
/// its end; it does not have to be exact, as nothing of the next show reaches them meanwhile
/// (the keyed feed is silenced while they are served, see `Driver::tick`).
pub const MOUNT_LAG_MS: i64 = 13_000;
/// The listener process's keyed mounts go down this long after a show's shut time ends, so its
/// key holders hear the show to its end before they are dropped.
pub const DROP_AFTER_MS: i64 = MOUNT_LAG_MS + 500;
/// Down this long before they come back up.
pub const DOWN_MS: i64 = 1_000;
/// Playout is asked how the gate stands this often.
const RECONCILE_MS: i64 = 2_000;
/// The revoked list is read again this often.
const REVOKED_EVERY_MS: i64 = 2_000;

pub struct Driver {
    pub station: StationId,
    pub db: sqlx::PgPool,
    pub playout: PlayoutClient,
    pub listeners: PlayoutClient,
    pub window_file: Option<PathBuf>,
    pub hub: Weak<Hub>,
    pub live: Arc<Live>,
    /// The configured margins; the desk's delay is added to the tail as it changes.
    pub base: Margins,
}

#[derive(Default)]
struct Run {
    /// The shows whose shut time is open.
    open: Vec<Uuid>,
    /// What playout was last told and acknowledged: `Some(true)` shut.
    told: Option<bool>,
    reconciled_ms: i64,
    revoked_ms: i64,
    /// When to take the keyed mounts down, and when to put them up.
    drops: Vec<(i64, bool)>,
    alarm: bool,
    /// The window last warned of as overrun: its show and scheduled end.
    overrun_told: Option<(Uuid, i64)>,
    /// The keyed show now playing names, with its name (looked up once per show).
    named: Option<(Uuid, String)>,
    /// A show's slate playout refused (its file missing at playout), not asked for again.
    slate_refused: Option<String>,
}

/// What the desk's Playout panel is told about a keyed show's window (`KeyedOnAir`).
///
/// `no_problem`: playout accepted the gate as it should stand. `away`: playout did not answer
/// at the last look. `told_shut`: playout acknowledged a shut gate. `slate`: what playout says
/// the public hears meanwhile.
///
/// `confirmed` is whether playout itself answered: with it away, what the public hears is the
/// listener process's fallback by design, not something playout said, and the studio words it
/// as "not confirmed".
fn on_air_view(
    show: Uuid,
    no_problem: bool,
    away: bool,
    told_shut: bool,
    slate: Option<String>,
) -> crate::studio::KeyedOnAir {
    crate::studio::KeyedOnAir {
        show,
        end_ms: None,
        kept: no_problem && (away || told_shut),
        confirmed: !away,
        public_hears: if away {
            Some("listener_fallback".to_owned())
        } else if told_shut {
            slate
        } else {
            None
        },
    }
}

impl Driver {
    pub fn spawn(self) {
        tokio::spawn(async move {
            let mut run = Run::default();
            match read_intervals(&self.db, self.station).await {
                Ok(v) => {
                    // A shut time left open by a control plane that stopped: carried on.
                    run.open = v
                        .iter()
                        .filter(|i| i.end.is_none())
                        .filter_map(|i| i.show.parse().ok())
                        .collect();
                    self.live.set_intervals(v);
                }
                Err(e) => tracing::error!(error = %e, "keyed shows: cannot read the shut times"),
            }
            loop {
                self.tick(&mut run).await;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
    }

    fn notice(&self, tone: Tone, kind: &str, title: &str, message: String) {
        if let Some(hub) = self.hub.upgrade() {
            hub.with_studio(|s, now| s.playout_notice(now, tone, kind, title.to_owned(), message));
        }
    }

    async fn tick(&self, run: &mut Run) {
        let now = now_ms() as i64;
        // The desk's profanity delay joins the tail.
        let delay = self
            .hub
            .upgrade()
            .and_then(|h| h.desk_status())
            .and_then(|d| d.delay)
            .map_or(0, |d| i64::from(d.target_ms.max(d.delay_ms)));
        let mut m = self.base;
        m.tail_ms += delay;
        self.live.set_margins(m);
        self.live.refresh(&self.db, self.station).await;
        if now - run.revoked_ms >= REVOKED_EVERY_MS {
            run.revoked_ms = now;
            match read_revoked(&self.db, self.station).await {
                Ok(v) => self.live.set_revoked(v),
                Err(e) => tracing::warn!(error = %e, "keyed shows: cannot read the revoked keys"),
            }
        }

        let want = self.live.active(now);
        // What listeners are told is playing names only the show while its window is open. Set
        // here, ahead of any call to playout or the gate's record, so that no track is told
        // after the lead has begun (the lead is three seconds, and every look is a quarter of
        // one).
        let name = self.name_of(run, want.first().copied()).await;
        if let Some(onair) = self.hub.upgrade().and_then(|h| h.onair.get().cloned()) {
            onair.set_keyed(name).await;
        }
        let newly: Vec<Uuid> = want
            .iter()
            .filter(|s| !run.open.contains(s))
            .copied()
            .collect();
        let gone: Vec<Uuid> = run
            .open
            .iter()
            .filter(|s| !want.contains(s))
            .copied()
            .collect();

        // A show starts: its shut time is recorded first, then the gate is told.
        for s in &newly {
            if let Err(e) = record_open(&self.db, self.station, *s, now).await {
                // Not recorded is not a reason to leave the gate open: carry on and say so.
                tracing::error!(error = %e, show = %s, "keyed shows: cannot record a shut time");
            }
            self.live.open_interval(*s, now);
            tracing::info!(show = %s, "keyed shows: a keyed show's window opens");
        }
        // A change of keyed show: the next one's margins begin while the last one's listeners are
        // still served (`Live::serving`: its shut time and the time they take to hear it out),
        // not only while its shut time runs (1.4). The keyed feed is silent until they have been
        // dropped, so nothing of the next show reaches them, however far behind playout the
        // listener process runs and however short the gap between the two windows (until 1.4 a
        // next show starting a few seconds after the last one's tail reached its holders).
        let still_served = self
            .live
            .windows()
            .iter()
            .filter(|w| {
                !newly.contains(&w.show)
                    && w.shut_from(&m) <= now
                    && now < w.shut_until(&m) + DROP_AFTER_MS + DOWN_MS
            })
            .map(|w| w.shut_until(&m))
            .max();
        if !newly.is_empty()
            && let Some(last_end) = still_served
        {
            let secs = ((last_end - now + DROP_AFTER_MS + DOWN_MS + 1_000) as f64 / 1000.0)
                .clamp(1.0, 60.0);
            match self.playout.command(&format!("keyed.mute {secs:.1}")).await {
                Ok(a) if a.starts_with("ok") => {
                    tracing::info!(
                        secs,
                        "keyed shows: the keyed feed is silent for a change of show"
                    )
                }
                Ok(a) => tracing::error!(answer = %a, "keyed shows: playout refused keyed.mute"),
                Err(e) => tracing::error!(error = %e, "keyed shows: keyed.mute not sent"),
            }
        }

        let shut = !want.is_empty();
        let due = now - run.reconciled_ms >= RECONCILE_MS;
        if run.told != Some(shut) || due {
            run.reconciled_ms = now;
            self.tell(run, want.first().copied()).await;
        }

        // A show ends: after the gate (if nothing else holds it shut), its shut time is closed,
        // and its keyed listeners are dropped once the listener process has played it out.
        for s in &gone {
            if let Err(e) = record_close(&self.db, self.station, *s, now).await {
                tracing::error!(error = %e, show = %s, "keyed shows: cannot close a shut time");
            }
            self.live.close_interval(*s, now);
            run.drops.push((now + DROP_AFTER_MS, false));
            run.drops.push((now + DROP_AFTER_MS + DOWN_MS, true));
            tracing::info!(show = %s, "keyed shows: a keyed show's window closes");
        }
        // The gate opens: if a keyed slot has just run out with the studio still on air, say so.
        // A warning only; the gate does as the schedule says.
        if want.is_empty()
            && !gone.is_empty()
            && let Some(ended) = ran_out(&self.live.windows(), &m, &gone, now)
        {
            self.warn_overrun(run, ended).await;
        }
        run.open = want;

        // The keyed mounts down and up, in order.
        run.drops.sort_by_key(|d| d.0);
        while let Some(&(at, up)) = run.drops.first() {
            if at > now {
                break;
            }
            run.drops.remove(0);
            let cmd = if up { "keyed.start" } else { "keyed.stop" };
            match self.listeners.command(cmd).await {
                Ok(a) if a.starts_with("ok") => tracing::info!(cmd, "keyed shows: keyed mounts"),
                Ok(a) => {
                    tracing::warn!(cmd, answer = %a, "keyed shows: the listener process refused")
                }
                Err(e) => {
                    tracing::warn!(cmd, error = %e, "keyed shows: the listener process did not answer")
                }
            }
        }
    }

    /// Warn the studio, once for this window, that a keyed slot ran out while the station is
    /// live and someone is on air at the desk.
    async fn warn_overrun(&self, run: &mut Run, ended: (Uuid, i64)) {
        let Some((mode, on_air)) = self.hub.upgrade().map(|hub| {
            (
                hub.read_studio(|s| s.station_mode()),
                hub.desk_status()
                    .is_some_and(|d| d.people.iter().any(|p| p.on_air)),
            )
        }) else {
            return;
        };
        if !warns_of_overrun(ended, mode, on_air, run.overrun_told) {
            return;
        }
        run.overrun_told = Some(ended);
        let name = self
            .name_of(run, Some(ended.0))
            .await
            .map_or_else(|| UNNAMED_SHOW.to_owned(), |(_, name)| name);
        tracing::warn!(show = %ended.0, "keyed shows: the window ran out with the studio on air");
        self.notice(
            Tone::Warning,
            "keyed.overrun",
            "Keyed time is over and the studio is on air",
            format!(
                "{name}'s slot has ended, so the studio is no longer kept from the public. \
                 If {name} is still going, end it now, or lengthen the episode on the Schedule tab."
            ),
        );
    }

    /// The keyed show's name for now playing: from the database once per show, and a generic
    /// name when it cannot be read (never a track, never the station's other title).
    async fn name_of(&self, run: &mut Run, show: Option<Uuid>) -> Option<(Uuid, String)> {
        let id = show?;
        if let Some((n, name)) = &run.named
            && *n == id
        {
            return Some((id, name.clone()));
        }
        let name = match weavesignal_model::shows::get_show_by_id(&self.db, id).await {
            Ok(Some(s)) => s.name,
            _ => return Some((id, UNNAMED_SHOW.to_owned())),
        };
        run.named = Some((id, name.clone()));
        Some((id, name))
    }

    /// Tell playout whether the gate is shut, after writing it beside its socket; then ask how
    /// it stands. A refusal or no answer while it must be shut is an alarm.
    async fn tell(&self, run: &mut Run, show: Option<Uuid>) {
        let shut = show.is_some();
        // The show's own slate (1.5), recorded and told before the gate shuts for it.
        let slate = match show {
            None => Ok(None),
            Some(s) => db::show_slate(&self.db, self.station, s).await,
        };
        let slate = match slate {
            Ok(v) => slate_command(v.as_ref()),
            Err(e) => {
                // The station's own slate is still a slate: the show stays kept either way.
                tracing::warn!(error = %e, "keyed shows: cannot read the show's slate");
                "station".to_owned()
            }
        };
        if let Some(f) = &self.window_file {
            let path = slate_file(f);
            if let Err(e) = std::fs::write(&path, &slate) {
                tracing::warn!(error = %e, file = %path.display(), "keyed shows: cannot write the slate's file");
            }
        }
        if let Some(f) = &self.window_file
            && let Err(e) = write_window_file(f, shut)
        {
            tracing::warn!(error = %e, file = %f.display(), "keyed shows: cannot write the window's file");
        }
        let mut answer = self.playout.command("keyed.status").await;
        let said = answer
            .as_ref()
            .ok()
            .and_then(|a| serde_json::from_str::<serde_json::Value>(a).ok())
            .and_then(|v| v["show_slate"].as_str().map(str::to_owned));
        // An older playout script says nothing of it, and plays the station's slate.
        if let Some(said) = said
            && said != slate
            && run.slate_refused.as_deref() != Some(slate.as_str())
        {
            match self.playout.command(&format!("keyed.slate {slate}")).await {
                Ok(a) if a.starts_with("ok") => {
                    tracing::info!(slate = %slate, "keyed shows: the show's slate");
                    run.slate_refused = None;
                    answer = self.playout.command("keyed.status").await;
                }
                Ok(a) => {
                    // Asked once; the station's slate meanwhile, never the last show's.
                    tracing::warn!(answer = %a, slate = %slate, "keyed shows: playout refused the show's slate; the station's slate plays");
                    run.slate_refused = Some(slate.clone());
                    let _ = self.playout.command("keyed.slate station").await;
                    answer = self.playout.command("keyed.status").await;
                }
                Err(e) => tracing::warn!(error = %e, "keyed shows: keyed.slate not sent"),
            }
        }
        let status: Option<serde_json::Value> = answer
            .as_ref()
            .ok()
            .and_then(|a| serde_json::from_str(a).ok());
        let enabled = status.as_ref().and_then(|v| v["enabled"].as_bool());
        let window = status.as_ref().and_then(|v| v["window"].as_bool());
        // What the public hears while the gate is shut, as playout says (1.3.2's scripts say).
        let slate = status
            .as_ref()
            .and_then(|v| v["slate"].as_str())
            .map(str::to_owned);
        let away = answer.is_err();
        let problem = match (enabled, window) {
            (Some(true), Some(w)) if w == shut => {
                run.told = Some(shut);
                None
            }
            (Some(true), _) => {
                let cmd = if shut { "keyed.window on" } else { "keyed.window off" };
                match self.playout.command(cmd).await {
                    Ok(a) if a.starts_with("ok") => {
                        run.told = Some(shut);
                        tracing::info!(cmd, "keyed shows: playout's gate");
                        None
                    }
                    Ok(a) => Some(format!("playout refused `{cmd}`: {a}")),
                    Err(e) => Some(e.to_string()),
                }
            }
            // Keyed shows off and nothing to shut: nothing to say (a station without them).
            (Some(false), _) if !shut => {
                run.told = Some(false);
                None
            }
            (Some(false), _) => Some(
                "playout has keyed shows off in its data (`keyed.enabled`): nothing keeps this show from the public"
                    .to_owned(),
            ),
            (None, _) => match &answer {
                // Playout away: the listener process plays its own fallback, which holds
                // nothing keyed. Said in the log, not as an alarm.
                Err(_) => {
                    run.told = None;
                    if shut {
                        tracing::warn!("keyed shows: playout is not answering during a keyed window");
                    }
                    None
                }
                Ok(_) if !shut => {
                    run.told = Some(false);
                    None
                }
                Ok(_) => Some(
                    "playout does not know keyed shows (an older script?): nothing keeps this show from the public"
                        .to_owned(),
                ),
            },
        };
        // The desk's Playout panel: which keyed show, and whether the public is kept from it.
        let on_air = show.map(|show| crate::studio::KeyedOnAir {
            end_ms: warn_end(
                &self.live.windows(),
                &self.live.margins(),
                show,
                now_ms() as i64,
            ),
            ..on_air_view(
                show,
                problem.is_none(),
                away,
                run.told == Some(true),
                slate.clone(),
            )
        });
        if let Some(hub) = self.hub.upgrade() {
            hub.with_studio_if(|s| s.set_keyed(on_air));
        }

        match problem {
            Some(p) if shut => {
                tracing::error!(problem = %p, "keyed shows: the public gate is not shut");
                if !run.alarm {
                    run.alarm = true;
                    self.notice(
                        Tone::Serious,
                        "keyed.gate_open",
                        "Keyed show not kept from the public",
                        format!("A keyed show's window is open and {p}."),
                    );
                }
            }
            Some(p) => tracing::warn!(problem = %p, "keyed shows: playout's gate"),
            None => {
                if run.alarm && run.told == Some(shut) {
                    run.alarm = false;
                    self.notice(
                        Tone::Good,
                        "keyed.gate_shut",
                        "Keyed show kept from the public",
                        "Playout's public gate follows the keyed show again.".into(),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(show: Uuid, rule: &str, opens_at_ms: Option<i64>) -> db::Access {
        db::Access {
            show_id: show,
            rule: rule.into(),
            opens_at_ms,
            slate: "announcement".into(),
            slate_note: String::new(),
            slate_cart: None,
            updated_ms: 0,
            updated_by: "test".into(),
        }
    }

    #[test]
    fn a_shows_slate_is_told_to_playout_in_its_own_words() {
        assert_eq!(slate_command(None), "station");
        assert_eq!(slate_command(Some(&db::Slate::Fallback)), "fallback");
        let cart = db::Slate::Cart {
            file: "0b0e5a5e-6a8f-4a39-9f37-2f0c1d9b7c11.flac".into(),
            gain_db: -3.27,
        };
        assert_eq!(
            slate_command(Some(&cart)),
            "cart 0b0e5a5e-6a8f-4a39-9f37-2f0c1d9b7c11.flac -3.3"
        );
        // Playout takes -40 to 20 dB: a gain outside is brought within, not refused.
        let loud = db::Slate::Cart {
            file: "x.flac".into(),
            gain_db: 30.0,
        };
        assert_eq!(slate_command(Some(&loud)), "cart x.flac 20.0");
        assert_eq!(
            slate_file(Path::new("/run/sock/keyed-window")),
            Path::new("/run/sock/keyed-slate")
        );
    }

    const M: Margins = Margins {
        lead_ms: 3_000,
        tail_ms: 5_000,
        hls_lag_ms: 30_000,
        rtmp_lead_ms: 15_000,
    };

    #[test]
    fn a_keyed_show_is_keyed_until_it_opens_to_everyone() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let eps = [
            (100_000, 200_000, a),
            (200_000, 300_000, b),
            (300_000, 400_000, c),
            (400_000, 500_000, c),
        ];
        let w = windows_of(
            &eps,
            &[
                access(a, "key", None),
                access(b, "public", None),
                access(c, "key", Some(350_000)),
            ],
        );
        assert_eq!(
            w,
            vec![
                // b's public slot starts as a's ends: handed on (1.4, ADR-0306 point 5).
                Window {
                    show: a,
                    start_ms: 100_000,
                    end_ms: 200_000,
                    to_opening: false,
                    handed_on: true,
                },
                Window {
                    show: c,
                    start_ms: 300_000,
                    end_ms: 350_000,
                    to_opening: true,
                    handed_on: false,
                },
            ],
            "b is public; c opens at 350 s, so its second episode is public"
        );
    }

    #[test]
    fn the_margins_shut_early_and_late_and_the_hls_after() {
        let a = Uuid::from_u128(1);
        let live = Live::new(M);
        live.set_windows(
            vec![Window {
                show: a,
                start_ms: 100_000,
                end_ms: 200_000,
                to_opening: false,
                handed_on: false,
            }],
            0,
        );
        assert!(live.active(96_999).is_empty());
        assert_eq!(live.active(97_000), vec![a], "the lead");
        assert_eq!(live.active(204_999), vec![a], "the tail");
        assert!(live.active(205_000).is_empty());
        assert!(!live.rtmp_held(81_999));
        assert!(live.rtmp_held(82_000), "RTMP out stops before the lead");
        assert!(live.public_hls_held(234_999), "the HLS lag after the tail");
        assert!(!live.public_hls_held(235_000));
        assert_eq!(live.token_window(a, 50_000), Some((97_000, 235_000)));
        assert_eq!(live.token_window(a, 205_000), None, "it has ended");
        // A segment written 20 s after the tail may hold the show's end.
        assert_eq!(live.classify(225_000), Segment::Keyed(a.to_string()));
        assert_eq!(live.classify(235_001), Segment::Public);
        assert_eq!(live.classify(96_999), Segment::Public);
    }

    #[test]
    fn a_file_older_than_half_the_day_of_shut_times_kept_is_too_old_to_judge() {
        assert_eq!(BEHIND_MS, 86_400_000, "a day of shut times is kept");
        let now = 10 * 86_400_000;
        assert!(!too_old_to_judge(now - 12 * 3_600_000, now));
        assert!(too_old_to_judge(now - 12 * 3_600_000 - 1, now));
        assert!(too_old_to_judge(now - 25 * 3_600_000, now));
        assert!(
            !too_old_to_judge(now + 5_000, now),
            "a clock a moment ahead"
        );
        assert!(too_old_to_judge(i64::MIN, now));
    }

    #[test]
    fn key_holders_are_served_to_the_end_and_no_new_stream_starts_while_two_shows_are() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let live = Live::new(M);
        live.set_windows(
            vec![
                Window {
                    show: a,
                    start_ms: 100_000,
                    end_ms: 200_000,
                    to_opening: false,
                    handed_on: false,
                },
                Window {
                    show: b,
                    start_ms: 200_000,
                    end_ms: 300_000,
                    to_opening: false,
                    handed_on: false,
                },
            ],
            0,
        );
        assert_eq!(live.serving(150_000), vec![a]);
        // b's lead begins at 197 s; a's holders are 13 s behind, so a is served to its tail
        // (205 s), the drop after it (13.5 s) and a second: both until 219.5 s, so no new stream.
        assert_eq!(live.serving(198_000), vec![a, b]);
        assert_eq!(live.serving(219_499), vec![a, b]);
        assert_eq!(live.serving(219_500), vec![b]);
    }

    #[test]
    fn a_recorded_shut_time_counts_after_the_schedule_forgets_it() {
        let a = Uuid::from_u128(1);
        let live = Live::new(M);
        live.open_interval(a, 1_000_000);
        assert!(live.public_hls_held(1_500_000), "still open");
        live.close_interval(a, 1_600_000);
        assert!(live.public_hls_held(1_629_999));
        assert!(!live.public_hls_held(1_630_000));
        assert_eq!(live.classify(1_620_000), Segment::Keyed(a.to_string()));
    }

    #[test]
    fn a_token_is_for_the_show_on_now_else_the_next_one_it_opens() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let live = Live::new(M);
        live.set_windows(
            vec![
                Window {
                    show: a,
                    start_ms: 100_000,
                    end_ms: 200_000,
                    to_opening: false,
                    handed_on: false,
                },
                Window {
                    show: b,
                    start_ms: 300_000,
                    end_ms: 400_000,
                    to_opening: false,
                    handed_on: false,
                },
            ],
            0,
        );
        assert_eq!(live.first_for(|_| true, 150_000), Some(a));
        assert_eq!(live.first_for(|s| s == b, 150_000), Some(b));
        assert_eq!(live.first_for(|_| true, 250_000), Some(b));
        assert_eq!(live.first_for(|s| s == a, 250_000), None);
    }

    #[test]
    fn what_the_public_hears_is_confirmed_only_when_playout_answered() {
        let show = Uuid::from_u128(7);
        // Playout answered, the gate is shut and it names the slate.
        let v = on_air_view(show, true, false, true, Some("slate_file".into()));
        assert!(v.kept && v.confirmed);
        assert_eq!(v.public_hears.as_deref(), Some("slate_file"));
        // Playout did not answer: the listener process's fallback holds nothing keyed, which
        // is the design and not playout's word, so it is kept but not confirmed.
        let v = on_air_view(show, true, true, false, None);
        assert!(v.kept && !v.confirmed);
        assert_eq!(v.public_hears.as_deref(), Some("listener_fallback"));
        // Playout answered and refused: the studio's alarm, and that is confirmed.
        let v = on_air_view(show, false, false, false, Some("fallback".into()));
        assert!(!v.kept && v.confirmed);
        assert_eq!(v.public_hears, None);
        // Playout answered but the gate is not yet told shut (the next look says): nothing
        // is claimed about what is heard.
        let v = on_air_view(show, true, false, false, Some("fallback".into()));
        assert!(!v.kept && v.confirmed && v.public_hears.is_none());
    }

    fn window(show: u128, start_ms: i64, end_ms: i64) -> Window {
        Window {
            show: Uuid::from_u128(show),
            start_ms,
            end_ms,
            to_opening: false,
            handed_on: false,
        }
    }

    #[test]
    fn a_show_that_opens_to_everyone_at_or_before_its_end_is_planned_to() {
        let a = Uuid::from_u128(1);
        let planned = |opens_at| {
            windows_of(
                &[(100_000, 200_000, a)],
                &[access(a, "key", Some(opens_at))],
            )
            .first()
            .map(|w| (w.end_ms, w.to_opening))
        };
        assert_eq!(planned(150_000), Some((150_000, true)));
        assert_eq!(planned(200_000), Some((200_000, true)), "at the end");
        assert_eq!(planned(250_000), Some((200_000, false)), "after the end");
        assert_eq!(planned(100_000), None, "open before it starts");
    }

    #[test]
    fn the_desk_counts_down_to_a_scheduled_end_that_nothing_follows() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let one = [window(1, 100_000, 200_000)];
        assert_eq!(warn_end(&one, &M, a, 150_000), Some(200_000));
        assert_eq!(warn_end(&one, &M, a, 204_999), Some(200_000), "the tail");
        assert_eq!(warn_end(&one, &M, a, 205_000), None, "closed");
        assert_eq!(warn_end(&one, &M, b, 150_000), None, "another show");
        // Another keyed show whose lead begins before this one's tail ends: the gate stays shut.
        let followed = [window(1, 100_000, 200_000), window(2, 208_000, 300_000)];
        assert_eq!(warn_end(&followed, &M, a, 150_000), None);
        assert_eq!(warn_end(&followed, &M, b, 250_000), Some(300_000));
        // A gap: the public hears the desk between the two.
        let apart = [window(1, 100_000, 200_000), window(2, 208_001, 300_000)];
        assert_eq!(warn_end(&apart, &M, a, 150_000), Some(200_000));
        // Two episodes of one show, back to back.
        let twice = [window(1, 100_000, 200_000), window(1, 200_000, 300_000)];
        assert_eq!(warn_end(&twice, &M, a, 150_000), None);
        assert_eq!(warn_end(&twice, &M, a, 198_000), Some(300_000));
        // A planned opening is not counted down to.
        let opening = [Window {
            to_opening: true,
            handed_on: false,
            ..window(1, 100_000, 200_000)
        }];
        assert_eq!(warn_end(&opening, &M, a, 150_000), None);
    }

    // ADR-0306 point 5: another show's slot starting as the keyed one ends gives no end warning,
    // and the countdown stays. Before the fix `ran_out` warned here, so this fails there.
    #[test]
    fn no_end_warning_when_another_shows_slot_starts_as_the_keyed_one_ends() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let keyed = [access(a, "key", None)];
        // A public show straight after: no warning, but the countdown.
        let next = windows_of(&[(100_000, 200_000, a), (200_000, 300_000, b)], &keyed);
        assert_eq!(ran_out(&next, &M, &[a], 205_000), None);
        assert_eq!(
            warn_end(&next, &M, a, 150_000),
            Some(200_000),
            "the countdown stays"
        );
        // One that starts before the keyed slot ends (they overlap) counts too.
        let overlap = windows_of(&[(100_000, 200_000, a), (190_000, 300_000, b)], &keyed);
        assert_eq!(ran_out(&overlap, &M, &[a], 205_000), None);
        // A gap before the next show, a show that ends with the keyed one, and one that began
        // before the keyed show and runs on: the end is warned of, as before.
        for eps in [
            [(100_000, 200_000, a), (200_001, 300_000, b)],
            [(100_000, 200_000, a), (150_000, 200_000, b)],
            [(100_000, 200_000, a), (50_000, 300_000, b)],
        ] {
            let w = windows_of(&eps, &keyed);
            assert_eq!(
                ran_out(&w, &M, &[a], 205_000),
                Some((a, 200_000)),
                "{eps:?}"
            );
        }
        // The keyed show's own next episode is the gate staying shut, as before.
        let twice = windows_of(&[(100_000, 200_000, a), (200_000, 300_000, a)], &keyed);
        assert_eq!(warn_end(&twice, &M, a, 150_000), None);
    }

    #[test]
    fn a_slot_has_run_out_only_when_the_gate_opens_at_its_scheduled_end() {
        let a = Uuid::from_u128(1);
        let one = [window(1, 100_000, 200_000)];
        assert_eq!(ran_out(&one, &M, &[a], 205_000), Some((a, 200_000)));
        assert_eq!(ran_out(&one, &M, &[], 205_000), None, "nothing closes");
        assert_eq!(
            ran_out(&one, &M, &[a], 205_000 + OVERRUN_RECENT_MS),
            None,
            "old news"
        );
        // Removed from the schedule, or made public: somebody chose that.
        assert_eq!(ran_out(&[], &M, &[a], 205_000), None);
        // Shut still (the window moved later): not run out.
        assert_eq!(ran_out(&one, &M, &[a], 204_999), None);
        let opening = [Window {
            to_opening: true,
            handed_on: false,
            ..window(1, 100_000, 200_000)
        }];
        assert_eq!(ran_out(&opening, &M, &[a], 205_000), None, "planned");
    }

    #[test]
    fn the_overrun_is_warned_of_once_and_only_with_the_studio_live_and_on_air() {
        let ended = (Uuid::from_u128(1), 200_000);
        let live = Some(StationMode::Live);
        assert!(warns_of_overrun(ended, live, true, None));
        assert!(!warns_of_overrun(ended, live, false, None), "nobody on air");
        assert!(!warns_of_overrun(
            ended,
            Some(StationMode::Auto),
            true,
            None
        ));
        assert!(!warns_of_overrun(ended, None, true, None), "mode not read");
        assert!(!warns_of_overrun(ended, live, true, Some(ended)), "told");
        // The same show's next window is another one.
        assert!(warns_of_overrun(
            ended,
            live,
            true,
            Some((ended.0, 100_000))
        ));
    }
}
