// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The routes the player and join pages use (M3). None needs the admin bearer; the ones
//! that act for one person take that person's pass (`Authorization: Bearer rsp1...`).
//!
//! | Route | Who | What |
//! |---|---|---|
//! | `GET /api/v1/player` | anyone | the station, the show, the stream, whether call-in is open, and the consent words with their version |
//! | `GET /api/v1/call-in/challenge` | a listener | a proof-of-work challenge for the next call ([`crate::challenge`]) |
//! | `POST /api/v1/call-in` | a listener | name, topic, consent and the answered challenge (and their chat session, if signed in to the chat, for the screener's BANNED BEFORE, ADR-0304): the consent is logged, then a caller's room token and pass |
//! | `GET /api/v1/pass` | a pass | what the pass is for: role, name, station, expiry (the join page) |
//! | `POST /api/v1/pass/token` | a pass | a fresh room token for the pass's identity: joining, and rejoining within the held 5 min |
//! | `GET /api/v1/pass/events` | a pass | that person's own state as server-sent events ([`MeState`]) |
//! | `POST /api/v1/pass/leave` | a pass | a caller hangs up: out of the queue, no held place, the pass ended |
//! | `POST /api/v1/invites` | staff | an invitation pass for a guest, a remote DJ or a presenter (or the signed-in account's own presenter link), and its link |
//!
//! **The consent rule.** No caller token is signed without a consent on file: the call-in
//! route refuses a request without `consent.accepted = true` against the words' current
//! version, logs the consent (who, when, which words) to the control plane's log and, with a
//! database, to `caller_consent`, and only then signs. The admin token route asks the same of
//! a caller token (consent given by the station on the caller's behalf).

// The `Err` of these helpers is the response to send, built once per refused request.
#![allow(clippy::result_large_err)]

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::IntervalStream;
use weavesignal_proto::{PassClaims, PassKind, PassScope, Role, Studio, UNTIL_PUT_ON_AIR};

use crate::app::{AppState, TokenRequest, problem};
use crate::hub::now_ms;
use crate::join::{
    Limiter, MeState, NAME_MAX, Phase, TOPIC_MAX, clean_line, consent_version,
    consent_words_with_presenter, me_state, mint_identity,
};
use crate::studio::{CallIn, Consent, ConsentBy};

/// How often a person's state is looked at for their event stream.
const ME_TICK: Duration = Duration::from_millis(300);
/// How long an ended pass is remembered: the longest a pass lives.
const ENDED_KEEP_MS: u64 = 24 * 3600 * 1000;

/// Call-in's rate limit, and the passes the studio has ended (a dropped or departed caller).
#[derive(Debug, Default)]
pub struct Joins {
    limiter: Mutex<Limiter>,
    ended: Mutex<BTreeMap<String, u64>>,
    /// Waiting callers a step let go (ADR-0271), and why, for their page.
    released: Mutex<BTreeMap<String, (u64, crate::steps::ReleaseCause)>>,
    /// People seen on air at the live desk since they arrived there (1.3.1): a person who is at
    /// the desk, off air and not in this set is standing by. Dropped when the desk no longer
    /// lists them.
    aired: Mutex<BTreeSet<String>>,
    /// People a session's runner took out of its rehearsal (1.3.1), by session and identity:
    /// their link buys no token for that session again. Kept in memory for as long as the
    /// control plane runs; the session ends after thirty minutes with nobody in it.
    removed: Mutex<BTreeSet<(String, String)>>,
    /// Call-in's challenges: the key and the answers already used (ADR-0006).
    challenges: crate::challenge::Challenges,
}

impl Joins {
    /// Whether `identity` is standing by at the live desk: listed there, not on air, never on
    /// air since they arrived, and not a caller (a caller waits in the queue). Each look also
    /// notes who is on air now and forgets everyone the desk no longer lists. With no desk
    /// answer nothing is changed and nobody is standing by.
    pub fn standing_by(
        &self,
        identity: &str,
        role: Role,
        desk: Option<&crate::desk::DeskStatus>,
    ) -> bool {
        let Some(desk) = desk else { return false };
        let mut aired = self.aired.lock().expect("joins lock");
        aired.retain(|id| desk.people.iter().any(|p| &p.identity == id));
        for p in desk.people.iter().filter(|p| p.on_air) {
            aired.insert(p.identity.clone());
        }
        role != Role::Caller
            && !aired.contains(identity)
            && desk.people.iter().any(|p| p.identity == identity)
    }

    /// Take `identity` out of the rehearsal `session` for good: their rehearsal link there buys
    /// no more tokens, and its page says it ended.
    pub fn remove_from_rehearsal(&self, session: &str, identity: &str) {
        self.removed
            .lock()
            .expect("joins lock")
            .insert((session.to_owned(), identity.to_owned()));
    }

    /// Whether `identity` was taken out of the rehearsal `session`.
    pub fn removed_from_rehearsal(&self, session: &str, identity: &str) -> bool {
        self.removed
            .lock()
            .expect("joins lock")
            .contains(&(session.to_owned(), identity.to_owned()))
    }

    /// Whether a pass is ended: by the studio (by identity), or, for a rehearsal link, by its
    /// session's runner taking the person out.
    pub fn pass_ended(&self, c: &PassClaims) -> bool {
        self.ended(&c.id, c.iat)
            || c.session
                .as_deref()
                .is_some_and(|s| self.removed_from_rehearsal(s, &c.id))
    }

    /// End an identity's pass: no more tokens, and its page says the call ended.
    pub fn end(&self, identity: &str) {
        let now = now_ms();
        let mut ended = self.ended.lock().expect("joins lock");
        ended.retain(|_, at| now.saturating_sub(*at) < ENDED_KEEP_MS);
        ended.insert(identity.to_owned(), now);
    }

    /// Note that a step let a waiting caller go, and why; their pass is ended separately.
    pub fn release(&self, identity: &str, cause: crate::steps::ReleaseCause) {
        let now = now_ms();
        let mut released = self.released.lock().expect("joins lock");
        released.retain(|_, (at, _)| now.saturating_sub(*at) < ENDED_KEEP_MS);
        released.insert(identity.to_owned(), (now, cause));
    }

    /// Why a step let this identity go, if it did (and the pass in question was issued before).
    pub fn released(&self, identity: &str, since_s: u64) -> Option<crate::steps::ReleaseCause> {
        self.released
            .lock()
            .expect("joins lock")
            .get(identity)
            .filter(|(at, _)| *at >= since_s * 1000)
            .map(|(_, cause)| *cause)
    }

    /// Put back an end read from the database at start (a later end in memory wins).
    pub fn restore(&self, identity: &str, at_ms: u64) {
        let mut ended = self.ended.lock().expect("joins lock");
        let at = ended.entry(identity.to_owned()).or_insert(at_ms);
        *at = (*at).max(at_ms);
    }

    /// Whether an identity's pass was ended at or after `since_s` (a pass issued later, for a
    /// new call, is not ended by an old drop).
    pub fn ended(&self, identity: &str, since_s: u64) -> bool {
        self.ended
            .lock()
            .expect("joins lock")
            .get(identity)
            .is_some_and(|&at| at >= since_s * 1000)
    }
}

/// End a person's pass (ADR-0119): it buys no more room tokens, now and after a restart, and
/// a caller's call ends with it (out of the queue, no held place, its consent's period starts).
/// Taking them out of the room is the caller's next step: ended first, a page that rejoins at
/// once finds its pass refused.
pub async fn end_pass(state: &AppState, identity: &str) {
    state.joins.end(identity);
    if let Some(pool) = &state.db
        && let Err(e) = weavesignal_model::passes::end_pass(pool, state.station.id, identity).await
    {
        tracing::warn!(%identity, error = %e, "cannot keep the ended pass in the database; it is ended until the control plane restarts");
    }
    if state.hub.read_studio(|s| s.call_in_of(identity).is_some()) {
        state.hub.with_studio(|s, now| s.forget(identity, now));
        crate::retention::call_ended(state, identity).await;
    }
}

/// Read back the passes the studio ended, at start.
pub async fn restore_ended_passes(state: &AppState) -> usize {
    let Some(pool) = &state.db else { return 0 };
    match weavesignal_model::passes::ended_passes(pool, state.station.id).await {
        Ok(list) => {
            for (identity, at_ms) in &list {
                state.joins.restore(identity, *at_ms);
            }
            list.len()
        }
        Err(e) => {
            tracing::warn!(error = %e, "cannot read back the ended passes; passes ended before this start buy tokens again until they expire");
            0
        }
    }
}

/// The consent the caller gave on the page: that they accepted, and the words' version.
#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsentGiven {
    pub accepted: bool,
    pub version: String,
}

/// A problem about one field, for the page to put beside it.
fn field_problem(code: StatusCode, field: &str, detail: impl Into<String>) -> Response {
    #[derive(Serialize)]
    struct P<'a> {
        error: String,
        field: &'a str,
    }
    (
        code,
        Json(P {
            error: detail.into(),
            field,
        }),
    )
        .into_response()
}

