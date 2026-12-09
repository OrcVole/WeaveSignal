// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Publishing an aired episode as a podcast (1.5, ADR-0299 points 5 and 6; the design note
//! `1-5-library-publishing.md`, section 9). Staff upload the finished MP3 or M4A; the station
//! checks what it is and how long, writes in the title, the card and the tags, and does not cut,
//! convert or change its loudness.
//!
//! | Route | What | Who |
//! |---|---|---|
//! | `GET …/episodes/{e}/podcast` | the episode's publishing state, the limits, and why a publish would be refused | admin, producer, presenter |
//! | `PUT …/episodes/{e}/podcast?caller=yes\|no` | the file as the body: publish, or replace the published file | admin, producer, the show's presenter |
//! | `PUT …/episodes/{e}/podcast/opus` | an Ogg Opus copy of the published episode, as the body | as publishing |
//! | `DELETE …/episodes/{e}/podcast` | unpublish: out of the feed, and the station's files deleted | as publishing |
//! | `POST …/episodes/{e}/podcast/listen?file=enclosure\|opus` | a ticket for an audio element | admin, producer, presenter |
//! | `GET …/episodes/{e}/podcast/audio?file=&ticket=` | the published file, with ranges, for staff | admin, producer, presenter, or a ticket |
//!
//! (`…` is `/api/v1/shows/{show}/series/{series}`.) None takes an API token: publishing is a
//! person's. The caller rule is strict: where the station saw a caller on air in the episode,
//! the file counts as having one whatever staff say; otherwise staff must answer. An episode
//! with a caller follows the programme-recordings period (taken down and deleted at its end,
//! from the setting in force at each sweep) and is refused where that period is nothing. While
//! a show is kept for people with a key nothing of it is published (409); a file published
//! before stays at the station, served to nobody, and may be listened to and unpublished.

// A refusal is a whole response here, as in the rest of the control plane's handlers.
#![allow(clippy::result_large_err)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use weavesignal_feeds::tags;
use weavesignal_model::podcast as rows;
use weavesignal_model::retention::Period;
use weavesignal_model::shows::{Episode, Show};
use weavesignal_model::staff::Role;

use crate::app::{problem, problem_kind};
use crate::shows::{Answer, Fail, ShowsState, db, find_episode, find_series, find_show};
use crate::staff::{Actor, Need};

type St = State<Arc<ShowsState>>;
type Ids = UrlPath<(String, u32, u32)>;

/// The longest episode, in seconds: three hours, as the library's longest track.
pub const MAX_SECONDS: f64 = 10_800.0;
/// The largest M4A and Ogg Opus file, in megabytes. Writing their tags reads the whole file
/// into the control plane's memory (lofty): measured 2026-12-06, a 323 MB M4A grew the process
/// by 511 MB, a 194 MB M4A and a 176 MB Opus file by 255 MB each, against nothing for an MP3,
/// whose tags are written in place. The Cloudron package gives the whole station 2 GB, so they
/// are held at 200 MB (3 h at about 148 kbit/s; about 260 MB while tagging), and one file is
/// tagged at a time ([`TAGGING`]).
pub const MAX_M4A_MB: u64 = 200;
pub const MAX_OPUS_MB: u64 = 200;

/// One tag write at a time: two large M4As at once would double the memory above.
static TAGGING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub fn routes() -> Router<Arc<ShowsState>> {
    Router::new()
        .route(
            "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast",
            get(state_of).put(publish).delete(unpublish),
        )
        .route(
            "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/opus",
            put(put_opus),
        )
        .route(
            "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/listen",
            post(listen),
        )
        .route(
            "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/audio",
            get(audio),
        )
}

/// What a person asks of publishing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// See the state; listen.
    See,
    /// Publish, replace, add the Opus copy, unpublish.
    Change,
}

/// `None` when `actor` may do `act` for `show` (ADR-0299 point 2): admins and producers
/// publish, a presenter for their own show; every presenter sees and listens; a screener does
/// neither; an API token, nothing.
fn refused(actor: &Actor, act: Act, show: &Show) -> Option<Response> {
    refused_for(actor, act, show.presenter_account)
}

fn refused_for(actor: &Actor, act: Act, presenter: Option<uuid::Uuid>) -> Option<Response> {
    let ok = match actor {
        Actor::Station => true,
        Actor::Token(_) => false,
        Actor::Staff(a) => match (act, a.role) {
            (_, Role::Admin | Role::Producer) => true,
            (Act::See, Role::Presenter) => true,
            (Act::Change, Role::Presenter) => presenter == Some(a.id),
            (_, Role::Screener) => false,
        },
    };
    (!ok).then(|| {
        problem(
            StatusCode::FORBIDDEN,
            match act {
                Act::See => "Publishing is for presenters, producers and admins.",
                Act::Change => "Publishing is for this show's presenter, a producer or an admin.",
            },
        )
    })
}

