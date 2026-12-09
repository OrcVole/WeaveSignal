// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The Library tab's routes (1.5, ADR-0299 step C), beside the library's older routes in
//! `onair_api.rs` (list, add, delete):
//!
//! | Route | What | Who |
//! |---|---|---|
//! | `GET /api/v1/library/tracks?q=&category=&length=&loudness=&playing=&sort=&offset=&limit=` | the tracks, searched, filtered, sorted and in pages, with the totals | admin, producer, presenter; token `playout:read` |
//! | `POST /api/v1/library/tracks/{id}/listen` | a ticket to listen with a plain audio element: a path with `?ticket=`, for 15 minutes | admin, producer, presenter; never a token |
//! | `PATCH /api/v1/library/tracks/{id}` | change a track's words, its category, or switch it off or on | admin, producer; token `library:write` |
//! | `GET /api/v1/library/tracks/{id}/audio` | listen: the track's FLAC, with ranges | admin, producer, presenter; never a token |
//! | `GET /api/v1/library/space` | space the library uses, and what the disk has free | admin, producer, presenter; token `playout:read` |
//! | `GET`, `PUT /api/v1/library/between-shows` | Play between shows: the categories automation plays between shows | read as the space; change: admin |
//!
//! Who may do what is the design note's section 7: admins and producers change the library,
//! presenters see it and listen, screeners do neither. An API token keeps its scopes
//! (ADR-0195), and the gate has already checked the scope when a handler sees one.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use uuid::Uuid;
use weavesignal_model::playout::{self as rows, ClockRow, Track, TrackWords};
use weavesignal_model::staff::Role;

use crate::app::{AppState, problem};
use crate::hub::now_ms;
use crate::onair::OnAir;
use crate::schedule::{HOUR_MS, Slot};
use crate::staff::{Actor, Need};

type S = State<Arc<AppState>>;

/// The name of the clock Play between shows writes.
pub const BETWEEN_SHOWS: &str = "Between shows";

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/v1/library/tracks/{id}",
            axum::routing::patch(patch_track).delete(crate::onair_api::delete_track),
        )
        .route("/api/v1/library/tracks/{id}/audio", get(track_audio))
        .route(
            "/api/v1/library/tracks/{id}/listen",
            axum::routing::post(track_listen),
        )
        .route("/api/v1/library/space", get(space))
        .route(
            "/api/v1/library/between-shows",
            get(get_between).put(put_between),
        )
}

/// What a person asks of the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// See the list, the space and Play between shows; listen.
    See,
    /// Add, change and delete tracks.
    Change,
}

/// Whether `actor` may do `act` (section 7): `None` when they may, else the refusal.
pub(crate) fn refused(actor: &Actor, act: Act) -> Option<Response> {
    let role = match actor {
        Actor::Station | Actor::Token(_) => return None,
        Actor::Staff(a) => a.role,
    };
    let ok = match act {
        Act::See => role != Role::Screener,
        Act::Change => matches!(role, Role::Admin | Role::Producer),
    };
    (!ok).then(|| {
        problem(
            StatusCode::FORBIDDEN,
            match act {
                Act::See => "The library is for admins, producers and presenters.",
                Act::Change => "Only an admin or a producer can change the library.",
            },
        )
    })
}

/// The actor and the playout layer, if `act` is theirs to do.
#[allow(clippy::result_large_err)]
pub(crate) fn may<'a>(
    state: &'a AppState,
    headers: &HeaderMap,
    act: Act,
) -> Result<(Actor, &'a Arc<OnAir>), Response> {
    let actor = state.check(headers, Need::Staff)?;
    if let Some(r) = refused(&actor, act) {
        return Err(r);
    }
    let o = state.hub.onair.get().ok_or_else(|| {
        problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "the library needs the database and playout's socket",
        )
    })?;
    Ok((actor, o))
}

fn db_error(e: impl std::fmt::Display) -> Response {
    tracing::warn!(error = %e, "library route");
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("the database refused: {e}"),
    )
}

/// Who did something, as the studio shows it: a member of staff's own name, `station key`, or
/// an API token's name.
pub(crate) fn who(actor: &Actor) -> String {
    match actor {
        Actor::Staff(a) if !a.name.trim().is_empty() => a.name.clone(),
        other => other.label(),
    }
}

/// The list's search, filters, order and page (1.5); every one may be left out.
#[derive(Deserialize, utoipa::IntoParams, Default)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    /// Words found in the title, the artist or the album, any case.
    #[serde(default)]
    q: Option<String>,
    /// One category.
    #[serde(default)]
    category: Option<String>,
    /// `short` (under 1 minute), `mid` (1 to 10 minutes) or `long` (over 10 minutes).
    #[serde(default)]
    length: Option<String>,
    /// `near` (within 3 LU of the library's level as it came in), `quieter`, `louder` or
    /// `unmeasured`.
    #[serde(default)]
    loudness: Option<String>,
    /// `on` or `off`.
    #[serde(default)]
    playing: Option<String>,
    /// `title` (the default), `artist`, `category`, `length` (short first), `loudness` (quiet
    /// first) or `added` (newest first).
    #[serde(default)]
    sort: Option<String>,
    /// The first track to give, counted from 0.
    #[serde(default)]
    offset: Option<usize>,
    /// How many to give, at most 1000; left out, every one from `offset`.
    #[serde(default)]
    limit: Option<usize>,
}

