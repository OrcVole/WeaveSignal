// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The DJ's playlists in the control plane (1.4; ADR-0304; the design is
//! `docs/reference/design/1-4-dj-playlist.md`): named, ordered lists of the wall's carts, the
//! station's (any member of staff changes them, any show may use them) and each show's own (its
//! presenter, a producer or an admin changes them, as its cart banks). They are kept in
//! PostgreSQL (migration 0076) and in memory beside the cart wall, read again whenever a list or
//! the wall changes, so a row shows its cart's name, REMOVED once its cart is off the wall, and
//! FILE MISSING as the wall says.
//!
//! Every write goes through one gate ([`Hub::playlist_gate`]), so two saves, or a save and the
//! desk's run, never interleave.
//!
//! | Route | Who | What |
//! |---|---|---|
//! | `GET /api/v1/playlists?show=` | staff; a token with `carts:read` | the station's lists and that show's, with their rows |
//! | `POST /api/v1/playlists` | the station's: staff, a token with `carts:write`; a show's: its presenter, a producer, an admin | make one |
//! | `PUT /api/v1/playlists/{id}` | as making one | its name, play-through and rows, at the version it was read at (409 if it has moved on) |
//! | `DELETE /api/v1/playlists/{id}?version=` | as making one | delete it |
//! | `PUT /api/v1/playlists/run` | as changing the owner's lists; the live desks from a live window only | which list is on an owner's desk, and the mark |
//!
//! Next, Stop and Cue are words of `POST /api/v1/carts/commands` ([`run`]).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use weavesignal_model::carts::CartMode;
use weavesignal_model::playlists::{
    self, LISTS_MAX, ListChange, Playlist, PlaylistError, PlaylistRun, ROWS_MAX, RowSpec,
};

use crate::app::{AppState, problem, refusal};
use crate::carts::{CartProblem, CartWall, Owner};
use crate::hub::Hub;
use crate::staff::{Actor, Need};

pub mod run;
pub mod through;

/// The lists and the runs in memory, beside the wall (`hub::Inner`), and what the list on the
/// desk is doing ([`run`]): kept in memory only, so after a restart of the control plane nothing
/// is known to be sounding and nothing follows anything until the next Next.
#[derive(Clone, Debug, Default)]
pub struct PlaylistBook {
    /// Every list of the station's: the station's and every show's.
    pub lists: Vec<Playlist>,
    /// Which list is on each owner's desk, and its mark.
    pub runs: Vec<PlaylistRun>,
    /// Bumped whenever lists or runs change, so windows fetch them again.
    pub version: u64,
    /// The row a list started that is sounding, if any: there is one at most, since only the
    /// list on the desk starts rows and a start fades the row before it.
    pub(crate) playing: Option<run::ListPlay>,
    /// How the last row that was playing ended, until another starts (play-through reads it).
    pub(crate) finished: Option<run::Finished>,
    /// When each row last started, for the rows already played.
    pub(crate) played: std::collections::BTreeMap<Uuid, u64>,
    /// Why play-through stopped itself, by owner (`None`: the station's list).
    pub(crate) held: std::collections::BTreeMap<Option<Uuid>, String>,
    /// The last start a list made, by key or by itself.
    pub(crate) last: Option<run::LastStart>,
    /// The rows the last start passed over (FILE MISSING or REMOVED).
    pub(crate) skipped: Vec<Uuid>,
}

/// The playlists in the studio's view (every change is an event); the lists themselves come
/// from `GET /api/v1/playlists` when `version` moves.
#[derive(Clone, Debug, Default, Serialize, PartialEq, utoipa::ToSchema)]
pub struct PlaylistView {
    /// Moves whenever a list changes, or a cart it holds: fetch the lists again.
    pub version: u64,
    /// The list Next plays from now: the show's own, if the show the station's step comes from
    /// has one on the desk, else the station's; `null` with neither.
    pub on_desk: Option<OnDesk>,
}

/// What a list on the desk is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ListState {
    /// Each row waits for Next (WAITS FOR NEXT).
    WaitsForNext,
    /// When a row runs out, the next starts by itself (PLAYS THROUGH).
    PlaysThrough,
    /// Play-through stopped itself; `held` says why. Next carries on (HELD).
    Held,
    /// The last row has played (ENDED).
    Ended,
}

/// The list on the desk.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct OnDesk {
    pub playlist: Uuid,
    /// The show whose own list it is, by its slug; `null` for the station's.
    pub show: Option<String>,
    pub name: String,
    pub play_through: bool,
    pub state: ListState,
    /// The row Next plays (NEXT); `null` once the list has ended, or while it has no rows.
    pub next: Option<Uuid>,
    /// The row the list started that is sounding.
    pub playing: Option<RowPlaying>,
    /// Why play-through stopped itself (HELD), in a sentence.
    pub held: Option<String>,
    /// The rows of this list that have played, each with when it last started.
    pub played: Vec<RowPlayed>,
    /// The last start a list made: who pressed Next, or play-through.
    pub last: Option<LastStartView>,
    /// The rows the last start passed over (FILE MISSING or REMOVED).
    pub skipped: Vec<Uuid>,
}

