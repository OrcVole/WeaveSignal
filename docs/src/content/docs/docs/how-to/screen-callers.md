---
title: "Screen callers"
description: "Talk to each caller off air, write the presenter a line, send the caller to the desk, and handle a decline or a drop."
type: howto
status: draft
last_verified: 2026-11-29
sidebar:
  order: 10
---

This is for the screener, on the studio app's second tab (`⌃2`).
You join the room with the `screener` role.
You hear every caller, waiting or on air; a caller hears you only while you hold `T` (ADR-0095).
Listeners never hear you.

## Pick a caller

Callers wait in `screener.queue` in the order they arrived, each with a number.
Press `↑` or `↓` to move, or `1` to `9` to jump to a caller.
A caller marked BANNED BEFORE carries the date and reason; nothing of theirs is on air, so screen them or drop them.
A caller from the player page carries it in two cases. The first is when their identity is on the station's `studio.banned` setting. The second, from 1.4, is when they were signed in to the chat on the player page as they called, and that chat account is banned in the chat now: the line under their name says *banned in the chat* with the day, and their card says **Banned in the chat**, with the reason the moderator gave.
A caller who was not signed in to the chat is not matched, so no mark does not mean the person was never banned.
A time-out, or a ban that was lifted, does not show.
The mark is a warning, not a decision: the call came through as any other, the caller is not told, and what happens next is yours.
A telephone caller carries it when their number has been banned (**Ban this number…** on their card, from 1.2).
A caller who rang in from the player page shows the line they typed about the call, and a *no consent* tag if they did not agree to be recorded.

## Talk to them

Hold `T`.
The first `T` on a waiting caller starts screening: their state becomes SCREENING (ADR-0100).
While you hold it, the caller hears you and the programme; let go, and they hear only the programme.

### When nobody screens

A presenter alone in the room can screen from this tab too (issue 25): with no screener in the room, `T` is the presenter's.
While it is held the caller hears the presenter, and the presenter hears the caller's answer in their own headphones only: the caller stays off air and out of the cue, and nobody else hears either of you.
Holding it takes the presenter's own voice off the programme until they let go, as every Talk key does, so do it while music or a cart plays.

## Write for the presenter

![The screener with Niall SCREENING: the one line for the presenter, the note, and the keys to send him to the desk.](../../../../assets/screens/how-to-screen-callers-screening.png)

In `screener.screening`:

- *One line for* the presenter: what the call is about.
- *Note*: what the presenter should know and listeners should not.
- *Name on air*: press `N` to type it, and `Esc` to leave the field.

While you type, the screener's letter keys do nothing, so a `P` in a note sends nobody.

## Send them to the desk

Press `P` (*Send to desk*).
A caller with no consent to record on file cannot be sent, and *Send to desk* stays disabled: drop them, and they can call again from the player page.
The caller becomes READY and takes slot 4 on the desk; the presenter sees your line and note.
Press `W` (*To queue*) instead to put them back in the queue (not while they are on air).

If the presenter declines, the caller stays ready with DESK BUSY and hears the programme, and `screener.status` says the desk is *not taking callers*.
Press `P` (*Send again*) when the desk is free.
When the presenter takes them, your toast says so.

![The screener with the notice under the actions: Desk busy, the presenter is not taking callers, and the caller stays ready.](../../../../assets/screens/how-to-screen-callers-desk-busy.png)

## Talk to the presenter

Hold `⌃T`: your voice is in the presenter's headphones only.

## Drop a caller, or let a place go

- `⌃D ⌃D` drops the selected caller: off air, out of the room, out of the queue.
- A caller whose link was lost keeps their place for 5 minutes, marked DROPPED; `⇧C` lets that place go sooner (ADR-0101).

## The chat's modes

`S` slow mode, `K` hold new accounts, `L` links for trusted chatters only, and `G G` influx, which sets five things at once and undoes them with the same key (ADR-0068).
The chat's reports, held messages, statement of reasons and the room itself are in [Moderate the chat](/docs/how-to/moderate-the-chat/).

Verified by a keyboard-only run of the studio app against the real desk on a loopback stack (2026-10-25) and by the control plane's tests; checked against the code on 2026-11-04.
