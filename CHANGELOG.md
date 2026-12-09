<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
# Changelog

## 1.5.0 (2026-12-07)

**About version numbers.** A new major version means you must change something to upgrade. Any release may change
the database, so back up first.

- **A Library tab in the studio app (Ctrl+7), and podcast episodes published from the Schedule tab.** The Library
  tab holds the music the station plays when no show is on air. Admins and producers add tracks, several at once,
  listen to them on their own computer, change their words, switch them off and delete them; until now the music
  went in through the API only. Presenters can look and listen; screeners do not see the tab. On the same tab an
  admin ticks which categories of music the station plays between shows (**Play between shows**); if your clocks
  were set up through the API, nothing changes unless you choose to replace the default clock.
  To publish a show as a podcast episode, open its aired episode on the Schedule tab, press **Publish as a podcast
  episode…**, choose the finished MP3 or M4A and say whether a caller is heard in it. You can listen to it, replace
  it, add an Opus copy and unpublish it. For the show's own presenter, producers and admins. If a caller is heard,
  the station takes the episode down by itself when the time callers agreed to ends, and it refuses the episode
  where callers are told their call is kept only until the show ends. A show kept for people with a key publishes
  nothing. Stations that play no music between shows and have no podcasts can ignore both. Update the station and
  the studio app to get them.
- **A personal stream address for each key, and keyed shows through edges.** A keyed show is one advertised to
  everyone and heard only with a key. Staff can now give a key an address, such as
  `https://station.example/members/<address>.opus`, to paste into a radio app, a smart speaker or a car's stream
  player: it plays the keyed show on now that the key opens, and stops when the key is revoked, paused or ended.
  Until now radio apps and smart speakers could not take a key. Make one on the key's page (**Stream address**)
  when a listener asks. And an edge (an optional extra server you run to take listeners' load off the station) can
  now pass keyed shows' sound on too: make a key of kind Machine, give it a stream address, and set that on the
  edge's relay as `RELAY_KEYED_ADDRESS` (the Edge images page says how). Stations without keyed shows can ignore
  this; stations without edges can ignore its second half.
- **Long files: music tracks of up to 3 hours and 700 MB.** The library took 30 minutes and 200 MB. The station
  now writes an upload to disk as it arrives and converts it a piece at a time, so a long file no longer fills its
  memory, and it refuses a file that would leave less than 1 GB free on its disk. A podcast episode can be 3 hours
  too: up to 700 MB as an MP3, and 200 MB as an M4A, because writing an M4A's tags reads the whole file into the
  station's memory. Both packages' web servers now pass 700 MB. If you run a proxy of your own in front of the
  station, raise its upload limit to match.
- **Security: update.** A JSON library the station and the studio app use (serde_json) is updated to 1.0.157, for
  RUSTSEC-2026-0649 and RUSTSEC-2026-0650: crafted JSON could crash the process reading it, or change JSON passed on
  by it. Releases up to 1.4.0 carry the older library. We have found no way for someone who is not signed in to
  reach either fault, and have not shown that there is none.

### Also new or changed

- **A slate of its own for each keyed show.** The slate is what the public hears while a keyed show is on. In a
  keyed show's **Who can listen**, choose **Its recording**: one of your carts, played on a loop while the show is
  on, such as an announcement or a teaser. Until now every keyed show played the station's one slate, whatever was
  chosen. Record the announcement as a cart, then pick it. Stations without keyed shows can ignore this.
- **A hold-up of up to 10 seconds no longer takes a live show off the air.** If a busy server holds playout up for
  up to 10 seconds while someone is live, listeners hear silence for that moment and the desk stays on the air.
  Before, a hold-up of 5 seconds or more dropped to the fallback files and ended the live show. Every station;
  nothing to do.
- **Uploads show their progress and can be stopped.** In the studio app, files go one at a time and carry on while
  you use other tabs; the tab shows how many are still to go. A dropped connection is tried again by itself. A
  track whose file names no title or artist waits as **NEEDS DETAILS** until you name it.
- **The top bar is a little tighter for everyone who has the new tab**, so that it fits: for admins and producers
  in windows under 1,800 px wide (seven tabs in one row from 1,440 px), for presenters under 1,500 px (one row at
  1,280 px, as before). At larger text sizes the bar takes two rows, as before. Screeners see no change.
- **Screeners no longer see the music library's list**, and each track says who added it.
- **The older way of attaching an episode's files follows the caller rule.** For integrations only:
  `PUT …/episodes/{e}/files` now counts a caller the station saw on air in the episode (the episode then comes
  down with the programme-recordings period, and is refused where nothing is kept after the show), and staff need
  to be the show's presenter, a producer or an admin. Integrations with a `shows:write` token keep working.

### Fixed

- **The Schedule tab's toolbar stays on one line** on a station whose time zone is not yet chosen. In a narrow week
  the legend shows its symbols only and two buttons shorten (**Time zone…**, and a key for **New keyed show**);
  their full words are in the tooltip. 1.4.0 listed this as a known limit. Admins of such stations; nothing to do.
- **An edge garbled keyed shows' sound.** An edge passing a keyed stream from its relay lost the sound within a
  second. It had been so since 1.3.2, unnoticed because no relay carried keyed sound before this release, so no
  listener heard it. The 1.5.0 edge image is fixed.
- **The listener stream's process uses less memory.** It held on to memory it had freed, so it used about 260 MiB
  after 20 minutes and kept growing for hours (a known limit since 1.3.4); now it uses about 160-175 MiB after 20
  minutes and grows far less. Every station; nothing to do beyond the update.
- **A studio app opened while the station was away lost its Keys and Library tabs.** Once it connected, neither tab
  came back until the app was closed and opened again (1.4.0 did the same with Keys). Now the app asks the station
  again who is signed in as soon as the station answers. Update the studio app.

### Upgrading from 1.4.0

Back up first, then update as you did for 1.4.0 (pull the new images; generate the Quadlet units again if you use
them). This release may change the database; once it has, 1.4.0 will not start on it.

- **Back up first: going back needs that backup.** 1.5.0 changes the database in five steps (migrations 0077,
  0078, 0080, 0083 and 0084: the clock that plays between shows, who added a track, an episode's podcast
  state and the callers seen on air in it, a key's stream address, and a keyed show's own slate). Once 1.5.0 has
  started, 1.4.0 will not start on that database. To go back to 1.4.0, restore the backup taken before the update;
  what changed since is lost.
- No port changes.
- **Cloudron:** nothing to set.
- **Compose, `weavesignal.sh` and Quadlets:** as for 1.4.0, with the 1.5.0 image. The bundle's web server now passes
  uploads of 700 MB. If a proxy of your own stands in front of the station, raise its upload limit to 700 MB for
  long tracks; if you set `playout.library_max_upload_mb` above 700, raise every proxy in front to match.
- **Edges and relays:** update them to the 1.5.0 images (`weavesignal-edge:1.5.0`, `weavesignal-relay:1.5.0`).
  Without `RELAY_KEYED_ADDRESS` they work as before.
- **The studio app:** update it (it offers the update itself). Signed in to a station older than 1.5.0, the Library
  tab and the Podcast panel say that the station is older.
- **For integrations:** new routes for the library (`/api/v1/library/tracks` with search, filters, sort and pages;
  `PATCH` and `DELETE` on a track; `…/listen` and `…/audio`; `/api/v1/library/space`;
  `/api/v1/library/between-shows`), for publishing (`…/episodes/{e}/podcast`, `…/podcast/opus`, `…/podcast/listen`,
  `…/podcast/audio`: staff only, never an API token), for a key's address (`/api/v1/listener-keys/{id}/address`,
  `…/address/show`) and the address itself (`/members/<address>.opus`, `.mp3`), and `slate_cart` in a show's access
  rule. A library upload may leave out `title` and `artist`: the file's tags fill them, and without them the
  answer is 422 `needs-details`. Every upload refusal carries a `kind`. Screeners are refused the library list.

### Known limits of 1.5.0

- **On Cloudron, files over 99 MB cannot be added, and neither can one the station takes more than about a minute
  to check.** Cloudron's own web server in front of the station refuses an upload over 100 MiB and gives up on one
  that has not been answered within about a minute. A one-hour MP3 took our test station more than two minutes to
  check, so it failed; short MP3 and FLAC files and WAV files under 99 MB work, tracks and carts alike. Opus files
  are the slowest to check (next point): on our busy Cloudron test station a 27-second Opus file took 37 seconds
  and a one-minute one failed, so on Cloudron convert Opus files to FLAC or MP3 first. Who is affected: Cloudron
  stations that want long tracks, long podcast files or Opus files. To do: add those on a Compose or Quadlets
  install, or keep them short. The studio's space panel shows the 99 MB limit.
- **Listen (the play button on the Library tab and the Podcast panel):** on Cloudron the station gives the sound
  to the app's public domain for 15 minutes, because Cloudron's login stands in front of the studio's own address;
  it was tried on a Cloudron test station with a command-line client, and playing inside the studio app against
  Cloudron was not tried. Cloudron's own logs may hold that 15-minute address while it lasts. In the app on Linux, a
  jump ahead past what has downloaded waits for the download; there is no stop control other than pausing; M4A files
  play only where the computer has the codec (Fedora needs RPM Fusion's). Compose and Quadlets stations are not
  affected by the first of these.
- **M4A and Opus podcast files are taken up to 200 MB** (an MP3 up to 700 MB): writing their tags reads the whole file
  into the station's memory. Three hours of M4A fit at about 148 kbit/s.
- **Converting a long track keeps one processor core busy** for about half a minute per hour of sound in MP3, FLAC or
  WAV. On a busy server, add long tracks when no show is live.
- **Opus files longer than about 45 minutes cannot be added to the library.** Opus is far slower to read: on our
  test computer a minute of Opus took about 13 seconds, and a file over ten minutes is read twice so that it never
  fills the station's memory, which the station's limit of 20 minutes of processor time for one file cannot hold
  beyond about 45 minutes (less on a slower server). Carts are as in 1.4.0: an Opus cart of five minutes takes about
  a minute to check, and one over about nine minutes is refused. Who is affected: stations with long Opus
  recordings. To do: convert them to FLAC or MP3 first. To be fixed in 1.6.
- **In the studio app, files cannot be dropped onto the window:** use **Choose files…**. Closing the window, signing
  out or switching station while files are still going stops them without asking; send them again.
- **A track whose file names no title or artist is sent again in full** once you name it: the station keeps nothing
  of the first try.
- **A personal stream address has not been tried through the home-network proxy** (`deploy/compose/lan.yaml`); it
  was tried through the Cloudron package's web server (it plays, in Opus and MP3, and stops within five seconds of
  a revoke). On the Compose route it is served over HTTPS only, so an app that cannot play HTTPS cannot use it. A key
  whose text is replaced loses its address: make a new one.
- **Keyed shows through an edge start later.** Through an edge's relay a keyed show straight after another starts up
  to about 40 seconds late, and a revoked key's stream there ends within the edge's revoked-list interval (30 seconds
  by default), not within seconds as at the station. If a keyed show's time changes after a listener's player
  started, the edge takes the change in at the player's next renewal.
- **A hold-up of more than 10 seconds still takes a live desk off the air**, and so does a hold-up of the desk's own
  part of the station alone (playout cannot see it). On a server that stalls every few seconds, a silent desk on
  air may never count as dead air.
- **On a busy server, the desk's sound can drop for about a second now and then** (playout logs `desk_buffer: Buffer
  emptied`; the desk's feed runs dry, a second of silence, then a fade back). 1.4.0 does it as well (about once in 7
  minutes on our busy test station, once in 3 with 1.5.0 in one short comparison). It matters only while the desk is
  on the air. A server with spare processor time does it far less.
- **On stations with keyed shows, a keyed show's end may still stall every stream for up to about half a minute**,
  as 1.3.3 and 1.3.4 could. We have not counted enough show ends to say it is gone. The watchdog restarts the
  listener process if a stream stays stuck.
- **The stream watchdog has met the real fault only once.** After a restart or an update, and from time to time,
  open each of your stream addresses; if one does not answer and does not come back, restart the station.
- **A watchdog restart disconnects every listener on every address**, edges' relays included. A radio app or smart
  speaker may not reconnect by itself (not tried). A stop or an update during such a restart takes longer.
- **On Compose and Quadlets a restart that hangs is not ended for you:** restart the listener container by hand.
- **A playlist has a short silence between tracks**, about a quarter of a second at most in 1.4.0's test.
- **The playlist's keys act on the live desk from every tab except the rehearsal desk.** During a rehearsal, press
  them on the rehearsal desk.
- **No warning when a keyed show runs on into another show's slot.**
- **After the daily certificate renewal restarts the live room (Compose and Quadlets, if you turn it on), we have
  not tried whether a desk or phone line reconnects by itself.** Look at the studio after the first time.
- **Old picture files of keyed shows are judged by when they were last written.** If something resets that time,
  for example copying files by hand into the picture folder while the desk is running, an old file is judged as new.
  In the usual installs the desk empties that folder each time its video starts.
- **Several faults together can still leave a keyed show's picture files open:** the database failing to record the
  show's start, then a restart of the station, then that episode being removed or the show made public, while the
  picture is no longer being written. The last 12 hours of that show's files could then be fetched without a key.
  After such a database fault, restart the desk.
- **A short blocked entry with punctuation matches inside longer words** (such as `'s` or `con.`), so it can fill
  the moderators' queue. Use longer entries.
- **A database fault can make a playlist play a track twice.** Check the list after such a fault.
- **Windows: the uninstaller of 1.3.3 and older still leaves the saved sign-ins**, also when a newer installer runs
  it. Update the studio app first, or remove them by hand as the install page says.
- **Key holders hear a keyed show about 13 seconds after playout plays it**, and are dropped about 14 seconds after
  the slot ends. A keyed show stays keyed until its slot ends: an overrun is public. A key does not stop a
  determined listener from recording what they hear.

## 1.4.0 (2026-12-01)

- **Playlists for DJs.** A playlist is a running order of the carts on your wall. Make one with
  **Playlist…** on the Carts tab, put it on the desk, and press **F8** for each track, from any tab; **F9**
  stops the track and **Shift+F8** plays the next one in your headphones only. The list sits beside the cart
  wall, and two lines on the Desk say what is playing and what is next. The station and each show can keep
  several lists. In the rehearsal studio the same keys play the list your show would play on air, to the
  rehearsal only, and the live list does not move. If you do not play music this way, nothing changes: there is one new button on the
  Carts tab.
- **A playlist can play on by itself.** Choose *Play the next one* at the top of the list and the next track
  starts when one runs out, after a short gap. It stops by itself at the end of your show's time, when the air
  goes to automation and after any fault, and then says HELD with the reason; **F8** carries on. Someone on air
  with no show in the schedule has no playing on.
- **The audio engine is newer, and the project now builds it itself, with no non-free parts.** From 1.0.0 to
  1.3.4 the Cloudron image carried the Liquidsoap package its authors publish. That package contains a copy of
  FFmpeg built with fdk-aac and other options that FFmpeg itself marks "nonfree and unredistributable".
  WeaveSignal never used it to encode AAC, but it was in the image, and our notices wrongly said fdk-aac was
  not used anywhere. Compose and Quadlets stations pulled the authors' own image, built the same way. 1.4.0
  builds Liquidsoap 2.5.0-rc2 from its source against Ubuntu's FFmpeg, leaves fdk-aac out, checks every build
  for it, and runs that build on all three ways of installing. The build carries two fixes: one Liquidsoap's
  developers made after that version, and one of the project's own, which keeps each stream about 12 seconds in
  hand as before. Nothing to do beyond the update. `NOTICES.md` says where the source is.
- **For about 10 seconds after a stream starts or restarts, a new listener hears nothing yet.** Their player is
  connected and waits, then plays. 1.3.4 turned them away for that time. A start, a restart, and each keyed
  show's end for the keyed streams.

### Also new or changed

- **A chat ban now warns the screener.** If someone banned in the station's chat calls from the player page
  while signed in to the chat, the screener sees them marked BANNED BEFORE, with the day and the reason. It is a
  warning only: the call goes through, and the caller is not told. Callers who are not signed in are not
  checked, and time-outs and lifted bans do not show. The call-in form says that signed-in calls are checked.
- **Blocked words in the chat can be edited in the studio.** Settings has a new panel for an admin, a producer
  or a presenter: one word or phrase on each line. A message with one is held for a moderator. If your station
  has no such list, there is nothing to do.
- **A blocked word with punctuation in it now works.** An entry such as `half-wit` or `o'neill` matched nothing
  before; it now holds any message with that run of text in it, so `half-wit` also holds *half-witted*. The
  punctuation must be the same character the person types: add `o'neill` and `o’neill` if both are typed. An
  entry of punctuation alone is refused, and one already in the list holds nothing.
- **Settings back to the station's file.** A time zone, the phone line's consent words or voice, or a chat
  switch changed in the studio now has a button that puts the settings file's value back. Admins only. The time
  zone button warns that every show slot moves, as any zone change does.
- **Pulling from an SRT source with a passphrase.** Paste the partner's address with its `passphrase=` as they
  send it. The station takes the passphrase out of the address, keeps it sealed and never shows it again. If you
  change the token key, set such pulls up again. A wrong passphrase shows only in the station's log. An `&` in
  a passphrase is written `%26` in the address.
- **A warning when a keyed show runs over.** The desk counts down the last two minutes of a keyed show's slot,
  and warns if the slot ends while someone is still on air. When another show's slot starts as the keyed one
  ends, there is no warning after the end, because the person on air is taken to be the next presenter.
- **A public station on Compose or Quadlets can renew its calling certificate by itself.** For stations set up
  with `weavesignal.sh --public` or Quadlets; others can ignore it. Before, unless someone restarted the live
  room's server, the old certificate expired there and guests who can only connect through TURN over TLS could
  not join. It is off until you turn it on: add the daily line the install prints (Compose), or enable
  `weavesignal-turn-renew.timer` (Quadlets). It restarts that one server, only when there is a new certificate,
  nobody is in a room and no show is on air.