/// A row sounding.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct RowPlaying {
    pub row: Uuid,
    pub cart: Uuid,
    /// The desk's number for this play, as the wall's `sounding` carries it.
    pub play: u64,
    pub started_ms: u64,
    /// When it ends; `null` for a bed, which loops until Next or Stop.
    pub ends_ms: Option<u64>,
    /// Fading out (300 ms).
    pub stopping: bool,
}

/// A row that has played.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct RowPlayed {
    pub row: Uuid,
    pub started_ms: u64,
}

/// Who started the last row, and when.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct LastStartView {
    pub row: Uuid,
    /// The person who pressed Next, by name; empty for play-through.
    pub by: String,
    /// Started by play-through, not a key.
    pub through: bool,
    pub at_ms: u64,
}

/// An owner's run, as the listing shows it.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct ListedRun {
    /// The show whose desk it is, by its slug; `null` for the station's.
    pub show: Option<String>,
    /// The list on that desk.
    pub playlist: Uuid,
    /// The row Next plays; `null` once the list has ended, or while it has no rows.
    pub next: Option<Uuid>,
}

/// `GET /api/v1/playlists`: the station's lists, and with `?show=` that show's beside them.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct PlaylistCatalogue {
    pub version: u64,
    /// The show whose own lists are here beside the station's, by its slug; `null`: the
    /// station's alone.
    pub show: Option<String>,
    /// The station's lists (`show` null) first, then the show's.
    pub playlists: Vec<ListedPlaylist>,
    /// Which list is on the desk for the station and for that show, with its mark. A show's
    /// list on the desk is the one Next plays while that show is the one the step comes from.
    pub runs: Vec<ListedRun>,
    /// Rows a list may hold.
    pub max_rows: usize,
    /// Lists an owner may have.
    pub max_lists: usize,
}

/// A list as a window shows it.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct ListedPlaylist {
    pub id: Uuid,
    /// The show whose own list it is, by its slug; `null` for the station's.
    pub show: Option<String>,
    pub name: String,
    /// When a row runs out, the next one starts by itself (PLAYS THROUGH); otherwise each row
    /// waits for Next (WAITS FOR NEXT).
    pub play_through: bool,
    /// Send it back with a save: a list changed since is refused (409).
    pub version: u64,
    /// Who made the last change, by name; empty when not known.
    pub changed_by: String,
    pub rows: Vec<ListedRow>,
}

/// A row of a list.
#[derive(Clone, Debug, Serialize, PartialEq, utoipa::ToSchema)]
pub struct ListedRow {
    /// The row's own id: a save names the rows it keeps by it, and the mark names it.
    pub id: Uuid,
    /// The cart it plays; `null` once that cart was taken off the wall.
    pub cart: Option<Uuid>,
    /// The cart's name; for a REMOVED row, the name it had.
    pub label: String,
    /// The cart's second line (an artist, say); empty for a REMOVED row.
    pub detail: String,
    /// REMOVED: its cart is off the wall. The row is passed over when the list plays.
    pub removed: bool,
    /// FILE MISSING: the cart's file is not on the disk. The row is passed over too.
    pub missing: bool,
    /// How the cart plays; `null` for a REMOVED row.
    pub mode: Option<CartMode>,
    /// Its length in ms; `null` for a REMOVED row. A bed loops: it plays until Next or Stop.
    pub duration_ms: Option<u32>,
}

impl PlaylistBook {
    /// Take a fresh set of lists and runs (from the database). What is sounding stays: a row
    /// removed while it plays plays out. Rows that are gone are forgotten as played.
    pub fn replace(&mut self, lists: Vec<Playlist>, runs: Vec<PlaylistRun>) {
        self.lists = lists;
        self.runs = runs;
        let rows: std::collections::BTreeSet<Uuid> = self
            .lists
            .iter()
            .flat_map(|l| l.rows.iter().map(|r| r.id))
            .collect();
        self.played.retain(|r, _| rows.contains(r));
        self.version += 1;
    }

    /// The run Next acts on: the show's own if the show the step comes from (`step_show`, its
    /// slug) has a list on the desk, else the station's.
    pub fn on_desk(&self, step_show: Option<&str>) -> Option<&PlaylistRun> {
        step_show
            .and_then(|slug| self.runs.iter().find(|r| r.show.as_deref() == Some(slug)))
            .or_else(|| self.runs.iter().find(|r| r.show_id.is_none()))
    }

    pub fn view(&self, step_show: Option<&str>, wall: &CartWall) -> PlaylistView {
        PlaylistView {
            version: self.version,
            on_desk: self.on_desk_view(step_show, wall),
        }
    }