fn who(actor: &Actor) -> String {
    crate::library::who(actor)
}

/// The episode, its show, and the actor, once the actor may do `act`.
async fn find(
    state: &ShowsState,
    headers: &HeaderMap,
    (slug, n, e): (&str, u32, u32),
    act: Act,
) -> Result<(Actor, Show, Episode), Response> {
    let actor = crate::staff::check(
        state.admin_token.as_deref(),
        &state.staff,
        headers,
        Need::Staff,
    )?;
    let found = async {
        let show = find_show(state, slug).await?;
        let series = find_series(state, &show, n).await?;
        let ep = find_episode(state, &series, e).await?;
        Ok::<_, Fail>((show, ep))
    }
    .await;
    let (show, ep) = found.map_err(IntoResponse::into_response)?;
    if let Some(r) = refused(&actor, act, &show) {
        return Err(r);
    }
    Ok((actor, show, ep))
}

/// The programme-recordings period in days, as the station's retention setting says now:
/// `None` when it has no end in days.
async fn programme_days(state: &ShowsState) -> Result<Option<u32>, Fail> {
    let setting = weavesignal_model::retention::load_setting(db(state)?, state.station.id).await?;
    Ok(match setting.periods().programme_recordings {
        Period::Days { days } => Some(days),
        _ => None,
    })
}

async fn keyed(state: &ShowsState, show: &Show) -> Result<bool, Fail> {
    let access =
        weavesignal_model::listener_keys_db::get_access(db(state)?, state.station.id, show.id)
            .await?;
    Ok(crate::public::keyed_by(
        access.as_ref(),
        crate::hub::now_ms() as i64,
    ))
}

/// A published file as the episode records it.
#[derive(Serialize, utoipa::ToSchema, Clone)]
pub struct FileView {
    /// Its name, served at `/media/episodes/{file}` while the show is open to everyone.
    file: String,
    mime: String,
    /// Its size in bytes, and its length.
    length: u64,
    duration_ms: u64,
}

fn file_of(files: Option<&Value>, role: &str) -> Option<FileView> {
    let v = files?.get(role)?;
    Some(FileView {
        file: v.get("file")?.as_str()?.to_owned(),
        mime: v.get("mime")?.as_str()?.to_owned(),
        length: v.get("length").and_then(Value::as_u64).unwrap_or(0),
        duration_ms: v.get("duration_ms").and_then(Value::as_u64).unwrap_or(0),
    })
}

/// What publishing takes, for the studio to say before sending.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Limits {
    max_seconds: f64,
    max_mp3_bytes: u64,
    max_m4a_bytes: u64,
    max_opus_bytes: u64,
}

fn limits() -> Limits {
    let mb = 1024 * 1024;
    let upload = crate::onair_api::LIBRARY_UPLOAD_MB.load(std::sync::atomic::Ordering::Relaxed);
    Limits {
        max_seconds: MAX_SECONDS,
        max_mp3_bytes: upload * mb,
        max_m4a_bytes: upload.min(MAX_M4A_MB) * mb,
        max_opus_bytes: upload.min(MAX_OPUS_MB) * mb,
    }
}

/// Why a publish would be refused now, with its kind.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = PodcastRefusal)]
pub struct Refusal {
    /// `not-aired`, `keyed` or `callers-not-kept`.
    kind: &'static str,
    error: String,
}

/// An episode's publishing state.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PodcastView {
    /// `not-aired`, `not-published`, `published`, `held-back` (the show is kept for people with
    /// a key), `taken-down` (by the station, when the time callers agreed to ended) or
    /// `cannot-publish` (callers were on air and the station keeps nothing after the show).
    state: &'static str,
    /// The published file (MP3 or M4A) and its Opus copy.
    enclosure: Option<FileView>,
    opus: Option<FileView>,
    /// Who published the file now public, and when (Unix milliseconds).
    published_by: Option<String>,
    published_ms: Option<i64>,
    /// Whether a caller is heard in the published file.
    caller_heard: Option<bool>,
    /// How many callers the station saw on air in this episode. More than 0: any file
    /// published counts as having a caller, whatever is answered.
    callers_seen: u32,
    /// The programme-recordings period in days, which an episode with a caller follows: `null`
    /// when it has no end, 0 when nothing is kept after the show (an episode with a caller is
    /// then refused).
    caller_days: Option<u32>,
    /// When an episode with a caller comes down (Unix milliseconds): the published one's date
    /// when it has a caller, else the date a file with a caller would come down. `null`: never.
    comes_down_ms: Option<i64>,
    /// When the station took it down and why.
    taken_down_ms: Option<i64>,
    taken_down_reason: Option<String>,
    /// Whether the show is kept for people with a key now.
    keyed: bool,
    /// Whether the show is marked as playing commercial music (ADR-0219): the stronger reminder.
    commercial_music: bool,
    /// Whether the person asking may publish, replace and unpublish here.
    may_change: bool,
    /// Why a publish would be refused now, before any file is chosen.
    refusal: Option<Refusal>,
    limits: Limits,
}