- **Clearer words.** The episode editor now says that marking an episode **Pre-recorded** does not play anything
  yet, and two messages no longer send you to a screen that does not exist.
- **A new setting, `DESK_BUFFER_S`**, is playout's cushion of the desk's sound: half a second, or one second on
  Cloudron. If a very busy server holds playout up for longer than that, listeners hear a moment of silence and
  the desk stays on the air. Most stations can ignore it.
- **Every image is rebuilt with newer system packages** (of 2026-11-30; each image lists them under
  `/usr/share/weavesignal/`), so the first download of 1.4.0 is large.

### Fixed

- **The newer engine can no longer lose a stream while setting it up.** Liquidsoap 2.5.0-rc2 can fail to set a
  stream up, at a start, a restart or when a keyed show ends, and then every stream could stay silent. The fix
  its developers made is in our build: 9,000 stream set-ups and 180 starts ran without a failure (without it,
  failures came within minutes). 1.3.3 and 1.3.4 list a stall after a keyed show's end as a known limit; the
  engine they ran is a different one, and we have not counted enough show ends to say that limit is gone.
- **Keyed shows: a key holder could hear the start of the next keyed show.** When a keyed show began within about
  14 seconds of the last one's end, people with a key for the first show could hear its first seconds. The keyed
  stream is now silent until they have been disconnected, so the next show's key holders miss its first seconds.
  Stations with keyed shows close together; nothing to do.
- **Old keyed pictures are no longer served.** With video on, if the picture stopped being written while the desk
  kept running, a keyed show's last picture files could in time be fetched without a key (found by reading the
  code; not seen happening). A picture file or playlist written more than 12 hours ago is now served to nobody.
  Stations with video and keyed shows; nothing to do.
- **The studio app notices a network that has gone quiet.** If Wi-Fi dropped silently or a VPN stopped passing
  traffic, the top bar could say **Connected** for minutes over a desk that had stopped changing. It now says
  *Control plane not connected* within 25 seconds, with the reason, and reconnects by itself.
- **The top bar and the Connecting panel no longer contradict each other.** **Connected** now means the station
  has answered, and while the app retries it says *not connected* steadily.
- **The Carts tab's foot is whole again.** Since 1.3.2 the line of key hints under the cart wall could be drawn
  one hint under another, squeezing the carts above it, badly in a small window.
- **A key that works on every tab now says what it did** on the Schedule, Keys and Settings tabs too.

### Upgrading from 1.3.4

- **Back up first: going back needs that backup.** 1.4.0 changes the database. Once 1.4.0 has started, 1.3.4
  refuses to start on that database.
- No port changes.
- **Cloudron:** nothing to set.
- **Compose and `weavesignal.sh`:** from the 1.4.0 checkout, run it again with the 1.4.0 image. It also pulls
  the new engine image, `weavesignal-liquidsoap` (for amd64 computers, as the other images are). If you set
  `LIQUIDSOAP_IMAGE` in your settings file, your image is used instead.
- **Quadlets:** stop the station (`systemctl --user stop weavesignal.target`). From the 1.4.0 checkout set the
  new image in your settings file: `deploy/compose/weavesignal.sh --no-start --env-file <your settings file>
  --image forgejo.weavesignal.top/weavesignal/weavesignal-server:1.4.0`. Then generate the units again, as for
  every release, copy them, run `systemctl --user daemon-reload` and `systemctl --user start
  weavesignal.target`.
- **The studio app:** update it (it offers the update itself). A station older than 1.4.0 shows no Playlist…
  button.
- **For integrations:** playlists have new routes (`/api/v1/playlists`), three new cart commands
  (`playlist_next`, `playlist_stop`, `playlist_cue`) and a `playlist` part in the studio view; `carts:read`
  reads lists, `carts:write` changes the station's, `carts:fire` works the list on the desk. Tracks played from a
  list are carts: they are in the per-play log and its CSV, not in the SoundExchange report.
- **If a script of yours sends the chat's settings:** leaving `blocked_words` out now keeps the stored list
  (before, it emptied it). To empty it, send `"blocked_words": []`.

### Known limits of 1.4.0

- **A hold-up of about five seconds or more on a busy server still takes a live desk off the air** for a moment,
  as in 1.3.4. After such a hold-up listeners can stay up to about five seconds further behind.
- In a week that runs across two months, the Schedule's colour legend can drop to a second line in a window 1,440
  wide, as in 1.3.4.
- **The listener process's memory grows, and the cause is not known.** In 1.3.4's 4-hour test it grew from 227 to
  306 MiB. If your station runs short of memory, restart it, and please report it.
- **On stations with keyed shows, a keyed show's end may still stall every stream for up to about half a minute**,
  as 1.3.3 and 1.3.4 could. A fault of this kind in the newer engine is fixed in our build; we have not counted
  enough show ends to say the old one is gone (150 in our latest test, none stalled). The watchdog restarts the listener process if a stream stays stuck.
- **The stream watchdog has met the real fault only once.** After a restart or an update, and from time to time,
  open each of your stream addresses; if one does not answer and does not come back, restart the station.
- **A watchdog restart disconnects every listener on every address**, edges' relays included. A radio app or smart
  speaker may not reconnect by itself (not tried). A stop or an update during such a restart takes longer.
- **On Compose and Quadlets a restart that hangs is not ended for you:** restart the listener container by hand.
- **A playlist has a short silence between tracks**, about a quarter of a second at most in our test.
- **The playlist's keys act on the live desk from every tab except the rehearsal desk.** During a rehearsal, press
  them on the rehearsal desk.
- **No warning when a keyed show runs on into another show's slot.**
- **After the daily certificate renewal restarts the live room (Compose and Quadlets, if you turn it on), we have
  not tried whether a desk or phone line reconnects by itself.** Look at the studio after the first time.
- **Old picture files of keyed shows are judged by when they were last written.** If something resets that time,
  for example copying files by hand into the picture folder while the desk is running, an old file is judged as new.
  In the usual installs the desk empties that folder each time its video starts.
- **Several faults together can still leave a keyed show's picture files open:** the database failing to record the
  show's start, then a restart of the station, then that episode being removed or the show made public, while the
  picture is no longer being written. The last 12 hours of that show's files could then be fetched without a key.
  After such a database fault, restart the desk.
- **A short blocked entry with punctuation matches inside longer words** (such as `'s` or `con.`), so it can fill
  the moderators' queue. Use longer entries.
- **A database fault can make a playlist play a track twice.** Check the list after such a fault.
- **Windows: the uninstaller of 1.3.3 and older still leaves the saved sign-ins**, also when a newer installer runs
  it. Update the studio app first, or remove them by hand as the install page says.
- **Key holders hear a keyed show about 13 seconds after playout plays it**, and are dropped about 14 seconds after
  the slot ends. A keyed show stays keyed until its slot ends: an overrun is public.
- Radio apps and smart speakers cannot take a key yet. Edges' relays do not carry keyed sound. Every keyed show
  plays the station's one slate. A key does not stop a determined listener from recording what they hear.

## 1.3.4 (2026-11-29)

- **A stream address that stops answering is meant to mend itself.** Since 1.3.2 a station's
  stream (or one of its MP3 or keyed streams) could answer 404 and stay that way until the
  station was restarted. The listener process now notices when its own stream is refused like
  this for 90 seconds and restarts itself. Every listener is disconnected for about a minute
  at most, and players reconnect. It restarts at most once every 30 minutes and three times a
  day. If only a keyed stream stops answering, it waits until nobody is listening: for the one
  the player uses 30 minutes at most, for the keyed MP3 as long as it takes. The cause is
  not known. Our test causes the same refusal by other means; on 29 November the watchdog also met
  the real fault once, on our test station, restarted by itself, and the streams answered again
  within seconds. The log says `RESTARTING THE LISTENER PROCESS`; please report it if you see it.
  `LISTENERS_WATCHDOG=false` turns the restart off and keeps the log line. If a restart hangs,
  a Cloudron station stops the process after 5 minutes and starts it again; on Compose and
  Quadlets, restart the listener container yourself.
- **With video on, the public picture comes back after a restart during a keyed show.** Before,
  a station that started while a keyed show was on, an update included, went on refusing the
  public picture after the show ended, until the next restart, and refused it to other shows'
  key holders. The show's own picture is still kept from everyone without its key. A station
  with video off, as installed, was never affected.
- **Removing a video quality no longer leaves its last files behind.** This affects Compose and
  Quadlets stations with video on, in 1.3.2 and 1.3.3: after a quality was taken out of the
  settings, its last video files stayed on disk, and any recorded during a keyed show could be
  fetched, by someone who knew the address, once the show was more than a day old. 1.3.4 removes
  them when the video starts; there is nothing to do. Cloudron stations empty that folder at each
  restart of the app. We found this by reading the code and have not seen it happen.
- **Windows: removing the studio app with Delete the application data ticked now removes the
  saved sign-ins** too (each station's, and the bridge's two). It applies once 1.3.4 is
  installed: an older version's own uninstaller still leaves them, so update first, or remove
  them by hand as the install page says. With the box not ticked you stay signed in.
- **The studio app no longer shows a false fault while it starts.** For a second or two it read
  FAULT, "No desk" and PLAYOUT DOWN. It now says Connecting until the station answers, and Not
  connected, with the reason, if it does not.
- **Missing spaces** in Settings, Updates, in the frame's account words and in about twenty
  places a screen reader reads.
- Cloudron's first-run text counts all three ports for hosts' own studios (Icecast, SRT and
  WHIP), and the page on video platforms says what was seen of Gab, with dates.

### Upgrading from 1.3.3

- No database change and no port changes. Back up first, as for every release.
- **Cloudron:** nothing to set. `weavesignal.env` gains a `LISTENERS_WATCHDOG=true` line.
- **Compose and `weavesignal.sh`:** run it again with the 1.3.4 image.
- **Quadlets:** stop the station (`systemctl --user stop weavesignal.target`). From the new
  checkout set the new image in your settings file: `deploy/compose/weavesignal.sh --no-start
  --env-file <your settings file> --image
  forgejo.weavesignal.top/weavesignal/weavesignal-server:1.3.4`. Without `--image` the file
  keeps your old image, and while the station runs the script refuses because its ports are in
  use. Then generate the units again, as for every release, copy them, run
  `systemctl --user daemon-reload` and `systemctl --user start weavesignal.target`.
- **Two streams given the same mount** (only if you set `COMPAT_MOUNT` or `COMPAT_HIGH_MOUNT`
  to a keyed stream's name, or to another's name with or without a leading `/`): they get in
  each other's way, and every stream can drop for about half a minute, again and again (in 1.3.3
  too). The log now says `MOUNT CLASH` at each start. Choose another name.
- **The studio app:** update it (it offers the update itself).
- **Edges:** nothing changed in them.

### Known limits of 1.3.4

- **The listener process's memory grows, and the cause is not known.** In a 4-hour test it grew
  from 227 to 306 MiB; a 12-hour test of 1.3.3 grew from 222 to 364 MiB and was still rising
  slowly at the end. If your station runs short of memory, restart it, and please report it.
- **On stations with keyed shows: when a keyed show ends, every stream can stall or drop for up
  to about half a minute, and a keyed stream address can stop answering.** 1.3.3 does the same.
  The watchdog restarts the listener process for a stuck keyed address once nobody is listening
  (for the keyed stream the player uses, after 30 minutes at most). Seen once on our test station
  and in a repeated test of both versions; a fix is planned for the next release.
- **The stream watchdog has met the real fault only once.** Why a stream address stops answering
  is not known. After a restart or an update, and from time to time, open each of your stream
  addresses; if one does not answer and does not come back, restart the station.
- **A watchdog restart disconnects every listener on every address**, edges' relays included. A
  radio app or smart speaker may not reconnect by itself (not tried).
- **On Compose and Quadlets a restart that hangs is not ended for you:** restart the listener
  container by hand. On Cloudron it is ended after 5 minutes.
- A stop or an update that arrives while the watchdog is restarting takes longer than usual.
- **Windows: the uninstaller of 1.3.3 and older still leaves the saved sign-ins.** That includes
  *Uninstall before installing* in a newer installer, which runs the older uninstaller. Update to
  1.3.4 first, or remove them by hand as the install page says.
- **Key holders hear a keyed show about 13 seconds after playout plays it**, and are dropped
  about 14 seconds after the slot ends. A keyed show stays keyed until its slot ends: an overrun
  is public.
- Radio apps and smart speakers cannot take a key yet. Edges' relays do not carry keyed sound.
  Every keyed show plays the station's one slate.
- A key does not stop a determined listener from recording what they hear.

## 1.3.3 (2026-11-28)

- **A keyed show's episode files are held back**, which 1.3.2 did not do: its podcast feed,
  `GET /api/v1/public/episodes` and `/media/episodes/` did not look at a show's key rule, so
  episode files attached to a keyed show could be fetched without a key. Now, while a show is
  kept for people with a key, its feed lists no episode, the list leaves the show out and its
  files answer 404; they are back when the show opens to everyone. What was downloaded before
  cannot be called back.
- **The picture edge reaches a station behind two intermediate certificates**, which current
  Let's Encrypt certificates can have: the 1.3.2 edge image answered 502 and served nothing. It
  also reads the revoked-key list when the station is given by host name (`/etc/resolv.conf`, or
  the new `EDGE_RESOLVER`); 1.3.2's did not, so such an edge would go on taking a revoked or
  paused key until its token ended.
- **`/media/episodes/` serves only a file an episode names.** It served any file in the folder,
  so a recording copied there and not yet attached could be fetched by its name. A file you link
  to from elsewhere must be attached to an episode.
- **The player's Pause button works on a station with a picture.** After Pause it stayed
  **Pause** and did nothing until the page was reloaded, with the picture and with **Audio only**;
  the same happened when the stream stopped by itself or did not start. 1.3.2 has the same code.
- **A microphone chooser** on the invitation page and the player's call-in, before joining and
  during a call: the page names the microphone in use and lists the others, keeps the choice on
  that device, and says so when the one chosen is not there. Echo cancelling stays on and gain
  control off. Speakers are not chosen on any page. Not tried with a real microphone unplugged,
  on a phone, or in Safari.
- **`/join/` opened without an invitation** says **Join with an invitation**, who the page is
  for, what to do with the link and who to ask, and links to the player. It no longer reads as a
  broken link.
- **The tick Keyed show means a key is needed now.** A show that has opened to everyone is not
  ticked, and the list changes when a show opens by itself. The studio's words say that a keyed
  show's podcast feed and episode files are held back, earlier episodes included.
- **Picture, with its sound is no longer offered** for a new key: it opened what **Sound and
  picture** opens. Keys made with it go on working and are shown as they are, and the API still
  accepts `video`.
- **Start now in the DJ's setup:** a first setup's third part opens with it, as New show does.
- **The version is drawn in the narrowest studio window** (1,280 px), where 1.3.2 left it out in
  a frame of one row.
- **The keyed redeem answer no longer carries the key's `label`**, which is staff's name for the
  key; nor do the redeem's and the renewal's refusals. The player never showed it.