    fn on_desk_view(&self, step_show: Option<&str>, wall: &CartWall) -> Option<OnDesk> {
        let run = self.on_desk(step_show)?;
        let list = self.list(run.playlist)?;
        let held = self.held.get(&run.show_id).cloned();
        let state = if held.is_some() {
            ListState::Held
        } else if run.next.is_none() && !list.rows.is_empty() {
            ListState::Ended
        } else if list.play_through {
            ListState::PlaysThrough
        } else {
            ListState::WaitsForNext
        };
        let playing = self
            .playing
            .as_ref()
            .filter(|p| p.playlist == list.id)
            .map(|p| {
                let sounding = wall.sounding.iter().find(|s| s.play == p.play && !s.cue);
                RowPlaying {
                    row: p.row,
                    cart: p.cart,
                    play: p.play,
                    started_ms: p.started_ms,
                    ends_ms: sounding.map_or(p.ends_ms, |s| s.ends_ms),
                    stopping: sounding.is_some_and(|s| s.stopping) || p.stop_asked,
                }
            });
        Some(OnDesk {
            playlist: list.id,
            show: list.show.clone(),
            name: list.name.clone(),
            play_through: list.play_through,
            state,
            next: run.next,
            playing,
            held,
            played: list
                .rows
                .iter()
                .filter_map(|r| {
                    self.played.get(&r.id).map(|at| RowPlayed {
                        row: r.id,
                        started_ms: *at,
                    })
                })
                .collect(),
            last: self.last.as_ref().map(|l| LastStartView {
                row: l.row,
                by: l.by.clone(),
                through: l.through,
                at_ms: l.at_ms,
            }),
            skipped: self.skipped.clone(),
        })
    }

    /// How many lists, the station's and every show's, hold a cart: the removal dialog says so.
    pub fn uses(&self, cart: Uuid) -> usize {
        self.lists
            .iter()
            .filter(|l| l.rows.iter().any(|r| r.cart == Some(cart)))
            .count()
    }

    /// A list by its id.
    pub fn list(&self, id: Uuid) -> Option<&Playlist> {
        self.lists.iter().find(|l| l.id == id)
    }

    /// A row as a window shows it, its cart's state read from the wall.
    pub fn row(wall: &CartWall, row: &playlists::PlaylistRow) -> ListedRow {
        let cart = row.cart.and_then(|c| wall.carts.iter().find(|w| w.id == c));
        match cart {
            Some(c) => ListedRow {
                id: row.id,
                cart: Some(c.id),
                label: c.label.clone(),
                detail: c.detail.clone(),
                removed: false,
                missing: wall.missing.contains(&c.id),
                mode: Some(c.mode),
                duration_ms: Some(c.duration_ms),
            },
            // No cart, or one the wall no longer has (it went since the lists were read).
            None => ListedRow {
                id: row.id,
                cart: None,
                label: row.label.clone(),
                detail: String::new(),
                removed: true,
                missing: false,
                mode: None,
                duration_ms: None,
            },
        }
    }

    fn listed(wall: &CartWall, l: &Playlist) -> ListedPlaylist {
        ListedPlaylist {
            id: l.id,
            show: l.show.clone(),
            name: l.name.clone(),
            play_through: l.play_through,
            version: l.version,
            changed_by: l.changed_by.clone(),
            rows: l.rows.iter().map(|r| Self::row(wall, r)).collect(),
        }
    }