/// The tracks, and the totals the list's count line needs.
#[derive(Serialize, utoipa::ToSchema)]
pub struct TracksBody {
    /// The page of tracks that match, in order, each with its planned uses.
    pub tracks: Vec<TrackView>,
    /// How many match, and their length together.
    matching: usize,
    matching_ms: u64,
    /// The whole library: how many, their length together, and how many are switched off.
    all: usize,
    all_ms: u64,
    switched_off: usize,
    /// The library's level (LUFS), against which `near`, `quieter` and `louder` are read.
    library_lufs: f64,
}

fn keep_track(t: &Track, q: &ListQuery, words: &[String], target: f64) -> Result<bool, String> {
    if let Some(c) = &q.category
        && &t.category != c
    {
        return Ok(false);
    }
    let hay = format!("{} {} {}", t.title, t.artist, t.album).to_lowercase();
    if !words.iter().all(|w| hay.contains(w.as_str())) {
        return Ok(false);
    }
    let ok_length = match q.length.as_deref() {
        None | Some("") | Some("any") => true,
        Some("short") => t.duration_ms < 60_000,
        Some("mid") => (60_000..=600_000).contains(&t.duration_ms),
        Some("long") => t.duration_ms > 600_000,
        Some(o) => return Err(format!("`length` is short, mid or long, not `{o}`")),
    };
    let lufs = t.loudness_lufs.map(f64::from);
    let ok_loud = match q.loudness.as_deref() {
        None | Some("") | Some("any") => true,
        Some("near") => lufs.is_some_and(|l| (l - target).abs() <= 3.0),
        Some("quieter") => lufs.is_some_and(|l| l < target - 3.0),
        Some("louder") => lufs.is_some_and(|l| l > target + 3.0),
        Some("unmeasured") => lufs.is_none(),
        Some(o) => {
            return Err(format!(
                "`loudness` is near, quieter, louder or unmeasured, not `{o}`"
            ));
        }
    };
    let ok_on = match q.playing.as_deref() {
        None | Some("") | Some("any") => true,
        Some("on") => t.enabled,
        Some("off") => !t.enabled,
        Some(o) => return Err(format!("`playing` is on or off, not `{o}`")),
    };
    Ok(ok_length && ok_loud && ok_on)
}

