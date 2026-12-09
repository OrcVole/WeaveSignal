// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! A key's personal stream address (1.5; `docs/reference/design/keyed-shows.md`, section 4):
//! `GET /members/<address>.opus` (and `.mp3`) for a radio app, a smart speaker's stream player,
//! a car's, or a relay: anything that plays a stream address and cannot enter a key or renew a
//! token.
//!
//! **What it plays.** The keyed show on now that the key opens, from the listener process's keyed
//! mount, carried by the control plane as `/listen/k/` is, so that it can end the stream. At any
//! other time it is refused (`403`, with a `code`): nothing keyed on now (`not_on_now`), a keyed
//! show the key does not open, a change of keyed show (`changing_show`), or the key's own state
//! and window. A wrong address is `403 not_recognised` and counts as a wrong key against the
//! address it came from.
//!
//! **Why a secret and not a signed token.** A radio app keeps its address for months. A signed
//! token for that long would open again once its key fell off the revoked list (two days); the
//! address is looked up at every connection instead, so revoking, pausing or ending the key,
//! narrowing its shows, or a new address in its place, refuses the next connection at once.
//!
//! **An open stream** ends within a second of the key appearing on the revoked list (revoked or
//! paused; the list is read every two seconds), at the key's end, when its show's window closes,
//! and within [`CHECK_EVERY_MS`] of anything else that stops it (the address taken away or
//! replaced, the device signed out, the key narrowed): the stream re-reads the key that often,
//! as a player's renewal does, and that is also its device's sign of life.
//!
//! **Devices and listens.** The same key, app (its User-Agent) and network address are one
//! device ([`crate::apikey::ApiKey::listener_stream_device`]), so an app that reconnects keeps
//! its place; another app or another network is another device, against the key's device limit
//! (a machine key has none). A connection begins a listen as a redeem does. **A refused
//! connection counts nothing**: the show, the key's state and the mount are all checked before
//! the key's limits are touched, so an app or relay that tries every few seconds between shows
//! uses no device and no listen.
//!
//! **`HEAD`** answers as `GET` would begin (the same checks, `200` and the stream's type) and
//! counts nothing and opens nothing: players probe an address before they play it.
//!
//! Served by the station only: an edge answers 404 on `/members/` (its check of a token cannot
//! apply a device limit). A relay beside an edge pulls the keyed mount with a machine key's
//! address (`RELAY_KEYED_ADDRESS`, `deploy/images/edge/relay.sh`).

// The `Err` of these helpers is the response to send, built once per refused request.
#![allow(clippy::result_large_err)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde_json::json;
use uuid::Uuid;
use weavesignal_model::listener_keys::{self as rules, Key, Refusal};
use weavesignal_model::listener_keys_db::{self as db, Lookup, Verdict};

use crate::access_serve::{KEYED_MP3, KEYED_OPUS};
use crate::app::{AppState, problem};
use crate::hub::now_ms;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/members/{file}", get(stream).head(probe))
}

/// How often an open stream re-reads its key (and so tells the key its device is listening).
pub const CHECK_EVERY_MS: i64 = 15_000;

const WINDOW_1M: u64 = 60_000;
const WINDOW_10M: u64 = 600_000;

/// A refusal: always 403 (a stream address has no 404 or 409 a radio app would show better), a
/// `code` and a plain sentence.
fn refused(code: &str, sentence: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "error": sentence, "code": code })),
    )
        .into_response()
}

fn refusal(r: Refusal) -> Response {
    refused(r.code(), r.sentence())
}

fn server_error(e: sqlx::Error) -> Response {
    tracing::error!(error = %e, "keyed shows: database error (stream address)");
    problem(StatusCode::INTERNAL_SERVER_ERROR, "the database failed")
}

/// `<address>.opus` or `<address>.mp3`: the address and the keyed mount it plays.
fn parse(file: &str) -> Option<(&str, &'static str, &'static str)> {
    let (address, ext) = file.rsplit_once('.')?;
    if !crate::access::stream_address_is_wellformed(address) {
        return None;
    }
    match ext {
        "opus" => Some((address, KEYED_OPUS, "audio/ogg")),
        "mp3" => Some((address, KEYED_MP3, "audio/mpeg")),
        _ => None,
    }
}

