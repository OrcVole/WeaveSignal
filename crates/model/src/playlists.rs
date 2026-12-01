// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The DJ's playlists (1.4, migration 0076; ADR-0304): named, ordered lists of the wall's carts,
//! the station's (shared by every show) or one show's own, and for each owner which of its lists
//! is on the desk and the mark, the row Next plays.
//!
//! A row is a cart of the wall, never a file of its own. A cart taken off the wall leaves its
//! rows behind with no cart (REMOVED, passed over when the list plays); a cart whose sound is
//! replaced is a new cart, and [`crate::carts::put_cart`] moves its rows to it. A row keeps its id
//! for its whole life, so the mark and what is sounding still name it after the list is saved
//! again: a save names the rows it keeps by id and gives the carts of the rows it adds.
//!
//! Every write names its owner as the cart wall's do: `None` for the station, or the show's id.

use sqlx::Row;
use uuid::Uuid;

use crate::StationId;

/// Rows in one list at most (the migration's CHECK on `position` holds the same).
pub const ROWS_MAX: usize = 200;
/// Lists an owner (the station, or a show) may have.
pub const LISTS_MAX: usize = 20;
/// The longest name, in characters (the migration's CHECK).
pub const NAME_MAX: usize = 80;
/// The longest name of the person who last changed a list that is kept.
const BY_MAX: usize = 200;

/// A list, with its rows in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playlist {
    pub id: Uuid,
    /// The show whose own list this is; `None` for the station's.
    pub show_id: Option<Uuid>,
    /// That show's slug.
    pub show: Option<String>,
    pub name: String,
    /// When a row runs out, the next one starts by itself (off when a list is made).
    pub play_through: bool,
    /// Moves on every change a person makes.
    pub version: u64,
    /// Who made the last change, by their name; empty when not known.
    pub changed_by: String,
    pub rows: Vec<PlaylistRow>,
}

/// A row of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistRow {
    pub id: Uuid,
    /// The cart it plays; `None` once that cart was taken off the wall (REMOVED).
    pub cart: Option<Uuid>,
    /// The cart's name when it was added (kept up to date while the cart is on the wall).
    pub label: String,
}

/// Which list of an owner's is on the desk, and the mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistRun {
    pub show_id: Option<Uuid>,
    pub show: Option<String>,
    pub playlist: Uuid,
    /// The row Next plays; `None` when the mark has passed the last row, or the list is empty.
    pub next: Option<Uuid>,
}

/// One row of a save: a row the list has, by its id, or a new row for a cart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSpec {
    Keep(Uuid),
    Add(Uuid),
}

/// What a save sets: the whole list, its rows in their new order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListChange {
    pub name: String,
    pub play_through: bool,
    pub rows: Vec<RowSpec>,
}

/// Where the mark goes when a list is put on the desk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The list's first row.
    First,
    /// This row of the list ("Next from here").
    Row(Uuid),
    /// Where it was if the list was already on the desk; else the first row.
    Keep,
}

#[derive(Debug, thiserror::Error)]
pub enum PlaylistError {
    #[error("a playlist's name is 1 to {NAME_MAX} characters, without control characters")]
    Name,
    #[error("“{0}” is already the name of one of these playlists")]
    NameTaken(String),
    #[error("a playlist holds at most {ROWS_MAX} rows")]
    TooManyRows,
    #[error("there are already {LISTS_MAX} playlists here; delete one first")]
    TooManyLists,
    #[error("row {0} is not in this playlist")]
    NoRow(Uuid),
    #[error("row {0} is named twice")]
    RowTwice(Uuid),
    #[error("cart {0} is not on the wall")]
    NoCart(Uuid),
    #[error(
        "“{0}” is in another show's own bank: a show's playlist holds its own carts and the station's"
    )]
    OtherShow(String),
    #[error("“{0}” is in a show's own bank: a station playlist holds the station's carts only")]
    ShowCart(String),
    #[error("this playlist belongs to another owner")]
    WrongOwner,
    /// The list moved on since the version the save was read at.
    #[error("{}", stale_words(.by))]
    Stale { version: u64, by: String },
    #[error("no such playlist")]
    Missing,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

fn stale_words(by: &str) -> String {
    if by.is_empty() {
        "This playlist was changed since this window read it. Its newer rows are shown; make your change again.".into()
    } else {
        format!(
            "{by} changed this playlist since this window read it. Their version is shown; make your change again."
        )
    }
}