/// The show on air as the consent words name it (ADR-0214): kept with the consent record
/// exactly as shown, so a later change to the show never rewrites what a caller agreed to.
#[derive(Clone, Debug, Default)]
pub(crate) struct OnAir {
    pub show_id: Option<uuid::Uuid>,
    pub presenter: String,
    /// The `{contact}` phrase as the words said it (ADR-0215).
    pub contact: String,
}

/// The consent words the station shows now, their version, and the show they name.
pub(crate) struct Words {
    pub text: String,
    pub version: String,
    pub on_air: OnAir,
}

/// The consent words the station shows now, and their version: `{kept}` from the station's
/// Jurisdiction setting (its programme recordings' period; No retention without a database),
/// `{contact}` from the show on air by the schedule, then the station's as the host
/// (ADR-0214, ADR-0215), else the station's alone, and `{presenter}` the show on air's
/// presenter, else the station's name (issue #26).
async fn words(state: &AppState) -> Words {
    let setting = match &state.db {
        Some(pool) => weavesignal_model::retention::load_setting(pool, state.station.id)
            .await
            .unwrap_or_default(),
        None => weavesignal_model::retention::Setting::default(),
    };
    let kept = crate::join::kept_phrase(setting.periods().programme_recordings);
    // The name and the contact in force (ADR-0237): a change on the setup page changes the
    // words, and so their version, at once.
    let station = state.station_name();
    let show = crate::video::on_air_show(state).await;
    let on_air = OnAir {
        show_id: show.as_ref().map(|s| s.id),
        presenter: show
            .as_ref()
            .map(|s| s.presenter.trim().to_owned())
            .unwrap_or_default(),
        contact: crate::join::contact_phrase(
            show.as_ref().map_or("", |s| s.contact.as_str()),
            &station,
            &state.consent_contact(),
        ),
    };
    // `{presenter}` (issue #26): the show on air's presenter, else the station's name.
    let text = consent_words_with_presenter(
        &state.join.consent_text,
        &station,
        &kept,
        &on_air.contact,
        &on_air.presenter,
    );
    let version = consent_version(&text);
    Words {
        text,
        version,
        on_air,
    }
}

/// Whether the words name a contact the station has not given: call-in waits for it.
fn contact_missing(state: &AppState) -> bool {
    state.join.consent_text.contains("{contact}") && state.consent_contact().trim().is_empty()
}

/// Check a consent against the words shown now: `Err` is the refusal to send.
fn check_consent(words: &Words, given: Option<&ConsentGiven>) -> Result<(), Response> {
    match given {
        Some(c) if c.accepted && c.version == words.version => Ok(()),
        Some(c) if c.accepted => Err(field_problem(
            StatusCode::CONFLICT,
            "consent",
            "The words about recording have changed since this page loaded. Read them again and tick the box.",
        )),
        _ => Err(field_problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "consent",
            "Tick the box to agree to your call being broadcast and recorded. You cannot call without it.",
        )),
    }
}

/// Keep a consent: in the studio for the screener, in the log, and in the database if there
/// is one. The log line carries who, when and which words; the record keeps the show on air
/// and the contact as the words said it (ADR-0214).
async fn keep_consent(state: &AppState, call: CallIn, on_air: &OnAir) -> Result<(), Response> {
    let c = &call.consent;
    tracing::info!(
        target: "weavesignal::consent",
        identity = %call.identity,
        name = %call.name,
        topic = %call.topic,
        by = ?c.by,
        at_ms = c.at_ms,
        version = %c.version,
        words = %c.text,
        show = ?on_air.show_id,
        presenter = %on_air.presenter,
        contact = %on_air.contact,
        "consent to record given"
    );
    if let Some(pool) = &state.db {
        let record = weavesignal_model::ConsentRecord {
            identity: call.identity.clone(),
            name: call.name.clone(),
            topic: call.topic.clone(),
            given_by: match c.by {
                ConsentBy::Caller => "caller",
                ConsentBy::Station => "station",
                ConsentBy::NotAsked => "not_asked",
            },
            words: c.text.clone(),
            words_version: c.version.clone(),
            accepted_at_ms: c.at_ms,
            show_id: on_air.show_id,
            presenter: on_air.presenter.clone(),
            contact: on_air.contact.clone(),
        };
        if let Err(e) = weavesignal_model::record_consent(pool, state.station.id, &record).await {
            // A consent that cannot be kept is not given: no token.
            tracing::error!(error = %e, identity = %call.identity, "cannot keep the consent");
            return Err(problem(
                StatusCode::SERVICE_UNAVAILABLE,
                "The station could not save your consent, so the call cannot go ahead. Try again in a minute.",
            ));
        }
    }
    state.hub.with_studio(|s, _| s.call_in(call));
    Ok(())
}

/// The admin token route's caller: consent given by the station on the caller's behalf.
pub(crate) async fn record_station_consent(
    state: &AppState,
    req: &TokenRequest,
) -> Result<(), Response> {
    let words = words(state).await;
    check_consent(&words, req.consent.as_ref())?;
    keep_consent(
        state,
        CallIn {
            identity: req.identity.clone(),
            name: req.name.clone(),
            topic: String::new(),
            consent: Consent {
                at_ms: now_ms(),
                version: words.version,
                by: ConsentBy::Station,
                text: words.text,
            },
        },
        &words.on_air,
    )
    .await
}

// ---- the player page ----

#[derive(Serialize, utoipa::ToSchema)]
pub struct PlayerInfo {
    pub station: String,
    pub show: String,
    /// The show on now (1.3.2): the keyed show whose window is open, else the schedule's show on
    /// air; `null` between shows. The player finds a keyed show by this id, never by `show`.
    pub show_id: Option<uuid::Uuid>,
    /// `show_id` is a keyed show whose window is open now (with its margins): the public stream
    /// plays the station's slate and the public picture is held back, so the player shows the
    /// lock, and plays the keyed stream for a key that opens the show.
    pub keyed: bool,
    /// The listener stream through the proxy; empty when not set up.
    pub stream_url: String,
    /// Every stream the listener may choose (ADR-0232): the Opus one at `stream_url` first,
    /// then each MP3 stream that is on, lowest rate first. Empty when the stream is not set up.
    pub streams: Vec<StreamChoice>,
    pub presenter: String,
    pub presenter_live: bool,
    /// Listeners hear the show now.
    pub show_on_air: bool,
    pub call_in: CallInInfo,
    /// TURN over TLS, for networks and browsers that block WebRTC's UDP (ADR-0059, ADR-0080).
    pub relay: RelayInfo,
    /// The picture and its sound as HLS, while the desk has video on (ADR-0009); `None`
    /// otherwise, and the player plays `stream_url`.
    pub video: Option<VideoInfo>,
}

/// One listener stream the player offers.
#[derive(Serialize, utoipa::ToSchema, Debug, PartialEq, Eq)]
pub struct StreamChoice {
    /// `opus` or `mp3`.
    pub codec: &'static str,
    /// Its constant bit rate, in kbit/s.
    pub kbps: u32,
    pub url: String,
}

/// `stream_url` with its last path segment replaced by `mount`: the listener process serves
/// every mount on one port, so each MP3 stream is reached beside the Opus one, through the same
/// proxy or edge. `None` when the address has no path to replace.
pub fn sibling(stream_url: &str, mount: &str) -> Option<String> {
    let after_scheme = stream_url.find("://")? + 3;
    let path_at = after_scheme + stream_url[after_scheme..].find('/')?;
    let (base, _) = stream_url[path_at..].rsplit_once('/')?;
    Some(format!("{}{base}/{mount}", &stream_url[..path_at]))
}

/// The streams the player offers, from the join settings (see [`PlayerInfo::streams`]).
pub fn streams(join: &crate::config::JoinConfig) -> Vec<StreamChoice> {
    if join.stream_url.is_empty() {
        return Vec::new();
    }
    let mut mp3: Vec<StreamChoice> = join
        .mp3
        .iter()
        .filter(|m| m.enabled && crate::config::is_mount_name(&m.mount))
        .filter_map(|m| {
            Some(StreamChoice {
                codec: "mp3",
                kbps: m.kbps,
                url: sibling(&join.stream_url, &m.mount)?,
            })
        })
        .collect();
    mp3.sort_by_key(|m| m.kbps);
    let mut seen = vec![join.stream_url.clone()];
    mp3.retain(|m| {
        let new = !seen.contains(&m.url);
        seen.push(m.url.clone());
        new
    });
    let mut all = vec![StreamChoice {
        codec: "opus",
        kbps: join.stream_kbps,
        url: join.stream_url.clone(),
    }];
    all.extend(mp3);
    all
}