/// What a connection was judged: the key and the show it may hear now.
struct Judged {
    key: Key,
    show: Uuid,
    mount: &'static str,
    content_type: &'static str,
    addr: Option<std::net::IpAddr>,
}

/// Every check that touches nothing: the address, the per-address limits, the key's state and
/// window, and the keyed show on now. Shared by `GET` and `HEAD`.
async fn judge(
    state: &AppState,
    file: &str,
    headers: &HeaderMap,
    conn: Option<SocketAddr>,
) -> Result<Judged, Response> {
    let (Some(pool), Some(api_key)) = (state.db.as_ref(), state.staff.api.key()) else {
        return Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "Keys are not set up at this station.",
        ));
    };
    let rt = &state.staff.api.access;
    let now = now_ms();
    let addr = state.staff.api.peer(headers, conn);
    let key_of_addr = addr.map(|a| a.to_string());
    if let Some(a) = &key_of_addr {
        if rt.config.redeem_per_minute > 0
            && rt
                .redeems
                .hit(a, now, WINDOW_1M, rt.config.redeem_per_minute)
                .is_err()
        {
            return Err(refused(
                "too_many_tries",
                "Too many tries just now. Wait a little and try again.",
            ));
        }
        if rt.config.failures_per_ten_minutes > 0
            && rt
                .failures
                .peek(a, now, WINDOW_10M, rt.config.failures_per_ten_minutes)
                .is_err()
        {
            return Err(refused(
                "too_many_tries",
                "Too many wrong addresses from here. Wait a few minutes and try again.",
            ));
        }
    }
    let wrong = || {
        if let Some(a) = &key_of_addr {
            rt.failures.add(a, now, WINDOW_10M);
        }
        refusal(Refusal::NotRecognised)
    };
    let Some((address, mount, content_type)) = parse(file) else {
        return Err(wrong());
    };
    if mount == KEYED_MP3 && !state.join.mp3.iter().any(|m| m.enabled) {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "This station has no MP3 stream: use the .opus address.",
        ));
    }
    let key = match db::find_by_address(
        pool,
        state.station.id,
        &api_key.listener_stream_hash(address),
    )
    .await
    {
        Ok(Some(k)) => k,
        Ok(None) => return Err(wrong()),
        Err(e) => return Err(server_error(e)),
    };
    let view = rules::View {
        state: key.state,
        valid_from_ms: key.valid_from_ms,
        valid_until_ms: key.valid_until_ms,
        all_shows: key.all_shows,
        shows: &key.shows,
    };
    rules::judge(&view, now as i64, None).map_err(refusal)?;
    rt.live.refresh(pool, state.station.id).await;
    let guard_ms = (2 * rt.config.clock_skew_s as i64 + 1) * 1000;
    let now = now as i64;
    if rt.live.serving_guarded(now, guard_ms).len() > 1 {
        return Err(refused(
            "changing_show",
            "One keyed show is ending and another starting. Try again in a minute.",
        ));
    }
    let Some(show) = rt.live.serving(now).first().copied() else {
        return Err(refused(
            "not_on_now",
            "Nothing this address plays is on now. It plays the station's keyed shows while they are on.",
        ));
    };
    rules::judge(&view, now, Some(show)).map_err(refusal)?;
    Ok(Judged {
        key,
        show,
        mount,
        content_type,
        addr,
    })
}

fn user_agent(headers: &HeaderMap) -> &str {
    headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

fn stream_headers(res: &mut Response, content_type: &str) {
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(content_type).unwrap_or(HeaderValue::from_static("audio/ogg")),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}

#[utoipa::path(
    head,
    path = "/members/{file}",
    operation_id = "keyed_address_probe",
    tag = "listen",
    summary = "Probe a personal stream address",
    description = "No bearer: the address is the credential. Answers as `GET` would begin (200 with the stream's type, or the same 403) and counts nothing: no device, no listen.",
    params(("file" = String, Path, description = "`<address>.opus` or `<address>.mp3`")),
    responses(
        (status = 200, description = "`GET` would play now."),
        (status = 403, description = "Not now, or not at all (`code` says why)."),
        (status = 404, response = crate::openapi::NotFound),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(()),
)]
async fn probe(
    State(state): State<Arc<AppState>>,
    Path(file): Path<String>,
    conn: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
) -> Response {
    match judge(
        &state,
        &file,
        &headers,
        conn.map(|Extension(ConnectInfo(a))| a),
    )
    .await
    {
        Ok(j) => {
            let mut res = StatusCode::OK.into_response();
            stream_headers(&mut res, j.content_type);
            res
        }
        Err(r) => r,
    }
}

