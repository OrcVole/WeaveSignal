// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The DJ's playlists against a real PostgreSQL (migration 0076, 1.4): order and the version,
//! the limits, whose carts a list may hold, the mark when rows change, a show deleted, and a
//! cart replaced, renamed and removed. Ignored unless asked for: `just test-db` starts a
//! throwaway PostgreSQL 18 and runs these.

use uuid::Uuid;
use weavesignal_model::carts::{self, Bank, Cart, CartMode};
use weavesignal_model::playlists::{
    self, LISTS_MAX, ListChange, Mark, PlaylistError, ROWS_MAX, RowSpec,
};
use weavesignal_model::shows::{self, ShowInput};
use weavesignal_model::{Station, StationId, ensure_station};

async fn fresh() -> (sqlx::PgPool, StationId) {
    let url =
        std::env::var("WEAVESIGNAL_TEST_DATABASE_URL").expect("WEAVESIGNAL_TEST_DATABASE_URL");
    let pool = sqlx::PgPool::connect(&url).await.expect("connect");
    let id = StationId::new_random();
    ensure_station(&pool, &Station::new(id, "Kettle FM").unwrap())
        .await
        .unwrap();
    (pool, id)
}

fn show_input(name: &str, host: &str) -> ShowInput {
    ShowInput {
        name: name.into(),
        description: String::new(),
        colour_slot: 3,
        layout: "poster".into(),
        // No slot: these tests need shows, not a schedule.
        slot: None,
        rule: None,
        draft_first: false,
        hosts: vec![host.into()],
        tags: vec![],
        explicit: false,
        presenter: None,
        contact: None,
        links: None,
        commercial_music: None,
        presenter_account: None,
        step: None,
    }
}

/// A show of the station's, by its id.
async fn show(pool: &sqlx::PgPool, station: StationId, slug: &str, name: &str) -> Uuid {
    shows::put_show(pool, station, slug, &show_input(name, "Finlay Grant"))
        .await
        .unwrap()
        .id
}

fn cart(bank: u8, slot: u8, label: &str) -> Cart {
    Cart {
        id: Uuid::new_v4(),
        bank,
        slot,
        label: label.into(),
        detail: "Rùnach".into(),
        mode: CartMode::OneShot,
        file: Some(format!("{}.flac", Uuid::new_v4())),
        duration_ms: 252_000,
        gain_db: -6.0,
        loudness_lufs: Some(-10.0),
        true_peak_dbtp: Some(-1.0),
        ramp_ms: None,
        origin: "upload".into(),
        licence: String::new(),
        show: None,
    }
}

/// A bank 1 for the owner, with carts in slots 1.. named as given. Their ids, in order.
async fn wall(
    pool: &sqlx::PgPool,
    station: StationId,
    owner: Option<Uuid>,
    labels: &[&str],
) -> Vec<Uuid> {
    carts::put_bank(
        pool,
        station,
        owner,
        &Bank {
            number: 1,
            name: "Steeped set".into(),
            colour_slot: 3,
            show: None,
        },
    )
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (i, l) in labels.iter().enumerate() {
        let c = cart(1, i as u8 + 1, l);
        carts::put_cart(pool, station, owner, &c).await.unwrap();
        ids.push(c.id);
    }
    ids
}

fn adds(carts: &[Uuid]) -> Vec<RowSpec> {
    carts.iter().map(|c| RowSpec::Add(*c)).collect()
}

async fn list(
    pool: &sqlx::PgPool,
    station: StationId,
    id: Uuid,
) -> weavesignal_model::playlists::Playlist {
    playlists::load(pool, station)
        .await
        .unwrap()
        .0
        .into_iter()
        .find(|l| l.id == id)
        .expect("the list")
}

