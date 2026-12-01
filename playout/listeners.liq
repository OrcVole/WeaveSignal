# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# WeaveSignal's listener server: Liquidsoap 2.5's icecast.server, and the one encoder listeners
# hear, in their own process, fixed like weavesignal.liq and reading the same data (ADR-0048
# rule 1).
#
#   WEAVESIGNAL_PLAYOUT_DATA                 the data file (see playout.example.json)
#   WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD    the source password: playout's feed, and this
#                                          process's own source on the mount
#   WEAVESIGNAL_ICECAST_OUT_PASSWORD         optional: the password of the remote Icecast server
#                                          the programme can be sent to (ADR-0226); never in
#                                          the data file, never logged
#
# Two more optional streams (ADR-0002, ADR-0232): MP3 beside the Opus one, for directories,
# smart speakers and listeners who choose it, at two rates (128 and 320 kbit/s by default), each
# off unless the data says `listeners.compat.enabled` or `listeners.compat_high.enabled`. LAME
# encodes them (not fdk-aac, which is not free software and is left out of the project's Liquidsoap build).
# Each takes the same programme, on the same port, under its own mount.
#
# Playout does not hold the listener mount (M4; rehearsal 02). Playout sends its programme here
# as PCM in WAV over loopback (the feed); this process falls back to the station's
# fallback (files in `fallback.dir`, else the shipped default loop, else silence) while the feed
# is away, and encodes the listener stream itself. So the mount, its one Ogg Opus stream and every listener on it
# outlive a playout or desk restart: a listener hears the fallback, then the programme again,
# without reconnecting.
#
# Metadata and track marks are dropped before the encoder: a new track starts a chained Ogg
# stream, and icecast.server drops the source and every listener on it ("non-monotonic DTS",
# the third fault). Now-playing reaches listeners from the control plane instead
# (`/api/v1/now-playing`).
#
# dedicated_encoder=true is required: in its default mode icecast.server sends a listener who
# joins late no Opus headers (bench 01; ADR-0011, ADR-0029; Liquidsoap issue 5542). Keep it
# until a fixed release passes the late-listener check.
# The harbors bind loopback only; the reverse proxy publishes the streams (ADR-0048 rule 3).
# A listener or relay must not ask for ICY metadata: icecast.server splices ICY blocks into
# Ogg when asked (bench 02).

settings.log.level := 3
settings.log.stdout := true
settings.log.file := false

data_path = environment.get("WEAVESIGNAL_PLAYOUT_DATA")
if data_path == "" then
  print("weavesignal: WEAVESIGNAL_PLAYOUT_DATA is not set")
  shutdown(code=2)
end
password = environment.get("WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD")
if password == "" then
  print("weavesignal: WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD is not set")
  shutdown(code=2)
end

let json.parse (data :
  {
    listeners :
      {
        bind : string,
        host : string,
        port : int,
        mount : string,
        feed_port : int,
        feed_buffer_s : float?,
        control_socket : string?,
        directory : bool?,
        bitrate : int?,
        compat : {enabled : bool, mount : string?, bitrate : int?}?,
        compat_high : {enabled : bool, mount : string?, bitrate : int?}?,
        keyed : {enabled : bool, mount : string?, compat_mount : string?}?,
        watchdog :
          {
            enabled : bool?,
            stuck_s : float?,
            grace_s : float?,
            gap_s : float?,
            per_day : int?,
            keyed_wait_s : float?,
            deadline_s : float?
          }?
      },
    fallback : {dir : string, default_file : string?}?,
    logger : {dir : string, bitrate : int?}?,
    icecast_out :
      {
        enabled : bool,
        host : string,
        port : int,
        mount : string,
        user : string?,
        tls : bool?,
        bitrate : int?,
        name : string?
      }?
  }
) = file.contents(data_path)

# The Opus stream's constant bit rate (ADR-0233): 96 kbit/s unless the data says otherwise,
# 64 to 256. A rate outside that stops this process here, with the setting named, rather than
# leaving the encoder to refuse it or listeners to hear a starved stream.
opus_bitrate = data.listeners.bitrate ?? 96
if
  opus_bitrate < 64 or opus_bitrate > 256
then
  print(
    "weavesignal: listeners.bitrate (OPUS_BITRATE) is #{opus_bitrate} kbit/s; the Opus stream takes 64 to 256"
  )
  shutdown(code=2)
end

# A mount as the listener server knows it: Cry puts a "/" in front of one that has none, so
# "programme.mp3" and "/programme.mp3" are the same mount, and every comparison uses this form.
def mount_key(mount) =
  if string.contains(prefix="/", mount) then mount else "/#{mount}" end
end

# The MP3 mounts (ADR-0002, ADR-0232): each one's mount and rate, and no two streams on one mount.
compat = data.listeners.compat ?? {enabled = false, mount = null, bitrate = null}
compat_mount = compat.mount ?? "programme.mp3"
compat_high = data.listeners.compat_high ?? {enabled = false, mount = null, bitrate = null}
compat_high_mount = compat_high.mount ?? "programme-high.mp3"
if
  compat.enabled and compat_mount == data.listeners.mount
then
  print(
    "weavesignal: listeners.compat.mount (COMPAT_MOUNT) is the Opus stream's mount, #{compat_mount}"
  )
  shutdown(code=2)
end
if
  compat_high.enabled
  and
    (
      compat_high_mount == data.listeners.mount
    or
      (compat.enabled and compat_high_mount == compat_mount)
    )
then
  print(
    "weavesignal: listeners.compat_high.mount (COMPAT_HIGH_MOUNT) is another stream's mount, #{compat_high_mount}"
  )
  shutdown(code=2)
end

# The same mount written with and without its "/" (1.3.4): the checks above stop only an exact
# repeat, as they always have; this one ran in 1.3.3, the two streams in each other's way, and a
# patch release must not stop it. So it is said loudly at every start, and the watchdog ignores
# the mount (it would otherwise take the refusals for the dead-mount fault).
mount_clashes = ref([])
if
  compat.enabled and mount_key(compat_mount) == mount_key(data.listeners.mount)
then
  mount_clashes := [mount_key(compat_mount)]
end
if
  compat_high.enabled
  and
    (
      mount_key(compat_high_mount) == mount_key(data.listeners.mount)
    or
      (compat.enabled and mount_key(compat_high_mount) == mount_key(compat_mount))
    )
then
  mount_clashes := [...mount_clashes(), mount_key(compat_high_mount)]
end
if
  list.length(mount_clashes()) > 0
