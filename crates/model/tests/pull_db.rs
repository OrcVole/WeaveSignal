// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! A pull's address as the database gives it back (1.4, review N2): one kept by 1.3.4 with a
//! passphrase in it (`Passphrase=`, which 1.3.4 did not take out) is read without it, so it is
//! never shown, logged or handed on. Ignored unless asked for (`just test-db`).

use uuid::Uuid;
use weavesignal_model::sources::{self, NewShowKey};
use weavesignal_model::{MIGRATOR, Station, StationId, ensure_station};

async fn pool() -> sqlx::PgPool {
    let url =
        std::env::var("WEAVESIGNAL_TEST_DATABASE_URL").expect("WEAVESIGNAL_TEST_DATABASE_URL");
    let pool = sqlx::PgPool::connect(&url).await.expect("connect");
    MIGRATOR.run(&pool).await.expect("migrate");
    pool
}

// Fails before the fix: the address came back with `Passphrase=Glen7Affric2026` in it.
#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn a_passphrase_kept_in_an_old_pull_address_never_comes_back_out() {
    let pool = pool().await;
    let station = ensure_station(
        &pool,
        &Station::new(StationId::new_random(), "Kettle FM").unwrap(),
    )
    .await
    .unwrap()
    .id;
    let show = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO show (id, station_id, slug, name, colour_slot) VALUES ($1, $2, 'night-line', 'The Night Line', 2)",
    )
    .bind(show)
    .bind(station.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    // A key id of its own (they are unique): eight of SRT's stream-id letters.
    let key_id: String = Uuid::new_v4().as_bytes()[..8]
        .iter()
        .map(|b| b"abcdefghijklmnopqrstuvwxyz234567"[usize::from(*b) % 32] as char)
        .collect();
    // As 1.3.4 wrote it: the address as pasted, with the passphrase under another case.
    let made = sources::create_key(
        &pool,
        station,
        &NewShowKey {
            id: Uuid::new_v4(),
            show_id: show,
            label: "Morag Ross",
            staff_id: None,
            key_id: &key_id,
            key_salt: &[7; 16],
            monitor_hash: &[9; 32],
            hint: "pull",
            pull_url: Some("srt://192.0.2.10:9000?streamid=night&Passphrase=Glen7Affric2026"),
            pull_pass: None,
            created_by: "Shona Campbell",
            created_ms: 1_000,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        made.pull_url.as_deref(),
        Some("srt://192.0.2.10:9000?streamid=night")
    );
    let listed = sources::list_keys(&pool, station, show).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].pull_url.as_deref(),
        Some("srt://192.0.2.10:9000?streamid=night")
    );
    assert!(!format!("{:?}", listed[0]).contains("Glen7Affric"));
}