/// A name: trimmed, 1 to [`NAME_MAX`] characters, no control characters.
pub fn check_name(name: &str) -> Result<String, PlaylistError> {
    let n = name.trim();
    let count = n.chars().count();
    if count == 0 || count > NAME_MAX || n.chars().any(char::is_control) {
        return Err(PlaylistError::Name);
    }
    Ok(n.to_owned())
}

fn by(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(BY_MAX)
        .collect()
}

/// A unique index of a list's name refused the write.
fn name_taken(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505")
        && matches!(d.constraint(), Some("playlist_station_name" | "playlist_show_name")))
}

/// One owner's lists are written one at a time (the limit of 20, the run's one row).
async fn lock_owner(
    conn: &mut sqlx::PgConnection,
    station: StationId,
    show: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let key = format!(
        "playlist:{station}:{}",
        show.map(|s| s.to_string()).unwrap_or_default()
    );
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(key)
        .execute(conn)
        .await?;
    Ok(())
}

/// Every list of a station, the station's and every show's, with their rows in order, and every
/// owner's run.
pub async fn load(
    pool: &sqlx::PgPool,
    station: StationId,
) -> Result<(Vec<Playlist>, Vec<PlaylistRun>), sqlx::Error> {
    let mut lists: Vec<Playlist> = sqlx::query(
        "SELECT p.id, p.show_id, s.slug, p.name, p.play_through, p.version, p.changed_by
         FROM playlist p LEFT JOIN show s ON s.id = p.show_id
         WHERE p.station_id = $1 ORDER BY s.slug NULLS FIRST, lower(p.name), p.id",
    )
    .bind(station.as_uuid())
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| Playlist {
        id: r.get("id"),
        show_id: r.get("show_id"),
        show: r.get("slug"),
        name: r.get("name"),
        play_through: r.get("play_through"),
        version: r.get::<i64, _>("version").max(1) as u64,
        changed_by: r.get("changed_by"),
        rows: Vec::new(),
    })
    .collect();
    let rows = sqlx::query(
        "SELECT i.id, i.playlist_id, i.cart_id, i.label
         FROM playlist_item i JOIN playlist p ON p.id = i.playlist_id
         WHERE p.station_id = $1 ORDER BY i.playlist_id, i.position",
    )
    .bind(station.as_uuid())
    .fetch_all(pool)
    .await?;
    for r in rows {
        let list: Uuid = r.get("playlist_id");
        if let Some(l) = lists.iter_mut().find(|l| l.id == list) {
            l.rows.push(PlaylistRow {
                id: r.get("id"),
                cart: r.get("cart_id"),
                label: r.get("label"),
            });
        }
    }
    let runs = sqlx::query(
        "SELECT r.show_id, s.slug, r.playlist_id, r.next_item
         FROM playlist_run r LEFT JOIN show s ON s.id = r.show_id
         WHERE r.station_id = $1 ORDER BY s.slug NULLS FIRST",
    )
    .bind(station.as_uuid())
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| PlaylistRun {
        show_id: r.get("show_id"),
        show: r.get("slug"),
        playlist: r.get("playlist_id"),
        next: r.get("next_item"),
    })
    .collect();
    Ok((lists, runs))
}