- **Carts on a new installation are brought to −16 LUFS**, the level the stream plays at. A
  station upgraded from an earlier release keeps −23. To change it, set `CARTS_LOUDNESS_LUFS`
  (Compose, Quadlets, or Cloudron's `weavesignal.env`) or `carts.loudness_lufs`. Carts already
  on the wall keep their level until their sound is loaded again (migration 0073).
- **A quieter playout log:** files in the fallback folder that cannot be sounds (a README, a
  cover picture, a hidden file) are no longer offered to the decoder, which refused them about
  once a second. A sound file that does not play is still logged, and the playout reference says
  what each message means.
- The keyed-shows reference says that an edge ignores the unused bits of a token signature's
  last character, which is harmless, and that the station does not.

### Upgrading from 1.3.2

- **Migration 0073** (the carts' level for stations that exist) runs by itself at the first start.
  Back up first, as for every release.
- **Carts keep their level:** an upgraded station stays at −23 LUFS. Only a new installation gets
  −16.
- **Cloudron:** nothing to set and no port changes. `weavesignal.env` gains an empty
  `CARTS_LOUDNESS_LUFS=` line; leave it empty to keep your station's cart level.
- **Compose and `weavesignal.sh`:** run it again with the 1.3.3 image.
- **Quadlets:** generate the units again from the new checkout, as for every release.
- **Episode files:** if a show is kept for people with a key, its podcast feed now lists no
  episode and its files answer 404. A file you link to from elsewhere must be attached to an
  episode, or it is no longer served.
- **Edges:** run them from the 1.3.3 edge image. An edge given the revoked-key list by host name
  looks the name up with the DNS servers in `/etc/resolv.conf`; set `EDGE_RESOLVER` to use others.
- **The studio app:** update it (it offers the update itself) for the words on keyed shows and
  Start now in the DJ's setup.
- **With video on: upgrade while no keyed show is on.** The upgrade starts the station; if a keyed
  show was on at the time, restart it once after the show has ended, or its public picture stays
  refused (see Known limits).

### Known limits of 1.3.3

- **A stream address can stop answering and stay stopped** (404, while others play) until the
  station is restarted. Seen on two stations running 1.3.2, once on public streams and once on a
  keyed one; the cause is not known, and 1.3.3 uses the same streaming engine, so it may do the
  same. After a restart or an update, and from time to time, open each of your stream addresses;
  if one does not answer, restart the station.
- **With video turned on (it is off as installed), do not restart the station while a keyed show is
  on.** A start during a keyed show's slot, an update included, leaves the public picture and HLS
  sound refused after the show ends. Restart once when no keyed show is on. 1.3.2 does the same.

## 1.3.2 (2026-11-25)

Shows advertised to everyone and heard or watched only with a key. Not in 1.3.2: keyed sound
through edges' relays (edges carry the keyed picture; key holders' sound comes from the station
itself), a personal stream address for radio apps and smart speakers, a keyed show that overruns
its slot, and a slate of its own for each show.

- **The way to a keyed show, in the studio app** (the operator's click-through of the test build). One
  control, the tick **Keyed show** with the key, wherever a show is in sight: each row of the
  Schedule's list of shows, the top of a show's pane, an episode and a date not drafted yet (a key
  keeps the whole show, and an aired episode says so), the Keys tab's **Make a show keyed…**, and
  New show, with **New keyed show** beside it. The dialogs that keep a show, make a key and send it
  carry the three steps as buttons; the less obvious fields of a key have hints; a keyed show's
  cards say **Keyed**; **Who can listen** is right under the show's name in its editor.
- **The player says Listen or watch live** where the station sends a picture, not Watch live.
- **The version in the studio's frame is a tick, then `v1.3.2`**, the v back beside the glyph,
  and never given up for room: a longer version in a tight frame reads `✓v1.3.10`, without the
  gap, where it read `✓1.3.10`.
- **A key for the picture carries the show's sound** (the operator's answer, 2026-11-25). A
  `video` key's token opens the keyed streams and the HLS sound beside the picture, as a `both`
  key's does (it was refused them: a picture with no voice); it is given the `av` claim, so an
  edge on an older image honours it. The studio's choice reads **Picture, with its sound**.
- **`/listen/` opened without its key has a box for it.** The page a key's link leads to, opened
  bare (a link that lost its end, a key read out or printed), says **Listen with a key** and
  offers the player's own box, open: the key typed or pasted there (or the whole link) is
  checked and refused in the same words, and when it opens the show on now, the show starts.
- **The player greets a key's holder with *Welcome* alone**, and its badge says *Your key is on
  this device*: the name staff gave a key is theirs, and is no longer shown to its holder or kept
  in their browser.
- **Shows that need a key.** A show can be set to `key` (`PUT /api/v1/shows/{show}/access`), with
  the time it opens to everyone by itself (early access) and what the public is to hear meanwhile
  (kept for a later release: in 1.3.2 every keyed show plays the station's one slate, its slate
  file, else its fallback music). Setting it is a producer's or an admin's; it is refused (409)
  while playout has keyed shows off and (503) while playout does not answer.
- **Listener keys.** A producer or an admin, or an API token with the new `keys:manage` scope,
  makes keys (`/api/v1/listener-keys`): personal, group or machine, for sound, video or both, for
  chosen shows, with a window, limits on devices, listens and people, and a state (active,
  paused, revoked). A key can be changed, extended, paused, resumed, revoked and replaced in
  place; its text stays the same and every change is logged. Families issue one key per
  recipient, exported as CSV; `POST …/find` says whose a found key was; the leak report
  (`GET /api/v1/listener-keys/leaks`) ranks keys by how likely they were passed on, with reasons.
  `key.first_used` and `key.ended` go to webhooks, never with the key's text.
- **A key earns a token for one show's window.** `POST /api/v1/keyed/redeem` trades a key's text
  for a token (`ks1.…`, ECDSA P-256 from the station's token key, so an edge checks it with the
  public key alone) for the show named, else the keyed show on now, else the next one, with its
  `show`, `starts_ms`, `expires_ms` and the keyed addresses (`urls`). `POST /api/v1/keyed/renew`
  re-reads the key about once a minute: a signed-out device, a narrowed key or one with nothing
  on the schedule (`not_scheduled`) is stopped there; a pause or a revoke stops a listener at
  once. Limits are checked under the key's row lock; wrong keys and lost-key requests are
  limited per address. A lost key is emailed when the station's mail is set up, and logged for
  staff when it is not.
- **A keyed show is kept from the public.** The control plane shuts playout's public gate on the
  schedule (a few seconds before an episode to a few after, plus the profanity delay): the public
  stream plays the slate while a keyed feed carries the show to keyed mounts only the control
  plane reaches. `/listen/k/<show>/<token>/…` carries a keyed stream and ends it the moment its
  key is revoked or paused; `/hls/k/<show>/<token>/…` serves the keyed picture; the public `/hls/`
  is held back and serves no segment that may hold a keyed moment; RTMP out stops for the window;
  the legal logger records the keyed programme; edges check keyed HLS against the public key and
  the revoked list (`/api/v1/keyed/revoked`). Key holders, about 13 s behind playout, hear the show
  to its end before the keyed mounts are dropped. Migration 0072 keeps the times the gate was shut.
- **The Keys tab in the studio app** (`⌃6`, a producer's and an admin's). Make a key (the common
  case already chosen), make many from a pasted list or as numbered keys without names, each a
  family; a key's own page with its use, the devices that hold it and its change log; send (the
  link, the key to read out, a QR code and a message ready to copy; the station sends nothing
  itself), change, extend, pause and resume, replace, revoke and, for an admin, erase, each in
  place; Find a key; the leak report; CSV exports. It says what is so when it cannot show keys,
  and uses the station's own renewal pace, ends-soon days and device hold. `N` makes a key and `/`
  searches.
- **Who can listen, in the show editor**, and a key beside a keyed show on the Schedule. The
  desk's Playout panel (`desk.keyed`) says, from the studio's view, which keyed show's window is
  open, what the public hears as playout says it, and whether playout keeps the show from them:
  when it does not, the line is an alarm.
- **The player takes a key.** A key's link (`/listen/#key=…`, the key taken out of the address as
  the page opens) or the key typed into **Enter a key**; a welcome with what the key opens and
  until when; a quiet badge; the end said in the key's last days; its own words for every
  way a key does not work (never "token"), with the devices that hold a key and Sign out when it
  is in use on too many; **Lost your key?**; **Can't hear the show?**. It finds the keyed show on
  now by id and plays the station's keyed stream or picture from the redeem's `urls`; when a keyed
  stream stops it asks about the key at once, so a revoked key is said in words, never silence;
  when the show ends it goes back to the public programme by itself; without a key it plays the
  public sound while the public picture is held back. The join page tells a guest of a keyed show
  who hears it.
- **API additions.** `GET /api/v1/player` carries `show_id` and `keyed`; the studio's view carries
  `keyed` (`show`, `kept`, `public_hears`); `GET /api/v1/listener-keys/signing` carries
  `ends_soon_days` and `device_hold_s`, and `POST /api/v1/keyed/devices` `device_hold_s`;
  `GET /api/v1/public/keyed-shows` carries `on_now`; playout's `keyed.status` says its `slate`.
- **New `[keys]` settings, and `KEYED_SHOWS` (on) in the Compose bundle.** Migration 0071. A key's
  text and email are sealed in the database under the station's token key, and tokens are signed
  with a key made from it: a station with keyed shows sets `WEAVESIGNAL_CONTROL_TOKEN_KEY` itself.

### Small fixes (1.3.2)

- **The desk names the show on air.** With no `studio.show` setting, the stage's heading, the
  rundown's head, the End show dialog and the screener's line name the show the schedule has on
  air (the one the top bar's step names), or say *No show on air*; they no longer say *No show
  set*. The rundown prints no developer sentence; with no rows of its own it shows the show on air
  and the next to start (with its weekday when it is more than half a day off), and says *Nothing
  scheduled* only when there is neither.
- **Design review of 1.3.1's screens.** The pack notice says what it counted, stays until
  **Not now** or a finished load, and is drawn on the Desk only while nobody is on air; the
  first-minute line is easier to read and the invitation follows it; the Staff panel says how a
  station-key window signs out after adding its person; the stage head and the ON AIR chip say
  *a cart is playing*; **Copy link** says when the address works on this computer only; the
  player's page on plain HTTP leads with what works and draws no button that cannot.

### Answers of 2026-11-24 (1.3.2, backend)

- **Now playing names only a keyed show.** While a keyed show's window is open
  `GET /api/v1/now-playing`, its events and the `now_playing.changed` webhook say `now.kind`
  `show` with the show's name as `title`, no artist or album, and no `next`; the studio's own
  Playout view keeps the tracks. The docs say a keyed show stays keyed until its slot ends and that
  a key holder is about 13 s behind playout (accepted, to be shortened later).
- **The pages name the show on air by the schedule.** The player's, the join page's, a moved pass's
  fallback and the desk's slate words take the schedule's show, as the desk's heading does; the
  `[studio] show` setting is what they say between shows.
- **API additions.** The studio's `keyed` view carries `confirmed` (playout answered at the last
  look); `POST /api/v1/keyed/lost` answers `{message, mail}` and `GET /api/v1/public/keyed-shows`
  carries `mail` (the station sends email), the message following it; `GET /api/v1/pass` carries
  `show_id` and `keyed` (the show the invitation is for and whether it needs a key now);
  `GET /api/v1/schedule/rule/now` gives the rule of a show that starts at the next whole minute
  (the New show wizard's Start now). A window preparing a show may make the presenter's own
  microphone link.

### Upgrading from 1.3.1

- **Migrations 0071 and 0072** (listener keys, and the times the public gate was shut) run by
  themselves at the first start. Back up first, as for every release.
- **Cloudron:** nothing to set and no port changes. Keyed shows are on, and the package keeps its
  own token key.
- **Compose and `weavesignal.sh`:** run it again with the 1.3.2 image. `KEYED_SHOWS` is on unless
  `.env` says `false`, and the script keeps the `CONTROL_TOKEN_KEY` it made earlier. **Keep that
  key once keys exist:** a key's text is sealed under it, and the public key an edge holds comes
  from it. If it changes, Send can no longer show a key's text (replace the key), and every edge
  needs the new public key.
- **Quadlets:** generate the units again from the new checkout, as for every release.
- **Edges:** before the first keyed show, give each edge the station's public key
  (`EDGE_KEYED_PUBLIC_KEY`, from `GET /api/v1/listener-keys/signing`) and
  `EDGE_KEYED_REVOKED_URL`. Never name the keyed mounts in a relay's `RELAY_MOUNTS`.
- **The studio app:** 1.3.1 has no Keys tab. Update it (it offers the update itself) before you
  make keys.
- **Listeners:** with no keyed show on, the streams are as before (the player and the join page now
  name the show the schedule has on air). While a keyed show is on, the public stream plays the
  slate, the public picture and RTMP out are held back, and now playing names only the show.

### Known limits of 1.3.2

- **A key holder hears the show about 13 seconds after playout plays it** (the listener mount's
  burst), and is dropped about 14 seconds after the slot's end. A keyed show straight after
  another starts its stream up to 14 seconds late.
- **A key keeps a whole show**, every episode to come; a key for one episode is for a later release.
- **A keyed show stays keyed until its slot in the schedule ends**, and no longer. If a show
  overruns, or a source keeps sending after the slot, what follows is public. Slots that do not
  meet leave a public gap between them: a show set to run from 00:00 to 23:59 each day, with a
  source that never stops, is public for about 45 seconds each night (worked out from the
  window's margins on the test station, not heard).
- Radio apps and smart speakers cannot take a key yet (no personal stream address), and edges'
  relays do not carry keyed sound.
- Whichever slate a show names, the public hears the station's one slate: its fallback music,
  or the loop WeaveSignal ships when the fallback folder is empty.

## 1.3.1 (2026-11-23)

- **A page that reloads knows whether it is standing by.** A person's own state
  (`GET /api/v1/pass/events`) carries `standing_by`: at the live desk, off air, and not on air
  since they arrived. A guest taken off air no longer reads as standing by after a reload.
- **A moved pass remembers its show's name.** After a reload, `GET /api/v1/pass` for a pass made
  by a move from the rehearsal studio names the show it was made for (the pass carries
  `show_name`), not whichever show is on air. Passes made before 1.3.1 still name the show on air.
- **A rehearsal link opened after the move says so.** Someone who was not in the rehearsal when
  it moved to the live studio is no longer told "This page takes you there"; their link says it
  goes nowhere and to ask for a live-studio link.
- **The live studio's view carries a move.** `GET /api/v1/studio` (and its events) gives each
  source `standby_until_ms` for someone moved from the rehearsal studio who is not on air yet, and
  the post `opening` (`on`, `mute`, `host`, `standby_until_ms`) while a move's opening state waits
  for the show, so every window shows "From rehearsal", not only the one that pressed Move.
- **The station gives the rehearsal desk's strips.** Each person in `GET /api/v1/rehearsal` has a
  `slot` (from 1), the lowest free number when they arrive, kept while the desk lists them, so
  every window draws the same person in the same strip.
- **The rehearsal view says whether you may run it.** `GET /api/v1/rehearsal`, its events and the
  answers of open, commands and end carry `may_run`: whether the person asking may run the open
  session, so a window does not have to guess or wait for a refusal.
- **Take one person out of a rehearsal.** `POST /api/v1/rehearsal/remove` takes one person out of
  the rehearsal room and ends their rehearsal link for that session; the rehearsal carries on
  for everyone else.
- **An undrafted date says where its host comes from.** Each of `dates` in
  `GET /api/v1/schedule/episodes` has `from` (`room` or `own`) like an episode, so the Own studio
  mark shows before the episode is drafted.
- **A station that cannot read what a bridge sends is left alone for about 30 seconds.** When a
  station admits a host's software through the studio app's bridge and then refuses what it
  sends (a format it cannot read), the bridge now waits about 30 seconds before trying again
  from the first refusal, not 2, 4, 8 … seconds. A refusal at the door (a wrong key, a slot not
  open yet) still starts at a second or two.

- **`weavesignal.sh --lan`: listen on a phone or another computer at home.** The Compose installer
  can open the player and the stream to one address of your own network (`--lan`, or `--lan 192.168.1.20`;
  without an address it takes the one private address on a real network card and stops to ask when
  there are two): one small web server (`lan.yaml`, Caddy) on that address and one port (`LAN_PORT`,
  7300), in plain HTTP, read only. It passes the player, what the player reads, and the stream's mounts;
  the studio and its sign-in, setup, call-in, the chat and the live room stay on loopback, and
  everything else answers 404 (405 for a write). It derives the player's audio source (`STREAM_URL`)
  from that address and leaves `PUBLIC_ORIGIN` alone. It never runs `sudo`: it prints the firewalld and
  ufw commands for the one port, and says that a browser gives a microphone only over HTTPS, so nobody can
  speak through it (that takes `--public`). `--lan off` goes back to loopback; `--lan` and `--public`
  do not go together. New how-to: *Listen on a phone or another computer*.
- **The installer checks Podman before it pulls.** With Podman, `weavesignal.sh` looks at the compose
  provider and the API socket first. A missing `podman.socket` is turned on as your user's own service
  (no `sudo`) or, when that fails, the command is printed; no compose provider prints the fix for each
  system, Bazzite's `brew install docker-compose` first. Before, the install pulled 2.5 GB and then
  ended with Compose's own error.
- **The player leaves the chat out where there is none.** On a Compose station the player is served by
  the control plane, which has no chat routes (the chat is reached through the public route), so its
  chat panel said for ever that the chat was not available. A 404 on the chat's first request, with its
  socket never opened, now leaves the panel out.
- **The desk's Playout panel says *a cart is playing* while a cart sounds.** With nobody on air the
  default loop is cut for the cart's whole length, but the panel kept saying *Default loop*. While a
  cart that listeners hear sounds (not a cue in the headphones, not one that has ended, not under
  automation), its chip reads ON AIR (listeners can hear this) with *a cart is playing* beside it
  instead.
- **The delay estimate counts a player's 3 s.** A cart pressed on a Compose station was in the stream
  23 to 24 s later while the desk said about 21 s. `studio.player_allowance_ms` now defaults to 3000
  (it was 500), so the desk says about 24 s (23.5 s) by default. It also moves what the now-playing line
  and the chat's *sync to my stream* wait for, by the same 2.5 s. Stations that set the allowance keep
  their figure; so do those that set only `listener_delay_ms` to another value than 13000, but
  13000 itself is read as the default and follows.

- **Open the player from the studio app.** The app makes no sound; the player is a web page. The
  Desk's Listeners panel and a new **Settings → The player** panel have **Open the player** (the
  system's browser) and **Copy link**, and the panel says *Sound plays in your browser, not in this
  app.* The address is the station's public address, or, where the station has none, the address the
  window already uses, and Settings says which. On the Desk the two buttons are one row, with no rule
  above them, and the sentence is drawn only until this computer has opened or copied the player once
  (kept for each station; it stays in the button's tooltip and in Settings), so the Picture panel keeps
  its height and the Playout toast its explanation at 1,440 by 900. A good answer clears after six seconds.
- **The station key is told how to speak.** Where **Join with my microphone…** would be, a window on
  the station key says *The station key has no microphone. To speak, add yourself in Staff, then sign
  in as yourself.*, with **Open Staff**; on an empty Desk a line suggests the player, then a pad on the
  Carts tab, for a first minute. Once someone is in the room the note stops taking a tile's seat: where
  the desk has a Not on air row it is one quiet line in that row's head, as the DJ's own link is; at
  Solo, which has no such row, it keeps a seat.
- **Small rough edges.** The first staff account's role starts on Admin (the page said so; it started
  on Producer); the sign-in's address error goes as soon as the address is fixed; the setup page no
  longer says the settings file named a station that was just named on the page.
- **New sounds are available.** An admin or a producer is told once, in a band on the Desk and Carts
  tabs, that the default pack has sounds the station lacks, with **Default pack…** and **Not now**
  (kept on this computer for each station until the pack changes).

## 1.3.0 (2026-11-23)

- **A rehearsal studio.** A second desk, the same program in a mode that has no way to the air
  (`[desk] mode = "rehearsal"`), mixes a room of its own, `<room>-rehearsal`, for one show at a time.
  A show's presenter, a producer or an admin opens it for the show (also from a preparing
  window), invites guests to it with rehearsal invitations, and rehearses with the desk's own
  keys and the show's carts: the rehearsed show's banks and the station's, never another show's.
  Nothing said or played there reaches listeners, the recordings, the per-play log, webhooks,
  now-playing or the chat. In it a person is *in the mix* or *not in the mix*, never on air, and
  its lamp says REHEARSAL, never ON AIR or OPEN. The rehearsal desk is a separate process, so a
  fault there cannot take the live desk down; it takes only nine requests on its control socket,
  refuses to start with video or hosts' own studios on, and has no TCP listener. It ends by itself
  after 30 minutes with nobody in it, takes six people (`rehearsal.max_people`), and is the first
  process the system stops under memory pressure.
- **Move to the live studio.** One press carries the people on the links they already have: each
  page is given a live pass, leaves the rehearsal room keeping its microphone and joins the live
  room standing by. Who was in the mix and who was muted becomes the show's *opening state*, applied
  once when the show's host is put on air at the live desk, by the schedule's bring-on, the
  handover's press, taking the air back from automation or their own On key: the muted first, then
  the others, with the station's fade. The move is refused when nobody is in the rehearsal or the
  show has no airing within twelve hours; the handover window says *… rehearsing* beside a show
  that is rehearsing. Nobody is moved automatically.
- **Behaviour change: every guest now arrives standing by at the live desk.** Until 1.2 a guest,
  and a presenter who came by an invitation, went on air the moment their link joined, which could
  put their first test words into the show on air. From 1.3.0 every guest and everyone who joins
  by an invitation, a presenter's own link included, joins off air, under *Not on air*, until a
  press puts them on: their slot's key, the handover, taking the air back from automation (which
  puts the show's presenter on with it) or the schedule's bring-on. A desk that starts again puts
  back on air the people it had on. The documentation's pages that said otherwise are corrected.
- **Studios as columns in the Schedule tab, with optional bookings.** The schedule's week gives
  `studios` (Studio, and Rehearsal when the station has a rehearsal studio), each episode's
  `studio` and where its host comes from (`from`: `room` or `own`), and `rehearsals`, the bookings
  and sessions in the range. The studio is first come; a booking holds it for a show from its start
  to its end, bookings never share time (409, naming the one in the way), and while one holds the
  studio Open for another show is refused. Whoever may change a show's step may book for it. The
  calendar file never lists a rehearsal.
- **A setting and two keys.** `REHEARSAL` (`true` or `false`, off by default) on Compose, the
  Quadlets and Cloudron adds the rehearsal desk and opens no port; `[rehearsal]` in the control
  plane's settings (`enabled`, `socket`, `desk_identity`, `room_suffix`, `max_people`,
  `idle_end_s`); `[desk] mode` in the desk's. Migration 0070 makes `rehearsal_session` and
  `rehearsal_booking`.
