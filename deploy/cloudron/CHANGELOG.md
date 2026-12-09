<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
# Changelog

[1.5.0]

- **A security fix: please update.** A library the station and the studio app use to read data (serde_json) had two faults: specially made data could crash the part reading it, or alter what it passed on (RUSTSEC-2026-0649 and -0650). 1.4.0 and earlier carry them. We found no way for someone who is not signed in to reach either, and have not shown that there is none.
- **A Library tab in the studio app (Ctrl+7), and podcast episodes published from the Schedule tab.** Admins and producers add the music the station plays when no show is on air, listen to it, rename it, switch it off and delete it; an admin chooses which categories play between shows. An aired episode can be published as a podcast episode from the finished MP3 or M4A; if a caller is heard, the app takes it down by itself when the time callers agreed to ends. Stations that play no music between shows and have no podcasts can ignore both. Update the studio app to get the screens.
- **A personal stream address for each key.** For keyed shows (shows only key holders can hear or watch): staff can give a key an address to paste into a radio app, a smart speaker or a car, which plays the keyed show on now and stops when the key is revoked, paused or ended. Stations without keyed shows can ignore it.
- **Music tracks of up to 3 hours and 700 MB** (99 MB on Cloudron, see below) (it was 30 minutes and 200 MB). The app converts a long file a piece at a time and refuses one that would leave less than 1 GB free. Podcast episodes can be 3 hours too: 700 MB as an MP3, 200 MB as an M4A.
- A keyed show can have a slate of its own: one of your carts, which the public hears on a loop while the show is on.
- If the server holds playout up for up to 10 seconds while someone is live, listeners hear silence for that moment and the desk stays on the air (before, 5 seconds ended the live show).
- Keyed shows' sound can also go out through edges (optional extra servers you run to take listeners' load off the app), with the 1.5.0 edge images. If you run no edges, ignore this.
- Screeners no longer see the music library's list. The Schedule tab's toolbar stays on one line before a time zone is chosen.
- A studio app opened while the station was away now shows its Keys and Library tabs once it connects (before, only after a restart).
- The listener stream's process uses about 90 MiB less memory and grows far less over the hours.
- **On Cloudron, uploads are limited by Cloudron itself:** a file over 99 MB is refused, and one the station takes more than about a minute to check fails (a one-hour MP3 does on a busy server). Opus files are the slowest to check: on our busy test server a 27-second Opus file took 37 seconds and a one-minute one failed, so on Cloudron convert Opus files to FLAC or MP3 before adding them. Short MP3, FLAC and WAV files work. Opus files longer than about 45 minutes cannot be added on any install: convert them to FLAC or MP3 first (to be fixed in 1.6). Listen's sound and a key's stream address were tried on a Cloudron test station and work through the package; playing in the studio app against a Cloudron station was not tried, so please report it if it does not.
- The database changes: you cannot simply go back to 1.4.0. Cloudron backs the app up before an update; to go back, restore that backup.
- No port changes, nothing to set. Update the studio app too; it offers the update itself.

[1.4.0]

- **Playlists for DJs.** Put a running order of your carts on the desk and press F8 for each track; it can also play on by itself within your show's time. If you do not play music this way, nothing changes. Update the studio app to get the screens.
- **The audio engine is now built by the project, with no non-free parts.** Earlier versions of this package, 1.0.0 to 1.3.4, carried the Liquidsoap package its authors publish, whose FFmpeg is built with fdk-aac and marked "nonfree and unredistributable". Nothing to do beyond updating.
- The screener sees when a caller signed in to the chat is banned there. It warns only.
- Admins, producers and presenters can edit the chat's blocked words in Settings.
- Settings changed in the studio can be put back to the settings file's value (admins).
- A pull from an SRT source can use a passphrase.
- Keyed shows (shows only key holders can hear or watch): a warning when one runs over; a key holder can no longer hear the start of the next one; old picture files are not served without a key.
- The studio app notices a quiet network and no longer says Connected when it is not.
- The database changes: you cannot simply go back to 1.3.4. Cloudron backs the app up before an update; to go back, restore that backup. 
- For about 10 seconds after the app starts or restarts, a new listener is connected but hears nothing yet. Nothing to do.
- No port changes. Update the studio app too; it offers the update itself.

[1.3.4]

