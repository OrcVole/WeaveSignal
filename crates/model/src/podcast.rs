// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Publishing an aired episode as a podcast (1.5, ADR-0299 points 5 and 6): the record of who
//! published it, whether a caller is heard, the callers the station saw while it aired, and
//! taking it down when the time callers agreed to ends.

use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::StationId;

/// The episodes on air at the moment the statement runs: aired (started), and not past their
/// length plus half an hour after the later of their start and their planned time. A length
/// not known counts as three hours. Errs towards counting a caller: a wrongly counted caller
/// only refuses a publish, a missed one would publish them.
const ON_AIR_NOW: &str = "e.aired_at IS NOT NULL AND e.aired_at <= now()
    AND now() <= greatest(e.aired_at, coalesce(e.air_at, e.aired_at))
        + make_interval(mins => coalesce((e.frozen ->> 'minutes')::int, e.minutes::int, 180) + 30)";

/// Record, for every episode on air now, the callers with an open stretch on air. Called with
/// each change of who is on air (in the same transaction).
pub async fn record_callers_now(
    tx: &mut sqlx::PgConnection,
    station: StationId,
) -> Result<u64, sqlx::Error> {
    let q = format!(
        "INSERT INTO episode_caller (episode_id, consent_id)
         SELECT e.id, a.consent_id
         FROM consent_on_air a
         JOIN caller_consent cc ON cc.id = a.consent_id
         JOIN episode e ON e.station_id = cc.station_id
         WHERE cc.station_id = $1 AND a.to_at IS NULL AND {ON_AIR_NOW}
         ON CONFLICT DO NOTHING"
    );
    Ok(sqlx::query(sqlx::AssertSqlSafe(q))
        .bind(station.as_uuid())
        .execute(tx)
        .await?
        .rows_affected())
}

/// How many callers the station saw on air in an episode: those recorded as it aired, and any
/// stretch on air still on file that falls in its time (an episode aired before 1.5).
pub async fn callers_seen(
    pool: &sqlx::PgPool,
    station: StationId,
    episode: Uuid,
) -> Result<u32, sqlx::Error> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT c) FROM (
            SELECT consent_id AS c FROM episode_caller WHERE episode_id = $2
            UNION ALL
            SELECT a.consent_id FROM consent_on_air a
            JOIN caller_consent cc ON cc.id = a.consent_id
            JOIN episode e ON e.id = $2 AND e.station_id = cc.station_id
            WHERE cc.station_id = $1 AND e.aired_at IS NOT NULL
              AND coalesce(a.to_at, now()) >= e.aired_at
              AND a.from_at <= greatest(e.aired_at, coalesce(e.air_at, e.aired_at))
                  + make_interval(mins => coalesce((e.frozen ->> 'minutes')::int, e.minutes::int, 180) + 30)
         ) s",
    )
    .bind(station.as_uuid())
    .bind(episode)
    .fetch_one(pool)
    .await?;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

/// An episode's publishing record.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Record {
    /// Who published the file now public (a name), and when (Unix milliseconds).
    pub by: Option<String>,
    pub at_ms: Option<i64>,
    /// Whether a caller is heard in it, as staff answered or the station saw.
    pub caller: Option<bool>,
    /// When the station took it down, and why.
    pub down_at_ms: Option<i64>,
    pub down_reason: Option<String>,
}

pub async fn record(pool: &sqlx::PgPool, episode: Uuid) -> Result<Record, sqlx::Error> {
    let row = sqlx::query(
        "SELECT podcast_by, (extract(epoch FROM podcast_at) * 1000)::bigint, podcast_caller,
                (extract(epoch FROM podcast_down_at) * 1000)::bigint, podcast_down_reason
         FROM episode WHERE id = $1",
    )
    .bind(episode)
    .fetch_optional(pool)
    .await?;
    Ok(row.map_or_else(Record::default, |r| Record {
        by: r.get(0),
        at_ms: r.get(1),
        caller: r.get(2),
        down_at_ms: r.get(3),
        down_reason: r.get(4),
    }))
}

/// Record the files now public, who published them and whether a caller is heard; a taking
/// down recorded earlier is cleared.
pub async fn set_published(
    pool: &sqlx::PgPool,
    episode: Uuid,
    files: &serde_json::Value,
    by: &str,
    caller: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE episode SET files = $2::jsonb, podcast_by = $3, podcast_at = now(),
            podcast_caller = $4, podcast_down_at = NULL, podcast_down_reason = NULL,
            updated_at = now()
         WHERE id = $1",
    )
    .bind(episode)
    .bind(files.to_string())
    .bind(by)
    .bind(caller)
    .execute(pool)
    .await?;
    Ok(())
}

/// Change the files only (an Opus copy added), keeping who published and when.
pub async fn set_files_only(
    pool: &sqlx::PgPool,
    episode: Uuid,
    files: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE episode SET files = $2::jsonb, updated_at = now() WHERE id = $1")
        .bind(episode)
        .bind(files.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

/// Unpublish: the files are forgotten (the caller deletes them). `down` records a taking down
/// by the station with its reason; a person's unpublish clears the record.
pub async fn unpublish(
    pool: &sqlx::PgPool,
    episode: Uuid,
    down: Option<&str>,
) -> Result<(), sqlx::Error> {
    match down {
        Some(reason) => {
            sqlx::query(
                "UPDATE episode SET files = NULL, podcast_down_at = now(),
                    podcast_down_reason = $2, updated_at = now()
                 WHERE id = $1",
            )
            .bind(episode)
            .bind(reason)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query(
                "UPDATE episode SET files = NULL, podcast_by = NULL, podcast_at = NULL,
                    podcast_caller = NULL, podcast_down_at = NULL, podcast_down_reason = NULL,
                    updated_at = now()
                 WHERE id = $1",
            )
            .bind(episode)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

/// The published episodes with a caller whose time is up: aired `days` or more ago. Their ids
/// and files.
pub async fn due(
    pool: &sqlx::PgPool,
    station: StationId,
    days: u32,
) -> Result<Vec<(Uuid, serde_json::Value)>, sqlx::Error> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, files::text FROM episode
         WHERE station_id = $1 AND files IS NOT NULL
           AND (podcast_caller
                OR EXISTS (SELECT 1 FROM episode_caller c WHERE c.episode_id = episode.id))
           AND aired_at + make_interval(days => $2) <= now()",
    )
    .bind(station.as_uuid())
    .bind(i32::try_from(days).unwrap_or(i32::MAX))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, f)| (id, serde_json::from_str(&f).unwrap_or_default()))
        .collect())
}
