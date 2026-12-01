---
title: "Block words in the chat"
description: "Keep the station's own list of words and phrases in the studio's Settings: what happens to a message that matches, how a word and a phrase match, who may edit the list, and what happens when two people edit it at once."
type: howto
status: draft
last_verified: 2026-11-29
sidebar:
  order: 11
---

This is for an admin, a producer or a presenter, from 1.4 (ADR-0304).
The station keeps a list of its own words and phrases beside the chat's built-in filter.
A message with one of them is not refused and not deleted: it is **held** for a moderator.

## Open the list

1. Press **Settings** in the studio app's top bar.
2. Find **Blocked words in the chat** (`settings.chat-words`).
   For an admin it follows **Chat pictures**; for a producer or a presenter it stands before **Your show**.

A screener has no such panel, and neither has the sandbox.
A station older than 1.4 has no list to edit from the studio, and the panel is not drawn.

## What a match does

- The message is **held**: it waits in **Needs you** on the Screener tab, marked *Held: the word filter (station word list) flagged it*, for as long as it takes.
- Listeners do not see it unless a moderator releases it (`⏎`); a moderator can also hide it and tell the chatter why (`H`).
  [Moderate the chat](/docs/how-to/moderate-the-chat/) has the keys.
- The person who sent it sees it as *Waiting for a moderator…*.
- A private message to the studio is held in the same way.
- The station's staff, posting from the studio, and the chatters the station made moderators are not filtered.
  Everyone else is, trusted chatters included.
- A change to the list applies from the next message.
  Messages already in the room stay: hide those from the Screener.

If nobody is moderating, a held message is seen by nobody but its sender.

## How a word and a phrase match

Write one word or phrase on each line.
Capitals do not matter.

| You write | It holds | It does not hold |
|---|---|---|
| `numpty` (a word of letters and digits) | *you numpty!*, *Numpty.* | *numpties*, *numptyish*: such a word matches a whole word only |
| `on sale` (a phrase: it has a space) | *now on sale*, and also *season sales*: a phrase matches that run of text wherever it appears, inside longer words too | *on, sale*, or *on sale* typed with two spaces: a phrase matches only as it is written |
| `half-wit`, `o'neill`, `f*ck` (a word with punctuation in it) | *what a half-wit*, and also *half-witted*: from 1.4 such a word matches as a phrase does, wherever that run of text appears | *half wit*, *halfwit*, or *o’neill* typed with a curly apostrophe: the punctuation must be as it is typed |
| `!!` (punctuation alone) | nothing: the list does not take it, since it would hold every message with *!!* in it | |

Punctuation matches only as it is typed. A phone keyboard often types a curly apostrophe (*’*), a computer a straight one (*'*): if chatters type both, add both spellings.
The chat's own filter (rustrict, ADR-0037) stays on beside this list and already holds common abuse.

## Edit the list

- **Paste** as many lines as you like.
  Blank lines and repeats are left out, spaces are tidied (a tab between two words becomes one space), and everything is kept in lower case.
  The line under the box says how many it left out.
- The **count** beside the title is the entries in the box against the most the list holds, 2,000.
  An entry is at most 100 characters.
- While the box differs from the saved list, the line under it reads **Not saved yet**, with how many entries a save would add and remove.
  Leaving Settings does not lose what you typed: it is there, still not saved, when you come back.
  Closing the app or changing station does lose it.
- **Save changes** saves.
  It waits while a line has no letter or digit, is too long, or the list is over 2,000; the panel says which lines, and **Take these lines out** removes them from the box.
- **Discard changes** puts the saved list back in the box.

After a save the box shows the list in alphabetical order, and the chat uses it from the next message, with no restart.

## When two people edit at once

A save sends what you changed, not the whole list.
If Calum adds two entries while Rory, who opened the list earlier, adds another, all three are kept; an entry Calum took out stays out unless Rory typed it himself.
After your save the panel says what someone else added or took out while you were editing, and the box shows the list with their changes.

Nothing else of the chat's settings is touched by a save: not the terms, the minimum age, guests or the pictures' switches.

## Who may do what

| Who | The list of blocked words | The chat's other settings |
|---|---|---|
| An admin, or the station key | read and change | read and change |
| A producer, a presenter | read and change | nothing, as before |
| A screener | nothing | nothing |
| A chatter the station made a moderator | nothing; they see held messages and why | nothing |

Each change is a line in the moderation record: who, how many were added and removed, and how many the list holds.
The words themselves are not written there.

## If it does not work

- **The panel is not there.** You are signed in as a screener, the station is older than 1.4, or the window is the sandbox.
- **A word still gets through.** Check that it is a whole word of the message (a word of letters and digits does not match inside a longer one), and that any punctuation in it is the same character the chatter typed (a straight or a curly apostrophe).
  The sender may be staff or a moderator, who are not filtered.
- **Too much is held.** A phrase matches inside longer words: *on sale* holds *season sales*.
  Take the phrase out, or make it longer.

## More detail

[The chat service](/docs/reference/chat/#blocked-words) has the route, the limits and what is stored.