    /// The station's lists, and `show`'s own beside them.
    pub fn catalogue(&self, wall: &CartWall, show: Option<&str>) -> PlaylistCatalogue {
        let shown = |owner: &Option<String>| owner.is_none() || owner.as_deref() == show;
        PlaylistCatalogue {
            version: self.version,
            show: show.map(str::to_owned),
            playlists: self
                .lists
                .iter()
                .filter(|l| shown(&l.show))
                .map(|l| Self::listed(wall, l))
                .collect(),
            runs: self
                .runs
                .iter()
                .filter(|r| shown(&r.show))
                .map(|r| ListedRun {
                    show: r.show.clone(),
                    playlist: r.playlist,
                    next: r.next,
                })
                .collect(),
            max_rows: ROWS_MAX,
            max_lists: LISTS_MAX,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlaylistProblem {
    #[error(transparent)]
    List(#[from] PlaylistError),
    #[error(transparent)]
    Cart(#[from] CartProblem),
    #[error("no playlist `{0}`")]
    NoList(Uuid),
    #[error("carts and playlists are kept in the database, and none is configured")]
    NoDatabase,
    #[error("{0}")]
    Invalid(String),
    #[error("No playlist is on the desk. Put one on the desk first.")]
    NotOnDesk,
    #[error("The list has ended.")]
    Ended,
    /// The mark moved since the window read it: another press, or play-through.
    #[error("{0}")]
    Moved(String),
    /// A second press of the same Next.
    #[error("{0}")]
    TooSoon(String),
    #[error("{0}")]
    NothingCanPlay(String),
    #[error("Nothing the playlist started is sounding.")]
    NothingSounding,
}

pub(crate) fn playlist_problem(e: &PlaylistProblem) -> Response {
    let code = match e {
        PlaylistProblem::Cart(c) => return crate::app::cart_problem(c),
        PlaylistProblem::NoList(_) | PlaylistProblem::List(PlaylistError::Missing) => {
            StatusCode::NOT_FOUND
        }
        PlaylistProblem::List(
            PlaylistError::NameTaken(_) | PlaylistError::TooManyLists | PlaylistError::Stale { .. },
        )
        | PlaylistProblem::NotOnDesk
        | PlaylistProblem::Ended
        | PlaylistProblem::Moved(_)
        | PlaylistProblem::TooSoon(_)
        | PlaylistProblem::NothingCanPlay(_)
        | PlaylistProblem::NothingSounding => StatusCode::CONFLICT,
        PlaylistProblem::List(
            PlaylistError::Name
            | PlaylistError::TooManyRows
            | PlaylistError::NoRow(_)
            | PlaylistError::RowTwice(_)
            | PlaylistError::NoCart(_)
            | PlaylistError::OtherShow(_)
            | PlaylistError::ShowCart(_)
            | PlaylistError::WrongOwner,
        )
        | PlaylistProblem::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
        PlaylistProblem::NoDatabase => StatusCode::SERVICE_UNAVAILABLE,
        PlaylistProblem::List(PlaylistError::Db(_)) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    if code.is_server_error() {
        tracing::warn!(error = %e, "playlists");
    }
    problem(code, e.to_string())
}

/// How a list's last change names who made it.
pub(crate) fn who(actor: &Actor) -> String {
    match actor {
        Actor::Station => "the station key".into(),
        Actor::Staff(a) if !a.name.trim().is_empty() => a.name.trim().to_owned(),
        Actor::Staff(a) => a.username.clone(),
        Actor::Token(t) => format!("API token {}", t.name),
    }
}

impl Hub {
    fn playlist_db(
        &self,
    ) -> Result<(&sqlx::PgPool, weavesignal_model::StationId), PlaylistProblem> {
        self.carts
            .db
            .as_ref()
            .map(|(p, s)| (p, *s))
            .ok_or(PlaylistProblem::NoDatabase)
    }

    pub fn playlists_view(&self) -> PlaylistView {
        self.read_inner(|i| {
            let step = i.studio.step_show().map(|s| s.slug.as_str());
            i.playlists.view(step, &i.carts)
        })
    }

    /// The station's lists, and `show`'s own beside them (by its slug).
    pub fn playlist_catalogue(&self, show: Option<&str>) -> PlaylistCatalogue {
        self.read_inner(|i| i.playlists.catalogue(&i.carts, show))
    }

    /// Read the lists and runs again from the database, behind the gate. The wall calls this
    /// whenever its carts change: a replaced, renamed or removed cart changes its rows.
    pub async fn reload_playlists(&self) -> Result<(), PlaylistProblem> {
        let _gate = self.playlist_gate.lock().await;
        self.load_playlists().await
    }

    /// As [`Hub::reload_playlists`], for a caller that already holds the gate.
    pub(crate) async fn load_playlists(&self) -> Result<(), PlaylistProblem> {
        let (pool, station) = self.playlist_db()?;
        let (lists, runs) = playlists::load(pool, station)
            .await
            .map_err(PlaylistError::from)?;
        self.with_inner(|i| i.playlists.replace(lists, runs));
        Ok(())
    }

    /// Make an empty list for the station or a show. Its id.
    pub async fn create_playlist(
        &self,
        owner: &Owner,
        name: &str,
        play_through: bool,
        by: &str,
    ) -> Result<Uuid, PlaylistProblem> {
        let (pool, station) = self.playlist_db()?;
        let _gate = self.playlist_gate.lock().await;
        let id = playlists::create(pool, station, owner.id(), name, play_through, by).await?;
        tracing::info!(playlist = %id, show = ?owner.slug(), %by, "a playlist was made");
        self.load_playlists().await?;
        Ok(id)
    }

    /// Save a list at the version its window read. The new version.
    pub async fn change_playlist(
        &self,
        id: Uuid,
        version: u64,
        change: &ListChange,
        by: &str,
    ) -> Result<u64, PlaylistProblem> {
        let (pool, station) = self.playlist_db()?;
        let _gate = self.playlist_gate.lock().await;
        let saved = playlists::change(pool, station, id, version, change, by).await;
        if matches!(saved, Err(PlaylistError::Stale { .. })) {
            // The window is about to read the lists again: make sure they are the newest.
            let _ = self.load_playlists().await;
        }
        let saved = saved?;
        tracing::info!(playlist = %id, version = saved, rows = change.rows.len(), %by, "a playlist was changed");
        self.load_playlists().await?;
        Ok(saved)
    }

    /// Delete a list at the version its window read.
    pub async fn delete_playlist(&self, id: Uuid, version: u64) -> Result<(), PlaylistProblem> {
        let (pool, station) = self.playlist_db()?;
        let _gate = self.playlist_gate.lock().await;
        playlists::delete(pool, station, id, version).await?;
        tracing::info!(playlist = %id, "a playlist was deleted");
        self.load_playlists().await
    }
}

// ---- the routes ----

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/v1/playlists",
            get(list_playlists).post(create_playlist),
        )
        .route("/api/v1/playlists/run", put(put_run))
        .route(
            "/api/v1/playlists/{id}",
            put(save_playlist).delete(delete_playlist),
        )
}

/// Whether an owner's desk is the live one: the station's always (a show with no list of its
/// own on the desk plays it), a show's while it is the one the station's step comes from.
fn live_owner(state: &AppState, owner: &Owner) -> bool {
    match owner {
        Owner::Station => true,
        Owner::Show { slug, .. } => state
            .hub
            .read_studio(|s| s.step_show().is_some_and(|x| &x.slug == slug)),
    }
}

/// Whether a list is the one Next plays now: changing it needs a live window.
fn on_live_desk(state: &AppState, id: Uuid) -> bool {
    state.hub.read_inner(|i| {
        let step = i.studio.step_show().map(|s| s.slug.as_str());
        i.playlists.on_desk(step).is_some_and(|r| r.playlist == id)
    })
}

/// Whose lists a request may change, and who asks: a show's are changed by its presenter, a
/// producer or an admin (as its cart banks, ADR-0276), and never with an API token; the
/// station's by any member of staff, or a token the gate let through with `carts:write`.
#[allow(clippy::result_large_err)] // the refusal is the response itself
pub(crate) async fn list_owner(
    state: &AppState,
    headers: &HeaderMap,
    show: Option<&str>,
) -> Result<(Owner, Actor), Response> {
    let actor = state.check(headers, Need::Staff)?;
    let Some(slug) = show else {
        return Ok((Owner::Station, actor));
    };
    let Some(pool) = &state.db else {
        return Err(playlist_problem(&PlaylistProblem::NoDatabase));
    };
    let show = match weavesignal_model::shows::get_show(pool, state.station.id, slug).await {
        Ok(Some(s)) => s,
        Ok(None) => {
            return Err(problem(
                StatusCode::NOT_FOUND,
                format!("show `{slug}` does not exist"),
            ));
        }
        Err(e) => {
            return Err(playlist_problem(&PlaylistProblem::List(
                PlaylistError::from(e),
            )));
        }
    };
    if !crate::steps::may_change(&actor, show.presenter_account) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            if matches!(actor, Actor::Token(_)) {
                "An API token changes only the station's playlists: a show's are changed by its presenter, a producer or an admin."
            } else {
                "Only an admin, a producer or the show's presenter changes its playlists."
            },
        ));
    }
    Ok((
        Owner::Show {
            id: show.id,
            slug: show.slug,
        },
        actor,
    ))
}

/// Which show's own lists to list beside the station's.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct ListQuery {
    /// A show's slug: its own lists come beside the station's. Left out, the station's alone.
    #[serde(default)]
    show: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/playlists",
    operation_id = "playlists_list",
    tag = "carts",
    summary = "The playlists",
    description = "The station's playlists, which any show may use, and with `show` that show's own beside them, each with its rows in order. A row is a cart of the wall: it says REMOVED (`removed`) once its cart was taken off the wall, and FILE MISSING (`missing`) as the wall does; such rows are passed over when the list plays. A studio window asks for the same show as for the carts. Fetch it again when the studio view's `playlist.version` moves.",
    params(ListQuery),
    responses(
        (status = 200, description = "The lists.", body = PlaylistCatalogue),
        (status = 401, response = crate::openapi::Unauthorized),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn list_playlists(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    if let Some(r) = refusal(&state, &headers) {
        return r;
    }
    let show = q.show.filter(|s| !s.is_empty());
    Json(state.hub.playlist_catalogue(show.as_deref())).into_response()
}

/// A new list.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPlaylist {
    /// The show whose own list it is, by its slug; left out or `null`, the station's.
    #[serde(default)]
    pub show: Option<String>,
    /// 1 to 80 characters, used once by each owner (whatever its capitals).
    pub name: String,
    /// Play through: when a row runs out the next starts by itself. Off when left out.
    #[serde(default)]
    pub play_through: bool,
}

/// A list made: its id, and the lists of its owner (with the station's).
#[derive(Serialize, utoipa::ToSchema)]
pub struct PlaylistMade {
    pub id: Uuid,
    pub catalogue: PlaylistCatalogue,
}

#[utoipa::path(
    post,
    path = "/api/v1/playlists",
    operation_id = "playlists_create",
    tag = "carts",
    summary = "Make a playlist",
    description = "An empty list for the station (`show` left out) or a show. A station's list holds the station's carts and may be put on the desk by any show; a show's holds its own carts and the station's. Who may: for the station's, any member of staff or an API token with `carts:write`; for a show's, its presenter, a producer or an admin, a preparing window too, and never a token (403). A name already used by the owner is 409, as is a 21st list.",
    request_body = NewPlaylist,
    responses(
        (status = 201, description = "The list made, and the lists.", body = PlaylistMade),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 409, response = crate::openapi::Conflict),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The playlists failed.", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn create_playlist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<NewPlaylist>,
) -> Response {
    let show = req.show.filter(|s| !s.is_empty());
    let (owner, actor) = match list_owner(&state, &headers, show.as_deref()).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match state
        .hub
        .create_playlist(&owner, &req.name, req.play_through, &who(&actor))
        .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(PlaylistMade {
                id,
                catalogue: state.hub.playlist_catalogue(owner.slug()),
            }),
        )
            .into_response(),
        Err(e) => playlist_problem(&e),
    }
}