/// Where the player finds the HLS: `live` (AV1 with Opus) and `audio` (the same Opus alone:
/// the audio-only toggle, ADR-0026, and older Apple devices, ADR-0024).
#[derive(Serialize, utoipa::ToSchema)]
pub struct VideoInfo {
    pub live: String,
    pub audio: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CallInInfo {
    pub open: bool,
    /// Why not, in a sentence for the listener.
    pub why_not: Option<String>,
    pub consent_text: String,
    pub consent_version: String,
    pub name_max: usize,
    pub topic_max: usize,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RelayInfo {
    pub turn_tls_port: u16,
    /// The STUN servers (`host:port`) the page may use, as the station's operator named them
    /// (ADR-0290). Empty by default: the page asks no STUN server, whatever LiveKit offers it.
    pub stun_servers: Vec<String>,
}

fn call_in_closed(state: &AppState) -> Option<String> {
    if !state.join.call_in {
        Some("This station does not take calls from the player page.".to_owned())
    } else if state.room.is_none() {
        Some("Calls are not set up at this station yet.".to_owned())
    } else if !crate::steps::call_in_open(state.hub.read_studio(|s| s.step_policy().step)) {
        // The show on air runs below Callers (ADR-0271): the lines are closed for it.
        Some(crate::steps::LINES_CLOSED.to_owned())
    } else if contact_missing(state) {
        Some("Calls are not set up at this station yet: it has not said how to ask for a call to be taken down.".to_owned())
    } else if !state.hub.view().desk.reachable {
        Some(
            "The studio is not taking calls right now. Keep listening and try again later."
                .to_owned(),
        )
    } else {
        None
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/player",
    operation_id = "public_player",
    tag = "public",
    summary = "The player page's facts",
    description = "The station, the show, the stream, whether the presenter is live, whether call-in is open (and the consent words), and the HLS addresses while the desk has video on.",
    responses(
        (status = 200, description = "The facts.", body = PlayerInfo),
    ),
    security(()),
)]
pub async fn player(State(state): State<Arc<AppState>>) -> Json<PlayerInfo> {
    let view = state.hub.view();
    let facts = me_state(
        "",
        Role::Listener,
        &view,
        state.hub.desk_status().as_ref(),
        false,
    );
    let why_not = call_in_closed(&state);
    let Words { text, version, .. } = words(&state).await;
    // The keyed windows are kept fresh by the keyed shows' driver; the windows are not read here
    // (a show is looked up below only when a keyed window's margins hold a show the schedule does
    // not name).
    let keyed_now = state
        .staff
        .api
        .access
        .live
        .active(crate::hub::now_ms() as i64)
        .first()
        .copied();
    // The show's name comes from the schedule (1.3.2), and names the show `show_id` does: a
    // keyed window's margins can hold a show the schedule does not yet (or no longer) name.
    let on_air = state.hub.read_studio(|s| s.step_show_on_air());
    let show_id = keyed_now.or(on_air);
    let show = match show_id {
        Some(id) if Some(id) != on_air => match state.db.as_ref() {
            Some(pool) => weavesignal_model::shows::get_show_by_id(pool, id)
                .await
                .ok()
                .flatten()
                .map(|s| s.name)
                .unwrap_or_else(|| view.show_name().to_owned()),
            None => view.show_name().to_owned(),
        },
        _ => view.show_name().to_owned(),
    };
    Json(PlayerInfo {
        station: state.station_name(),
        show,
        show_id,
        keyed: keyed_now.is_some(),
        stream_url: state.join.stream_url.clone(),
        streams: streams(&state.join),
        presenter: facts.presenter,
        presenter_live: facts.presenter_live,
        show_on_air: facts.show_on_air,
        call_in: CallInInfo {
            open: why_not.is_none(),
            why_not,
            consent_text: text,
            consent_version: version,
            name_max: NAME_MAX,
            topic_max: TOPIC_MAX,
        },
        relay: RelayInfo {
            turn_tls_port: state.turn_tls_port,
            stun_servers: state.join.stun_servers.clone(),
        },
        video: video_on(&state).then(|| {
            let base = state.join.hls_url.trim_end_matches('/');
            VideoInfo {
                live: format!("{base}/live.m3u8"),
                audio: format!("{base}/audio.m3u8"),
            }
        }),
    })
}

/// Whether the desk is writing HLS now.
pub(crate) fn video_on(state: &AppState) -> bool {
    state
        .hub
        .desk_status()
        .and_then(|d| d.video)
        .is_some_and(|v| v.hls)
}

/// A file of the desk's HLS (`/hls/{path}`): playlists never cached, segments briefly. Only
/// names the desk writes (letters, digits, `-`, `_`, `.`; at most two levels) are served,
/// and nothing while video is off.
#[utoipa::path(
    get,
    path = "/hls/{path}",
    operation_id = "public_hls_file",
    tag = "public",
    summary = "A file of the desk's HLS",
    description = "Playlists never cached, segments briefly. Only names the desk writes (letters, digits, `-`, `_`, `.`; at most two levels) are served, and nothing while video is off. The multivariant playlists name the steering route while steering has edges (ADR-0159).",
    params(("path" = String, Path, description = "A playlist or segment, such as `live.m3u8` or `audio/seg1.m4s`")),
    responses(
        (status = 200, description = "The file.", body = crate::openapi::File, content_type = "application/vnd.apple.mpegurl"),
        (status = 404, response = crate::openapi::NotFound),
    ),
    security(()),
)]
pub async fn hls_file(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(path): axum::extract::Path<String>,
) -> Response {
    let Some((mime, cache)) = hls_kind(&path) else {
        return problem(StatusCode::NOT_FOUND, "no such file".to_owned());
    };
    if !video_on(&state) {
        return problem(StatusCode::NOT_FOUND, "video is off".to_owned());
    }
    let parts: Vec<&str> = path.split('/').collect();
    // Keyed shows (1.3.2): the public HLS is held back while a keyed show's window is open and
    // for the HLS lag after (its playlists say so, and the player shows the lock and plays the
    // public sound), and no segment that may hold a keyed moment is served, whatever a playlist
    // says.
    //
    // The desk's start-up files (the two multivariant playlists and each rendition's init
    // segment, `weavesignal_keyed::hls_start_up`) carry no programme: they are held back with
    // the playlists, but not judged by when they were written, since the desk writes them once
    // as its HLS starts and a start inside a keyed window would otherwise leave the public
    // picture refused until the desk started again (1.3.4).
    let live = &state.staff.api.access.live;
    if let Some(pool) = state.db.as_ref() {
        live.refresh(pool, state.station.id).await;
    }
    let start_up = weavesignal_keyed::hls_start_up(&path);
    let held = live.public_hls_held(crate::hub::now_ms() as i64);
    if held && (mime.ends_with("mpegurl") || start_up) {
        return keyed_now();
    }
    match read_hls(&state, &path).await {
        // A programme file older than the shut times the station keeps cannot be judged, and
        // may hold a keyed show: no route serves it (ADR-0306 O4).
        Some((_, written))
            if !start_up
                && crate::keyed::too_old_to_judge(written, crate::hub::now_ms() as i64) =>
        {
            problem(StatusCode::NOT_FOUND, "no such file".to_owned())
        }
        Some((_, written))
            if !start_up && live.classify(written) != weavesignal_keyed::Segment::Public =>
        {
            keyed_now()
        }
        Some((bytes, _)) => {
            // The desk's top-level playlists are the multivariant ones; they get the
            // steering line while steering has edges (ADR-0159).
            let bytes = match state.steering.playlist_line() {
                Some(line) if parts.len() == 1 && mime.ends_with("mpegurl") => {
                    with_steering(bytes, &line)
                }
                _ => bytes,
            };
            (
                [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
                bytes,
            )
                .into_response()
        }
        None => problem(StatusCode::NOT_FOUND, "no such file".to_owned()),
    }
}

/// The public HLS's refusal while a keyed show holds it back.
fn keyed_now() -> Response {
    (
        StatusCode::FORBIDDEN,
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "error": "A keyed show is on: its picture is for key holders. The public stream plays meanwhile.",
            "code": "keyed",
        })),
    )
        .into_response()
}

/// A desk HLS file's type and public caching, or `None` for a name the desk does not write
/// (letters, digits, `-`, `_`, `.`; at most two levels; no part starting with a dot).
pub(crate) fn hls_kind(path: &str) -> Option<(&'static str, &'static str)> {
    let parts: Vec<&str> = path.split('/').collect();
    let safe = !path.is_empty()
        && path.len() <= 96
        && parts.len() <= 2
        && parts.iter().all(|c| {
            !c.is_empty()
                && !c.starts_with('.')
                && c.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        });
    if !safe {
        return None;
    }
    match path.rsplit_once('.').map(|(_, e)| e) {
        Some("m3u8") => Some(("application/vnd.apple.mpegurl", "no-cache")),
        Some("m4s") | Some("mp4") if path.starts_with("audio/") => {
            Some(("audio/mp4", "public, max-age=30"))
        }
        Some("m4s") | Some("mp4") => Some(("video/mp4", "public, max-age=30")),
        _ => None,
    }
}

