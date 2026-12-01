// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! A caller's chat ban found by their chat session (1.4, ADR-0304) against a real PostgreSQL:
//! only a ban in force on a live session of this station's chat, of an account not erased, is
//! found; a time-out, a lifted or ended ban, an expired session, an erased account, another
//! station's session and a token of the wrong shape all find nothing. Ignored unless asked for
//! (`just test-db`).

use uuid::Uuid;
use weavesignal_model::chat::{ban_for_session, session_hash};
use weavesignal_model::{Station, StationId, ensure_station};

async fn pool() -> sqlx::PgPool {
    let url =
        std::env::var("WEAVESIGNAL_TEST_DATABASE_URL").expect("WEAVESIGNAL_TEST_DATABASE_URL");
    sqlx::PgPool::connect(&url).await.expect("connect")
}

async fn station(pool: &sqlx::PgPool) -> StationId {
    ensure_station(
        pool,
        &Station::new(StationId::new_random(), "Kettle FM").unwrap(),
    )
    .await
    .unwrap()
    .id
}

fn token() -> String {
    format!("rsc_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// A chat account with a live session: the account's id and the session's token.
async fn chatter(pool: &sqlx::PgPool, st: StationId, name: &str) -> (Uuid, String) {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO chat_account (id, station_id, kind, name) VALUES ($1, $2, 'email', $3)",
    )
    .bind(id)
    .bind(st.as_uuid())
    .bind(name)
    .execute(pool)
    .await
    .unwrap();
    let t = token();
    sqlx::query(
        "INSERT INTO chat_session (token_hash, station_id, account_id, expires_at)
         VALUES ($1, $2, $3, now() + interval '30 days')",
    )
    .bind(session_hash(&t))
    .bind(st.as_uuid())
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    (id, t)
}

/// A restriction made on 2026-11-20 at 23:30 UTC for abuse; `until_s` is its end in seconds
/// from now (negative: already past), or none.
async fn restrict(
    pool: &sqlx::PgPool,
    st: StationId,
    account: Uuid,
    kind: &str,
    until_s: Option<f64>,
) {
    sqlx::query(
        "INSERT INTO chat_restriction (station_id, account_id, kind, until, reason, at)
         VALUES ($1, $2, $3,
                 CASE WHEN $4::double precision IS NULL THEN NULL
                      ELSE now() + make_interval(secs => $4::double precision) END,
                 'abuse', '2026-11-20 23:30:00+00')",
    )
    .bind(st.as_uuid())
    .bind(account)
    .bind(kind)
    .bind(until_s)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn only_a_ban_in_force_on_a_live_session_is_found() {
    let pool = pool().await;
    let st = station(&pool).await;
    let other = station(&pool).await;

    // Banned: found, with the day it was made and the reason's code.
    let (banned, banned_t) = chatter(&pool, st, "Tavish").await;
    restrict(&pool, st, banned, "ban", None).await;
    let b = ban_for_session(&pool, st, &banned_t)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b.date(), "2026-11-20");
    assert_eq!(b.reason, "abuse");
    assert_eq!(b.reason_words(), "Abuse or harassment");

    // Signed in and never banned: nothing.
    let (_, clean_t) = chatter(&pool, st, "Niall").await;
    assert_eq!(ban_for_session(&pool, st, &clean_t).await.unwrap(), None);

    // Timed out, not banned: nothing.
    let (timed, timed_t) = chatter(&pool, st, "Jessie").await;
    restrict(&pool, st, timed, "timeout", Some(3600.0)).await;
    assert_eq!(ban_for_session(&pool, st, &timed_t).await.unwrap(), None);

    // A ban with an end that has passed: nothing.
    let (ended, ended_t) = chatter(&pool, st, "Iona").await;
    restrict(&pool, st, ended, "ban", Some(-3600.0)).await;
    assert_eq!(ban_for_session(&pool, st, &ended_t).await.unwrap(), None);

    // A lifted ban (the chat deletes the row): nothing.
    sqlx::query("DELETE FROM chat_restriction WHERE station_id = $1 AND account_id = $2")
        .bind(st.as_uuid())
        .bind(banned)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(ban_for_session(&pool, st, &banned_t).await.unwrap(), None);
    restrict(&pool, st, banned, "ban", None).await;
    assert!(
        ban_for_session(&pool, st, &banned_t)
            .await
            .unwrap()
            .is_some()
    );

    // The same session asked for by another station: nothing.
    assert_eq!(
        ban_for_session(&pool, other, &banned_t).await.unwrap(),
        None
    );

    // An unknown token, and tokens of the wrong shape: nothing, and no error.
    assert_eq!(ban_for_session(&pool, st, &token()).await.unwrap(), None);
    for bad in ["", "rsc_", "rss_0123", "' OR 1=1 --"] {
        assert_eq!(ban_for_session(&pool, st, bad).await.unwrap(), None);
    }

    // An expired session: nothing.
    sqlx::query(
        "UPDATE chat_session SET expires_at = now() - interval '1 minute' WHERE token_hash = $1",
    )
    .bind(session_hash(&banned_t))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(ban_for_session(&pool, st, &banned_t).await.unwrap(), None);

    // An erased account, even with a session row left over: nothing. (The chat's erasure
    // deletes the sessions too; this checks the account's own mark.)
    let (erased, erased_t) = chatter(&pool, st, "Morag").await;
    restrict(&pool, st, erased, "ban", None).await;
    assert!(
        ban_for_session(&pool, st, &erased_t)
            .await
            .unwrap()
            .is_some()
    );
    sqlx::query("UPDATE chat_account SET erased_at = now() WHERE id = $1")
        .bind(erased)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(ban_for_session(&pool, st, &erased_t).await.unwrap(), None);
}