- **Documentation.** *Rehearse before your show*, *What moves to the live studio*, the reference
  *The rehearsal studio* and *The rehearsal studio's data*, the API reference's *rehearsal* routes,
  the glossary, and the Roles and Who hears whom pages' standing-by rule.

## 1.2.1 (2026-11-22)

- **The Screener's columns no longer cut the Room off.** Its first two columns were fixed widths
  and the Room took what was left, with no floor; under 1,360 px of studio width (the window's
  width divided by the text size, so a 1,440 px window at 120 %) the columns stacked into a
  layout that crushed the panels to strips and cut the Room and the status bar's *Talk to*
  button off. Every column now has a floor and the Room is given its own first: a larger text
  size narrows the callers' and the moderation columns before it takes anything from the Room,
  the queue scrolls before the caller's card loses its actions, and the status bar drops detail
  and shortens the show's name before it would cut *Talk to*. The columns stack, and the tab
  scrolls, only under about 1,140 px (a 1,440 px window at 150 % text), and that layout now
  keeps each panel's height. The wide layout's key hints under the queue wrap where they were
  cut. `just test-screener-layout` measures every panel from 1,440 by 900 to 3,840 by 2,160 at
  100, 120 and 150 % text in WebKitGTK, the app's own engine, and in Chromium.
- **The screener no longer promises a phone caller their place back.** A phone call that ended
  was shown as *place held* with "Comes back here, not at the back", but nothing matches a new
  call to the old one. The row now says *call ended* and that a new call joins at the back, the
  notice says the same, and its button is *Clear the row*. A caller from the player page, whose
  place is kept for 5 minutes, reads as before. Words only: nothing is re-matched.
- **Settings › Phone line says beside the consent switch why it cannot be pressed.** With the
  line off, or on a station whose version sets it at install, *Play the consent words* was a
  fixed switch with a hint underneath and read as broken. The reason is now in words on the
  switch's own row (*Turn the phone line on to change this*), and the line under it says how.
  The station still refuses the change while the line is off.
- **Bridge is explained in plain words.** Settings › Bridge opens with what it is: a host's own
  broadcasting software (BUTT, Mixxx, OBS, Voicemeeter) on their own computer sends to the studio
  app, which carries it to the station over the ordinary web port, 443, so nothing is opened on a
  router or at the station; off until started; it needs the station's public address and the
  show key. *Send through the bridge* has a heading of its own, *What the bridge is*, and the
  glossary and the guides' word list have the entry.
- **The desk names both hosts when one never arrives.** When a show's host never comes and the
  handover window has moved on to the next show, the rows under the desk's post line say both, the
  late one first (*Late*, their name, how far they have got, their show and since when), then
  *Next*. 1.2.0 did this only for a host with a show key; a presenter who never came to the room
  has no source for the post to name, and the next host was shown alone. The station now says who
  is late itself: `post.window.late` in the studio's view and in `GET /api/v1/sources` (the show,
  since when, the host by name, `room` or `push`, and `not_connected`, `connecting` or `ready`),
  `null` when nobody is. Nobody is called late once one of the show's hosts has been on air since
  it started, nor, for a show from the room, while someone presents from the room. It changes
  nothing that goes on air.
- **An update never moves a station's video to a graphics card, and Settings says when one is
  there** (ADR-0292). In 1.2.0 `weavesignal.sh` looked for an NVIDIA card on every station whose
  settings file had no `GPU` line, an updated one included, and wrote `GPU=nvidia` where it found
  one. Now only a new install looks. A station installed before (its settings file already holds
  its secrets) gets `GPU=none`, and the script says once that the card is there and how to use
  it. On every run it writes what it found as `GPU_FOUND` (`nvidia` or `none`; not a setting to
  change), the control plane is told (`[setup] gpu_found`, `gpu`, `video`) and reports it as
  `install.gpu` in `GET /api/v1/setup` (`found`, `in_use`, `video`), and the studio app's
  Settings has a panel, *Graphics card*, for an admin: that the server has an NVIDIA card and
  the station is not using it, with the two steps that put it to use (`GPU=nvidia`, then the
  script again), or that the desk has been given it. It says a card is there, not that it has
  the AV1 encoder NVENC needs for the station's video (the RTX 40 series or later; with an older
  card the desk stays on the CPU). The panel changes nothing by itself: a card is handed to the
  desk where the station is installed. `GPU=nvidia` and
  `GPU=auto` written by a person work as before, and new installs keep `auto`. A station that
  1.2.0 already moved to the card stays on it (`GPU=none` puts it back). Cloudron has no card
  and shows no panel. `compose-check`, `quadlet-check` and `wizard-check` cover an updated
  station.
- **The install wizard's consent words field shows an example.** The field itself (the station's
  own words in place of the shipped two sentences, written as `CONSENT_TEXT` for each install
  route) has been in the wizard since 1.2.0. Under its four fill-ins it now gives a sentence that
  names the show's presenter with `{presenter}`, which every route takes as it is, and says that
  the words a station records for its phone line are made from the same words.


- **Add and change carts from the cart wall.** An empty slot now says *Add a cart*: its pad, a
  sound dropped on it, or (only while nothing is on air, or in a preparing window) its key on the
  Carts tab opens a dialog to choose the sound (WAV, FLAC,
  MP3, Ogg or M4A, within the station's limits, which the dialog prints), name it and say how it
  plays. A cart that is not sounding has an Edit button on its pad: its name, second line, mode,
  ramp, credit and key are changed without sending the sound again, its sound can be replaced,
  and Remove asks first. *Edit bank…* and *Make bank…* beside the tabs make a bank or change its
  name and colour, the station's or the show's own, which until now only the API could. A
  preparing window fires nothing and still adds and edits. The file is checked before it is sent,
  a refusal is the station's own sentence, and Stop ends the wait for a file on its way. The
  wall has a notice of its own in the bank strip: a note said on the Carts tab was not shown
  there before. New: `PATCH /api/v1/carts/banks/{bank}/slots/{slot}` and the same under
  `/api/v1/shows/{show}/` (a cart changed or moved to an empty slot, keeping its id and sound; an
  API token needs `carts:write` for the station's), and `max_upload_mb` and `max_seconds` in
  `GET /api/v1/carts`. The desktop app reads a dropped sound itself. The how-to is *Add your own
  cart*. No migration.
- **Load the default pack again.** A station loads the sounds WeaveSignal ships only at its first
  start, so one that already had banks never got a later release's. *Default pack…* on the cart
  wall loads one of the pack's banks, or all of them, into a station bank you choose. An empty
  bank is loaded directly. In a bank that holds carts the dialog first says what will happen,
  and then only default sounds nobody changed are replaced (and those the pack no longer has a
  sound for removed): a cart you added, renamed, moved or changed in any way stays, and the
  pack's sound for its key is left out. New: `GET` and `POST /api/v1/carts/pack` (an API token
  needs `carts:read` and `carts:write`).

### Known issues in 1.2.0

<!-- From the real-kit tries of 2026-11-21 (branch p121-realkit); each is fixed in 1.2.1. -->
- **The phone line never answers a call.** The station did not make its SIP trunk and dispatch
  rule in LiveKit, so LiveKit's SIP service refused every call (`404 Does not match Trunks or
  Dispatch Rules`). 1.2.1 makes both at start, checks them every 30 seconds (Valkey keeps nothing
  on disk), deletes them when the line is turned off, and shows where they stand (`trunk` in
  `GET /api/v1/phone`, and Settings › Phone line).
- **`weavesignal.sh` removes `KIT_VBAN` and a hand-set `PUBLIC_ORIGIN`** from the settings file on
  every run, so the documented way to turn VBAN on does nothing, and a station without `--public`
  cannot be given an address to print. 1.2.1 keeps both.
- **A station without a public address cannot make a show** (New show answers 503 *cards are
  off*), which is every station installed with `weavesignal.sh` and no `--public`. 1.2.1 makes and
  saves shows, series and episodes without cards, still checking that their names fit, and draws
  the cards once the station has an address.
- **Opus inside MPEG-TS over SRT stands by in silence for over five minutes** before it is
  refused, from OBS with its encoder left on Opus or from FFmpeg. 1.2.1 refuses it as soon as the
  stream starts, names it, and says to send AAC; over the bridge the app shows the words and tries
  again ever more slowly.
- **The bridge panel says *Standing by* while the source is on air.** 1.2.1 says *On air* when the
  app is signed in to the station as staff, and *Connected to the desk* when it cannot tell.
- **The phone line's SIP port listens on every address while `weavesignal.sh` says every listener
  is on loopback.** It must face the provider; 1.2.1 says so in the summary, and
  `PHONE_SIP_LISTEN` narrows it to one of the machine's addresses.
- **`tests/gpu/measure.sh` refuses to run on a desktop** unless given `--force` (the compositor
  and the browser count as the card's users), and its help did not say so. 1.2.1's help, refusal
  and docs do.
- **The phone acceptance run's words check passed on a ringback.** 1.2.1 needs the call answered
  and compares what the caller heard with the words' recording.
- **OBS over WHIP on the station's own machine fails after about 37 seconds** when the station
  was installed without `--public`: its one candidate is `127.0.0.1`, and the connection checks
  never complete (most likely in OBS's WebRTC library; not proved). Only that loopback address
  is affected, not a real station; 1.2.1's *Send from OBS over WHIP* says so and how to try it on
  one machine. No code change.
- **An SRT pull heard nothing.** srt-tokio 0.4.4 announced its largest payload, 1316 bytes, in
  the handshake's MSS field. A libsrt listener (Liquidsoap, FFmpeg, OBS, GStreamer) then kept
  1272 bytes a message and refused every 1316-byte live message, so the pull stood by in silence.
  1.2.1 announces SRT's own MSS, 1500 bytes. `just test-pull` passed on 2026-11-21: Icecast and
  SRT stand by, go on air at the post, come back after a drop, and are heard at the desk. Compose
  and the Quadlets keep `PULL_ALLOW_PRIVATE` across a second run of `weavesignal.sh`, and the
  Compose ingest image falls back to 1.2.0 with the other services.
- **An SRT or Icecast pull could freeze for good under a burst of sound.** The ingest process
  wrote the decoding worker's input from the same loop that read its output; when a burst
  (an Icecast mount's first seconds) filled the worker's pipe while the worker was blocked
  writing its own, both waited on each other and the pull stopped delivering sound, with no
  error. A task of its own now owns the worker's input behind a bounded queue (1,024 chunks,
  about 16 MiB). Found by `just test-pull` on 2026-11-21, which failed every time on one host
  whose pipes were 8 KiB; the 1.2.0 image failed it too, so the fault was there in 1.2.0.
  Small pipes are the one trigger seen; there is no test that provokes it on purpose, and
  `just test-pull` is the gate.
<!-- end p121-realkit -->

## 1.2.0 (2026-11-20)

- **A show can pull a stream** (issue #20): a partner station's Icecast mount or any HTTP or HTTPS
  audio, an HLS playlist, or an SRT listener. Made with the API as a show key with `hint: pull`
  and the address; the station opens it from before the show's time, and it stands by, goes on
  air at the post and comes back after a drop as a host's own studio does. Addresses inside the
  station's own network are refused unless `WEAVESIGNAL_PULL_ALLOW_PRIVATE` is set, checked again
  at every connection, redirect and segment. HTTPS uses rustls with Mozilla's root certificates.
  The how-to is *Pull a partner's stream into a show*. Migration 0042.
- **The rota and the handover window** (issue #21). `GET /api/v1/rota` lists every show of the
  coming twelve hours with who is down for it, whether from the room or their own studio, and
  whether they are ready. A new rule for sources, `window_s` (300 s by default, 0 off, at most
  1,800), opens a window before each show's start: `post.window` in the studio's view and in
  `GET /api/v1/sources` names the next host and says `announced`, `cueing`, `ready`, `overrun` or
  `held`, and the incoming host gets one heads-up an airing (a desk notice,
  `handover.heads_up`, and a line on their monitor link), written in the sources' log first so a
  restart does not repeat it. The window changes nothing that goes on air. A `PUT` of the rules
  without `window_s` keeps the stored one. Migration 0043. In the studio app the window has rows
  under the post line of the desk's clock (who is next, from where, READY, CONNECTING or NOT HERE
  YET), the heads-up is a quiet notice, the rota is the Schedule tab's fourth view (`R`, or Rota
  beside Coming up), and the window's length is in Settings › Own studios › The rules; the monitor
  page shows the heads-up above the lamp.
- **A host can send from OBS over WHIP**, sound only, with their show key: OBS's *Server* is
  `https://<public domain>/whip/<key id>` and its *Bearer Token* the key's secret. The station
  answers it itself, ICE-lite on one UDP port (`SOURCE_WHIP_PORT`, 9712, **off by default** on
  Cloudron, Compose and the Quadlets), with no STUN or TURN, and the source stands by, tests, goes
  on air and is covered when its link drops exactly as an Icecast or SRT one. The picture OBS
  sends with its sound is taken and thrown away, so OBS needs no change, and it does not count
  against the source's 2 Mbit/s. A key can be made for WHIP, and its details give the WHIP
  address and token. Needs the public domain and the
  station's public IPv4 address. A real OBS has not been tried yet. New internal port
  `INGEST_WHIP_PORT` (7319, loopback). Migration 0044.
- **The bridge, and the presenter kit's station half** (issue #22). A host sends from their own
  software to the studio app on their own computer, and the app carries it to the station over one
  WebSocket on the public address's 443 (Settings › Bridge): no source port on the station, the
  show key in the keychain, the way `bridge` at the desk, Ogg and FLAC heads sent again on every
  reconnect. On Compose and the Quadlets (never Cloudron), with `KIT_VBAN=true`, a studio PC's VBAN
  stands by as a show key's source and the desk sends VBAN out (the programme after or before the
  delay, or a monitor mix) to one address each; presets set the routing (Settings › Presenter kit).
  Every source is now resampled once at the desk at a ratio that follows its clock, instead of
  skipping each time it drifts past the cushion. Migration 0045 adds the two ways and the kit's
  settings.
- **Listeners can ring the studio from an ordinary phone**, on Compose and the
  Quadlets (not yet Cloudron), off until a SIP trunk is set: `PHONE=true` adds `phone.yaml`, with
  LiveKit's SIP service (v1.25.0) and a Valkey that LiveKit shares while the line is on. A caller
  hears a few words (the station's own recording, or a short one that ships in two synthetic voices,
  `PHONE_DEFAULT_VOICE` `alba`, a Scottish woman's and the default, or `edinburgh`, a man's; CC BY
  4.0, made with Piper, which is not shipped), presses any key, and waits in `screener.queue` like a caller from the player page; the desk answers a call
  only when the gate says so and holds the caller's voice out of every mix until then. With the
  words off (`PHONE_CONSENT_WORDS=false`) callers press no key and their record says *not asked*.
  The station keeps a ban key and the last four digits, never the number; a withheld number is
  taken but cannot be banned by number. Bans, a takedown by a typed number, and the station's own
  recording of the words are new routes under `/api/v1/phone`. New ports, checked by
  `weavesignal.sh` and `check-ports` while the line is on: SIP 5060 (UDP and TCP), RTP 7340–7355
  for 8 lines (UDP), Valkey 7321 (loopback). The SIP service logs errors only, to one file of at
  most 512 KB. The how-to is *Take phone calls*, and *Decide whose contact to give callers* walks
  a station through whether it needs the words and a named person. Migration 0046. Not yet tried
  through a provider's trunk. An admin can turn the words off and choose the voice in the studio
  (Settings › Phone line, with Play to hear each voice first): `PUT /api/v1/phone/consent` and
  `GET /api/v1/phone/consent/default/{alba,edinburgh}.opus`; what is chosen there is kept in the
  database and wins over the settings file. Migration 0047.
