---
title: "The public pages"
description: "The player with call-in, the invitation page and the echo test as the control plane serves them: the microphone list, the invitation page opened without an invitation, caching, the Content-Security-Policy, call-in's challenge, what TURN over TLS needs from a station, and what to do when a call does not work."
type: reference
status: draft
last_verified: 2026-11-27
sidebar:
  order: 7
---

The listener's player with call-in (`/`), the invitation page for guests, remote DJs and presenters (`/join/#<pass>`) and the echo test (`/echo-test/`) are one static build, `apps/web/dist`.
The control plane serves it when `web.dir` names that directory; the server image has it at `/opt/weavesignal/web`, and the Compose bundle sets it.
Unset, the control plane serves the API only.

## The pages

The listener's player, with the call-in panel open for a caller to fill in:

![The player on a phone: Kettle FM ON AIR with The Morning Kettle, then the Call the studio form with a name, a line about the call, the consent words and their tick box.](../../../../assets/screens/reference-public-pages-call-in.png)

The player before anyone calls, and the page a caller sees while they wait in the queue:

![The player on a phone with a Listen live button and a Call the studio panel.](../../../../assets/screens/reference-public-pages-player.png)

![The caller's page saying "You're number 1 in the queue", with the name of the microphone in use, its level and Hang up.](../../../../assets/screens/reference-public-pages-call-waiting.png)

The invitation page for a guest, and the echo test:

![An invitation page for Gregor Stewart: Join The Morning Kettle as a guest, a microphone check and the relay option.](../../../../assets/screens/reference-public-pages-join.png)

![The echo test page with its Start the echo test button.](../../../../assets/screens/reference-public-pages-echo-test.png)

### The monitor link

The same build holds the **monitor link** (`/monitor/#<secret>`), the page a host in their own studio keeps open beside their software (ADR-0280; [Use your monitor link](/docs/how-to/use-your-monitor-link/)).

- **The secret** rides after the `#` and is sent only as a bearer, so no address the server logs holds it. The page carries its own `noindex`.
- **The view** comes from `GET /api/v1/monitor/events` every second. The lamp is drawn from its `state` alone; every sentence is the station's as sent. After 3.5 s without a view the page says *This page has lost the station* and shows no lamp, chip or control until one arrives.
- **Every time and count** is on the station's clock, kept from `station.now_ms` in each view against the page's steady time (`performance.now()`), never the device's clock.
- **A count's last seconds**: every count the page shows (the post, a late start's *On air in*, the grace, the place kept, a show's start) is amber from 30 s and red from 10 s, by the figure shown (`0:30` is the first amber, `0:10` the first red). The status tokens are the desk's own (`--status-warning`, `--status-critical`); the figure is large text, 3:1 or better in Dark, Light and Night (3.56 at the lowest, Dark's red). The words *Last 30 seconds* and *Last 10 seconds* go with the colour (no new glyph or state), and the figure's weight rises one step.
- **Start listening** is off in look and in behaviour (`aria-disabled`, still reachable by Tab, with its reason in words beside it and tied to it) while nothing can play: the page has lost the station, the host's state is `link_lost`, or it is not `standby`, `on_air` or `open` (`test`, `not_connected`). Standing by it is on even before the desk has made the mix, because the press is what asks for it.
- **The sound** is the host's monitor room, joined listen only with a token from `POST /api/v1/monitor/token` when **Start listening** is pressed; a direct connection first, then the relay, as on the invitation page. Each attempt is given the room client's own time and 8 s more (20 s direct, 28 s through the relay), then counted as failed, so the page never stays on *Connecting*.
- **The listeners' stream** plays on the page, from the player's own address (`/api/v1/player`), only while the view says `state` is `standby` or `open` and `monitor_has_programme` is false (nobody else on air at the desk, or automation holds the air); in `open` the words say it is the station's output and that the room's voices are not in it, and no level bar is drawn beside it: the desk's mix is then silent. It starts inside the press of **Start listening**, stops within one view of any change, and when views stop arriving. The page needs the player's `stream_url` under its `media-src`, as the player page does.
- **The controls** are the routes' own (`go`, `not-yet`, `cue`, `handover`, `end-show`, `dump`); a refusal's words are printed as sent. Dump is two presses within 3 s, End my show asks once, and no single key does anything. A press that is not answered within 8 s is given up, and the page says *The station did not answer. Look at the lamp before you press again.*
- **The look** follows the device's light or dark setting, with a **Night** switch (ADR-0270); in Night the station's own accent colour is not applied.

It is driven by `just test-monitor-page` against a stand-in station (Chromium; no real room), which also opens the build a station serves once, with the real room client against a room that is not there.

From 1.0.1 the same build holds the station's **setup page** (`/setup/`), for its admin only: it shows nothing until someone signs in with the station key or as an admin, and it is never listed ([Set up the station and its look](/docs/how-to/set-up-the-station/)).
The three public pages take the station's accent colour, icon and banner when it has set them ([The station's look](/docs/reference/branding/)).