/// A list as saved: the whole list, its rows in their new order.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaylistSave {
    /// The version the window read (`version` in the listing).
    pub version: u64,
    pub name: String,
    pub play_through: bool,
    /// Every row, in order: a row the list has by its `id`, or a new row by its `cart`. Rows
    /// left out are removed. At most 200.
    pub rows: Vec<RowSave>,
}

/// One row of a save: exactly one of `id` (a row the list has, which keeps its id wherever it
/// moves) and `cart` (a new row for that cart).
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RowSave {
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default)]
    pub cart: Option<Uuid>,
}

impl PlaylistSave {
    /// The model's change, or why the rows cannot be read.
    pub fn change(&self) -> Result<ListChange, PlaylistProblem> {
        let rows: Vec<RowSpec> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| match (r.id, r.cart) {
                (Some(id), None) => Ok(RowSpec::Keep(id)),
                (None, Some(cart)) => Ok(RowSpec::Add(cart)),
                _ => Err(PlaylistProblem::Invalid(format!(
                    "row {} names neither or both of `id` and `cart`: a row the list has is its `id`, a new row its `cart`",
                    i + 1
                ))),
            })
            .collect::<Result<_, _>>()?;
        Ok(ListChange {
            name: self.name.clone(),
            play_through: self.play_through,
            rows,
        })
    }
}