then
  clash_list = string.concat(separator=", ", mount_clashes())
  log.critical(
    label="watchdog",
    "MOUNT CLASH: #{clash_list} is used by two streams (a mount with and without its leading /, which the listener server takes as one), so they get in each other's way for as long as this process runs: one is refused, or every stream can drop for about half a minute, again and again. The watchdog does not restart for it. Give the streams different mounts (LISTENERS_MOUNT, COMPAT_MOUNT, COMPAT_HIGH_MOUNT)."
  )
end

# The control plane turns the legal logger on and off here, over a Unix socket.
null.case(
  data.listeners.control_socket,
  fun () -> (),
  fun (socket_path) ->
    begin
      settings.server.socket := true
      settings.server.socket.path := socket_path
      settings.server.socket.permissions := 0o600
    end
)

settings.harbor.bind_addrs := [data.listeners.bind]
# `/status.json` (loopback only; the proxy must not publish it) gives the control plane each
# listener's connection number and how long it has listened, and nothing that identifies a
# person: no address, no user agent (ADR-0115). The control plane turns it into listener hours
# and sessions (ADR-0046).
def anonymous_status(stats) =
  def listener(l) =
    {id=l.id, duration=l.duration}
  end
  def mount(m) =
    {mount=m.mount, listeners=list.map(listener, m.listeners)}
  end
  json.stringify(compact=true, {mounts=list.map(mount, stats.mounts)})
end
# Liquidsoap 2.5.0-rc2's icecast.server takes one record (rc1 took arguments). Kept as in rc1:
# the port, the source password, an encoder per listener (late listeners get the Ogg headers), the
# anonymous /status.json, and a source that sends nothing for 30 s dropped (rc2's own default is
# 10 s; the watchdog's thresholds below assume 30). It binds the same loopback address as the feed
# (it sets settings.harbor.bind_addrs itself). New in rc2 and loopback-only like the rest of this
# port: an HTML status page at /, /status-json.xsl and /health; the admin pages refuse everyone
# (no admin password). The proxies publish only the stream mounts.
listener_server =
  icecast.server(
    {
      port=data.listeners.port,
      bind_address=data.listeners.bind,
      source_password=password,
      dedicated_encoder=true,
      source_timeout=30.,
      status_json=anonymous_status
    }
  )

# ---- The watchdog (1.3.4; ADR-0296 point 3) ----
# On published 1.3.2 stations a mount of this process stayed dead for hours: icecast.server kept
# the mount as taken with nothing connected to it, refused this process's own output every 4 s
# ("403, Mountpoint already taken") and answered listeners 404, until the process was restarted
# (tools/1.3.3/dead-mounts/note.md in the project folder; cause unknown, likely icecast.server
# 2.5.0-rc1 registering a source's disconnect handler only after the mount is marked taken).
# The watchdog restarts this process when one of its own outputs is refused that way again and
# again. It watches only the outputs to this process's own server (the Opus, MP3 and keyed
# mounts): the outgoing source to another Icecast server (`to-icecast-out`) has its own
# handler and is never watched.
#
# A mount is dead when its output has been refused as taken at least 10 times in a row, over at
# least `stuck_s` (90 s), with no connection and no stop or start between, and the server still
# holds that mount (rc2: it is in the server's statistics). icecast.server drops a source that
# sends nothing for 30 s (`source_timeout`, set above), so a mount left taken for a moment by a stop and start (`keyed.stop`,
# `keyed.start`) or a dropped connection frees itself well before 90 s. Errors other than "already
# taken" (a server not yet answering at start-up) end a run of refusals.
#
# The restart is Liquidsoap's own `restart()`: a clean shutdown (the outputs and the legal logger
# closed), then the same program executed again in the same process, so it needs nothing from
# supervisord, Compose or systemd, and a Compose station's socket volume is never remounted.
# Every listener, on every mount, is disconnected; players reconnect once the mounts answer again
# (14 to over 60 s after a start). So it is held back:
#   - never in the first `grace_s` (120 s) of the process's life;
#   - at most once every `gap_s` (30 min) and `per_day` (3) times in 24 hours, counted across
#     its own restarts (the times travel in the environment and in a file beside the control
#     socket, below): a fault that comes straight back is not cured by restarting, and every
#     restart costs every listener;
#   - when only a keyed mount is dead (on a station with no keyed show nobody may be on it), until
#     nobody listens to any mount: the keyed MP3 mount without limit; the keyed Opus mount, which
#     the player uses, for at most `keyed_wait_s` (30 min), as a keyed show may be due and this
#     process cannot see the schedule.
# While it holds back it says so in the log every 5 minutes. `listeners.watchdog.enabled` false
# (LISTENERS_WATCHDOG=false) keeps the log lines and never restarts. `watchdog.status` on the
# control socket gives its state as JSON.
wd = data.listeners.watchdog
wd_enabled = null.case(wd, fun () -> true, fun (w) -> w.enabled ?? true)
wd_stuck_s = null.case(wd, fun () -> 90., fun (w) -> w.stuck_s ?? 90.)
wd_grace_s = null.case(wd, fun () -> 120., fun (w) -> w.grace_s ?? 120.)
wd_gap_s = null.case(wd, fun () -> 1800., fun (w) -> w.gap_s ?? 1800.)
wd_per_day = null.case(wd, fun () -> 3, fun (w) -> w.per_day ?? 3)
wd_keyed_wait_s = null.case(wd, fun () -> 1800., fun (w) -> w.keyed_wait_s ?? 1800.)
wd_deadline_s = null.case(wd, fun () -> 300., fun (w) -> w.deadline_s ?? 300.)
wd_min_refusals = 10
# Seconds on a clock that a change of the wall clock (an NTP step, a resumed VM) does not move:
# the kernel's /proc/uptime. Runs of refusals and the grace period are timed with it; only the
# 24-hour history, which crosses the restart, is in wall time. Liquidsoap's own `time.up()` is
# wall time too, so it is only the fallback should /proc/uptime be unreadable.
def wd_clock() =
  t =
    try
      float_of_string(
        default=-1.,
        list.hd(default="", string.split(separator=" ", file.contents("/proc/uptime")))
      )
    catch _ do
      -1.
    end
  if t >= 0. then t else time.up() end
end
wd_started = wd_clock()

# The watchdog's own restarts in the last 24 hours, as whole Unix seconds, kept in two places:
# the environment, which `restart()` passes to the program it executes again, and a file beside
# the control socket (`watchdog-restarts`), which also outlives a restart that did not go through
# `restart()` (the process exiting and supervisord, Compose or systemd starting it again with a
# fresh environment). Either is enough; a time in both counts once. On Cloudron the file is on
# /run, which an app restart clears; on Compose it is on the socket's volume.
wd_history_var = "WEAVESIGNAL_LISTENERS_WATCHDOG_RESTARTS"
wd_dir =
  null.case(data.listeners.control_socket, fun () -> "", fun (p) -> path.dirname(p))