/// A desk HLS file's bytes and when it was last written (Unix ms), for a path [`hls_kind`]
/// accepted.
pub(crate) async fn read_hls(state: &AppState, path: &str) -> Option<(Vec<u8>, i64)> {
    let file = state.join.hls_dir.join(path);
    tokio::task::spawn_blocking(move || {
        let written = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as i64;
        std::fs::read(&file).ok().map(|b| (b, written))
    })
    .await
    .ok()
    .flatten()
}

/// A multivariant playlist with the steering line as its second line, after `#EXTM3U`. Any
/// other text (not UTF-8, no `#EXTM3U`, or already steered) is returned as it was.
fn with_steering(bytes: Vec<u8>, line: &str) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return bytes;
    };
    match text.strip_prefix("#EXTM3U\n") {
        Some(rest) if !text.contains("#EXT-X-CONTENT-STEERING") => {
            format!("#EXTM3U\n{line}\n{rest}").into_bytes()
        }
        _ => bytes,
    }
}

// ---- call-in ----

// No `Debug`: the request carries the caller's chat session, which is never printed or logged.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CallInRequest {
    pub name: String,
    pub topic: String,
    #[serde(default)]
    pub consent: Option<ConsentGiven>,
    /// The answered challenge ([`crate::challenge`]); needed unless `join.challenge_bits` is 0.
    #[serde(default)]
    pub challenge: Option<crate::challenge::Answer>,
    /// The caller's chat session, when they are signed in to the chat on the player page (1.4,
    /// ADR-0304): the station checks that chat account against the chat's bans, and the
    /// screener sees BANNED BEFORE if it is banned. It never refuses a call, and the answer is
    /// the same either way. Left out, or not a session of this station's chat: not matched.
    #[serde(default)]
    #[schema(write_only)]
    pub chat_session: Option<String>,
}

/// Look the caller's chat session up in the chat's bans and, when the account is banned, mark
/// the caller for the screener (ADR-0304). Every outcome is silent to the caller: no session,
/// a session of the wrong shape, an unknown or expired one, no database, a database error.
/// The session is never logged, kept or passed on. Public for the database tests
/// (`tests/consent_db.rs`); the call-in route is its only caller.
pub async fn check_chat_ban(state: &AppState, identity: &str, session: Option<&str>) {
    let (Some(session), Some(pool)) = (session, &state.db) else {
        return;
    };
    match weavesignal_model::chat::ban_for_session(pool, state.station.id, session).await {
        Ok(Some(ban)) => {
            let ban = crate::studio::Ban::from_chat(&ban);
            state.hub.with_studio(|s, _| s.chat_ban(identity, ban));
        }
        Ok(None) => {}
        // The error is sqlx's, which never holds the bound values.
        Err(e) => tracing::warn!(error = %e, "call-in: cannot check the chat's bans"),
    }
}

/// What a person gets to join: a room token, its pass, and the one track to listen to.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Joined {
    pub pass: String,
    pub token: String,
    pub url: String,
    pub room: String,
    pub identity: String,
    pub role: Role,
    pub name: String,
    /// The desk's participant that publishes this person's mix-minus: the only one to
    /// subscribe to (every mix-minus is visible to everyone in the room).
    pub hear: String,
    /// While the desk has video on: the desk's participant that publishes the programme
    /// picture, the only picture to subscribe to (ADR-0028), and the page offers the camera.
    pub see: Option<String>,
    pub pass_expires_at_ms: u64,
}

/// The caller's address for the per-address limit. Behind the station's reverse proxy
/// (ADR-0048 rule 3) every connection comes from loopback, so a loopback peer is no address at
/// all unless `join.forwarded_for` takes the proxy's header: counting the proxy would turn six
/// calls per address into six calls an hour for the whole station.
pub(crate) fn peer(
    forwarded_for: bool,
    headers: &HeaderMap,
    conn: Option<SocketAddr>,
) -> Option<IpAddr> {
    if forwarded_for && let Some(ip) = forwarded_address(headers) {
        return Some(ip).filter(|ip| !ip.is_loopback());
    }
    conn.map(|c| c.ip()).filter(|ip| !ip.is_loopback())
}

/// The address the station's own proxy saw: the **last** `X-Forwarded-For` entry. A proxy that
/// appends (Cloudron's nginx, `$proxy_add_x_forwarded_for`) keeps whatever the client sent in
/// front of it, so the first entry is the client's to forge; one that replaces the header
/// (the Compose bundle's Caddy) sends a single entry, which is also the last.
pub(crate) fn forwarded_address(headers: &HeaderMap) -> Option<IpAddr> {
    weavesignal_proto::last_forwarded(
        headers
            .get_all("x-forwarded-for")
            .iter()
            .map(|v| v.to_str().ok()),
    )
}

fn joined(state: &AppState, claims: &PassClaims, pass: String) -> Response {
    let Some(room) = &state.room else {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "Joining is not set up at this station yet.",
        );
    };
    // A rehearsal pass (1.3) buys a token for the rehearsal room only, whatever its role: never
    // the studio room. With the rehearsal studio off it buys nothing.
    if claims.studio == Studio::Rehearsal {
        let Some(r) = state.hub.rehearsal.get() else {
            return problem(StatusCode::SERVICE_UNAVAILABLE, crate::rehearsal::OFF);
        };
        let room_name = r.room.clone();
        return match room.keys.participant_with(
            &room_name,
            &claims.id,
            &claims.name,
            claims.role,
            room.config.token_ttl_s,
            true,
        ) {
            Ok(token) => (
                StatusCode::CREATED,
                Json(Joined {
                    pass,
                    token,
                    url: room.config.public_url.clone(),
                    room: room_name,
                    identity: claims.id.clone(),
                    role: claims.role,
                    name: claims.name.clone(),
                    hear: format!("{}-mm-{}", r.config.desk_identity, claims.id),
                    see: None,
                    pass_expires_at_ms: claims.exp * 1000,
                }),
            )
                .into_response(),
            Err(e) => problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
    }
    // A caller joins their own booth (ADR-0193); anyone else the studio room.
    let room_name = weavesignal_proto::room_for(&room.config.name, claims.role, &claims.id);
    // Every invitation arrives standing by (1.3, the operator's answer to the plan's question
    // 9): the live desk keeps them off air until a press puts them on (the handover, taking the
    // air from automation, their On key, the schedule's bring-on).
    let token = if claims.kind == PassKind::Invite {
        room.keys.participant_standing_by(
            &room_name,
            &claims.id,
            &claims.name,
            claims.role,
            room.config.token_ttl_s,
            true,
            UNTIL_PUT_ON_AIR,
        )
    } else {
        room.keys.participant_with(
            &room_name,
            &claims.id,
            &claims.name,
            claims.role,
            room.config.token_ttl_s,
            true,
        )
    };
    match token {
        Ok(token) => (
            StatusCode::CREATED,
            Json(Joined {
                pass,
                token,
                url: room.config.public_url.clone(),
                room: room_name,
                identity: claims.id.clone(),
                role: claims.role,
                name: claims.name.clone(),
                hear: format!("{}-mm-{}", room.config.desk_identity, claims.id),
                // The programme picture is published in the studio room; a caller in their
                // booth hears the programme and is not shown it (ADR-0193).
                see: state
                    .hub
                    .desk_status()
                    .and_then(|d| d.video)
                    .filter(|_| claims.role != Role::Caller)
                    .map(|_| format!("{}-pgm", room.config.desk_identity)),
                pass_expires_at_ms: claims.exp * 1000,
            }),
        )
            .into_response(),
        Err(e) => problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Where a rehearsal pass stands (1.3): its session, open or not, and its show's step.
struct RehearsalPass {
    r: Arc<crate::rehearsal::Rehearsal>,
    /// The session the pass names, if it can be read.
    session: Option<weavesignal_model::rehearsal::Session>,
    /// It is the open session.
    open: bool,
    /// The show's name, for the page's sentences.
    show_name: String,
}

impl RehearsalPass {
    /// Why it cannot join the rehearsal room now, in a sentence for its page. After a move the
    /// sentence depends on whether `identity` was moved: only a person who was in the rehearsal
    /// when it moved is taken to the live studio by their page (1.3.1).
    fn closed(&self, identity: &str) -> Option<String> {
        if self.open {
            return None;
        }
        Some(match &self.session {
            Some(s) if s.ended == Some(weavesignal_model::rehearsal::Ended::Moved) => {
                if s.moved.iter().any(|m| m == identity) {
                    format!(
                        "The rehearsal for {} has moved to the live studio. This page takes you there.",
                        self.show_name
                    )
                } else {
                    format!(
                        "The rehearsal for {} has moved to the live studio, and this link was not in it when it moved, so it goes nowhere now. Ask whoever invited you for a link to the live studio.",
                        self.show_name
                    )
                }
            }
            _ => format!(
                "The rehearsal studio for {} is not open. Ask whoever invited you to open it again.",
                self.show_name
            ),
        })
    }
}

/// A rehearsal pass's session, read: `Err` is the refusal (the studio off, a pass with no
/// session).
async fn rehearsal_pass(state: &AppState, c: &PassClaims) -> Result<RehearsalPass, Response> {
    let Some(r) = state.hub.rehearsal.get().cloned() else {
        return Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            crate::rehearsal::OFF,
        ));
    };
    let Some(id) = c
        .session
        .as_deref()
        .and_then(|s| uuid::Uuid::parse_str(s).ok())
    else {
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "This link is not valid. Ask the station for a new one.",
        ));
    };
    let open = r.session().filter(|s| s.id == id);
    let session = match open.clone() {
        Some(s) => Some(s),
        None => r.store_session(id).await,
    };
    Ok(RehearsalPass {
        show_name: session
            .as_ref()
            .map_or_else(|| "this show".to_owned(), |s| s.show_name.clone()),
        open: open.is_some(),
        session,
        r,
    })
}