- **A stream address that stops answering is meant to mend itself.** For every station. Since 1.3.2 an address people listen on could stop answering ("404") until the app was restarted. The app now notices this after about 90 seconds and restarts its listening part: every listener is disconnected for up to about a minute. At most once every 30 minutes and three times a day. The cause is not known and the fault itself has not been reproduced, so this is not proved to cure it. Nothing to do. If the log says `RESTARTING THE LISTENER PROCESS`, please report it.
- **With video on, the public picture comes back after a restart during a keyed show** (a show only people with a key can watch), an update included. Before, it stayed refused until the next restart. Video is off as installed: if you never turned it on, ignore this. Updating still interrupts a show that is on.
- **Studio app on Windows: removing it with *Delete the application data* ticked now removes the saved sign-ins too.** This matters on a shared computer or one you give away. It works once the studio app is 1.3.4: update it first, because an older version's uninstaller leaves them. Linux users can ignore it.
- **Studio app:** no more false fault warnings in the first seconds after it starts (it says *Connecting*), and missing spaces are back.
- If only a keyed show's stream stops answering, the restart waits until nobody is listening: at most 30 minutes for the one the player uses, and as long as it takes for the keyed MP3.
- The first-run text now counts all three ports for hosts who send from their own software. Only needed if you use that.
- To turn the restart off (the log line stays), set `LISTENERS_WATCHDOG=false` in `/app/data/weavesignal.env` and restart the app. The update adds that line, set to `true`.
- No database change, no port changes. Update the studio app too; it offers the update itself.

[1.3.3]