wd_history_file = if wd_dir == "" then "" else path.concat(wd_dir, "watchdog-restarts") end
def wd_history_parse(s) =
  times =
    list.map(
      fun (x) -> float_of_int(int_of_float(float_of_string(default=0., string.trim(x)))),
      string.split(separator=",", s)
    )
  list.filter(fun (t) -> t > 0. and time() - t < 86400., times)
end
wd_from_file =
  if
    wd_history_file != "" and file.exists(wd_history_file)
  then
    try
      wd_history_parse(file.contents(wd_history_file))
    catch _ do
      []
    end
  else
    []
  end
wd_restarts = ref([])
list.iter(
  fun (t) -> if not list.mem(t, wd_restarts()) then wd_restarts := [...wd_restarts(), t] end,
  [...wd_history_parse(environment.get(wd_history_var)), ...wd_from_file]
)

# Each watched output: whether it is connected or stopped, and its run of "already taken"
# refusals (when the run began, how many).
wd_outputs = ref([])
# Mounts the watchdog never acts on: a keyed mount that repeats another (below).
wd_ignored = ref(mount_clashes())
def wd_watch(~id, ~mount, ~public, ~wait_s=0.) =
  st =
    {
      id = id,
      mount = mount_key(mount),
      public = public,
      # For a keyed mount dead alone: how long it may wait for nobody listening (-1: no limit).
      wait_s = wait_s,
      connected = ref(false),
      stopped = ref(false),
      since = ref(0.),
      refusals = ref(0)
    }
  wd_outputs := [...wd_outputs(), st]
  def clear() =
    st.since := 0.
    st.refusals := 0
  end
  def connected() =
    st.connected := true
    clear()
  end
  def disconnected() =
    st.connected := false
  end
  def started() =
    st.stopped := false
    clear()
  end
  def stopped() =
    st.stopped := true
    st.connected := false
    clear()
  end
  # The output's error, as the server's words: "409, Conflict (HTTP/1.0)" from Liquidsoap
  # 2.5.0-rc2's icecast.server (its Icecast 2.5 replies), "403, Mountpoint in use" under its other
  # compatibility modes, "403, Mountpoint already taken (HTTP/1.0)" from rc1's.
  def refused(message) =
    if
      string.contains(substring="409, Conflict", message)
      or string.contains(substring="Mountpoint in use", message)
      or string.contains(substring="Mountpoint already taken", message)
    then
      if st.refusals() == 0 then st.since := wd_clock() end
      st.refusals := st.refusals() + 1
    else
      clear()
    end
  end
  {
    connected = connected,
    disconnected = disconnected,
    started = started,
    stopped = stopped,
    refused = refused
  }
end

# Playout's programme. Half a second of pre-buffer on loopback by default (ADR-0182 step one: 2 h
# behind the real desk on 2026-11-03, the buffer read 0.36-0.66 s, no underrun; it was 1 s
# before): harbor's default (12 s) would hold listeners on the fallback for 12 s after every
# playout start. `listeners.feed_buffer_s` sets it: on a loaded host (staging, load 15 on 12
# cores, 2026-11-03) this process's clock fell behind, 0.5 s ran dry, listeners heard the
# fallback files for moments, and each refill left the backlog bigger (6 s after ten flips).
# Decoded by Liquidsoap's own WAV decoder, not FFmpeg's (which ranks first by default): FFmpeg
# probes the stream for 4 to 6 s before it gives a frame, harbor keeps buffering meanwhile, and
# what it buffered stays as latency for as long as playout stays connected (the feed and the
# listener stream run at the same rate, so it never drains). Measured 2026-11-02: 4.1-4.3 s in
# the buffer for the whole run with FFmpeg, about 1 s with this; test-onair heard the desk
# return 19 s late before (its deadline is 20 s), 15 s after. Behind the real desk the buffer
# still held about 3 s more until playout stopped FFmpeg probing the desk's Matroska too
# (weavesignal.liq, 2026-11-03); test-bundle checks it.
settings.decoder.priorities.wav := 20
feed =
  input.harbor(
    id="feed",
    "feed",
    port=data.listeners.feed_port,
    password=password,
    buffer=data.listeners.feed_buffer_s ?? 0.5,
    max=10.
  )

# What listeners hear while the feed is away, in order: the station's fallback files in rotation;
# else the default loop WeaveSignal ships (ADR-0130, `fallback.default_file`), which plays only
# while the folder holds nothing it can play and the studio app says so; else silence. All of it
# is one flat list with the feed first: a fallback inside the list that ended in silence would
# never let the next child through. A child that can play wins at once (`track_sensitive`
# false), so files added to the folder replace the loop within seconds.
# The folder is read by station_files.liq's playlist, which leaves out files that cannot be sounds
# (a README, a picture), so they do not fill the log with decoder errors (1.3.3).
%include "station_files.liq"
fallback_dir = null.case(data.fallback, fun () -> "", fun (f) -> f.dir)
default_file = null.case(data.fallback, fun () -> "", fun (f) -> f.default_file ?? "")

# What is on air now: `feed` (playout), `files`, `default` or `silence`. The control plane asks
# (`fallback.status`) so the studio app can say a default loop is playing, also while playout
# is away.
playing = ref("silence")
def child(name) =
  fun (sw) ->
    begin
      playing := name
      sw.starting
    end
end

feed_child = feed.{track_sensitive = {false}, on_select = child("feed")}
files_child =
  if
    fallback_dir != "" and file.is_directory(fallback_dir)
  then
    [
      station_playlist("fallback_files", fallback_dir).{
        track_sensitive = {false},
        on_select = child("files")
      }
    ]
  else
    []
  end
default_child =
  if
    default_file != "" and file.exists(default_file)
  then
    [
      single(id="default_loop", fallible=true, default_file).{
        track_sensitive = {false},
        on_select = child("default")
      }
    ]
  else
    []
  end

programme =
  fallback(
    id="listener_programme",
    list.flatten(
      [
        [feed_child],
        files_child,
        default_child,
        [blank(id="station_silence").{track_sensitive = {false}, on_select = child("silence")}]
      ]
    )
  )
programme = source.drop.metadata_track_marks(programme)

# Constant bitrate: Opus's default (unconstrained VBR) codes digital silence in a few bytes a
# frame, which a player that buffers by bytes waits on for minutes (the staging run,
# 2026-10-25). 96 kbit/s, the default, is what the audience sizing budgets (0005); the station
# sets its own with `listeners.bitrate` (OPUS_BITRATE, ADR-0233), still constant.
listeners_opus =
  output.icecast(
    id="to-listeners",
    %ogg(%opus(bitrate = opus_bitrate, channels = 2, vbr = "none")),
    host=data.listeners.host,
    port=data.listeners.port,
    password=password,
    mount=data.listeners.mount,
    # Whether the stream asks internet radio directories to list it (ADR-0129). Off unless the
    # station's data says `"directory": true`; the engine's own default would ask to be listed.
    public=(data.listeners.directory ?? false),
    programme
  )