#[utoipa::path(
    get,
    path = "/members/{file}",
    operation_id = "keyed_address_stream",
    tag = "listen",
    summary = "A key's personal stream address",
    description = "No bearer: the address is the credential (staff make it: `POST /api/v1/listener-keys/{id}/address`). `file` is `<address>.opus`, or `<address>.mp3` when the station has its MP3 stream on. Plays the keyed show on now that the key opens, from the station's keyed stream, while the key works; it is a device of the key (the same app on the same network is the same device) and its connection begins a listen, as entering the key does. Refused (403 with a `code`) when nothing the key opens is on now (`not_on_now`), while one keyed show hands over to another (`changing_show`), for a key paused, revoked, ended or not yet started, at a limit of the key (`too_many_devices`, `people_limit`, `listens_used_up`), or for an address that is not one (`not_recognised`, counted as a wrong key). A refused connection uses no device and no listen. An open stream ends within seconds when the key is revoked or paused, at the key's end and the show's, and within 15 s when the address is taken away or replaced, its device signed out or the key narrowed. Wrong addresses are limited per address as keys are (429-like refusals carry `too_many_tries`).",
    params(("file" = String, Path, description = "`<address>.opus` or `<address>.mp3`")),
    responses(
        (status = 200, description = "The stream, until it is ended.", content_type = "audio/ogg"),
        (status = 403, description = "Not now, or not at all (`code` says why)."),
        (status = 404, response = crate::openapi::NotFound),
        (status = 503, response = crate::openapi::Unavailable),
    ),
    security(()),
)]
async fn stream(
    State(state): State<Arc<AppState>>,
    Path(file): Path<String>,
    conn: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
) -> Response {
    let j = match judge(
        &state,
        &file,
        &headers,
        conn.map(|Extension(ConnectInfo(a))| a),
    )
    .await
    {
        Ok(j) => j,
        Err(r) => return r,
    };
    let pool = state.db.as_ref().expect("checked by judge").clone();
    let api_key = state.staff.api.key().expect("checked by judge");
    let rt = &state.staff.api.access;
    let Some(listeners) = rt.listeners_addr.get().copied() else {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "The listener process is not set up here.",
        );
    };
    // The mount before the key's limits: a stream that cannot start uses nothing.
    let (up, _, first) = match crate::access_serve::open_mount(listeners, j.mount).await {
        Ok(x) => x,
        Err(e) => {
            tracing::warn!(error = %e, mount = j.mount, "keyed shows: the keyed mount did not answer (stream address)");
            return problem(
                StatusCode::SERVICE_UNAVAILABLE,
                "The keyed stream is not up.",
            );
        }
    };
    let label = format!(
        "{} (stream address)",
        crate::access_listen::device_label(user_agent(&headers))
    );
    let addr_hash = api_key.listener_addr_hash(
        j.addr
            .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)),
    );
    let device = api_key.listener_stream_device(j.key.id, &addr_hash, user_agent(&headers));
    let timing = crate::access_listen::timing(&state);
    let station = state.station.id;
    let listen = |renew: bool, at: i64| db::Listen {
        station,
        by: Lookup::Id(j.key.id),
        device: Some(device),
        device_label: if renew { "" } else { &label },
        show: Some(j.show),
        addr_hash,
        now_ms: at,
        renew,
        timing,
        fixed_device: true,
    };
    match db::begin_listen(&pool, &listen(false, now_ms() as i64)).await {
        Err(e) => return server_error(e),
        Ok(Verdict::Refused { refusal: r, .. }) => return refusal(r),
        Ok(Verdict::Granted(g)) => {
            if g.first_use {
                state.staff.api.events.publish(
                    crate::events::KEY_FIRST_USED,
                    crate::access_keys::first_used_data(&g.key),
                );
            }
        }
    }
    let address_hash = parse(&file)
        .map(|(a, ..)| api_key.listener_stream_hash(a))
        .expect("parsed by judge");
    let live = rt.live.clone();
    let key_id = j.key.id;
    let key_text_id = key_id.to_string();
    let until = j.key.valid_until_ms;
    let show = j.show;
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(32);
    tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut up = up;
        if !first.is_empty() && tx.send(Ok(Bytes::from(first))).await.is_err() {
            return;
        }
        let mut buf = vec![0u8; 16 * 1024];
        let mut checked = now_ms() as i64;
        let why = loop {
            let now = now_ms() as i64;
            if live.is_revoked(&key_text_id) {
                break "the key was revoked or paused";
            }
            if until.is_some_and(|u| now >= u) {
                break "the key ended";
            }
            if !live.serving(now).contains(&show) {
                break "the show's window closed";
            }
            if now - checked >= CHECK_EVERY_MS {
                checked = now;
                match db::find_by_address(&pool, station, &address_hash).await {
                    Ok(Some(k)) if k.id == key_id => {}
                    Ok(_) => break "the address was taken away or replaced",
                    Err(e) => {
                        tracing::warn!(error = %e, "keyed shows: cannot re-read a stream address's key")
                    }
                }
                let l = db::Listen {
                    station,
                    by: Lookup::Id(key_id),
                    device: Some(device),
                    device_label: "",
                    show: Some(show),
                    addr_hash,
                    now_ms: now,
                    renew: true,
                    timing,
                    fixed_device: true,
                };
                match db::begin_listen(&pool, &l).await {
                    Ok(Verdict::Granted(_)) => {}
                    Ok(Verdict::Refused { .. }) => break "the key no longer opens the show",
                    Err(e) => {
                        tracing::warn!(error = %e, "keyed shows: cannot renew a stream address's device")
                    }
                }
            }
            match tokio::time::timeout(Duration::from_secs(1), up.read(&mut buf)).await {
                Err(_) => continue,
                Ok(Ok(0)) | Ok(Err(_)) => break "the keyed mount ended",
                Ok(Ok(n)) => {
                    if tx
                        .send(Ok(Bytes::copy_from_slice(&buf[..n])))
                        .await
                        .is_err()
                    {
                        break "the listener left";
                    }
                }
            }
        };
        tracing::debug!(why, key = %key_id, "keyed shows: a stream address's stream ended");
    });
    let mut res = Response::new(Body::from_stream(
        tokio_stream::wrappers::ReceiverStream::new(rx),
    ));
    stream_headers(&mut res, j.content_type);
    res
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(stream, probe))]
pub(crate) struct Api;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_file_is_the_address_and_the_keyed_mount_it_plays() {
        let a = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse(&format!("{a}.opus")),
            Some((a, KEYED_OPUS, "audio/ogg"))
        );
        assert_eq!(
            parse(&format!("{a}.mp3")),
            Some((a, KEYED_MP3, "audio/mpeg"))
        );
        // Anything else is not one, before any lookup: another extension, another length,
        // capitals, a key's text, a token.
        for bad in [
            format!("{a}.ogg"),
            a.to_string(),
            format!("{}.opus", &a[1..]),
            format!("{}.opus", a.to_uppercase()),
            "KETM-7QMP-2D4X.opus".to_owned(),
            "ks1.abc.def.opus".to_owned(),
            format!("../{a}.opus"),
        ] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn a_fresh_address_is_well_formed_and_never_the_same() {
        let a = crate::access::generate_stream_address();
        let b = crate::access::generate_stream_address();
        assert!(crate::access::stream_address_is_wellformed(&a), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn every_refusal_is_a_403_that_says_why() {
        for r in [
            Refusal::NotRecognised,
            Refusal::Paused,
            Refusal::Revoked,
            Refusal::TooManyDevices,
            Refusal::ListensUsedUp,
            Refusal::Ended { until_ms: 0 },
        ] {
            let res = refusal(r);
            assert_eq!(res.status(), StatusCode::FORBIDDEN, "{r:?}");
            assert_eq!(
                res.headers()
                    .get(header::CACHE_CONTROL)
                    .map(|v| v.as_bytes()),
                Some(&b"no-store"[..])
            );
        }
    }
}