- **Fixed: a keyed show's episode files could be fetched without a key.** In 1.3.2 the podcast feed, the public episode list and `/media/episodes/` did not look at a show's key rule. While a show is kept for people with a key, its feed now lists no episode and its files answer 404. What was downloaded before cannot be called back.
- **`/media/episodes/` serves only a file an episode names.** A file you link to from elsewhere must be attached to an episode.
- **Fixed: the player's Pause button with video on**: it stayed Pause and did nothing until the page was reloaded.
- **A microphone chooser** on the invitation page and the player's call-in, and clearer words on `/join/` opened without an invitation.
- **Studio:** the tick **Keyed show** means a key is needed now; **Start now** in the DJ's setup; **Picture, with its sound** is no longer offered for new keys (existing ones keep working); the version is drawn in the narrowest window.
- **Carts on a new installation play at -16 LUFS.** Yours keep their level; `weavesignal.env` gains an empty `CARTS_LOUDNESS_LUFS=` line.
- A quieter playout log. The redeem answer no longer carries a key's label.
- **Migration 0073** runs at the first start. No port changes.
- **Only if you set up your own extra video servers** (the optional `weavesignal-edge` image, which takes viewers' load off the station; the Cloudron app does not include one): update them to 1.3.3. The 1.3.2 one could not connect to a station using some current HTTPS certificates, some from Let's Encrypt among them, and showed an error instead of video. If you never set one up, there is nothing to do.
- **Known limit:** a stream address can stop answering (404) and stay stopped until the app is restarted, as seen with 1.3.2; the cause is not known. After an update, open each stream address once.
- **With video on and keyed shows:** update while no keyed show is on (automatic updates included); if one was on, restart the app once after it ends.

[1.3.2]

- **Keyed shows**: a show advertised to everyone and heard or watched only with a key. Tick **Keyed show** wherever a show is in the studio app (the Schedule's list, a show's pane, New show, **New keyed show**).
- **The Keys tab** (`⌃6`, a producer's and an admin's): make a key for a person, a group or a program, for sound, picture or both, with a start and an end and limits on devices, listens and people; send it as a link, the key itself or a QR code; change, extend, pause, replace or revoke it later. **Make many** gives each person their own key, with a leak report and **Find a key**.
- **Everyone else hears the slate** while a keyed show is on: the station's fallback music, or the loop WeaveSignal ships when the fallback folder is empty. The public picture and RTMP out are held back, and now playing names only the show. The player has a key box, **Lost your key?** and **Can't hear the show?**.
- **Limits:** key holders hear the show about 13 s after playout plays it; a keyed show stays keyed until its slot ends, so an overrun is public; a key keeps a whole show, not one episode; radio apps cannot take a key yet.
- The desk names the show the schedule has on air, and the player says **Listen or watch live** where the station sends a picture.
- **Migrations 0071 and 0072** run at the first start. No new setting and no port change: keyed shows are on, and the package keeps its own token key. Update the studio app too: 1.3.1 has no Keys tab.

[1.3.1]

- **Listen on a phone or another computer at home**: the Compose installer's `--lan` mode opens only the player and the stream to one address of your own network. (A Cloudron app is already reachable; this is for Compose.)
- **The studio app can open the player** (Open the player, Copy link) and says in its first minute that the app makes no sound. **The desk's estimate of the listeners' delay now counts a player's 3 s allowance** (a cart was heard 23 to 24 s after the press against an estimate of about 21 s).
- **The Playout panel says *Cart on the air*** while a cart sounds with nobody live; the Listeners block gives its room back; a station-key sign-in is told where to speak from; the first staff account starts as Admin; a one-time notice says the default pack has new sounds.
- **The player leaves the chat out** where the station has no chat at this address, and says calling needs HTTPS on a page that is not a secure context.
- **A rehearsal**: each person has a strip kept by the station, a person can be taken out alone (`POST /api/v1/rehearsal/remove`), a link opened after the move says it goes nowhere, a moved pass names its show, and a page that reloads knows whether it is standing by.
- **The bridge waits about 30 seconds** before trying again at a station that refuses what it sends.
- **The installer checks Podman first** (compose provider and API socket) and says what to do on Bazzite.
- No new setting and no new migration.

[1.3.0]

- **A rehearsal studio**: a second desk that has no way to the air mixes a room of its own for one show at a time. A presenter, producer or admin opens it, invites guests with rehearsal invitations and rehearses with the desk's keys and the show's carts; nothing said there reaches listeners, recordings, webhooks or the chat. **One press moves the people to the live studio** on the links they already have, standing by.
- **Behaviour change: every guest now arrives standing by at the live desk** (under *Not on air*) until a press puts them on, so a guest's first test words no longer reach the air.
- **Studios as columns in the Schedule tab**, with optional bookings that hold the studio for a show; a booking never overlaps another.
- **New setting `REHEARSAL`**, off by default (`/app/data/weavesignal.env`); it adds the rehearsal desk and opens no port. **Migration 0070** (`rehearsal_session`, `rehearsal_booking`). Video and hosts' own studios are off in the rehearsal desk.

[1.2.1]

- **The phone line answers**: the station makes its own SIP trunk and dispatch rule and checks them every 30 seconds (1.2.0 refused every call).
- **You can make a show on a station that has no public web address.**
- **The bridge panel now says *On air* while a host's source is on air**, where it said *Standing by*.
- **Opus sound inside an MPEG-TS stream is refused straight away**, with a message that names the problem, where it used to stand by in silence.
- **An SRT or Icecast pull no longer freezes under a burst of sound**, and an SRT pull from a libsrt listener is heard.
- **Fifty new default carts**, **Add and Edit a cart**, a **Default pack** action. A station that was installed earlier keeps the carts it has: to get the fifty, go to the Carts tab and press **Default pack…**; the Screener's columns keep the Room on screen at larger text sizes; a phone caller who has left is no longer promised their place back; the consent switch says why it cannot be pressed; Bridge is explained in plain words.
- Settings offers a graphics card hint (steps, no switch on upgrade); a Cloudron app still has no GPU.

[1.2.0]

- **A show can pull a stream**: a partner's Icecast mount, any HTTP or HTTPS audio, an HLS playlist or an SRT listener, opened before the show's time and standing by like a host's own studio. Migration 0042.
- **The rota and the handover window**: the shows of the next twelve hours with who is down for each, and a window before each start (300 s by default) that names the next host and gives them one heads-up. Migration 0043.
- **A host can send from OBS over WHIP**, sound only (OBS's picture is taken and discarded). New optional port `SOURCE_WHIP_PORT` (UDP, 9712), off by default; it needs the public pages domain. Migration 0044.
- **The bridge**: a host's studio app carries their sound to the station over one WebSocket on 443, with no source port. Migration 0045 (its VBAN half is for Compose and the Quadlets only).
- **Video's encoder is a setting**, `VIDEO_ENCODER`, added as `svt`: a Cloudron app has no GPU, so the desk encodes on the CPU with SVT-AV1 (`auto` and `nvenc` fall back to it).
- **No outside STUN server unless you name one** (`STUN_SERVERS`), and **your own consent words** (`CONSENT_TEXT`) in `/app/data/weavesignal.env`.
- **The desk's congestion control is a setting**, `CONGESTION_CONTROL` (`gcc`, the default as before, `homegrown` or `disabled`), added to `/app/data/weavesignal.env`.
- **The studio app** shows the handover window under the desk's clock and the rota on the Schedule tab, makes a show from a stream the station pulls, and has Settings › Bridge; Settings › Presenter kit says VBAN is not offered on Cloudron.
- The desk keeps its controls in view at 1,440 by 900, with a compact Picture and Callers. The phone line (migrations 0046 and 0047) is not on Cloudron yet; its shipped voice is already a setting, `PHONE_DEFAULT_VOICE` (`alba`, `edinburgh` or `own`).

[1.1.1]

- **A notice no longer hides the desk's chat**: a toast and Chat share the right column's slot, and a toast is always drawn, even in a small window with video on.
- **The desk names the parts of the listener delay**, with the stream's fixed 12 s apart from listeners' players. New optional setting: `STUDIO_PLAYER_ALLOWANCE_MS` (default 500). `STUDIO_LISTENER_DELAY_MS` keeps working.
- Docs: what RTMP out has been tried against, what the desk's congestion control can and cannot do, and signing in again after going back below 1.0.5.

[1.1.0]

- **Hosts in their own studios** (ADR-0280): a host sends their show from their own software (BUTT, Mixxx, OBS, vMix, ffmpeg) over Icecast or SRT with a show key; the source stands by on the desk until put on air, the schedule's post hands the air over after a grace, a dropped link is covered by automation, and each host has a monitor link (a web page with their state, their return and the counts). Two new optional ports, both off by default: `SOURCE_ICECAST_PORT` (TCP, 8005) and `SOURCE_SRT_PORT` (UDP, 9710).
- **A station not set up yet says so**: the app's own domain shows a short page that points to `/setup/` and the studio app, not the player, until the station is named and its setup finished. **A station still called Kettle FM whose setup was never finished shows this page after the update** too: finish its setup (or give it a name) to bring the player back. The post-install checklist lists the first steps.
- The desk's counts turn amber, then red, in their last seconds; `⌃R` twice restarts playout; the presenter's gate keeps the ends of words (a 250 ms hold).
- **Migrations 0040 and 0041** (show keys, and each source's place at the post). New settings, all optional: `STUDIO_SHOW`, `STUDIO_LISTENER_DELAY_MS`, `STUDIO_RUNDOWN`, `STUDIO_BANNED` and the `STEERING_*` settings in `/app/data/weavesignal.env`. Tried on a Cloudron install (the test station).

[1.0.5]

- **Calendar files** (ADR-0281): the schedule and each show go out as iCalendar files a listener can subscribe to, and the studio can import a calendar file as new shows. The two calendar routes, `/api/v1/public/schedule.ics` and `/api/v1/public/shows/{show}.ics`, are on the public domain, GET only, with no bearer.
- **The public JSON routes are on the public domain** (ADR-0282): `/api/v1/public/station`, `/schedule` and `/episodes` answered 404 there before; a station's own website can read them now. GET only.
- **The week's clashes folded, a Day view and each show's dates** in the studio app; the studio app can keep several stations.
- No migrations (the database stays at 0036) and no new settings. The domains are unchanged, but the public domain's proxy rules gain the routes above, so it needs the new image's start script (the update brings it). Tried on a Cloudron install (the test station).

[1.0.4]

- **New show, guided like calendar software** (ADR-0278): once, weekly, monthly, yearly or on chosen dates, with skips, moves and an end; the station says each rule back in words, shows its dates, marks clashes and the clocks changing, and offers a clear time when every date clashes. **Migration 0036** turns each weekly slot into the same rule, airing at exactly the same times; drafted episodes keep their dates.
- **Delete show** (ADR-0279) for a show none of whose episodes has aired.
- **The studio grows with its window** (ADR-0277), and its dialogs fit any window and text size.
- Playout sends the desk its copy of the programme on its own clock.
- No new settings; the domains and routes are unchanged (the new routes are under `/api/v1/` on the station's domain). Tried on a Cloudron install (the test station).

[1.0.3]

- **RTMP destinations for YouTube, Owncast and X save**: 1.0.2 offered their forms, but the database refused them ("the database refused that"). **Migration 0035.** Gab leaves the forms: its live streaming is not open to streamers yet.
- **Drafting a series' first episode through the API** takes the slot under way, as the studio app already did.
- No new settings; the domains and routes are unchanged.

[1.0.2]

- **Beginner steps** (ADR-0271): each show runs at Solo, Guests, Callers or Full, and the studio and the public pages show only what that step needs; hidden means off (call-in closed, seats refused). New shows start at Solo; shows that exist stay Full. **Migration 0033.**
- **Prepare mode** (ADR-0276): a studio window is Live or Preparing; a preparing window sees the live desk but cannot change what is on air, so the next DJ can get ready during someone else's show.
- **End show and Hand to automation** (issue 15): End show takes everyone off air, fades the carts and hands the air to automation once the delay has played out; a button by the lamp switches auto and live.
- **The listener count by mount and a delay that says what it reads** (issue 17); `studio.listener_delay_ms` now defaults to 13 s (it was 15), so a default station shows about 21 s.
- **RTMP presets for YouTube, Owncast, X and Gab** beside Rumble, Odysee and PeerTube, each with the profile it takes (tried live against Owncast only).
- **Simple guides** for people at `/guides/` in the documentation; the studio's frame no longer clips at a large text size.
- **A cart wall per show**: a show can have cart banks of its own beside the station's, which every show shares. **Migration 0034** gives each bank an id and an owner; the banks a station has stay the station's, with their carts, so an upgrade loses nothing. No new settings; the public domain is unchanged (the new routes are under `/api/v1/shows/{show}/carts/` on the station's domain). Not yet tried on a Cloudron install.

[1.0.1]

- **Browser cameras work** with `VIDEO=true`: the image gains gst-plugins-rs's RTP plugin, whose `rtpav1depay` takes a Chromium browser's AV1 camera (without it that guest's voice failed too), and the desk gives cameras a 300 ms jitter buffer and asks for a keyframe after a loss. Tried on a Cloudron install: a Brave camera through the desk's picture to an RTMP destination (Owncast).
- **nginx serves the station's pages `no-cache`** and `/assets/` with a long cache, so a page open across an update fetches the new one; a page that asks for code the update removed reloads once.
- **Avatars in the chat** (ADR-0235): chatters choose one of 72 shipped avatars or upload a picture of their own, held until staff approve it on the Screener tab. Two new settings in `weavesignal.env`: `AVATAR_UPLOADS` (true) and `AVATARS_DIR` (`/app/data/chat-avatars`, inside the backups; a place outside `/app/data` is refused). The public domain passes the three new public chat routes (`me/avatar`, `me/avatar/stock`, `avatars/{id}`) with a 3 MB body limit; the staff route for held pictures stays on the station's domain. Migration 0026. Not yet tried on a Cloudron install.
- **Pictures and documents in the chat** (ADR-0262), off by default. Two new settings in `weavesignal.env`: `CHAT_ATTACHMENTS` (false) and `ATTACHMENTS_DIR` (`/app/data/chat-attachments`, inside the backups; a place outside `/app/data` is refused). The public domain passes the new routes (`attachments`, `pictures/{id}`, `pictures/{id}/thumb`, `files/{id}`), and both domains take a chat request body up to 33 MB (the chat's own limits are lower, route by route). Migrations 0031 and 0032. Not yet tried on a Cloudron install.
- **The station's setup page** (ADR-0237) at `/setup/` on the app's own domain, for the station key or an admin: the name, the takedown contact, the jurisdiction and the station's look (accent colour, icon, banner), kept in the database, so they win over `STATION_NAME` and `CONSENT_CONTACT` in `weavesignal.env` and need no restart. The public pages' domain passes the three branding routes for reading and answers 404 for `/setup/`.
- **The stream's password from the setup page**: its answer is written to `/app/data/setup.env` and applies at the next restart. `start.sh` reads `LISTENERS_AUTH` and `LISTENERS_PASSWORD` from it over `weavesignal.env` and `secrets.env`, checks each (`on` or `off`; 8 to 64 letters, digits, `.`, `_`, `~`, `-`) and never sources the file.
- The post-install note names the setup page and the website's install wizard.
- **A Night theme in the studio app** (ADR-0270): a third theme beside Dark and Light, warm and with no blue, for presenting late. Nothing changes in the package's settings.
- **Video in the package** (ADR-0227), off by default. The image gains gst-plugins-rs's `isobmff`, `hlssink3` (the CMAF HLS writer, `hlscmafsink`) and `dav1d` plugins, built at the tag of the WebRTC plugin, the pango plugin for the slate's text (`gstreamer1.0-x`), `libdav1d` and Noto Sans; SVT-AV1 is Ubuntu's `libsvtav1enc2` 2.3.0. The build stage checks every video element.
- **New setting `VIDEO` in `weavesignal.env`** (false). `VIDEO=true` turns on the desk's video path with the Compose bundle's defaults (the 480p20 rung, 2 s segments), the desk feed (playout's output back to the desk for the video's sound, ADR-0172), the room's codecs (Opus, VP8, VP9, AV1; no H.264) and the control plane serving the desk's HLS, which nginx passes on the public domain at `/hls/`. The join pages then offer the camera check. Restart the app after changing it. It costs memory and CPU: see the install guide.
- **The slate's picture works on Cloudron**: the control plane wrote it under `/var/lib/weavesignal`, which the package's read-only root does not have; `video.still_file` now points under `/app/data/carts/stills/`, for the control plane and the desk, with video on or off.
- The HLS is written under `/run/weavesignal/hls`, which is not backed up.
- **Memory with video on**: the memory gate with three cameras peaked at 1.2 to 1.26 GiB (idle 0.9 GiB), so the gate's rule asks for 1.7 GiB: **`memoryLimit` is now 2 GiB** (from 1.5 GiB). An app installed earlier keeps its limit; raise it in Cloudron before turning `VIDEO` on. The desk used 22 to 26 % of one core with three cameras at one 480p rung.
- The docs: the install guide's Video section, the Cloudron line in the desk's video reference, and the gate's figures.
- **Send the programme to another Icecast server** (ADR-0226): `ICECAST_OUT`, `ICECAST_OUT_HOST`, `ICECAST_OUT_PORT`, `ICECAST_OUT_MOUNT`, `ICECAST_OUT_USER`, `ICECAST_OUT_TLS` and `ICECAST_OUT_BITRATE` in `weavesignal.env` (off by default), and the password as `ICECAST_OUT_PASSWORD` in `secrets.env`. Migration 0022 keeps the choice made in the studio's Settings.

- **Open files: the services' soft limit is lifted from Cloudron's 1,024 to 65,536** (supervisord's `minfds`), so the listener stream is no longer capped below 1,024 listeners. `test-local.sh` starts the container with Cloudron's limits and checks the listener process's.
- **RTMP out to Rumble, Odysee, PeerTube or any RTMP server** (ADR-0230), with video on; destinations and their stream keys are set in the studio app (Settings, RTMP out). Four new settings in `weavesignal.env`: `VIDEO_CANVAS` (the picture composed; 720p30, 720p25 or 1080p30 lets RTMP send more than 480p20), `RTMP_RUNG` (the picture sent), `RTMP_H264` (`openh264`; the app has no GPU) and `RTMP_VIDEO_KBPS`. H.264 and AAC come from Ubuntu's OpenH264 and vo-aacenc builds, which the image already carried through gstreamer1.0-plugins-bad; the build now checks `openh264enc`, `voaacenc` and `rtmp2sink` load. Migration 0024 keeps the destinations. Tried from a Cloudron install (the test station) against Owncast; not yet against Rumble, Odysee or PeerTube.
- **The show, the rundown, the banned list and steering can be set** in `/app/data/station.toml` (`[studio]` and `[steering]` only), which the control plane adds to the settings the package writes; before, the desk always said *No show set* on Cloudron.
- **The listener domain's bare address sends a visitor to the player** on the public domain (302), where it answered 404.
- **An invite's link is on the public domain**: `POST /api/v1/invites` answered a link relative to the address asked, so an invite made through the studio domain led to Cloudron's login. It is now absolute on `PUBLIC_DOMAIN` (the package's `publishing.public_url`).
- **The one-key DJ handover** (`⇧⏎`) and an invite button on the desk (ADR-0231).
- **A show's presenter and takedown contact**, named first in the consent words while the show is on air (ADR-0214, ADR-0215), and a three-step setup on a DJ's first sign-in (ADR-0218). Migration 0023 keeps them.
- **New settings in `weavesignal.env`**, appended with their defaults: `OPUS_BITRATE` (96; the Opus stream's constant rate, 64 to 256, ADR-0233), `COMPAT_HIGH_STREAM` (false), `COMPAT_HIGH_MOUNT` (`programme-high.mp3`) and `COMPAT_HIGH_BITRATE` (320): a second MP3 stream beside the first (ADR-0232), on the listener domain behind the same password, which nginx passes when it is on; and `CHAT_HOURS` (`always`; `shows` opens the chat while a scheduled show is on air, ADR-0234). `COMPAT_STREAM`, `COMPAT_MOUNT` and `COMPAT_BITRATE` are unchanged: an installed station keeps its one MP3 mount. A rate that is not a whole number in range, a second mount that repeats another, or `CHAT_HOURS` other than `always` or `shows` stops the start with its name in the log.
- **The player offers each stream that is on** (Opus, then each MP3 by rate). `test-local.sh` turns both MP3 streams on for its main run and checks each at its rate behind the password, and the player's list.
- **Memory**: two MP3 encoders in the listener process where there was one. The memory gate with both on (2026-11-10, video off): 531 MiB idle, 684 MiB at peak under load, of the 2 GiB limit; no OOM kill.

[1.0.0]

- **WeaveSignal, release one**, the first public version (app id `top.weavesignal.cloudronapp`).
- **The listener stream is open by default** (`LISTENERS_AUTH=off`), unlisted, as in the Compose bundle; set it to `on` to ask for a password.
- **A caller's return is no longer choppy**: the desk stamps each output block from its place in the mix, not from the clock when it is encoded (0.0 % concealed, from 30–50 %).
- The edge passes only its own `Cache-Control`; the unused `hls_origin` port is retired.

[0.9.3]

- **A show can have its own slate picture** (ADR-0200): set in the show editor, it is on the video slate while the show is on air by the schedule, else the station's. The station's existing picture is kept as the station's.

[0.9.2]

- **API tokens get a key of their own** (ADR-0202): `CONTROL_TOKEN_KEY` is generated once in `secrets.env`, so rotating the station key no longer revokes tokens. **Upgrading revokes the tokens and webhook signatures made under the old derived key: make them again.**
- **An aired episode is corrected by an admin or the staff member who made it** (ADR-0198; migration 0021 records who made each episode; older episodes are an admin's to correct).
- The docs say what No retention keeps (ADR-0199) and that a webhook delivery waiting at a restart is lost (ADR-0201).

[0.9.1]

- **The listener process's cushion of playout's feed is a setting, `FEED_BUFFER_S`, 1.5 s by default.** 0.9.0 shipped 0.5 s, proven on a quiet workstation; on the shared staging server the listener process fell behind, the cushion ran dry, listeners heard the fallback for moments, and the backlog grew to 6 s. Each second set is a second more listener delay.

[0.9.0]

The package carries `m1` at `810553f` (2026-11-03): `after-0028`, the fixes from review 0028, the public API's
tokens and webhooks (migrations 0019-0020 run at start), the chat's minimum age by
jurisdiction (ADR-0148), the DESK BUSY and LINK DEGRADED glyphs, and holds named by the
signed-in admin.

- **About 3 s nearer live again**: playout names the desk's container to FFmpeg instead of letting it probe the stream at every connection, which left about 3 s in the listener process's buffer for as long as playout stayed connected.
- **Half a second nearer live again**: the listener process holds 0.5 s of playout's feed instead of 1 s (ADR-0182 step one; a 2-hour soak behind the real desk read 0.36-0.66 s, no underrun).
- **The gain control aims at -16 LUFS** (ADR-0044, the operator's choice after a listening comparison), from -23. A station still at -23 is moved to -16 once, with a marker line in `weavesignal.env`; setting -23 again afterwards keeps it, and any other value is left alone.
- The processing chain is its own script (`playout/chain.liq`), copied beside playout's.

[0.8.0]

The package carries `w-all2` (2026-11-02): the chat's keyed email hash, consents on air,
extended holds, the glyph refusal, episode kinds and corrections, the address check, the camera
preview, the audience warning, the relay's TLS hop, pins, the default loop, the MP3 stream, the
processing chain, a limiter without lookahead, per-return buffers, the video's sound from
playout, staff sign-in codes by email, stills, thumbnails, the station's mode, the Poster square
and the studio app's updater. Migrations 0013-0018 run at start.

- **The listener process decodes playout's WAV feed itself** (Liquidsoap's own decoder, not FFmpeg, which probed for 4-6 s): listeners hear about 4 s nearer live, and the desk is heard cleanly again after dead air hands the air to the fallback.
- **Two new secrets**, generated once and added to an existing `secrets.env`: `CHAT_EMAIL_KEY` (the chat refuses to start without it) and `CONTROL_EMAIL_KEY` (staff sign-in codes by email). Each keys the hash of email addresses; keep them with the backups. Chat accounts made before 0.8.0 keep their old hash until their owner next signs in with a code, when the chat re-keys them; sign-in codes in flight are dropped.
- **Staff sign-in codes by email** (ADR-0127) go out through Cloudron's mail like the chat's, following `MAIL_MODE`; passwords still work everywhere.
- **The default loop** (ADR-0130, CC0-1.0) is in the image: playout and the listener process play it while the fallback folder holds nothing, so a new station is never silent and the studio app says the loop is on air.
- **`/health` without a login** (ADR-0160), for the edges' pass-through check: served on the public domain, and the manifest exempts it from Cloudron's login on the station's domain (`proxyAuth.path` `!/health`). It says only ok, the version and the database.
- **New settings in `weavesignal.env`**, appended with their defaults: `SEARCH_LISTING` (false, ADR-0133: nginx and the control plane say noindex on every answer, once), `DIRECTORY_LISTING` (false, ADR-0129; the package's fixed `public=false` is gone, the setting says the same), `COMPAT_STREAM` (false; the MP3 stream at `COMPAT_MOUNT` on the listener domain, behind the same password, ADR-0002), `COMPAT_MOUNT`, `COMPAT_BITRATE`, `PROCESSING`, `PROCESSING_TARGET_LUFS`, `PROCESSING_MAX_GAIN_DB` (playout's gain control, ADR-0044), and `DESK_FEED_PORT` (7317, loopback; for video, which the package leaves off). A setting that is not true or false, or not a number, stops the start with its name in the log.
- `X-Forwarded-For`: nginx here sends each service one address (the rightmost that is not private, from Cloudron's header), so the control plane now reading the last entry changes nothing; `join.forwarded_for` and the chat's `forwarded_for` stay on.

[0.7.0]

The package carries `m1` at `a170857`.

- **Callers sound like a phone line** (ADR-0194), by default while we run diagnostics: a 300-3,400 Hz band and a light compressor on every caller, on air and in the presenters' ears. Nothing to set; an empty `[inputs.caller]` in the desk's settings turns it off.
- From the first AI call-in show (live 01): the studio app's keychain works on a real desktop, and a station without staff sign-in no longer upsets the app's frame.

[0.6.0]

The package carries `m1` at `e390ae5`.

- **Each caller is in a booth room of their own** (ADR-0193): only the desk joins it beside them, so a caller sees nobody else and nobody else sees a caller. Nothing to set.
- A caller is not shown the programme picture (it is published in the studio room).
- The public pages allow the camera for the station's own origin.

[0.5.0]

The package carries `m1` at `ea2addf`.

- **Staff accounts** (ADR-0127): each member of staff signs in as themselves with a password, with a station-wide role. An admin alone changes retention, erases people, sees personal data and manages staff. The station key (`CONTROL_ADMIN_TOKEN`) makes the first admin and stays the station's own credential. Sign-in is served on the station's domain only.
- The chat's moderation log names the staff member who acted; an account turned off loses the chat's powers at once.
- Migration 0012 runs at start.

[0.4.1]

The package carries `m1` at `d740331`.

- **The silence after some starts is fixed.** A moment of NaN (likely the first frames of a fresh SRT connection from the desk) left playout's limiter at NaN for good, and listeners heard digital silence until playout restarted; 0.3.0 had it too. Playout now passes the desk's input and the programme through `clip` before the limiter.
- **The consent words are two sentences** (how long a call is kept, from the Jurisdiction setting, and how to have it taken down). `CONSENT_CONTACT` is the takedown contact; call-in stays closed until it is set.
- Also from `m1`: chat limits per address, erasure for guests and callers (migration 0011), the studio app's key in the keychain, and no biometric language.

0.4.0 was tried on staging the same morning, heard silent (this fault), and rolled back.

[0.4.0]

The package carries `m1` at `c9cbf11`: room privacy (ADR-0118) and End pass (ADR-0119).

- The webrtc plugin is built with WeaveSignal's patch (`spike/desk-image/patches`), which lets each mix-minus allow only its own person to subscribe; the desk refuses to start without it. Pages allow no one to subscribe to their microphone or camera; the desk hears them through connections with LiveKit's recorder grant.
- The studio can end anyone's pass (`POST /api/v1/passes/end`, the tile's End pass); migration 0010 keeps ended passes for a day across restarts.
- `.containerignore` lets `spike/desk-image/patches` into the build context.

[0.3.0]

The package carries `m1` at `4a0c2cd`: the Schedule tab's screens, the video path (off unless a
station turns it on), packaging, the studio's station setting, and the 2026-10-31 review's
fixes (the rejoin keeps its microphone, the desk aborts on panic and encodes the programme
alone, uploads check the bearer first, one station time zone, chat ids never reused).

- The public pages' domain now passes `/api/v1/call-in/challenge`, `/api/v1/steering` and `/hls/`, which the player calls; before, call-in from the public domain could not start.
- Migration 0009: a station whose zone was never set in the studio takes `PUBLISHING_ZONE` (Europe/London by default) on start, replacing the UTC row playout created before it.

[0.2.1]

The manifest names the app's icon (`logo.png`, the Boxicons broadcast mark, ADR-0117); 0.2.0 had none, so Cloudron showed its default.

[0.2.0]

The package carries `m1` at `1cd70a1`: retention, carts in the desk's mixer, show cards and
feeds, the live chat and M4's playout layer.

* **The listener process holds the mount.** Playout sends PCM in WAV over loopback to the listener process (`playout/listeners.liq`), which runs `icecast.server`, its own fallback, the encoder listeners hear and the legal logger. A listener stays connected through a playout restart. The feed port (`PLAYOUT_FEED_PORT`, 7315) and `/status.json` stay on loopback; the listener domain serves only the mount. The stream still asks no directory to list it (`public=false`, now in `listeners.liq`).
* **The desk starts with the rest.** `desk-start.sh` is gone: its fault came from playout holding the mount.
* **The chat** (`weavesignal-chat`) runs as its own program on `CHAT_PORT` (7311, loopback), behind nginx at `/api/v1/chat/`. Sign-in codes go out through Cloudron's `sendmail` addon by msmtp (`MAIL_MODE=cloudron`); without the addon's SMTP server they go to `/app/data/chat-outbox`.
* **A public domain** (`httpPorts.PUBLIC_DOMAIN`, container port 8003), outside Cloudron's login: the player page with call-in and the chat, the join and echo-test pages, the podcast feeds, show cards and episode files, and only the public routes behind them. The studio's and the chat's admin routes stay on the app's own domain.
* **Cards and feeds** print `https://` and the public domain (else the app's origin, or `PUBLISHING_URL` when set).
* **The station's files** live under `/app/data`: `carts`, `library`, `fallback`, `recordings` (the logger in `recordings/logger`), `show-cards`, `episodes`, `chat-outbox`. The cart demo pack ships in the image.
* **Settings**: new lines are appended to an existing `/app/data/weavesignal.env` with their defaults; the administrator's own lines are never changed. The control plane's settings and ports are checked before any service starts.
* nginx passes each service one client address (the rightmost public address in `X-Forwarded-For`), and both the control plane and the chat take it (`forwarded_for`).
* Migrations 0004 to 0007 run at start, as before, by the control plane.

[0.1.1]

* The desk contains a person's failure; listen-only tokens; a constant-rate listener stream.

[0.1.0]

* First staging build: the control plane, the desk, Liquidsoap 2.5 playout and `icecast.server`, LiveKit with TURN over TLS on 15349, behind nginx; PostgreSQL addon.
