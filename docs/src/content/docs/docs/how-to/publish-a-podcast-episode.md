---
title: "Publish an aired episode as a podcast episode"
description: "From 1.5: upload the finished MP3 or M4A of an aired episode from the Schedule tab, say whether a caller is heard, and what Replace, Unpublish, a keyed show and the station taking an episode down mean."
type: howto
status: draft
last_verified: 2026-12-06
sidebar:
  order: 12
---

From 1.5. Once an episode has aired, its finished recording can be published in the show's podcast feed and on its page, from the studio app.
The show's own presenter, a producer and an admin can publish.
The station publishes the file as it is: it does not cut it, convert it or make it louder, so export an **MP3** or an **M4A** from your editor first.

## Publish

1. Open the **Schedule** tab (`Ctrl+5`) and press the aired episode.
2. At the foot of the episode, under **Podcast**, press **Publish as a podcast episode…**.
3. Press **Choose a file…** and choose the finished episode.
   The line under the button says the longest and the largest file your station takes.
   You may add an **Opus copy** beside it; it is optional.
4. Answer **Is a caller heard in this file?**
   - **No**: nobody who called in is heard.
   - **Yes**: the dialog says on which date the station will take the episode down and delete its file, because callers agreed to their call being kept for that long and no longer. You do not have to remember the date.

   If the station saw a caller on air during the episode, it does not ask: the episode counts as having a caller, even if you cut them out.
5. Press **Upload and publish**.

The dialog closes and the **Podcast** panel shows the file on its way, with **Stop**.
You can work on other tabs meanwhile; the **Schedule** tab shows that a file is still going.
The episode is **not public** until the upload has ended and the station has checked the file. Then the panel says **Published**, by whom and when.

A podcast can need its own permission for the music in it: a licence to broadcast music does not always cover a download.
The dialog reminds you; it blocks nothing.

## Listen, replace, unpublish

- **Listen** plays the published file on your own computer.
- **Replace…** uploads a new file in place of the old one. The old one stays public until the new one is in; then the station deletes it. Podcast apps that already downloaded the old file keep it.
- **Unpublish…** takes the episode out of the feed and deletes the station's file. Copies people downloaded cannot be called back.

## What the panel can also say

| It says | Means |
|---|---|
| **Comes down** and a date | a caller is heard, and the station takes the episode down within 30 days |
| **Taken down** | the station took it down when the time callers agreed to ended. A version with no caller in it can be published |
| **Held back** | the show is [kept for people with a key](/docs/how-to/keep-a-show-for-people-with-a-key/); nothing of a keyed show goes in a feed |
| *It cannot be published* | callers were on air, and callers at this station are told their call is kept only until the show ends |
| *Publishing from here came with WeaveSignal 1.5* | the station is older; update it |

If a file does not arrive (the link dropped, you stopped it, or the station refused it), the panel says why, that nothing was published, and offers **Try again…**.

The station's side, with every limit and refusal, is in [The library and publishing](/docs/reference/library-and-publishing/).