- **A GPU for the desk on Compose and the Quadlets** (issue #8): with video on, the
  desk can encode on an NVIDIA card with NVENC's AV1 (and RTMP out's H.264), handed to its container
  by the card's CDI name. `GPU=nvidia` adds `gpu.yaml` on Compose and the desk unit's `AddDevice=`
  on the Quadlets; with no `GPU` line, or `GPU=auto`, `weavesignal.sh` looks for an NVIDIA CDI spec
  in `/etc/cdi` and `/var/run/cdi` and writes `GPU=nvidia` or `GPU=none`, and `GPU=nvidia` with
  no spec stops it with the `nvidia-ctk cdi generate` command. New settings: `VIDEO_ENCODER`
  (`auto`, `nvenc`, `svt`; the desk's `[video] encoder`, which had no setting on any install
  route), `GPU`, `GPU_DEVICE` (`nvidia.com/gpu=all`) and `NVENC_SESSIONS` (12); the install wizard
  asks *A graphics card for video*. SVT-AV1 on the CPU stays the fallback for any rung NVENC cannot
  take. Cloudron gives an app no GPU: its `VIDEO_ENCODER` is added as `svt`. Not yet measured on a
  card with this release's image; `tests/gpu/measure.sh` does that, stopping at the first Xid in
  the kernel log. A host's own picture is still not used: passing it through without encoding it
  again is designed in *Video in the desk*, not built.
- **A station contacts no outside STUN server unless its operator names one** (ADR-0290), on
  Cloudron, Compose and the Quadlets. Up to 1.1.1 the desk asked Google's server for every
  connection (GStreamer's default), LiveKit asked Twilio's and Google's for its public address when
  `NODE_IP` was empty, and the join pages were handed LiveKit's own default servers. Now the desk
  sets none; LiveKit always starts with an address of its own (`NODE_IP`, else the A record of the
  station's domain, read at start on Cloudron and when `weavesignal.sh` runs on Compose and the
  Quadlets) and `use_external_ip` off; and the pages drop every STUN server that is not in the new
  `STUN_SERVERS` setting (empty by default; up to four `host:port`; LiveKit, the desk and the pages
  read it). A name with no A record stops `weavesignal.sh`. On Cloudron the app starts anyway with
  a warning, on the last address the name gave, or with the room unreachable from outside if it
  has none. Set `NODE_IP` for a name behind a proxy. On Compose and the Quadlets run
  `weavesignal.sh` again to update. The packages reference lists STUN servers run by free-software
  projects, which a station may choose to name.
- **The consent words are a setting on every install route** (issue #26): `CONSENT_TEXT`, in
  `weavesignal.env` on Cloudron and in the settings file `weavesignal.sh` writes for Compose and
  the Quadlets. Empty, the default, keeps the shipped words exactly, so no caller is asked again;
  set, the station's own words may use `{station}`, `{kept}`, `{contact}` and the new
  `{presenter}` (the show on air's presenter, else the station's name). On Cloudron write them in
  double quotes; on Compose and the Quadlets in single quotes with each apostrophe as `\'`, and
  without a backslash, a dollar sign or a per cent sign, which `weavesignal.sh` refuses. There the
  words reach the control plane as `WEAVESIGNAL_CONSENT_TEXT`, which takes the place of
  `join.consent_text` when it is not blank. The Quadlets' generator now refuses any setting with a
  backslash or a per cent sign rather than write a unit that Quadlet would drop or systemd would
  change.
- **The desk's congestion control is a setting**, `CONGESTION_CONTROL`, on every install route:
  `gcc` (the default, as since 1.0.1), `homegrown` or `disabled`, for the desk's WebRTC senders (each
  return and the programme picture). Measured three ways with `just test-cc`; the default stays.
- **A show can come from a stream the station pulls in the studio app**: the show editor's
  *Comes from* has *A stream the station pulls*, which reads the address as it is typed and makes
  the show's key; WHIP's details say it is sound only.
- **The phone line, the presenter kit and the bridge in the studio app.** The screener shows a phone
  caller as *Phone ···0123* or *Withheld number*, with *Ban this number…*; Settings › Phone line
  holds the line's state, the consent words' switch and the voice. Settings › Presenter kit is a
  form (one clock, presets as buttons, VBAN in and out rows) instead of JSON, and Settings › Bridge
  shows what to type into your software.
- **A compact Picture and Callers at 1,440 by 900**: the programme picture's line and the cameras
  are in sight under the switch without scrolling, and three callers and **Take** fit where two did.
- **The install wizard asks two more questions**: an outside STUN server (*None* first) and the
  station's own consent words, written for each route as its install script reads them.
- **The join pages on a phone**: the call panel no longer lays out three times too wide at 390 px,
  which had put *Reconnect through the relay* off the screen. `just test-join-layout` keeps it.
- **The listener count's error says what it means** (issue #17): `audience.error` in the studio's
  view names the two real reasons it has no count; the desk reference says where the count comes
  from on each install route.
- **The desk keeps its controls in view at 1,440 by 900.** End show no longer runs over Dump, the
  stage's tiles on air keep their notes and buttons while Not on air scrolls, and when the desk
  folds to one column a notice has its own row above the status bar. Playout's tile no longer
  repeats how to restart it: the Playout panel, the status bar and the notice each offer that.
- **VBAN's lost packets reach the clock readout.** `GET /api/v1/kit/clock` gave every VBAN source
  `lost: 0`, because the desk, which made the readout, never sees VBAN's packets. The ingest now
  counts each bound stream's packets lost on the way (filled with silence; one dropped late stays
  in `vban_dropped.late`) and reports the count beside the connection every second
  (`lost`, VBAN only), and the readout joins it to the source by its show key.
- **The studio app asks before its window closes while the bridge runs**, since closing stops
  the bridge and the host's source leaves the desk: *Keep the window open* (in focus, and Esc) or
  *Stop the bridge and close*. A second close while the question shows goes through, so a page
  that cannot answer never holds the window. Panel `studio.close-ask`.
- **A phone caller joins the screener's queue only once through the gate** (17f). The desk lists
  a phone caller from the moment it answers, while the words play and their voice is held out,
  and the queue took them in then, before any key; now it waits for the desk to say they are
  admitted. LiveKit's `Phone 4471` no longer becomes the caller's name at the second read of
  the desk. **Drop** on a phone caller in the queue or on air turns them off air and out of the
  cue, ends the call at the desk and frees their line (tested end to end against the fake desk).
- **The STUN servers from the studio, on Cloudron** (ADR-0290, the STUN chooser's Settings half).
  `GET /api/v1/setup` gains `stun`: the servers this start uses (`in_use`; LiveKit, the desk and
  the join pages read one setting), whether this install lets Settings name them, what was
  asked and whether it waits for a restart. `PUT /api/v1/setup/stun` (an admin's) takes a list
  of `host:port`, checked by the same rule as `STUN_SERVERS` (an empty list is none); on
  Cloudron it is written to `setup.env` beside the stream password's answer and `start.sh`
  applies it to all three parts at the next restart, ignoring a line it would not take. On
  Compose and the Quadlets it answers 409 and the settings file decides. No migration.
- **The presenter can talk to a caller from the Screener tab** (issue #25). With no screener in
  the room, `T` there is the presenter's talk to the selected caller, and while it is held the
  desk now carries the caller's answer back to the talker's ear alone (the matrix's new rule: a
  talker hears whoever they talk to, unless that person is talking privately to someone else),
  so the caller need not be cued, stays off the programme and is heard by nobody else. Holding
  it takes the presenter off the programme, as every Talk key does.

## 1.1.1 (2026-11-19)

- **A notice no longer hides the chat.** On the desk a toast stands first in the right column's
  slot and Chat keeps what is left under it, down to its header and two lines. The column gives
  the slot a floor of 7.5 rem: the panel above it (Picture or Callers) gives way and scrolls inside
  itself, with **Take** and the picture's switch kept in sight, so a toast is always drawn. In 1.1.0
  a window of 1,440 by 900 with video on left the slot no height at all. A toast with keys holds
  its message to two lines, then one, in a short slot, so its answer is never cut.
- **Name plates follow what can be seen.** With plates pinned (`?audit=1`), a panel that is not
  drawn has no plate, and one scrolled or squeezed out of sight has none and is listed as not in
  view. Plates had stayed where a closed menu, dialog or hidden panel last was, over the controls
  beneath it.
- **The desk names the parts of the listener delay.** The clock's line says, for example, *8.0 s
  profanity delay, 0.5 s buffer, 12 s held by the stream, about 0.5 s in listeners' players
  (estimated)*. Only the players' part is an estimate. `listener_delay` in the view and API gains
  `mount_hold_ms` and `player_ms`, `null` for a station on an older single figure other than 13 s.
- **A setting for the player allowance** (ADR-0289): `studio.player_allowance_ms`, or
  `STUDIO_PLAYER_ALLOWANCE_MS`, default 500. The stream's 12 s hold is fixed. An existing
  `studio.listener_delay_ms` or `STUDIO_LISTENER_DELAY_MS` keeps working as before; if both are set
  the allowance wins and the control plane logs a warning.
- **Compose with Podman where the session runs above an OOM score of 0.** On such a host (seen with
  Podman 6.1.3, crun 1.31 and systemd 262) `podman exec` failed in every container Compose had made
  (*crun: write to /proc/self/oom_score_adj: Permission denied*), so PostgreSQL's health check never
  passed and the station did not start. Each service now takes `WEAVESIGNAL_OOM_SCORE_ADJ`, which
  `weavesignal.sh` sets from the session on Podman; it is never lowered, and Docker is unchanged.
- **Docs.** What RTMP out has really been tried against (Owncast, YouTube and X, from a Cloudron
  station). The desk has used congestion control since 1.0.1, which adapts the programme picture
  but cannot help a guest on a poor link. Going back below 1.0.5 asks you to sign in again.
- **Tests.** The unattended run records each container's anonymous memory and file cache from
  outside the stack (`memstat.jsonl`), and `just test-cc` measures the desk's sending under loss,
  jitter and limited bandwidth, with congestion control on and off.

## 1.1.0 (2026-11-18)

- **The studio's chat connects on a Cloudron station.** The studio's chat socket now opens on the
  station's public address when it has one (learned from the schedule's reply, `public_url`), since
  a socket cannot send the bearer that Cloudron's login in front of the app's own domain wants and
  that domain answered the upgrade with a redirect to `/login`. The requests stay on the app's own
  domain. An address that never opens is given up for the station's own on the next try; `?chat=`
  and a station with no public address are unchanged. `deploy/cloudron/test-local.sh` checks that
  the public domain answers the upgrade with 101.
- **Per-address limits on Cloudron count each person again.** nginx passes none of the server's
  proxy headers to a location that sets its own, so the chat's and the control plane's locations
  sent no `X-Forwarded-For`, and every chatter and caller counted as 127.0.0.1: the chat's 50
  sockets an address and call-in's per-address limit applied to the whole station. Each such
  location now restates the client's address and the host, and `test-local.sh` checks that none
  drops it.
- **Docs and the not-set-up page.** *End the show* says when to use Hand to automation and when
  End show, with an example of each. The not-set-up page and *Set up the station* say where to find
  the station key on Cloudron, on Linux with Compose or Quadlets, and on any other install.
- **The studio app's version in the top bar, and what automation is, said in place** (the
  operator's click-through of 1.1.0): the top bar says the studio app's version in its spare
  room, between the tabs and who is signed in (*WeaveSignal 1.1.0*, or *v1.1.0* in less room; it
  never moves a control or adds a row, and gives way first), and the station's beside it when
  the two differ by their numbers (*v1.1.0 · station 1.0.5*), with both in full in its tooltip.
  **Hand to automation** keeps its name and gains the studio's own tooltip, on hover and on the
  keyboard's focus: what the press does, then what automation is and plays (the log: the music
  planned for the hour, with carts such as idents, stingers or adverts; with nothing in the log,
  the station's fallback files or the loop WeaveSignal ships). The AUTO lamp's tooltip adds the
  same sentence to its own, and the air dialog says it wherever the press gives automation the
  air (End show, Hand to automation). The lamp's tooltip opens under the button, not on it, and
  a tooltip whose word or button is also a panel's title begins beyond the panel's name plate
  instead of under it.
- **Issue 9's keys** (ADR-0289): `⌃R` pressed twice restarts playout, like
  `Del Del` dumps: the first press says what the second does, the second asks the station, which
  tells playout to shut down so its supervisor (Compose, the Quadlets, the Cloudron app's
  supervisord) starts it again. New route `POST /api/v1/playout/restart` (any member of staff,
  refused to a window that is preparing a show, never an API token) and a `playout.restart` command
  on playout's socket. `⌃4` opens the Screener tab with the focus in its Room lane (the studio has no
  Chat tab, and the greyed one is gone from the tab strip). `⌃⇧R` (the listener process, which drops
  every listener; there is no Settings button or route for it yet, so a restart of it is the server's)
  and `⌃⇧B` (a backup stream, with no design) are no longer keys.
- **The desk after the look's review**: while a host in their own studio
  has the air, the stage no longer headlines *You are not in the room yet* over their tile; the
  offer is one quiet line at the head of Not on air, beside Invite someone… (at Solo, in the
  guest's seat), which says what joining is for and that it puts you on air. Each panel states
  the listener delay once: the clock says *about 23 s behind* with its parts on the one line
  under it, in plain words (*8.0 s profanity delay, 0.5 s buffer, about 14.5 s in listeners'
  players (estimated)*; no *read* or *set*, and no tooltip that repeats them), and the delay
  panel says what it holds (*full · 8.0 s held*), not where listeners are. **End show** is drawn
  as Hand to automation is, an outlined button at 13 px with its key cap.
- **The desk: a count's last seconds, Leave, Hand to automation beside End show, the join words and
  the listener figures** (14a, issue 17): every count on the desk
  (the clock's, the tile's late count, the next show's card, the toasts, a lost link's place) turns
  amber in its last 30 s and red in its last 10, with the count's mark (a clock glyph, directly
  before the figure; never FAULT's triangle), a heavier figure and the words beside the colour; on the presenter's own tile the button is **Leave** (End pass for yourself); **Hand to
  automation** is a button as wide as the lamp and as tall as End show's, with its words on hover
  (it was 12 px); **Join with my
  microphone…** says the browser tab carries the voice and must stay open; the Listeners panel and
  the clock read `audience` and `listener_delay` as the server left them (an estimate with its
  parts while it is one, the plain figure once it is measured; the words are in the entry above).
- **The team's directory is a producer's and an admin's** (ADR-0289):
  `GET /api/v1/staff/directory` answers a producer, an admin or the station key, and refuses a
  presenter or a screener with 403 and the words *Only a producer or an admin can see the team*.
  The show editor does not ask for it from a presenter's or a screener's window: they are offered
  themselves (and no account) as before, and a show tied to someone else's account keeps it with no
  picker for them; a producer is offered themselves, and an admin anyone, as before.
- **A show's presenter picked from the staff accounts, and Comes from in New show**: the show editor's Presenter group gains **Staff account** (`presenter_account`; an admin
  names anyone, anyone else themselves, sent only when changed), read from the new
  `GET /api/v1/staff/directory` (id, name and role of each account that is on; a producer's or an admin's, below);
  New show asks **Comes from** (the room, or the host's own studio) and Done offers **Set up a
  host…**.
- **The show, the rundown, the banned list and content steering as settings on Compose and
  Cloudron** (issue 5): `STUDIO_SHOW`, `STUDIO_LISTENER_DELAY_MS`,
  `STUDIO_RUNDOWN`, `STUDIO_BANNED`, `STEERING_TTL_S`, `STEERING_CHECK_EVERY_S`,
  `STEERING_CHECK_TIMEOUT_MS`, `STEERING_DOWN_AFTER`, `STEERING_CLONE_FROM` and `STEERING_EDGES` in
  `.env` or `weavesignal.env`; the lists are TOML inline tables. Unset, nothing changes; on
  Cloudron `station.toml` still replaces a whole section.
- **The listener count and delay, the server's half** (issue 17): the view's
  `listener_delay` gains `basis` (`estimate` or `measured`), `read_ms` and `set_ms`, and `audience`
  gains `scope` (`origin`: the station's own listener process, every mount; edges and HLS viewers
  are not added). Old fields stay. The count itself has run without the playout layer since 1.0.2;
  a test now puts a stand-in listener process's answer through to the view the desk reads.
- **The presenter's gate keeps the end of a word** (issue 16): the expander in the presenter's and DJ's chain now holds open for 250 ms (`[inputs.<role>.expander] hold_ms`, 0 to 2000) after the voice falls before it closes, so a word's soft last consonant is no longer turned down by up to 14 dB at ordinary speech levels; `hold_ms = 0` is the old gate.
- **The monitor link's counts turn amber, then red, and Start listening is off where nothing can play** (ADR-0280, 14a): every count on the page is amber in its last 30 s and red in its last 10 s, with the words *Last 30 seconds* and *Last 10 seconds* beside the colour; Start listening is dimmed, with its reason beside it, while the page has lost the station, the host's link is lost, or the host is not at the desk yet.
- **The monitor link plays the listeners' stream while the host stands by**
  (ADR-0280, 14a): with nobody on air at the desk, automation holds the air downstream of the desk,
  so a standing-by host's return was silent. The page now plays the station's own listener stream,
  says how far behind it is, and cuts it within one view of the host going on air, of someone else
  going on air at the desk, or of the views stopping. The view gains `monitor_has_programme`.
  The same while the host is OPEN (live to the room, automation holds the air): the card says it
  is the station's output, some seconds behind, with the room's voices not in it, and before
  Start listening is pressed it says *will hear*. No level bar is drawn beside the stream, since
  it would show a silent room.
- **A station not set up yet says so**: on its own address (the app's own
  domain on Cloudron, the one address on Compose) `/` shows a short page, not the player, while
  the station still has a name nobody chose and setup has not been finished: it says where to
  begin (the setup page and the station key, the studio app, connecting it). A new install's name
  is *This station* (it was Kettle FM) on Cloudron and Compose; a station still called Kettle FM
  whose setup was never finished (a 1.0.5 install updating) sees the page too, and any other name
  keeps the player. New open route `GET /api/v1/front`, which the
  Cloudron package's nginx asks; the public pages' domain never changes.
- **Hosts in their own studios, the station's side** (ADR-0280,
  ADR-0284): a show key for each host; their software sends over Icecast (MP3, AAC, Opus, Vorbis,
  FLAC) or SRT (encrypted with the key); outside the show's slot it is a private test, in it the
  source stands by on the desk, levelled, until put on air; see *Set up a host in their own studio*.
- **Hosts in their own studios, the monitor link's page** (ADR-0280): the
  page `monitor/`, opened by a link that carries its secret after the `#`. A host sees their own
  state at the size of the desk's lamp with the station's sentence, counts on the station's clock
  (never the device's), their return with a level bar and a volume control, before you, you and
  after you, the next insert and what the station hears; and may press Go on air now, Not yet,
  Cue, the handover's two presses, End my show (asked once) and Dump (two presses). When views
  stop arriving it says so and shows no state. Light or dark with the device, and a Night switch.
  See *Use your monitor link*. Driven against a stand-in station (`just test-monitor-page`) and
  used by a host on a real station.
- **Hosts in their own studios, the monitor link's controls and live view**
  (ADR-0280): `GET /api/v1/monitor` grows to the design's view (the lamp and its sentence, what
  happens next with its count, the post's grace, hold and late count, before you, you and after you,
  the next insert as far as the log can say, the show's step, the next host, and what the host may
  press with the reason for each they may not), `GET /api/v1/monitor/events` carries it every
  second, and the host's controls act through the desk's own paths: `POST /api/v1/monitor/go`,
  `/not-yet`, `/cue`, `/handover` (two presses: `bring`, then `hand_over`), `/end-show` (End show for
  this host alone) and `/dump`. A key that ends takes its monitor room's two seats out of the room.
- **Hosts in their own studios, the monitor link's sound** (ADR-0280): a host
  with a monitor link hears, through the room's own path, the programme without themselves, the cue
  bus and talk addressed to them, in a room of their own (`<room>-monitor-<key id>`) that only the
  link's two seats may subscribe to. The desk makes the mix only while someone listens. A host's
  monitor secret gives `GET /api/v1/monitor` (their own source's state, way in, format and level, the
  show and the station's clock) and `POST /api/v1/monitor/token` (a 600 s listen-only token; two
  browsers, a third refused), both open on Cloudron's public domain. The page and the controls are to
  come.
- **Hosts in their own studios, the server's leftovers** (ADR-0280): the
  schedule's moves (the post, the late count's end, a grace's end, a return after a lost link, End
  show passing the air) now cross over on the desk in `sources.fade_ms` (2 s) instead of switching,
  the one coming on rising as the one going off falls; a person's press stays instant, and a desk
  from before the fade is told again without it. `POST /api/v1/sources/{key}/off-air` lets a lost
  source's kept place go at once (the desk toast's **Off air**, logged, by whom). The monitor view
  gains `dumped` (DUMPED and the seconds listeners lost, for ten seconds, for the host on air, after
  a Dump from the link or the desk). Deleting a show takes its keys' monitor seats out of the room
  and closes their connections, with no event stream open.
- **Hosts in their own studios, the studio's screens** (ADR-0280): a host's
  source is a tile on the desk (Own studio, STANDBY under Not on air, the station's leveller,
  what their software sends, how long the link has held, **Disconnect**), with a toast when it
  arrives; **Settings › Own studios** sets a host up, shows their details once with **Copy** on
  each field and **Copy everything as text**, lists every key with how it stands, and gives
  **New key…**, **End key…**, **Let back in** and, for an admin, the rules; the show editor's
  **Comes from** and **Your show** offer the same setup. Talk to a host is drawn off until the
  monitor link exists.
- **Hosts in their own studios, after the slot and wrong keys** (ADR-0280): when
  a slot's door closes, a source standing by that is not on air becomes a private test (off the desk,
  connection kept, 15 minutes from then, logged as *test*); one on air is never touched. Five wrong keys
  from one public address in a minute still turn it away for ten minutes, but an address that is
  private, loopback, link-local, unique-local or carrier-grade NAT is only counted and logged. The
  addresses in a key's log are kept 30 days, outside the retention setting, and the retention page says
  so. The Cloudron package gets a first-steps checklist and a plainer post-install note.