# The watchdog's eyes on it (above). Each output is wired the same way, by hand: the handlers
# keep the engine's own pause of 3 s between tries.
w_opus = wd_watch(id="to-listeners", mount=data.listeners.mount, public=true)
ignore(listeners_opus.on_connect(synchronous=true, w_opus.connected))
ignore(listeners_opus.on_disconnect(synchronous=true, w_opus.disconnected))
ignore(listeners_opus.on_start(synchronous=true, w_opus.started))
ignore(listeners_opus.on_stop(synchronous=true, w_opus.stopped))
ignore(
  listeners_opus.on_error(
    synchronous=true,
    fun (~restart_in, err) ->
      begin
        w_opus.refused(error.message(err))
        restart_in(3.)
      end
  )
)

# `fallback.status`: what is on air in this process, as JSON. `default` is true while the
# shipped default loop plays, so the studio app can warn a station that has not added its own
# fallback (ADR-0130).
def fallback_status(_) =
  json.stringify(compact=true, {on_air=playing(), default=(playing() == "default")})
end
server.register(namespace="fallback", usage="status", description="What is on air here, as JSON.", "status", fallback_status)

# ---- The MP3 streams (ADR-0002, ADR-0232) ----
# MP3 for directories and smart speakers that do not take Opus, and for listeners who choose
# it: at two rates, each off unless the station's data turns it on. `compat` is 1.0.0's one MP3
# mount (COMPAT_STREAM, COMPAT_MOUNT, COMPAT_BITRATE: 128 kbit/s on programme.mp3), unchanged;
# `compat_high` is the second (COMPAT_HIGH_*: 320 kbit/s on programme-high.mp3). LAME encodes
# each, constant bitrate, at 44.1 kHz; the metadata and track marks are already dropped, and MP3
# has no chained stream to start. They share the listener port (each mount is its own), so they
# need no port of their own (ADR-0075); the reverse proxy must publish each mount to reach
# anyone. Directory listing (ADR-0129) applies to them as to the Opus mount. Each has its own
# encoder (dedicated_encoder above) on this process's one clock, with the Opus one.
def mp3_mount(id, mount, bitrate) =
  o =
    output.icecast(
      id=id,
      %mp3(bitrate = bitrate, samplerate = 44100, stereo = true),
      host=data.listeners.host,
      port=data.listeners.port,
      password=password,
      mount=mount,
      public=(data.listeners.directory ?? false),
      programme
    )
  w = wd_watch(id=id, mount=mount, public=true)
  ignore(o.on_connect(synchronous=true, w.connected))
  ignore(o.on_disconnect(synchronous=true, w.disconnected))
  ignore(o.on_start(synchronous=true, w.started))
  ignore(o.on_stop(synchronous=true, w.stopped))
  ignore(
    o.on_error(
      synchronous=true,
      fun (~restart_in, err) ->
        begin
          w.refused(error.message(err))
          restart_in(3.)
        end
    )
  )
end
if compat.enabled then mp3_mount("to-compat", compat_mount, compat.bitrate ?? 128) end
if
  compat_high.enabled
then
  mp3_mount("to-compat-high", compat_high_mount, compat_high.bitrate ?? 320)
end

# ---- The keyed mounts (1.3.2; spike on branch p132-keyed-spike, PLAN 19a) ----
# Playout sends a second feed, `feed_keyed`: the programme with keyed shows in it. The public
# mounts above take `feed`, which playout has already gated (the slate in place of a keyed
# show), so nothing here decides what is keyed and nothing keyed can reach a public mount
# through this process: the public fallbacks are the station's own files.
# The keyed mounts carry the programme at all times (between keyed shows, what everyone hears),
# so a key holder's player needs no switch. Who may listen is checked in front of this process
# (the proxy and the edges, against a signed token): icecast.server accepts every listener.
# `keyed.stop` and `keyed.start` take the keyed outputs down and up: icecast.server drops a
# mount's listeners when its source leaves, which ends every keyed connection at the end of a
# keyed show (a key for one show must not hear the next), and touches no public listener.
keyed_cfg = data.listeners.keyed ?? {enabled = false, mount = null, compat_mount = null}
# What key holders hear: the keyed feed when keyed shows are on, else the public programme. The
# legal logger records it (1.3.2, the operator's choice: what key holders heard; between keyed
# shows it is what everyone heard).
keyed_heard = ref((programme : source))
if
  keyed_cfg.enabled
