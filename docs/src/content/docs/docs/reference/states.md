---
title: "The state vocabulary"
description: "Every state word the studio app shows, drawn as a chip and as a lamp in both themes, with what it means, what to do and the rule that chooses it, as built."
type: reference
status: draft
last_verified: 2026-11-16
sidebar:
  order: 5
---

Every state has one shape, one word and one colour, used the same way on every surface.
The word is always there, so nothing depends on colour, and each shape reads in greyscale and to colour-blind eyes.
This page draws all fifteen words as the studio app does, in the dark theme (the app's default) and the light one, and says what each means and what to do.
The Night theme (ADR-0270) is not drawn here: it keeps every word, glyph and shape, and changes only the colours, to warm ones with no blue.
The rules that choose a word follow the fifteen, and are in `packages/ui/states.ts`.

## The fifteen words

The sentence under each picture is what the studio app shows when you hover over the word with the pointer or reach it with the keyboard (`Tab`); `Esc` hides it.
The part before the semicolon says what the state means, and the part after it says what to do.
Each state is drawn four times, left to right: the chip in the dark theme and in the light, then the lamp form in the dark theme and in the light.
The chip is the small form used on tiles, in queues and in panel heads; the lamp form is the large one used for the master lamp (`desk.lamp`), and any state can take it.

<!-- SOURCE of the pictures: Library/design/assets/states/ in the project folder (design system, section 3), our own drawings under CC BY-SA 4.0 (ADR-0081), recorded in REUSE.toml.
     The files are the dark and light exports, copied to src/assets/states/. DESK BUSY (Reicon's hand) and LINK DEGRADED (with icons' signal-blueprint) carry third-party MIT glyphs, picked by the operator on 2026-11-02 and credited in NOTICES.md. BANNED BEFORE still borrows FAULT's triangle; its entry carries a TO SWAP comment saying which four files to replace. -->

### ON AIR

<span class="rs-row"><span class="rs-sw rs-dark">![ON AIR chip, dark theme](../../../../assets/states/chip-on-air-dark.svg)</span><span class="rs-sw rs-light">![ON AIR chip, light theme](../../../../assets/states/chip-on-air-light.svg)</span><span class="rs-sw rs-dark">![ON AIR lamp, dark theme](../../../../assets/states/lamp-on-air-dark.svg)</span><span class="rs-sw rs-light">![ON AIR lamp, light theme](../../../../assets/states/lamp-on-air-light.svg)</span></span>

Listeners can hear this now; speak as if the whole audience is in the room, because it is.

### OPEN

<span class="rs-row"><span class="rs-sw rs-dark">![OPEN chip, dark theme](../../../../assets/states/chip-open-dark.svg)</span><span class="rs-sw rs-light">![OPEN chip, light theme](../../../../assets/states/chip-open-light.svg)</span><span class="rs-sw rs-dark">![OPEN lamp, dark theme](../../../../assets/states/lamp-open-dark.svg)</span><span class="rs-sw rs-light">![OPEN lamp, light theme](../../../../assets/states/lamp-open-light.svg)</span></span>

The room hears this source but listeners do not, because playout or automation holds the air; talk freely, and check the master lamp before you expect to be heard.

### AUTO

<span class="rs-row"><span class="rs-sw rs-dark">![AUTO chip, dark theme](../../../../assets/states/chip-auto-dark.svg)</span><span class="rs-sw rs-light">![AUTO chip, light theme](../../../../assets/states/chip-auto-light.svg)</span><span class="rs-sw rs-dark">![AUTO lamp, dark theme](../../../../assets/states/lamp-auto-dark.svg)</span><span class="rs-sw rs-light">![AUTO lamp, light theme](../../../../assets/states/lamp-auto-light.svg)</span></span>

Automation is playing the log and the desk never reaches listeners; pressing On opens you to the room only, and you leave auto mode before you go on air.

### CUE

<span class="rs-row"><span class="rs-sw rs-dark">![CUE chip, dark theme](../../../../assets/states/chip-cue-dark.svg)</span><span class="rs-sw rs-light">![CUE chip, light theme](../../../../assets/states/chip-cue-light.svg)</span><span class="rs-sw rs-dark">![CUE lamp, dark theme](../../../../assets/states/lamp-cue-dark.svg)</span><span class="rs-sw rs-light">![CUE lamp, light theme](../../../../assets/states/lamp-cue-light.svg)</span></span>

This source is in your headphones only; listeners hear nothing from it, so use it to check a caller or a cart before you open the fader.

### TALK

<span class="rs-row"><span class="rs-sw rs-dark">![TALK chip, dark theme](../../../../assets/states/chip-talk-dark.svg)</span><span class="rs-sw rs-light">![TALK chip, light theme](../../../../assets/states/chip-talk-light.svg)</span><span class="rs-sw rs-dark">![TALK lamp, dark theme](../../../../assets/states/lamp-talk-dark.svg)</span><span class="rs-sw rs-light">![TALK lamp, light theme](../../../../assets/states/lamp-talk-light.svg)</span></span>

Your voice is going to this one person for as long as you hold the key; listeners never hear talkback.

### MUTED

<span class="rs-row"><span class="rs-sw rs-dark">![MUTED chip, dark theme](../../../../assets/states/chip-muted-dark.svg)</span><span class="rs-sw rs-light">![MUTED chip, light theme](../../../../assets/states/chip-muted-light.svg)</span><span class="rs-sw rs-dark">![MUTED lamp, dark theme](../../../../assets/states/lamp-muted-dark.svg)</span><span class="rs-sw rs-light">![MUTED lamp, light theme](../../../../assets/states/lamp-muted-light.svg)</span></span>

The source is cut from every mix; unmute it before you open its fader, or the On key changes nothing anyone hears.

### STANDBY

<span class="rs-row"><span class="rs-sw rs-dark">![STANDBY chip, dark theme](../../../../assets/states/chip-standby-dark.svg)</span><span class="rs-sw rs-light">![STANDBY chip, light theme](../../../../assets/states/chip-standby-light.svg)</span><span class="rs-sw rs-dark">![STANDBY lamp, dark theme](../../../../assets/states/lamp-standby-dark.svg)</span><span class="rs-sw rs-light">![STANDBY lamp, light theme](../../../../assets/states/lamp-standby-light.svg)</span></span>

Nothing is open and playout holds the air; the next On key puts you on air at once.

### ALL GOOD

<span class="rs-row"><span class="rs-sw rs-dark">![ALL GOOD chip, dark theme](../../../../assets/states/chip-all-good-dark.svg)</span><span class="rs-sw rs-light">![ALL GOOD chip, light theme](../../../../assets/states/chip-all-good-light.svg)</span><span class="rs-sw rs-dark">![ALL GOOD lamp, dark theme](../../../../assets/states/lamp-all-good-dark.svg)</span><span class="rs-sw rs-light">![ALL GOOD lamp, light theme](../../../../assets/states/lamp-all-good-light.svg)</span></span>

Nothing needs you; every link, mix and output is as it should be.

### FAULT

<span class="rs-row"><span class="rs-sw rs-dark">![FAULT chip, dark theme](../../../../assets/states/chip-fault-dark.svg)</span><span class="rs-sw rs-light">![FAULT chip, light theme](../../../../assets/states/chip-fault-light.svg)</span><span class="rs-sw rs-dark">![FAULT lamp, dark theme](../../../../assets/states/lamp-fault-dark.svg)</span><span class="rs-sw rs-light">![FAULT lamp, light theme](../../../../assets/states/lamp-fault-light.svg)</span></span>

Something the desk depends on has failed and listeners hear the fallback; open the panel the chip sits on, which names what to restart.

### PLAYOUT DOWN

<span class="rs-row"><span class="rs-sw rs-dark">![PLAYOUT DOWN chip, dark theme](../../../../assets/states/chip-playout-down-dark.svg)</span><span class="rs-sw rs-light">![PLAYOUT DOWN chip, light theme](../../../../assets/states/chip-playout-down-light.svg)</span><span class="rs-sw rs-dark">![PLAYOUT DOWN lamp, dark theme](../../../../assets/states/lamp-playout-down-dark.svg)</span><span class="rs-sw rs-light">![PLAYOUT DOWN lamp, light theme](../../../../assets/states/lamp-playout-down-light.svg)</span></span>

Playout has stopped while the room is alive; listeners hear the fallback files, and your open sources say OPEN; restart playout (`⌃R` twice, or the Restart button) to bring it back.

From 1.1 the Restart button and `⌃R` twice restart playout; in 1.0.0 they only showed a note ([When the lamp says PLAYOUT DOWN](/docs/how-to/playout-down/)).

### LINK DEGRADED

<span class="rs-row"><span class="rs-sw rs-dark">![LINK DEGRADED chip, dark theme](../../../../assets/states/chip-link-degraded-dark.svg)</span><span class="rs-sw rs-light">![LINK DEGRADED chip, light theme](../../../../assets/states/chip-link-degraded-light.svg)</span><span class="rs-sw rs-dark">![LINK DEGRADED lamp, dark theme](../../../../assets/states/lamp-link-degraded-dark.svg)</span><span class="rs-sw rs-light">![LINK DEGRADED lamp, light theme](../../../../assets/states/lamp-link-degraded-light.svg)</span></span>

This person's connection is losing packets or adding delay and they may sound rough; watch it, and ask them to change network if it does not clear.

### DELAY 3.2 S

<span class="rs-row"><span class="rs-sw rs-dark">![DELAY 3.2 S chip, dark theme](../../../../assets/states/chip-delay-dark.svg)</span><span class="rs-sw rs-light">![DELAY 3.2 S chip, light theme](../../../../assets/states/chip-delay-light.svg)</span><span class="rs-sw rs-dark">![DELAY 3.2 S lamp, dark theme](../../../../assets/states/lamp-delay-dark.svg)</span><span class="rs-sw rs-light">![DELAY 3.2 S lamp, light theme](../../../../assets/states/lamp-delay-light.svg)</span></span>

The profanity delay is rebuilding after a dump and the figure is how much it holds now; Dump protects you only once it is full again.

### DUMPED

<span class="rs-row"><span class="rs-sw rs-dark">![DUMPED chip, dark theme](../../../../assets/states/chip-dumped-dark.svg)</span><span class="rs-sw rs-light">![DUMPED chip, light theme](../../../../assets/states/chip-dumped-light.svg)</span><span class="rs-sw rs-dark">![DUMPED lamp, dark theme](../../../../assets/states/lamp-dumped-dark.svg)</span><span class="rs-sw rs-light">![DUMPED lamp, light theme](../../../../assets/states/lamp-dumped-light.svg)</span></span>

The last seconds were cut from the stream and listeners heard the dump; the delay is rebuilding, so carry on and do not repeat the words.

### DESK BUSY

<span class="rs-row"><span class="rs-sw rs-dark">![DESK BUSY chip, dark theme](../../../../assets/states/chip-desk-busy-dark.svg)</span><span class="rs-sw rs-light">![DESK BUSY chip, light theme](../../../../assets/states/chip-desk-busy-light.svg)</span><span class="rs-sw rs-dark">![DESK BUSY lamp, dark theme](../../../../assets/states/lamp-desk-busy-dark.svg)</span><span class="rs-sw rs-light">![DESK BUSY lamp, light theme](../../../../assets/states/lamp-desk-busy-light.svg)</span></span>

The presenter declined the last send; the caller stays ready in the queue, so hold them and offer again at the next gap.

### BANNED BEFORE

<!-- TO SWAP: BANNED BEFORE shares FAULT's triangle today; its own is about to be picked (Library/design/weavesignal-design-link-degraded-icons.html). When the operator has picked, regenerate chip-banned-before-*.svg and lamp-banned-before-*.svg from the design system and replace the four files in src/assets/states/; nothing else on this page changes. -->

<span class="rs-row"><span class="rs-sw rs-dark">![BANNED BEFORE chip, dark theme](../../../../assets/states/chip-banned-before-dark.svg)</span><span class="rs-sw rs-light">![BANNED BEFORE chip, light theme](../../../../assets/states/chip-banned-before-light.svg)</span><span class="rs-sw rs-dark">![BANNED BEFORE lamp, dark theme](../../../../assets/states/lamp-banned-before-dark.svg)</span><span class="rs-sw rs-light">![BANNED BEFORE lamp, light theme](../../../../assets/states/lamp-banned-before-light.svg)</span></span>

This caller's account was banned before, with the date and reason shown; nothing is on air yet, so screen them with that in mind or decline them.

Each picture is drawn for one theme, with its word as text in that theme's ink, so it sits on that theme's own surface here whichever theme you read this page in.

## What the picture means

| Family | States | How they differ |
|---|---|---|
| Filled | ON AIR (red), OPEN (white), CUE (violet), TALK (teal) | the only filled chips. **Red fill means on air and nothing else.** |
| The lamp outline | ON AIR, OPEN, STANDBY, AUTO | one outline, told apart by fill and mark: filled, open on its right, empty, and with a play mark inside |
| Circles | CUE, MUTED, ALL GOOD, DELAY, DUMPED | five circles with five different marks |
| Status | FAULT, PLAYOUT DOWN, LINK DEGRADED, DESK BUSY, BANNED BEFORE | hollow, in the status colours, never a filled lamp |

AUTO is a hollow lamp in its own mint colour with a filled play mark: a machine is playing.
It shares STANDBY's outline and differs by the mark and the colour, and it is the state STANDBY must never be mistaken for: in standby the next On key puts you on air, in auto it does not.

## The master lamp (`desk.lamp`)

| The lamp says | When |
|---|---|
| **FAULT** | the desk does not answer the control plane |
| **AUTO** | the station is in auto mode: automation holds the air and the desk never airs |
| **PLAYOUT DOWN** | the desk answers, the station is live, and playout is not connected: listeners hear nothing of the room, whoever is open |
| **ON AIR** (red fill) | the station is live, playout is connected and at least one source is on air and not muted: listeners hear the room |
| **STANDBY** | the station is live, playout is connected, and nobody is on air |

The app decides in this order, and the first that applies wins: a desk that does not answer is FAULT, whatever else is known; then AUTO, before playout and on-air are read; then PLAYOUT DOWN; then ON AIR or STANDBY.
The station's mode is read from the setting every two seconds; until it is read the lamp treats the station as live.
The lamp never says OPEN: OPEN is a source's word.

AUTO is hollow, with a mint border and play mark and the word at the lamp's full size, because only the desk on air fills the lamp.
In auto mode the stage line says **Automation holds the air**, the audience panel says **ON AUTOMATION**, and the playout panel's own chip reads ON AIR, because the log is what listeners hear.

## A source's tile

| The tile says | When |
|---|---|
| **ON AIR** | on air, not muted, listeners can hear the room (the station is live and playout is connected) |
| **OPEN** (the white lamp, open on its right side) | on air and not muted, but listeners cannot hear the room: playout is down, or the station is in auto mode (ADR-0062, ADR-0079, ADR-0183) |
| **MUTED** | on air but muted |
| **CUE** | cued: in presenters' and DJs' headphones only |
| **READY** | a caller sent by the screener, not yet taken |
| **STANDBY** | none of these |

ON AIR means only one thing: listeners can hear this.
When playout comes back, or the station leaves auto mode, OPEN turns to ON AIR without anyone pressing a key.
The tile's edge and its On button follow the word: red for ON AIR, white for OPEN.

Beside the word, a tile shows **TALK** while the presenter holds that person's talk key, and its link line shows **LINK DEGRADED** while the person is out of the room or no audio of theirs reaches the desk.

## A caller in the queue

The first chip is the caller's state:

| Chip | When |
|---|---|
| **DROPPED** | their link was lost; their place is held for 5 minutes (ADR-0101) |
| **ON AIR** or **OPEN** | on air, as for a tile |
| **CUE** | cued by the presenter |
| **SCREENING** | the screener has started talking to them |
| **READY** | sent to the desk |
| **WAITING** | in the queue |

Then, when they apply:

| Chip | When |
|---|---|
| **DESK BUSY** | the presenter declined them; they stay ready until sent again (ADR-0069, ADR-0098) |
| **LINK DEGRADED** | in the room, but no audio reaches the desk: no packets for the link timeout (8 s at first). A quiet guest, or a microphone muted on the page, still sends packets and is not degraded; nor is a voice muted in the room once the desk has heard it (one muted before the desk first hears it still shows LINK DEGRADED until it is unmuted) |
| **BANNED BEFORE** | their identity was banned before, with the date and reason (ADR-0069); from 1.4 also a caller signed in to the chat on the player page whose chat account is banned in the chat (ADR-0304) |

## The delay

The delay panel (`desk.delay`) shows **DELAY** with its length once the profanity delay is full, **DELAY BUILDING** while it fills, and **DUMPED** after a dump while it rebuilds.
The sentence for DELAY describes the rebuilding, so only the building chip carries it.

## Words with no sentence

READY, WAITING, SCREENING, DROPPED and DEFAULT LOOP are state words with no sentence under them yet, and so are the surface words (ON AUTOMATION, FILE MISSING, DELAY OFF and the rest): they are shown without a tooltip.

Two more surface words come with hosts in their own studios, on a key's row in Settings › Own studios (`settings.hosts`) and never on a tile: **NOT CONNECTED**, the show's slot is open and its host has not connected; and **TEST**, a connection outside the slot, which the station hears and nobody else does. Both borrow STANDBY's lamp with a dashed edge. On the desk a host's own studio uses the tile's words as they are: STANDBY until it is put on air ([a host's own studio as a tile](/docs/reference/surfaces/desk/#a-hosts-own-studio-as-a-tile)).

### The playlist's words

From 1.4, in the playlist's column on the Carts tab and its two lines on the Desk ([`carts.playlist`](/docs/reference/surfaces/carts/#cartsplaylist), [`desk.playlist`](/docs/reference/surfaces/desk/#deskplaylist)). Each borrows a shape the vocabulary has; none adds a colour.

| Word | On | Drawn as | Means |
|---|---|---|---|
| **NEXT** | a row | hollow, in the accent colour, always with `F8` | the track Next plays |
| **REMOVED** | a row | STANDBY's lamp, dashed | its cart was taken off the wall; the row is passed over until you take it out |
| **WAITS FOR NEXT** | the playlist | STANDBY's, hollow | each track waits for `F8` |
| **PLAYS THROUGH** | the playlist | hollow, in the accent colour | when a track runs out the next one starts by itself |
| **HELD** | the playlist | hollow, in the warning colour, with the reason beside it | the list stopped itself: after a fault, at the end of the show's time, or when the air went to automation. `F8` carries on |
| **ENDED** | the playlist | STANDBY's, hollow | the last track has played; nothing wraps round |

A row that plays says PLAYING, ENDING or LOOP, and one whose sound is gone FILE MISSING, as on the cart wall.
The playlist never says **AUTO**: that lamp means automation holds the air.

See [What ON AIR promises](/docs/explanation/on-air/) for why the words are drawn this way.