/// Search, filter, sort and page the library in memory (a station's library is thousands of
/// tracks, not millions).
fn list_of(
    mut tracks: Vec<Track>,
    q: &ListQuery,
    target: f64,
    uses: &std::collections::HashMap<Uuid, u32>,
) -> Result<TracksBody, String> {
    let all = tracks.len();
    let all_ms = tracks.iter().map(|t| u64::from(t.duration_ms)).sum();
    let switched_off = tracks.iter().filter(|t| !t.enabled).count();
    let words: Vec<String> =
        q.q.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .take(8)
            .map(str::to_lowercase)
            .collect();
    let mut kept = Vec::with_capacity(tracks.len());
    for t in tracks.drain(..) {
        if keep_track(&t, q, &words, target)? {
            kept.push(t);
        }
    }
    let low = |s: &str| s.to_lowercase();
    match q.sort.as_deref().unwrap_or("title") {
        "title" | "" => kept.sort_by_cached_key(|t| (low(&t.title), low(&t.artist))),
        "artist" => kept.sort_by_cached_key(|t| (low(&t.artist), low(&t.title))),
        "category" => kept.sort_by_cached_key(|t| (t.category.clone(), low(&t.title))),
        "length" => kept.sort_by_key(|t| t.duration_ms),
        "loudness" => kept.sort_by(|a, b| {
            let l = |t: &Track| t.loudness_lufs.unwrap_or(f32::NEG_INFINITY);
            l(a).total_cmp(&l(b))
        }),
        "added" => kept.sort_by_key(|t| std::cmp::Reverse(t.added_ms.unwrap_or(0))),
        o => {
            return Err(format!(
                "`sort` is title, artist, category, length, loudness or added, not `{o}`"
            ));
        }
    }
    let matching = kept.len();
    let matching_ms = kept.iter().map(|t| u64::from(t.duration_ms)).sum();
    let offset = q.offset.unwrap_or(0).min(matching);
    let limit = q.limit.unwrap_or(usize::MAX);
    if q.limit.is_some_and(|l| l == 0 || l > 1000) {
        return Err("`limit` is 1 to 1000".into());
    }
    let tracks = kept
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|track| TrackView {
            planned_uses: uses.get(&track.id).copied().unwrap_or(0),
            track,
        })
        .collect();
    Ok(TracksBody {
        tracks,
        matching,
        matching_ms,
        all,
        all_ms,
        switched_off,
        library_lufs: target,
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/library/tracks",
    operation_id = "list_tracks",
    tag = "library",
    summary = "The music library",
    description = "The tracks that match the search and filters, sorted, a page at a time, each with `planned_uses` (how many items of the planned log name it in the next 24 hours), with the totals for the whole library. Everything left out: every track by title. Admins, producers and presenters (1.5: screeners no longer); token `playout:read`.",
    params(ListQuery),
    responses(
        (status = 200, description = "The tracks.", body = TracksBody),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The database refused.", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
pub(crate) async fn list_tracks(
    State(state): S,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ListQuery>,
) -> Response {
    let (_, o) = match may(&state, &headers, Act::See) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let uses = match rows::planned_uses(&o.db, o.station).await {
        Ok(u) => u,
        Err(e) => return db_error(e),
    };
    let tracks = match rows::tracks(&o.db, o.station).await {
        Ok(t) => t,
        Err(e) => return db_error(e),
    };
    match list_of(tracks, &q, o.links.library_lufs, &uses) {
        Ok(b) => Json(b).into_response(),
        Err(e) => problem(StatusCode::UNPROCESSABLE_ENTITY, e),
    }
}

/// A track's changes: a field left out stays as it is.
#[derive(Deserialize, utoipa::ToSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct TrackPatch {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    label: Option<String>,
    /// `null` or an empty string clears it.
    #[serde(default, deserialize_with = "crate::library::double")]
    #[schema(value_type = Option<String>)]
    isrc: Option<Option<String>>,
    category: Option<String>,
    /// `false` switches the track off: automation stops choosing it.
    enabled: Option<bool>,
}

/// `Some(None)` from JSON `null`, `None` when left out.
pub(crate) fn double<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// A track with how many items of the planned log still name it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct TrackView {
    #[serde(flatten)]
    pub track: Track,
    /// Items still to play in the planned log that name this track (the log already made; a
    /// replan may choose it again unless it is switched off or deleted).
    pub planned_uses: u32,
}

/// What a change to a track did.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PatchedBody {
    track: TrackView,
    /// Whether the plan from the next hour on was made again (a switch or a category changed).
    replanned: bool,
    /// What the new plan could not fill, in words.
    gaps: Vec<String>,
}

/// Check and apply a track's words, as `PUT /api/v1/library/tracks` checks them.
fn words_of(t: &Track, p: TrackPatch) -> Result<TrackWords, String> {
    let title = p.title.map_or(t.title.clone(), |s| s.trim().to_owned());
    let artist = p.artist.map_or(t.artist.clone(), |s| s.trim().to_owned());
    if title.is_empty()
        || title.chars().count() > 300
        || artist.is_empty()
        || artist.chars().count() > 300
    {
        return Err("a track needs a title and an artist (at most 300 characters each)".into());
    }
    let album = p.album.map_or(t.album.clone(), |s| s.trim().to_owned());
    let label = p.label.map_or(t.label.clone(), |s| s.trim().to_owned());
    if album.chars().count() > 300 || label.chars().count() > 200 {
        return Err("the album or label is too long".into());
    }
    let category = p.category.unwrap_or_else(|| t.category.clone());
    if !crate::onair_api::valid_category(&category) {
        return Err("a category is 1 to 32 of a-z, 0-9, _ and -".into());
    }
    let isrc = match p.isrc {
        None => t.isrc.clone(),
        Some(i) => i
            .map(|i| i.trim().replace('-', "").to_uppercase())
            .filter(|i| !i.is_empty()),
    };
    if isrc
        .as_deref()
        .is_some_and(|i| !crate::onair_api::valid_isrc(i))
    {
        return Err("an ISRC is 12 characters: CC-XXX-YY-NNNNN".into());
    }
    Ok(TrackWords {
        title,
        artist,
        album,
        label,
        isrc,
        category,
        enabled: p.enabled.unwrap_or(t.enabled),
    })
}

/// Make the plan again from the next whole hour, a week ahead: what a change to what automation
/// may choose needs. What is queued or playing stays.
#[allow(clippy::result_large_err)]
async fn replan(o: &OnAir) -> Result<Vec<String>, Response> {
    let now = now_ms() as i64;
    let from = (now / HOUR_MS + 1) * HOUR_MS;
    o.generate(from, from + 7 * 24 * HOUR_MS, true)
        .await
        .map(|(_, gaps)| gaps)
        .map_err(|e| problem(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))
}