then
  keyed_mount = keyed_cfg.mount ?? "programme-keyed.opus"
  keyed_compat_mount = keyed_cfg.compat_mount ?? "programme-keyed.mp3"
  # A keyed mount that repeats another mount (1.3.4): one of the two outputs is refused as taken
  # for as long as the process runs, which the watchdog would take for the dead-mount fault. As in
  # 1.3.3 the process still starts and runs both (a patch release must not stop a station that
  # ran); it says so loudly at every start, and the watchdog ignores the mounts concerned.
  public_mounts =
    list.flatten(
      [
        [mount_key(data.listeners.mount)],
        (if compat.enabled then [mount_key(compat_mount)] else [] end),
        (if compat_high.enabled then [mount_key(compat_high_mount)] else [] end)
      ]
    )
  keyed_key = mount_key(keyed_mount)
  keyed_compat_key = mount_key(keyed_compat_mount)
  clashing =
    list.flatten(
      [
        (if list.mem(keyed_key, public_mounts) then [keyed_key] else [] end),
        (
          if
            compat.enabled
            and list.mem(keyed_compat_key, [keyed_key, ...public_mounts])
          then
            [keyed_compat_key]
          else
            []
          end
        )
      ]
    )
  if
    list.length(clashing) > 0
  then
    public_list = string.concat(separator=", ", public_mounts)
    clash_list = string.concat(separator=", ", clashing)
    wd_ignored := [...wd_ignored(), ...clashing]
    log.critical(
      label="watchdog",
      "MOUNT CLASH: the keyed mounts (#{keyed_mount}, #{keyed_compat_mount}) must differ from each other and from the public streams' mounts (#{public_list}). #{clash_list} is used by two streams, so they get in each other's way for as long as this process runs: one is refused, or every stream can drop for about half a minute, again and again. The watchdog does not restart for #{clash_list}. Give the keyed or MP3 mounts other names (COMPAT_MOUNT, COMPAT_HIGH_MOUNT, or listeners.keyed in the playout data)."
    )
  end
  feed_keyed =
    input.harbor(
      id="feed_keyed",
      "feed_keyed",
      port=data.listeners.feed_port,
      password=password,
      buffer=data.listeners.feed_buffer_s ?? 0.5,
      max=10.
    )
  # While playout's keyed feed is away (playout restarting), key holders hear what the public
  # hears (its fallback), never silence: the public programme holds nothing keyed (1.3.2).
  keyed_source =
    fallback(
      id="keyed_programme",
      [
        feed_keyed.{track_sensitive = {false}, on_select = fun (sw) -> sw.starting},
        programme.{track_sensitive = {false}, on_select = fun (sw) -> sw.starting}
      ]
    )
  keyed_source = source.drop.metadata_track_marks(keyed_source)
  keyed_heard := (keyed_source : source)
  keyed_opus =
    output.icecast(
      id="to-keyed",
      %ogg(%opus(bitrate = opus_bitrate, channels = 2, vbr = "none")),
      host=data.listeners.host,
      port=data.listeners.port,
      password=password,
      mount=keyed_mount,
      public=false,
      keyed_source
    )
  # Not a public mount for the watchdog: dead alone, it waits for a moment nobody listens.
  # The keyed Opus mount is what the player uses: dead alone it waits for nobody listening, 30 min
  # at most (a keyed show may be due).
  w_keyed = wd_watch(id="to-keyed", mount=keyed_mount, public=false, wait_s=wd_keyed_wait_s)
  ignore(keyed_opus.on_connect(synchronous=true, w_keyed.connected))
  ignore(keyed_opus.on_disconnect(synchronous=true, w_keyed.disconnected))
  ignore(keyed_opus.on_start(synchronous=true, w_keyed.started))
  ignore(keyed_opus.on_stop(synchronous=true, w_keyed.stopped))
  ignore(
    keyed_opus.on_error(
      synchronous=true,
      fun (~restart_in, err) ->
        begin
          w_keyed.refused(error.message(err))
          restart_in(3.)
        end
    )
  )
  keyed_stops = ref([fun () -> keyed_opus.stop()])
  keyed_starts = ref([fun () -> keyed_opus.start()])
  if
    compat.enabled
  then
    keyed_mp3 =
      output.icecast(
        id="to-keyed-compat",
        %mp3(bitrate = compat.bitrate ?? 128, samplerate = 44100, stereo = true),
        host=data.listeners.host,
        port=data.listeners.port,
        password=password,
        mount=keyed_compat_mount,
        public=false,
        keyed_source
      )
    # The keyed MP3 mount: dead alone it waits for nobody listening, without a limit (the demo's
    # dead mount was this one, on a station with no keyed show).
    w_keyed_mp3 =
      wd_watch(id="to-keyed-compat", mount=keyed_compat_mount, public=false, wait_s=-1.)
    ignore(keyed_mp3.on_connect(synchronous=true, w_keyed_mp3.connected))
    ignore(keyed_mp3.on_disconnect(synchronous=true, w_keyed_mp3.disconnected))
    ignore(keyed_mp3.on_start(synchronous=true, w_keyed_mp3.started))
    ignore(keyed_mp3.on_stop(synchronous=true, w_keyed_mp3.stopped))
    ignore(
      keyed_mp3.on_error(
        synchronous=true,
        fun (~restart_in, err) ->
          begin
            w_keyed_mp3.refused(error.message(err))
            restart_in(3.)
          end
      )
    )
    keyed_stops := [...keyed_stops(), fun () -> keyed_mp3.stop()]
    keyed_starts := [...keyed_starts(), fun () -> keyed_mp3.start()]
  end
  def keyed_stop(_) =
    list.iter(fun (f) -> f(), keyed_stops())
    "ok stopped"
  end
  def keyed_start(_) =
    list.iter(fun (f) -> f(), keyed_starts())
    "ok started"
  end
  server.register(namespace="keyed", usage="stop", description="Take the keyed mounts down (their listeners are dropped).", "stop", keyed_stop)
  server.register(namespace="keyed", usage="start", description="Put the keyed mounts up again.", "start", keyed_start)
end

# ---- The legal logger (ADR-0044) ----
# What listeners heard, fallback included (with keyed shows on, what key holders heard: the
# keyed programme, which is the public one outside keyed shows), in hourly Ogg Opus files named by the hour they
# start (UTC: the container's time), e.g. 2026-10-26/14-00-00.opus. Off until the control plane
# turns it on: how long recordings are kept is the station's retention setting, and the default
# (ADR-0113, No retention) keeps none. The control plane deletes files past their period.
logger_dir = null.case(data.logger, fun () -> "", fun (l) -> l.dir)
logger_bitrate = null.case(data.logger, fun () -> 64, fun (l) -> l.bitrate ?? 64)
logger_on = ref(false)

def logger_command(o) =
  def on(_) =
    if
      logger_dir == ""
    then
      "error no logger directory in the data"
    else
      if not logger_on() then o.start() end
      logger_on := true
      "ok on"
    end
  end
  def off(_) =
    if logger_on() then o.stop() end
    logger_on := false
    "ok off"
  end
  def status(_) =
    json.stringify(compact=true, {on=logger_on(), dir=logger_dir, bitrate=logger_bitrate})
  end
  server.register(namespace="logger", usage="on", description="Record what listeners hear.", "on", on)
  server.register(namespace="logger", usage="off", description="Stop recording.", "off", off)
  server.register(namespace="logger", usage="status", description="Whether the logger records, as JSON.", "status", status)
end

# A new file as each hour turns: true on the first frame of the hour, not for its whole first
# second (which would reopen, and truncate, the same file several times).
logger_hour = ref(int_of_float(time() / 3600.))
def hour_turned() =
  h = int_of_float(time() / 3600.)
  if
    h != logger_hour()
  then
    logger_hour := h
    true
  else
    false
  end
end

if
  logger_dir != ""
then
  logger =
    output.file(
      id="legal-logger",
      start=false,
      fallible=true,
      reopen_when=hour_turned,
      %ogg(%opus(bitrate = logger_bitrate, channels = 2, vbr = "constrained")),
      {time.string("#{logger_dir}/%Y-%m-%d/%H-%M-%S.opus")},
      keyed_heard()
    )
  logger_command(logger)
  # Back on at once after the watchdog's restart (below) if it was on before, so the legal record
  # misses only the restart itself, not also the control plane's next look (every 15 s). The new
  # file is named by the second it opens, so it never replaces the one the restart closed.
  if
    environment.get("WEAVESIGNAL_LISTENERS_LOGGER_WAS_ON") == "1"
  then
    logger.start()
    logger_on := true
    log.important(label="watchdog", "the legal logger records again, as it did before the restart")
  end
end
environment.set("WEAVESIGNAL_LISTENERS_LOGGER_WAS_ON", "0")