/// The owner of a list in memory, as a show's slug (`None`: the station's).
fn owner_of(state: &AppState, id: Uuid) -> Result<Option<String>, PlaylistProblem> {
    state
        .hub
        .read_inner(|i| i.playlists.list(id).map(|l| l.show.clone()))
        .ok_or(PlaylistProblem::NoList(id))
}

#[utoipa::path(
    put,
    path = "/api/v1/playlists/{id}",
    operation_id = "playlists_save",
    tag = "carts",
    summary = "Change a playlist",
    description = "Saves the whole list: its `name`, `play_through` and every row in its new order, each a row it has (`id`) or a new row (`cart`); rows left out go. A row whose cart is the station's or the list's own show's may be added, the same cart more than once; a station list takes station carts only. `version` is the version the window read: if anyone saved the list since, the save is refused (409, naming who) and the window reads it again. If the row the mark is on goes, the mark moves to the row after it; rows put at the end of a list that has ended are next. Who may: as for making it.",
    params(("id" = Uuid, Path, description = "The list's id")),
    request_body = PlaylistSave,
    responses(
        (status = 200, description = "The lists of its owner, with the station's.", body = PlaylistCatalogue),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 409, response = crate::openapi::Conflict),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The playlists failed.", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn save_playlist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<PlaylistSave>,
) -> Response {
    if let Some(r) = refusal(&state, &headers) {
        return r;
    }
    let show = match owner_of(&state, id) {
        Ok(s) => s,
        Err(e) => return playlist_problem(&e),
    };
    let (owner, actor) = match list_owner(&state, &headers, show.as_deref()).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    // The list Next plays now is changed from a live window only (a preparing one is 409).
    if on_live_desk(&state, id)
        && let Err(r) = state.check(&headers, Need::OnAir)
    {
        return r;
    }
    let change = match req.change() {
        Ok(c) => c,
        Err(e) => return playlist_problem(&e),
    };
    match state
        .hub
        .change_playlist(id, req.version, &change, &who(&actor))
        .await
    {
        Ok(_) => Json(state.hub.playlist_catalogue(owner.slug())).into_response(),
        Err(e) => playlist_problem(&e),
    }
}

/// The version a deletion was read at.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct DeleteQuery {
    /// The version the window read.
    version: u64,
}