#[utoipa::path(
    patch,
    path = "/api/v1/library/tracks/{id}",
    operation_id = "patch_track",
    tag = "library",
    summary = "Change a track",
    description = "Its words, its category, or its switch (`enabled: false` switches it off: automation stops choosing it). A field left out stays. Changing the category or the switch makes the plan again from the next whole hour, a week ahead. An admin or a producer (1.5).",
    params(("id" = Uuid, Path, description = "The track")),
    request_body = TrackPatch,
    responses(
        (status = 200, description = "The track as saved.", body = PatchedBody),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn patch_track(
    State(state): S,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(p): Json<TrackPatch>,
) -> Response {
    let (_, o) = match may(&state, &headers, Act::Change) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let t = match rows::track(&o.db, o.station, id).await {
        Ok(Some(t)) => t,
        Ok(None) => return problem(StatusCode::NOT_FOUND, "no such track"),
        Err(e) => return db_error(e),
    };
    let w = match words_of(&t, p) {
        Ok(w) => w,
        Err(e) => return problem(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let moves_plan = w.enabled != t.enabled || w.category != t.category;
    let saved = match rows::set_track_words(&o.db, o.station, id, &w).await {
        Ok(Some(t)) => t,
        Ok(None) => return problem(StatusCode::NOT_FOUND, "no such track"),
        Err(e) => return db_error(e),
    };
    let gaps = if moves_plan {
        match replan(o).await {
            Ok(g) => g,
            Err(r) => return r,
        }
    } else {
        Vec::new()
    };
    let uses = match rows::planned_uses(&o.db, o.station).await {
        Ok(u) => u,
        Err(e) => return db_error(e),
    };
    Json(PatchedBody {
        track: TrackView {
            planned_uses: uses.get(&id).copied().unwrap_or(0),
            track: saved,
        },
        replanned: moves_plan,
        gaps,
    })
    .into_response()
}

#[utoipa::path(
    get,
    path = "/api/v1/library/tracks/{id}/audio",
    operation_id = "track_audio",
    tag = "library",
    summary = "Listen to a track",
    description = "The track's FLAC as the library keeps it (at its own level: playout applies `gain_db`), with ranges, for staff to listen to: with a staff bearer, or with a ticket from `POST .../listen` for an audio element. Admins, producers and presenters; never an API token. Where the station sets `publishing.listen_public` (Cloudron), its public address passes this route with a ticket only, the ticket being the credential (1.5).",
    params(("id" = Uuid, Path, description = "The track"), TicketQuery),
    responses(
        (status = 200, description = "The FLAC.", content_type = "audio/flac"),
        (status = 206, description = "The range asked for."),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn track_audio(
    State(state): S,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    axum::extract::Query(t): axum::extract::Query<TicketQuery>,
    request: Request<Body>,
) -> Response {
    let o = match t.ticket.as_deref() {
        Some(ticket) if ticket_holds(ticket, &format!("track:{id}")) => {
            match state.hub.onair.get() {
                Some(o) => o,
                None => {
                    return problem(StatusCode::SERVICE_UNAVAILABLE, "the library is not set up");
                }
            }
        }
        Some(_) => {
            return problem(
                StatusCode::UNAUTHORIZED,
                "the ticket has ended: ask for another",
            );
        }
        None => match may(&state, &headers, Act::See) {
            Ok((_, o)) => o,
            Err(r) => return r,
        },
    };
    let t = match rows::track(&o.db, o.station, id).await {
        Ok(Some(t)) => t,
        Ok(None) => return problem(StatusCode::NOT_FOUND, "no such track"),
        Err(e) => return db_error(e),
    };
    serve_file(o.links.library_dir.join(&t.file), "audio/flac", request).await
}

/// A listening ticket, for a plain audio element that cannot send the window's bearer.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct TicketQuery {
    /// A ticket from the `listen` route; without one, the request needs a staff bearer.
    #[serde(default)]
    pub(crate) ticket: Option<String>,
}

/// How long a listening ticket lasts.
const TICKET_LIFE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Listening tickets in this process: the ticket, what it opens (`track:<id>`,
/// `episode:<id>:<role>`) and when it ends. Never kept: a restart ends them all.
static TICKETS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, (String, std::time::Instant)>>,
> = std::sync::LazyLock::new(Default::default);

/// A new ticket that opens `what` for [`TICKET_LIFE`]; several range requests may use it.
pub(crate) fn issue_ticket(what: String) -> String {
    let mut b = [0u8; 24];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b)
        .expect("the system's random numbers");
    let ticket: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let now = std::time::Instant::now();
    let mut map = TICKETS.lock().expect("tickets");
    map.retain(|_, (_, end)| *end > now);
    if map.len() > 10_000 {
        map.clear();
    }
    map.insert(ticket.clone(), (what, now + TICKET_LIFE));
    ticket
}

/// Whether `ticket` is live and opens `what`.
pub(crate) fn ticket_holds(ticket: &str, what: &str) -> bool {
    let map = TICKETS.lock().expect("tickets");
    map.get(ticket)
        .is_some_and(|(w, end)| w == what && *end > std::time::Instant::now())
}

/// A ticket to listen with.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ListenTicket {
    /// What to give an audio element, with the ticket: a path on the station's own address, or,
    /// where the station sets `publishing.listen_public` (its own address is behind a login an
    /// audio element cannot pass, as on Cloudron), the whole address on its public address
    /// (`https://…`), to be used as it is.
    path: String,
    /// When the ticket ends, in Unix milliseconds; a request after it is refused (401).
    expires_ms: u64,
}

/// Whether `ticket` is live at all, whatever it opens: checked before a lookup, so a wrong
/// ticket learns nothing about what exists (the routes are public on Cloudron, 1.5).
pub(crate) fn ticket_live(ticket: &str) -> bool {
    let map = TICKETS.lock().expect("tickets");
    map.get(ticket)
        .is_some_and(|(_, end)| *end > std::time::Instant::now())
}

/// Where an audio element finds `path` with `ticket`: after `base` (`publishing.listen_public`'s
/// public address, or empty for the path alone). `path` may carry a query already.
pub(crate) fn ticket_path(base: &str, path: &str, ticket: &str) -> String {
    let sep = if path.contains('?') { '&' } else { '?' };
    format!("{base}{path}{sep}ticket={ticket}")
}

/// The answer of a `listen` route: `path` (which may carry a query already) with a new ticket
/// for `what`, after `base` (see [`ticket_path`]).
pub(crate) fn listen_answer(base: &str, path: String, what: String) -> Response {
    let ticket = issue_ticket(what);
    Json(ListenTicket {
        path: ticket_path(base, &path, &ticket),
        expires_ms: now_ms() + TICKET_LIFE.as_millis() as u64,
    })
    .into_response()
}

#[utoipa::path(
    post,
    path = "/api/v1/library/tracks/{id}/listen",
    operation_id = "track_listen",
    tag = "library",
    summary = "A ticket to listen to a track",
    description = "For a plain audio element, which cannot send the window's bearer: the track's audio path with a ticket that opens that one file, with ranges, for 15 minutes; with `publishing.listen_public` set, the whole address on the station's public address. Admins, producers and presenters; never an API token (1.5).",
    params(("id" = Uuid, Path, description = "The track")),
    responses(
        (status = 200, description = "The ticket.", body = ListenTicket),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn track_listen(State(state): S, headers: HeaderMap, Path(id): Path<Uuid>) -> Response {
    let (_, o) = match may(&state, &headers, Act::See) {
        Ok(x) => x,
        Err(r) => return r,
    };
    match rows::track(&o.db, o.station, id).await {
        Ok(Some(_)) => listen_answer(
            &o.links.listen_base,
            format!("/api/v1/library/tracks/{id}/audio"),
            format!("track:{id}"),
        ),
        Ok(None) => problem(StatusCode::NOT_FOUND, "no such track"),
        Err(e) => db_error(e),
    }
}

/// A file with ranges, as a staff-only listen route answers: no caching anywhere.
pub(crate) async fn serve_file(
    path: std::path::PathBuf,
    mime: &'static str,
    request: Request<Body>,
) -> Response {
    if !path.is_file() {
        return problem(StatusCode::NOT_FOUND, "the file is missing");
    }
    let served = tower_http::services::ServeFile::new(&path)
        .oneshot(request)
        .await;
    let mut response = match served {
        Ok(r) => r.map(Body::new).into_response(),
        Err(never) => match never {},
    };
    let h = response.headers_mut();
    h.insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("private, no-store"),
    );
    if response.status().is_success() {
        response.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static(mime),
        );
    }
    response
}

/// The library's space.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SpaceBody {
    /// The bytes the library's files take.
    used_bytes: u64,
    tracks: usize,
    /// The bytes free on the disk that holds the library, and its size.
    free_bytes: u64,
    disk_bytes: u64,
    /// What an upload must leave free (`playout.library_min_free_mb`); an upload that would
    /// leave less is refused.
    min_free_bytes: u64,
    /// The largest upload (`playout.library_max_upload_mb`) and the longest track
    /// (`playout.library_max_seconds`), for the studio to say before sending.
    max_upload_bytes: u64,
    max_seconds: f64,
    /// Under this much free, the studio warns (`SPACE LOW`): four times the reserve.
    warn_free_bytes: u64,
    /// What else the disk holds: its size, less what is free and what the library takes (the
    /// station's other files and anything else on the same disk).
    other_bytes: u64,
}

