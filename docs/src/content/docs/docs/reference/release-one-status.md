---
title: "What release one does, and what it leaves out"
description: "WeaveSignal 1.0.0 to 1.5.0: what each part of release one brings, what is not in it, what each later release added, the known limits, and what was measured. Every 'planned' mark on this site points here."
type: reference
status: draft
last_verified: 2026-11-19
sidebar:
  order: 1
---

WeaveSignal's release one shipped as **1.0.0** on 2026-11-04; **1.0.1** and **1.0.2** on 2026-11-12, **1.0.3** on 2026-11-13, **1.0.4** on 2026-11-15, **1.0.5** on 2026-11-16, **1.1.0** on 2026-11-18, and **1.1.1** on 2026-11-19, add what [Since 1.0.0](#since-100) lists; **1.2.0** on 2026-11-20 adds the list under [In 1.2.0](#in-120); **1.2.1** on 2026-11-22 mends what the first real-kit tries found (its list is in the changelog); **1.3.0** on 2026-11-23 adds the rehearsal studio, Studios as columns in the Schedule tab with optional bookings, and guests who always arrive standing by (its list is in the changelog); **1.3.1** on 2026-11-23 mends what the first tutorial videos found (a way to open the player, a listen-only address for a home network, the delay estimate; its list is in the changelog); **1.3.2** on 2026-11-25 adds keyed shows: a show advertised to everyone and heard or watched only with a key, keys for a person, a group or a program that can be extended, paused, replaced or revoked, and the Keys tab (its list and its limits are in the changelog); **1.3.3** on 2026-11-28 closes the keyed shows' podcast feed gap (a keyed show's episode files are no longer given to people without a key) and adds smaller things (its list is in the changelog); **1.3.4** on 2026-11-29 restarts the listener process when its own stream address stops answering (the fault itself has not been reproduced), brings the public picture back after a restart during a keyed show and mends faults in the studio app (its list is in the changelog); **1.4.0** on 2026-12-01 brings playlists for DJs, an audio engine the project builds with no non-free parts, a chat-ban warning for the screener and fixes to keyed shows and the studio app (its list is in the changelog); **1.5.0** on 2026-12-07 brings a Library tab for the station's music, podcast episodes published from the studio app, music tracks of up to three hours, a personal stream address for each key, and keyed shows' sound through optional extra servers (edges) (its list is in the changelog). It was built in milestones (M1 to M11), each a working slice, and this site was written as each one landed (ADR-0072).
Where a page says **planned**, the feature is not in release one; [Not in release one](#not-in-release-one) says where it stands.

## In release one

| Part | What it brings, as of 2026-11-04 |
|---|---|
| **M1 · On air** | the control plane (Axum, PostgreSQL); room tokens with roles; the desk: a programme and a mix-minus for each person, gates by role, talkback, 32-bit float mixing with a limiter on every mix, the presenter's input chain; SRT to playout with the desk listening; the fixed Liquidsoap 2.5 scripts and `icecast.server`; the Compose bundle; every port a setting with a free-port check |
| **M2 · The studio app** | the desk and the screener, wired to the real desk through the control plane; the keymap, with the dump (`Del Del`), the carts (`F1`–`F6`, `⌃F1`–`⌃F5`) and the picture (`F7`); ON AIR, OPEN, AUTO and PLAYOUT DOWN, with a sentence on every state word ([The state vocabulary](/docs/reference/states/)); every panel named; cue, mute and held talk; the presenter's gate; the cart wall; the profanity delay and Dump; staff sign-in by password or an emailed code; the Schedule tab and its editors; Settings for retention, staff, API tokens and updates; the light and dark theme. The desktop app signs in to a station over https, or plain http on this computer and private networks |
| **M3 · Call-in** | the player with call-in and the invitation page, served by the control plane with their caching and CSP ([The public pages](/docs/reference/public-pages/)); consent to record before any caller token; call-in's challenge, a proof of work in place of a CAPTCHA; each caller in a booth room of their own; a telephone-line sound for callers, on by default; a camera preview before joining when video is on; the single-pass mixer; TURN over TLS, tested on loopback with a browser that blocks WebRTC's UDP, as GrapheneOS's does; calls from a LineageOS phone over LTE and Wi-Fi |
| **M4 · Playout and the schedule** | the listener process holding the mount through playout and desk restarts; library import; automation from clocks with rotation, separation and the US statutory rule; the dead-air fallback with notices; the default loop for an empty fallback folder; the per-play log; listener hours and sessions; the legal logger following retention; now playing, with up-next off for US statutory webcasters; the processing chain (a gain control towards −16 LUFS and a peak limiter); an MP3 compatibility stream, off by default and checked by the Compose bundle test ([Playout](/docs/reference/playout/)); the week grid drawn by Event Calendar (ADR-0185) with the episode, series, show, log and card editors ([Schedule](/docs/reference/surfaces/calendar/)) |
| **M5 · Video** | cameras, the vision mixer, the slate with now playing and a still per show or the station's (ADR-0200), captions, AV1 to CMAF HLS behind the delay, the audio-only toggle, camera thumbnails in the studio app; the video's sound is the desk's while someone is live and playout's otherwise ([Video in the desk](/docs/reference/desk-video/)) |
| **M6 · The chat** | the chat service, accounts with a keyed hash of each address, moderation with statements of reasons and its keys on the Screener tab, the screener's lanes, the legal toolset, retention by jurisdiction, a minimum age that follows the station's jurisdiction (ADR-0148) ([The chat](/docs/reference/chat/), [Moderate the chat](/docs/how-to/moderate-the-chat/)) |
| **M7 · Delivery at scale**, the local parts | content steering in the control plane, with health-checked edges and the steering tag in the playlists ([Content steering](/docs/reference/steering/)); the HLS edge and the audio relay images, the relay reaching the station over TLS ([Edge images](/docs/reference/edge-images/)); two local edges for the Compose bundle; Bunny in the guide ([Put Bunny in front of the station](/docs/how-to/use-bunny/)) |
| **M8 · Shows, cards and feeds** | show cards in the Poster and Slate layouts at three sizes, and the Poster square; seasons that fill in their own episodes; episodes marked live or pre-recorded (a label: no recording is played); corrections to an aired episode, logged; the podcast feed with an Opus alternate |
| **M10 · Packaging** | the studio app's AppImage, `.deb` and `.rpm` for Linux amd64 and its unsigned NSIS installer for Windows, with the signed updater configured at build time, its update screen, the feed's script and the AppImage rollback; `weavesignal.sh` for the Compose bundle, with start at boot on Podman; Quadlets generated from the bundle; the bundler's downloaded tools pinned; the 1.0.0 packages published as the assets of [release v1.0.0 on the Forgejo](https://forgejo.weavesignal.top/WeaveSignal/weavesignal/releases/tag/v1.0.0) and in the updater's tree, with the update feed at `https://weavesignal.top/updates/latest.json`; the server, edge and relay images published, and the Compose bundle's defaults ([Packages and install files](/docs/reference/packages/)) |
| **M10 · Packaging**, the public route | `weavesignal.sh --public`: a Caddy reverse proxy with a certificate for the station's name in front of the bundle, LiveKit's TURN over TLS using it, `forwarded_for` on, the free-port checks ([Publish a station from the Compose bundle](/docs/how-to/publish-with-compose/)). Run on a dedicated public server with a real certificate on 2026-11-03: a real caller called in through it from a phone |
| **M10 · Packaging**, Cloudron | the Cloudron package 1.0.0 (`top.weavesignal.cloudronapp`), amd64, installed from its published image ([Install on Cloudron](/docs/how-to/install-on-cloudron/)); listed on `ca.cloudron.io`, the Cloudron community app store, since 2026-11-04 (ADR-0077) |
| **The public API** | scoped tokens, open read routes for a station's own website, webhooks with signed deliveries, and an OpenAPI description generated from the code ([The API](/docs/reference/api/), [Integrations](/docs/reference/integrations/)) |

## Not in release one

| Part | What is left out |
|---|---|
| **M2**, the rest | a 30-minute show driven from the keyboard alone; the webview tests on Debian and the GNOME runtime; the studio app joining the room itself (ADR-0013); the Chat tab (`⌃4`) (the chat is on the Screener tab, and from 1.1 `⌃4` opens its Room lane; from 1.0.2 the desk's Chat panel has it to read); a fader on the desk's tiles, and a camera picture in them; the banned list from the moderation log, which is still a setting (from 1.4 a caller signed in to the chat on the player page is also checked against the chat's bans as they call, ADR-0304; from 1.3.2 the join and player pages name the schedule's show, the desk's heading does when the `show` setting is empty, and a rundown with no rows of its own shows the show on air and the next to start; the station's own rundown rows are still a setting); a listener delay read from end to end, which is still partly a setting (the parts that can be read are read, from 1.0.2); a screen for webhooks (they are made through the API) |
| **M3**, the rest | a join from a GrapheneOS phone over a real network; WHIP for remote DJs (sound only from OBS in 1.2.0, below); in 1.0.0, the DJ overlap handover (`⇧⏎` showed a note; built since, below) |
| **M4**, the rest | what playout does differently with a pre-recorded episode; studios on shows; in the studio app, restart playout (`⌃R`, built in 1.1 as two presses), restart the encoder and the backup stream (neither is a key from 1.1), playout as slot 6, playout's queue and hard posts, and the listener server's health and the logger on the desk; the screener's listener count |
| **M5**, the rest | Safari's Opus in fMP4 measured on a device; a station's picture encoded on a card through the Compose bundle or the Quadlets (built in 1.2.0; the encoder chain alone was measured on a card on 2026-11-21; below); a still per episode and the slide schedule (a still per show is built); video for callers |
| **M7**, the rest | an edge on another network, with join time and failover in a real hls.js player; steering through Bunny tried against Bunny itself; the hours-long real-network soak of `icecast.server` against Icecast 2.5.0, which decides the listener server (ADR-0011) |
| **M8**, the rest | a step that publishes an episode's words before it airs; opening an episode's recording from the studio app (publishing an aired episode as a podcast episode from the studio app came in 1.5: [Publish an aired episode as a podcast episode](/docs/how-to/publish-a-podcast-episode/)); an episode marked as aired by itself (only **On air now** does it) |
| **M9 · The presenter kit and the Windows server** | moved to release two (ADR-0207): presets, the patchbay, VBAN, and the server on Windows. The studio app's Windows installer stays in release one. In 1.2.0 the kit's station half is built on Compose and the Quadlets (VBAN in and out at the desk, presets, one clock; below); the half on the presenter's own computer and the server on Windows are still out |
| **M10**, the rest | the AppImage's update and rollback run on a real install (the Windows app updated itself from the public feed on Windows 11 in a test virtual machine, 1.0.4 to 1.0.5 on 2026-11-16 and 1.3.0 to 1.3.1 on 2026-11-23) |
| **M11**, the rest | screenshots of every surface from the running app |

## Since 1.0.0

Released in 1.0.1 (2026-11-12):

| Part | What it brings |
|---|---|
| **Avatars in the chat** | each message shows its sender's avatar: one of 72 animals and monsters that come with WeaveSignal (83 KB, MIT), or a picture of their own, which they centre and zoom on the player page and which nobody else sees until staff or a moderator approves it in the screener's Needs you (one nobody decides on in 30 days is deleted, an admin can switch uploads off at once, a listener can report one, and a suspected child-abuse picture is kept as evidence for one named person, ADR-0254, 0255, 0257, 0259, 0260); refusing or removing one sends a statement of reasons; erasure deletes them (ADR-0235; migration 0026; [Choose your avatar](/docs/how-to/choose-your-avatar/), [The chat service](/docs/reference/chat/#avatars)) |
| **Pictures and documents in the chat** | off unless the station turns it on: a trusted chatter attaches a picture (PNG, JPEG, WebP; rewritten at about 1,600 pixels with nothing but its pixels, a PNG for a screenshot, a JPEG for a photograph) or a document (PDF, OpenDocument text or spreadsheet, Markdown, plain text; passed on unchanged, only ever a download), checked by its bytes, not its name; each waits for staff or a moderator in the same queue as avatars, with the same evidence path, 30-day wait and Report this; it goes when its message goes. An approved upload keeps only its clean copy; a suspected-CSAM statement says only "the rules on illegal content" (ADR-0262, ADR-0258; migrations 0031 and 0032; [Share a picture or a document](/docs/how-to/share-a-picture-or-document/), [Review pictures and documents](/docs/how-to/review-pictures-and-documents/), [The chat service](/docs/reference/chat/#pictures-and-documents)) |
| **Install wizards and the station's look** | a page on the website that asks a new station's questions and gives back its settings file, DNS records and commands, in the browser and sending nothing ([Install wizard](/docs/install-wizard/)); a setup page on the station for its admin: the name, the takedown contact, the jurisdiction, and on Cloudron the stream's password; and the station's own accent colour, brand icon and banner on the player and public pages, the colour kept readable in both themes and uploads re-encoded by the station (ADR-0237; [Set up the station and its look](/docs/how-to/set-up-the-station/), [The station's look](/docs/reference/branding/)) |
| **A show's presenter and contact** | a presenter name and a takedown contact for each show; while it is on air the consent words name them first, then the station as the host (ADR-0214, ADR-0215); a DJ's first sign-in asks three short parts, kept as the defaults for them and their show (ADR-0218; [Set up your show](/docs/how-to/set-up-your-show/)) |
| **Icecast out** | the programme sent as MP3 to another Icecast server, such as a DJ's AzuraCast, with the delay and Dump in it (ADR-0226; [Send your programme to AzuraCast](/docs/how-to/send-to-azuracast/)) |
| **RTMP out** | the delayed picture and sound sent to Rumble, Odysee, PeerTube or any RTMP server, as H.264 and AAC or as AV1 and Opus over Enhanced RTMP (ADR-0230; [Send your show to Rumble, Odysee or PeerTube](/docs/how-to/send-to-video-platforms/)) |
| **Calls on a stream from OBS** | a guide for streamers who keep OBS (ADR-0224; [Take calls on a video stream with OBS](/docs/how-to/take-calls-with-obs/)) |
| **Video in the Cloudron package** | `VIDEO` in `weavesignal.env`, off by default, AV1 on the CPU; the app's memory limit is 2 GiB (ADR-0227; [Install on Cloudron](/docs/how-to/install-on-cloudron/#video)) |
| **Open files in the Cloudron package** | the services' open-file limit raised from Cloudron's 1,024 to 65,536, so the listener stream is no longer capped below 1,024 listeners ([Open files and large audiences](/docs/how-to/install-on-cloudron/#open-files-and-large-audiences)) |
| **The one-key DJ handover** | `⇧⏎` puts the next DJ on air beside the presenter, then takes the presenter off; the presenter's seat, with the desk's talk keys and `⌃T`, follows the air to the DJ; an invitation can be made from the desk (ADR-0074, ADR-0231; [Hand over to the next DJ](/docs/how-to/hand-over-to-the-next-dj/)) |
| **`chat:moderate` through the station's address** | an API token with `chat:moderate` switches the chat's modes at `/api/v1/chat/modes` through the station's address: the chat passes it on, and the control plane checks it as on its own routes. In 1.0.0 the chat refused it with 401 ([Integrations](/docs/reference/integrations/#scopes)) |
| **Two MP3 streams, and the listener chooses** | a second MP3 mount beside 1.0.0's, 320 kbit/s by default for music, each off until turned on; 1.0.0's `COMPAT_*` settings are the first, unchanged; the player offers Opus and each MP3 stream that is on, and keeps the listener's choice (ADR-0232; [Playout](/docs/reference/playout/#the-mp3-streams)) |
| **The Opus stream's rate as a setting** | `OPUS_BITRATE`, 64 to 256 kbit/s, 96 by default, still constant bit rate (ADR-0233; [Playout](/docs/reference/playout/#the-opus-streams-rate)) |
| **The chat open during shows only** | `CHAT_HOURS=shows`: posting open while a scheduled episode is on air, and for the station's staff at any time; between shows the player shows the chat read-only and says when the next show starts. `always`, the default, is 1.0.0's (ADR-0234; [The chat service](/docs/reference/chat/#hours)) |
| **The website's sandbox desk** | training scenarios beside the show: running everything alone, a busy queue, the dump, banned before, carts and a bed, playout taking over, a line going bad, and your own microphone |
| **Browser cameras** | a guest's camera from a Chromium browser (AV1) reaches the desk: the images carry the RTP plugin that unpacks it, the join pages send one picture size, the desk asks for a keyframe after a loss and gives cameras a 300 ms jitter buffer (`desk.video_jitter_buffer_ms`). Seen on a station on Cloudron through the desk's picture to an RTMP server; the picture can run up to 0.3 s behind the voices ([Video in the desk](/docs/reference/desk-video/)) |

Released in 1.0.2 (2026-11-12), ADR-0272:

| Part | What it brings |
|---|---|
| **End show** | `⌃⇧E` and the stage's **End show** ask once, then take everyone off air, fade the carts and hand the air to automation when the profanity delay has played out; `POST /api/v1/show/end`, any staff member's ([End the show](/docs/how-to/end-the-show/)) |
| **Hand to automation** | a button under the lamp sets the station's mode to `auto` and back to `live` without the admin-only settings route; `POST /api/v1/playout/mode`, any staff member's |
| **A real listener count** | the Listeners panel counts by mount, and says why when it cannot (the listener process did not answer), also on a station without the playout layer; the view's `audience` gains `by_mount` and `error` |
| **A listener delay that says what it reads** | the profanity delay and the listener process's feed buffer are read live and shown beside the setting that stands for the rest; the line is called an estimate because nothing reads the stream's own hold or a player's buffer; the view's `listener_delay` gains `desk_ms`, `process_ms` and `rest_ms` ([The desk](/docs/reference/surfaces/desk/#deskclock)) |
| **Beginner steps** | a show runs at Solo, Guests, Callers or Full, each adding one kind of person; the studio shows only that step's parts and the station switches the rest off while the show is on air; the step is at the top of the studio, with **Show everything** for a look at the rest; new shows start at Solo and existing ones stay Full; built for 1.0.2 (ADR-0271, ADR-0274; [Choose how much of the studio a show uses](/docs/how-to/choose-a-step/)) |
| **The chat to read, on the desk** | the desk's Chat panel shows the room's last messages at every step, and says when held messages or reports wait for a moderator; built for 1.0.2 |
| **Prepare mode** | a studio window is Live or Preparing; a preparing window sees the live desk but cannot change what is on air (ADR-0276; [Get your show ready while someone else is on air](/docs/how-to/prepare-your-show/)) |
| **A cart wall per show** | a show's own banks beside the station's shared ones; a preparing window edits its own show's banks without touching the live show's (ADR-0276); made and filled from the wall itself from 1.2.1 ([Add your own cart](/docs/how-to/add-your-own-cart/)), or through the API |
| **RTMP presets** | YouTube, Owncast and X beside Rumble, Odysee and PeerTube (Gab is not offered: its live streaming was not open on 2026-11-12), each with its profile; tried live against Owncast, YouTube and X, with Compatible ([Send your show to video platforms](/docs/how-to/send-to-video-platforms/)) |
| **Simple guides** | eleven short guides for people at [/guides/](/guides/) |

Released in 1.0.3 (2026-11-13), a patch:

| Part | What it brings |
|---|---|
| **RTMP presets that save** | a YouTube, Owncast or X destination is saved (1.0.2's database refused them; migration 0035); YouTube and X went live from the test station on 2026-11-12; Gab leaves the forms until its live streaming opens ([Send your show to video platforms](/docs/how-to/send-to-video-platforms/)) |
| **A first episode through the API** | drafting a series' first episode with nothing drafted and no start date takes the slot under way, as the studio app already did |

Released in 1.0.4 (2026-11-15):

| Part | What it brings |
|---|---|
| **New show, guided** (ADR-0278) | once, weekly, monthly, yearly or chosen dates, with skips, moves and an end; the station says each rule back, shows its dates and clashes, offers a clear time, and drafts the first episode; a changed rule moves the drafted episodes. Tried by the operator on the test station (2026-11-13 and 2026-11-15) |
| **Delete show** (ADR-0279) | for a show none of whose episodes has aired |
| **The studio grows with its window** (ADR-0277) | the interface scales above 1920 by 1080, and dialogs fit any window and text size |

Released in 1.0.5 (2026-11-16):

| Part | What it brings |
|---|---|
| **Calendar files** (ADR-0281) | the schedule and each show go out as iCalendar files to subscribe to (**Subscribe…** on the Schedule tab and in a show's Details), and a calendar file from another system comes in as new shows (**Import a calendar…**, with a pasted path or a dropped file); a show the station already has is marked **Already on the station** ([Calendar files](/docs/reference/calendar-files/)) |
| **The week's clashes folded, a Day view and a show's Dates** | clashing shows fold in the week, each a tab you can see and press; a Day view with a lane for each clashing show (keys `D` and `W`, ADR-0283); a list of shows, each opening at its Dates: skip, move, draft or put back one date, with Undo |
| **Several stations in one studio app** (ADR-0285, ADR-0287) | the station's name in the frame is the button that lists the stations this computer keeps; each has its own address, sign-in and key; `⌃⇧S` opens the list, and leaving a station on air is asked first ([Work with several stations](/docs/how-to/work-with-several-stations/)) |
| **The public JSON routes on Cloudron** (ADR-0282) | `/api/v1/public/station`, `/schedule` and `/episodes` (and the calendar files) answer on a Cloudron station's public domain, GET only, as on the Compose edge |
| **A window that fits a small screen** | the studio app opens maximised where a screen is small (a 1366 by 768 laptop holds it), and the root text no longer jumps on large screens (ADR-0286) |

Released in 1.1.0 (2026-11-18):

| Part | What it brings |
|---|---|
| **Hosts in their own studios** (ADR-0280, ADR-0284) | a host sends their show from their own software over Icecast (MP3, AAC, Opus, Vorbis, FLAC) or SRT (encrypted with the key), with a show key made in **Settings › Own studios**; outside the show's time it is a private test, in it the source stands by on the desk, levelled, until put on air; the station keeps the addresses of connections 30 days. Two ports, off until set: `SOURCE_ICECAST_PORT` and `SOURCE_SRT_PORT` ([Set up a host in their own studio](/docs/how-to/set-up-a-host-in-their-own-studio/)) |
| **The schedule hands over at the post** | with automation holding the air, the next host standing by goes on air at the post, to the second; a late host is counted in; a DJ on air keeps the air for a grace, then the schedule hands over (a producer or an admin can hold it); a lost link is covered by automation, its place kept and returned to; the moves cross over in 2 s |
| **The monitor link** | a page for each host, opened by a link that carries its secret: a lamp with the station's sentence, counts on the station's clock, the station without the host's own voice (also while the host stands by or is OPEN), and Go on air now, Not yet, Cue, the handover, End my show and Dump ([Use your monitor link](/docs/how-to/use-your-monitor-link/)) |
| **The desk's counts and a quieter join** | every count turns amber in its last 30 seconds and red in its last 10; **Leave** on your own tile; **Hand to automation** as wide as the lamp; the join offer is one quiet line while a host has the air; the listener delay shown as its parts, with the audience's scope (issue 17) |
| **Keys** (ADR-0289, issue 9) | `⌃R` twice restarts playout (`POST /api/v1/playout/restart`); `⌃4` opens the Screener's Room lane; `⌃⇧R` and `⌃⇧B` are no longer keys ([The keymap](/docs/reference/keymap/)) |
| **A show's presenter and Comes from** | the show editor's **Staff account** picks the member of staff who presents a show, from `GET /api/v1/staff/directory` (a producer's and an admin's); **New show** asks **Comes from**: the room, or the host's own studio |
| **The show, the rundown, the banned list and steering as settings** (issue 5) | `STUDIO_*` and `STEERING_*` in `.env` and `weavesignal.env`, so the Compose bundle and the Cloudron package no longer need a file for them ([Set the show, the rundown and the banned list](/docs/how-to/set-the-show/)) |
| **The presenter's gate keeps the end of a word** (issue 16) | the expander holds open for 250 ms (`hold_ms`, 0 to 2000) after the voice falls |
| **A station not set up yet says so** | on its own address the station shows a short page pointing to `/setup/` and the studio app, not the player, until it is named and its setup finished; a station still called Kettle FM whose setup was never finished shows it after the update |

Not in 1.1: the station pulling a host's or a partner's stream, the studio app as a bridge (release two), the listener delay as two settings, and a GPU for the Compose desk (1.2, ADR-0289).

### In 1.2.0

Released 2026-11-20 (the changelog dates it). The part tables below say what was and was not tried.

| Part | What it brings |
|---|---|
| **A partner's stream, pulled** (issue 20) | a show key may hold an address the station opens itself from before the show's time: HTTP or HTTPS audio, HLS, or an SRT listener; it stands by like a host's own studio; addresses inside the station's own network are refused unless allowed; made in the show editor's **Comes from** or through the API (migration 0042; [Pull a partner's stream into a show](/docs/how-to/pull-a-stream/)) |
| **The rota and the handover window** (issue 21) | the next twelve hours' shows with who is down for each and whether they are ready, and a window before each start, five minutes by default, that names the next host and gives them one heads-up (migration 0043; [Follow the rota](/docs/how-to/follow-the-rota/)) |
| **OBS over WHIP** | a host's sound from OBS with their show key, on one UDP port the station answers itself, off by default; OBS's picture is set aside; tried with GStreamer's WHIP client and, on 2026-11-21 on one machine, with a real OBS (33.0.2) on 1.2.0, heard at the desk and on air; not yet from OBS across the internet (migration 0044; [Send from OBS over WHIP](/docs/how-to/send-from-obs-over-whip/)) |
| **The bridge** (issue 22) | the studio app carries a host's software to the station over one connection on 443, so neither end opens a port (migration 0045; [Send through the bridge](/docs/how-to/send-through-the-bridge/)) |
| **The presenter kit's station half** | on Compose and the Quadlets: VBAN in and out at the desk, presets and one clock, with every source following the desk's clock ([Presenter kit](/docs/reference/surfaces/kit/)) |
| **A telephone line** | on Compose and the Quadlets, off until a SIP trunk is set: callers dial a number, hear a few words, press a key and wait in the screener's queue; the station keeps a ban key and the last four digits; not yet tried through a provider's trunk, not yet on Cloudron (migrations 0046, 0047; [Take phone calls](/docs/how-to/take-phone-calls/)) |
| **A GPU for the desk** (issue 8, ADR-0289) | on Compose and the Quadlets an NVIDIA card handed to the desk by its CDI name, found by `weavesignal.sh` or set with `GPU=nvidia`; `VIDEO_ENCODER` on every route; Cloudron has none; the encoder measured on one card (an RTX 5090) with 1.2.0 on 2026-11-21, real time at every rung with no Xid; a whole show on a card has not been ([Use a GPU for video](/docs/how-to/use-a-gpu-for-video/)) |
| **No outside STUN server** (ADR-0290) | the desk, LiveKit and the join pages ask none unless the station names one in `STUN_SERVERS` or the install wizard's chooser ([Choose a STUN server](/docs/how-to/choose-a-stun-server/)) |
| **The consent words as a setting** (issue 26) | `CONSENT_TEXT` on every route, with a `{presenter}` fill-in ([The consent words](/docs/reference/public-pages/#the-consent-words)) |
| **Congestion control as a setting** | `CONGESTION_CONTROL` (`gcc`, `homegrown`, `disabled`) on every route ([Settings](/docs/reference/settings/#desktoml)) |
| **The desk at 1,440 by 900** | End show and Dump apart, a notice always in view in one column, and a compact Picture and Callers ([Desk](/docs/reference/surfaces/desk/)) |

How a host's sound gets in, all six ways side by side: [Ways in for a host's sound](/docs/reference/ways-in/).

Not in 1.3: the macOS studio app (none is planned, ADR-0295); TURN for guests reaching it over IPv6 (issue 11, waiting on LiveKit); a host's own picture passed through; the presenter kit on the presenter's own computer; the telephone line on Cloudron. The rehearsal studio beside the live one and Studios as columns in the Schedule tab (issues 23 and 24) came in 1.3.0 ([The rehearsal studio](/docs/reference/rehearsal-studio/)).

## Decisions that changed release one

| Decision | What it changed |
|---|---|
| ADR-0206 | The software is called WeaveSignal; everything was renamed before the first public release |
| ADR-0207 | The presenter kit and the Windows server move to release two; the studio app's unsigned Windows installer stays |
| ADR-0208 | The two-person test (G0) stands on a one-person run: two guests on different networks, one a phone on LTE and the other relayed through TURN, for ten minutes. Two people's conversation by ear over two real networks is not proved |

## Known limits

| Limit | What to do |
|---|---|
| The desk's congestion control (`rtpgccbwe`, since 1.0.1) sees only the desk's own link, and each voice goes out at a set bitrate | Nothing yet. A guest on a poor link may hear more loss than a browser-to-browser call would give |
| LiveKit's built-in TURN refuses clients that reach it over IPv6 (an allocation error, 508; reported upstream as LiveKit issue 5131) | Give the TURN name an A record and no AAAA record (ADR-0217). On Cloudron the TURN name is the app's own domain, and Cloudron's install waits for an AAAA record on every name: add it for the install and delete it after, on a domain with manual DNS ([IPv6 and TURN](/docs/how-to/install-on-cloudron/#ipv6-and-turn)) |
| Up to 1.1.1 a station asks outside STUN servers for addresses: the desk uses Google's by default; LiveKit asks Twilio's and Google's for its public address at start when `NODE_IP` is empty; and browsers joining the room are given those servers when no STUN or UDP TURN is configured, so they would see a guest's address. This holds on Cloudron, Compose and Quadlets | Setting `NODE_IP` stops LiveKit's own lookup. From 1.2.0 a station contacts no STUN server unless `STUN_SERVERS` names one (ADR-0290): LiveKit's address is `NODE_IP` or the A record of the station's domain, the desk sets none, and the pages drop the servers LiveKit sends ([STUN servers](/docs/reference/packages/#stun-servers)) |
| A busy shared server starves the listener stream: on a host at load 9–22 on 12 cores, a 3 s feed cushion filled to its 10 s cap | Run a station on a server of its own. On a dedicated 4-vCPU server the default 0.5 s cushion held ([Memory and CPU](/docs/reference/resources/)) |
| `weavesignal.sh` refuses `podman-compose`: it ignores the top-level `configs` that carry every service's settings | Use Docker Compose, or Podman with the docker-compose provider ([Install a station with weavesignal.sh](/docs/how-to/install-with-weavesignal-sh/)) |
| Firefox for Android cannot use the microphone until Android allows it | In Android's settings, allow Firefox's microphone permission; the call page says when the microphone was refused |
| The station's own player following content steering to an edge has not been tried in a browser: 1.0.1's CSP allows the edges' hosts (1.0.0's allowed only the station and `join.hls_url`) | Try it against your edges before relying on it, or point `join.hls_url` at one CDN address ([Put Bunny in front of the station](/docs/how-to/use-bunny/#send-viewers-to-bunny)) |
| In 1.0.5 the desk's show heading, rundown and banned list come from `[studio]`, which the Compose bundle cannot set: it writes the control plane's settings without that section, and has no place for the station's own file | From 1.1 the Compose bundle and the Cloudron package take them from `STUDIO_*` lines, and steering from `STEERING_*` ([Set the show, the rundown and the banned list](/docs/how-to/set-the-show/)). In 1.0.5 on Compose the desk says *No show set*; on Cloudron (from 1.0.1) put them in `/app/data/station.toml`; with the Quadlets, edit the generated file |
| The studio app's Linux webview has no WebRTC | Presenters and guests join the room from a browser; the studio app drives the desk |
| The Windows installer is unsigned | Edge holds the download and SmartScreen may stop it the first time; run on Windows 11 on 2026-11-15 ([Install the studio app on Windows](/docs/how-to/install-studio-windows/)) |
| The Cloudron package 1.0.0 runs with Cloudron's soft limit of 1,024 open files, so its listener stream takes fewer than 1,024 listeners | Update to 1.0.1, which raises it to 65,536 ([Open files and large audiences](/docs/how-to/install-on-cloudron/#open-files-and-large-audiences)) |
| RTMP out has been tried from a Cloudron station only, against Owncast (2026-11-11), and YouTube and X over RTMPS (2026-11-12), all with Compatible; Rumble, Odysee, Enhanced RTMP (Open) against a platform that takes it, NVENC's H.264 and a station that is not on Cloudron are not tried | Send a short test stream with a test key before the first show ([What has been tried](/docs/how-to/send-to-video-platforms/#what-has-been-tried)) |
| Icecast out has been tested against Icecast 2.5, not against an AzuraCast itself | Try it with **Always** before the first show ([What has been tried](/docs/how-to/send-to-azuracast/#what-has-been-tried)) |

## Measured

| What | Figure | Where |
|---|---|---|
| A guest's mix-minus after the voice | 69–77 ms (median) | M1, loopback |
| A person's own voice in their headphones | 105 to 110 dB down | M1, loopback |
| A caller's return, concealed by the receiver | 29.8 % before the fix of 2026-11-03 (32.3 % over the internet), 0.0 % after; WebRTC `getStats` on the receiver | the local stack, and a public station |
| A caller's return level | about −23 LUFS, against the stream's −16; the call page tells callers to turn the call's volume up (ADR-0205) | the Compose stack |
| The listener stream's feed cushion, 0.5 s set | 0.20–0.38 s over 24 hours, no container restarted | a dedicated 4-vCPU public server |
| A station unattended for 24 hours (M4) | no container restarted, no error in playout, the listener process, the desk or the chat; memory flat (playout 248 MB, the listener process 160 MB); the public stream playing at the end | a dedicated 4-vCPU public server, 2026-11-03 to 11-04 |
| The same, 3 s set | median 8.5 s, at most 10.0 s (its cap) | a heavily shared server |
| The playout chain unattended | 5 hours with no dropout; 2 hours at a 0.5 s cushion with no underrun | the Compose stack on a workstation |
| A server's port, measured outward | 3.4 Gbit/s to London, 4.4 Gbit/s to Amsterdam; iperf3, 8 streams for 10 s, not a sustained hour ([A large audience on one server](/docs/reference/resources/#a-large-audience-on-one-server)) | a 12-core server in London, 2026-11-06 |
| A Cloudron station just after start | 383 MB, against a 6 GB limit (package 1.0.0, video off) | the same server, 2026-11-06 |
| Two guests, one a phone on LTE, one through TURN over TLS | no echo in 150 trials; round trip median 501 ms with no VPN in the path (about 1 s through two VPNs and a loaded host) | G0's one-person run (ADR-0208) |

A caller's return was choppy until 2026-11-03: the desk stamped each block it sent with the clock at the moment it was encoded, so the timestamps stepped unevenly and receivers concealed a gap at nearly every packet.
Each block is now stamped from its place in the mix.