- **Hosts in their own studios, the desk at the post** (ADR-0280): the desk
  says what the post's rule is doing. The clock's line names the next show's post, counts the grace
  with **Hold** for an admin or a producer (*Handover held by …*, **Let it run**), or says the DJ on
  air keeps the air while the next host has not connected; the rundown has a row for that show with
  STANDBY, NOT CONNECTED or LINK LOST. A late host is counted on air on their tile with **Not yet**,
  and **Go on air now** is the handover's button and `⇧⏎` at Full; `Esc` on the toast stops the count.
  A source whose link is lost keeps its tile on the stage with how long and until when its place is
  kept, a toast once automation covers, and a note when it is back on air. **End show** says where
  the air goes before the press, to the next host standing by or to automation, and after it.
- **Hosts in their own studios, the desk's remaining items** (ADR-0280): a
  grace running is offered in the desk's toast (*Heather goes on air in 0:42*; **On air** on `⇧⏎`
  brings the next host on now, as the handover does, and **Not now** on `Esc` only puts the offer
  away), and `⇧⏎` picks the next show's source standing by before any DJ waiting. **Off air** on a
  lost link's toast and on the kept tile's own On key lets the place go at once, and says when
  automation took the air with it. At Solo the next show's source is one card in the guest's empty
  seat (`desk.next`), with Cue and when the schedule brings it on. A key's details give the host's
  whole monitor link with **Copy**, and so does *Copy everything as text*; a source's tile says
  *Monitor open* or *Monitor not open*, and **Talk** goes to the monitor link while it is open.
  **Open my monitor** opens a presenter's own link from the window that made their key: the station
  keeps only a scrambled form and cannot give the link again.
- **The Schedule toolbar stays on one line** (issue 28): in a week across two months, or a wider
  system typeface, the legend wrapped onto a second line at 1440 by 900. It now gives way first:
  shorter words (*Automation*, *From the rule*, *Aired*), then its glyphs alone, each with its
  full words as a tooltip and for a screen reader.
- **The step button's name plate lies over no control** (issue 27): with the panel names pinned
  (`?audit=1`) on the Carts tab, the plate of `studio.step` lay over the step button, because the
  row of banks left no room under it. A plate with no room by its title now takes the first clear
  gap along its row, down to one that holds its name alone; a pinned plate with no room even for
  that is left out and listed as `no room`, never drawn over a control. A panel's plate also
  answers only to its own title: pointing at the step button showed the frame's plate too, and
  pinned, the plates of the frame, the stage and the Not on air row lay on top of the plates of
  the panels inside them.
- **Hosts in their own studios, the post's rule** (ADR-0280): the control plane
  works out every second, from the schedule and the source log, who goes on air at a show's post. With
  automation holding the air and the next host's source standing by (steady for `steady_s`), it goes on
  air at the post, to the second; a host who arrives late goes on air after the late count (`Go on air
  now` and `Not yet` are the host's own); with a DJ on air the DJ keeps the air for the grace and then
  the schedule hands over, unless a producer or an admin holds that handover; a source on air whose link
  drops is covered by automation after `silence_s`, its place kept `place_kept_s`, and goes back on air
  once steady again (30 s after three drops in ten minutes); a drop during a grace hands over at once;
  End show with the next host standing by passes the air to them. `/studio` and `GET /sources` carry
  `post`; new routes `POST` and `DELETE /air/post/hold`, `POST /sources/{key}/go` and `/not-yet`;
  migration 0041. The desk fades a source's On over `fade_ms` for these moves; a person's press stays
  instant.
- **The ingest runs wherever the station runs** (ADR-0280, ADR-0284): in the
  server image, as a Compose service and a Quadlet, and under the Cloudron package's supervisor.
  Its two public ports are settings, off until set: `SOURCE_ICECAST_PORT` (TCP, 8005 usual) and
  `SOURCE_SRT_PORT` (UDP, 9710) for `weavesignal.sh` and the install wizard, and two ports of the
  same names in Cloudron's dashboard; the station's rules show them and cannot change them.

## 1.0.5 (2026-11-16)

- **An episode's Move… saves the move at once.** In the 1.0.5 test run nobody could tell how a
  moved show was kept: **Move…** then **Set** only put the new time in the editor's draft, and
  it was saved by **Save episode** at the foot of the column. The button is now **Move**, and
  one press saves it, as a show's Dates do (ADR-0283): the week shows the episode at its new
  time and follows it to another week or day, and the tab's line says where it is, and any
  show it now clashes with, with **Undo**. Only the time is sent, and the length if it was
  changed, so a title or guests typed in the editor stay a draft for **Save episode**. `⏎` in
  a field is **Move**; **Cancel** and `Esc` are as before. A move the station refuses (a
  presenter's onto another show) leaves **Move…** open with what was typed and the reason.
  **Back to the rule** is saved at once too, with **Undo**. An aired episode is not moved, as
  before.
- **Arrows beside every schedule time.** The studio app's own window on Linux draws a time
  field with no arrows, so a time could only be typed. Each time on the Schedule tab now has
  two: in an episode's **Move…**, a date's **Move…** in a show's Dates and in the rule dialog,
  and the rule's **from** and **until** (New show, **Change…**, the presenter's setup). A press
  moves the time to the quarter-hour before or after it (18:07 goes to 18:15, or back to
  18:00); the field is still typed in for an odd minute, and `↑` `↓` in it step as the system
  has them. In a **Move…**, a step past midnight takes the date with it; **from** and **until**
  wrap round the clock. `Tab` passes over the arrows.
- **`Esc` clears the selection on the Schedule tab.** Once a block or a show was open in the
  editor column, the only ways out were another block, **‹ Shows**, or a change of view. `Esc`
  now closes what the column holds and clears the selection, so the list of shows is back; a
  menu or a dialog still takes the press first, an episode's **Move…** is cancelled by it as a
  date's is, and in a text field the first `Esc` leaves the field. It never throws work away: while the episode, series or show has changes that are
  not saved, nothing closes and the tab says so. A press on the grid where no block is does
  the same, though automation fills every gap in time, so that is only the narrow gap beside
  a day's blocks and, in a wide window, the plane beside the Day view's column. **‹ Shows**
  names the key in its tooltip. An `Esc` that closes New show or another dialog on the tab is
  that dialog's alone, and no longer reaches the tab behind it.
- **Studios says that it is not in this build.** The Schedule tab's **Studios** button wrote
  its note where only the Desk and Screener tabs draw one, so nothing showed; it is in the
  tab's own line now.
- **A folded show's tab reads as its show's colour.** The tab's ground was 40 % of the show's
  colour over the surface, which the 1.0.5 test run found too faint: a dark green on
  near-black in Dark, a pale blue in Light. It is now 60 % in Dark and Light and 50 % in
  Night, whose colours are lighter, and the count on a fold stands on the same grounds. The
  chevron and the name on a tab are white in Dark and a warm white in Night (the ink the
  lamps use on a filled colour) and stay dark in Light: 5.9:1, 4.9:1 and 4.7:1 at the least
  over the twelve show colours, worked out from the tokens and checked in the tests.
- **The Day view with nothing selected lists the shows.** A block pressed on one day (the
  hours automation fills, say) still held the editor column after another day was opened, so
  the Day view showed an automation log (*Nothing generated for these hours yet*) beside a day
  with nothing selected in it. The column now shows the selected block only while its day is
  the one open, and lists the shows otherwise, as the week does; the block is selected still
  on its own day and in the week.
- **A changed rule's notice names its show and the save that made it.** The window that saved
  knows the notice for its own exactly, even with two windows of one account or two shows of
  one name, and a rule dialog open on that show says so (*Moira changed when The Folk Club
  airs. Saving puts this rule in its place.*) before a save would replace someone else's
  change. A station older than 1.0.5 is not sent the token, and the sentence is read as before.
- **Several stations in one studio app** (ADR-0285, ADR-0287). The
  station's name in the frame is now the button that lists the stations this computer keeps.
  Each is a separate install with its own address and sign-in; nothing is shared between
  them. **Add a station…** opens the sign-in screen over the studio; pressing a row switches
  to it; **Manage** gives a station a name of your own, signs out of it or removes it.
  A station you already use carries over as the first in the list, and you stay signed in.
  `⌃⇧S` opens the list from any tab (not from a text field); no chord switches by itself.
- **Leaving a station that is on air is asked first.** A switch cuts no audio, but nobody at
  the window can mute, dump or take a call on the station left until they switch back. Held
  talk keys are let go first. A Live window is asked once while a strip is open or a caller is
  in screening; a Preparing window and a quiet desk switch at once.
- **Nothing of one station shows or is sent on another.** A switch closes the event stream
  and the chat's socket, empties every store, tells the app's own side (which stops every
  request still open and refuses any that names the wrong station), and loads the page again.
  Each station's key is its own entry in the keychain, or its own file where there is no
  keyring; removing a station deletes it.
- **A station on another version is said, not refused**: *older than this app* or *newer than
  this app* on its row and in the note on arrival.
- **Fixed: the packaged studio app could not read the station's version.** It asked for
  `/health`, which the app's own side did not let through, and fell back to guessing from the
  week's reply.
- **Fixed: the cart bank the window last showed was never restored** when the app opened: the
  read failed quietly and every window opened on bank 1. It is now kept for each station.
- **Clashing shows fold in the week.** Where shows share time, one block is open and readable
  and the others fold beside it at the day's right edge, in their own colours; press a folded
  block, or `⏎` on it, and it comes forward. Two or more hidden at one time are a count (*+2*).
  Each day's header counts the shows that clash on it. Nothing is drawn through anything else,
  and hover no longer looks like selection. In a very wide window they stand side by side.
- **A Day view**: **Week**, **Day**, **Studios** in the toolbar. One day at the week's scale,
  with a lane for each clashing show and the week's seven days as buttons above it. A day's
  header in the week opens it, and so do **Open the day** and the count. The week never
  changes to it by itself, and the tab opens on **Week** every time.
- **A clash is said where it is.** A block in a clash has a warning triangle before its time,
  and names the other show; a date nobody has drafted says CONFLICT too, which it never did.
  With such a block selected, the editor begins with **Clashes with**: each other show, **Show
  it**, who is on air by the schedule, and **Open the day**. A block dropped onto another
  show's time says so, with **Undo**.
- **A list of shows, and each show's dates.** With nothing selected, the editor column lists the
  station's shows by name, each with its rule in short and its next date; **‹ Shows** at the
  start of every pane's path comes back to it. A show opens at **Dates**: when it airs in a
  sentence, how many are to come, and a row for each date (drafted, not drafted, skipped,
  moved, clashing), with **Draft**, **Skip** or **Put back**, **Move…** and **Back to the
  rule**. Pressing a row shows it in the week. Each change is saved as it is made, with
  **Undo**. What has aired is listed under the rows. **Details** is the show editor as before.
  The list is also reached from **Show** on an episode, **All dates**, **All its dates**,
  **See its dates** when New show is done, and **See them** after **Give it dates…**.
- **The week's blocks have their grounds and colours.** Every block now carries its show's
  colour on its left edge and stands on a solid ground, with automation hatched, as the design
  has had them: a style rule had been overriding both, so the grid's lines showed through
  every block. The selected block has its inner line again.
- Fixed: an episode's **Move…** showed its date and cut its time off: one date-and-time box was
  too narrow for the editor column. It has a date field and a time field now, as a show's dates do.
- Fixed: a style meant for the rule dialog's two columns also reached the desk's *Not on air*
  line, cutting it to 24 rem, and a column of the retention table.

- **Keys for the Day view** (ADR-0283): on the Schedule tab `D` opens the Day view on the day
  its button would choose and `W` returns to the week; in the Day view `←` `→` move a day, as
  the toolbar's arrows do (they moved a week).
- **The public JSON routes on Cloudron** (ADR-0282): `/api/v1/public/station`, `/schedule` and
  `/episodes` are on a Cloudron station's public domain, GET only, as on the Compose edge, so a
  station's own website can read them; they answered 404 there.
- **Large screens** (ADR-0286): the root text no longer jumps to 20 px (18 px on the Screener)
  above 2,200 px wide; the window's growth (1.0.4) and **A+** **A−** set it.
- **The Windows installer has been run on Windows** (Windows 11, 2026-11-15): it installs for
  the user with no administrator prompt, signs in to a station and keeps the key in Credential
  Manager. The install guide now gives Edge's own steps to keep the download, and says the
  SmartScreen window may not appear after them.
- Fixed: the desktop app never read the station's version (it may ask only under `/api/`, and
  the version is at `/health`), so New show took any station to store rules; an older station
  would refuse it. The app may now ask for `/health` too, and nothing else outside `/api/`.
- Fixed: the studio app's window opened larger than a small screen's free space (1280 by 800
  less the task bar, on Windows), so a dialog's buttons sat under the task bar; it now opens
  maximised there, and its smallest height is 600 px, so a 1366 by 768 laptop holds it.
- Fixed: every window opened on cart bank 1; the bank last shown on this machine comes back.
- **Calendar files** (ADR-0281). The schedule and each show's go out as iCalendar files a
  listener or a presenter can subscribe to (`/api/v1/public/schedule.ics`,
  `/api/v1/public/shows/{show}.ics`), one event per show's rule with its repeat, skipped and
  moved dates and the station's zone, carrying only the show's name and description. And a
  calendar file from another system comes in as new shows (`POST
  /api/v1/schedule/import/preview`, then `POST /api/v1/schedule/import`): one per recurring
  event or per run of events with one name, each said back with its sentence, next dates and
  clashes, marked exact, as chosen dates for twelve months (a rule no show's rule can say, or
  another zone whose clocks change on other dates), or refused with the reason; made in one go
  at Solo with no episode drafted. On Cloudron the two calendar routes are on the public
  domain. The reference page *Calendar files* has the detail.