#[utoipa::path(
    get,
    path = "/api/v1/library/space",
    operation_id = "library_space",
    tag = "library",
    summary = "The library's space",
    description = "What the library's files take, what the disk has free, what an upload must leave free, and the upload limits (1.5).",
    responses(
        (status = 200, description = "The space.", body = SpaceBody),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn space(State(state): S, headers: HeaderMap) -> Response {
    let (_, o) = match may(&state, &headers, Act::See) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let tracks = match rows::tracks(&o.db, o.station).await {
        Ok(t) => t,
        Err(e) => return db_error(e),
    };
    let dir = o.links.library_dir.clone();
    let names: Vec<String> = tracks.iter().map(|t| t.file.clone()).collect();
    let used = tokio::task::spawn_blocking(move || {
        names
            .iter()
            .filter_map(|n| std::fs::metadata(dir.join(n)).ok())
            .map(|m| m.len())
            .sum::<u64>()
    })
    .await
    .unwrap_or(0);
    let _ = std::fs::create_dir_all(&o.links.library_dir);
    let (free, disk) = match weavesignal_media::disk::space(&o.links.library_dir) {
        Ok(s) => s,
        Err(e) => {
            return problem(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("cannot read the free space: {e}"),
            );
        }
    };
    Json(SpaceBody {
        used_bytes: used,
        tracks: tracks.len(),
        free_bytes: free,
        disk_bytes: disk,
        min_free_bytes: o.links.library_min_free_mb * 1024 * 1024,
        max_upload_bytes: crate::onair_api::LIBRARY_UPLOAD_MB
            .load(std::sync::atomic::Ordering::Relaxed)
            * 1024
            * 1024,
        max_seconds: o.links.library_max_seconds,
        warn_free_bytes: o.links.library_min_free_mb * 1024 * 1024 * 4,
        other_bytes: disk.saturating_sub(free).saturating_sub(used),
    })
    .into_response()
}

/// A category of the library, as Play between shows offers it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct CategoryView {
    name: String,
    /// Tracks switched on, and all tracks, in it.
    tracks_on: usize,
    tracks: usize,
    /// The length of its tracks switched on, together.
    duration_ms_on: u64,
    ticked: bool,
    /// The clocks that play it (by name); empty: no clock does, so automation never plays it.
    clocks: Vec<String>,
}

