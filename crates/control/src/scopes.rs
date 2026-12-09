// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The scopes an API token can hold, and which route each opens (ADR-0195).
//!
//! A token passes a route only if the route is in [`TABLE`] and the token holds the scope the
//! table names. A route that is not in the table is **not reachable with a token**, whatever
//! helper its handler calls; so a new route is closed to tokens until someone decides. Never in
//! the table, on purpose ([`NEVER`]): staff accounts and sessions, retention, holds and
//! erasure, people, station settings (`/api/v1/playout/settings`), the room's tokens (they
//! mint presenters), invitations, API tokens and webhooks. A token is never an admin.
//!
//! The scope covers one resource and one kind of use. `:write` does not imply `:read`.

use axum::http::Method;

/// Every scope, with what it lets an integration do.
pub const SCOPES: &[(&str, &str)] = &[
    (
        "studio:read",
        "Read the studio's view: sources, callers (with the names and topics they gave), chat modes, notices; and follow it live.",
    ),
    (
        "desk:control",
        "Work the desk: on air, mute, cue, talk, and dump the profanity delay.",
    ),
    (
        "screener:control",
        "Work the screener: screen, send, decline and drop callers; end a pass.",
    ),
    (
        "chat:moderate",
        "Change the chat's modes (slow mode, hold new, links). The chat's own moderation routes are not reachable with a token.",
    ),
    (
        "carts:read",
        "Read the cart wall's banks and carts, and the playlists.",
    ),
    (
        "carts:fire",
        "Fire, stop and cue carts; stop the last; fade all; Next, Stop and Cue of the playlist on the desk.",
    ),
    (
        "carts:write",
        "Make and rename banks; load, change and empty cart slots; load the default pack; make, change and delete the station's playlists (a show's are a person's).",
    ),
    (
        "schedule:read",
        "Read the clocks, the week, the log of what is to play, the episodes airing in a range, and the rehearsal studio's bookings.",
    ),
    (
        "schedule:write",
        "Change clocks, the week and the log; generate a day.",
    ),
    (
        "playout:read",
        "Read playout's status and zone, the logger, the track library, its space and Play between shows.",
    ),
    (
        "library:write",
        "Add tracks to the library, change their words, category and switch, and delete them.",
    ),
    ("reports:read", "Read the play and audience reports."),
    (
        "shows:read",
        "Read shows, series, episodes and corrections; read a calendar file into proposed shows.",
    ),
    (
        "shows:write",
        "Change shows, series and episodes; put an episode on air; correct one; publish its files; draw cards; make shows from a calendar file.",
    ),
    (
        "video:read",
        "Read the video slate's still and the cameras' thumbnails.",
    ),
    ("video:write", "Change or remove the video slate's still."),
    (
        "keys:manage",
        "Make, read, change, extend, pause, resume, revoke and replace listener keys; read their text, devices and log; issue and export key families; read the leak report and a show's access rule. Not erasing a key and not changing which shows are keyed: those are a person's.",
    ),
    (
        "sources:read",
        "Read the hosts' own studios connected or due (ADR-0280): their state, way in, format and level; and the rota of the coming hours, who is down for each show and whether they are ready. Never a key.",
    ),
];

/// Whether `name` is a scope.
pub fn is_scope(name: &str) -> bool {
    SCOPES.iter().any(|(n, _)| *n == name)
}