# ---- The outgoing Icecast source (ADR-0226; branch icecast-out) ----
# The programme sent to another Icecast server as a source, for a DJ's AzuraCast (a streamer
# account: user, password, mount) or any Icecast: its AutoDJ gives way to our programme, with the
# profanity delay and Dump already in it. Off unless the data says `icecast_out.enabled`
# and WEAVESIGNAL_ICECAST_OUT_PASSWORD is set.
#
# MP3, not Ogg: a chained Ogg stream makes Icecast-type servers drop the source (the third fault,
# above), and MP3 has no chain. LAME encodes it (ADR-0002's exception).
#
# A remote failure must never reach our own listeners or playout's clock. Three things see to it:
#   - `buffer` puts the output on a clock of its own, so a remote that stalls a write (an
#     accepted connection nobody reads, a login that never answers) blocks only that clock;
#   - the output starts and stops on demand (`icecast_out.send`, `icecast_out.stop`) and is
#     stopped again when the control plane stops asking: each `send` lasts a few seconds only,
#     so a control plane that dies mid-show does not leave the remote station held on us;
#   - a failed connection is tried again after a pause that doubles, from 5 s to 30 s (so a wrong
#     password is one refused login every 30 s, not a storm), and the pause starts again once a
#     connection holds. The last error is kept for the studio to show.
# The output reads the same `programme` as the Opus mount, after the metadata is dropped, behind
# `clip` (NaN to 0). There is no `compress` here, so no lookahead.
io = data.icecast_out ?? {
  enabled = false,
  host = "",
  port = 0,
  mount = "",
  user = null,
  tls = null,
  bitrate = null,
  name = null
}
io_password = environment.get("WEAVESIGNAL_ICECAST_OUT_PASSWORD")
io_bitrate = io.bitrate ?? 128
io_ready = io.enabled and io_password != "" and io.host != ""

io_connected = ref(false)
io_since = ref(0.)
io_audio_s = ref(0.)
io_error = ref("")
io_error_at = ref(0.)
io_failures = ref(0)
io_until = ref(0.)

if
  io.enabled and not io_ready
then
  io_error :=
    if
      io.host == ""
    then
      "the remote server's address is not set (ICECAST_OUT_HOST)"
    else
      "the remote server's password is not set (ICECAST_OUT_PASSWORD)"
    end
  io_error_at := time()
  log.important(label="icecast_out", "enabled, but #{io_error()}: nothing will be sent")
end

def icecast_out_status(_) =
  json.stringify(
    compact=true,
    {
      configured=io_ready,
      host=io.host,
      port=io.port,
      mount=io.mount,
      tls=(io.tls ?? false),
      bitrate=io_bitrate,
      sending=(io_until() > time()),
      connected=io_connected(),
      connected_since=(if io_connected() then io_since() else 0. end),
      bytes_sent=int_of_float(io_audio_s() * float_of_int(io_bitrate) * 125.),
      failures=io_failures(),
      last_error=io_error(),
      last_error_at=io_error_at()
    }
  )
end
server.register(
  namespace="icecast_out",
  usage="status",
  description="The outgoing Icecast source, as JSON.",
  "status",
  icecast_out_status
)

if
  io_ready
then
  io_source =
    buffer(id="icecast_out_buffer", buffer=1., max=8., fallible=true, clip(programme))
  io_transport = if (io.tls ?? false) then http.transport.ssl() else http.transport.unix end
  io_out =
    output.icecast(
      id="to-icecast-out",
      %mp3(bitrate = io_bitrate, samplerate = 44100, stereo = true),
      host=io.host,
      port=io.port,
      user=(io.user ?? "source"),
      password=io_password,
      mount=io.mount,
      name=io.name,
      public=false,
      transport=io_transport,
      start=false,
      fallible=true,
      register_telnet=false,
      io_source
    )

  # Audio time sent while connected, for the byte count: the stream is constant bit rate.
  # Synchronous (in order, one at a time): Liquidsoap 2.5.0-rc2 may run asynchronous handlers in
  # parallel, which could lose a frame's count or put a disconnect before its connect.
  ignore(
    io_out.on_frame(
      synchronous=true,
      fun () ->
        if
          io_connected()
        then
          io_audio_s := io_audio_s() + settings.frame.duration()
        end
    )
  )
  ignore(
    io_out.on_connect(
      synchronous=true,
      fun () ->
        begin
          io_connected := true
          io_since := time()
          io_failures := 0
          log.important(label="icecast_out", "connected to #{io.host}:#{io.port}")
        end
    )
  )
  ignore(
    io_out.on_disconnect(
      synchronous=true,
      fun () ->
        begin
          io_connected := false
          log.important(label="icecast_out", "disconnected from #{io.host}:#{io.port}")
        end
    )
  )
  # The server's own words, with what they mean in front for the ones people meet.
  def io_explain(m) =
    if
      string.contains(substring="401", m) or string.contains(substring="403", m)
    then
      "the server refused the user name or password (#{m})"
    elsif
      string.contains(substring="Timeout", m)
    then
      "the server did not answer in time (#{m})"
    elsif
      string.contains(substring="refused in connect", m)
    then
      "nothing is listening at that address and port (#{m})"
    elsif
      string.contains(substring="could not write", m) or string.contains(substring="could not read", m)
    then
      "the connection to the server was lost (#{m})"
    else
      m
    end
  end
  # 5, 10, 20 and then 30 s between tries.
  def io_backoff(failures) =
    if
      failures <= 1
    then
      5.
    elsif
      failures == 2
    then
      10.
    elsif
      failures == 3
    then
      20.
    else
      30.
    end
  end
  ignore(
    io_out.on_error(
      synchronous=true,
      fun (~restart_in, err) ->
        begin
          io_connected := false
          io_failures := io_failures() + 1
          io_error := io_explain(error.message(err))
          io_error_at := time()
          wait = io_backoff(io_failures())
          log.important(
            label="icecast_out",
            "#{io.host}:#{io.port}: #{io_error()}; trying again in #{wait} s"
          )
          restart_in(wait)
        end
    )
  )

  # `send` is a lease: the output runs for this many seconds, and the control plane repeats the
  # command while it wants the programme sent.
  def io_send(arg) =
    seconds = float_of_string(default=0., string.trim(arg))
    if
      seconds <= 0. or seconds > 120.
    then
      "error give a number of seconds between 1 and 120"
    else
      io_until := time() + seconds
      if not io_out.is_started() then io_out.start() end
      "ok sending for #{seconds} s"
    end
  end
  def io_stop(_) =
    io_until := 0.
    if io_out.is_started() then io_out.stop() end
    io_connected := false
    "ok stopped"
  end
  server.register(
    namespace="icecast_out",
    usage="send <seconds>",
    description="Send the programme to the remote server for this long (a lease to repeat).",
    "send",
    io_send
  )
  server.register(
    namespace="icecast_out",
    usage="stop",
    description="Stop sending to the remote server.",
    "stop",
    io_stop
  )
  thread.run(
    every=1.,
    fun () ->
      if
        io_until() <= time() and io_out.is_started()
      then
        ignore(io_stop(""))
      end
  )