- **Subscribe…** on the Schedule tab's toolbar, and beside **When it airs** in a show's
  **Details**: the link to the schedule's calendar file, or the show's, as `webcal://` and as
  `https://`, each with **Copy**, and **Download .ics**. The link is on the station's public
  address, never the one the studio talks to (on Cloudron that one is behind the login); a
  station with no public address shows no link and says who sets one. The studio app saves the
  download into the Downloads folder, says where, and never writes over a file there.
- **Import a calendar…** on the toolbar, for an admin or a producer: choose an `.ics` file
  (up to 1 MB and 200 events), read each proposed show with its sentence, next dates and
  clashes, untick or rename any, and **Make the shows**. A file that is not a calendar, or is
  too large, is refused in a sentence; a show the station refuses says so under its own row,
  and nothing is made.
- The two are buttons where the window has room for their words, and the entries of one menu
  (**⋮**, beside **New show**) in a narrower one, so the toolbar stays on one line at 1440 by
  900.
- The week's reply (`GET /api/v1/schedule/episodes`) says the station's public address
  (`public_url`, or `null`), from which the studio makes those links.
- **A show the station already has is not a clash with itself.** Reading a station's own
  calendar file back with **Import a calendar…** proposed every show as a CONFLICT with
  itself. A proposed show with the name of one the station has (case and spaces apart) and the
  same dates and times now says **Already on the station**, starts unticked, and is left out
  of the clashes' count; its dates still clash with other shows as before. The preview's reply
  says which show in `already`.
- **Import a calendar… takes a pasted path and a dropped file.** The system's file chooser was
  hard to paste a path into. A file can now be dropped anywhere on the dialog, and in the
  studio app its path can be pasted into **Or paste the file's path**, as a file manager
  copies it or as **Download .ics** said it (quotes and `~` are fine). The app reads only a
  file ending `.ics`, of at most 1 MB, that begins as a calendar. A browser cannot read a
  path, so there the field is not shown.
- **A folded show in the week is a tab you can see and press.** A show lying behind another
  showed only as a thin line of its colour at the day's right edge. It is now a tab as wide as
  the strip, on a ground filled with the show's colour, with a chevron, the show's name down it
  where the tab is tall enough, and a tooltip; pointing at it rings it and a press brings the
  show forward. A long show with a shorter one over its middle has its name again below. The
  open block says what it is over even when it is an hour tall: *over The Long Lunch*. In the
  studio app the week's scrollbar no longer lies over Sunday's tabs, which could be seen and
  not pressed.

## 1.0.4 (2026-11-15)

- **New show, guided like calendar software** (ADR-0278): **New show** asks for the name, then
  *When it airs*: one date and time, and whether it comes back (once, every week, every month on
  the third Tuesday or the last Friday, every year on a date, or on dates you choose), and when
  it ends. On the right the station says it back in a sentence with its last date, shows the
  dates in small months and as numbered rows, marks where the clocks change and what clashes,
  and lets a date be skipped, moved or (a chosen date) removed. When every date clashes with
  another show, it offers the nearest clear time within three hours (*Try 21:00 to 22:00*).
  **Make the show** drafts the first episode; **Draft all 10** the rest. **Change…** in the
  show editor reopens the questions and, before saving, lists the drafted episodes with their
  old and new dates. The presenter's own setup asks the same in *When it is on*.
- **The studio grows with its window** (ADR-0277): above 1920 by 1080 the whole interface is
  scaled to the window, on top of the text size, and the top bar and tabs wrap instead of
  clipping. Dialogs keep their buttons inside the window at any size and text size.
- **Not-drafted dates in the week** are dashed blocks: select one to **Draft this episode** or
  **Skip this date** (with **Undo**).
- **Delete show** (ADR-0279): an admin or a producer may delete a show none of whose episodes
  has aired or is on air, from the show editor (**Delete show…**, with a confirmation that
  counts what goes with it) or with `DELETE /api/v1/shows/{show}`. In one transaction the show
  goes with its series, drafted episodes, own cart banks and carts, and the logs of its step and
  rule changes; then its card pictures, slate still, carts' files and the audio files only it
  named are deleted, and the open cart wall is read again. A show that has aired is refused
  (409, one sentence naming how many episodes aired) and stays as the station's record. A
  presenter, a screener and an API token may not (403).
- **A show airs by a rule, not a weekly slot** (ADR-0278, migration 0036): once, every N
  weeks on some weekdays, monthly on the nth weekday or on a day, yearly, or on chosen dates,
  with dates skipped, dates moved to another time, and an end (never, until a date, or after
  N episodes). The control plane works the dates out, says the rule back in a sentence and a
  short form (`rule_words`), finds the next date (`next_on`) and the clashes with other
  shows; the studio does none of it. A weekly slot becomes the slot-shaped rule and airs at
  exactly the same instants (a test checks every slot over two years across the clocks
  changing, in four zones); `slot` is still sent while a rule is exactly that, and an older
  studio's save keeps a rule it cannot see. The three slot columns stay for one release,
  unread.
- **New routes**: `PUT /api/v1/shows/{show}/rule` and `PUT …/series/{series}/rule` (the rule
  alone, with `drafted`: `move` or `leave`, in one transaction, logged and told to every
  window), `POST /api/v1/schedule/rule/preview` (the sentence, the next dates with the clocks
  changing and the clashes, what saving would do to the episodes; it writes nothing), and
  `dates` in `GET /api/v1/schedule/episodes` for the week's dotted blocks. `PUT` of a show
  takes `rule` and `draft_first`, which makes series 1 and drafts the first episode in the
  same transaction. [When a show airs: the rule](docs/src/content/docs/docs/reference/show-rules.md).
- **The Schedule tab says when someone else changes a rule** (*Moira changed when The Folk Club
  airs. The week is up to date.*) and reads the week and the shows again; an open show editor
  reads its show again too, keeping what was typed, so its save cannot send the old rule back.
  A window is not told of its own change, and a **Skipped** with its **Undo** stays beside the
  line. Found in the 1.0.4 test run, where the tab neither showed the notice nor reloaded.
- **New show says where a date it did not ask for came from**: opened with a block selected in
  the week, part 2 says under **First on** *From the block selected in the week: Thursday 19
  November, 15:00 to 16:00*, with **Use today instead**. In the test run that date and time went
  unnoticed and shows were made on the wrong day.
- **When it airs, from the keyboard**: the next dates are one stop for `Tab`, then the focused
  row's own buttons (ten rows were twenty stops before **Make the show**); a row's button or a
  chosen date's chip pressed from the keyboard leaves the focus on a row or a chip, not outside
  the dialog; a column that scrolls on a short window fades at the edge where more waits.
- **A changed rule moves the episodes drafted for dates to come**, in order, keeping their
  numbers, titles and guests (or leaves them, if asked). Aired episodes are frozen and an
  episode a person moved or made by hand stays. Each episode now records the rule date it fills
  (`occurrence`); episodes made before are given theirs at the first start.
- **A count counts episodes**: a skipped date does not use one up, so the run is one date
  longer. A series is complete when it has its planned episodes: a further draft answers 409
  (it used to be allowed without limit).
- **Drafting never goes into the past**: the first episode is the date under way, else the next
  on or after the series' start, however long ago that was; and a series left alone for weeks
  goes on from the date under way, not from the day after its last episode.
- **A presenter may not draft an episode over another show's time** (409, naming the other
  show); an admin, a producer, the station key and a token are warned and may go on.
- **Playout sends the desk its copy of the programme on its own clock**, as it sends listeners'
  copy, with a 1 s write timeout; on a clock of its own that copy fell behind real time on the
  test station. The video stream's sound while nobody is live still has gaps on a busy host.
- **The desk's status reports the copy's buffer**: how often a piece was placed afresh after a
  pause or a burst (`feed_replaced`), and `feed_underruns`, `feed_late_ms` and `feed_ring_ms`.

## 1.0.3 (2026-11-13)

- **Saving a YouTube, Owncast or X destination no longer fails** ("the database refused
  that"): 1.0.2 offered their forms, but the database still allowed only Rumble, Odysee,
  PeerTube and another server. Migration 0035 allows every form the studio app offers, and a
  test saves each of them.
- **Drafting a series' first episode through the API takes the slot under way**, as the studio
  app already did: with nothing drafted and no start date, the first episode is the slot on air
  now (its length, or an hour), not next week's.
- **Gab is no longer offered as a video platform**: its live streaming is not open to streamers
  yet (its Go Live Now failed on the test station), and Gab says it is working on it. The
  database still allows a Gab destination, so the form can come back when Gab opens it.
- **The guide to video platforms says what has gone live**: YouTube and X from the test station
  (2026-11-12), with their server URLs.

## 1.0.2 (2026-11-12)

Public issues 15 and 17 (ADR-0272).

- **From the operator's run on the test station**: a window signed in with the station key is no
  longer offered Join with my microphone… (the link is made for an account, and the station
  refused it); the step menu says plainly that steps belong to a show and how to make one when no
  show has been on air; the account box says how to sign in as yourself (Sign out, then your
  username; an admin makes accounts in Settings › Staff).
  A step the window cannot change now looks greyed rather than clickable, and with no show the
  menu offers the Schedule tab. The documentation calls the studio's bar along the top the **top
  bar** (it said "the frame"), and names the Desk tab's **left panel** and **right panel**.
- **More from the operator's run**: the desk's empty stage says why and what to do (*Nobody is in
  the room yet*, with Invite someone… and how to join yourself; *Nobody is on air* when people wait
  under Not on air), and a number key on an empty strip says so instead of doing nothing. The
  Schedule tab says how to make the first show, lists shows with no weekly rule with **Set its
  weekly rule…**, opens a new show's rule at once, drafts the slot of the block selected (a slot
  under way included; it used to draft next week's), selects a block on the press with a pointer
  and an outline, and follows the minute instead of the clock's tenth, which made typing lag.
- **The studio's frame no longer clips at a large text size**: at 120-130 % its right end (the link,
  the text size, the theme) was cut off; the frame and its tabs now take a second row when they must.
  The desk's and screener's widest layouts follow the page as the text size draws it, not the
  window's own pixels, so a large window at a large text size no longer squeezes them.
- **Join with my microphone… at every step**: the desk offers the DJ their own microphone link
  whenever nobody holds the presenter's seat, not only at Solo (the operator, 2026-11-12); above
  Solo only to an admin, a producer or the show's presenter, and not while a DJ who took over
  is on air.
- **More places to send the show** (RTMP out): **YouTube** (first in the list), **Owncast**, **X** and **Gab** join Rumble, Odysee and PeerTube. Each platform's note says which profile to use: Compatible (H.264 and AAC) everywhere, and for YouTube a hint to try AV1 and Opus, which it may take over Enhanced RTMP. Owncast was proved live from a Cloudron station on 2026-11-11 with Compatible, and refuses AV1 and Opus. What each takes is to be checked again before each release.
- **A way back from Settings**: the page has **Back to the desk** (or the tab it came from) at its top, with that tab's key; the tabs above still leave it too (the 1.0.1 test run: "we struggled to get out of the settings section").
- **A caller's page names who answers**: at the Callers step there is no screener, so the page
  says the presenter is talking to them or will pick up, not "the producer"; before a call the
  player page says "the studio answers first". The caller's state gains `presenter_answers`.
- **Simple guides** (`/guides/`): eleven short, plain guides for people rather than programs,
  first in the documentation's sidebar: *Start here* asks who you are (presenter, guest, or whoever
  looks after the station) and each answer is one guide, from *Your first show* and *Invite a guest*
  to *Change the station's settings* and *When something goes wrong*. The rules they keep are in
  `docs/WRITING-GUIDES.md`.
- **End show** (issue 15): `⌃⇧E` and the stage's **End show** button, which only showed a note, now
  ask once (`⏎` confirms, `Esc` keeps going) and then take everyone off air, fade the carts and hand
  the air to automation once the profanity delay has played out, so the last words are heard. New
  route `POST /api/v1/show/end`, any staff member's; it answers with the new view, how many were
  taken off air and `automation_in_ms` (0: already on automation; null: the station has no playout
  layer to hand the air to).
- **Hand to automation** (issue 15): a button under the master lamp sets the station's mode to
  `auto` and back to `live`, asking first when someone would be cut off or put on air. New route
  `POST /api/v1/playout/mode` (`{"mode": "auto"}` or `{"mode": "live"}`), any staff member's;
  `PUT /api/v1/playout/settings` stays an admin's. Neither new route is open to an API token.
- **A real listener count** (issue 17): the Listeners panel counts listeners by mount and says why
  when it cannot ("the listener process does not answer"), instead of "not counted yet". The count
  no longer needs the playout layer (the database and playout's socket) to run. The view's
  `audience` gains `by_mount` and `error`. With edges or a CDN the figure is the origin's and the
  panel says so.
- **A listener delay that says what it reads** (issue 17): the profanity delay and the listener
  process's feed buffer (`feed.buffer_length`) are read live; the rest (the stream's own hold, each
  listener's player) stays the `studio.listener_delay_ms` setting, because nothing can mark a
  listener stream. The desk calls the sum an estimate, says what is read and what is not, and
  `measured` stays false. The view's `listener_delay` gains `desk_ms`, `process_ms` and `rest_ms`.
  The setting's default is now 13 s (it was 15 s), so a default station shows about 21 s, as the
  demo station measured (21.2 s); a station that set its own value keeps it.

- **Prepare mode: the station's side** (ADR-0276). A studio window is **Live** or **Preparing**; a
  session starts live. A preparing window can see the live desk but cannot change what is on air:
  the desk's commands (`POST /api/v1/desk/commands`), the cart wall's commands
  (`POST /api/v1/carts/commands`), the screener's commands (`POST /api/v1/screener/commands`),
  ending a pass (`POST /api/v1/passes/end`), End show (`POST /api/v1/show/end`) and the station's mode
  (`POST /api/v1/playout/mode`) answer 409 with "This window is preparing a show, so it cannot
  change what is on air. Switch it to Live first." Everything about the person's own show (shows,
  the schedule, cards, the step, invitations, banks, settings, the chat) stays open to it. New route
  `PUT /api/v1/sessions/me/mode` (`{"preparing": true}` or `{"preparing": false}`) sets the mode of
  the caller's own session and answers as `GET /api/v1/sessions/me` does, which now also says
  `preparing`. The station key and API tokens are never preparing (the route answers them 422).
  The mode is kept in memory: after a restart every session starts live again.
- **Prepare mode: the studio app** (ADR-0276). A staff window says **Live** or **Preparing** in its
  frame, after who is signed in, and switches there; the station key has no switch. A preparing
  window shows the live desk to follow, with a band under the frame on the Desk, Screener and Carts
  tabs, and every control that changes the air is disabled and its key does nothing; the Schedule
  tab, Settings, invitations, the chat and the step work as usual. The presenter of a show that is
  not on air now (by the schedule) starts Preparing; everyone else starts Live, as before, and no
  window switches to Live by itself. **Switch to Live** asks once while someone else's show is on
  air (`⏎` confirms, `Esc` keeps preparing). A refusal from the station (409) is shown in its own
  words, and the window then follows the station. To make room in a frame at most 1,600 px wide,
  the name stands without the role and the link shows only its tick while it is up. New how-to:
  *Prepare your show while another is on air*. The sandbox desk has the switch too.
- **A cart wall per show** (ADR-0276, the operator's answer of 2026-11-12). Beside the station's
  banks, which every show still shares, a show can have up to five banks of its own, numbered apart
  from the station's, so the next DJ sets up their carts in a preparing window without touching the
  show on air. Migration 0034 gives each bank an owner; every bank that exists stays the station's,
  so an upgrade loses nothing. `GET /api/v1/carts?show=<slug>` lists the station's banks and that
  show's, each bank and cart naming its show (`show`, or `null`); new routes under
  `/api/v1/shows/{show}/carts/banks/` make, rename and remove a show's bank and fill or empty its
  slots, for the station key, an admin, a producer or the show's presenter (a preparing window may;
  an API token may not). A cart in a show's bank starts only while that show is the one the
  station's step comes from (409 otherwise); stopping and fading work on anything sounding. A
  sounding cart carries its `label`. In the studio app a live window works with the show the step
  comes from, a preparing window with the show it prepares; tab *N* of the Carts tab (`⌃F1` to
  `⌃F5`) is the show's own bank *N* where it has one, else the station's, and each tab says
  **station** or **show**; `F1` to `F6` fire the top row of the tab shown, as before. The sandbox's
  first bank is The Morning Kettle's own.