/// (method, route as registered, scope).
pub const TABLE: &[(&str, &str, &str)] = &[
    ("GET", "/api/v1/studio", "studio:read"),
    ("GET", "/api/v1/studio/events", "studio:read"),
    ("POST", "/api/v1/desk/commands", "desk:control"),
    ("POST", "/api/v1/screener/commands", "screener:control"),
    ("POST", "/api/v1/passes/end", "screener:control"),
    ("POST", "/api/v1/chat/modes", "chat:moderate"),
    ("GET", "/api/v1/carts", "carts:read"),
    ("POST", "/api/v1/carts/commands", "carts:fire"),
    ("GET", "/api/v1/carts/pack", "carts:read"),
    ("POST", "/api/v1/carts/pack", "carts:write"),
    ("PUT", "/api/v1/carts/banks/{number}", "carts:write"),
    (
        "PUT",
        "/api/v1/carts/banks/{bank}/slots/{slot}",
        "carts:write",
    ),
    (
        "PATCH",
        "/api/v1/carts/banks/{bank}/slots/{slot}",
        "carts:write",
    ),
    (
        "DELETE",
        "/api/v1/carts/banks/{bank}/slots/{slot}",
        "carts:write",
    ),
    // The DJ's playlists (1.4): reading any; changing the station's only (the handlers refuse a
    // token a show's list, as a show's own banks are a person's).
    ("GET", "/api/v1/playlists", "carts:read"),
    ("POST", "/api/v1/playlists", "carts:write"),
    ("PUT", "/api/v1/playlists/{id}", "carts:write"),
    ("DELETE", "/api/v1/playlists/{id}", "carts:write"),
    ("PUT", "/api/v1/playlists/run", "carts:write"),
    ("GET", "/api/v1/video/still", "video:read"),
    ("GET", "/api/v1/video/still/image", "video:read"),
    ("GET", "/api/v1/video/thumbs", "video:read"),
    ("PUT", "/api/v1/video/still", "video:write"),
    ("DELETE", "/api/v1/video/still", "video:write"),
    ("GET", "/api/v1/shows/{show}/still", "video:read"),
    ("GET", "/api/v1/shows/{show}/still/image", "video:read"),
    ("PUT", "/api/v1/shows/{show}/still", "video:write"),
    ("DELETE", "/api/v1/shows/{show}/still", "video:write"),
    ("GET", "/api/v1/playout", "playout:read"),
    ("GET", "/api/v1/playout/zone", "playout:read"),
    ("GET", "/api/v1/logger", "playout:read"),
    ("GET", "/api/v1/library/tracks", "playout:read"),
    ("PUT", "/api/v1/library/tracks", "library:write"),
    ("DELETE", "/api/v1/library/tracks/{id}", "library:write"),
    // The Library tab (1.5): changing a track is the library's; listening is a person's
    // (`NEVER`); Play between shows is read with the library and changed by an admin only.
    ("PATCH", "/api/v1/library/tracks/{id}", "library:write"),
    ("GET", "/api/v1/library/space", "playout:read"),
    ("GET", "/api/v1/library/between-shows", "playout:read"),
    // The rehearsal studio's bookings (1.3.0): reading them is the schedule's; booking is a
    // person's (`NEVER` and `NEVER_METHOD`).
    ("GET", "/api/v1/rehearsal/bookings", "schedule:read"),
    ("GET", "/api/v1/schedule/clocks", "schedule:read"),
    ("PUT", "/api/v1/schedule/clocks/{id}", "schedule:write"),
    ("DELETE", "/api/v1/schedule/clocks/{id}", "schedule:write"),
    ("GET", "/api/v1/schedule/week", "schedule:read"),
    ("PUT", "/api/v1/schedule/week", "schedule:write"),
    ("POST", "/api/v1/schedule/generate", "schedule:write"),
    ("GET", "/api/v1/schedule/log", "schedule:read"),
    ("PUT", "/api/v1/schedule/log/{id}", "schedule:write"),
    ("DELETE", "/api/v1/schedule/log/{id}", "schedule:write"),
    ("GET", "/api/v1/schedule/episodes", "schedule:read"),
    ("GET", "/api/v1/reports/plays", "reports:read"),
    ("GET", "/api/v1/reports/audience", "reports:read"),
    ("GET", "/api/v1/shows", "shows:read"),
    ("GET", "/api/v1/shows/{show}", "shows:read"),
    ("PUT", "/api/v1/shows/{show}", "shows:write"),
    ("POST", "/api/v1/shows/{show}/cards", "shows:write"),
    ("GET", "/api/v1/shows/{show}/series/{series}", "shows:read"),
    ("PUT", "/api/v1/shows/{show}/series/{series}", "shows:write"),
    (
        "POST",
        "/api/v1/shows/{show}/series/{series}/cards",
        "shows:write",
    ),
    (
        "POST",
        "/api/v1/shows/{show}/series/{series}/episodes",
        "shows:write",
    ),
    (
        "PATCH",
        "/api/v1/shows/{show}/series/{series}/episodes/{episode}",
        "shows:write",
    ),
    (
        "POST",
        "/api/v1/shows/{show}/series/{series}/episodes/{episode}/cards",
        "shows:write",
    ),
    (
        "POST",
        "/api/v1/shows/{show}/series/{series}/episodes/{episode}/air",
        "shows:write",
    ),
    (
        "PUT",
        "/api/v1/shows/{show}/series/{series}/episodes/{episode}/files",
        "shows:write",
    ),
    (
        "POST",
        "/api/v1/shows/{show}/series/{series}/episodes/{episode}/corrections",
        "shows:write",
    ),
    (
        "GET",
        "/api/v1/shows/{show}/series/{series}/episodes/{episode}/corrections",
        "shows:read",
    ),
    ("PUT", "/api/v1/shows/{show}/rule", "shows:write"),
    (
        "PUT",
        "/api/v1/shows/{show}/series/{series}/rule",
        "shows:write",
    ),
    ("POST", "/api/v1/schedule/rule/preview", "shows:read"),
    ("GET", "/api/v1/schedule/rule/now", "shows:read"),
    // Calendar files (ADR-0281): reading a file writes nothing; making its shows is making shows.
    ("POST", "/api/v1/schedule/import/preview", "shows:read"),
    ("POST", "/api/v1/schedule/import", "shows:write"),
    ("POST", "/api/v1/cards/preview", "shows:write"),
    ("POST", "/api/v1/cards/words", "shows:write"),
    // Keyed shows (1.3.2): the key manager's routes. Erasing a key and setting a show's rule are
    // `NEVER_METHOD`: a person's.
    ("GET", "/api/v1/listener-keys", "keys:manage"),
    ("POST", "/api/v1/listener-keys", "keys:manage"),
    ("POST", "/api/v1/listener-keys/find", "keys:manage"),
    ("GET", "/api/v1/listener-keys/leaks", "keys:manage"),
    ("GET", "/api/v1/listener-keys/signing", "keys:manage"),
    ("GET", "/api/v1/listener-keys/families", "keys:manage"),
    ("POST", "/api/v1/listener-keys/families", "keys:manage"),
    ("GET", "/api/v1/listener-keys/families/{id}", "keys:manage"),
    (
        "GET",
        "/api/v1/listener-keys/families/{id}/export",
        "keys:manage",
    ),
    ("GET", "/api/v1/listener-keys/{id}", "keys:manage"),
    ("PATCH", "/api/v1/listener-keys/{id}", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/extend", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/pause", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/resume", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/revoke", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/replace", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/text", "keys:manage"),
    ("POST", "/api/v1/listener-keys/{id}/address", "keys:manage"),
    (
        "DELETE",
        "/api/v1/listener-keys/{id}/address",
        "keys:manage",
    ),
    (
        "POST",
        "/api/v1/listener-keys/{id}/address/show",
        "keys:manage",
    ),
    ("GET", "/api/v1/listener-keys/{id}/log", "keys:manage"),
    ("GET", "/api/v1/listener-keys/{id}/devices", "keys:manage"),
    (
        "DELETE",
        "/api/v1/listener-keys/{id}/devices/{device}",
        "keys:manage",
    ),
    ("GET", "/api/v1/shows/{show}/access", "keys:manage"),
    ("GET", "/api/v1/sources", "sources:read"),
    ("GET", "/api/v1/rota", "sources:read"),
];