end

# ---- The watchdog's check (see "The watchdog" near the top) ----
# Every 5 s: which watched outputs have a dead mount, and whether to restart for them now.
wd_restarting = ref(false)
wd_held = ref("")
wd_held_kind = ref("")
wd_held_said = ref(0.)

# People connected to any mount of this process now (key holders included).
def wd_listening() =
  list.fold(
    fun (n, m) -> n + list.length(m.listeners), 0, listener_server.stats().mounts
  )
end

# The watched outputs whose mount is dead: not stopped, not connected, refused as taken at least
# 10 times in a row over `stuck_s`, and the server still holding a source on that mount.
# The watched outputs past the threshold (`mono` is wd_clock()): not stopped, not connected,
# refused as taken at least 10 times in a row over `stuck_s`, and not a clashing mount.
def wd_ripe(mono) =
  list.filter(
    fun (st) ->
      not st.stopped()
      and not st.connected()
      and st.refusals() >= wd_min_refusals
      and mono - st.since() >= wd_stuck_s
      and not list.mem(st.mount, wd_ignored()),
    wd_outputs()
  )
end

# Of those, the dead ones: the server still holds the mount (the fault's state): it is in the
# server's statistics, which list every mount with an output (rc2 has no `get_source`; a mount
# whose feeder has gone and that has no fallback is shut down and leaves the list). One refused
# while the server holds no such mount is a different fault: the watchdog says so, at the
# held-back line's pace, and does not restart for it.
def wd_dead(ripe) =
  held = list.map(fun (m) -> m.mount, listener_server.stats().mounts)
  list.filter(fun (st) -> list.mem(st.mount, held), ripe)
end

def wd_describe(mono, dead) =
  def one(st) =
    kind = if st.public then "public" else "keyed" end
    secs = int_of_float(mono - st.since())
    "#{st.mount} (#{kind}, output #{st.id}) refused as already taken #{st.refusals()} times in a row over #{secs} s"
  end
  string.concat(separator="; ", list.map(one, dead))
end

# The last resort: a restart that never finishes. `restart()` shuts down cleanly and only then
# executes the program again; if the shutdown hangs (never seen, but the real fault's state is not
# reproduced anywhere), every mount would be dead with nobody to notice. So just before it, a
# detached helper is started that waits `deadline_s` (300 s) and then kills this process
# (SIGKILL) only if all of these hold:
#   - the process with this PID is still the same one: the start time in /proc/PID/stat is
#     unchanged (execv keeps it; a process started again by a supervisor has another);
#   - it still runs listeners.liq;
#   - it has NOT executed the program again: /proc/PID/environ (the environment the running
#     program was started with, which putenv does not change) does not yet list this restart's
#     time in WEAVESIGNAL_LISTENERS_WATCHDOG_RESTARTS. The new run's environment does from the
#     moment execv happens, before Liquidsoap has even read the script: a slow start-up is never
#     taken for a hung shutdown.
# Anything it cannot read means no kill. It runs from this script's own text (never from a file
# another process could have written), closes every file it inherited (so no listener's
# connection is held open by it), detaches, and is reparented to the process's parent's init.
# Only where this process is not its container's PID 1: a PID 1 cannot be killed from inside its
# own container, so there (the Compose bundle and the Quadlets, which run Liquidsoap as the
# container's first process) no helper is set and the log says so. On Cloudron supervisord is the
# parent and starts the process again after the kill; the restart count is in its file, so the
# limit still holds. A copy of the helper is written to this container's own /tmp for a person or
# a test to read; it is never executed from there.
wd_deadline_script =
  string.concat(
    separator="\n",
    [
      "pid=$1; stamp=$2; secs=$3",
      "for f in /proc/$BASHPID/fd/*; do n=${f##*/}; if [ \"$n\" -gt 2 ] 2>/dev/null; then eval \"exec $n>&-\" 2>/dev/null; fi; done",
      "stat=$(cat /proc/$pid/stat 2>/dev/null) || exit 0",
      "rest=${stat##*\") \"}; set -- $rest; start=${20}",
      "[ -n \"$start\" ] || exit 0",
      "(",
      "  sleep \"$secs\"",
      "  now=$(cat /proc/$pid/stat 2>/dev/null) || exit 0",
      "  rest=${now##*\") \"}; set -- $rest",
      "  [ \"${20}\" = \"$start\" ] || exit 0",
      "  grep -qa listeners.liq /proc/$pid/cmdline 2>/dev/null || exit 0",
      "  cat /proc/$pid/environ >/dev/null 2>&1 || exit 0",
      "  grep -qzE \"^WEAVESIGNAL_LISTENERS_WATCHDOG_RESTARTS=([0-9]+,)*$stamp(,[0-9]+)*$\" /proc/$pid/environ && exit 0",
      "  echo \"[watchdog] DEADLINE: the listener process (pid $pid) did not run again within $secs s of its watchdog restart; killing it (SIGKILL) for its supervisor to start it again\" > /proc/$pid/fd/2 2>/dev/null",
      "  kill -KILL \"$pid\"",
      ") </dev/null >/dev/null 2>&1 &",
      ""
    ]
  )

def wd_deadline(now) =
  pid = process.pid()
  if
    wd_deadline_s <= 0.
  then
    log.important(label="watchdog", "no deadline for this restart (deadline_s is 0)")
  elsif
    pid == 1
  then
    log.important(
      label="watchdog",
      "no deadline for this restart: this process is its container's PID 1, which nothing inside the container can kill; if the restart hangs, restart the container by hand"
    )
  else
    try
      file.write(data=wd_deadline_script, perms=0o600, "/tmp/weavesignal-watchdog-deadline.sh")
    catch _ do
      ()
    end
    try
      r =
        process.run(
          timeout=10.,
          "/bin/bash -c #{process.quote(wd_deadline_script)} watchdog-deadline #{pid} #{int_of_float(now)} #{int_of_float(wd_deadline_s)}"
        )
      ended = (r.status : string)
      if
        ended == "exit" and r.status.code == 0
      then
        log.important(
          label="watchdog",
          "deadline set: if the restart has not run the program again in #{int_of_float(wd_deadline_s)} s, the process is killed"
        )
      else
        log.severe(
          label="watchdog",
          "no deadline for this restart: its helper ended #{ended} #{r.status.code} (#{r.stderr})"
        )
      end
    catch err do
      log.severe(
        label="watchdog",
        "no deadline for this restart: its helper could not be started (#{error.message(err)})"
      )
    end
  end