#[utoipa::path(
    post,
    path = "/api/v1/call-in",
    operation_id = "public_call_in",
    tag = "public",
    summary = "Call the studio",
    description = "A listener's call from the player page, with their consent to record (the words from `GET /api/v1/player`) and the answered challenge. A listener signed in to the chat on the player page also sends `chat_session`: the station checks that chat account against the chat's bans and, if it is banned, the screener sees BANNED BEFORE with the ban's day and reason (ADR-0304); the answer is the same either way, and the call is never refused for it. Answers with a pass and a room token for the caller's booth. 409 (`field` `consent`) when the words have changed since the page loaded; 429 over the per-address limit.",
    request_body = CallInRequest,
    responses(
        (status = 201, description = "The pass and the token.", body = Joined),
        (status = 409, response = crate::openapi::Conflict),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 429, description = "Too many calls from this address just now.", body = crate::openapi::Problem),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The token could not be signed.", body = crate::openapi::Problem),
    ),
    security(()),
)]
pub async fn call_in(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    conn: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(req): Json<CallInRequest>,
) -> Response {
    if let Some(why) = call_in_closed(&state) {
        return problem(StatusCode::SERVICE_UNAVAILABLE, why);
    }
    let Some(room) = &state.room else {
        unreachable!("call_in_closed checks the room");
    };
    let name = match clean_line(&req.name, NAME_MAX, "Your name") {
        Ok(n) if !n.is_empty() => n,
        Ok(_) => {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "name",
                "Add your name, or the name you'd like said on air.",
            );
        }
        Err(e) => return field_problem(StatusCode::UNPROCESSABLE_ENTITY, "name", e),
    };
    let topic = match clean_line(&req.topic, TOPIC_MAX, "What you'd like to talk about") {
        Ok(t) if !t.is_empty() => t,
        Ok(_) => {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "topic",
                "Say in a few words what you'd like to talk about.",
            );
        }
        Err(e) => return field_problem(StatusCode::UNPROCESSABLE_ENTITY, "topic", e),
    };
    let words = words(&state).await;
    if let Err(r) = check_consent(&words, req.consent.as_ref()) {
        return r;
    }
    // The challenge before the rate limit, so requests without the work count against nobody.
    if state.join.challenge_bits > 0
        && let Err(why) = state
            .joins
            .challenges
            .redeem(req.challenge.as_ref(), now_ms())
    {
        tracing::info!(refused = %why, "call-in: challenge refused");
        return field_problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "challenge",
            "The page's check before calling did not go through. Press Call the studio again.",
        );
    }
    let addr = peer(
        state.join.forwarded_for,
        &headers,
        conn.map(|Extension(ConnectInfo(a))| a),
    );
    let allowed = state.joins.limiter.lock().expect("joins lock").allow(
        addr,
        now_ms(),
        state.join.calls_per_address_per_hour,
        state.join.calls_per_minute,
    );
    if !allowed {
        return problem(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many calls from here just now. Wait a few minutes and try again.",
        );
    }
    let identity = mint_identity(Role::Caller);
    let (pass, claims) = match room.keys.pass(
        PassKind::Call,
        Role::Caller,
        &identity,
        &name,
        state.join.call_pass_ttl_s,
    ) {
        Ok(p) => p,
        Err(e) => return problem(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    if let Err(r) = keep_consent(
        &state,
        CallIn {
            identity: identity.clone(),
            name,
            topic,
            consent: Consent {
                at_ms: now_ms(),
                version: words.version,
                by: ConsentBy::Caller,
                text: words.text,
            },
        },
        &words.on_air,
    )
    .await
    {
        return r;
    }
    // Only once the call is going ahead, and whatever it finds the answer is the same.
    check_chat_ban(&state, &identity, req.chat_session.as_deref()).await;
    tracing::info!(caller = %identity, "call-in: caller token issued");
    joined(&state, &claims, pass)
}

/// A challenge for the next call: harder while the station's minute is at least half used.
#[utoipa::path(
    get,
    path = "/api/v1/call-in/challenge",
    operation_id = "public_call_in_challenge",
    tag = "public",
    summary = "A challenge to answer before calling",
    description = "A proof-of-work challenge (ADR-0006); harder while the station is busy. Never cached.",
    responses(
        (status = 200, description = "The challenge.", body = crate::challenge::Challenge),
    ),
    security(()),
)]
pub async fn call_in_challenge(State(state): State<Arc<AppState>>) -> Response {
    let now = now_ms();
    let busy = state
        .joins
        .limiter
        .lock()
        .expect("joins lock")
        .station_load(now)
        * 2
        >= state.join.calls_per_minute as usize;
    let bits = if busy {
        state.join.challenge_bits_busy
    } else {
        state.join.challenge_bits
    };
    let c = state
        .joins
        .challenges
        .issue(bits, now, state.join.challenge_ttl_s * 1000);
    ([(header::CACHE_CONTROL, "no-store")], Json(c)).into_response()
}

// ---- passes ----