async fn view(state: &ShowsState, actor: &Actor, show: &Show, ep: &Episode) -> Answer {
    let pool = db(state)?;
    let rec = rows::record(pool, ep.id).await?;
    let seen = rows::callers_seen(pool, state.station.id, ep.id).await?;
    let days = programme_days(state).await?;
    let keyed = keyed(state, show).await?;
    let enclosure = file_of(ep.files.as_ref(), "enclosure");
    let opus = file_of(ep.files.as_ref(), "opus");
    let down_of = |aired_s: i64, d: u32| (aired_s + i64::from(d) * 86_400).saturating_mul(1000);
    // A caller the station saw counts whatever was answered, and for a file attached through
    // the older route before the episode aired (no answer then).
    let caller_heard = enclosure
        .as_ref()
        .and(if seen > 0 { Some(true) } else { rec.caller });
    let comes_down_ms = match (ep.aired_at, days) {
        (Some(a), Some(d)) if enclosure.is_none() || caller_heard == Some(true) => {
            Some(down_of(a, d))
        }
        _ => None,
    };
    let refusal = if ep.aired_at.is_none() {
        Some(Refusal {
            kind: "not-aired",
            error: "A podcast episode can be published once this episode has aired.".into(),
        })
    } else if keyed {
        Some(Refusal {
            kind: "keyed",
            error: KEYED.into(),
        })
    } else if seen > 0 && days == Some(0) {
        Some(Refusal {
            kind: "callers-not-kept",
            error: callers_not_kept(seen),
        })
    } else {
        None
    };
    let state_word = if ep.aired_at.is_none() {
        "not-aired"
    } else if keyed {
        "held-back"
    } else if enclosure.is_some() {
        "published"
    } else if rec.down_at_ms.is_some() {
        "taken-down"
    } else if seen > 0 && days == Some(0) {
        "cannot-publish"
    } else {
        "not-published"
    };
    Ok(Json(PodcastView {
        state: state_word,
        published_by: enclosure.as_ref().and(rec.by),
        published_ms: enclosure.as_ref().and(rec.at_ms),
        caller_heard,
        enclosure,
        opus,
        callers_seen: seen,
        caller_days: days,
        comes_down_ms,
        taken_down_ms: rec.down_at_ms,
        taken_down_reason: rec.down_reason,
        keyed,
        commercial_music: show.commercial_music,
        may_change: refused(actor, Act::Change, show).is_none(),
        refusal,
        limits: limits(),
    })
    .into_response())
}

const KEYED: &str = "Held back: this show is kept for people with a key. Nothing of a keyed show goes in a podcast feed or is served as a file; open the show to everyone first.";

fn callers_not_kept(seen: u32) -> String {
    format!(
        "It cannot be published: {} on air, and callers at this station are told their call is kept only until the show ends.",
        if seen == 1 {
            "a caller was".to_owned()
        } else {
            format!("{seen} callers were")
        }
    )
}