/// Play between shows as it stands.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BetweenBody {
    /// Every category in the library, with what is ticked.
    categories: Vec<CategoryView>,
    /// The clock Play between shows wrote, if any.
    clock: Option<Uuid>,
    /// The station's default clock, which plays every hour the week names no other.
    default_clock: Option<Uuid>,
    /// `true` when a default clock was set another way (the API, or the week's own settings):
    /// changing Play between shows then needs `replace: true`.
    default_set_elsewhere: bool,
    /// That clock's name, to say what would be replaced.
    default_clock_name: Option<String>,
    /// How many clocks the station has.
    clock_count: usize,
}

#[allow(clippy::result_large_err)]
async fn between_body(o: &OnAir) -> Result<BetweenBody, Response> {
    let tracks = rows::tracks(&o.db, o.station).await.map_err(db_error)?;
    let settings = rows::settings(&o.db, o.station).await.map_err(db_error)?;
    let ours = rows::between_shows_clock(&o.db, o.station)
        .await
        .map_err(db_error)?;
    let clocks = rows::clocks(&o.db, o.station).await.map_err(db_error)?;
    let ticked: Vec<String> = ours
        .and_then(|id| clocks.iter().find(|c| c.id == id))
        .and_then(|c| serde_json::from_str::<Vec<Slot>>(&c.slots_json).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| match s {
            Slot::Category(c) => Some(c),
            Slot::Cart(_) => None,
        })
        .collect();
    let mut by: BTreeMap<String, (usize, usize, u64)> = BTreeMap::new();
    for t in &tracks {
        let e = by.entry(t.category.clone()).or_default();
        e.1 += 1;
        if t.enabled {
            e.0 += 1;
            e.2 += u64::from(t.duration_ms);
        }
    }
    let takes: Vec<(String, Vec<String>)> = clocks
        .iter()
        .map(|c| {
            let cats = serde_json::from_str::<Vec<Slot>>(&c.slots_json)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|s| match s {
                    Slot::Category(c) => Some(c),
                    Slot::Cart(_) => None,
                })
                .collect();
            (c.name.clone(), cats)
        })
        .collect();
    for c in &ticked {
        by.entry(c.clone()).or_default();
    }
    let elsewhere = settings.default_clock.is_some() && settings.default_clock != ours;
    Ok(BetweenBody {
        categories: by
            .into_iter()
            .map(|(name, (on, all, ms))| CategoryView {
                ticked: ticked.contains(&name),
                clocks: takes
                    .iter()
                    .filter(|(_, cats)| cats.contains(&name))
                    .map(|(clock, _)| clock.clone())
                    .collect(),
                name,
                tracks_on: on,
                tracks: all,
                duration_ms_on: ms,
            })
            .collect(),
        clock: ours,
        default_clock: settings.default_clock,
        default_set_elsewhere: elsewhere,
        default_clock_name: settings
            .default_clock
            .and_then(|id| clocks.iter().find(|c| c.id == id))
            .map(|c| c.name.clone()),
        clock_count: clocks.len(),
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/library/between-shows",
    operation_id = "get_between_shows",
    tag = "library",
    summary = "Play between shows",
    description = "The library's categories, which are ticked for automation to play between shows, and whether the station's default clock was set another way (1.5).",
    responses(
        (status = 200, description = "Play between shows.", body = BetweenBody),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn get_between(State(state): S, headers: HeaderMap) -> Response {
    let (_, o) = match may(&state, &headers, Act::See) {
        Ok(x) => x,
        Err(r) => return r,
    };
    match between_body(o).await {
        Ok(b) => Json(b).into_response(),
        Err(r) => r,
    }
}

/// The categories to play between shows.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BetweenInput {
    /// The ticked categories, in the order the clock plays them; empty stops Play between shows
    /// (its clock is removed, and with it the default when it was that clock).
    categories: Vec<String>,
    /// Replace a default clock that was set another way. Without it, that case is refused (409)
    /// and nothing changes.
    #[serde(default)]
    replace: bool,
}

/// What a change to Play between shows did.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BetweenSaved {
    #[serde(flatten)]
    between: BetweenBody,
    /// The plan, made again from the next whole hour a week ahead: what it could not fill.
    gaps: Vec<String>,
}

#[utoipa::path(
    put,
    path = "/api/v1/library/between-shows",
    operation_id = "put_between_shows",
    tag = "library",
    summary = "Change Play between shows",
    description = "Admin only. The station writes one clock, `Between shows`, that plays the ticked categories in turn, makes it the default clock (the hours the week gives no other clock) and makes the plan again from the next whole hour, a week ahead. A default clock set another way is never replaced without `replace: true` (409 otherwise, and nothing changes). An empty list removes the clock and, when it was the default, the default (1.5).",
    request_body = BetweenInput,
    responses(
        (status = 200, description = "Play between shows as saved, and the new plan's gaps.", body = BetweenSaved),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 409, response = crate::openapi::Conflict),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
    extensions(("x-admin" = json!(true))),
)]
async fn put_between(
    State(state): S,
    headers: HeaderMap,
    Json(input): Json<BetweenInput>,
) -> Response {
    if let Err(r) = state.check(&headers, Need::Admin) {
        return r;
    }
    let (_, o) = match may(&state, &headers, Act::See) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let mut cats: Vec<String> = Vec::new();
    for c in input.categories {
        if !crate::onair_api::valid_category(&c) {
            return problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("`{c}` is not a category: 1 to 32 of a-z, 0-9, _ and -"),
            );
        }
        if !cats.contains(&c) {
            cats.push(c);
        }
    }
    if cats.len() > 60 {
        return problem(StatusCode::UNPROCESSABLE_ENTITY, "at most 60 categories");
    }
    let now = match between_body(o).await {
        Ok(b) => b,
        Err(r) => return r,
    };
    if now.default_set_elsewhere && !input.replace && !cats.is_empty() {
        return problem(
            StatusCode::CONFLICT,
            format!(
                "The station's default clock ({}) was set another way. Play between shows would replace it: send again with `replace: true` to do so.",
                now.default_clock_name.as_deref().unwrap_or("a clock")
            ),
        );
    }
    if cats.is_empty() {
        if let Err(e) = rows::set_between_shows(&o.db, o.station, None).await {
            return db_error(e);
        }
        if let Some(id) = now.clock
            && let Err(e) = rows::delete_clock(&o.db, o.station, id).await
        {
            return db_error(e);
        }
    } else {
        let slots: Vec<Slot> = cats.iter().cloned().map(Slot::Category).collect();
        // Our own clock by its id; else one already named so (made by hand) is taken over only
        // with `replace`, since the name is unique.
        let clocks = match rows::clocks(&o.db, o.station).await {
            Ok(c) => c,
            Err(e) => return db_error(e),
        };
        let named = clocks
            .iter()
            .find(|c| c.name == BETWEEN_SHOWS)
            .map(|c| c.id);
        let id = match (now.clock, named) {
            (Some(id), _) => id,
            (None, Some(id)) if input.replace => id,
            (None, Some(_)) => {
                return problem(
                    StatusCode::CONFLICT,
                    format!(
                        "A clock named `{BETWEEN_SHOWS}` already exists and was made another way. Send again with `replace: true` to let Play between shows take it over."
                    ),
                );
            }
            (None, None) => Uuid::new_v4(),
        };
        let row = ClockRow {
            id,
            name: BETWEEN_SHOWS.to_owned(),
            slots_json: serde_json::to_string(&slots).expect("slots serialise"),
        };
        if let Err(e) = rows::put_clock(&o.db, o.station, &row).await {
            return db_error(e);
        }
        if let Err(e) = rows::set_between_shows(&o.db, o.station, Some(id)).await {
            return db_error(e);
        }
    }
    let gaps = match replan(o).await {
        Ok(g) => g,
        Err(r) => return r,
    };
    match between_body(o).await {
        Ok(between) => Json(BetweenSaved { between, gaps }).into_response(),
        Err(r) => r,
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    list_tracks,
    patch_track,
    track_audio,
    track_listen,
    space,
    get_between,
    put_between
))]
pub(crate) struct Api;