- **Beginner steps: the control plane** (ADR-0271, ADR-0274). A show runs at one of four steps, `solo`,
  `guests`, `callers` or `full`; what a step leaves out is switched off while the show is on air.
  Shows that exist stay `full`, a new show starts at `solo`. `PUT /api/v1/shows/{show}/step` changes it
  (an admin, a producer or the show's presenter; the show's own `PUT` carries `step` under the same rule),
  logs who and when, and tells every studio window. The studio's view gains `step` (the station's step,
  the show it comes from and whether that show is on air, the next show with its step, and `may_change`
  for the account asking) and the chat's counts of held messages and open reports (`chat.held`,
  `chat.open_reports`). The station's step is the show on air's, the show last on air's between shows
  (kept across a restart), and `full` if none ever aired. Below `callers` call-in is closed ("The lines
  are closed for this show.", on the player and for the call-in request itself), waiting callers are
  released with the cause for their page (`released`), and the lines open at once when the step rises.
  Invitations and passes for hidden seats are refused (the pass stays good for later; a person already
  in the room is never removed); `dump` is refused below `callers`; the handover and the picture's modes
  below `full`, where the picture is held on the slate and its mode returns at Full. The Solo DJ's own
  link is `POST /api/v1/invites` with `{"for_me": true}`. Migration 0033. Product docs: *Choose how much
  of the studio a show uses*.
- **Beginner steps: the studio** (ADR-0271, ADR-0274). The show's step is at the top of the studio,
  beside the station's name: four pips and a word. Press it for the four steps; picking another first
  says what will change at once (what appears, what stays off, who stays in the room), then the
  button names the move. **Show everything** draws the whole studio in one window for the moment
  and switches nothing on: a row under the frame says so, and each part the step keeps off carries
  a dashed tag, *off at Solo*.
  - **Solo** is one tile, the music and carts, the listener count and the chat to read; an empty
    seat beside the tile says why the desk is quiet and offers the way up. Before the DJ has
    joined, **Join with my microphone…** makes their own link and opens it in a browser (the
    packaged app hands it to the system's browser).
  - **Guests** brings Not on air and **Invite someone…** (a guest or a presenter; the next
    show's DJ comes with Full). **Callers** brings the delay with Dump and the queue on the desk,
    **Callers**: `P`, or **Take … to strip 4**, brings the caller who has waited longest to strip
    4, off air (ADR-0275, proposed). **Full** is the studio of 1.0.1.
  - A person already in the room keeps their tile at every step. **End show** and the button
    under the lamp are at every step.
  - The key of a part the step keeps off does nothing, and its first press in a session says so.
- **The chat to read, on the desk**: the Chat panel shows the room's last messages at every
  step, and says in one line when held messages or reports wait for a moderator. It used to say
  only that the chat was on the Screener tab.
- **A show's step in the show editor and the wizard**: **Step** under the show's name, and the
  DJ's setup asks *How much of the studio to start with*, with Solo picked. The wizard's pages
  are *parts* now ("Part 2 of 3"), so "step" means one thing.
- **The public pages**: under Solo and Guests the player says *The lines are closed for this
  show.*, and *You can still write in the chat below.* while the chat is open; a caller who was
  waiting when the lines closed is thanked, told why, and told they were not on air; the
  invitation page says when the show on air is not taking guests, and offers **Look again**.
- **Invitations**: the interface and the documentation say *invitation* for the noun
  (**Make the invitation**, *the invitation link*). **Invite someone…** keeps its verb, and the
  route is still `POST /api/v1/invites`.
- **The frame says Connected** while the link to the station is good, in place of *Control plane
  connected*; the full words return whenever it is not.
- **The sandbox** has the same steps: **Learn**, a ladder of the four at the start of its guide
  bar, opens the scenarios of a step, and the chooser lists them by step, Solo first. A link may
  name a step (`#solo`, `#guests`, `#callers`, `#full`). New scenario *A guest by link*, at Guests;
  *Playout takes over* no longer has the next DJ standing by, and *Running everything alone* takes
  its caller from the desk's Callers panel. The simulated station keeps the station's rules.

- **One caller at a time at Callers** (ADR-0271): the station refuses to send a second caller to the desk while one is on the callers' strip ("At Callers the desk takes one caller at a time…"); at Full the screener may send more, as before. `tests/m2/run-studio.sh` takes `STEPS=1` for a public address and a takedown contact, so the steps can be tried on the real desk.

## 1.0.1 (2026-11-12)

Built since 1.0.0; the page *What is built, and what is planned* has the detail.

- **The desktop studio app on Linux can send again** (found in 1.0.1's test run; in 1.0.0 too):
  its content security policy blocked Tauri's own IPC scheme, Tauri fell back to its postMessage
  route, and every request with a body reached the station as a list of numbers, which the station
  refused (400). Invitations, and anything else with a body, failed with "could not make the
  invite". The policy now allows `ipc:`, and the app's bridge turns such a list back into bytes
  either way. A refusal the station sends as plain text now shows its own words.
- **A guest's browser camera reaches the desk** (found on the test station with Brave): a Chromium
  browser sends its camera as AV1, which the desk could not unpack, so that person's whole
  subscription failed, voice included, and was made again about three times a second. The images now
  carry gst-plugins-rs's RTP plugin (`rtpav1depay`); the join pages send AV1 at one picture size
  (`L1T3`), because the decoder stops when the size changes; and the desk offers the room only the
  codecs it can decode. `just test-browsercam` publishes a camera from headless Chromium with the
  pages' own settings.
- **A browser camera survives packet loss**: one lost packet stopped the AV1 decoder for good. The
  desk now asks for a keyframe when a camera stalls, and finds AV1 keyframes by their sequence
  header. Cameras get a jitter buffer of their own, 300 ms by default
  (`desk.video_jitter_buffer_ms`; voices stay at 50 ms): at 50 ms a real camera through a VPN lost
  2.7 % of its packets as late and flickered to the slate. The picture can run up to 0.3 s behind
  the voices on the video outputs.
- **Pages survive a station update**: the station serves its pages `no-cache` (their assets keep a
  long cache), and a page that asks for code an update removed reloads once instead of breaking.
- **Invitations, not invites, in the dialog**: its button is **Create invitation**.
- **The studio fits its window at any text size**: with A+ above 100 % the frame was the window's
  height times the zoom and its bottom was cut off; it is now pinned to the window. The tabs'
  narrow layouts follow the text size as well as the window (container queries), and the desk's
  narrow layout is one column that scrolls instead of panels squeezed over each other.
- **Tips and panel names stay in the window at any text size**: they were placed as many times too
  far right and down as the zoom, and ran off the window near its right edge.

- **Avatars in the chat** (ADR-0235): every message shows its sender's avatar. A chatter chooses one
  of 72 animals and monsters shipped with WeaveSignal (Fluent Emoji's Flat set, MIT, 83 KB), or
  uploads a picture of their own, which they centre and zoom on the player page. The chat's media
  worker rewrites it as a small PNG with nothing but pixels (the upload as it arrived is kept beside it while it waits, never shown, ADR-0257), and nobody else sees it until staff
  approve it in the screener's Needs you; refusing or removing one sends a statement of reasons.
  New settings `[avatars]` in `chat.toml` (`AVATAR_UPLOADS` on the install routes) and a
  `chat-avatars` volume to back up. Migration 0026. The pages' `img-src` gains `blob:`.
- **Chat follow-ups** (ADR-0253, 0254, 0255, 0257, 0259, 0260). With chat hours set to `shows`, the
  chatters the station made moderators may post between shows (the private lane to the studio stays
  the staff's). Moderators see the avatar queue and approve or refuse, each decision under their
  name. A picture nobody decides on in 30 days (`avatars.wait_days`) is deleted and its owner told.
  A switch in Settings > Chat pictures turns uploads on and off at once, over `AVATAR_UPLOADS`.
  A new refusal reason, suspected child sexual abuse material, keeps the upload as it arrived (if it was still waiting), the
  uploader's details and the decision for at least a year (`avatars.evidence_days`), viewable and
  exportable (a ZIP for a report) by one named staff account only (`evidence_viewer`, the first admin
  until set); staff can delete any kept picture from the server at once, with why, and evidence asks
  to confirm; a runbook is in the how-tos. The chat keeps each upload's original beside the clean
  PNG while it waits, never served. Listeners can report a chatter's picture into the screener's reports. Migration
  0030.
- **Pictures and documents in the chat** (ADR-0262, ADR-0258), off by default. Where a station turns
  it on (`CHAT_ATTACHMENTS`, or the new switch in Settings > Chat pictures), a trusted chatter may
  attach a picture (PNG, JPEG or WebP: the media worker rewrites it at about 1,600 pixels on its long
  side, a lossless PNG for a screenshot and a JPEG at full colour resolution for a photograph, with a
  thumbnail and nothing but pixels) or a document (PDF, OpenDocument text or spreadsheet, Markdown or
  plain text: passed on unchanged and only ever served as a download, `Content-Disposition:
  attachment`, `nosniff`, a sandboxing CSP, under the station's own name). The type is decided by the
  file's bytes, never its name. Each one waits in the screener's Needs you beside avatars and is
  approved or refused there, with the same suspected-CSAM evidence path, 30-day wait, delete-now and
  Report this; removing one takes its message down too, and it goes when its message goes under the
  station's retention. New `[attachments]` settings in `chat.toml`, a `chat-attachments` volume to
  back up (`ATTACHMENTS_DIR` on Cloudron), `POST /api/v1/chat/attachments` and the routes
  `/pictures/{id}`, `/pictures/{id}/thumb` and `/files/{id}`. New Rust crates in the media worker:
  image-webp and jpeg-encoder (whose DCT is the IJG's; `deny.toml` allows `IJG`). Migrations 0031 and
  0032.
- **The operator's answers on chat pictures** (2026-11-10): an approved upload keeps only its clean
  copy (its original is deleted at approval); only the person named to see the evidence, or an admin,
  may delete a picture kept as suspected child sexual abuse material; the uploader's statement for
  that reason says only that it broke the station's rules on illegal content; a chatter deleting their
  own picture deletes it, under an evidence hold too; and a `PUT` of the chat's settings that leaves
  out `avatar_uploads`, `attachments` or `evidence_viewer` keeps the stored value.
- **Install wizards and the station's look** (ADR-0237). A page on the website asks a new station's
  questions and gives back its settings file, DNS records and commands for Compose, Quadlets or
  Cloudron; it runs in the browser and sends nothing. The station gains a setup page at `/setup/` for
  its admin (the station key or an admin's sign-in): the name and the takedown contact, kept in the
  database and in force at once; the jurisdiction; on Cloudron the stream's password. The player and
  public pages take the station's accent colour (each theme's shade derived to 4.5:1), brand icon
  (also the favicon) and banner; uploads are PNG or JPEG only and re-encoded by the media worker.
  With none set the pages are unchanged. Migrations 0028 and 0029.
- **The one-key DJ handover** (ADR-0074, ADR-0231): `⇧⏎` puts the next DJ on air beside the
  presenter, then takes the presenter off. The presenter's seat, which the desk's talk keys and `⌃T`
  speak as, follows the air, so a DJ who took over can talk back. An invite can be made from the desk.
- **An invite's link is on the station's public address** when `publishing.public_url` is set. On
  Cloudron the join page is only on the public domain, so a 1.0.0 invite's relative link, opened
  from the studio domain, met Cloudron's login.
- **A show's presenter and takedown contact**, named first in the consent words while the show is on
  air (ADR-0214, ADR-0215), and three short steps on a DJ's first sign-in (ADR-0218). Migration 0023.
- **Icecast out**: the programme as MP3 to another Icecast server, such as a DJ's AzuraCast, with the
  delay and Dump in it (ADR-0226). Migration 0022.
- **RTMP out** to Rumble, Odysee, PeerTube or any RTMP server: H.264 and AAC by exception, or AV1 and
  Opus over Enhanced RTMP (ADR-0230). Migration 0024. The server image no longer carries fdk-aac.
- **Calls on a video stream from OBS**: a guide for streamers who keep OBS (ADR-0224).
- **Cloudron**: video in the package (`VIDEO`, memory limit 2 GiB, ADR-0227); the services' open-file
  limit lifted to 65,536, so the listener stream is no longer capped below 1,024 listeners.
- **The website's sandbox desk**: ten training scenarios beside the show, two of them a DJ handover.
- **An API token with `chat:moderate` works through the station's address** (issue 2): the chat passes
  it on to the control plane, which checks it as on its own routes; 1.0.0's chat refused it with 401.
- **A voice muted in the room keeps its link** (issue 13): the desk no longer subscribes again to a
  voice whose audio is muted in LiveKit, so one muted after the desk heard it no longer shows LINK
  DEGRADED, and it is waited for afresh once unmuted. A quiet or digitally silent microphone never
  was a fault; `test-quiet` now proves both on the stack.
- **Two MP3 streams, and the listener chooses** (ADR-0232): a second MP3 mount beside 1.0.0's, 320
  kbit/s by default for music (`COMPAT_HIGH_STREAM`, `COMPAT_HIGH_MOUNT`, `COMPAT_HIGH_BITRATE`); 1.0.0's
  `COMPAT_STREAM`, `COMPAT_MOUNT` and `COMPAT_BITRATE` are the first, unchanged. Each is off until
  turned on. The player offers Opus and each MP3 stream that is on, keeps the listener's choice on the
  device, and starts on MP3 where the browser cannot play Ogg Opus (`/api/v1/player` gains `streams`).
  The Compose proxy publishes both mounts by their settings (it published `/programme.mp3` whatever
  `COMPAT_MOUNT` said); the local edges' `RELAY_MOUNTS` is a setting.
- **The Opus stream's rate is a setting** (ADR-0233): `OPUS_BITRATE`, 64 to 256 kbit/s, 96 by default,
  still constant bit rate. A rate outside that stops the listener process with the setting named.
- **The chat can be open during shows only** (ADR-0234): `CHAT_HOURS=shows` opens posting while a
  scheduled episode is on air by the schedule, and for the station's staff at any time; between shows
  the player shows the chat read-only and says when the next show starts, in the station's time zone.
  Signing in and reading stay open. `always`, the default, is 1.0.0's behaviour.
- **Tests**: `test-bundle` runs both MP3 streams at their rates, the Opus stream at a rate set and
  measured, and a listener on each mount through playout's restart (none dropped, no chained Ogg
  stream).
- **Smaller changes**: the studio tells an admin when the station's setup is not finished; after a
  handover the toast says the outgoing window's talk keys now speak as the DJ; the rundown's handover
  button is the quiet one; only an admin or the show's own presenter changes a show's presenter name
  and takedown contact; the DJ wizard asks before taking an overnight slot; Settings' dialogs have
  panel names; Icecast out's hint tells a DJ to ask the admin; only `⌃T` reaches the desk while a
  dialog is open; a failing RTMP destination says what to check.
- **Fixed from the public tracker**: the player's CSP allows the steering edges' hosts (issue 3, not
  yet tried in a browser against a real edge); a CDN's `join.hls_url` counts for the 500-viewer
  warning (4); `[studio]` and `[steering]` can be set beside a generated settings file, on Cloudron in
  `/app/data/station.toml` (5; not yet on the Compose bundle); the edge's viewers' `Cache-Control`
  follows its TTL settings (6); the steering edges' view takes an admin's session (7); stale
  interface sentences, the rundown in the station's time zone, pre-recorded episodes shown as such
  (10); a station with no chat says so on the Screener tab (14). The Cloudron listener domain's bare
  address sends a visitor to the player.
- **The website's sandbox**: the show no longer skips its jingle step, and a laptop's F-keys (often
  volume keys without Fn) are explained.
- **Tests**: `test-dump` no longer counts the second in which its second tone begins (a measurement
  artefact that failed about half of all runs).
- **A Night theme in the studio app** (ADR-0270): the theme toggle offers Night beside Dark and
  Light, for presenting late. Warm near-black grounds, warm off-white text and an amber accent,
  with no blue or cyan on the screen: the focus ring, selected text, links, ticks, the chips, the
  cart colours and default avatars included. ON AIR stays red and OPEN the white lamp (a warm
  white); every pair meets WCAG AA. Dark stays the default, and the choice is remembered on the
  machine. The sandbox desk has it too.

## 1.0.0 — release one (2026-11-04)

The first public release. What each part does is on the documentation site, https://weavesignal.top;
what is built and what is not is on its page *What is built, and what is planned*.

### In this release

- **The live room and the desk.** Presenters, invited guests and callers in one LiveKit room; the
  desk mixes the programme and a mix-minus for each person in one pass per 20 ms block, with a gate
  per role, talkback, cue, a limiter on every mix and the profanity delay with Dump.
- **Call-in and screening.** The player page's call-in button, consent to record before any token,
  a proof-of-work challenge instead of a CAPTCHA, a booth room for each caller, the screener's lanes,
  *Banned before* and *Desk busy*, TURN over TLS for networks that block UDP.
- **The studio app** for Linux (AppImage, `.deb`, `.rpm`) and Windows (an unsigned installer), with desk B,
  the screener, the cart wall, the schedule, settings, staff accounts and signed updates.
- **Playout** through Liquidsoap 2.5: automation from clocks with rotation and separation, the US
  statutory rule, a dead-air fallback, a default loop, the per-play log, listener figures, the legal
  logger, now playing, a loudness control towards −16 LUFS, and an MP3 compatibility stream.
- **Video**: cameras, a cut-only vision mixer, the slate with a still per show, lower thirds, captions,
  AV1 into CMAF HLS behind the delay, and the audio-only toggle.
- **The live chat** with light accounts, moderation with statements of reasons, retention and a minimum
  age by jurisdiction.
- **Shows, cards and feeds**: show cards in two layouts, seasons that fill in their own episodes,
  podcast feeds with an Opus alternate.
- **Delivery at scale**: content steering, an HLS edge and an audio relay image, Bunny in the guide.
- **The public API**: scoped tokens, open read routes, signed webhooks and an OpenAPI description.
- **Packages**: the Compose bundle with `weavesignal.sh` (and `--public` with a certificate),
  Quadlets, and a Cloudron app.

### Known limits

- **Run a station on a server of its own.** On a heavily shared server the listener feed's cushion
  filled from 3 s to its 10 s cap; on an idle 4-vCPU server 0.5 s held for 13 hours unattended.
- **WebRTC from the desk has no congestion control**: the desk's image lacks GStreamer's `rtpgccbwe`.
- **Not run end to end yet**: a 24-hour unattended run from a seeded week; two real people over two real
  networks (one person on two networks was run); an off-site edge in front of a station; Safari's Opus
  in fMP4 on a device; the GPU in the Compose bundle; phones on GrapheneOS over a real network.
- **Firefox for Android** can call in only once its microphone is allowed in Android's settings.
- **LiveKit's TURN refuses clients that reach it over IPv6**: give the TURN name an A record only.
- `podman-compose` is refused by `weavesignal.sh`: it ignores the bundle's settings files. Use Docker
  Compose, or Podman with the `docker-compose` provider.
- Not in release one: the presenter kit, the Windows server, WHIP for remote DJs and the DJ overlap
  handover.