/// Routes a token never reaches, named so that a new route has to be placed in one list or
/// the other (a test reads the route registrations and checks every route is in a list).
pub const NEVER: &[&str] = &[
    "/health",
    "/api/v1/openapi.json",
    // Files every listener reaches without a bearer.
    "/feeds/{file}",
    "/media/episodes/{file}",
    "/hls/{path}",
    "/api/v1/station",
    "/api/v1/room/tokens",
    "/api/v1/invites",
    // A show's step (ADR-0271) closes call-in and releases waiting callers: a staff session's,
    // never a token's.
    "/api/v1/shows/{show}/step",
    // A show's own cart banks (1.0.2) are changed by those who may change its step, as a person;
    // an integration fills the station's banks (`carts:write`).
    "/api/v1/shows/{show}/carts/banks/{number}",
    "/api/v1/shows/{show}/carts/banks/{bank}/slots/{slot}",
    "/api/v1/player",
    "/api/v1/call-in",
    "/api/v1/call-in/challenge",
    "/api/v1/pass",
    "/api/v1/pass/token",
    "/api/v1/pass/events",
    "/api/v1/pass/leave",
    "/api/v1/playout/settings",
    // Listening to a library track (1.5) is staff's, at the studio.
    "/api/v1/library/tracks/{id}/audio",
    "/api/v1/library/tracks/{id}/listen",
    // Publishing an episode (1.5) is a person's: the show's presenter, a producer or an admin.
    "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast",
    "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/opus",
    "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/listen",
    "/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast/audio",
    // Ending a show and handing the air to automation are a person's at the studio (ADR-0272),
    // not an integration's: a token can take people off air one at a time (`desk:control`).
    "/api/v1/show/end",
    "/api/v1/playout/mode",
    // Restarting playout cuts the programme for a few seconds: a person's key at the studio.
    "/api/v1/playout/restart",
    // The outgoing Icecast source (ADR-0226) shows the remote server's address and starts a
    // stream to it: a staff session's, never a token's.
    "/api/v1/icecast-out",
    "/api/v1/people",
    "/api/v1/people/{id}/erase",
    "/api/v1/now-playing",
    "/api/v1/now-playing/events",
    "/api/v1/sessions",
    "/api/v1/sessions/code",
    "/api/v1/sessions/code/finish",
    "/api/v1/sessions/me",
    "/api/v1/sessions/me/email",
    "/api/v1/sessions/me/mode",
    "/api/v1/sessions/me/password",
    "/api/v1/staff",
    "/api/v1/staff/directory",
    "/api/v1/staff/{id}",
    "/api/v1/staff/{id}/password",
    "/api/v1/staff/{id}/email",
    // The setup page and the station's look (ADR-0237): an admin's, never a token's; reading
    // the look is open to everyone.
    "/api/v1/front",
    "/api/v1/setup",
    "/api/v1/setup/finish",
    "/api/v1/setup/stream-password",
    "/api/v1/setup/stun",
    "/api/v1/branding",
    "/api/v1/branding/accent",
    "/api/v1/branding/icon",
    "/api/v1/branding/banner",
    "/api/v1/retention",
    "/api/v1/retention/preview",
    "/api/v1/retention/sweep",
    "/api/v1/retention/holds",
    "/api/v1/retention/holds/{id}/release",
    "/api/v1/retention/holds/{id}/extend",
    // The telephone line (17f): bans and the takedown search act on callers' personal data.
    "/api/v1/phone",
    "/api/v1/phone/words",
    "/api/v1/phone/consent",
    "/api/v1/phone/consent/default/{file}",
    "/api/v1/phone/bans",
    "/api/v1/phone/bans/{ban_key}",
    "/api/v1/phone/takedown",
    "/api/v1/retention/recordings",
    "/api/v1/retention/recordings/{id}/end",
    "/api/v1/retention/consents/{id}/recordings",
    "/api/v1/retention/consents",
    "/api/v1/retention/consents/{id}/erase",
    "/api/v1/steering",
    "/api/v1/steering/edges",
    "/api/v1/tokens",
    "/api/v1/tokens/{id}",
    "/api/v1/webhooks",
    "/api/v1/webhooks/{id}",
    "/api/v1/webhooks/{id}/secret",
    "/api/v1/public/station",
    "/api/v1/public/schedule",
    "/api/v1/public/episodes",
    // Calendar files (ADR-0281): public, as the schedule is.
    "/api/v1/public/schedule.ics",
    "/api/v1/public/shows/{file}",
    // rtmp-out: RTMP out's destinations hold stream keys: an admin's, never a token's.
    "/api/v1/rtmp",
    "/api/v1/rtmp/destinations",
    "/api/v1/rtmp/destinations/{id}",
    "/api/v1/rtmp/destinations/{id}/enabled",
    // Hosts in their own studios (ADR-0280): making, renewing and ending a key, disconnecting a
    // source and the rules are a person's; the internal routes are the ingest's alone.
    "/api/v1/shows/{show}/keys",
    "/api/v1/shows/{show}/keys/{key}",
    "/api/v1/shows/{show}/keys/{key}/renew",
    "/api/v1/sources/{key}/disconnect",
    // The post's rule: a hold, Go on air now and Not yet are people's presses.
    "/api/v1/air/post/hold",
    "/api/v1/sources/{key}/go",
    "/api/v1/sources/{key}/not-yet",
    "/api/v1/sources/{key}/off-air",
    "/api/v1/settings/sources",
    "/api/v1/internal/sources/config",
    "/api/v1/internal/sources/admit",
    "/api/v1/internal/sources/report",
    "/api/v1/internal/sources/events",
    // The presenter kit (Phase 17g): VBAN's bindings and outputs are an admin's, and the clock's
    // figures a staff member's; none a token's.
    "/api/v1/kit",
    "/api/v1/kit/preset",
    "/api/v1/kit/clock",
    // The monitor link (ADR-0280): its own secret is the bearer, and a token never holds it.
    "/api/v1/monitor",
    "/api/v1/monitor/events",
    "/api/v1/monitor/token",
    "/api/v1/monitor/go",
    "/api/v1/monitor/not-yet",
    "/api/v1/monitor/cue",
    "/api/v1/monitor/handover",
    "/api/v1/monitor/end-show",
    "/api/v1/monitor/dump",
    // The rehearsal studio (1.3.0): who may open and drive it is decided by the show's step's
    // rule, as a person; a token never reaches it.
    "/api/v1/rehearsal",
    "/api/v1/rehearsal/events",
    "/api/v1/rehearsal/open",
    "/api/v1/rehearsal/commands",
    "/api/v1/rehearsal/end",
    "/api/v1/rehearsal/remove",
    "/api/v1/rehearsal/move",
    "/api/v1/rehearsal/bookings/{id}",
    // Keyed shows, the listener's side (1.3.2): the key's text or token is the credential, and a
    // token never holds either.
    "/api/v1/keyed/redeem",
    "/api/v1/keyed/renew",
    "/api/v1/keyed/devices",
    "/api/v1/keyed/devices/end",
    "/api/v1/keyed/lost",
    "/api/v1/public/keyed-shows",
    // And what a token in the path opens, and the revoked list edges read (no bearer).
    "/api/v1/keyed/revoked",
    "/hls/k/{show}/{token}/{*path}",
    "/hls/k/{show}/{token}/{path}",
    "/listen/k/{show}/{token}/{mount}",
    // A key's personal stream address (1.5): the address is the credential.
    "/members/{file}",
    // WHIP from a host's OBS (17d): the show key's secret is the bearer, and a token never holds
    // it.
    "/whip/{key}",
    "/whip/{key}/{session}",
];

