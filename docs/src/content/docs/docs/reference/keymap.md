---
title: "Keymap"
description: "Every key in the studio app, what it does, and which keys only show a note in 1.0.0; from 1.1, ⌃R ⌃R restarts playout and ⌃4 opens the Room; from 1.3.2, ⌃6 opens the Keys tab; from 1.5, ⌃7 opens the Library tab."
type: reference
status: draft
last_verified: 2026-12-06
sidebar:
  order: 4
---

The studio app has one keymap for every tab (ADR-0063, refined by ADR-0098 and ADR-0104).
Keys are read by their place on the keyboard, not their letter, so the rows stay rows on any layout: `1`–`6` over `Q`–`Y` over `A`–`H` over `Z`–`N`.
`⌃` is Ctrl (Cmd on a Mac), `⇧` is Shift, `⌥` is Alt.
A key printed twice, such as `Del Del`, means the same key twice within 3 s.

One part of the keymap is not built: playout as a desk source. Slot 6's on-air, cue and mute keys show a note in the toast slot saying so, and nothing happens to the room ([what is planned](/docs/reference/release-one-status/#not-in-release-one)).
Release 1.1 changes four keys (ADR-0289, issue 9): `⌃R` pressed twice restarts playout, `⌃4` opens the Room, and `⌃⇧R` and `⌃⇧B` are no longer keys.

## The rules

1. **Two layers.**
   Global keys (`⌃` chords, `F1` to `F9`, `Del Del`, `Esc`) fire on every tab.
   Unmodified letters, digits, arrows and `⇧` with a letter fire only on their own tab.
2. **Text fields own the unmodified keys.**
   While a text field has focus, single keys, `⇧` letters, the function keys and two-press keys never fire, and nor do `⌃D ⌃D` and `⌃F1`–`⌃F5`.
   `Esc` leaves the field; the other `⌃` chords (`⌃1`–`⌃7`, `⌃T`, `⌃⇧E`, `⌃⏎`) still fire (ADR-0104); `⌃⇧S`, `⌃D ⌃D` and `⌃R ⌃R` do not.
   Settings, the account dialog and the sign-in-ended dialog are forms: only `⌃` chords reach the keymap there, as from a text field.
3. **Two presses for anything that changes the room or a person's standing.**
   The first press arms the key for 3 s, and its button shows it is armed (*Press again*); the same key again fires it; any other key, or `Esc`, disarms it.
   The two-press keys are `Del Del`, `⌃D ⌃D`, `⌃R ⌃R`, `G G`, `⇧B ⇧B` and `⇧Space ⇧Space`.
4. **Held, not latched.**
   Talk keys act while held, and a key's repeat is never a new press.
   Releasing the key ends the talk, and so does the window losing focus or being hidden.