/// The pass in `Authorization: Bearer rsp1...`, checked; `Err` is the refusal.
fn pass_of(state: &AppState, headers: &HeaderMap) -> Result<(String, PassClaims), Response> {
    let Some(room) = &state.room else {
        return Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "Joining is not set up at this station yet.",
        ));
    };
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    match room.keys.verify_pass(given) {
        Ok(c) => Ok((given.to_owned(), c)),
        Err(weavesignal_proto::TokenError::Expired) => Err(problem(
            StatusCode::GONE,
            "This link has expired. Ask the station for a new one.",
        )),
        Err(_) => Err(problem(
            StatusCode::UNAUTHORIZED,
            "This link is not valid. Check you copied all of it, or ask the station for a new one.",
        )),
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PassInfo {
    pub kind: PassKind,
    pub role: Role,
    pub identity: String,
    pub name: String,
    pub station: String,
    pub show: String,
    /// The show the invitation is for (1.3.2): a rehearsal link's rehearsed show, a moved pass's
    /// show, else the show on now by the schedule (a keyed window's show first), as the
    /// player's `show_id` says; `null` between shows. The join page finds the show's keyed
    /// line by this id.
    pub show_id: Option<uuid::Uuid>,
    /// That show is a keyed show now: its rule says `key` and it has not opened to everyone. The
    /// join page says who will hear the guest, and that the guest needs no key.
    pub keyed: bool,
    pub expires_at_ms: u64,
    pub ended: bool,
    pub relay: RelayInfo,
    /// Why the pass cannot join the room now, in a sentence for its page, while the show on
    /// air runs at a step that has switched its seat off (ADR-0271); the pass stays good for
    /// later. For a rehearsal link, while its session is not open, or its show's step has
    /// switched the seat off. `None` when it can join.
    pub not_now: Option<String>,
    /// Where the link leads (1.3): `live`, or `rehearsal`, whose desk reaches no air. For a
    /// rehearsal link `show` is the rehearsed show.
    pub studio: Studio,
}

/// The show a live pass is for (1.3.2): the one a moved pass was made for, else the show on now
/// (a keyed window's show before the schedule's, as the player's `show_id` has it).
async fn pass_show(state: &AppState, c: &PassClaims) -> Option<uuid::Uuid> {
    if let (Some(slug), Some(pool)) = (c.show.as_deref(), state.db.as_ref()) {
        match weavesignal_model::shows::get_show(pool, state.station.id, slug).await {
            Ok(Some(show)) => return Some(show.id),
            Ok(None) => {}
            Err(e) => tracing::debug!(error = %e, "a moved pass's show could not be read"),
        }
    }
    state
        .staff
        .api
        .access
        .live
        .active(crate::hub::now_ms() as i64)
        .first()
        .copied()
        .or_else(|| state.hub.read_studio(|s| s.step_show_on_air()))
}

/// Whether a show is keyed now: its rule says `key` and it has not opened to everyone.
async fn show_is_keyed(state: &AppState, show: Option<uuid::Uuid>) -> bool {
    let (Some(show), Some(pool)) = (show, state.db.as_ref()) else {
        return false;
    };
    match weavesignal_model::listener_keys_db::get_access(pool, state.station.id, show).await {
        Ok(access) => keyed_by(access.as_ref(), crate::hub::now_ms() as i64),
        Err(e) => {
            tracing::debug!(error = %e, "a pass's show: its key rule could not be read");
            false
        }
    }
}

/// The rule row says `key` now (a show without a row is public).
pub(crate) fn keyed_by(
    access: Option<&weavesignal_model::listener_keys_db::Access>,
    now_ms: i64,
) -> bool {
    access.is_some_and(|a| {
        weavesignal_model::listener_keys::effective(&a.rule, a.opens_at_ms, now_ms)
            == weavesignal_model::listener_keys::Effective::Key
    })
}

/// The seat the step hides from this pass, if it does and the person is not already in the
/// room (a step never removes anyone).
fn step_refusal(state: &AppState, c: &PassClaims) -> Option<crate::steps::Hidden> {
    let policy = state.hub.read_studio(|s| s.step_policy());
    let in_room = state
        .hub
        .desk_status()
        .is_some_and(|d| d.people.iter().any(|p| p.identity == c.id));
    crate::steps::pass_refusal(policy, c.role, &c.id, in_room)
}

#[utoipa::path(
    get,
    path = "/api/v1/pass",
    operation_id = "public_pass_info",
    tag = "join",
    summary = "What a pass is",
    description = "The pass is the bearer: from an invitation's link or a call-in. Says who it is for and whether the studio has ended it. `not_now` says why the pass cannot join yet when the show on air runs at a step that has switched its seat off (ADR-0271); the pass stays good for later. `show_id` and `keyed` (1.3.2) say which show the invitation is for and whether that show needs a key now, for the join page's line about who will hear the guest.",
    responses(
        (status = 200, description = "The pass.", body = PassInfo),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 410, description = "This link has expired. Ask the station for a new one.", body = crate::openapi::Problem),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("pass" = [])),
)]
pub async fn pass_info(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let (_, c) = match pass_of(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if c.studio == Studio::Rehearsal {
        let rp = match rehearsal_pass(&state, &c).await {
            Ok(rp) => rp,
            Err(r) => return r,
        };
        let session_show = rp.session.as_ref().map(|s| s.show_id);
        let not_now = match rp.closed(&c.id) {
            Some(why) => Some(why),
            None => rehearsal_step_refusal(&rp, &c)
                .await
                .map(|h| h.at_join().to_owned()),
        };
        return Json(PassInfo {
            kind: c.kind,
            role: c.role,
            identity: c.id.clone(),
            name: c.name.clone(),
            station: state.station_name(),
            show: rp.show_name.clone(),
            show_id: session_show,
            keyed: show_is_keyed(&state, session_show).await,
            expires_at_ms: c.exp * 1000,
            ended: state.joins.pass_ended(&c),
            relay: RelayInfo {
                turn_tls_port: state.turn_tls_port,
                stun_servers: state.join.stun_servers.clone(),
            },
            not_now,
            studio: Studio::Rehearsal,
        })
        .into_response();
    }
    let show_id = pass_show(&state, &c).await;
    Json(PassInfo {
        kind: c.kind,
        role: c.role,
        identity: c.id.clone(),
        name: c.name.clone(),
        station: state.station_name(),
        show_id,
        keyed: show_is_keyed(&state, show_id).await,
        // A moved pass names the show it was made for, whatever is on air now (1.3.1).
        show: c
            .show_name
            .clone()
            .unwrap_or_else(|| state.hub.view().show_name().to_owned()),
        expires_at_ms: c.exp * 1000,
        ended: state.joins.pass_ended(&c),
        relay: RelayInfo {
            turn_tls_port: state.turn_tls_port,
            stun_servers: state.join.stun_servers.clone(),
        },
        not_now: step_refusal(&state, &c).map(|h| h.at_join().to_owned()),
        studio: Studio::Live,
    })
    .into_response()
}

/// The seat the rehearsed show's step hides from a rehearsal pass (ADR-0271): invitations to a
/// rehearsal follow the rehearsed show's step, never the show on air's.
async fn rehearsal_step_refusal(
    rp: &RehearsalPass,
    c: &PassClaims,
) -> Option<crate::steps::Hidden> {
    let show = rp.session.as_ref()?.show_id;
    let policy = rp.r.policy_of(show).await?;
    let in_room = rp.r.has_person(&c.id);
    crate::steps::pass_refusal(policy, c.role, &c.id, in_room)
}

/// A token for a rehearsal pass (1.3): only while the session it names is open, its show's step
/// allows the seat, and the room has space (`rehearsal.max_people`).
async fn rehearsal_token(state: &AppState, c: &PassClaims, pass: String) -> Response {
    let rp = match rehearsal_pass(state, c).await {
        Ok(rp) => rp,
        Err(r) => return r,
    };
    if let Some(why) = rp.closed(&c.id) {
        return problem(StatusCode::CONFLICT, why);
    }
    if let Some(hidden) = rehearsal_step_refusal(&rp, c).await {
        return problem(StatusCode::CONFLICT, hidden.at_join());
    }
    let max = usize::from(rp.r.config.max_people);
    if !rp.r.has_person(&c.id) && rp.r.people_in_room(state.hub.room.as_ref(), &c.id).await >= max {
        return problem(
            StatusCode::CONFLICT,
            format!(
                "The rehearsal studio for {} is full: it takes {max} people at once. Try again when someone leaves.",
                rp.show_name
            ),
        );
    }
    joined(state, c, pass)
}

/// A fresh room token for the pass's identity. A caller's needs their consent still on file:
/// in the studio, or, after a restart of the control plane, in the database while their call
/// has not ended (it is put back in the studio).
#[utoipa::path(
    post,
    path = "/api/v1/pass/token",
    operation_id = "public_pass_token",
    tag = "join",
    summary = "A room token for a pass",
    description = "Signs a token for the person's room: a caller's booth, or the studio. 410 when the studio has ended the pass or no longer has the call on file, or when the lines have closed on a caller. 409 when the show on air runs at a step that has switched this seat off (ADR-0271): the sentence says so, and the pass stays good for later. Someone already in the room is never refused.",
    responses(
        (status = 201, description = "The pass and the token.", body = Joined),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 409, response = crate::openapi::Conflict),
        (status = 410, description = "This link has expired, or the studio has ended it.", body = crate::openapi::Problem),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The token could not be signed.", body = crate::openapi::Problem),
    ),
    security(("pass" = [])),
)]
pub async fn pass_token(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let (pass, c) = match pass_of(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if c.studio == Studio::Rehearsal && !state.joins.pass_ended(&c) {
        return rehearsal_token(&state, &c, pass).await;
    }
    if state.joins.pass_ended(&c) {
        return problem(
            StatusCode::GONE,
            if c.role == Role::Caller {
                "This call has ended. To call again, start from the player page."
            } else {
                "The studio has ended this invitation. Ask the station for a new link."
            },
        );
    }
    // A seat the show on air's step has switched off (ADR-0271). A caller's wait is over (410);
    // an invitation stays good for later (409).
    if let Some(hidden) = step_refusal(&state, &c) {
        return problem(
            if c.role == Role::Caller {
                StatusCode::GONE
            } else {
                StatusCode::CONFLICT
            },
            hidden.at_join(),
        );
    }
    if c.role == Role::Caller
        && state.hub.read_studio(|s| s.call_in_of(&c.id).is_none())
        && !crate::retention::restore_consent(&state, &c.id).await
    {
        return problem(
            StatusCode::GONE,
            "The studio no longer has your call on file. To call again, start from the player page.",
        );
    }
    joined(&state, &c, pass)
}

/// One person's own state, as server-sent events: at once, then on each change.
#[utoipa::path(
    get,
    path = "/api/v1/pass/events",
    operation_id = "public_pass_events",
    tag = "join",
    summary = "A person's state, as events",
    description = "Server-sent events: a `me` event whose data is the person's state as JSON, at once and when it changes; a keep-alive every 10 seconds.",
    responses(
        (status = 200, description = "An event stream (`text/event-stream`).", body = String, content_type = "text/event-stream"),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 410, description = "This link has expired. Ask the station for a new one.", body = crate::openapi::Problem),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("pass" = [])),
)]
pub async fn pass_events(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let (_, c) = match pass_of(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let mut last = String::new();
    // A rehearsal link (1.3): its session, and the move to the live studio once minted (once
    // for this stream; a page that reconnects is sent a fresh one).
    let session = (c.studio == Studio::Rehearsal)
        .then(|| {
            c.session
                .as_deref()
                .and_then(|s| uuid::Uuid::parse_str(s).ok())
        })
        .flatten();
    let mut moved: Option<crate::join::MoveTo> = None;
    let stream = IntervalStream::new(tokio::time::interval(ME_TICK)).filter_map(move |_| {
        let ended = state.joins.pass_ended(&c);
        let rehearsal = state
            .hub
            .rehearsal
            .get()
            .filter(|_| c.studio == Studio::Rehearsal);
        let me: MeState = match rehearsal {
            Some(r) => {
                let open = session.is_some() && r.session().map(|s| s.id) == session;
                let now = now_ms() as i64;
                if moved.is_none()
                    && let Some(m) = session.and_then(|sid| r.move_of(sid, &c.id, now))
                {
                    moved = mint_move(&state, &c, &m);
                }
                let desk = r.desk_status();
                let mut me = me_state(
                    &c.id,
                    c.role,
                    &state.hub.view(),
                    desk.as_ref(),
                    ended || (!open && moved.is_none()),
                );
                me.studio = Studio::Rehearsal;
                me.show = r
                    .session()
                    .filter(|s| Some(s.id) == session)
                    .map(|s| s.show_name)
                    .or_else(|| moved.as_ref().map(|m| m.show.clone()))
                    .unwrap_or_default();
                // Nothing in the rehearsal studio is on air or open.
                me.open = false;
                me.show_on_air = false;
                me.presenter = String::new();
                me.presenter_live = false;
                me.desk_reachable = desk.is_some();
                me.move_to = moved.clone();
                me
            }
            None => {
                let desk = state.hub.desk_status();
                let mut me = me_state(
                    &c.id,
                    c.role,
                    &state.hub.view(),
                    desk.as_ref(),
                    ended || c.studio == Studio::Rehearsal,
                );
                let standing = state.joins.standing_by(&c.id, c.role, desk.as_ref());
                me.standing_by = standing && matches!(me.phase, Phase::OffAir | Phase::Cue);
                me
            }
        };
        let mut me = me;
        me.released = state.joins.released(&c.id, c.iat);
        let json = serde_json::to_string(&me).expect("the state serialises");
        if json == last {
            None
        } else {
            last = json.clone();
            Some(Ok::<_, Infallible>(Event::default().event("me").data(json)))
        }
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
        .into_response()
}

/// A moved person's live pass and link (1.3): the same identity, role and name, to the live
/// studio for the move's show, for the station's invitation lifetime.
fn mint_move(
    state: &AppState,
    c: &PassClaims,
    m: &weavesignal_model::rehearsal::Session,
) -> Option<crate::join::MoveTo> {
    let room = state.room.as_ref()?;
    let opening = m.opening.as_ref()?;
    let ttl = state
        .join
        .invite_ttl_s
        .clamp(1, weavesignal_proto::MAX_PASS_TTL_S);
    let scope = PassScope::moved(
        &m.show_slug,
        &m.show_name,
        u64::try_from(opening.standby_until_ms).unwrap_or(0),
    );
    match room
        .keys
        .pass_with(PassKind::Invite, c.role, &c.id, &c.name, ttl, scope)
    {
        Ok((pass, _)) => {
            tracing::info!(identity = %c.id, show = %m.show_slug, "a moved person's live pass is sent");
            Some(crate::join::MoveTo {
                link: invite_link(&state.join.public_url, &pass),
                pass,
                show: m.show_name.clone(),
                airing_start_ms: opening.airing_start_ms,
            })
        }
        Err(e) => {
            tracing::warn!(identity = %c.id, error = %e, "cannot sign a moved person's live pass");
            None
        }
    }
}

/// A caller hangs up: out of the queue with no held place, out of the room, the pass ended.
/// Anyone else's page simply leaves the room.
#[utoipa::path(
    post,
    path = "/api/v1/pass/leave",
    operation_id = "public_pass_leave",
    tag = "join",
    summary = "Hang up",
    description = "A caller's call ends: out of the queue and the room, no held place. For anyone else it does nothing.",
    responses(
        (status = 204, description = "Done."),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 410, description = "This link has expired. Ask the station for a new one.", body = crate::openapi::Problem),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("pass" = [])),
)]
pub async fn pass_leave(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let (_, c) = match pass_of(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if c.role == Role::Caller {
        state.joins.end(&c.id);
        state.hub.with_studio(|s, now| s.forget(&c.id, now));
        crate::retention::call_ended(&state, &c.id).await;
        if let Some(room) = &state.hub.room
            && let Err(e) = room.remove(&c.id).await
        {
            tracing::warn!(caller = %c.id, error = %format!("{e:#}"), "cannot remove the caller who hung up");
        }
        tracing::info!(caller = %c.id, "caller hung up");
    }
    StatusCode::NO_CONTENT.into_response()
}

// ---- invitations (staff) ----

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteRequest {
    /// `guest`, `dj` or `presenter`. Left out only with `for_me`, where it is `presenter`.
    #[serde(default)]
    pub role: Option<Role>,
    #[serde(default)]
    pub name: String,
    /// Seconds; the station's `join.invite_ttl_s` when left out, and never more.
    #[serde(default)]
    pub ttl_s: Option<u64>,
    /// A presenter's invitation for the signed-in account itself (ADR-0274): the Solo DJ's own
    /// microphone link, allowed at every step for the show's presenter. The name is the
    /// account's unless one is given, and the identity is the account's own, so the same link
    /// can be made again. Needs a staff session, not the station key.
    #[serde(default)]
    pub for_me: bool,
    /// Which studio the link leads to (1.3): `live` (the default) or `rehearsal`, the
    /// rehearsal studio for `show`, whose session must be open. A rehearsal link follows that
    /// show's step, not the show on air's, and buys nothing once its session has ended.
    #[serde(default)]
    pub studio: Studio,
    /// The show to rehearse, by its slug: needed with `studio` `rehearsal`, and only then.
    #[serde(default)]
    pub show: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Invite {
    pub pass: String,
    pub identity: String,
    pub role: Role,
    pub name: String,
    pub expires_at_ms: u64,
    /// Where the link leads: `live` or `rehearsal` (1.3).
    pub studio: Studio,
    /// The join page with the pass in the fragment, which browsers never send: absolute on the
    /// station's public address (`publishing.public_url`) when it is set, else a path.
    pub link: String,
}

/// An invitation's link: on the station's public address when one is set (on Cloudron the join
/// page is only there, outside the login), else relative to the address the caller reached.
fn invite_link(public_url: &str, pass: &str) -> String {
    format!("{}/join/#{pass}", public_url.trim_end_matches('/'))
}

#[utoipa::path(
    post,
    path = "/api/v1/invites",
    operation_id = "public_invite",
    tag = "join",
    summary = "An invitation link",
    description = "A link for a guest, a remote DJ or a presenter. A caller joins another way (422). The show on air's step decides which seats can be invited (ADR-0271): below `guests` a guest or a second presenter is refused, below `full` a DJ is, each with 422 and `field` `role`; the pass is checked again when it is used. With `for_me` the invitation is a presenter's for the signed-in account, allowed at every step for the show's presenter (403 for another account at Solo, 422 for the station key); it is the Solo DJ's own microphone link. A window that is preparing a show may make it too (1.3.2): making a link is not changing what is on air.",
    request_body = InviteRequest,
    responses(
        (status = 201, description = "The invitation.", body = Invite),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
pub async fn invite(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<InviteRequest>,
) -> Response {
    let actor = match state.check(&headers, crate::staff::Need::Staff) {
        Ok(a) => a,
        Err(r) => return r,
    };
    let Some(room) = &state.room else {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "the room is not configured: set WEAVESIGNAL_LIVEKIT_API_SECRET",
        );
    };
    // A rehearsal link (1.3): for the open session of the show named, made by whoever may run
    // its rehearsal, at that show's step.
    let mut scope = PassScope::default();
    let policy = if req.studio == Studio::Rehearsal {
        match rehearsal_invite(&state, &actor, req.show.as_deref()).await {
            Ok((session, policy)) => {
                scope = PassScope::rehearsal(&session.to_string());
                policy
            }
            Err(r) => return r,
        }
    } else {
        if req.show.is_some() {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "show",
                "a show is named only for a link to the rehearsal studio",
            );
        }
        state.hub.read_studio(|s| s.step_policy())
    };
    let name = match clean_line(&req.name, 120, "a name") {
        Ok(n) => n,
        Err(e) => return problem(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let (role, identity, name) = if req.for_me {
        if !matches!(req.role, None | Some(Role::Presenter)) {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "role",
                "an invitation for yourself is a presenter's",
            );
        }
        let crate::staff::Actor::Staff(account) = &actor else {
            return problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "an invitation for yourself needs a signed-in account, not the station key",
            );
        };
        if !crate::steps::own_link_allowed(policy, account.id) {
            return problem(
                StatusCode::FORBIDDEN,
                "While this show runs at Solo, only its presenter makes their own microphone link. Ask an admin to name you its presenter, or move the show up a step.",
            );
        }
        let name = if name.is_empty() {
            let own = account.name.trim();
            let shown = if own.is_empty() {
                account.username.as_str()
            } else {
                own
            };
            shown.to_owned()
        } else {
            name
        };
        (
            Role::Presenter,
            crate::steps::own_identity(account.id),
            name,
        )
    } else {
        let Some(role) = req.role else {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "role",
                "an invitation is for a guest, a remote DJ or a presenter: say which, or ask for one for yourself",
            );
        };
        if !matches!(role, Role::Guest | Role::Dj | Role::Presenter) {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "role",
                format!(
                    "an invitation is for a guest, a remote DJ or a presenter; a {role} joins another way"
                ),
            );
        }
        // The show on air's step may have switched the seat off (ADR-0271).
        if let Some(hidden) = crate::steps::hidden_seat(policy.step, role, false) {
            return field_problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "role",
                hidden.when_making(policy.step),
            );
        }
        (role, mint_identity(role), name)
    };
    let ttl = req
        .ttl_s
        .unwrap_or(state.join.invite_ttl_s)
        .min(state.join.invite_ttl_s);
    match room
        .keys
        .pass_with(PassKind::Invite, role, &identity, &name, ttl, scope)
    {
        Ok((pass, claims)) => {
            tracing::info!(identity = %identity, %role, ttl_s = ttl, for_me = req.for_me, studio = claims.studio.as_str(), "invitation made");
            (
                StatusCode::CREATED,
                Json(Invite {
                    link: invite_link(&state.join.public_url, &pass),
                    pass,
                    identity,
                    role,
                    name,
                    expires_at_ms: claims.exp * 1000,
                    studio: claims.studio,
                }),
            )
                .into_response()
        }
        Err(e) => problem(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()),
    }
}

