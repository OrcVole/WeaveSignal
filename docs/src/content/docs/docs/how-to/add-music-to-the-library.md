---
title: "Add music to the library and choose what plays between shows"
description: "From 1.5: add tracks to the station's library from the studio app, give them a category, listen to them, switch one off or delete it, and tick the categories automation plays when no show is on air."
type: howto
status: draft
last_verified: 2026-12-06
sidebar:
  order: 11
---

From 1.5. The **library** is the station's music: what automation plays when no show is on air.
An admin or a producer adds tracks; an admin chooses what plays between shows.
A sound you fire by key is a cart ([Add your own cart](/docs/how-to/add-your-own-cart/)), and a finished show for the podcast feed is published from its episode ([Publish a podcast episode](/docs/how-to/publish-a-podcast-episode/)).

## Add tracks

1. Open the **Library** tab (`Ctrl+7`) and press **Add tracks…** (`N`).
2. Press **Choose files…** and choose one file or many.
   The line beside the button says what your station takes: the kinds of file, the longest track and the largest file.
3. Choose the **Category for these files**. A category is a name of your own, in small letters: `music`, `ceilidh`, `ident`, `late`.
   **New category…** makes one.
4. Carry on working. Files go one at a time, and going to another tab does not stop them: the **Library** tab shows how many are still to go.

Each file says where it is: **Waiting**, **Sending** with how far it has got, **Checking** while the station measures its loudness, then **Added**.
The title, artist and album come from the file's own tags.

- **Needs details**: the file's tags had no title or no artist. Type them on the row and press **Add to the library**.
- **Refused**: the row says why, with your station's own limit. A file that is too long or too big has to be made shorter or smaller; a file that is not sound cannot be added.
- **Stop** stops one file at once. The station keeps nothing of it, and **Send again** sends it again.

When all are in, press **Done**.
If the tracks went into a category that nothing plays yet, the line above the list says so.

## Listen to a track

Press the **Listen** button at the start of a row, or `Space` with the row marked.
The sound plays on your own computer only; listeners never hear it.
If the desk is on air and you are near an open microphone, listen in headphones.

## Change a track, switch it off, or delete it

Press a track's title to open its page.

- Change its **words** (title, artist, album, label, ISRC, category) and press **Save**.
- **Off** keeps the track and its words, and automation never picks it. **On** brings it back.
- **Delete track…** asks first, and deletes the track and its sound. What it already played stays in the station's log.

Changing a track's category, switching it on or off and deleting it change what plays, so they are held in a window that is [preparing a show](/docs/how-to/prepare-your-show/).

## Choose what plays between shows

An admin's. Beside the list, under **Play between shows**:

1. Tick the categories the station should play when no show is on air.
2. Press **Save**. Nothing changes until you do.

The station then plays the ticked categories in turn. The order within an hour is the station's.
If your station's clocks were set up another way, through the API, the panel says so and asks before it replaces the default clock.

## Space

The foot of the tab says how much space is free where the station keeps its sound.
**SPACE LOW** is a warning. At **NO ROOM** the station takes no more sound until space is freed: delete tracks you no longer play, or ask whoever runs the server for more disk.

Every panel of the tab is described in [The Library tab](/docs/reference/surfaces/library/).
