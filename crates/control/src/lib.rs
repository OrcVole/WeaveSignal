// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! WeaveSignal's control plane.

pub mod access;
pub mod access_address;
pub mod access_keys;
pub mod access_listen;
pub mod access_serve;
pub mod access_token;
pub mod air_kept;
pub mod api;
pub mod apikey;
pub mod app;
pub mod calendar;
pub mod carts;
pub mod challenge;
pub mod config;
pub mod desk;
pub mod events;
pub mod hub;
pub mod join;
pub mod keyed;
pub mod kit;
pub mod library;
pub mod mail;
pub mod mailkey;
pub mod media;
pub mod monitor;
pub mod monitor_view;
pub mod onair;
pub mod onair_api;
pub mod open;
pub mod openapi;
mod openapi_page;
pub mod phone;
pub mod playlists;
pub mod playout;
pub mod podcast;
pub mod ports;
pub mod post;
pub mod public;
pub mod rehearsal;
pub mod rehearsal_bookings;
pub mod retention;
pub mod rota;
pub mod rules;
pub mod schedule;
pub mod scopes;
pub mod setup;
pub mod shows;
pub mod sources;
pub mod staff;
pub mod steering;
pub mod steps;
pub mod studio;
pub mod telemetry;
pub mod tokens;
pub(crate) mod upload;
pub mod video;
pub mod web;
pub mod webhooks;
pub mod whip_route;
pub mod zone;
// rtmp-out (ADR-0230)
pub mod rtmp;

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Context;
use tokio::net::TcpListener;

use crate::config::Config;

/// Bind the control port, naming the clash and the next free suggestion if it is taken.
pub async fn bind(config: &Config) -> anyhow::Result<TcpListener> {
    let spec = ports::spec("control").expect("the control port is in the registry");
    let port = config.ports.get("control");
    let addr = SocketAddr::new(config.listen.internal, port);
    match TcpListener::bind(addr).await {
        Ok(listener) => Ok(listener),
        Err(e) => match ports::check_one(spec, port, config.listen.internal) {
            Err(clash) => Err(anyhow::anyhow!("{clash}")),
            Ok(()) => Err(e).with_context(|| format!("cannot listen on {addr}")),
        },
    }
}

/// The room's settings with LiveKit's keys, when the secret is set.
pub fn room_state(config: &Config) -> Option<app::RoomState> {
    let secret = config.livekit_secret.clone()?;
    Some(app::RoomState {
        config: config.room.clone(),
        keys: weavesignal_proto::Keys {
            api_key: config.room.api_key.clone(),
            api_secret: secret,
        },
    })
}

/// Load a cart pack into the station's banks, then stop (`weavesignal-control carts load-pack`).
pub async fn load_pack(mut config: Config, dir: &std::path::Path) -> anyhow::Result<usize> {
    let station = config.station()?;
    let url = config.database_url.as_ref().with_context(|| {
        format!(
            "carts are kept in the database: set {}",
            config::DATABASE_URL_ENV
        )
    })?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(url)
        .await
        .context("cannot connect to the database")?;
    let station = weavesignal_model::ensure_station(&pool, &station)
        .await
        .context("cannot apply the migrations")?;
    config.carts = carts::station_config(config.carts, &pool, station.id)
        .await
        .context("cannot read the station's cart loudness")?;
    let hub = hub::Hub::new(
        &station.name,
        studio::Studio::default(),
        desk::DeskClient::new(None),
        None,
        std::time::Duration::from_millis(250),
        carts::CartsLink::new(config.carts.clone(), Some((pool, station.id))),
    );
    hub.reload_carts().await?;
    Ok(hub.load_pack(dir).await?)
}

/// LiveKit's SIP API for the phone line's trunk, when LiveKit's secret is set.
fn sip_api(config: &Config) -> Option<std::sync::Arc<dyn phone::sync::SipApi>> {
    let secret = config.livekit_secret.clone()?;
    Some(std::sync::Arc::new(phone::sync::Twirp {
        api_url: config.room.api_url.clone(),
        keys: weavesignal_proto::Keys {
            api_key: config.room.api_key.clone(),
            api_secret: secret,
        },
    }))
}