#[utoipa::path(
    delete,
    path = "/api/v1/playlists/{id}",
    operation_id = "playlists_delete",
    tag = "carts",
    summary = "Delete a playlist",
    description = "Deletes the list and its rows at the version the window read (409 if anyone saved it since). If it was on its owner's desk, that owner then has no list on the desk; a row of it that is sounding plays out, and nothing follows it. The carts stay on the wall. Who may: as for making it.",
    params(("id" = Uuid, Path, description = "The list's id"), DeleteQuery),
    responses(
        (status = 200, description = "The lists of its owner, with the station's.", body = PlaylistCatalogue),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 409, response = crate::openapi::Conflict),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The playlists failed.", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn delete_playlist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(q): Query<DeleteQuery>,
) -> Response {
    if let Some(r) = refusal(&state, &headers) {
        return r;
    }
    let show = match owner_of(&state, id) {
        Ok(s) => s,
        Err(e) => return playlist_problem(&e),
    };
    let (owner, _) = match list_owner(&state, &headers, show.as_deref()).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if on_live_desk(&state, id)
        && let Err(r) = state.check(&headers, Need::OnAir)
    {
        return r;
    }
    match state.hub.delete_playlist(id, q.version).await {
        Ok(()) => Json(state.hub.playlist_catalogue(owner.slug())).into_response(),
        Err(e) => playlist_problem(&e),
    }
}

/// What goes on an owner's desk.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRequest {
    /// Whose desk: a show's slug, or left out for the station's.
    #[serde(default)]
    pub show: Option<String>,
    /// One of that owner's lists; `null` or left out takes the owner's list off the desk.
    #[serde(default)]
    pub playlist: Option<Uuid>,
    /// Next from here: a row of the list for the mark. Left out, the mark stays where it was if
    /// the list was already on the desk, and is the first row if it was not.
    #[serde(default)]
    pub next: Option<Uuid>,
    /// Start the list again: the mark on its first row, and its rows no longer counted as
    /// played. Ignored with `next`.
    #[serde(default)]
    pub restart: bool,
}

#[utoipa::path(
    put,
    path = "/api/v1/playlists/run",
    operation_id = "playlists_put_run",
    tag = "carts",
    summary = "Put a playlist on the desk, or move its mark",
    description = "Which of an owner's lists is on the desk, and the mark (NEXT): the row Next plays. Each owner, the station and each show, has one list on the desk at most; Next plays the show's own while that show is the one the station's step comes from, else the station's. With `next`, the mark goes to that row (Next from here); with `restart`, to the first row; with neither, it stays where it was if the list was already on the desk, and is the first row if not. `playlist` left out takes the owner's list off the desk. Nothing starts. Who may: as for changing the owner's lists; for the station's desk and for the desk of the show the step comes from, a live window only (a preparing window is 409), so the next DJ chooses their list while preparing.",
    request_body = RunRequest,
    responses(
        (status = 200, description = "The lists of the owner, with the station's, and their runs.", body = PlaylistCatalogue),
        (status = 401, response = crate::openapi::Unauthorized),
        (status = 403, response = crate::openapi::Forbidden),
        (status = 404, response = crate::openapi::NotFound),
        (status = 409, response = crate::openapi::Conflict),
        (status = 422, response = crate::openapi::Unprocessable),
        (status = 503, response = crate::openapi::Unavailable),
        (status = 500, description = "The playlists failed.", body = crate::openapi::Problem),
    ),
    security(("staff_session" = []), ("station_key" = [])),
)]
async fn put_run(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<RunRequest>,
) -> Response {
    let show = req.show.filter(|s| !s.is_empty());
    let (owner, _) = match list_owner(&state, &headers, show.as_deref()).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if live_owner(&state, &owner)
        && let Err(r) = state.check(&headers, Need::OnAir)
    {
        return r;
    }
    if req.playlist.is_none() && (req.next.is_some() || req.restart) {
        return playlist_problem(&PlaylistProblem::Invalid(
            "a mark needs its `playlist`: left out, the owner's list is taken off the desk".into(),
        ));
    }
    let mark = match (req.next, req.restart) {
        (Some(row), _) => playlists::Mark::Row(row),
        (None, true) => playlists::Mark::First,
        (None, false) => playlists::Mark::Keep,
    };
    match state.hub.set_playlist_run(&owner, req.playlist, mark).await {
        Ok(()) => Json(state.hub.playlist_catalogue(owner.slug())).into_response(),
        Err(e) => playlist_problem(&e),
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    list_playlists,
    create_playlist,
    save_playlist,
    delete_playlist,
    put_run
))]
pub(crate) struct Api;

#[cfg(test)]
mod tests {
    use super::*;
    use weavesignal_model::carts::Cart;
    use weavesignal_model::playlists::PlaylistRow;