/// Make an empty list for the station (`show` `None`) or a show. Returns its id.
pub async fn create(
    pool: &sqlx::PgPool,
    station: StationId,
    show: Option<Uuid>,
    name: &str,
    play_through: bool,
    changed_by: &str,
) -> Result<Uuid, PlaylistError> {
    let name = check_name(name)?;
    let mut tx = pool.begin().await?;
    lock_owner(&mut tx, station, show).await?;
    if let Some(s) = show {
        // The show must be this station's.
        let ours: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM show WHERE id = $1 AND station_id = $2")
                .bind(s)
                .bind(station.as_uuid())
                .fetch_optional(&mut *tx)
                .await?;
        if ours.is_none() {
            return Err(PlaylistError::WrongOwner);
        }
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM playlist WHERE station_id = $1 AND show_id IS NOT DISTINCT FROM $2",
    )
    .bind(station.as_uuid())
    .bind(show)
    .fetch_one(&mut *tx)
    .await?;
    if count >= LISTS_MAX as i64 {
        return Err(PlaylistError::TooManyLists);
    }
    let id = Uuid::new_v4();
    let made = sqlx::query(
        "INSERT INTO playlist (id, station_id, show_id, name, play_through, changed_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(station.as_uuid())
    .bind(show)
    .bind(&name)
    .bind(play_through)
    .bind(by(changed_by))
    .execute(&mut *tx)
    .await;
    match made {
        Ok(_) => {}
        Err(e) if name_taken(&e) => return Err(PlaylistError::NameTaken(name)),
        Err(e) => return Err(e.into()),
    }
    tx.commit().await?;
    Ok(id)
}

/// The owner and version of a list of this station's, locked for the rest of the transaction.
async fn lock_list(
    conn: &mut sqlx::PgConnection,
    station: StationId,
    id: Uuid,
) -> Result<(Option<Uuid>, u64, String), PlaylistError> {
    let row: Option<(Option<Uuid>, i64, String)> = sqlx::query_as(
        "SELECT show_id, version, changed_by FROM playlist
         WHERE id = $1 AND station_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(station.as_uuid())
    .fetch_optional(conn)
    .await?;
    let (show, version, by) = row.ok_or(PlaylistError::Missing)?;
    Ok((show, version.max(1) as u64, by))
}

/// Where the mark goes when the rows change under it (design note section 6): a row it is on
/// that stays keeps it; a row it is on that goes moves it to the first row after that one in the
/// old order that stays; with none left after it, or with the mark already past the end, it goes
/// to the first row added after every row that stayed (rows put at the end of a list that has
/// ended, or is ending, are what plays next), and otherwise stays past the end.
///
/// `old` is the rows before, in order; `new` the rows after, each with whether it was added.
pub fn mark_after_change(old: &[Uuid], new: &[(Uuid, bool)], mark: Option<Uuid>) -> Option<Uuid> {
    let kept = |id: &Uuid| new.iter().any(|(n, added)| n == id && !added);
    if let Some(m) = mark {
        if kept(&m) {
            return Some(m);
        }
        if let Some(at) = old.iter().position(|o| *o == m)
            && let Some(after) = old[at + 1..].iter().find(|o| kept(o))
        {
            return Some(*after);
        }
    }
    // Past the end: the first added row after the last row that stayed.
    let last_kept = new.iter().rposition(|(_, added)| !added);
    let from = last_kept.map_or(0, |i| i + 1);
    new[from..]
        .iter()
        .find(|(_, added)| *added)
        .map(|(id, _)| *id)
}

/// Save a list: its name, play-through and every row in its new order. `version` is the version
/// the window read; a list that has moved on since is refused ([`PlaylistError::Stale`]). Rows not
/// named go; a mark on a row that goes moves ([`mark_after_change`]). Returns the new version.
pub async fn change(
    pool: &sqlx::PgPool,
    station: StationId,
    id: Uuid,
    version: u64,
    change: &ListChange,
    changed_by: &str,
) -> Result<u64, PlaylistError> {
    let name = check_name(&change.name)?;
    if change.rows.len() > ROWS_MAX {
        return Err(PlaylistError::TooManyRows);
    }
    let mut tx = pool.begin().await?;
    let (show, now, by_then) = lock_list(&mut tx, station, id).await?;
    if now != version {
        return Err(PlaylistError::Stale {
            version: now,
            by: by_then,
        });
    }
    let old: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM playlist_item WHERE playlist_id = $1 ORDER BY position")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    // Every kept row is the list's, and named once.
    let mut seen = std::collections::BTreeSet::new();
    for spec in &change.rows {
        if let RowSpec::Keep(r) = spec {
            if !old.contains(r) {
                return Err(PlaylistError::NoRow(*r));
            }
            if !seen.insert(*r) {
                return Err(PlaylistError::RowTwice(*r));
            }
        }
    }
    // Every added cart is on the wall, and the station's or the list's own show's.
    let adds: Vec<Uuid> = change
        .rows
        .iter()
        .filter_map(|s| match s {
            RowSpec::Add(c) => Some(*c),
            RowSpec::Keep(_) => None,
        })
        .collect();
    let found: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT c.id, c.label, b.show_id FROM cart c JOIN cart_bank b ON b.id = c.bank_id
         WHERE c.station_id = $1 AND c.id = ANY($2)",
    )
    .bind(station.as_uuid())
    .bind(&adds)
    .fetch_all(&mut *tx)
    .await?;
    for cart in &adds {
        let Some((_, label, owner)) = found.iter().find(|(c, _, _)| c == cart) else {
            return Err(PlaylistError::NoCart(*cart));
        };
        match (owner, show) {
            (None, _) => {}
            (Some(_), None) => return Err(PlaylistError::ShowCart(label.clone())),
            (Some(o), Some(s)) if *o == s => {}
            (Some(_), Some(_)) => return Err(PlaylistError::OtherShow(label.clone())),
        }
    }
    // The new order, with an id for each added row.
    let new: Vec<(Uuid, bool, Option<Uuid>)> = change
        .rows
        .iter()
        .map(|s| match s {
            RowSpec::Keep(r) => (*r, false, None),
            RowSpec::Add(c) => (Uuid::new_v4(), true, Some(*c)),
        })
        .collect();
    let run: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT next_item FROM playlist_run WHERE playlist_id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let gone: Vec<Uuid> = old
        .iter()
        .filter(|o| !new.iter().any(|(n, added, _)| n == *o && !added))
        .copied()
        .collect();
    sqlx::query("DELETE FROM playlist_item WHERE playlist_id = $1 AND id = ANY($2)")
        .bind(id)
        .bind(&gone)
        .execute(&mut *tx)
        .await?;
    for (position, (row, added, cart)) in new.iter().enumerate() {
        let position = position as i32;
        if *added {
            let cart = cart.expect("an added row has its cart");
            let label = found
                .iter()
                .find(|(c, _, _)| *c == cart)
                .map(|(_, l, _)| l.clone())
                .expect("checked above");
            sqlx::query(
                "INSERT INTO playlist_item (id, playlist_id, position, cart_id, label)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(row)
            .bind(id)
            .bind(position)
            .bind(cart)
            .bind(label)
            .execute(&mut *tx)
            .await?;
        } else {
            // Places are checked at the commit (DEFERRABLE), so rows may pass each other here.
            sqlx::query("UPDATE playlist_item SET position = $1 WHERE id = $2")
                .bind(position)
                .bind(row)
                .execute(&mut *tx)
                .await?;
        }
    }
    if let Some(mark) = run {
        let shape: Vec<(Uuid, bool)> = new.iter().map(|(r, a, _)| (*r, *a)).collect();
        let next = mark_after_change(&old, &shape, mark);
        sqlx::query(
            "UPDATE playlist_run SET next_item = $1, updated_at = now() WHERE playlist_id = $2",
        )
        .bind(next)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    let saved = sqlx::query_scalar::<_, i64>(
        "UPDATE playlist SET name = $1, play_through = $2, version = version + 1,
                             changed_by = $3, updated_at = now()
         WHERE id = $4 RETURNING version",
    )
    .bind(&name)
    .bind(change.play_through)
    .bind(by(changed_by))
    .bind(id)
    .fetch_one(&mut *tx)
    .await;
    let saved = match saved {
        Ok(v) => v,
        Err(e) if name_taken(&e) => return Err(PlaylistError::NameTaken(name)),
        Err(e) => return Err(e.into()),
    };
    tx.commit().await?;
    Ok(saved.max(1) as u64)
}

/// Delete a list at the version the window read; its rows go, and if it was on the desk, its
/// owner has no list on the desk.
pub async fn delete(
    pool: &sqlx::PgPool,
    station: StationId,
    id: Uuid,
    version: u64,
) -> Result<(), PlaylistError> {
    let mut tx = pool.begin().await?;
    let (_, now, by_then) = lock_list(&mut tx, station, id).await?;
    if now != version {
        return Err(PlaylistError::Stale {
            version: now,
            by: by_then,
        });
    }
    sqlx::query("DELETE FROM playlist WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Put one of an owner's lists on the desk with the mark where [`Mark`] says, or (`playlist`
/// `None`) take the owner's list off the desk. Returns the mark.
pub async fn set_run(
    pool: &sqlx::PgPool,
    station: StationId,
    show: Option<Uuid>,
    playlist: Option<Uuid>,
    mark: Mark,
) -> Result<Option<Uuid>, PlaylistError> {
    let mut tx = pool.begin().await?;
    lock_owner(&mut tx, station, show).await?;
    let current: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT playlist_id, next_item FROM playlist_run
         WHERE station_id = $1 AND show_id IS NOT DISTINCT FROM $2",
    )
    .bind(station.as_uuid())
    .bind(show)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(list) = playlist else {
        sqlx::query(
            "DELETE FROM playlist_run WHERE station_id = $1 AND show_id IS NOT DISTINCT FROM $2",
        )
        .bind(station.as_uuid())
        .bind(show)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(None);
    };
    let (owner, _, _) = lock_list(&mut tx, station, list).await?;
    if owner != show {
        return Err(PlaylistError::WrongOwner);
    }
    let rows: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM playlist_item WHERE playlist_id = $1 ORDER BY position")
            .bind(list)
            .fetch_all(&mut *tx)
            .await?;
    let next = match mark {
        Mark::Row(r) if rows.contains(&r) => Some(r),
        Mark::Row(r) => return Err(PlaylistError::NoRow(r)),
        Mark::Keep => match current {
            Some((p, next)) if p == list => next,
            _ => rows.first().copied(),
        },
        Mark::First => rows.first().copied(),
    };
    sqlx::query(
        "DELETE FROM playlist_run WHERE station_id = $1 AND show_id IS NOT DISTINCT FROM $2",
    )
    .bind(station.as_uuid())
    .bind(show)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO playlist_run (station_id, show_id, playlist_id, next_item)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(station.as_uuid())
    .bind(show)
    .bind(list)
    .bind(next)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(next)
}

/// Move the mark of the list on an owner's desk after a row played: only if that list is still
/// the one on the desk. Whether it was moved.
pub async fn move_mark(
    pool: &sqlx::PgPool,
    station: StationId,
    show: Option<Uuid>,
    playlist: Uuid,
    next: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE playlist_run SET next_item = $4, updated_at = now()
         WHERE station_id = $1 AND show_id IS NOT DISTINCT FROM $2 AND playlist_id = $3
           AND ($4::uuid IS NULL OR EXISTS
                (SELECT 1 FROM playlist_item WHERE id = $4 AND playlist_id = $3))",
    )
    .bind(station.as_uuid())
    .bind(show)
    .bind(playlist)
    .bind(next)
    .execute(pool)
    .await?;
    Ok(done.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<Uuid> {
        (0..n).map(|_| Uuid::new_v4()).collect()
    }

    #[test]
    fn names_are_trimmed_and_held_to_eighty_characters() {
        assert_eq!(check_name("  Friday set ").unwrap(), "Friday set");
        assert!(matches!(check_name("   "), Err(PlaylistError::Name)));
        assert!(matches!(
            check_name(&"x".repeat(81)),
            Err(PlaylistError::Name)
        ));
        assert!(check_name(&"x".repeat(80)).is_ok());
        assert!(matches!(check_name("two\nlines"), Err(PlaylistError::Name)));
    }

    #[test]
    fn a_kept_mark_stays_on_its_row_wherever_the_row_goes() {
        let o = ids(4);
        // Reversed: the mark on the third row stays on it.
        let new: Vec<(Uuid, bool)> = o.iter().rev().map(|r| (*r, false)).collect();
        assert_eq!(mark_after_change(&o, &new, Some(o[2])), Some(o[2]));
    }

    #[test]
    fn removing_the_next_row_moves_the_mark_to_the_row_after_it() {
        let o = ids(4);
        // The second row (the mark) and the third go: the fourth is next.
        let new = vec![(o[0], false), (o[3], false)];
        assert_eq!(mark_after_change(&o, &new, Some(o[1])), Some(o[3]));
        // A row added where the mark was is not "the row after": the old fourth is.
        let x = Uuid::new_v4();
        let new = vec![(o[0], false), (x, true), (o[2], false), (o[3], false)];
        assert_eq!(mark_after_change(&o, &new, Some(o[1])), Some(o[2]));
    }

    #[test]
    fn rows_added_after_the_end_are_next_and_rows_added_before_it_are_not() {
        let o = ids(3);
        let (x, y) = (Uuid::new_v4(), Uuid::new_v4());
        // The list has ended (the last row is playing): two rows put at the end are next.
        let new = vec![
            (o[0], false),
            (o[1], false),
            (o[2], false),
            (x, true),
            (y, true),
        ];
        assert_eq!(mark_after_change(&o, &new, None), Some(x));
        // One put in the middle of a list that has ended: still ended.
        let new = vec![(o[0], false), (x, true), (o[1], false), (o[2], false)];
        assert_eq!(mark_after_change(&o, &new, None), None);
        // The mark's row was the last and it goes, a row added at the end: that row.
        let new = vec![(o[0], false), (o[1], false), (x, true)];
        assert_eq!(mark_after_change(&o, &new, Some(o[2])), Some(x));
        // An empty list on the desk gets its first rows: the first is next.
        assert_eq!(
            mark_after_change(&[], &[(x, true), (y, true)], None),
            Some(x)
        );
        // Everything removed: ended.
        assert_eq!(mark_after_change(&o, &[], Some(o[0])), None);
    }
}