/// Run the control plane until SIGINT or SIGTERM.
pub async fn serve(mut config: Config) -> anyhow::Result<()> {
    let listener = bind(&config).await?;
    let mut station = config.station()?;

    let db = match &config.database_url {
        None => {
            tracing::warn!(
                "no database configured ({}); running without one",
                config::DATABASE_URL_ENV
            );
            None
        }
        Some(url) => {
            let pool = sqlx::postgres::PgPoolOptions::new()
                .max_connections(8)
                .connect(url)
                .await
                .context("cannot connect to the database")?;
            station = weavesignal_model::ensure_station(&pool, &station)
                .await
                .context("cannot apply the migrations")?;
            tracing::info!("database migrated");
            config.carts = carts::station_config(config.carts, &pool, station.id)
                .await
                .context("cannot read the station's cart loudness")?;
            tracing::info!(
                lufs = config.carts.target(),
                "carts are brought to this loudness"
            );
            Some(pool)
        }
    };

    let addr = listener.local_addr()?;
    tracing::info!(%addr, station_id = %station.id, station = %station.name, "control plane listening");
    let room = room_state(&config);
    if room.is_none() {
        tracing::warn!(
            "LiveKit's secret is not set ({}); room tokens are off",
            config::LIVEKIT_SECRET_ENV
        );
    }
    let room_admin = config.livekit_secret.clone().map(|secret| hub::RoomAdmin {
        api_url: config.room.api_url.clone(),
        room: config.room.name.clone(),
        keys: weavesignal_proto::Keys {
            api_key: config.room.api_key.clone(),
            api_secret: secret,
        },
    });
    let mut studio = studio::Studio::new(&config.studio.show, config.studio.rundown.clone());
    if config.studio.listener_delay_ms_is_overridden() {
        tracing::warn!(
            "`studio.listener_delay_ms` is ignored: `studio.player_allowance_ms` \
             is set and says the same thing in parts"
        );
    }
    studio.set_listener_path(config.studio.listener_path());
    // Words a caller would read with a `{word}` left in (issue #26's `{presenter}` misspelt):
    // warned, not refused, so words a station already runs with keep working.
    let unknown = join::unknown_placeholders(&config.join.consent_text);
    if !unknown.is_empty() {
        tracing::warn!(
            unknown = %unknown.join(" "),
            known = %join::CONSENT_PLACEHOLDERS.join(" "),
            "`join.consent_text` has fill-ins the control plane does not know; callers read them as written"
        );
    }
    // Viewers are served by more than this server when steering has edges, or when the
    // player's HLS is on another address, an edge or a CDN (issue 4).
    studio.set_edges(config.steering.enabled() || web::hls_elsewhere(&config.join.hls_url));
    for b in &config.studio.banned {
        studio.ban(
            &b.identity,
            studio::Ban {
                date: b.date.clone(),
                reason: b.reason.clone(),
                chat: false,
            },
        );
    }
    // Carts sound in the desk (ADR-0117); the desk link fires them.
    let carts = carts::CartsLink::new(
        config.carts.clone(),
        db.clone().map(|pool| (pool, station.id)),
    );
    let hub = hub::Hub::new(
        &station.name,
        studio,
        desk::DeskClient::new(config.desk.socket.as_deref()),
        room_admin,
        std::time::Duration::from_millis(config.desk.poll_ms),
        carts,
    );
    // The telephone line (17f): only when it is on and a trunk is set.
    if config.phone.on() {
        let keys = config.api_key.as_ref().map(|k| k.phone_ban_keys());
        if keys.is_none() {
            tracing::warn!(
                "the phone line is on but no key is set to make ban keys with: it takes no calls"
            );
        }
        // The shipped recordings, from the image into the folder the desk plays from.
        if let Err(e) =
            phone::words::install_shipped(&config.phone.defaults_dir, &config.phone.words_dir)
        {
            tracing::warn!(error = %format!("{e:#}"), "cannot copy the shipped phone words");
        }
        // Both shipped voices: an admin may switch between them from the studio.
        let default_present = phone::words::SHIPPED
            .iter()
            .all(|f| config.phone.words_dir.join(f).is_file());
        let line = phone::line::Line::new(config.phone.clone(), keys);
        // The station's own recording of the words is not read yet (its upload is a later
        // step), so today's browser words are not needed: only the default or no words play.
        line.set_context(phone::line::Context {
            call_in_open: config.join.call_in,
            consent_today: String::new(),
            station_recording: None,
            default_present,
            settings: Default::default(),
        });
        if let Some(c) = line.closed(&phone::line::Line::moment(
            &line.context(),
            &phone::limits::Bans::default(),
            0,
        )) {
            tracing::warn!(why = ?c, "the phone line is on but closed");
        }
        let line = std::sync::Arc::new(line);
        // The trunk and dispatch rule in LiveKit (1.2.1): without them every call is refused.
        match sip_api(&config) {
            Some(api) => {
                let password = std::env::var(phone::config::TRUNK_PASSWORD_ENV).ok();
                let wanted = phone::sync::Wanted::from_config(
                    &config.phone,
                    &config.room.name,
                    password.as_deref(),
                );
                phone::sync::spawn(api, Some(wanted), Some(line.trunk.clone()));
            }
            None => tracing::error!(
                "the phone line is on but LiveKit's secret is not set: its trunk cannot be made, and no call reaches the line"
            ),
        }
        let _ = hub.phone.set(line);
    } else if let Some(api) = sip_api(&config) {
        // The line off: this station's trunk and rule, if an earlier run made them, are deleted
        // once, quietly (a station without the line has no SIP API to ask).
        phone::sync::spawn(api, None, None);
    }
    if let Some(pool) = &db {
        let now = i64::try_from(hub::now_ms()).unwrap_or(i64::MAX);
        match weavesignal_model::phone::bans(pool, station.id, now).await {
            Ok(rows) => hub.with_studio(|s, _| {
                *s.phone_bans_mut() = phone::limits::Bans::from_rows(
                    rows.into_iter().map(phone::limits::PhoneBan::from_record),
                );
            }),
            Err(e) => tracing::error!(error = %e, "cannot read the phone line's bans"),
        }
    }
    hub.spawn_poller();
    hub.start_carts().await;
    // Play-through (1.4): the playlist on the desk follows a row that runs out.
    hub.spawn_play_through();
    // The rehearsal studio (1.3.0): a second desk link, beside the hub's and never through it.
    let store = match &db {
        Some(pool) => rehearsal::Store::Db {
            pool: pool.clone(),
            station: station.id,
        },
        None => rehearsal::Store::None,
    };
    rehearsal::start(&hub, &config, store).await;
    if config.publishing.listen_public && config.publishing.public_url.trim().is_empty() {
        tracing::warn!(
            "publishing.listen_public is on but publishing.public_url is empty: Listen uses the station's own address"
        );
    }
    onair_api::LIBRARY_UPLOAD_MB.store(
        config.playout.library_max_upload_mb,
        std::sync::atomic::Ordering::Relaxed,
    );
    // What an upload interrupted by a crash or a restart left behind (1.5), in the library and
    // among the published episodes.
    upload::sweep(&config.playout.library_dir);
    upload::sweep(&config.publishing.episodes_dir);
    upload::MIN_FREE_MB.store(
        config.playout.library_min_free_mb,
        std::sync::atomic::Ordering::Relaxed,
    );
    // The station's one time zone (review 0025, S1): the one set in the studio's settings, or
    // until someone sets one, `publishing.zone`. Before the playout layer starts, which reads
    // the settings too.
    hub.zone.set(&config.publishing.zone);
    hub.zone.set_file(&config.publishing.zone);
    if let Some(pool) = &db {
        match weavesignal_model::playout::seed_time_zone(pool, station.id, &config.publishing.zone)
            .await
        {
            Ok(zone) => {
                if zone != config.publishing.zone {
                    tracing::info!(
                        zone = %zone,
                        configured = %config.publishing.zone,
                        "the station's time zone is the one set in the studio's settings, not `publishing.zone`"
                    );
                }
                hub.zone.set(&zone);
            }
            Err(e) => tracing::error!(error = %e, "cannot read the station's time zone"),
        }
        // Episodes made before rules (release 1.0.4) learn which rule date they fill: once, now
        // that the zone is settled.
        match weavesignal_model::ruleplan::backfill_occurrences(pool, &hub.zone.get()).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(episodes = n, "episodes given the rule date they fill"),
            Err(e) => tracing::error!(error = %e, "cannot give episodes the rule date they fill"),
        }
    }
    // The playout layer (M4): automation, the per-play log, audience, the logger, now playing.
    match (&db, config.playout.socket.as_deref()) {
        (Some(pool), Some(socket)) => {
            let links = onair::Links {
                playout: playout::PlayoutClient::new(Some(socket)),
                listeners: playout::PlayoutClient::new(config.playout.listeners_socket.as_deref()),
                status_url: format!(
                    "http://{}/status.json",
                    SocketAddr::new(config.listen.internal, config.ports.get("listeners"))
                ),
                library_dir: config.playout.library_dir.clone(),
                // The logger writes into retention's recordings directory, which the sweeper
                // deletes from (the listener process's `logger.dir`).
                logger_dir: config.retention.recordings_dir.join(onair::LOGGER_SUBDIR),
                listener_delay: std::time::Duration::from_millis(
                    config.studio.listener_path().total_ms(),
                ),
                library_lufs: config.playout.library_lufs,
                library_max_seconds: config.playout.library_max_seconds,
                library_min_free_mb: config.playout.library_min_free_mb,
                listen_base: config.publishing.listen_base(),
            };
            onair::OnAir::new(station.id, pool.clone(), links, &hub).spawn(&hub);
        }
        _ => {
            tracing::warn!(
                "automation, the per-play log, audience counts and the logger need the database and playout's socket"
            );
            // The desk's Listeners panel needs only the listener process: count for it anyway,
            // and say plainly in the view when it cannot be reached (ADR-0272).
            onair::spawn_audience_counter(
                &hub,
                format!(
                    "http://{}/status.json",
                    SocketAddr::new(config.listen.internal, config.ports.get("listeners"))
                ),
                playout::PlayoutClient::new(config.playout.listeners_socket.as_deref()),
            );
        }
    }
    // Shows, cards and feeds (M8): their own state and routes, merged below.
    // Staff sessions (ADR-0127): one set, shared by every route that checks them.
    let mailer =
        staff::Mailer::from_config(&config, &station.name).map_err(|e| anyhow::anyhow!(e))?;
    if mailer.is_some() {
        tracing::info!("staff sign-in codes by email are on");
    }
    let api = Arc::new(
        api::Api::new(
            db.clone(),
            station.id,
            config.api_key.clone(),
            config.api.clone(),
            config.join.forwarded_for,
        )
        .with_keys(config.keys.clone()),
    );
    let staff = Arc::new(
        staff::Staff::new(db.clone())
            .with_mailer(mailer)
            .with_api(api),
    );
    // Keyed shows (1.3.2): the origin carries keyed streams from the listener process on
    // loopback, and the driver keeps playout's public gate on the schedule.
    let _ = staff.api.access.listeners_addr.set(SocketAddr::new(
        config.listen.internal,
        config.ports.get("listeners"),
    ));
    if let (Some(pool), Some(socket)) = (&db, config.playout.socket.as_deref()) {
        keyed::Driver {
            station: station.id,
            db: pool.clone(),
            playout: playout::PlayoutClient::new(Some(socket)),
            listeners: playout::PlayoutClient::new(config.playout.listeners_socket.as_deref()),
            window_file: Some(keyed::window_file(socket)),
            hub: Arc::downgrade(&hub),
            live: staff.api.access.live.clone(),
            base: config.keys.margins(),
        }
        .spawn();
    }
    let restored_tokens = staff.api.restore().await;
    if restored_tokens > 0 {
        tracing::info!(
            tokens = restored_tokens,
            "API tokens read back from the database"
        );
    }
    if staff.api.key().is_none() {
        tracing::warn!(
            "API tokens and webhooks are off: set {} (or the station key, {})",
            apikey::ApiKey::ENV,
            config::ADMIN_TOKEN_ENV
        );
    } else if std::env::var(apikey::ApiKey::ENV).map_or(true, |v| v.trim().is_empty()) {
        // ADR-0202: a station installed before every route made a key keeps working on the
        // derived one, and is told why it should set its own.
        tracing::warn!(
            "API tokens use a key derived from the station key ({}): rotating that revokes them; \
             set {} to keep them across a rotation (setting it revokes the tokens made until now)",
            config::ADMIN_TOKEN_ENV,
            apikey::ApiKey::ENV
        );
    }
    // Events out (ADR-0195): the sources watch the hub, playout and the schedule; the worker
    // delivers to webhooks. Neither is in the hub's path.
    events::spawn_sources(&hub, &staff, db.clone(), station.id);
    webhooks::spawn_worker(staff.clone(), webhooks::BACKOFF.to_vec());
    // Keyed shows (1.3.2): keys whose window has passed are announced, old use records pruned.
    access::spawn_sweeper(staff.clone());
    let gate_staff = staff.clone();
    let restored_sessions = staff.restore(station.id).await;
    if restored_sessions > 0 {
        tracing::info!(
            sessions = restored_sessions,
            "staff sessions read back from the database"
        );
    }
    let shows_state = Arc::new(shows::ShowsState {
        station: station.clone(),
        db: db.clone(),
        admin_token: config.admin_token.clone(),
        staff: staff.clone(),
        publishing: config.publishing.clone(),
        zone: hub.zone.clone(),
        live: Some(hub.live.clone()),
        hub: Some(hub.clone()),
        video: Some(config.video.clone()),
    });
    // Published episodes with a caller come down when the time callers agreed to ends (1.5).
    if let Some(pool) = &db {
        podcast::spawn_take_down(
            pool.clone(),
            station.id,
            config.publishing.episodes_dir.clone(),
        );
    }
    // The setup page and the station's look (ADR-0237): what an admin set on the running
    // station is read back now, so the name and the contact in force are right from the first
    // request. The settings file's name is `config.station.name`; the database's `station.name`
    // (returned above) is the one in force.
    hub.live.set_file_name(&config.station()?.name);
    // Hosts' own studios (ADR-0280): the ports the installation publishes win over the rules'.
    hub.sources.set_fixed_ports(sources::FixedPorts {
        icecast: config.ports.given("source_icecast"),
        srt: config.ports.given("source_srt"),
        whip: config.ports.given("source_whip"),
    });
    // WHIP's requests go on to the ingest on loopback (17d).
    hub.sources.set_ingest_whip(config.ports.get("ingest_whip"));
    // The bridge (Phase 17g) on its loopback port; VBAN as the installation allows it, never
    // on Cloudron.
    hub.sources
        .set_bridge_port(config.ports.get("source_bridge"));
    let vban = kit::allowed(
        config.kit.vban,
        std::env::var_os(kit::CLOUDRON_ENV).is_some(),
    );
    if let Err(why) = &vban
        && config.kit.vban
    {
        tracing::warn!("{why}");
    }
    hub.sources.set_vban_allowed(vban);
    let setup_state = Arc::new(setup::SetupState {
        station: station.id,
        db: db.clone(),
        admin_token: config.admin_token.clone(),
        staff: staff.clone(),
        hub: hub.clone(),
        file_contact: config.join.consent_contact.clone(),
        overrides_file: config.setup.overrides_file.clone(),
        stream_auth: config.setup.stream_auth,
        facts: setup::InstallFacts {
            public_url: config.publishing.public_url.clone(),
            stream_url: config.join.stream_url.clone(),
            room_url: config.room.public_url.clone(),
            media_port: config.ports.get("livekit_media"),
            turn_tls_port: config.ports.get("turn_tls"),
            mail: match config.mail.mode {
                config::MailMode::Command => "command",
                config::MailMode::Outbox => "outbox",
                config::MailMode::Off => "off",
            }
            .to_owned(),
            listed: config.web.listed,
            gpu: setup::GpuFacts::from_config(&config.setup),
        },
        stun_in_use: config.join.stun_servers.clone(),
        carts: config.carts.clone(),
        started: std::time::SystemTime::now(),
    });
    setup::restore(&setup_state).await;
    // The pages' front (1.1): `/` is the not-set-up page until the station is set up.
    let live = hub.live.clone();
    let state = Arc::new(app::AppState {
        station,
        db,
        room,
        admin_token: config.admin_token.clone(),
        staff,
        hub,
        join: crate::config::JoinConfig {
            public_url: config
                .publishing
                .public_url
                .trim_end_matches('/')
                .to_owned(),
            ..config.join.clone()
        },
        video: config.video.clone(),
        joins: Default::default(),
        turn_tls_port: config.ports.get("turn_tls"),
        steering: config.steering.clone(),
    });
    // Callers waiting when the control plane stopped keep their consent (M3's known fault).
    let restored = retention::restore_consents(&state).await;
    if restored > 0 {
        tracing::info!(
            callers = restored,
            "callers' consent read back from the database"
        );
    }
    let ended = public::restore_ended_passes(&state).await;
    if ended > 0 {
        tracing::info!(passes = ended, "ended passes read back from the database");
    }
    // The beginner step (ADR-0271), read before the routes are served so a restart does not
    // open the lines at a Solo show; kept in line with the schedule from here on.
    steps::start(state.clone()).await;
    // The post's rule (ADR-0280): who goes on air at a show's post, every second.
    post::start(state.clone());
    let link = Arc::new(retention::RetentionLink {
        recordings_dir: config.retention.recordings_dir.clone(),
        sweep_every: std::time::Duration::from_secs(config.retention.sweep_every_s),
    });
    // The slate's still follows the show on air (ADR-0200).
    video::spawn_slate_still(state.clone());
    // rtmp-out: RTMP out's destinations, kept in the database, to the desk (ADR-0230).
    rtmp::spawn_sync(state.clone());
    kit::spawn_sync(state.clone());
    if let Some(pool) = &state.db {
        retention::warn_at_start(pool, state.station.id).await;
        retention::spawn_sweeper(pool.clone(), state.station.id, link.clone());
    }
    if !config.join.forwarded_for {
        tracing::warn!(
            "call-in counts calls per address only for direct connections; behind the station's proxy set `join.forwarded_for = true`, or only the station-wide limit applies"
        );
    }
    // Content steering among the edges (M7): its own state, routes and health checks.
    let steering_state = Arc::new(
        steering::SteeringState::new(config.steering.clone(), config.admin_token.clone())
            .with_staff(state.staff.clone()),
    );
    steering::spawn_checker(steering_state.clone());
    // The phone line's words (17f): today's, and the station's recording, every half minute.
    phone::api::spawn_refresher(state.clone());
    // The public pages, when a build is configured (M3's known fault: nothing served them).
    let site = match &config.web.dir {
        Some(dir) => {
            let edges: Vec<&str> = if config.steering.enabled() {
                config
                    .steering
                    .edges
                    .iter()
                    .map(|e| e.host.as_str())
                    .collect()
            } else {
                Vec::new()
            };
            let csp = web::csp_with_edges(
                &config.room.public_url,
                &config.join.stream_url,
                &config.join.hls_url,
                &edges,
            );
            let site = web::Site::load_listed(dir, &csp, config.web.listed)
                .with_context(|| format!("cannot serve the public pages from {}", dir.display()))?
                .with_front(live.clone());
            tracing::info!(dir = %dir.display(), files = site.len(), "serving the public pages");
            Some(Arc::new(site))
        }
        None => {
            tracing::info!("no `web.dir`: the public pages are not served here");
            None
        }
    };
    let mut router = app::router(state);
    if let Some(site) = site {
        router = router.fallback(web::fallback(site));
    }
    // The peer's address, for call-in's rate limit.
    let routes = router
        .layer(axum::Extension(link))
        .merge(shows::router(shows_state))
        .merge(setup::router(setup_state))
        .merge(steering::router(steering_state));
    // API tokens, the open routes' CORS and limits (ADR-0195): over every route.
    let service = api::layer(routes, gate_staff)
        // Search engines: unlisted unless the station says otherwise (ADR-0133).
        .layer(axum::middleware::from_fn_with_state(
            config.web.listed,
            web::robots,
        ))
        .into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(shutdown())
        .await?;
    tracing::info!("control plane stopped");
    Ok(())
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = term => {},
    }
}
