---
title: "Keyed shows"
description: "What a listener key is, its kinds, window, limits and states, a show's access rule, the signed token a key earns for one show's window, how the station keeps a keyed show from the public (playout's gate, the origin's keyed paths, the public HLS and RTMP out held back), what an edge checks, the events, the refusal codes, the leak report's score, and what changing the token key does."
type: reference
status: draft
last_verified: 2026-11-25
sidebar:
  order: 34
---

> **From 1.3.2.**
> Keys, rules, tokens and routes, and what keeps a keyed show from the public: playout's public gate, the station's keyed paths, and the public picture and RTMP out held back ([How a keyed show is kept from the public](#how-a-keyed-show-is-kept-from-the-public), with what is not covered yet).
> The player's Enter a key ([Listen with a key](/docs/how-to/listen-with-a-key/)) and the studio app's Keys tab ([Keys tab](/docs/reference/surfaces/keys/)) are built on these.

A keyed show is advertised in public and heard or watched only with a key.
Staff keep keys in the control plane; a listener trades a key's text for a signed token for one show's window, and renews it while listening.
The routes are in the [API reference](/docs/reference/api/) under the `keys` and `listen` tags; how to use them is in [Keep a show for people with a key](/docs/how-to/keep-a-show-for-people-with-a-key/).

## A key

| Field | Meaning |
|---|---|
| `kind` | `personal` (one named person), `group` (many who share it, up to `max_people`) or `machine` (a partner station's software or another program, which redeems the key itself; no devices, no people limit). Public-by-time is not a key: it is a show's `opens_at_ms`. |
| `label`, `note` | who it is for (a name, a group, a ticket number, up to 120 characters), and a note for staff (up to 500). Both are staff's own. From 1.3.3 the answers to redeeming and renewing, and their refusals, carry neither, and the player greets the holder with *Welcome* alone; the lost-key email still names each key by its `label` above its text |
| email | optional; kept sealed, with a keyed hash for the lost-key request. Shown only by the reveal route |
| `media` | `sound`, `video` or `both` (the default). `sound` is the sound alone. A key for the picture always carries the show's sound, so `video` opens what `both` does (the keyed streams and the HLS sound beside the picture); a key reads back as it was made |
| `all_shows`, `shows` | every keyed show, or the shows named (at most 32) |
| `valid_from_ms`, `valid_until_ms` | the window: inclusive, then exclusive; null for no bound |
| `max_devices` | browsers or apps that may hold it at once (default 2; none for a machine key) |
| `max_listens` | how many times it may start a listen |
| `max_people` | a group key's different devices, ever |
| `state` | `active`, `paused` (switched off and kept) or `revoked` (final) |
| `listens_used`, `first_used_ms`, `last_used_ms` | its use |
| `family_id`, `replaces_id`, `replaced_by_id` | the family that issued it, and the key it replaced or was replaced by |

A key's text is 12 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no letter or digit can be read as another), written in three groups: `KETM-7QMP-2D4X`.
Case, spaces and dashes are ignored when it is typed.
It is about 59 bits, found by a keyed hash, so it cannot be guessed within the limits below.

Everything staff change about a key (its shows, window and limits) takes effect for the holder at the next renewal, and the key's text stays the same, so nothing needs sending again.
Every change is in the key's log with who made it: the field names, never their values, and never the text.

### What counts

- A **device** is a browser or app. It holds the key while it has renewed within `keys.device_hold_s`, and until it is signed out. Closing the browser frees its place after that time.
- A **listen** starts when a device is new, or comes back after `keys.listen_gap_s`. A page reload within the gap carries on the same listen. A renewal never starts one.
- A **person** on a group key is a device that has ever used it.
- Limits are checked while the key's row is locked, so two phones taking the last place at once cannot both have it. A listen in progress is not cut when the limit is reached; the next one is refused.

### When it does not work

Redeeming and renewing answer with a `code` and a plain sentence (`error`):

| `code` | Status | Meaning |
|---|---|---|
| `not_recognised` | 404 | no such key; wrong keys are counted per address |
| `not_yet_valid` | 403 | the window has not started; `from_ms` says when |
| `ended` | 403 | the window has ended; `until_ms` says when |
| `paused`, `revoked` | 403 | switched off, or ended by the station |
| `does_not_open_show` | 403 | the key does not open the show asked for, or no longer opens what the token was for |
| `not_scheduled` | 403 | the key works, but none of its shows (or not the one asked for) has a keyed window on the schedule now or in the next fortnight |
| `too_many_devices` | 409 | in use on its most devices; `devices` lists them so one can be signed out |
| `people_limit`, `listens_used_up` | 409 | a group key's people, or the listens, are used up |
| `device_signed_out` | 403 | this device was signed out (renewal) |
| `token_ended`, `token_invalid` | 401 | the token has ended (redeem again) or is not one (renewal) |

The words never say "token": the listener has a key.

## A show's access rule

`GET` and `PUT /api/v1/shows/{show}/access`: `rule` is `public` (the default for a show with none) or `key`.
`opens_at_ms` makes the show public from that moment whatever the rule says (early access for keyholders, or the free part of a show).
`slate` is what the public is to hear while the show is keyed: `announcement` (a slate saying when the public programme returns and how to get a key), `fallback` (the fallback loop) or `teaser`; `slate_note` is a line for the announcement.
`slate_cart` (1.5) is the show's own slate: one of the station's carts with a recording (the show's own bank's or the station's; another is refused with 422), which the public hears on a loop while the show's window is open, for `announcement` and `teaser`. `null`, or left out, is the station's own slate below. `fallback` never plays the cart: it plays the fallback files first, then the default loop, never the station's slate file. A cart that is removed leaves `slate_cart` null; a cart whose file goes plays the station's slate. The control plane tells playout the show's slate (`keyed.slate cart <file> <gain dB>`, `keyed.slate fallback` or `keyed.slate station`) before it shuts the gate for the show, and again whenever playout says it holds another (every two seconds); it writes the same beside playout's socket (`keyed-slate`, next to `keyed.window_file`), so a playout that restarts mid-show starts with it.
Without a slate of its own (and before 1.5, whichever is chosen) playout plays the station's slate: the station's slate file when its data names one (`keyed.slate`) and it plays, else the station's fallback files while the folder holds one that plays, else the default loop WeaveSignal ships, else silence (a station with none of the three). Each is tried at every moment, as the programme's own fallback is: an empty fallback folder (a new station's) falls through to the default loop, and a file added to the folder later takes over by itself. No package writes `keyed.slate` in 1.3.2 (Compose, the Quadlets and the Cloudron package leave it out), so on them the public hears the fallback music or the loop; only a station that writes its own playout data can name a slate file. The choice is kept for the player's words and a later release.
`GET /api/v1/public/keyed-shows` and the player read `slate_note`.
`GET /api/v1/public/keyed-shows` lists the keyed shows without a bearer, with the lock, when each opens, where to get a key (`keys.get_a_key_text` and `keys.get_a_key_url`), and `on_now`: the keyed show whose window is open now, if one is.
The player's facts (`GET /api/v1/player`) say the same for the page: `show_id`, the show on now (the keyed show whose window is open, else the schedule's show on air), and `keyed`, whether its keyed window is open; the player finds the keyed show by that id, never by its name.
The studio's view carries `keyed` while a window is open: the show, whether playout keeps it from the public (`kept`, as playout answered at its last look, every two seconds; false is the alarm in the studio), whether playout answered at all (`confirmed`; false while it is away) and what the public hears meanwhile as playout says it (`public_hears`: `show` for the show's own slate (1.5), `slate_file`, `fallback`, `default_loop`, `silence`, or `listener_fallback` while playout is away). With `confirmed` false, `kept` and `public_hears` are what the listener process's fallback does by design, not something playout said: the studio words it as *not confirmed*; the desk's Playout panel (`desk.keyed`) says it in words. From 1.4 it also carries `end_ms`, the window's scheduled end in the station's clock, or `null` where there is [nothing to warn of](#the-warning-when-a-slot-runs-out).

Setting a rule is a producer's or an admin's, never an API token's: which shows are keyed is a person's decision.
`key` is refused (409) while playout answers that it has keyed shows off (its data's `keyed.enabled`), and (503) while playout does not answer: nothing would keep the show from the public.

## Tokens

`POST /api/v1/keyed/redeem` trades a key's text for a token; `POST /api/v1/keyed/renew` trades a token for a fresh one after reading the key again from the database.
A token is for **one show's window**: the show named with `show`, else the keyed show on now that the key opens, else the next one on the schedule (up to a fortnight ahead).
It is valid from the window's lead (`keys.window_lead_s` before it starts) to its tail and the HLS lag after it ends, and never past the key's own end.
A player renews about every `renew_in_s` seconds: the renewal is the device's place on the key, and where a signed-out device, a shortened key or a key that no longer opens the show is stopped.
A key **revoked or paused** is refused at once by the station and by every edge that reads the revoked list, whatever its token's life.
`GET /api/v1/listener-keys/signing` gives a key manager the station's figures: `renew_every_s`, `ends_soon_days` (when the player starts saying a key's end) and `device_hold_s` (how long a device holds its place after its last renewal); `POST /api/v1/keyed/devices` gives a key's holder `device_hold_s` with the devices.

The answer names the show (`show`), the token's `starts_ms` and `expires_ms`, what the key opens and until when (`key`: its id, kind, media, shows and window, never its label, note or text), and the keyed addresses with the token in their path (`urls`):

| Address | What |
|---|---|
| `urls.hls`: `<join.hls_url>/k/<show>/<token>/audio.m3u8` for a sound key, `…/live.m3u8` for a key with the picture | the keyed HLS the key opens: the sound alone for a sound key (which is refused `live.m3u8`, `wrong_media`); picture and sound for a `video` or a `both` key, with `audio.m3u8` beside it |
| `urls.opus`: `/listen/k/<show>/<token>/programme-keyed.opus` | the keyed Opus stream at the station; every key opens it, a `video` key too |
| `urls.mp3`: `/listen/k/<show>/<token>/programme-keyed.mp3` | the keyed MP3 stream, when the station's MP3 stream is on |

The token is `ks1.<claims>.<signature>`: the claims as compact JSON and an ECDSA P-256 signature (SHA-256, the 64-byte r then s), both in URL-safe base 64 without padding, about 200 characters.
It goes in the path, never in a query, so a playlist's relative addresses carry it to every segment.

| Claim | Meaning |
|---|---|
| `k` | the key's id (never its text) |
| `s` | the show's id: the one show it opens |
| `m` | `a` sound, `av` sound and picture: what a `video` and a `both` key are both given, so a key for the picture is heard through an edge on an older image too. `v` (the picture alone) is still read, and no key is given it |
| `nbf`, `exp` | valid from, valid until, in Unix seconds |
| `d` | the device's id, for the renewal; an edge ignores it |
| `l` | from 1.5: until when the token opens the show's keyed **stream** (`/listen/k/`), in Unix seconds, when that is sooner than `exp`: the moment the station stops serving the window's keyed listeners (its tail, and the 14 s they take to hear it to its end). `exp` is later by `keys.hls_lag_s`, for the show's HLS. An edge refuses `/listen/k/` from `l` and ends a stream then; tokens made before 1.5 have no `l`, and an edge goes by `exp` for them |
| `f` | from 1.5, only when later than `nbf`: from when the token opens the show's keyed stream (`/listen/k/`) at an edge: once the keyed show before it, when one is that close, has left a relay's keyed mount (that show's `l` and twice `keys.clock_skew_s` and a second more). An edge refuses `/listen/k/` before then; it does not affect the show's HLS. Worked out when the token is made: a keyed show put on the schedule just before it afterwards is taken into account at the next renewal |

**What an edge checks** (`deploy/images/edge/keyed.js`, on every playlist and segment, cache hits included): the signature, with the public key from `GET /api/v1/listener-keys/signing` (`public_key`, 87 characters, the edge's `EDGE_KEYED_PUBLIC_KEY`: it checks tokens and cannot make one); `nbf` and `exp` with `keys.clock_skew_s` of leeway; that the show in the path is `s`; that `m` covers what is asked for (the audio rendition needs sound, the rest video); and that the key is not on the revoked list (`EDGE_KEYED_REVOKED_URL`, `GET /api/v1/keyed/revoked`, read every half-minute).
It needs no call to the control plane per request.
The edge ignores the unused bits of the signature's last character: 64 bytes take 86 base64 characters, and the last holds 2 bits of the signature and 4 bits that stand for nothing, so 16 spellings of that character decode to the same signature, and the edge passes each of them.
This is harmless: every spelling carries the same signature over the same claims, so it opens only what the issued token opens, for the same show and window, and a revoke stops it the same way; nothing in a token can be changed and no token can be made this way.
The station itself (the origin's keyed routes and renewal) takes only the spelling it issued, with those bits zero: a respelt token is refused there, and through an edge it gets only what the edge serves without asking the origin (its HLS cache, and the keyed stream from a relay beside it).
Behind the signature sits a small trait in the control plane (`TokenSigner`), with one implementation, P-256; the edge's njs cannot check Ed25519, which is why it is not used.

A token is for memory, not for storage: the player keeps the key (so the next visit can redeem again) and the device id.

## How a keyed show is kept from the public

A keyed show's **window** is its episode's air time (or up to the show's `opens_at`), from the schedule, with margins: it shuts `keys.window_lead_s` (3) before, and stays shut `keys.window_tail_s` (5) after the end plus the desk's profanity delay, which the control plane adds as the desk reports it.

| Where | What it does |
|---|---|
| playout | while a window is open the **public gate** is shut: the public programme is the slate, and a second feed carries the keyed programme to the listener process. The control plane opens it from the schedule, writes its state beside playout's socket first (so a playout that restarts mid-show starts shut), and asks playout every two seconds how it stands; a refusal is a notice in the studio |
| the listener process | the public mounts take the gated feed and never hold a keyed sample; the keyed mounts (`programme-keyed.opus`, `.mp3`) take the keyed one, are reachable only through the control plane, and are taken down and up at the end of each keyed show, which drops every keyed listener. A listener of the listener process is about 11 to 13 s behind playout (its server holds each mount about 12 s), so key holders are dropped about 14 s after the window's tail, when they have heard the show to its end; until then no stream of the next keyed show starts (`code: changing_show`), since the mounts' buffer may still hold the last one's end. When a keyed show starts while the last one's holders are still being served (until about 14 s after its tail; from 1.4 this includes a show that starts a few seconds after the last one's tail, not only one whose window touches it), the keyed feed is silent until they have been dropped (`keyed.mute`), so they never hear the next one's start; the next show's holders miss its first seconds. The legal logger records the keyed feed: what key holders heard, which outside keyed shows is what everyone heard |
| now playing | while a window is open, `GET /api/v1/now-playing`, its events and the `now_playing.changed` webhook name only the show (`now.kind` `show`, `now.title` the show's name, no artist or album) and leave out `next`; the tracks are not told to anyone without a key. The studio's own Playout view still shows them. It follows the window as the stream does, behind playout by the listener delay, so it names the show when listeners hear the slate and the tracks again when they hear the public programme |
| the station's keyed paths | `/hls/k/…` checks the token on every file and serves the public segments and that show's, never another keyed show's (the start-up files below are served to every holder of a token that opens them); `/listen/k/…` checks it and carries the keyed stream from the listener process, ending it at once when the key is revoked or paused, the token ends or the window closes |
| the public HLS (`/hls/`) | its playlists answer 403 (`code: keyed`) while a window is open and for `keys.hls_lag_s` (30) after; no segment written in that time is served, whatever a playlist says. The times the gate was shut are kept in the database, so this holds across a restart. The player plays the public sound (the slate) in its place meanwhile, and a key's holder the keyed HLS. A segment or a media playlist is judged by when the desk wrote it; the desk's **start-up files** are not, since they hold no programme and the desk writes them once, when its HLS starts: the two multivariant playlists (`live.m3u8`, `audio.m3u8`: the renditions, their bandwidths and codecs) and each rendition's initialisation segment (`v0/init00000.mp4`, `audio/init00000.mp4`, and `v1/`, `v2/` for more rungs: the codec's settings and no picture or sound). From 1.3.4 a desk that starts during a keyed show no longer leaves the public picture refused after it, nor refuses it to another keyed show's key holders; they are still held back with the playlists while a window is open. A file is judged by the time it was last written. From 1.4 a segment or a media playlist written more than 12 hours ago is served by no route, public or keyed (404, or 403 for a playlist while a window holds the public HLS back): the station keeps the shows' recorded shut times for a day only, so it cannot judge an older file. Before 1.4 the code allowed such files to be served without a key when a desk kept running with video on but its picture had stopped being written (a writer that hangs, or a picture thread that died) after a keyed show; this was read in the code, not seen. A stopped desk serves no file at all, and a desk empties its HLS folder whenever its video starts. Something that gives an old file a new time (copying files into the HLS folder by hand) makes the station judge it as just written |
| the podcast feed and episode files (from 1.3.3) | while the show is kept for people with a key, for as long as the rule says so and not only during a window: its feed lists no episode, `GET /api/v1/public/episodes` leaves the show out, and `/media/episodes/` answers 404 for every file one of its episodes names, a file it shares with a public show included. They are back when the show is public again, or has opened to everyone. The feed may be cached for 5 minutes and the list for 30 s; what was downloaded before, or is held by a podcast app, a directory or a CDN, cannot be called back. There is no private feed for key holders |
| RTMP out | every destination is sent to the desk turned off from `keys.rtmp_lead_s` (15) before a window's lead to its tail and the HLS lag after, and back on by itself after |
| an edge | checks keyed HLS as above, and judges no file by when it was written: it passes on what the station serves it, and keeps only answers of 200 and 404. From 1.5 it serves keyed **sound** too when a relay beside it carries the keyed mount ([Keyed sound through an edge's relay](#keyed-sound-through-an-edges-relay)); before 1.5 it did not |

**Not covered in 1.3.2 and 1.3.3:**

- A keyed show **stays keyed until the end of its slot** in the schedule (or until it opens to everyone, if that is sooner), and no longer: it does not wait for the presenter to finish. A show that **overruns** its slot is not followed: what the desk sends after the end, the tail and the delay is the next show's, and public. End on time, or lengthen the episode. From 1.4 the desk [warns of it](#the-warning-when-a-slot-runs-out); the warning changes nothing about what the public hears.
- **A key holder hears the show about 13 s after playout plays it**, because the listener process holds a 12 s burst on every mount, and a keyed stream starts that much behind. The window's tail covers it, and key holders are dropped about 14 s after it, when they have heard the end; a keyed show straight after another therefore starts its stream up to 14 s late. This is accepted for 1.3.2 and is to be shortened later (a smaller burst on the keyed mounts), which would also shorten the wait.
- `keys.hls_lag_s` is a bound on how long after a moment the desk's HLS may still write it, **not measured on a real desk yet**; it is generous so that the error can go one way only (a public moment held back).
- (Until 1.5: no personal stream address for radio apps, and no keyed sound through relays. Both are in 1.5: [A personal stream address](#a-personal-stream-address), [Keyed sound through an edge's relay](#keyed-sound-through-an-edges-relay).)
- (Until 1.5: no slate of its own for each show; every keyed show played the station's one slate. From 1.5 a show can have [its own recording](#a-shows-access-rule).)
- A device signed out, or a key narrowed to other shows, keeps a token it already holds until its next renewal, at an edge until the token ends.

## A personal stream address

> **From 1.5.**

A key can have one **personal stream address**, for a radio app, a smart speaker's or a car's stream player, or a relay: anything that plays a stream address and cannot type a key or renew a token.
Staff make it on the key's page (**Stream address**, **Make one and copy it**) or with `POST /api/v1/listener-keys/{id}/address`; the answer is `…/members/<address>.opus`, and `…/members/<address>.mp3` when the station has its MP3 stream on, at the station's public address (`join.public_url`).
`POST /api/v1/listener-keys/{id}/address/show` gives it again (logged, `address_shown`); making it again gives a new one in place of the old (logged, `address_made`); `DELETE` takes it away (`address_removed`).
A key whose text is replaced gets a new text and **no** address: make one again for the new key.

**What it plays.** The keyed show on now that the key opens, from the same keyed stream as `/listen/k/`, carried by the control plane so that it can end it.
At any other time it answers `403` with a `code`, and a radio app shows that it cannot play:

| `code` | When |
|---|---|
| `not_on_now` | no keyed show is on now (outside the window and the time its listeners take to hear it to the end) |
| `does_not_open_show` | the keyed show on now is one the key does not open |
| `changing_show` | one keyed show is handing over to another: while the last one's listeners are still being served (about 14 s after its tail) and for 11 s after (twice `keys.clock_skew_s` and a second), so that a relay carries the next show only once every edge has stopped passing the last one's tokens |
| `paused`, `revoked`, `ended`, `not_yet_valid` | the key's own state and window |
| `too_many_devices`, `people_limit`, `listens_used_up` | a limit of the key |
| `not_recognised` | not an address of this station: counted as a wrong key against the address it came from (`keys.failures_per_ten_minutes`) |
| `too_many_tries` | too many tries from one address (`keys.redeem_per_minute`) or too many wrong ones |

`HEAD` answers as `GET` would begin and counts nothing.
The address is a random secret of 128 bits (32 hex digits), not the key's text and not a signed token: the station looks it up at every connection, so nothing about it outlives a revoke.
It is kept sealed, as a key's text is, with a keyed hash to find it by; changing the token key leaves it unreadable and finding nothing (make a new one).
The station leaves it out of the paths it logs, and the Cloudron package's web server keeps no access log for `/members/`.
On the Compose route it is served over HTTPS only (plain HTTP sends every other path to HTTPS): an app that cannot play HTTPS cannot use it.

**Devices and listens.** The same key, app (as it names itself) and network address are one device of the key, so an app that reconnects keeps its place; another app, or the same app on another network, is another device and counts against the key's device limit (a machine key has none).
A connection begins a listen as entering the key does, and one that comes back within `keys.listen_gap_s` carries on the same listen.
**A refused connection uses nothing**: the show on now, the key's state and the keyed stream are checked before the key's limits are touched, so an app or a relay that tries again every few seconds between shows uses no device and no listen.
The device appears on the key's page as *VLC (stream address)* or the like, with **Sign out**.

**An open stream ends**

- within a few seconds when the key is revoked or paused (the revoked list is read every 2 s; measured: see the test below);
- at the key's end, and when the show's listeners are dropped after its window;
- within 15 s when the address is taken away or replaced, its device signed out, or the key narrowed so that it no longer opens the show: the stream reads the key again that often, which is also its device's sign of life.

**Not served by edges.** An edge answers 404 on `/members/`: its check of a signed token cannot count a key's devices.
A relay beside an edge reaches the keyed mount with a machine key's address instead, and the edge checks each listener's own token ([below](#keyed-sound-through-an-edges-relay)).

Tested by `tests/keyed/run-stack.sh` (`ONLY=address`, crates/control/tests/keyed_address_stack.rs) through the real playout and listener process.

## Keyed sound through an edge's relay

> **From 1.5.**

A relay beside an edge (the relay image, [Edge images](/docs/reference/edge-images/)) can carry the station's keyed mount, so that key holders' sound comes from the edge and not from the station, as the public stream's does.

- **The relay pulls it with a machine key's address.** Make a key of kind **Machine** that opens every keyed show (or the ones the relay is for), give it a stream address, and set the relay's `RELAY_KEYED_ADDRESS` to the address's 32 hex digits (or `RELAY_KEYED_ADDRESS_FILE`). The relay then carries `/programme-keyed.opus` (`RELAY_KEYED_MOUNTS`; add `/programme-keyed.mp3` when the station has its MP3 stream on), pulled from `/members/<address>.opus` (`.mp3`). It is refused outside keyed shows and tries again every `RELAY_RETRY_S` (15 s), so the relay picks a keyed show up within about 15 s of its window opening. Revoke the machine key, or give it a new address, to cut the relay off.
- **The relay takes no listener of its own.** Icecast takes everyone who reaches it, so with keyed mounts the relay refuses to start unless `RELAY_BIND` is loopback; the edge beside it (`EDGE_RELAY`, the same machine or pod) is the only door.
- **The edge checks every listener's token** (`EDGE_KEYED_PUBLIC_KEY`), at `/listen/k/<show>/<token>/programme-keyed.opus`, the address a key's redeem already gives, on the edge's host instead of the station's. It refuses a token for another show, a revoked key (the revoked list, `EDGE_KEYED_REVOKED_URL`), a token past its `l` claim, and one before its `f` claim; it ends an open stream at `l` and within one reading of the revoked list (`EDGE_KEYED_REVOKED_EVERY`, 30 s by default) of a revoke or pause. Nothing keyed is cached: the stream answers `Cache-Control: no-store`.
- **One mount, one show at a time.** The relay's keyed mount carries whatever keyed show is on now. When the station stops serving a show's keyed listeners, it ends the relay's pull too (its listeners are dropped), and lets the next show reach the relay only some seconds later (twice `keys.clock_skew_s` and a second), while every edge has stopped passing the last show's tokens from their `l`. The next show's tokens open the stream at an edge only from their `f`, once the last show has left the relay. Keep `EDGE_KEYED_SKEW` no larger than the station's `keys.clock_skew_s`.
- **The cost:** through a relay, a keyed show straight after another starts up to about 40 s late (the 14 s the last show's listeners take to hear it to its end, the 11 s wait, and up to 15 s for the relay's next try); after a public stretch, up to about 15 s late. A revoke reaches an edge's stream within its revoked-list interval, not within 2 s as at the station.

Tested by `tests/keyed/run-stack.sh` (`ONLY=relay`, crates/control/tests/keyed_relay_stack.rs) with the edge and relay images: two keyed shows back to back through one relay; A's holder, trying again every second with A's token after A, never hears B, and B's holder, trying from before B's start, never hears the end of A.

## The warning when a slot runs out

From 1.4 the studio is told when a keyed show is about to run, or has run, into public time. It is a warning only: the gate follows the schedule as in the table above.

- **The countdown.** In the desk's Playout panel (*What the public hears now*), for the last two minutes of the slot by the station's clock: how long is left, and that what the studio sends after it is public. From the scheduled end until the window closes (the tail and the delay) the panel says that the slot has ended.
- **The notice.** When the window closes with the station in live mode and someone on air at the desk, the desk shows *Keyed time is over and the studio is on air*, once for that slot (`keyed.overrun`). It looks once, at that moment: someone who goes on air later is not warned.
- **No notice when another show's slot starts as the keyed one ends** (at its end, or before it, overlapping). The station cannot tell the keyed show's presenter from the next show's, and someone on air then is taken to be the next show's, who took over on time. So **a real overrun there goes unwarned**: if the keyed show itself runs on into the next show's slot, the desk is counted down to the end as usual, and then says nothing, while what the studio sends is public. Where a keyed show is followed straight away by another, end it on time, or lengthen its episode before the end. When the next show starts later, even by a second, the notice is given.

Neither appears when the show **opens to everyone** at a set time at or before the slot's end (that is planned, and the panel says when), nor when another keyed slot follows directly, with no moment of public time between. No notice is posted when the show is made public, or its episode is removed, while it is on. No countdown is drawn in automation mode, or while the panel's alarm says everyone hears the show already.

## Limits on guessing

Per address (an IPv6 address counts as its /64, and behind the proxy `join.forwarded_for` must be on, or every listener shares one address): `keys.redeem_per_minute` redeems, and `keys.failures_per_ten_minutes` wrong keys, after which that address is refused with `429` and `Retry-After`.
A device may renew ten times a minute.
Lost-key requests are limited per address (`keys.lost_per_hour`, `429`) and per email address (three an hour, answered the same and sending nothing).

## Which show a page names

Every page that names the show on air takes the schedule's show, as the desk's heading does (1.3.2): the player's `show` (which names the show its `show_id` does, a keyed window's margins included), the join page's, a moved pass's fallback and the desk's slate words.
Between shows they name the station's `[studio] show` setting, never the show that was last on air.
The join page's facts (`GET /api/v1/pass`) carry `show_id`, the show the invitation is for (a rehearsal link's rehearsed show, a moved pass's show, else the show on now), and `keyed`, whether that show needs a key now (its rule says `key` and it has not opened to everyone): the join page says who will hear a guest of a keyed show, and that the guest needs no key.

## The lost-key request

`POST /api/v1/keyed/lost` with an email address always answers `202` and the same words, whether a key matched or not, and does its work after the answer, so it takes the same time either way.
With the station's mail set up it emails the key's link to the address; without it, the request is logged on the matching keys (`lost_key_asked`) for staff to send the key themselves.
The answer is `{ "message", "mail" }`: `mail` says whether the station sends email, and the message follows it ("the station is sending it now", or that the station sends no email and its staff can see the request). `mail` is about the station, never about the address, so the answer is still the same whether a key matched or not. `GET /api/v1/public/keyed-shows` carries the same `mail`, so the player can say which before anyone asks.

## Key families and the leak report

A **family** is a label for keys issued together, one per recipient: a named list, or a number of anonymous keys (`Ticket 001`, `Ticket 002`).
Every copy is its own key, so a key found where it should not be says whose it was: `POST /api/v1/listener-keys/find` with its text names the key and its family.
`POST /api/v1/listener-keys/{id}/replace` revokes one key and issues another to the same recipient in one call (name, note, email, family, shows, window, limits and the listens already used carry over); every other key stays alive.

The **leak report** (`GET /api/v1/listener-keys/leaks`, optionally for a family) lists each key with its first and last use, listens, devices, distinct addresses (ever, in 24 hours, in seven days), the most new addresses in one hour, and a `score` with its `reasons`, highest first.
The score is a hint, a sum of three signs:

- each address beyond what the key allows in the last seven days counts 2 (a personal key allows its device limit, three if there is none; a group key that many times its people);
- each device beyond that allowance counts 5;
- three or more new addresses within an hour counts 10, and 2 for each one beyond the third.

A phone on mobile data changes address, which is why the report sums several signs and says which.
An address is never shown: the station keeps a keyed hash of it, cut to 64 bits, and of the use records only the hour, the device and the hashed address, for `keys.use_records_days` (90 by default; ADR-0122).
The score does not stop anyone from passing a key on; it tells staff which key to replace.

## The token key

A key's text is kept sealed (ChaCha20-Poly1305, the key's id as associated data) and found by a keyed hash; an email address and a listener's address are kept only as keyed hashes; tokens are signed with an ECDSA P-256 key made from a secret of its own; each is derived, under its own label, from the station's token key (`WEAVESIGNAL_CONTROL_TOKEN_KEY`, else one derived from the station key).
**A station with keyed shows sets `WEAVESIGNAL_CONTROL_TOKEN_KEY` itself** (the Cloudron package does): changing the token key, or the station key it was derived from, changes the public key every edge holds, so each edge's `EDGE_KEYED_PUBLIC_KEY` must be set again.
**Changing that key makes every sealed text unreadable and no typed text find its key.**
Staff are told to replace the keys (`409` from the reveal and export routes, and listeners are told "not recognised").
A station that rotates its station key and wants its keys to survive sets `WEAVESIGNAL_CONTROL_TOKEN_KEY` first.
With no key at all, keys fail closed: none can be made and none redeemed (`503`).

## Who may

| Who | Keys | Rules and erasure |
|---|---|---|
| a producer, an admin, the station key | everything under `/listener-keys` | a producer or admin sets a show's rule; erasing a key is an admin's |
| an API token with `keys:manage` | everything under `/listener-keys` except erasing a key | reads a show's rule; never sets it |
| a presenter or a screener | refused (403): keys hold names and emails and the means to listen | |

## Events

`key.first_used` and `key.ended` (reason `expired`, `revoked` or `replaced`) go to [webhooks](/docs/reference/integrations/#events-out), with the key's id and the label staff gave it, so that a shop can find its own record, and never its text or an email address.
`key.ended` for an expired window is sent by a sweep every five minutes, once, across restarts; the same sweep deletes use records older than `keys.use_records_days`.