/// The open rehearsal session a rehearsal link is made for, and its show's step: `Err` is the
/// refusal (503 the studio off, 422 no show named, 404 no such show, 403 no rights over it, 409
/// its session not open).
async fn rehearsal_invite(
    state: &AppState,
    actor: &crate::staff::Actor,
    show: Option<&str>,
) -> Result<(uuid::Uuid, crate::studio::StepPolicy), Response> {
    let Some(r) = state.hub.rehearsal.get() else {
        return Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            crate::rehearsal::OFF,
        ));
    };
    let Some(slug) = show.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(field_problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "show",
            "a link to the rehearsal studio names the show it rehearses",
        ));
    };
    let Some(session) = r.session().filter(|s| s.show_slug == slug) else {
        return Err(match r.show_ref(slug).await {
            None => problem(
                StatusCode::NOT_FOUND,
                format!("show `{slug}` does not exist"),
            ),
            Some(found) => problem(
                StatusCode::CONFLICT,
                format!(
                    "The rehearsal studio is not open for {}. Open it first, then invite people to it.",
                    found.name
                ),
            ),
        });
    };
    if !crate::steps::may_change(actor, session.presenter_account) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            format!(
                "Only an admin, a producer or the presenter of {} invites people to its rehearsal.",
                session.show_name
            ),
        ));
    }
    let Some(policy) = r.policy_of(session.show_id).await else {
        return Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "the rehearsed show's step could not be read",
        ));
    };
    Ok((session.id, policy))
}

