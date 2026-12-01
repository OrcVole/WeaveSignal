---
title: "Play a playlist: a running order of carts with one key"
description: "Make a playlist from the carts on your wall, put it on the desk, play it with F8 from any tab, let it play through by itself, and what it does at the end of your show, after a fault, and when a sound is removed."
type: howto
status: draft
last_verified: 2026-11-30
sidebar:
  order: 10
---

From 1.4. A **playlist** is a running order of carts: the sounds already on your cart wall, in the order you want them, with one key to play the next.
It is for a DJ with music: you stay on the Desk tab and press `F8` for each track, or let the list play on by itself while you talk to a guest.

A playlist holds carts, not files: [put the sound on the wall first](/docs/how-to/add-your-own-cart/), then into a list.
A cart is at most 10 minutes long unless your station is set otherwise.

## Make one and put it on the desk

1. Open the **Carts** tab (`Ctrl+3`) and press **Playlist…** beside the bank tabs.
2. Type a name under your show, or under the station, and press **New playlist**.
   Your show's own playlists are yours, a producer's and an admin's to change. The station's are shared: any show may use them, and they hold the station's carts only.
3. Press **Put on the desk** on the new list, then **Done**.
   The playlist's column appears to the right of the wall. Nothing has started.
4. Press **Add…** in the column, tick the carts in the order you want them (or **Take the whole bank, in key order**), and press **Add**.
   They go at the end of the list. To change the order, put the focus on a row (`Tab`, then `↑` `↓`) and use the arrows on the row; **Remove** takes a row out and leaves its cart on the wall.

A pad on the wall never adds to a list: on air a pad fires.

## Play it

| Key | Does |
|---|---|
| `F8` | plays the track marked **NEXT**, and moves the mark down one. A track of the list that is playing fades out as the new one starts |
| `F9` | stops the list's track with a short fade. The mark stays, and nothing else starts |
| `Shift+F8` | plays the NEXT track in your headphones only, so you can check it; again takes it out |

The keys work on every tab. On the Desk tab two lines under your six carts say what is playing, with its time left, and what `F8` plays next. On a tab that shows neither, a notice says what `F8` started.
The keys do nothing while you type in a text field or while a dialog is open.

A cart you fire with its own key is not the list's: the mark does not move, and nothing follows it.
A bed can be a row. It loops until you press `F8` or `F9`, which is the simple way to talk between two tracks: `F8` starts the bed, `F8` again starts the track.

To start somewhere else, put the focus on a row and press **Next from here**. To start the whole list again, **Playlist…** and **From the top**.
At the end of the list `F8` says *The list has ended*; nothing wraps round.

## Let it play through

Press the list's word at the top of the column (**WAITS FOR NEXT**) and choose **Play the next one**. The list then says **PLAYS THROUGH**: when a track runs out, the next one starts by itself.

- It follows only a track that **ran out**. After `F9`, after the track's own key, after **Fade all** or **End show**, nothing follows.
- There is a short silence between two tracks, a fraction of a second, because the station starts the next one when it hears the first has ended.
- It **stops at the end of your show's time**, and between shows. The list then says **HELD**, with the reason, and waits for `F8`. This keeps a list from holding the air into the next show's time. A DJ on air with no show in the schedule therefore has no play-through; `F8` still works.
- It stops when the air is handed to **automation**: the track fades and the list is HELD.
- After anything unexpected (the desk restarted, a track that would not start, a track that failed part-way) the list is **HELD** and says why. It never starts sound by itself after a fault. `F8` carries on.

## While you are preparing

A window that is **Preparing** makes and changes your show's playlists, chooses which is on your show's desk and where NEXT is. It plays nothing: its Next, Stop and Cue are off.
When your show takes the air, the desk shows your list with its mark where you left it. The track of the show before you plays out; nothing starts because the show changed.

## Try it in the rehearsal studio

When you [rehearse before your show](/docs/how-to/rehearse-before-your-show/), the Desk tab's **Rehearsal studio** shows your show's playlist in two lines under the rehearsal's carts, and `F8`, `F9` and `Shift+F8` play it there.

- It is the list your show would play on air: your show's own if one is on its desk, else the station's.
- The rehearsal has a place in the list of its own. It starts where the live list stands and is forgotten when the rehearsal ends or moves to the live studio. **The live list does not move**, nothing is heard on air, and nothing goes in the per-play log.
- The list waits for `F8` there even if it plays through on air: nothing starts by itself in a rehearsal.
- `Shift+F8` a second time takes the track out of your headphones, and with it any other cart you had cued in the rehearsal.
- On the other tabs the keys are the live studio's, as those tabs show it. The column on the Carts tab is always the live list.

## When a sound changes

| What happens | The list |
|---|---|
| You **replace** a cart's sound | the row stays and plays the new sound |
| A cart's **file goes missing** | the row says FILE MISSING and is passed over |
| You **remove** a cart from the wall | the row stays, marked **REMOVED** with the name it had, and is passed over until you take it out. The cart's own dialog says how many playlists play it before you remove it |

When Next passes over a row it says which.

## What it does not do in 1.4

- It holds carts only: no library tracks, no crossfades, no cue points, no level for each row.
- It does not play on by itself in the rehearsal studio, and a rehearsal's place in the list is not carried to the live studio.
- Nothing is published from a playlist: no *up next* on the player page.
- A station that must report the music it plays uses the per-play log's CSV, which has every cart that went out. The SoundExchange report leaves carts out ([Playlists](/docs/reference/playlists/#music-reporting)).

## See also

- [Cart wall](/docs/reference/surfaces/carts/#cartsplaylist): the column and its dialogs, part by part.
- [Playlists](/docs/reference/playlists/): the station's side, its routes and its rules.
- [Studio keymap](/docs/reference/keymap/): every key.