async fn run_of(
    pool: &sqlx::PgPool,
    station: StationId,
    show: Option<Uuid>,
) -> Option<weavesignal_model::playlists::PlaylistRun> {
    playlists::load(pool, station)
        .await
        .unwrap()
        .1
        .into_iter()
        .find(|r| r.show_id == show)
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn rows_keep_their_order_and_ids_and_a_stale_save_is_refused() {
    let (pool, station) = fresh().await;
    let c = wall(
        &pool,
        station,
        None,
        &["Low Tide", "Steeped ident", "Salt Road"],
    )
    .await;
    let id = playlists::create(&pool, station, None, " Friday set ", false, "Finlay Grant")
        .await
        .unwrap();
    let l = list(&pool, station, id).await;
    assert_eq!(
        (l.name.as_str(), l.play_through, l.version),
        ("Friday set", false, 1)
    );
    assert!(l.rows.is_empty() && l.show_id.is_none());

    // The same cart may be in a list twice.
    let mut rows = adds(&c);
    rows.push(RowSpec::Add(c[1]));
    let change = ListChange {
        name: "Friday set".into(),
        play_through: true,
        rows,
    };
    let v = playlists::change(&pool, station, id, 1, &change, "Finlay Grant")
        .await
        .unwrap();
    assert_eq!(v, 2);
    let l = list(&pool, station, id).await;
    let labels: Vec<&str> = l.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Low Tide", "Steeped ident", "Salt Road", "Steeped ident"]
    );
    assert!(l.play_through);
    assert_eq!(l.changed_by, "Finlay Grant");

    // Reversed by id: the rows are the same rows.
    let before: Vec<Uuid> = l.rows.iter().map(|r| r.id).collect();
    let reversed = ListChange {
        name: "Friday set".into(),
        play_through: true,
        rows: before.iter().rev().map(|r| RowSpec::Keep(*r)).collect(),
    };
    assert_eq!(
        playlists::change(&pool, station, id, 2, &reversed, "Finlay Grant")
            .await
            .unwrap(),
        3
    );
    let after: Vec<Uuid> = list(&pool, station, id)
        .await
        .rows
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(after, before.iter().rev().copied().collect::<Vec<_>>());

    // A second window saves what it read at version 2: refused, naming who changed it.
    match playlists::change(&pool, station, id, 2, &change, "Shona Campbell").await {
        Err(PlaylistError::Stale { version: 3, by }) => assert_eq!(by, "Finlay Grant"),
        other => panic!("{other:?}"),
    }
    let e = playlists::change(&pool, station, id, 2, &change, "Shona Campbell")
        .await
        .unwrap_err();
    assert!(
        e.to_string()
            .starts_with("Finlay Grant changed this playlist"),
        "{e}"
    );
    // A row of another list, or one named twice, is refused.
    let other = playlists::create(&pool, station, None, "Saturday set", false, "")
        .await
        .unwrap();
    let keep_twice = ListChange {
        name: "Saturday set".into(),
        play_through: false,
        rows: vec![RowSpec::Keep(after[0])],
    };
    assert!(matches!(
        playlists::change(&pool, station, other, 1, &keep_twice, "").await,
        Err(PlaylistError::NoRow(_))
    ));
    let twice = ListChange {
        name: "Friday set".into(),
        play_through: true,
        rows: vec![RowSpec::Keep(after[0]), RowSpec::Keep(after[0])],
    };
    assert!(matches!(
        playlists::change(&pool, station, id, 3, &twice, "").await,
        Err(PlaylistError::RowTwice(_))
    ));
    // Deleting at an old version is refused; at the current one it goes.
    assert!(matches!(
        playlists::delete(&pool, station, id, 2).await,
        Err(PlaylistError::Stale { .. })
    ));
    playlists::delete(&pool, station, id, 3).await.unwrap();
    assert!(matches!(
        playlists::delete(&pool, station, id, 3).await,
        Err(PlaylistError::Missing)
    ));
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn the_limits_hold_two_hundred_rows_twenty_lists_and_one_name_each() {
    let (pool, station) = fresh().await;
    let c = wall(&pool, station, None, &["Harbour Reel"]).await;
    let id = playlists::create(&pool, station, None, "Long set", false, "")
        .await
        .unwrap();
    let rows = |n: usize| ListChange {
        name: "Long set".into(),
        play_through: false,
        rows: vec![RowSpec::Add(c[0]); n],
    };
    assert!(matches!(
        playlists::change(&pool, station, id, 1, &rows(ROWS_MAX + 1), "").await,
        Err(PlaylistError::TooManyRows)
    ));
    assert_eq!(
        playlists::change(&pool, station, id, 1, &rows(ROWS_MAX), "")
            .await
            .unwrap(),
        2
    );
    assert_eq!(list(&pool, station, id).await.rows.len(), ROWS_MAX);
    // A name is used once by each owner, whatever its capitals; another owner may use it.
    assert!(matches!(
        playlists::create(&pool, station, None, "LONG SET", false, "").await,
        Err(PlaylistError::NameTaken(_))
    ));
    let steeped = show(&pool, station, "steeped", "Steeped").await;
    playlists::create(&pool, station, Some(steeped), "Long set", false, "")
        .await
        .unwrap();
    for n in 2..=LISTS_MAX {
        playlists::create(&pool, station, None, &format!("Set {n}"), false, "")
            .await
            .unwrap();
    }
    assert!(matches!(
        playlists::create(&pool, station, None, "One more", false, "").await,
        Err(PlaylistError::TooManyLists)
    ));
    // Renaming onto a name in use is refused too.
    let renamed = ListChange {
        name: "set 2".into(),
        play_through: false,
        rows: vec![],
    };
    assert!(matches!(
        playlists::change(&pool, station, id, 2, &renamed, "").await,
        Err(PlaylistError::NameTaken(_))
    ));
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn a_list_holds_the_station_carts_and_its_own_shows_only() {
    let (pool, station) = fresh().await;
    let steeped = show(&pool, station, "steeped", "Steeped").await;
    let kettle = show(&pool, station, "morning-kettle", "The Morning Kettle").await;
    let ours = wall(&pool, station, None, &["Top of hour ID"]).await;
    let steeped_carts = wall(&pool, station, Some(steeped), &["Salt Road"]).await;
    let kettle_carts = wall(&pool, station, Some(kettle), &["Kettle sting"]).await;
    let set = |rows: Vec<RowSpec>| ListChange {
        name: "Friday set".into(),
        play_through: false,
        rows,
    };
    // A station list: the station's carts only.
    let station_list = playlists::create(&pool, station, None, "Friday set", false, "")
        .await
        .unwrap();
    assert!(matches!(
        playlists::change(&pool, station, station_list, 1, &set(adds(&steeped_carts)), "").await,
        Err(PlaylistError::ShowCart(l)) if l == "Salt Road"
    ));
    // A show's list: its own and the station's; never another show's.
    let steeped_list = playlists::create(&pool, station, Some(steeped), "Friday set", false, "")
        .await
        .unwrap();
    assert!(matches!(
        playlists::change(&pool, station, steeped_list, 1, &set(adds(&kettle_carts)), "").await,
        Err(PlaylistError::OtherShow(l)) if l == "Kettle sting"
    ));
    let both = [steeped_carts[0], ours[0]];
    assert_eq!(
        playlists::change(&pool, station, steeped_list, 1, &set(adds(&both)), "")
            .await
            .unwrap(),
        2
    );
    // A cart that is not on the wall, or another station's list, is refused.
    assert!(matches!(
        playlists::change(
            &pool,
            station,
            steeped_list,
            2,
            &set(adds(&[Uuid::new_v4()])),
            ""
        )
        .await,
        Err(PlaylistError::NoCart(_))
    ));
    let (_, elsewhere) = fresh().await;
    assert!(matches!(
        playlists::change(&pool, elsewhere, steeped_list, 2, &set(vec![]), "").await,
        Err(PlaylistError::Missing)
    ));
    // A run takes only the owner's own list.
    assert!(matches!(
        playlists::set_run(&pool, station, None, Some(steeped_list), Mark::First).await,
        Err(PlaylistError::WrongOwner)
    ));
    assert!(matches!(
        playlists::set_run(
            &pool,
            station,
            Some(kettle),
            Some(steeped_list),
            Mark::First
        )
        .await,
        Err(PlaylistError::WrongOwner)
    ));
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn the_mark_is_put_kept_moved_and_follows_a_removed_row() {
    let (pool, station) = fresh().await;
    let c = wall(
        &pool,
        station,
        None,
        &["Low Tide", "Salt Road", "Haul Away", "Show close"],
    )
    .await;
    let id = playlists::create(&pool, station, None, "Friday set", false, "")
        .await
        .unwrap();
    // On the desk while empty: no mark. Rows added: the first is next.
    assert_eq!(
        playlists::set_run(&pool, station, None, Some(id), Mark::First)
            .await
            .unwrap(),
        None
    );
    let full = ListChange {
        name: "Friday set".into(),
        play_through: false,
        rows: adds(&c),
    };
    playlists::change(&pool, station, id, 1, &full, "")
        .await
        .unwrap();
    let rows: Vec<Uuid> = list(&pool, station, id)
        .await
        .rows
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(
        run_of(&pool, station, None).await.unwrap().next,
        Some(rows[0])
    );
    // Next from here; then Keep leaves it where it is.
    playlists::set_run(&pool, station, None, Some(id), Mark::Row(rows[1]))
        .await
        .unwrap();
    assert_eq!(
        playlists::set_run(&pool, station, None, Some(id), Mark::Keep)
            .await
            .unwrap(),
        Some(rows[1])
    );
    assert!(matches!(
        playlists::set_run(&pool, station, None, Some(id), Mark::Row(Uuid::new_v4())).await,
        Err(PlaylistError::NoRow(_))
    ));
    // Removing the next row moves the mark to the row after it.
    let without = ListChange {
        name: "Friday set".into(),
        play_through: false,
        rows: vec![
            RowSpec::Keep(rows[0]),
            RowSpec::Keep(rows[2]),
            RowSpec::Keep(rows[3]),
        ],
    };
    playlists::change(&pool, station, id, 2, &without, "")
        .await
        .unwrap();
    assert_eq!(
        run_of(&pool, station, None).await.unwrap().next,
        Some(rows[2])
    );
    // After a play the mark moves on, only while the list is still the one on the desk.
    assert!(
        playlists::move_mark(&pool, station, None, id, Some(rows[3]))
            .await
            .unwrap()
    );
    assert!(
        !playlists::move_mark(&pool, station, None, Uuid::new_v4(), None)
            .await
            .unwrap()
    );
    assert!(
        !playlists::move_mark(&pool, station, None, id, Some(rows[1]))
            .await
            .unwrap(),
        "a row that has gone is no mark"
    );
    // Past the end, then a row put at the end: it is next.
    playlists::move_mark(&pool, station, None, id, None)
        .await
        .unwrap();
    let appended = ListChange {
        name: "Friday set".into(),
        play_through: false,
        rows: vec![
            RowSpec::Keep(rows[0]),
            RowSpec::Keep(rows[2]),
            RowSpec::Keep(rows[3]),
            RowSpec::Add(c[1]),
        ],
    };
    playlists::change(&pool, station, id, 3, &appended, "")
        .await
        .unwrap();
    let last = list(&pool, station, id).await.rows[3].id;
    assert_eq!(run_of(&pool, station, None).await.unwrap().next, Some(last));
    // Another list on the desk: its first row. Off the desk: no run. A list deleted: its run goes.
    let other = playlists::create(&pool, station, None, "Saturday set", false, "")
        .await
        .unwrap();
    playlists::set_run(&pool, station, None, Some(other), Mark::Keep)
        .await
        .unwrap();
    assert_eq!(run_of(&pool, station, None).await.unwrap().playlist, other);
    playlists::set_run(&pool, station, None, None, Mark::Keep)
        .await
        .unwrap();
    assert!(run_of(&pool, station, None).await.is_none());
    playlists::set_run(&pool, station, None, Some(id), Mark::First)
        .await
        .unwrap();
    playlists::delete(&pool, station, id, 4).await.unwrap();
    assert!(run_of(&pool, station, None).await.is_none());
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn a_replaced_sound_stays_in_its_lists_and_a_removed_cart_leaves_a_removed_row() {
    let (pool, station) = fresh().await;
    let c = wall(&pool, station, None, &["Low Tide", "Salt Road"]).await;
    let id = playlists::create(&pool, station, None, "Friday set", false, "")
        .await
        .unwrap();
    let change = ListChange {
        name: "Friday set".into(),
        play_through: false,
        rows: vec![RowSpec::Add(c[0]), RowSpec::Add(c[1]), RowSpec::Add(c[1])],
    };
    playlists::change(&pool, station, id, 1, &change, "")
        .await
        .unwrap();
    playlists::set_run(
        &pool,
        station,
        None,
        Some(id),
        Mark::Row(list(&pool, station, id).await.rows[1].id),
    )
    .await
    .unwrap();
    let before = list(&pool, station, id).await.rows;

    // Replace (the studio's Replace is a new upload into the slot): a new cart, a new id.
    let new_sound = cart(1, 2, "Salt Road (radio edit)");
    carts::put_cart(&pool, station, None, &new_sound)
        .await
        .unwrap();
    let after = list(&pool, station, id).await.rows;
    assert_eq!(
        after.iter().map(|r| r.id).collect::<Vec<_>>(),
        before.iter().map(|r| r.id).collect::<Vec<_>>(),
        "the same rows"
    );
    assert_eq!(after[0].cart, Some(c[0]), "another slot's row is untouched");
    for r in &after[1..] {
        assert_eq!(r.cart, Some(new_sound.id));
        assert_eq!(r.label, "Salt Road (radio edit)");
    }
    assert_eq!(
        run_of(&pool, station, None).await.unwrap().next,
        Some(before[1].id),
        "the mark is where it was"
    );

    // Renamed where it is: the rows keep its new name.
    let mut renamed = new_sound.clone();
    renamed.label = "Salt Road".into();
    assert_eq!(
        carts::update_cart(&pool, station, None, &renamed)
            .await
            .unwrap(),
        carts::CartUpdate::Updated
    );
    // Taken off the wall: its rows stay, with no cart and its last name.
    carts::delete_cart(&pool, station, None, 1, 2)
        .await
        .unwrap();
    let after = list(&pool, station, id).await.rows;
    assert_eq!(after.len(), 3);
    for r in &after[1..] {
        assert_eq!((r.cart, r.label.as_str()), (None, "Salt Road"));
    }
    assert_eq!(
        run_of(&pool, station, None).await.unwrap().next,
        Some(before[1].id)
    );
}

#[tokio::test]
#[ignore = "needs WEAVESIGNAL_TEST_DATABASE_URL"]
async fn a_deleted_show_takes_its_lists_and_run_and_leaves_the_stations() {
    let (pool, station) = fresh().await;
    let steeped = show(&pool, station, "steeped", "Steeped").await;
    let ours = wall(&pool, station, None, &["Top of hour ID"]).await;
    let theirs = wall(&pool, station, Some(steeped), &["Salt Road"]).await;
    let station_list = playlists::create(&pool, station, None, "Idents", false, "")
        .await
        .unwrap();
    let show_list = playlists::create(&pool, station, Some(steeped), "Friday set", true, "")
        .await
        .unwrap();
    let set = |rows| ListChange {
        name: "Friday set".into(),
        play_through: true,
        rows,
    };
    playlists::change(
        &pool,
        station,
        show_list,
        1,
        &set(adds(&[theirs[0], ours[0]])),
        "",
    )
    .await
    .unwrap();
    playlists::set_run(&pool, station, Some(steeped), Some(show_list), Mark::First)
        .await
        .unwrap();
    playlists::set_run(&pool, station, None, Some(station_list), Mark::First)
        .await
        .unwrap();
    let (lists, runs) = playlists::load(&pool, station).await.unwrap();
    assert_eq!(lists.len(), 2);
    assert_eq!(lists[0].id, station_list, "the station's first");
    assert_eq!(lists[1].show.as_deref(), Some("steeped"));
    assert_eq!(runs.len(), 2);

    sqlx::query("DELETE FROM show WHERE id = $1")
        .bind(steeped)
        .execute(&pool)
        .await
        .unwrap();
    let (lists, runs) = playlists::load(&pool, station).await.unwrap();
    assert_eq!(
        lists.iter().map(|l| l.id).collect::<Vec<_>>(),
        [station_list]
    );
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].show_id, None);
}