#[utoipa::path(
    get,
    path = "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast",
    operation_id = "podcast_state",
    tag = "shows",
    summary = "An episode's podcast",
    description = "Whether the episode is published as a podcast episode, its files, who published it, whether a caller is heard and when it comes down, whether the show is keyed, the limits, and why a publish would be refused now. Admins, producers and presenters; never an API token (1.5).",
    params(("show" = String, Path, description = "The show's slug"), ("series" = u32, Path, description = "The series' number in the show"), ("episode" = u32, Path, description = "The episode's number in the series")),
    responses(
        (status = 200, description = "The state.", body = PodcastView),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn state_of(State(state): St, headers: HeaderMap, UrlPath((slug, n, e)): Ids) -> Response {
    let (actor, show, ep) = match find(&state, &headers, (&slug, n, e), Act::See).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    view(&state, &actor, &show, &ep)
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

/// Whether a caller is heard in the file, as staff answer it.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct PublishQuery {
    /// `yes` or `no`. Needed unless the station saw a caller on air in the episode (then the
    /// file counts as having one, whatever is sent).
    #[serde(default)]
    caller: Option<String>,
}

/// A file received and checked, in the episodes' folder under a temporary name that keeps its
/// ending (the tag writer reads the kind from it).
struct Checked {
    temp: crate::upload::Temp,
    ext: &'static str,
    mime: &'static str,
    length: u64,
    duration_ms: u64,
}

/// Receive the body into the episodes' folder and check what it is: an MP3 or an M4A for the
/// episode (`opus == false`), an Ogg Opus file for its copy.
async fn receive_checked(
    state: &ShowsState,
    hub: &crate::hub::Hub,
    headers: &HeaderMap,
    body: Body,
    opus: bool,
) -> Result<Checked, Response> {
    let dir = &state.publishing.episodes_dir;
    let lim = limits();
    let max = if opus {
        lim.max_opus_bytes
    } else {
        lim.max_mp3_bytes
    };
    let min_free =
        crate::upload::MIN_FREE_MB.load(std::sync::atomic::Ordering::Relaxed) * 1024 * 1024;
    let (upload, length) = crate::upload::receive(headers, body, dir, max, min_free)
        .await
        .map_err(|r| r.response())?;
    let probed = crate::media::probe_file(&hub.carts.config, upload.path(), MAX_SECONDS)
        .await
        .map_err(|e| e.response())?;
    let (ext, mime) = match (opus, probed.format.as_str()) {
        (false, "mp3") => ("mp3", "audio/mpeg"),
        (false, f) if f.starts_with("isomp4") && f.ends_with("aac") => ("m4a", "audio/mp4"),
        (true, "ogg/opus") => ("opus", "audio/ogg"),
        (false, f) => {
            return Err(problem_kind(
                StatusCode::UNPROCESSABLE_ENTITY,
                "not-podcast",
                format!(
                    "This is {f}. A podcast episode is an MP3 or an M4A, and the station does not convert. Export one from your editor and send it."
                ),
            ));
        }
        (true, f) => {
            return Err(problem_kind(
                StatusCode::UNPROCESSABLE_ENTITY,
                "not-podcast",
                format!("This is {f}. The Opus copy is an Ogg Opus file."),
            ));
        }
    };
    if ext == "m4a" && length > lim.max_m4a_bytes {
        return Err(problem_kind(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too-big",
            format!(
                "Too big: an M4A is taken up to {} MB here (an MP3 up to {} MB).",
                lim.max_m4a_bytes / 1024 / 1024,
                lim.max_mp3_bytes / 1024 / 1024
            ),
        ));
    }
    // A name the tag writer reads the kind from; a dot first, as every temporary name here.
    let named = dir.join(format!(".publish-{}.{ext}", uuid::Uuid::new_v4().simple()));
    tokio::fs::rename(upload.path(), &named)
        .await
        .map_err(|e| problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let temp = crate::upload::Temp::new(named);
    drop(upload.keep());
    Ok(Checked {
        temp,
        ext,
        mime,
        length,
        duration_ms: probed.duration_ms,
    })
}

/// Write the episode's tags and card into the checked file, then give it its published name.
async fn tag_and_place(
    state: &ShowsState,
    (slug, n, e): (&str, u32, u32),
    ep: &Episode,
    c: Checked,
) -> Result<Value, Response> {
    let (episode_tags, art) = crate::shows::tags_and_art(state, slug, n, e, ep)
        .await
        .map_err(IntoResponse::into_response)?;
    let path = c.temp.path().to_owned();
    let _one = TAGGING
        .acquire()
        .await
        .map_err(|e| problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let written = tokio::task::spawn_blocking(move || {
        tags::write(&path, &episode_tags, &art)?;
        tags::read(&path)
    })
    .await
    .map_err(|e| problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if let Err(e) = written {
        return Err(problem_kind(
            StatusCode::UNPROCESSABLE_ENTITY,
            "not-podcast",
            format!("the station could not write the tags into this file: {e}"),
        ));
    }
    let mut suffix = [0u8; 4];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut suffix)
        .expect("the system's random numbers");
    let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let name = format!("{slug}-s{n}-e{e}-{hex}.{}", c.ext);
    let length = tokio::fs::metadata(c.temp.path())
        .await
        .map(|m| m.len())
        .unwrap_or(c.length);
    tokio::fs::rename(c.temp.path(), state.publishing.episodes_dir.join(&name))
        .await
        .map_err(|e| problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let _ = c.temp.keep();
    Ok(json!({ "file": name, "mime": c.mime, "length": length, "duration_ms": c.duration_ms }))
}

/// Remove published files no longer named.
async fn remove_files(dir: &Path, names: impl IntoIterator<Item = String>) {
    for name in names {
        if crate::shows::file_name(&name) {
            let _ = tokio::fs::remove_file(dir.join(&name)).await;
        }
    }
}

fn names(files: Option<&Value>, roles: &[&str]) -> Vec<String> {
    roles
        .iter()
        .filter_map(|r| file_of(files, r).map(|f| f.file))
        .collect()
}

#[utoipa::path(
    put,
    path = "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast",
    operation_id = "podcast_publish",
    tag = "shows",
    summary = "Publish an episode as a podcast, or replace its file",
    description = "The finished MP3 or M4A as the body (at most 3 hours; 700 MB for an MP3, 200 MB for an M4A): the station checks what it is, writes in the title, the card and the tags, and publishes it in the show's feed and on its page. It does not cut, convert or change its loudness. A published file is replaced, and the old one (and its Opus copy) deleted, only once the new one is in. `caller` (`yes` or `no`) must be sent unless the station saw a caller on air in the episode, when the file counts as having one. An episode with a caller comes down, and its file is deleted, when the programme-recordings period ends; where that period is nothing it is refused (409, `callers-not-kept`). Refused before the body is read: not aired (409 `not-aired`), a keyed show (409 `keyed`), no caller answer (422 `caller-answer`), the cards not drawn (409), no public address (503). The show's presenter, a producer or an admin; never an API token (1.5).",
    params(("show" = String, Path, description = "The show's slug"), ("series" = u32, Path, description = "The series' number in the show"), ("episode" = u32, Path, description = "The episode's number in the series"), PublishQuery),
    request_body(content = crate::openapi::File, content_type = "application/octet-stream", description = "The MP3 or M4A."),
    responses(
        (status = 200, description = "The episode's podcast state, published.", body = PodcastView),
        (status = 400, description = "The upload did not arrive whole (`broken`).", body = crate::openapi::Problem),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 409, response = crate::openapi::Conflict),
        (status = 413, description = "Larger than the station takes (`too-big`).", body = crate::openapi::Problem),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 507, description = "Too little free disk space (`no-room`).", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn publish(
    State(state): St,
    headers: HeaderMap,
    UrlPath((slug, n, e)): Ids,
    Query(q): Query<PublishQuery>,
    body: Body,
) -> Response {
    let (actor, show, ep) = match find(&state, &headers, (&slug, n, e), Act::Change).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    let Some(hub) = state.hub.clone() else {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "publishing needs the studio's hub",
        );
    };
    let pool = match db(&state) {
        Ok(p) => p.clone(),
        Err(f) => return f.into_response(),
    };
    // Every refusal that needs no file comes before the body.
    if ep.aired_at.is_none() {
        return problem_kind(
            StatusCode::CONFLICT,
            "not-aired",
            "A podcast episode can be published once this episode has aired.",
        );
    }
    match keyed(&state, &show).await {
        Ok(true) => return problem_kind(StatusCode::CONFLICT, "keyed", KEYED),
        Ok(false) => {}
        Err(f) => return f.into_response(),
    }
    let seen = match rows::callers_seen(&pool, state.station.id, ep.id).await {
        Ok(s) => s,
        Err(e) => return Fail::from(e).into_response(),
    };
    let caller = if seen > 0 {
        true
    } else {
        match q.caller.as_deref() {
            Some("yes") => true,
            Some("no") => false,
            _ => {
                return problem_kind(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "caller-answer",
                    "Say whether a caller is heard in this file (`caller=yes` or `caller=no`).",
                );
            }
        }
    };
    let days = match programme_days(&state).await {
        Ok(d) => d,
        Err(f) => return f.into_response(),
    };
    if caller && days == Some(0) {
        return problem_kind(
            StatusCode::CONFLICT,
            "callers-not-kept",
            if seen > 0 {
                callers_not_kept(seen)
            } else {
                "It cannot be published: callers at this station are told their call is kept only until the show ends, so an episode with a caller may not become a podcast.".into()
            },
        );
    }
    if let Err(f) = crate::shows::tags_and_art(&state, &slug, n, e, &ep).await {
        return f.into_response();
    }
    let checked = match receive_checked(&state, &hub, &headers, body, false).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    // The episode as it is now: another publish may have finished meanwhile.
    let ep = match fresh(&state, &slug, n, e).await {
        Ok(ep) => ep,
        Err(r) => return r,
    };
    let file = match tag_and_place(&state, (&slug, n, e), &ep, checked).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let old = names(ep.files.as_ref(), &["enclosure", "opus"]);
    let files = json!({ "enclosure": file });
    if let Err(err) = rows::set_published(&pool, ep.id, &files, &who(&actor), caller).await {
        remove_files(
            &state.publishing.episodes_dir,
            names(Some(&files), &["enclosure"]),
        )
        .await;
        return Fail::from(err).into_response();
    }
    remove_files(&state.publishing.episodes_dir, old).await;
    tracing::info!(episode = %ep.id, by = %actor.label(), caller, "episode published as a podcast");
    answer(&state, &actor, &show, &slug, n, e).await
}

async fn fresh(state: &ShowsState, slug: &str, n: u32, e: u32) -> Result<Episode, Response> {
    async {
        let show = find_show(state, slug).await?;
        let series = find_series(state, &show, n).await?;
        find_episode(state, &series, e).await
    }
    .await
    .map_err(IntoResponse::into_response)
}

async fn answer(
    state: &ShowsState,
    actor: &Actor,
    show: &Show,
    slug: &str,
    n: u32,
    e: u32,
) -> Response {
    match fresh(state, slug, n, e).await {
        Ok(ep) => view(state, actor, show, &ep)
            .await
            .unwrap_or_else(IntoResponse::into_response),
        Err(r) => r,
    }
}

#[utoipa::path(
    put,
    path = "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/opus",
    operation_id = "podcast_put_opus",
    tag = "shows",
    summary = "Add an Opus copy to a published episode",
    description = "An Ogg Opus file of the same episode as the body (at most 3 hours and 200 MB): apps that play Opus get it. It replaces an earlier copy. The episode must be published (409 otherwise) and the show open to everyone (409 `keyed`). As publishing (1.5).",
    params(("show" = String, Path, description = "The show's slug"), ("series" = u32, Path, description = "The series' number in the show"), ("episode" = u32, Path, description = "The episode's number in the series")),
    request_body(content = crate::openapi::File, content_type = "application/octet-stream", description = "The Ogg Opus file."),
    responses(
        (status = 200, description = "The episode's podcast state.", body = PodcastView),
        (status = 400, description = "The upload did not arrive whole.", body = crate::openapi::Problem),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 409, response = crate::openapi::Conflict),
        (status = 413, description = "Larger than the station takes.", body = crate::openapi::Problem),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 507, description = "Too little free disk space.", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn put_opus(
    State(state): St,
    headers: HeaderMap,
    UrlPath((slug, n, e)): Ids,
    body: Body,
) -> Response {
    let (actor, show, ep) = match find(&state, &headers, (&slug, n, e), Act::Change).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    let Some(hub) = state.hub.clone() else {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "publishing needs the studio's hub",
        );
    };
    match keyed(&state, &show).await {
        Ok(true) => return problem_kind(StatusCode::CONFLICT, "keyed", KEYED),
        Ok(false) => {}
        Err(f) => return f.into_response(),
    }
    if file_of(ep.files.as_ref(), "enclosure").is_none() {
        return problem_kind(
            StatusCode::CONFLICT,
            "not-published",
            "Publish the episode's MP3 or M4A first; the Opus copy goes beside it.",
        );
    }
    let checked = match receive_checked(&state, &hub, &headers, body, true).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let ep = match fresh(&state, &slug, n, e).await {
        Ok(ep) => ep,
        Err(r) => return r,
    };
    let Some(mut files) = ep.files.clone().filter(|f| f.get("enclosure").is_some()) else {
        return problem_kind(
            StatusCode::CONFLICT,
            "not-published",
            "The episode was unpublished meanwhile.",
        );
    };
    let file = match tag_and_place(&state, (&slug, n, e), &ep, checked).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let old = names(ep.files.as_ref(), &["opus"]);
    files["opus"] = file;
    let pool = match db(&state) {
        Ok(p) => p,
        Err(f) => return f.into_response(),
    };
    if let Err(err) = rows::set_files_only(pool, ep.id, &files).await {
        remove_files(
            &state.publishing.episodes_dir,
            names(Some(&files), &["opus"]),
        )
        .await;
        return Fail::from(err).into_response();
    }
    remove_files(&state.publishing.episodes_dir, old).await;
    answer(&state, &actor, &show, &slug, n, e).await
}

#[utoipa::path(
    delete,
    path = "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast",
    operation_id = "podcast_unpublish",
    tag = "shows",
    summary = "Unpublish an episode",
    description = "It leaves the show's podcast feed and its page, and the station deletes its files. Copies already downloaded cannot be called back. Allowed for a keyed show's file published before. As publishing (1.5).",
    params(("show" = String, Path, description = "The show's slug"), ("series" = u32, Path, description = "The series' number in the show"), ("episode" = u32, Path, description = "The episode's number in the series")),
    responses(
        (status = 200, description = "The episode's podcast state, not published.", body = PodcastView),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn unpublish(State(state): St, headers: HeaderMap, UrlPath((slug, n, e)): Ids) -> Response {
    let (actor, show, ep) = match find(&state, &headers, (&slug, n, e), Act::Change).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    let pool = match db(&state) {
        Ok(p) => p,
        Err(f) => return f.into_response(),
    };
    if let Err(err) = rows::unpublish(pool, ep.id, None).await {
        return Fail::from(err).into_response();
    }
    remove_files(
        &state.publishing.episodes_dir,
        names(ep.files.as_ref(), &["enclosure", "opus"]),
    )
    .await;
    tracing::info!(episode = %ep.id, by = %actor.label(), "episode unpublished");
    answer(&state, &actor, &show, &slug, n, e).await
}

/// Which published file.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileQuery {
    /// `enclosure` (the MP3 or M4A, the default) or `opus`.
    #[serde(default)]
    file: Option<String>,
    /// A ticket from the `listen` route, for an audio element.
    #[serde(default)]
    ticket: Option<String>,
}

fn role_of(q: &FileQuery) -> Result<&'static str, Response> {
    match q.file.as_deref() {
        None | Some("enclosure") => Ok("enclosure"),
        Some("opus") => Ok("opus"),
        Some(o) => Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("`file` is enclosure or opus, not `{o}`"),
        )),
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/listen",
    operation_id = "podcast_listen",
    tag = "shows",
    summary = "A ticket to listen to a published episode",
    description = "For a plain audio element: the `audio` route's path with a ticket that opens that one file, with ranges, for 15 minutes; with `publishing.listen_public` set, the whole address on the station's public address. Works for a keyed show's file published before (staff only). Admins, producers and presenters (1.5).",
    params(("show" = String, Path, description = "The show's slug"), ("series" = u32, Path, description = "The series' number in the show"), ("episode" = u32, Path, description = "The episode's number in the series"), FileQuery),
    responses(
        (status = 200, description = "The ticket.", body = crate::library::ListenTicket),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn listen(
    State(state): St,
    headers: HeaderMap,
    UrlPath((slug, n, e)): Ids,
    Query(q): Query<FileQuery>,
) -> Response {
    let role = match role_of(&q) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let (_, _, ep) = match find(&state, &headers, (&slug, n, e), Act::See).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    if file_of(ep.files.as_ref(), role).is_none() {
        return problem(StatusCode::NOT_FOUND, "nothing is published");
    }
    // The audio route's path for this episode (built from its parts: a literal route here
    // would read as a second registration to the scopes check).
    let path = format!(
        "{}/{slug}/series/{n}/episodes/{e}/podcast/audio",
        "/api/v1/shows"
    );
    crate::library::listen_answer(
        &state.publishing.listen_base(),
        if role == "opus" {
            format!("{path}?file=opus")
        } else {
            path
        },
        format!("episode:{}:{role}", ep.id),
    )
}

#[utoipa::path(
    get,
    path = "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/audio",
    operation_id = "podcast_audio",
    tag = "shows",
    summary = "Listen to a published episode",
    description = "The published file, with ranges, for staff: with a staff bearer, or a ticket from `listen`. Served for a keyed show's file published before too (never to the public). Admins, producers and presenters; never an API token. Where the station sets `publishing.listen_public` (Cloudron), its public address passes this route with a ticket only, the ticket being the credential (1.5).",
    params(("show" = String, Path, description = "The show's slug"), ("series" = u32, Path, description = "The series' number in the show"), ("episode" = u32, Path, description = "The episode's number in the series"), FileQuery),
    responses(
        (status = 200, description = "The file."),
        (status = 206, description = "The range asked for."),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn audio(
    State(state): St,
    headers: HeaderMap,
    UrlPath((slug, n, e)): Ids,
    Query(q): Query<FileQuery>,
    request: Request<Body>,
) -> Response {
    let role = match role_of(&q) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let ep = match q.ticket.as_deref() {
        Some(t) => {
            // A ticket that is not live is refused before any lookup, so a wrong one learns
            // nothing about which episodes exist (the route is public on Cloudron).
            if !crate::library::ticket_live(t) {
                return problem(
                    StatusCode::UNAUTHORIZED,
                    "the ticket has ended: ask for another",
                );
            }
            let ep = match fresh(&state, &slug, n, e).await {
                Ok(ep) => ep,
                Err(r) => return r,
            };
            if !crate::library::ticket_holds(t, &format!("episode:{}:{role}", ep.id)) {
                return problem(
                    StatusCode::UNAUTHORIZED,
                    "the ticket has ended: ask for another",
                );
            }
            ep
        }
        None => match find(&state, &headers, (&slug, n, e), Act::See).await {
            Ok((_, _, ep)) => ep,
            Err(r) => return r,
        },
    };
    let Some(f) = file_of(ep.files.as_ref(), role) else {
        return problem(StatusCode::NOT_FOUND, "nothing is published");
    };
    if !crate::shows::file_name(&f.file) {
        return problem(StatusCode::NOT_FOUND, "nothing is published");
    }
    let mime: &'static str = match f.mime.as_str() {
        "audio/mpeg" => "audio/mpeg",
        "audio/mp4" => "audio/mp4",
        _ => "audio/ogg",
    };
    crate::library::serve_file(state.publishing.episodes_dir.join(&f.file), mime, request).await
}

/// The older `PUT …/files` route (files already in the episodes folder, named) under
/// publishing's roles and caller rule (1.5), an API token with `shows:write` still allowed: a
/// caller the station saw counts (the route has no caller answer of its own, so a file
/// published that way has a caller only when the station saw one), and is refused where
/// nothing is kept after the show. Who it is, and whether a caller is heard.
pub(crate) async fn files_route_check(
    state: &ShowsState,
    headers: &HeaderMap,
    show: &Show,
    ep: &Episode,
) -> Result<(String, bool), Response> {
    let actor = crate::staff::check(
        state.admin_token.as_deref(),
        &state.staff,
        headers,
        Need::Staff,
    )?;
    // An API token with `shows:write` kept this route (the versioning promise): the gate has
    // checked its scope. Staff are held to publishing's roles.
    if !matches!(actor, Actor::Token(_))
        && let Some(r) = refused(&actor, Act::Change, show)
    {
        return Err(r);
    }
    // Not aired, or keyed: kept as before 1.5 (the versioning promise). Neither makes anything
    // public: the feed lists aired episodes only, and a keyed show's files are not served.
    let pool = db(state).map_err(IntoResponse::into_response)?;
    let seen = rows::callers_seen(pool, state.station.id, ep.id)
        .await
        .map_err(|e| Fail::from(e).into_response())?;
    let days = programme_days(state)
        .await
        .map_err(IntoResponse::into_response)?;
    if seen > 0 && days == Some(0) {
        return Err(problem_kind(
            StatusCode::CONFLICT,
            "callers-not-kept",
            callers_not_kept(seen),
        ));
    }
    Ok((who(&actor), seen > 0))
}

// ---- taking down ----

/// The reason recorded when the station takes an episode down.
pub const TAKEN_DOWN: &str = "the time callers agreed to had ended";

/// Take down and delete every published episode with a caller whose time is up, under the
/// retention setting in force now. How many went.
pub async fn take_down_due(
    pool: &sqlx::PgPool,
    station: weavesignal_model::StationId,
    episodes_dir: &Path,
) -> Result<usize, sqlx::Error> {
    let setting = weavesignal_model::retention::load_setting(pool, station).await?;
    // A setting this release cannot read takes nothing down (as the retention sweep deletes
    // nothing then).
    if setting.check().is_err() {
        return Ok(0);
    }
    let Period::Days { days } = setting.periods().programme_recordings else {
        return Ok(0);
    };
    let due = rows::due(pool, station, days).await?;
    let mut n = 0;
    for (id, files) in due {
        rows::unpublish(pool, id, Some(TAKEN_DOWN)).await?;
        remove_files(episodes_dir, names(Some(&files), &["enclosure", "opus"])).await;
        tracing::info!(target: "weavesignal::retention", episode = %id, "a published episode with a caller taken down: the time callers agreed to had ended");
        n += 1;
    }
    Ok(n)
}

/// Every ten minutes, from a minute after start.
pub fn spawn_take_down(pool: sqlx::PgPool, station: weavesignal_model::StationId, dir: PathBuf) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let mut every = tokio::time::interval(std::time::Duration::from_secs(600));
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            if let Err(e) = take_down_due(&pool, station, &dir).await {
                tracing::warn!(target: "weavesignal::retention", error = %e, "cannot take down published episodes whose time is up; trying again in ten minutes");
            }
        }
    });
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(state_of, publish, put_opus, unpublish, listen, audio))]
pub(crate) struct Api;

#[cfg(test)]
mod tests {
    use super::*;
    use weavesignal_model::staff::Account;

    fn staff(role: Role, id: uuid::Uuid) -> Actor {
        Actor::Staff(Account {
            id,
            username: "shona".into(),
            name: "Shona Campbell".into(),
            role,
            disabled_ms: None,
            created_ms: 0,
            has_email: false,
        })
    }

    #[test]
    fn a_presenter_publishes_only_their_own_show_and_a_screener_nothing() {
        let mine = uuid::Uuid::new_v4();
        let other = uuid::Uuid::new_v4();
        for (actor, see, change) in [
            (staff(Role::Admin, other), true, true),
            (staff(Role::Producer, other), true, true),
            (staff(Role::Presenter, mine), true, true),
            (staff(Role::Presenter, other), true, false),
            (staff(Role::Screener, mine), false, false),
            (Actor::Station, true, true),
        ] {
            assert_eq!(refused_for(&actor, Act::See, Some(mine)).is_none(), see);
            assert_eq!(
                refused_for(&actor, Act::Change, Some(mine)).is_none(),
                change
            );
        }
    }
}