// ---- the description (ADR-0195) ----

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    player,
    hls_file,
    call_in,
    call_in_challenge,
    pass_info,
    pass_token,
    pass_events,
    pass_leave,
    invite
))]
pub(crate) struct Api;

#[cfg(test)]
mod tests {
    #[test]
    fn a_passs_show_is_keyed_while_its_rule_says_key_and_it_has_not_opened() {
        use weavesignal_model::listener_keys_db::Access;
        let access = |rule: &str, opens: Option<i64>| Access {
            show_id: uuid::Uuid::from_u128(1),
            rule: rule.into(),
            opens_at_ms: opens,
            slate: "announcement".into(),
            slate_note: String::new(),
            slate_cart: None,
            updated_ms: 0,
            updated_by: "test".into(),
        };
        assert!(!keyed_by(None, 10), "a show with no rule row is public");
        assert!(!keyed_by(Some(&access("public", None)), 10));
        assert!(keyed_by(Some(&access("key", None)), 10));
        assert!(keyed_by(Some(&access("key", Some(100))), 10));
        assert!(
            !keyed_by(Some(&access("key", Some(100))), 100),
            "opened to everyone"
        );
    }

    #[test]
    fn an_invitation_link_is_on_the_public_address_when_there_is_one() {
        // Cloudron: the join page is on the public domain, outside the login.
        assert_eq!(
            super::invite_link("https://kettle.example/", "p.q.r"),
            "https://kettle.example/join/#p.q.r"
        );
        // Compose with no public address: relative, to wherever the app reached the station.
        assert_eq!(super::invite_link("", "p.q.r"), "/join/#p.q.r");
    }

    use super::*;

    #[test]
    fn behind_the_proxy_the_peer_is_the_forwarded_address_or_none() {
        let mut h = HeaderMap::new();
        let proxy: SocketAddr = "127.0.0.1:50123".parse().unwrap();
        let direct: SocketAddr = "192.0.2.7:50123".parse().unwrap();
        // The proxy's own address is never counted as a caller's.
        assert_eq!(peer(false, &h, Some(proxy)), None);
        assert_eq!(peer(false, &h, Some(direct)), Some(direct.ip()));
        h.insert("x-forwarded-for", "198.51.100.4".parse().unwrap());
        assert_eq!(
            peer(true, &h, Some(proxy)),
            Some("198.51.100.4".parse().unwrap())
        );
        assert_eq!(
            peer(false, &h, Some(proxy)),
            None,
            "the header is ignored unless trusted"
        );
        // A proxy on this machine forwarding a local client: still no address.
        h.insert("x-forwarded-for", "127.0.0.1".parse().unwrap());
        assert_eq!(peer(true, &h, Some(proxy)), None);
    }

    #[test]
    fn a_forged_forwarded_for_is_not_the_callers_address() {
        // The client sent "6.6.6.6, 7.7.7.7"; a proxy that appends added the address it saw.
        let proxy: SocketAddr = "127.0.0.1:50123".parse().unwrap();
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            "6.6.6.6, 7.7.7.7,198.51.100.4".parse().unwrap(),
        );
        assert_eq!(
            peer(true, &h, Some(proxy)),
            Some("198.51.100.4".parse().unwrap())
        );
        // The client's own header line, then the proxy's: the proxy's last entry counts.
        let mut h = HeaderMap::new();
        h.append("x-forwarded-for", "6.6.6.6".parse().unwrap());
        h.append(
            "x-forwarded-for",
            "203.0.113.9, 2001:db8::5".parse().unwrap(),
        );
        assert_eq!(
            peer(true, &h, Some(proxy)),
            Some("2001:db8::5".parse().unwrap())
        );
        // A forged first entry varied per request changes nothing: one caller, one address.
        let a = |forged: &str| {
            let mut h = HeaderMap::new();
            h.insert(
                "x-forwarded-for",
                format!("{forged}, 198.51.100.4").parse().unwrap(),
            );
            peer(true, &h, Some(proxy))
        };
        assert_eq!(a("10.0.0.1"), a("10.0.0.2"));
        // Rubbish in the last entry is no address, not the forged one before it.
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "6.6.6.6, unknown".parse().unwrap());
        assert_eq!(peer(true, &h, Some(proxy)), None);
    }

    #[test]
    fn each_mp3_stream_is_offered_beside_the_opus_one() {
        use crate::config::{JoinConfig, Mp3Stream};
        assert_eq!(
            sibling("https://radio.example/programme.opus", "programme.mp3").as_deref(),
            Some("https://radio.example/programme.mp3")
        );
        assert_eq!(
            sibling(
                "http://127.0.0.1:7312/listen/programme.opus",
                "programme-high.mp3"
            )
            .as_deref(),
            Some("http://127.0.0.1:7312/listen/programme-high.mp3")
        );
        assert_eq!(sibling("https://radio.example", "programme.mp3"), None);
        let mp3 = |enabled, mount: &str, kbps| Mp3Stream {
            enabled,
            mount: mount.into(),
            kbps,
        };
        let mut join = JoinConfig {
            stream_url: "https://radio.example/programme.opus".into(),
            stream_kbps: 128,
            mp3: vec![
                mp3(true, "programme-high.mp3", 320),
                mp3(false, "off.mp3", 192),
                mp3(true, "programme.mp3", 128),
                mp3(true, "programme.mp3", 160),
                mp3(true, "programme.opus", 64),
                mp3(true, "../x", 64),
            ],
            ..JoinConfig::default()
        };
        let got: Vec<(&str, u32, String)> = streams(&join)
            .into_iter()
            .map(|s| (s.codec, s.kbps, s.url))
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    "opus",
                    128,
                    "https://radio.example/programme.opus".to_owned()
                ),
                ("mp3", 128, "https://radio.example/programme.mp3".to_owned()),
                (
                    "mp3",
                    320,
                    "https://radio.example/programme-high.mp3".to_owned()
                ),
            ]
        );
        join.stream_url.clear();
        assert!(streams(&join).is_empty());
    }
}