## The microphone

From 1.3.3 the pages a person speaks from name the microphone in use and let them choose another: the invitation page and the player's call-in before joining (inside **Check your microphone**), and both during the call (under **Your microphone**), as panel `join.microphone`.
Speakers and headphones are not chosen on any page; the echo test has no list and keeps its own settings.
[Choose your microphone and speakers](/docs/how-to/choose-your-microphone-and-speakers/) is the person's side of it.

![An invitation page after Check your microphone: the list Microphone showing USB headset, the level bar, Working: we can hear you, and the line that the page will use it next time too.](../../../../assets/screens/how-to-microphone-check.png)

- **The list** is the browser's audio inputs, read after the page has been given a microphone (a browser names none before) and again at each `devicechange`. Chromium's second entries for the system's microphone (`default`, and `communications` on Windows) are left out when the microphone itself is listed. With one microphone the page shows its name and no list.
- **The microphone in use** is read back from the capture itself (`getSettings().deviceId`), never taken from what was asked for: Firefox's own question can give another.
- **The choice** is kept in the browser's `localStorage` under `weavesignal.mic`, as the device's id and name. It is kept only when the person chooses, never for the microphone the browser happened to give, and nothing about a person's devices is sent to the station. Where storage is refused (a private window), the choice lasts while the page does.
- **At the start** the page asks for the kept microphone exactly (`deviceId: { exact }`), and when the browser answers that it is not there, asks again for the browser's own choice and says which it got. It is not asked for as a preference (`ideal`): Chromium gives its default microphone whatever id is preferred. An id that has changed is found again by the device's name. With no kept choice, the microphone checked before joining is the one the call asks for.
- **A change the person makes** is asked for exactly too. Before joining it is taken at once. During a call it waits for its button, **Use** and the name, so a key or a scroll wheel over the list changes nothing.
- **During a call** the new microphone is captured first, with everything the one in use was captured with, and then put in its place on the same published track (the RTP sender's `replaceTrack`). Nothing is unpublished and nothing rejoins: the room keeps the same track, the browser the same RTP stream, and the desk its subscription. A microphone that cannot be had (refused, held by another program, unplugged) leaves the one in use running, and the page says why. A later rejoin publishes that same track again.
- **Every capture** keeps the join pages' rules, whichever microphone it is: echo cancelling and noise suppression on, automatic gain control off.
- **A microphone that ends** (unplugged, or taken back by the browser) is the room client's to mend: it starts the track again on the system's microphone with the same rules, and the page says which it is on. If none can be started the page says *Your microphone has stopped, so the studio cannot hear you.* and takes the first one that appears. A microphone that comes back while another is sending is offered, never switched to.
- **The list is off** while the page is connecting, reconnecting or moving from the rehearsal studio.

It is driven by `just test-microphone` (headless Chromium with its three test microphones, against a stand-in room; a refusal and an unplugging are simulated) and, on the M3 stack, by `tests/m3/microphone-room.mjs` against a real room and desk: the same track id in the room and the same RTP stream before and after a change, the desk's subscription untouched and its level for the person still there, the rules kept by the new capture and by the room client's own restart, and the person heard again after a rejoin.
Not proved: a real microphone unplugged, a computer with real microphones (the test browser's are made up, and Chromium's `default` entry is matched to its microphone only in the unit tests), a phone, Safari, and Firefox beyond what [the how-to](/docs/how-to/choose-your-microphone-and-speakers/) says was run.

## The invitation page without an invitation

`/join/` opened with nothing after it (typed by hand, found by a search, or a link that lost everything from its `#` on the way) is not a broken link, and from 1.3.3 it is not worded as one.
It asks for no microphone and says, under **Join with an invitation**:

> This page is for people Kettle FM has invited to its studio: guests, remote DJs and presenters.
>
> Have the link the station sent you? Open that link, all of it, on this device, and your invitation comes with it.
>
> No link, or only part of one? Ask whoever invited you to send it again.
>
> Here to listen, or to call the show? Go to Kettle FM's player.

The last line links to the player at `/`.
The station's name comes from the player's public facts; until they arrive the page says *the station*.
A link whose invitation the station refuses still says **This link doesn't work**, with the station's reason.

![The invitation page opened without an invitation: Join with an invitation, who the page is for, what to do with the link, who to ask, and a link to the player.](../../../../assets/screens/reference-public-pages-join-bare.png)

## Serving

| What | How |
|---|---|
| Where | the router's fallback: every `/api/...` route answers first; an unknown `/api/...` path is a JSON 404, never a page |
| Files | read into memory at start, a fixed map from path to file: no request can name a file outside the build; a new build needs a restart |
| Methods | `GET` and `HEAD`; anything else is 405 |
| Pages | `Cache-Control: no-cache`, with an `ETag` (304 when it matches), so a new release reaches a phone on its next load |
| `/assets/*` | `Cache-Control: public, max-age=31536000, immutable`: Vite names them by their content |
| Compression | gzip, made once at start, where it is smaller (`Vary: Accept-Encoding`); the room client's chunk goes from about 537 kB to about 140 kB |

## Headers on every page

| Header | Value |
|---|---|
| `Content-Security-Policy` | `default-src 'none'; script-src 'self'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self' <HLS> <each edge's host>:* <LiveKit>; media-src 'self' blob: <stream>; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'` |
| `X-Content-Type-Options` | `nosniff` |
| `Referrer-Policy` | `no-referrer` |
| `X-Frame-Options` | `DENY` |
| `Cross-Origin-Opener-Policy`, `Cross-Origin-Resource-Policy` | `same-origin` |
| `Permissions-Policy` | `microphone=(self)` and `camera=(self)`; geolocation, payment, USB and `interest-cohort` off |

Every answer the pages give carries these, a 404 or a 405 included; the API's routes do not.
`<LiveKit>` is the origin of `room.public_url` (its `wss://` form and the matching `https://`, which the room client checks when a connection fails); `<stream>` is the origin of `join.stream_url`; `<HLS>` is the origin of `join.hls_url` when the video is on an edge or a CDN (left out for the default `/hls`).
`blob:` in `media-src` is the video player's media, played through Media Source Extensions; in `img-src` it is a chatter's own avatar while it waits for a moderator, fetched with their session and shown from memory.
No inline script and no `eval` are allowed.
Inline style attributes are: the shared glyph sprite carries one, and a style attribute cannot run script.
`just test-m3` checks that no page breaks the policy.

The chat's routes (`/api/v1/chat/...`) are the chat service's: behind the station's proxy they reach it; from the control plane alone the chat panel finds no chat.

## Search engines

Search engines are told not to list a new station (ADR-0133).
Every response then carries `X-Robots-Tag: noindex, nofollow`, each page has `<meta name="robots" content="noindex, nofollow">`, and `/robots.txt` says `Disallow: /`.
Set `web.listed = true` when the station goes public and its player, feeds and cards may be found.
Even then the API, the invitation page and the echo test stay `noindex`, and `/robots.txt` disallows them, apart from the open routes for a station's website (`/api/v1/public/…` and `/api/v1/now-playing`), which follow the setting and which `/robots.txt` then allows ([Integrations](/docs/reference/integrations/#open-routes)).
A header already set by a proxy in front is left as it is.
The studio is an app, not an address, so there is nothing of it to list.
The listener stream is served by the listener process, which sends no robots header; whether a directory lists it is a separate setting ([Playout](/docs/reference/playout/#directory-listing)).

## The consent words

Before a caller can call, they tick a box under the station's consent words. The default is two sentences:

> You'll be live on {station}, and we may keep your call in our archive and podcast {kept}. To have it taken down, contact {contact}.

| Fill-in | From |
|---|---|
| `{station}` | the station's name |
| `{kept}` | how long programme recordings are kept, from the Jurisdiction setting: "for two years", "for 42 days", "only until the show ends" |
| `{contact}` | the show on air's takedown contact, then the station's own as the host: "shona@example.org. This station is hosted by Kettle FM: info@kettle.example" (ADR-0214, ADR-0215); with no show on air, or a show with no contact of its own, the station's alone, from `join.consent_contact` (`CONSENT_CONTACT` in the Compose bundle and `weavesignal.sh`) |
| `{presenter}` | the show on air's presenter, as the show editor or the presenter's own setup names them: "Shona MacLeod"; with no show on air, or a show with no presenter, the station's name. The default words do not use it (from 1.2, issue #26) |

With the default words, call-in stays closed until the station sets `join.consent_contact`: the station's contact is required, a show's is optional ([Decide whose contact to give callers](/docs/how-to/decide-whose-contact-to-give/) helps choose it).
A station can write its own words in `join.consent_text`; words that use `{contact}` need the contact too, and words without it have nowhere to put a show's.
Words that name the presenter use `{presenter}`, such as "You'll be live with {presenter} on {station}"; the default words stay as they are, so adding the fill-in is the station's choice and no caller of a station that keeps the default is asked again.
The control plane warns at start of any other `{word}` in the words (a misspelt `{presentor}`, say): a caller would read it as written.
The install routes write the control plane's settings file themselves, so a packaged station sets its words with `CONSENT_TEXT` (from 1.2): in `weavesignal.env` on Cloudron, in double quotes with `\"` for a quote and `\$` for a dollar sign; in the settings file `weavesignal.sh` writes for Compose and the Quadlets, in single quotes with each apostrophe as `\'`, and with no backslash, dollar sign or per cent sign, which `weavesignal.sh` refuses. Empty, the default, leaves the default words exactly as shipped ([Packages](/docs/reference/packages/#weavesignalshs-settings-file), [Install on Cloudron](/docs/how-to/install-on-cloudron/#open-call-in)).
Any change to the words, a new retention period included, changes their version, and a caller who agreed to older words is asked again.

### The show on air

The show on air is decided by the schedule, as the slate's picture is (ADR-0200): the latest episode whose air time holds now, for the episode's length, else its series' or show's slot, else an hour.
A show's presenter and takedown contact are set in the show editor or by the presenter's own setup ([Set up your show](/docs/how-to/set-up-your-show/)).
So words that use `{contact}` or `{presenter}` change at a show's boundary as they do at a settings change: the call page reads them again when its consent is refused as out of date (409), and a caller ticks the box once more.

Each call's consent record keeps the show that was on air, the presenter's name and the `{contact}` phrase exactly as the words said it, beside the whole words and their version.
A later change to the show never rewrites what a caller agreed to.

## Call-in's challenge

ADR-0006's call-in flow starts with "challenge and rate limit".
The challenge is a small proof of work the caller's own browser does, in place of a third-party CAPTCHA.

1. When the lobby opens, the page fetches `GET /api/v1/call-in/challenge`: a random salt, a difficulty in bits and an expiry, signed with a key the control plane makes at start.
2. A Web Worker finds a nonce such that `SHA-256(salt ":" nonce)` starts with that many zero bits, while the caller types their name and topic.
3. `POST /api/v1/call-in` carries the answer; the control plane checks the signature, the expiry and the hash, then spends the salt, so one answer places one call.
   It checks the challenge after the consent and before the rate limit, so requests without the work count against nobody.
4. A refused answer (expired, or from before a restart) is answered beside the `challenge` field; the page fetches a new challenge and tries once more by itself.

| Setting (`[join]`) | Default | Meaning |
|---|---|---|
| `challenge_bits` | `18` | the difficulty: about 262,000 hashes on average; each bit doubles it; `0` turns the challenge off |
| `challenge_bits_busy` | `21` | the difficulty while the station's minute is at least half used (`calls_per_minute`), so a flood slows while one caller still gets through |
| `challenge_ttl_s` | `1800` | how long a challenge can be answered; a lobby left open longer fetches another |

What it costs a caller, measured in headless Chromium (Playwright 1.59.1) on 2026-10-26 (five lobbies each):

| Where | Hashes a second | Time at 18 bits |
|---|---|---|
| A desktop CPU, in the worker | about 1 million | 30–330 ms |
| The CPU slowed six times (a phone, roughly), on the page's main thread | about 180,000 | 0.06–4.5 s; about 1.5 s on average |

The caller sees nothing of it.
There is nothing to look at, listen to, tick or solve, so a screen-reader user, a switch user and a caller with a cognitive disability call in exactly as anyone else does (WCAG 2.2 success criterion 3.3.8).
If the work is still running when they press **Call the studio**, the button says *Getting ready…* and a status line says the browser is doing a quick check; nothing is disabled.
Where Web Workers are missing, the work runs on the page in short slices.
Nothing about the caller leaves the station.

It does not stop a determined attacker with fast hardware: 18 bits is a fraction of a second of native code.
It raises the cost of a cheap scripted flood; the per-address and station-wide limits and the screener remain the defences behind it.

## Callers signed in to the chat

From 1.4, a caller who is signed in to the chat on the player page sends their chat session with the call (`chat_session` in `POST /api/v1/call-in`; ADR-0304).
The call-in form says so while the station has a chat: *If you're signed in to the chat on this page, your call is checked against the chat's bans: the studio can see whether your chat account is banned.*

- The control plane checks the session itself, against the chat's own table of sessions: it must be this station's, unexpired, and of an account that has not been erased. An account named by the page is never trusted.
- If that account is banned in the chat now, the screener sees BANNED BEFORE on the caller, headed **Banned in the chat**, with the day the ban was made (in UTC) and the reason the moderator chose ([Screen callers](/docs/how-to/screen-callers/#pick-a-caller)). A time-out, or a ban that was lifted, does not show.
- It only warns. The call is never refused for it, and the answer to the caller is the same whatever the check finds, a session that matches nothing included.
- A caller who is not signed in is not matched.
- Staff see the mark, as they see the rest of the screener. An API token's view of the studio leaves it out, even with `studio:read`.
- What is kept: the day and the reason, beside the call, in the control plane's memory only. It is kept for as long as the call's own record is (at most a day) and is gone after a restart. The session itself is used once for the check and is never stored or logged, and nothing about the match is written to the database or the consent record. The station's retention presets therefore have nothing of it to sweep. An erased chat account can never be matched, because erasure deletes its sessions.

## TURN over TLS

GrapheneOS's browser blocks WebRTC's UDP unless it is proxied (Vanadium patch 0102), so a guest there joins only through TURN over TLS (ADR-0059, ADR-0080, ADR-0106).
`just test-m3` proves it on loopback: Chromium with `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` (what Vanadium sets), at 390 px with touch, calls in through LiveKit's own TURN on TLS with a self-signed certificate.
The first join and a forced relay (`iceTransportPolicy: 'relay'`) both select a local relay candidate over TLS, the caller is heard in the listener stream, and the same browser without TURN cannot connect at all.

What a station needs, found on the way (LiveKit 1.13.10):

- **LiveKit advertises TURN over TLS on port 443, whatever `turn.tls_port` is**: it assumes a load balancer on 443.
  The pages put the station's real port (`ports.turn_tls`, which the player and pass routes report) into the URL before the browser sees it, so 5349, 15349 on Cloudron, or any other port works.
- **LiveKit's TURN refuses to relay to private and loopback addresses, its own included.**
  A station whose LiveKit `node_ip` is private (behind NAT, or a container network) needs that address in `turn.allow_restricted_peer_cidrs`.
- **LiveKit tells every client to use Twilio's and Google's STUN servers** when no STUN server or UDP TURN is configured, and its settings cannot make that list empty (`iceServersForParticipant`; UDP TURN is skipped for a participant that asks for TLS only). The pages remove every `stun:` and `stuns:` server that is not in `relay.stun_servers` (the station's `STUN_SERVERS`, empty by default), on every peer connection and each reconnect, also when the TURN port is 443 and when the station's facts did not load; TURN servers are untouched ([STUN servers](/docs/reference/packages/#stun-servers)).
- **LiveKit's TURN refuses a client that reaches it over IPv6** (an allocation error, 508; LiveKit issue 5131): give the TURN name an A record and no AAAA record.
  A Cloudron app domain gets an AAAA record whenever the server has IPv6, so a phone that can reach TURN only over IPv6 cannot join a Cloudron station through it ([Known limits](/docs/reference/release-one-status/#known-limits)).
- **The relay port range** (`turn.relay_range_start`, `turn.relay_range_end`) is a setting; the test pins it to 39600–39699.

Beyond loopback, a LineageOS phone has called in over LTE and Wi-Fi, and a real caller has called a public station with a certificate from a public CA through `weavesignal.sh --public`.
A join from a GrapheneOS phone over a real network is not proved in WeaveSignal 1.0 ([What release one does](/docs/reference/release-one-status/)).


## When a show takes no calls

A show runs at one of four steps, and below Callers the station closes call-in while it is on air ([Choose how much of the studio a show uses](/docs/how-to/choose-a-step/), ADR-0271).

- **The player** says *The lines are closed for this show.* under **Talk to the studio**, with the button disabled; while the chat is open to write in, it adds *You can still write in the chat below.*
  The player's facts carry the sentence as `call_in.why_not`, and the call-in request itself answers with the same words, so a page opened earlier cannot queue a caller.
- **A caller who was only waiting** when the lines closed reads **The lines have closed**: *Thank you for waiting, Niall.*, then why, and that they were not on air.
  The page's own state carries the cause as `released`: `show_took_air` (*The show that is starting now is not taking calls…*) or `step_moved_down` (*This show has stopped taking calls…*).
  A caller already on the desk's strip, in cue or on air is not let go.
- **The invitation page** says the station's sentence while the show's step keeps that seat off (the pass's `not_now`), with **Look again**; the link stays good for later, and the page asks for no microphone or camera until it can join.

## When a call does not work

| What the caller sees | Why | What to do |
|---|---|---|
| *Your microphone is blocked* (chip: No microphone), with *Try again* | The browser, or the phone, refused the microphone, so the page never joined. Firefox for Android needs its microphone permission allowed in Android's own settings as well as on the page | The page says how: "Allow it for this page (the lock or the site settings by the address). On a phone, the browser itself may need it too: the phone's Settings, Apps, your browser, Permissions, Microphone." Then *Try again* |
| *A direct connection did not work, so this page is trying the station’s relay.* | The network or the browser blocks WebRTC's UDP | Nothing: the page tries TURN over TLS by itself. A caller can also choose *Reconnect through the relay* under *Trouble hearing or being heard?* |
| *This page could not reach the studio.* | Neither a direct connection nor the relay worked. A phone that reaches TURN only over IPv6 is refused ([above](#turn-over-tls)) | Check the TURN name has an A record and no AAAA record, and that `ports.turn_tls` is open |
| The studio hears the wrong microphone, or none | The browser gave the page another microphone than the one the person speaks into | Under **Your microphone**, choose the right one and press **Use** with its name; the page stays in the room ([above](#the-microphone)). The same line is under *Trouble hearing or being heard?* |
| *Your microphone has stopped, so the studio cannot hear you.* | The microphone in use was unplugged or switched off and no other could be started | Plug it back in, or choose another in the list: the page takes the first one that appears |
| The studio is too quiet | A call's return is about −23 LUFS, against the stream's −16 (ADR-0205), and a phone's call volume is its own | The call page says: "Studio too quiet? On a phone, press volume up once the call has started: a call has its own volume, apart from music's." |
| *The lines are closed for this show.* (the player's call-in), or *The lines have closed* on a waiting call | The show on air runs at Solo or Guests, which switch call-in off (ADR-0271), or its step was moved down while the caller waited: their place is gone and they were not on air | Wait for a show that takes calls; the caller who is let go can call again when the lines are open |
| *The studio is not taking guests during this show.* (the invitation page) | The show on air's step has switched the seat off; the link stays good for later | Ask whoever sent it when to join ([Choose how much of the studio a show uses](/docs/how-to/choose-a-step/)); **Look again** on the page asks the station once more |
| *The lines closed while you were filling this in. This show is not taking calls.* | A call-in form opened earlier was sent after the lines closed | Nothing: the page goes back to the player, which says the lines are closed |
| The studio breaks up | The desk times each return block from its place in the mix (0.0 % concealed by the receiver, measured with WebRTC `getStats`), so gaps come from the caller's network; the desk cannot adapt a voice to one caller's link, a known limit | Ask the caller to try another network |

![The waiting call page with Trouble hearing or being heard? opened: the volume advice, the button to reconnect through the relay, and where to choose another microphone.](../../../../assets/screens/reference-public-pages-trouble.png)

![The invitation page after the browser refused the microphone: the chip No microphone, Your microphone is blocked, the advice, and Try again.](../../../../assets/screens/reference-public-pages-no-mic.png)

The presenter's side of a call is in [Take a caller to air](/docs/how-to/take-a-caller/).