    fn cart(label: &str, file: Option<String>) -> Cart {
        Cart {
            id: Uuid::new_v4(),
            bank: 1,
            slot: 1,
            label: label.into(),
            detail: "Rùnach".into(),
            mode: CartMode::OneShot,
            file,
            duration_ms: 252_000,
            gain_db: -6.0,
            loudness_lufs: Some(-10.0),
            true_peak_dbtp: Some(-1.0),
            ramp_ms: None,
            origin: String::new(),
            licence: String::new(),
            show: None,
        }
    }

    fn list(name: &str, show: Option<&str>, carts: &[Option<Uuid>]) -> Playlist {
        Playlist {
            id: Uuid::new_v4(),
            show_id: show.map(|_| Uuid::new_v4()),
            show: show.map(str::to_owned),
            name: name.into(),
            play_through: false,
            version: 1,
            changed_by: String::new(),
            rows: carts
                .iter()
                .map(|c| PlaylistRow {
                    id: Uuid::new_v4(),
                    cart: *c,
                    label: "Haul Away".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_row_reads_its_cart_from_the_wall_and_is_removed_without_one() {
        let dir = crate::desk::tests::tempdir();
        let present = format!("{}.flac", Uuid::new_v4());
        std::fs::write(dir.join(&present), b"fLaC").unwrap();
        let salt = cart("Salt Road", Some(present));
        let gone_file = cart("Harbour Reel", Some(format!("{}.flac", Uuid::new_v4())));
        let mut wall = CartWall::default();
        wall.replace(vec![], vec![salt.clone(), gone_file.clone()], &dir);
        // A cart the lists name but the wall no longer has: it went since they were read.
        let since = Uuid::new_v4();
        let l = list(
            "Friday set",
            None,
            &[
                Some(salt.id),
                Some(gone_file.id),
                None,
                Some(since),
                Some(salt.id),
            ],
        );
        let mut book = PlaylistBook::default();
        book.replace(vec![l.clone()], vec![]);
        let cat = book.catalogue(&wall, None);
        let rows = &cat.playlists[0].rows;
        assert_eq!(
            (rows[0].label.as_str(), rows[0].removed, rows[0].missing),
            ("Salt Road", false, false)
        );
        assert_eq!(rows[0].detail, "Rùnach");
        assert_eq!(rows[0].mode, Some(CartMode::OneShot));
        assert!(rows[1].missing && !rows[1].removed, "FILE MISSING");
        for r in &rows[2..4] {
            assert!(r.removed && r.cart.is_none() && r.mode.is_none());
            assert_eq!(r.label, "Haul Away", "the name it had");
        }
        // One list, though the cart is in it twice.
        assert_eq!(book.uses(salt.id), 1);
        assert_eq!(book.uses(since), 1);
        assert_eq!(book.uses(Uuid::new_v4()), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_catalogue_is_the_stations_lists_and_one_shows() {
        let wall = CartWall::default();
        let mut book = PlaylistBook::default();
        book.replace(
            vec![
                list("Idents", None, &[]),
                list("Friday set", Some("steeped"), &[]),
                list("Morning set", Some("morning-kettle"), &[]),
            ],
            vec![],
        );
        let names = |show| -> Vec<String> {
            book.catalogue(&wall, show)
                .playlists
                .into_iter()
                .map(|l| l.name)
                .collect()
        };
        assert_eq!(names(None), ["Idents"]);
        assert_eq!(names(Some("steeped")), ["Idents", "Friday set"]);
        let before = book.version;
        book.replace(vec![], vec![]);
        assert_eq!(book.version, before + 1, "every reload tells the windows");
        assert_eq!(book.view(None, &wall).version, book.version);
        assert!(
            book.view(None, &wall).on_desk.is_none(),
            "nothing on the desk"
        );
    }

    #[test]
    fn a_save_names_each_row_by_its_id_or_its_cart_never_both() {
        let (row, cart) = (Uuid::new_v4(), Uuid::new_v4());
        let save: PlaylistSave = serde_json::from_value(serde_json::json!({
            "version": 3, "name": "Friday set", "play_through": true,
            "rows": [{"id": row}, {"cart": cart}]
        }))
        .unwrap();
        let change = save.change().unwrap();
        assert_eq!(change.rows, vec![RowSpec::Keep(row), RowSpec::Add(cart)]);
        assert!(change.play_through);
        for bad in [
            serde_json::json!([{}]),
            serde_json::json!([{"id": row, "cart": cart}]),
        ] {
            let save: PlaylistSave = serde_json::from_value(serde_json::json!({
                "version": 3, "name": "Friday set", "play_through": true, "rows": bad
            }))
            .unwrap();
            assert!(matches!(save.change(), Err(PlaylistProblem::Invalid(_))));
        }
        // Nothing else rides along.
        assert!(
            serde_json::from_value::<PlaylistSave>(serde_json::json!({
                "version": 3, "name": "x", "play_through": false, "rows": [], "show": "steeped"
            }))
            .is_err()
        );
    }
}
