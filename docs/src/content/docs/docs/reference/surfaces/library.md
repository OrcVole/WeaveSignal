---
title: "Library tab"
description: "The studio app's Library tab by panel name: the list of the station's music, a track's page, adding files with their progress and Stop, listening on your own computer, Play between shows, the space the station has left, and what the tab says when it cannot show the library."
type: reference
status: draft
last_verified: 2026-12-06
sidebar:
  order: 9
---

The Library tab (`⌃7`, from 1.5): the station's music, which automation plays when no show is on air.
An admin and a producer add and change tracks; a presenter looks and listens; a screener's window has no Library tab, and nor has the website's sandbox.
The tab was driven in Chromium against a stand-in station; it has not yet been tried by hand in the desktop app's own window.

> Three stores stay apart. The **library** is music for automation, on this tab.
> A **cart** is a short sound you fire by key, on the [Carts tab](/docs/reference/surfaces/carts/).
> A **podcast episode** is a finished show published from its episode, on the [Schedule tab](/docs/reference/surfaces/calendar/#calendarepisode-publish).

Every limit the tab prints (the longest track, the largest file, the space the station keeps spare) is the one the station states; none is the studio app's own.
What the station takes and refuses is in [The library and publishing](/docs/reference/library-and-publishing/).
Each panel is a heading below, named as it is on screen (ADR-0070).

## `library.toolbar`

The tab's name and **Add tracks…** (`N`).
In a presenter's window the button is not drawn; the line reads *You can look and listen. A producer or an admin adds and changes tracks.*

## `library.list`

Every track, by title, 200 at a time with **Show more**.
The head says how much there is: *1,204 tracks · 73 h 40 min · 6 switched off*, or *38 of 1,204 tracks* while a search or a filter narrows it.
The search (`/`) looks in titles, artists and albums; the four boxes beside it narrow by category, length, loudness and whether a track is on; **Clear the filter** undoes them.
A column's head sorts by it, at the station.

| Column | Says |
|---|---|
| (the first) | **Listen**, or **Pause** while it sounds |
| Title | the title, and the album under it; pressing it opens the track's page beside the list |
| Artist | the artist |
| Category | the category, and *not played between shows* when no clock plays it |
| Length | minutes and seconds |
| Loudness | how loud the file came in (LUFS), and what the station does about it: *played 6.2 dB quieter* |
| Added | the date and who added it; *before 1.5* for a track from an older station |
| Playing | **On**, or an **OFF** chip for a track that is kept and never picked |

`↑` `↓` move a row, `⏎` opens it and `Space` listens, while the focus is on the list.

## `library.track`

A track's page, beside the list. `Esc` closes it.

- **Listen**: the sound plays on your own computer only, and listeners never hear it. A position bar moves through the track (`←` `→` on it). One sound plays at a time, and leaving the tab stops it. While the desk is on air the page reminds you to keep it in headphones near an open microphone.
- **The facts**: length, the loudness as it came in and what the station adds or takes away to meet its own level, the true peak, who added it and when, and how often the planned log plays it in the next 24 hours.
- **The words** (an admin and a producer): title, artist, album, label, ISRC and category, with **Save** once something has changed. Only what changed is sent. A new category is small letters, digits, `-` and `_`.
- **Playing**: **On** and **Off**, one press each. Off keeps the track and its words; automation never picks it.
- **Delete track…** asks first (`library.delete`).

A presenter's page has the same facts and the words as text, and nothing to change.
In a window that is preparing a show the words can be changed, and the category, On, Off and Delete cannot, because they change what plays; the page says so.
While the words have changes that are not saved, another row does not open: the page says *Save or discard the changes first*.

## `library.upload`

The files being added, one row each. **Add tracks…** opens it; in a browser, sound files can also be dropped anywhere on the tab (the desktop app takes files through its chooser only).
Files go one at a time, in the order shown, and go on while you work on another tab: the **Library** tab then carries the number still to go.

| Word | Means | On the row |
|---|---|---|
| **Waiting** | its turn has not come | **Name it…**, **Remove** |
| **Sending** | on its way: how far, and about how long is left | **Stop** |
| **Checking** | sent; the station is reading it, measuring its loudness and making its own copy | **Stop** |
| **Added** | in the library, with its length and loudness | **Show in the list** |
| **Needs details** | the file's tags gave no title or no artist, and the station kept nothing | type them, then **Add to the library** |
| **Refused** | the station does not take it, and the row says why with the station's own limit | **Remove** |
| **Stopped** | you stopped it; nothing of it was kept | **Send again**, **Remove** |
| **Link lost** | the link to the station dropped three times on this file; nothing of it was kept | **Try again**, **Remove** |

**Stop** is one press and does not ask: nothing is lost that **Send again** does not bring back.
**Stop all…** asks, and says how many are already added and stay.
**Category for these files** sets the category of every file not yet sent; **Name it…** types a title and an artist for a file whose tags you do not trust.
A file larger than the station takes is refused before any of it is sent.
When all are done, **Done** closes the panel and a line says what was added, and whether its category is played between shows yet.

## `library.play-between`

**Play between shows**: the categories automation plays when no show is on air.
An admin ticks categories and presses **Save**; nothing changes until then. Everyone else reads it: each category, *played* or *not played*.
Each category says how many tracks it has, their length together and how many are switched off.
With nothing ticked, the panel says what the station plays then.
Where the station's clocks were set another way (through the API), the panel says which clock is the default and offers **Replace the default clock…**, which asks first.
The order within an hour is the station's.

## `library.space`

The footer: how many tracks the library holds and their size, and how much space is free where the station keeps its sound.
**SPACE LOW** comes when less is free than the station's own warning mark; **NO ROOM** when an upload would leave less than the station keeps spare, and **Add tracks…** then says why and what frees space.
A station that does not say how much is free is reported as that, with no figure.

## `library.delete`

*Delete Harbour Road by Firth Lights?* The station deletes the track and its sound.
The question says how often the track is planned in the next 24 hours, and offers the gentler way: **Switch it off instead**.
**Keep it** has the focus.

## `library.unready`

What the tab says in place of the library when it cannot show it:

| It says | When |
|---|---|
| *The Library came with WeaveSignal 1.5, and this station runs 1.4.0* | the station is older than 1.5 |
| *The library is not set up at this station* | the station has no library folder; its own sentence is under the words |
| *The station refused* | any other refusal, with the station's own sentence |
| *The station did not answer* | the link is down; **Try again** |

## When it is not connected

The list stays as it was last read and says when that was. Listening, saving and adding wait for the link; a file on its way is tried again by itself when the link is back.