/// A method on a route whose other methods a scope opens, which no scope opens: a token never
/// reaches it (the gate answers 403). `DELETE /api/v1/shows/{show}` (ADR-0279) is a person's:
/// the path is scoped for `GET` and `PUT`, and deleting a show takes an admin or a producer.
pub const NEVER_METHOD: &[(&str, &str)] = &[
    ("DELETE", "/api/v1/shows/{show}"),
    // Booking the rehearsal studio (1.3.0) is a person's, by the show's step's rule; reading the
    // bookings is `schedule:read`'s.
    ("POST", "/api/v1/rehearsal/bookings"),
    // Keyed shows (1.3.2): erasing a key (personal data, ADR-0122) is an admin's, and which
    // shows are keyed is a person's decision; a shop's token makes keys, it does not decide that.
    ("DELETE", "/api/v1/listener-keys/{id}"),
    ("PUT", "/api/v1/shows/{show}/access"),
    // Play between shows (1.5) changes the default clock and the plan: an admin's.
    ("PUT", "/api/v1/library/between-shows"),
];

/// The scope a route needs, for a method and the route as registered (`MatchedPath`).
pub fn scope_for(method: &Method, route: &str) -> Option<&'static str> {
    TABLE
        .iter()
        .find(|(m, r, _)| *m == method.as_str() && *r == route)
        .map(|(_, _, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `"/api/v1/..."` string a source file registers outside its tests and comments.
    fn registered(src: &str) -> Vec<String> {
        let live = src.split("#[cfg(test)]").next().unwrap_or(src);
        let mut out = Vec::new();
        for line in live.lines() {
            let t = line.trim_start();
            if t.starts_with("//") {
                continue;
            }
            let mut rest = t;
            while let Some(i) = rest.find("\"/") {
                let tail = &rest[i + 1..];
                let Some(end) = tail.find('"') else { break };
                let lit = &tail[..end];
                if lit.starts_with("/api/v1/") || lit == "/health" {
                    out.push(lit.to_owned());
                }
                rest = &tail[end + 1..];
            }
        }
        out
    }

    #[test]
    fn every_registered_route_is_either_scoped_or_never() {
        let sources = [
            ("app.rs", include_str!("app.rs")),
            ("playlists.rs", include_str!("playlists.rs")),
            ("onair_api.rs", include_str!("onair_api.rs")),
            ("library.rs", include_str!("library.rs")),
            ("podcast.rs", include_str!("podcast.rs")),
            ("shows.rs", include_str!("shows.rs")),
            ("rules.rs", include_str!("rules.rs")),
            ("calendar.rs", include_str!("calendar.rs")),
            ("steps.rs", include_str!("steps.rs")),
            ("video.rs", include_str!("video.rs")),
            ("retention.rs", include_str!("retention.rs")),
            ("staff.rs", include_str!("staff.rs")),
            ("steering.rs", include_str!("steering.rs")),
            ("tokens.rs", include_str!("tokens.rs")),
            ("sources.rs", include_str!("sources.rs")),
            ("monitor.rs", include_str!("monitor.rs")),
            ("webhooks.rs", include_str!("webhooks.rs")),
            ("open.rs", include_str!("open.rs")),
            ("rtmp.rs", include_str!("rtmp.rs")),
            ("rota.rs", include_str!("rota.rs")),
            ("whip_route.rs", include_str!("whip_route.rs")),
            ("phone/api.rs", include_str!("phone/api.rs")),
            ("rehearsal.rs", include_str!("rehearsal.rs")),
            ("access_keys.rs", include_str!("access_keys.rs")),
            ("access_listen.rs", include_str!("access_listen.rs")),
            ("access_serve.rs", include_str!("access_serve.rs")),
            (
                "rehearsal_bookings.rs",
                include_str!("rehearsal_bookings.rs"),
            ),
        ];
        let mut unplaced = Vec::new();
        let mut seen = 0;
        for (file, src) in sources {
            for lit in registered(src) {
                seen += 1;
                let scoped = TABLE.iter().any(|(_, r, _)| *r == lit);
                if !scoped && !NEVER.contains(&lit.as_str()) {
                    unplaced.push(format!("{file}: {lit}"));
                }
            }
        }
        assert!(seen > 80, "the scan found only {seen} routes");
        assert!(
            unplaced.is_empty(),
            "decide for each: a scope in TABLE, or NEVER\n{}",
            unplaced.join("\n")
        );
    }

    #[test]
    fn nothing_is_both_scoped_and_never() {
        for (_, r, _) in TABLE {
            assert!(!NEVER.contains(r), "{r} is in both lists");
        }
    }

    #[test]
    fn every_scope_in_the_table_is_defined_and_used() {
        for (_, r, s) in TABLE {
            assert!(is_scope(s), "{r} names the unknown scope {s}");
        }
        for (s, _) in SCOPES {
            assert!(
                TABLE.iter().any(|(_, _, t)| t == s),
                "scope {s} opens nothing"
            );
        }
        // No scope is named like an admin power.
        assert!(SCOPES.iter().all(|(n, _)| !n.contains("admin")));
    }

    #[test]
    fn a_route_is_found_by_method_and_pattern_only() {
        assert_eq!(
            scope_for(&Method::POST, "/api/v1/carts/commands"),
            Some("carts:fire")
        );
        assert_eq!(scope_for(&Method::GET, "/api/v1/carts/commands"), None);
        assert_eq!(scope_for(&Method::GET, "/api/v1/staff"), None);
        assert_eq!(scope_for(&Method::GET, "/api/v1/tokens"), None);
        assert_eq!(scope_for(&Method::PUT, "/api/v1/playout/settings"), None);
        // Deleting a show (ADR-0279) is a person's: the path is scoped for GET and PUT, and no
        // scope opens the DELETE.
        assert_eq!(
            scope_for(&Method::PUT, "/api/v1/shows/{show}"),
            Some("shows:write")
        );
        assert_eq!(scope_for(&Method::DELETE, "/api/v1/shows/{show}"), None);
    }
}