#[cfg(test)]
mod tests {
    use super::*;
    use weavesignal_model::staff::Account;

    fn staff(role: Role) -> Actor {
        Actor::Staff(Account {
            id: Uuid::new_v4(),
            username: "eilidh".into(),
            name: "Eilidh".into(),
            role,
            disabled_ms: None,
            created_ms: 0,
            has_email: false,
        })
    }

    #[test]
    fn admins_and_producers_change_presenters_see_screeners_neither() {
        for (role, see, change) in [
            (Role::Admin, true, true),
            (Role::Producer, true, true),
            (Role::Presenter, true, false),
            (Role::Screener, false, false),
        ] {
            let a = staff(role);
            assert_eq!(refused(&a, Act::See).is_none(), see, "{role} see");
            assert_eq!(refused(&a, Act::Change).is_none(), change, "{role} change");
        }
        assert!(refused(&Actor::Station, Act::Change).is_none());
    }

    #[test]
    fn a_patch_keeps_what_it_leaves_out_and_checks_what_it_changes() {
        let t = Track {
            id: Uuid::new_v4(),
            title: "Loch Lomond".into(),
            artist: "Shona Buchanan".into(),
            album: String::new(),
            label: String::new(),
            isrc: Some("GBAYE6800011".into()),
            category: "gold".into(),
            file: "x.flac".into(),
            duration_ms: 1000,
            gain_db: 0.0,
            loudness_lufs: None,
            true_peak_dbtp: None,
            enabled: true,
            added_ms: None,
            added_by: None,
        };
        let w = words_of(
            &t,
            TrackPatch {
                enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((w.title.as_str(), w.enabled), ("Loch Lomond", false));
        assert_eq!(w.isrc.as_deref(), Some("GBAYE6800011"));
        let p: TrackPatch =
            serde_json::from_str(r#"{"isrc": null, "category": "new-ones"}"#).unwrap();
        let w = words_of(&t, p).unwrap();
        assert_eq!((w.isrc, w.category.as_str()), (None, "new-ones"));
        let p: TrackPatch = serde_json::from_str(r#"{"category": "Gold"}"#).unwrap();
        assert!(words_of(&t, p).is_err());
        let p: TrackPatch = serde_json::from_str(r#"{"title": "  "}"#).unwrap();
        assert!(words_of(&t, p).is_err());
        assert!(serde_json::from_str::<TrackPatch>(r#"{"file": "y.flac"}"#).is_err());
    }

    #[test]
    fn a_ticket_path_is_whole_on_the_public_address_only_where_the_station_says() {
        use crate::config::PublishingConfig;
        let off = PublishingConfig {
            public_url: "https://kettle.example/".into(),
            ..PublishingConfig::default()
        };
        let on = PublishingConfig {
            listen_public: true,
            ..off.clone()
        };
        let no_address = PublishingConfig {
            listen_public: true,
            ..PublishingConfig::default()
        };
        let track = "/api/v1/library/tracks/0b7e1c9a-4f43-4c1e-9d55-6a3c2f1e8b10/audio";
        let ep = "/api/v1/shows/the-late-kettle/series/3/episodes/14/podcast/audio?file=opus";
        // Off (the default) and on without a public address: the path alone, as before 1.5.
        assert_eq!(off.listen_base(), "");
        assert_eq!(no_address.listen_base(), "");
        assert_eq!(
            ticket_path(&off.listen_base(), track, "ab12"),
            format!("{track}?ticket=ab12")
        );
        // On: the whole address on the public address, without a doubled slash.
        assert_eq!(on.listen_base(), "https://kettle.example");
        assert_eq!(
            ticket_path(&on.listen_base(), track, "ab12"),
            format!("https://kettle.example{track}?ticket=ab12")
        );
        assert_eq!(
            ticket_path(&on.listen_base(), ep, "ab12"),
            format!("https://kettle.example{ep}&ticket=ab12")
        );
    }

    #[test]
    fn a_ticket_is_live_until_it_ends_whatever_it_opens() {
        let t = issue_ticket("track:x".into());
        assert!(ticket_live(&t));
        assert!(ticket_holds(&t, "track:x"));
        assert!(!ticket_holds(&t, "track:y"));
        assert!(!ticket_live("not-a-ticket"));
        assert!(!ticket_live(""));
    }
}