5. **A dialog owns the keyboard.**
   While the statement of reasons is open on the Screener tab, only its own keys work, and `⌃T` still talks ([below](#the-statement-of-reasons)).
   The step dialog has `↑` `↓` to move between the steps, `⏎` to confirm the move and `Esc` to keep the step; no key opens it.
6. **A step switches keys off with their parts.**
   The key of a part the show's step keeps off does nothing, not even arm, and its first press in a session says so in the desk's toast slot ([below](#keys-at-each-step)).

## Global keys

| Key | Does | In 1.0.0 |
|---|---|---|
| `⌃1` `⌃2` `⌃3` `⌃5` | the Desk, Screener, Carts and Schedule tabs; from Settings, back to that tab (a second click on the **Settings** tab, `Esc` and **Back to the desk** leave it too) | works |
| `⌃4` | the Room: opens the Screener tab with the focus in its Room lane, where the chat is moderated; there is no Chat tab | from 1.1 (a note only before) |
| `⌃6` | the Keys tab: listener keys for the shows kept for people with a key ([below](#keys-tab)). A producer's and an admin's: in a presenter's or a screener's window the tab is not drawn, and the key says so and does nothing | from 1.3.2 |
| `⌃7` | the Library tab: the station's music ([below](#library-tab)). Not a screener's: in a screener's window the tab is not drawn, and the key says so and does nothing | from 1.5 |
| `⌃T` (held) | on the Screener tab, the screener's talkback to the presenters and DJs; on any other tab, the presenter talks to the screener only | works |
| `⌃D ⌃D` | drop the caller: on the Screener tab the selected caller; on the Desk tab the caller in slot 4, else the caller on air; on other tabs the caller on air | works |
| `Esc` | in order: disarm an armed key; leave a text field; dismiss a note in the toast slot; on the Desk tab, decline a caller sent to you (*Not now*, ADR-0098); on the Carts tab, take every cued cart out of the headphones; on the Schedule tab, close what the editor column holds and clear the selection (from 1.0.5; [below](#schedule-tab)); on Settings, leave for the tab you came from (a field first gives up its focus; from 1.3.1); else dismiss the tab's latest notice | works |
| `Del Del` | dump the profanity delay: it throws away what the delay holds, so listeners jump to the live programme | works |
| `F1` to `F6` | fire carts 1 to 6 of the current bank (its top row); again, fade the cart out (ADR-0020) | works |
| `⌃F1` to `⌃F5` | switch to cart bank 1 to 5: the show's own bank of that number if it has one, else the station's (from 1.0.2); what sounds keeps sounding | works |
| `F7` | the picture: the live picture or the slate; with video off it says so | works |
| `⌃+` `⌃−` `⌃0` | text size larger, smaller, back to 100 % (also the top bar's `A−` and `A+`); remembered on this machine | works |
| `⌃R ⌃R` | restart playout: the first press says what the second does, the second (within 3 s) asks playout to shut down and its supervisor starts it again; listeners hear the fallback for a few seconds ([When the lamp says PLAYOUT DOWN](/docs/how-to/playout-down/)) | from 1.1 (a note only before) |
| `⌃⇧E` | end the show (also the stage's **End show** button): a dialog, `⏎` to confirm and `Esc` to keep going; everyone off air, carts faded, then automation ([End the show](/docs/how-to/end-the-show/)) | from 1.0.2 (a note only before) |
| `⌃⇧S` | open the **Stations** list ([Work with several stations](/docs/how-to/work-with-several-stations/)); it never switches by itself, and does nothing from a text field (ADR-0287) | from 1.0.5, the desktop app |
| `F8` | the playlist on the desk: play its NEXT track; the track of the list that plays fades out over 300 ms as the new one starts (ADR-0304). No confirming, as firing a cart needs none. With the Desk tab on the rehearsal studio: the same in the rehearsal, on the rehearsal's own mark, never on air | from 1.4 |
| `F9` | stop the track the playlist is playing, with a 300 ms fade; the mark stays and nothing else starts. A cart fired by its own key is stopped by that key. At the rehearsal desk: the rehearsal's track | from 1.4 |
| `⇧F8` | cue the playlist's NEXT track in your headphones only; again takes it out. The mark does not move. At the rehearsal desk the second press takes every cued cart there out of the cue | from 1.4 |
| `F10` to `F12` | reserved: the app does nothing with them (desktops and browsers use them) | — |

## Desk tab

| Action | Slot 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| On air | `1` | `2` | `3` | `4` | `5` | `6` |
| Cue | `Q` | `W` | `E` | `R` | `T` | `Y` |
| Talk (held) | `A` | `S` | `D` | `F` | `G` | `H` |
| Mute | `Z` | `X` | `C` | `V` | `B` | `N` |

On air, cue and mute toggle.
Talk speaks from the presenter's seat to that one person while held, and takes the presenter off the programme meanwhile (ADR-0099); slot 1's talk key does nothing, because slot 1 is normally the presenter.
Slots 1 to 5 work.
Slot 6 is playout, which is not a desk source in 1.0.0: its on-air, cue and mute keys show a note, and its talk key does nothing ([planned](/docs/reference/release-one-status/#not-in-release-one)).

A source keeps its slot, and so its keys, while it is in the room (ADR-0096): slot 1 a presenter, 2 and 3 guests, 4 a caller, 5 a DJ, or the first free slot.

| Key | Does | In 1.0.0 |
|---|---|---|
| the caller's cue key (`R` in slot 4) on a caller sent to you | takes the caller: they are cued in your headphones (ADR-0098); the toast prints the key | works |
| `Esc` on a caller sent to you | *Not now*: declines them, and the screener sees DESK BUSY | works |
| **Drop** on a caller's tile | the same as `⌃D ⌃D`: two presses | works |
| **End pass** on a presenter's, DJ's or guest's tile | ends their pass (ADR-0119): off air, out of the room, and their link stops working; two presses, a button with no key. On your own tile, as the presenter in the room, it reads **Leave** (1.1) | works |
| `P` | at the Callers step, take the caller who has waited longest to strip 4, off air (P for *put through*, as on the Screener tab); the button is **Take … to strip 4** on `desk.callers`. The Screener tab's key for the same action (ADR-0275). At the other steps it does nothing | works from 1.0.2 |
| `⇧⏎` | hand over to the next DJ (ADR-0074): the first press puts a DJ waiting under **Not on air** on air beside you, the second takes everyone presenting off but that DJ; guests and callers stay on. Desk tab only | works from 1.0.1; in 1.0.0 a note only |
| arrows on a tile | the fader | not in 1.0.0: the desk has no fader, and the arrows do nothing on the Desk tab ([planned](/docs/reference/release-one-status/#not-in-release-one)) |

## Keys at each step

A show runs at one of four steps ([Choose how much of the studio a show uses](/docs/how-to/choose-a-step/)), and a step switches a part's key off with the part (ADR-0271).
A tab's key keeps its number at every step.

| Key | Solo | Guests | Callers | Full |
|---|---|---|---|---|
| `⌃1` `⌃3` `⌃5`, `F1`–`F6`, `F8`, `F9`, `⇧F8`, `⌃R ⌃R`, `⌃⇧E`, `Esc` | as above | as above | as above | as above |
| `1` `Q` `Z` (your own strip) | as above | as above | as above | as above |
| `A` (talk on your own strip) | nothing | as above | as above | as above |
| the other strips' keys | nothing: the slots are empty | slots 2 and 3 | and slot 4 | and slot 5 |
| `⌃2` Screener, `⌃4` Room (on the Screener tab) | nothing | nothing | nothing | as above |
| `Del Del` Dump | nothing | nothing | as above | as above |
| `⌃D ⌃D` Drop the caller | nothing | nothing | as above | as above |
| `P` (Desk tab) | nothing | nothing | take the next caller | nothing |
| `⌃T` Talk to the screener | nothing | nothing | nothing | as above |
| `⇧⏎` Handover | nothing | nothing | nothing | as above |
| `F7` Picture | nothing | nothing | nothing | as above |

- **The first press says so.** A key that does nothing because of the step shows one note in the desk's toast slot, without a tone colour: *Dump is off at Solo. This show runs at Solo, so there is nothing for Dump to do. It comes on at Callers.*, with **Step…** and **Dismiss**. Later presses of that key in the session are silent.
- **A person still in the room keeps their keys.** A key that acts on someone left from an earlier step (Drop on strip 4 after the step moved down, a guest's strip at Solo) works until that person has left.
- **While everything is shown**, `⌃2` and `⌃4` reach the Screener tab again; the keys of parts that are off stay off.
- `F1` to `F6` are volume keys on many laptops without `Fn`: every one of them has its cart on screen to click.

## Screener tab

| Key | Does |
|---|---|
| `↑` `↓`, `1`–`9` | move in the queue, jump to a caller; with a chat panel focused, `↑` `↓` move in that panel |
| `T` (held) | talk to the selected caller, off air; the first `T` on a waiting caller starts screening (ADR-0100) |
| `P` | put the caller through to the desk (P for *put through*, the switchboard phrase), or again after a decline |
| `W` | back to the queue |
| `N` | the name-on-air field (`Esc` leaves it) |
| `⇧C` | let a dropped caller's held place go |
| `S` · `K` · `L` | slow mode · hold new accounts · links for trusted chatters only |
| `G G` | influx: five settings at once; the same keys undo it (ADR-0068) |
| `H` · `O` · `⇧B ⇧B` | hide · time out · ban, for the selected message or report; on a message each opens the statement of reasons |
| `D` · `⏎` | leave a reported message as it is, or keep a review's decision · release a held message |
| `⇧U` · `⇧X` | release all held messages · hide all held messages |
| `A` · `⇧E` | acknowledge a notice · preserve the evidence and escalate |
| `F` · `⇧P` · `I` | feature a message on the player page · pin it, or unpin · invite its author to call in |
| `R` · `⇧M` | reply privately to a message to the studio · pass it to the presenter |
| `End` · `⌃⏎` | jump to the newest message · post as staff from the composer |

Every key on this tab works in 1.0.0; [Moderate the chat](/docs/how-to/moderate-the-chat/) explains the chat's keys, and [Screen callers](/docs/how-to/screen-callers/) the queue's.

### The statement of reasons

![The statement of reasons open on a held message, its keys shown beside each choice.](../../../../assets/screens/how-to-moderate-the-chat-statement.png)

| Key | Does |
|---|---|
| `1` · `2` · `3` | hide only · hide and time out · hide and ban |
| `A` · `S` · `T` · `I` · `M` · `E` | the reason: abuse or harassment · spam or scam · off topic, repeated · illegal content · intimate image · something else |
| `C` | for a picture only: suspected child sexual abuse, kept as evidence ([the runbook](/docs/how-to/handle-suspected-child-abuse-images/)) |
| `⏎` | hide and send (a focused button takes its own `⏎`) |
| `Esc` | close it and keep the message; in the note field, the first `Esc` leaves the field |
| `Tab`, `Space`, arrows | the dialog's own buttons and choices |
| `⌃T` (held) | talk to the presenter, as on the tab |

## Schedule tab

| Key | Does |
|---|---|
| `←` `→` | the week before, the week after; in the Day view, the day before and after |
| `T` | today's week, or today in the Day view |
| `D` | the Day view: the selected block's day, else today when it is in the week shown, else the week's Monday |
| `W` | the Week view |
| `R` | the Rota (from 1.2): every show of the next twelve hours, who is down for it, where they come from and whether they are ready; the one on air is marked. **Rota** beside Coming up on the desk opens it too; `D` or `W` goes back to the calendar |
| `Esc` | as **‹ Shows**: closes what the editor column holds (an episode, a date from a rule, an automation log, a card, a show) and clears the selection, so the list of shows is back |
| `Tab`, `⏎` on a block | reach a block, open it in the editor (the browser's own keys) |

Nothing on the schedule is live, so no key here is two-press; the global keys fire as on every tab, and a text field in the editor owns the unmodified keys.
`Esc` keeps its order: in a text field the first press leaves the field, an open menu or dialog takes the press for itself, an open **Move…** (an episode's, or a date's in a show's dates) is cancelled by it, and only then does it close the editor column.
It never throws work away: while the episode, series or show in the column has changes that are not saved, nothing closes, and the tab says *Not closed. The episode has changes that are not saved. Save or discard them first.*

## Keys tab

From 1.3.2, for a producer and an admin ([The Keys tab](/docs/reference/surfaces/keys/)).

| Key | Does |
|---|---|
| `N` | **Make a key…**: the dialog, with the common case already chosen |
| `/` | the focus in the list's search field (from the Families or the Leak report view, the list first) |
| `Esc` | leaves a text field; a dialog takes it for itself |

Nothing on the tab is live, so no key here is two-press.
Nothing that ends or interrupts someone's listening has a key: **Pause…**, **Replace…**, **Revoke…** and **Erase…** are buttons, and each asks first.
A window that is preparing a show uses the tab as a live one does: a key is not the air.

## Library tab

From 1.5, for an admin, a producer and a presenter ([The Library tab](/docs/reference/surfaces/library/)).

| Key | Does |
|---|---|
| `N` | **Add tracks…** (an admin and a producer) |
| `/` | the focus in the list's search field |
| `↑` `↓` | move a row, while the focus is on the list |
| `⏎` | opens the row's page, while the focus is on the list |
| `Space` | listens to the row's track, or pauses it, while the focus is on the list or on a track's page; a focused button keeps its own `Space` |
| `Esc` | leaves a text field; a dialog takes it for itself; then it closes the track's page, unless its words have changes that are not saved |

Nothing on the tab is live, so no key here is two-press.
Nothing that deletes or stops has a key: **Stop**, **Stop all…**, **Off** and **Delete track…** are buttons.
A window that is preparing a show keeps these keys: they change nothing on air. What does change what plays (a track's category, On and Off, Delete, Play between shows) is held there, as buttons that say why.
Publishing a podcast episode, on the Schedule tab, has no key of its own.

## Carts tab

| Key | Does |
|---|---|
| a cart's key (`1`–`6`, `Q`–`Y`, `A`–`H`, `Z`–`N`) | fires it; again, fades it out |
| `⇧` and a cart's key | cues it in the presenters' and DJs' headphones only; again, takes it out |
| `Space` | fades the cart started last on air |
| `⇧Space ⇧Space` | fades everything sounding |
| arrows, then `⏎` | move between carts without firing, then fire the one reached (`⏎` on any other control is that control's own) |
| an empty slot's key, or `⏎` on it | **only while nothing is on air, or in a preparing window**: opens **Add a cart** on that slot (from 1.2.1). In a live window while a show is on air, or anyone is on air at the desk, it only says the slot is empty, so a stray key never puts a dialog over the wall; pressing the pad or dropping a sound on it adds at any time. `F1` to `F6` from another tab only say so |
| `Tab` from a cart's pad, then `Space` or `⏎` | the cart's **Edit** (from 1.2.1); on that button `Space` and `⏎` press it and neither stop nor fire a cart |
| `Esc` | takes every cued cart out of the headphones |

See [Cart wall](/docs/reference/surfaces/carts/).
The presenter kit's presets are buttons in **Settings › Presenter kit** from 1.2 (the station's half, on Compose and the Quadlets); keys for them, `⌥1` to `⌥4` in the design, are not built ([Presenter kit](/docs/reference/surfaces/kit/)).

Five buttons of 1.3.1 have no key, by design: **Open the player** and **Copy link** (the Desk's Listeners panel, **Settings › The player**), **Open Staff** (on a window signed in with the station key) and the notice band's **Default pack…** and **Not now**.
Each is reached by `Tab` and pressed with `Space` or `⏎`, like any button.
They add no letter to the Desk, so the Desk's keys are unchanged ([Listen to your station](/docs/how-to/listen-to-your-station/)).
