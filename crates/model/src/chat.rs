// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! What the control plane reads of the chat's tables. The chat is its own service, and the
//! tables are its own (migration 0006); the control plane shares the database and only reads.
//!
//! **The moderation queue for the studio's desk** (ADR-0274: the desk's chat panel says when a
//! moderator is needed). The counts use the chat's own queries: held messages as
//! `held_messages` lists them (a held picture or document has its own queue), and open items as
//! `open_items` groups them (one per reported message, every notice and review on its own).
//!
//! **A chat ban for the screener (1.4, ADR-0304).** A listener signed in to the chat on the
//! player page sends their chat session with a call; [`ban_for_session`] finds the account the
//! session belongs to and the ban on it, if one is in force, so the screener sees BANNED BEFORE.
//! It reads, never writes, and returns only the ban's day and reason: no account id, no name.

use sha2::{Digest, Sha256};

use crate::StationId;

/// What waits for a moderator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModerationCounts {
    /// Messages held until a moderator releases them.
    pub held: u32,
    /// Open reports, notices and reviews, with the reports of one message counted once.
    pub reports: u32,
}

/// Count what waits for a moderator.
pub async fn moderation_counts(
    pool: &sqlx::PgPool,
    station: StationId,
) -> Result<ModerationCounts, sqlx::Error> {
    let (held, reports): (i64, i64) = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM chat_message WHERE station_id = $1 AND state = 'held'
                                          AND attachment IS NULL),
           (SELECT count(*) FROM chat_report r
             WHERE r.station_id = $1 AND r.status IN ('open', 'escalated')
               AND (r.kind <> 'report' OR r.id = (SELECT o.id FROM chat_report o
                 WHERE o.station_id = r.station_id AND o.kind = 'report'
                   AND o.status IN ('open', 'escalated')
                   AND o.message_id IS NOT DISTINCT FROM r.message_id
                   AND o.account_id IS NOT DISTINCT FROM r.account_id
                 ORDER BY o.created_at LIMIT 1)))",
    )
    .bind(station.as_uuid())
    .fetch_one(pool)
    .await?;
    Ok(ModerationCounts {
        held: held.clamp(0, i64::from(u32::MAX)) as u32,
        reports: reports.clamp(0, i64::from(u32::MAX)) as u32,
    })
}

// ---- a chat ban for the screener (1.4, ADR-0304) ----

/// A chat session token's hash, as `chat_session.token_hash` keeps it: SHA-256 of the token
/// (long and random, so no key is needed). The chat's own `store::hash` is this function.
pub fn session_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Whether `token` has the shape of a chat session token (`rsc_` and 64 hex digits, as the
/// chat's sign-in makes them). Anything else is never looked up.
pub fn is_session_token(token: &str) -> bool {
    token
        .strip_prefix("rsc_")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A ban in force on a chat account, as the screener reads it: when and why, nothing more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatBan {
    /// When the ban was made, in milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// The chat's reason code (`abuse`, `spam`, ...), as `chat_restriction.reason` keeps it.
    pub reason: String,
}

impl ChatBan {
    /// The day it was made, in UTC (`2026-11-20`), as the phone line's bans give theirs.
    pub fn date(&self) -> String {
        jiff::Timestamp::from_millisecond(self.at_ms)
            .map(|t| t.strftime("%Y-%m-%d").to_string())
            .unwrap_or_default()
    }

    /// The reason in the words a moderator reads.
    pub fn reason_words(&self) -> &'static str {
        reason_words(&self.reason)
    }
}

/// A chat reason code in the words a moderator reads (the chat's `legal::Reason::words`; a test
/// in the chat crate keeps the two the same). An unknown code reads as "Something else".
pub fn reason_words(code: &str) -> &'static str {
    match code {
        "abuse" => "Abuse or harassment",
        "spam" => "Spam or a scam",
        "off_topic" => "Off topic or repeated",
        "illegal" => "Illegal content",
        "intimate_image" => "An intimate image shared without consent",
        "threat_to_life" => "A threat to someone's life or safety",
        "child_safety" => "Sexual content involving a child",
        "suspected_csam" => "Suspected child sexual abuse material",
        _ => "Something else",
    }
}

/// The ban in force on the chat account a session belongs to: the session must be this
/// station's, unexpired, of an account not erased, and the account banned now (a ban, not a
/// time-out; lifting a ban deletes its row, so a lifted ban is never found). `None` for
/// everything else, a token of the wrong shape included, which is never looked up.
///
/// One query, banned or not, so the two cost the same. The token is hashed here and is never
/// kept, logged or returned.
pub async fn ban_for_session(
    pool: &sqlx::PgPool,
    station: StationId,
    token: &str,
) -> Result<Option<ChatBan>, sqlx::Error> {
    if !is_session_token(token) {
        return Ok(None);
    }
    let row: Option<(Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT (extract(epoch FROM r.at) * 1000)::bigint, r.reason
           FROM chat_session s
           JOIN chat_account a ON a.id = s.account_id AND a.station_id = s.station_id
           LEFT JOIN chat_restriction r ON r.station_id = s.station_id
                AND r.account_id = s.account_id AND r.kind = 'ban'
                AND (r.until IS NULL OR r.until > now())
          WHERE s.token_hash = $1 AND s.station_id = $2 AND s.expires_at > now()
            AND a.erased_at IS NULL",
    )
    .bind(session_hash(token))
    .bind(station.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some((Some(at_ms), Some(reason))) => Some(ChatBan { at_ms, reason }),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_session_shaped_token_is_looked_up() {
        let good = format!("rsc_{}", "0123456789abcdef".repeat(4));
        assert!(is_session_token(&good));
        assert!(!is_session_token(""));
        assert!(!is_session_token("rsc_"));
        assert!(!is_session_token(&good[..good.len() - 1]));
        assert!(!is_session_token(&format!("{good}0")));
        assert!(!is_session_token(&good.replace("rsc_", "rss_")));
        assert!(!is_session_token(&format!("rsc_{}", "g".repeat(64))));
    }

    #[test]
    fn a_ban_reads_as_its_day_in_utc_and_its_reason_in_words() {
        // 2026-11-20 23:30 UTC.
        let b = ChatBan {
            at_ms: 1_795_217_400_000,
            reason: "off_topic".into(),
        };
        assert_eq!(b.date(), "2026-11-20");
        assert_eq!(b.reason_words(), "Off topic or repeated");
        assert_eq!(reason_words("no-such-code"), "Something else");
    }
}
