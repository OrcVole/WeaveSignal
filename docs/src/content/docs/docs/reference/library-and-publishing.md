---
title: "The library and publishing a podcast episode (the station's side)"
description: "From 1.5: what the station takes into its music library and into a podcast feed, the limits, who may do what, how a refusal is told apart, listening for staff, Play between shows, the caller rule, keyed shows and taking an episode down."
type: reference
status: draft
last_verified: 2026-12-06
---

This page describes what the station does, from WeaveSignal 1.5.
The studio app's [Library tab](/docs/reference/surfaces/library/) and the episode editor's [**Podcast** panel](/docs/reference/surfaces/calendar/#calendarepisode-publish) use these routes; the [API reference](/docs/reference/api/) lists every field.
The operator's decisions are ADR-0299 (the library, roles, publishing, consent) and ADR-0310.

## Limits

| What | Longest | Largest | Notes |
|---|---|---|---|
| A library track | 3 hours (`playout.library_max_seconds`) | 700 MB (`playout.library_max_upload_mb`) | any sound file the media worker reads: WAV, FLAC, MP3, Ogg Vorbis or Opus, M4A |
| A podcast episode, MP3 | 3 hours | 700 MB | published as it is: never cut, converted or made louder |
| A podcast episode, M4A | 3 hours | 200 MB | 3 hours at about 148 kbit/s; writing an M4A's or an Opus file's tags reads the whole file into the station's memory (measured: 1.3 to 1.6 times its size), so it is held lower, and one file is tagged at a time |
| An episode's Opus copy | 3 hours | 200 MB | optional, beside a published MP3 or M4A |

A file up to a second over its limit is taken: an encoder's padding adds a few milliseconds to a file exported at exactly three hours.
Every upload, and the FLAC a track becomes, must leave `playout.library_min_free_mb` (1 GB by default) free on the disk; one that would leave less is refused before or while it arrives.
An upload is written to disk as it arrives and converted a piece at a time, so a long file does not fill the station's memory.
What a broken connection or a restart leaves behind is removed at the next start.
Both packages' proxies pass 700 MB; [on Cloudron](/docs/how-to/install-on-cloudron/) Cloudron's own proxy sits in front and has not been measured with a file this size.

## Who may do what

| | Admin | Producer | Presenter | Screener | API token |
|---|---|---|---|---|---|
| See the library, its space, Play between shows; listen to a track | yes | yes | yes | no | reads with `playout:read`; never listens |
| Add, change, switch off or delete a track | yes | yes | no | no | `library:write` |
| Change Play between shows | yes | no | no | no | no |
| See an episode's podcast state; listen to its file | yes | yes | yes | no | no |
| Publish, replace, add the Opus copy, unpublish | yes | yes | their own show only | no | no |

The station key counts as an admin.

## Refusals

A refusal of an upload carries `kind` beside its sentence, so the studio can say what to do without reading the words:

| `kind` | Status | Means |
|---|---|---|
| `too-big` | 413 | larger than the station takes |
| `too-long` | 422 | longer than the station takes |
| `not-audio` | 422 | not a sound file the station reads, or damaged |
| `not-podcast` | 422 | a sound file, but not an MP3 or an M4A (or, for the copy, not Ogg Opus) |
| `needs-details` | 422 | a track whose tags give no title or artist; nothing was kept: send it again with them (`tags` says what the file had) |
| `no-room` | 507 | it would leave less than the reserve free |
| `broken` | 400 | the upload did not arrive whole |
| `not-aired`, `keyed`, `callers-not-kept` | 409 | see below |
| `caller-answer` | 422 | say whether a caller is heard in the file |

## The library

A track added without a title or an artist takes them from the file's own tags.
The list can be searched (title, artist, album) and filtered by category, length, loudness against the library's level, and whether a track is switched on; it is sorted by title, artist, category, length, loudness or the date added, and given a page at a time with the totals.
Each track says who added it (from 1.5) and how many times the planned log plays it in the next 24 hours.
Switching a track off keeps it and its words; automation stops choosing it, and the plan from the next hour is made again.
Deleting a track deletes its file; what it already played stays in the per-play log.

**Play between shows** writes one clock, `Between shows`, that plays the ticked categories in turn, and makes it the default clock (the hours the week gives no other clock).
A default clock set another way is never replaced without being asked (409, then `replace: true`).

## Listening, for staff

A track's FLAC and a published episode's file can be fetched by staff, with ranges, so the studio can play them on the person's own computer; they never reach the desk or the stream.
An audio element cannot send the sign-in, so the studio first asks for a ticket (`POST …/listen`): a path that opens that one file for 15 minutes.
A ticket ends with a restart of the station.

Where the station's own address is behind a login that an audio element cannot pass (Cloudron's), the station sets `publishing.listen_public`: the ticket is then a whole address on the public address (`publishing.public_url`), which passes those two audio routes with a ticket only, and the studio uses it as it is.
Anyone who has that address can fetch that one file until the ticket ends; the studio never shows or logs it.
Off by default; the Cloudron package turns it on when its public domain is the public address ([Install on Cloudron](/docs/how-to/install-on-cloudron/#keep-the-station-private)).

## Publishing an aired episode

Only an episode that has aired can be published.
Staff upload the finished MP3 or M4A; the station checks what it is and how long, writes in the episode's title, its card and its tags, and publishes it in the show's podcast feed and on its page.
**Replacing** publishes a new file and deletes the old one (and its Opus copy) once the new one is in; until then the old one stays public.
**Unpublishing** takes it out of the feed and deletes the station's files. Copies people downloaded cannot be called back.

### Callers

- If the station saw a caller on air while the episode aired, any file published for it counts as having a caller, whatever is answered; the station keeps that count even when the caller's consent has gone.
- Otherwise the person publishing must say whether a caller is heard.
- An episode with a caller follows the **programme recordings** period of the station's [retention setting](/docs/how-to/set-retention/): the station takes it down and deletes its file when that period, counted from when the episode aired, ends. The date is worked out from the setting in force at the time, and the station checks every ten minutes.
- Where that period is nothing (callers are told their call is kept only until the show ends), an episode with a caller is refused.

### Keyed shows

While a show is [kept for people with a key](/docs/how-to/keep-a-show-for-people-with-a-key/), nothing of it is published: its feed lists no episode, its files are not served, and a new publish is refused (`keyed`).
A file published before the show was keyed stays at the station: staff can listen to it and unpublish it.

### The older route

`PUT …/episodes/{e}/files`, which names files already in the station's episodes folder, follows the caller rule from 1.5 (a caller the station saw counts, and comes down with the period; refused where nothing is kept after the show), and only the show's presenter, a producer, an admin or a token with `shows:write` may use it. It still takes files for an episode not yet aired, or a keyed show's: neither is served until the episode has aired and the show is open.