end

def wd_restart(now, recent, what, listening) =
  wd_restarting := true
  history = [...recent, now]
  wd_restarts := history
  history_text = string.concat(separator=",", list.map(fun (t) -> "#{int_of_float(t)}", history))
  environment.set(wd_history_var, history_text)
  if
    wd_history_file != ""
  then
    try
      file.write(data=history_text, wd_history_file)
    catch err do
      log.severe(
        label="watchdog",
        "cannot keep the restart's time in #{wd_history_file} (#{error.message(err)}); the environment still has it"
      )
    end
  end
  was_on = if logger_on() then "1" else "0" end
  environment.set("WEAVESIGNAL_LISTENERS_LOGGER_WAS_ON", was_on)
  log.critical(
    label="watchdog",
    "RESTARTING THE LISTENER PROCESS: a stream mount is dead: #{what}. The server holds the mount as taken while nothing of this process is connected to it, so listeners get 404 there until the process restarts (the dead-mount fault of 1.3.2 and 1.3.3)."
  )
  log.critical(
    label="watchdog",
    "Every listener on every mount (#{listening} now) is disconnected; the mounts answer again about 15 to 60 s from now. Watchdog restarts in the last 24 hours, this one included: #{list.length(history)} of at most #{wd_per_day}."
  )
  wd_deadline(now)
  restart()
end

def wd_check_now() =
  now = time()
  mono = wd_clock()
  ripe = wd_ripe(mono)
  dead = wd_dead(ripe)
  unexplained = list.filter(fun (st) -> not list.mem(st.mount, list.map(fun (d) -> d.mount, dead)), ripe)
  if
    list.length(dead) == 0
  then
    if
      list.length(unexplained) > 0
    then
      changed = wd_held_kind() != "no_source"
      wd_held_kind := "no_source"
      wd_held := "refused as taken, but the server holds no such mount"
      if
        changed or mono - wd_held_said() >= 300.
      then
        wd_held_said := mono
        log.critical(
          label="watchdog",
          "A STREAM MOUNT IS REFUSED and the watchdog does not restart for it, because the listener server holds no such mount (not the known fault): #{wd_describe(mono, unexplained)}. If it lasts, restart the listener process by hand and report it with this log."
        )
      end
    else
      wd_held := ""
      wd_held_kind := ""
    end
  elsif
    not wd_restarting()
  then
    recent = list.filter(fun (t) -> now - t < 86400., wd_restarts())
    last = ref(0.)
    list.iter(fun (t) -> if t > last() then last := t end, recent)
    public_dead = list.length(list.filter(fun (st) -> st.public, dead)) > 0
    # A dead keyed mount whose wait for nobody listening is over (to-keyed: 30 min; to-keyed-compat
    # waits without limit).
    keyed_due =
      list.length(
        list.filter(
          fun (st) -> not st.public and st.wait_s >= 0. and mono - st.since() >= st.wait_s,
          dead
        )
      )
      > 0
    listening = wd_listening()
    what = wd_describe(mono, dead)
    # Why it holds back, if it does: a fixed kind (the log says it again when the kind changes)
    # and the words.
    let (kind, reason) =
      if
        not wd_enabled
      then
        ("off", "it is turned off (listeners.watchdog.enabled, LISTENERS_WATCHDOG)")
      elsif
        mono - wd_started < wd_grace_s
      then
        ("grace", "the process started only #{int_of_float(mono - wd_started)} s ago")
      elsif
        list.length(recent) >= wd_per_day
      then
        (
          "per_day",
          "it has restarted the process #{list.length(recent)} times in 24 hours, the most it may"
        )
      elsif
        last() > 0. and now - last() < wd_gap_s
      then
        (
          "gap",
          "it restarted the process #{int_of_float((now - last()) / 60.)} min ago, and waits #{int_of_float(wd_gap_s / 60.)} min between restarts"
        )
      elsif
        not public_dead and listening > 0 and not keyed_due
      then
        (
          "keyed",
          "only a keyed mount is dead and #{listening} listeners are connected: it waits until nobody listens (the keyed Opus mount #{int_of_float(wd_keyed_wait_s / 60.)} min at most, the keyed MP3 mount without limit)"
        )
      else
        ("", "")
      end
    if
      kind == ""
    then
      wd_restart(now, recent, what, listening)
    else
      # Said when the kind changes, and every 5 minutes while it lasts.
      changed = kind != wd_held_kind()
      wd_held_kind := kind
      wd_held := reason
      if
        changed or mono - wd_held_said() >= 300.
      then
        wd_held_said := mono
        log.critical(
          label="watchdog",
          "A STREAM MOUNT IS DEAD and the watchdog does not restart the listener process yet, because #{reason}. Dead: #{what}. If it lasts, restart the listener process by hand (Cloudron: restart the app; Compose: podman compose restart listeners) and report it with this log."
        )
      end
    end
  end
end

# An error in the check must not end the process (a thread that raises takes Liquidsoap down,
# outside every limit above): it is logged and the next check runs 5 s later. One check at a time:
# Liquidsoap 2.5.0-rc2 runs script code on several cores at once, and two checks together could
# both decide to restart.
wd_checking = ref(false)
def wd_check() =
  if
    not wd_checking.exchange(true)
  then
    try
      wd_check_now()
    catch err do
      log.severe(label="watchdog", "the check failed: #{error.message(err)}")
    end
    wd_checking := false
  end
end

# `watchdog.status`: the watchdog's state, as JSON.
def wd_status(_) =
  now = time()
  mono = wd_clock()
  def one(st) =
    {
      output=st.id,
      mount=st.mount,
      public=st.public,
      connected=st.connected(),
      stopped=st.stopped(),
      refused=st.refusals(),
      refused_for_s=(if st.refusals() > 0 then int_of_float(mono - st.since()) else 0 end)
    }
  end
  json.stringify(
    compact=true,
    {
      enabled=wd_enabled,
      up_s=int_of_float(mono - wd_started),
      restarts=
        list.map(
          fun (t) -> int_of_float(t),
          list.filter(fun (t) -> now - t < 86400., wd_restarts())
        ),
      held=wd_held(),
      ignored=wd_ignored(),
      outputs=list.map(one, wd_outputs())
    }
  )
end
server.register(
  namespace="watchdog",
  usage="status",
  description="The stream watchdog's state, as JSON.",
  "status",
  wd_status
)

if
  list.length(wd_restarts()) > 0
then
  log.important(
    label="watchdog",
    "started again by the watchdog: #{list.length(wd_restarts())} of its restarts in the last 24 hours"
  )
end
thread.run(every=5., wd_check)
