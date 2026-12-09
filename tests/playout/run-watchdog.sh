#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# The stream watchdog (1.3.4, ADR-0296 point 3) with the real playout/listeners.liq in Liquidsoap
# 2.5.0-rc2 (rc1 until 1.4). On published 1.3.2 stations a mount stayed taken with nothing of ours on it: the
# listener process's own output was refused "403, Mountpoint already taken" every 4 s and the mount
# answered 404 for hours. Here the same refusal comes from the same icecast.server: a squatter (a
# second Liquidsoap, with the source password, that never retries) logs in on a mount while the
# listener process's output for it is stopped, and the output is then started again. The output is
# refused as taken for as long as the squatter holds on; only a restart of the listener process
# clears it. (A squatter is connected, the real fault's holder was not: the watchdog cannot tell
# them apart and need not; both mean the station's own stream cannot reach that mount.)
#
# The listener process runs with compat, compat_high and keyed on, a stand-in playout sending a
# 660 Hz tone on both feeds, and the station's fallback at 440 Hz; squatters send 300 Hz. The
# watchdog's defaults hold (90 s of refusals, 120 s of grace, 30 min keyed wait) except two, made
# short so one run sees them all: 60 s between restarts and two a day. In order:
#   A  healthy start, ~4 min: keyed.stop/keyed.start three times (as at a keyed show's end), the
#      stand-in playout killed and started again, and the outgoing Icecast source pointed at the
#      listener process's own Opus mount, so `to-icecast-out` is refused "Mountpoint already
#      taken" again and again (the same words, from an output the watchdog must never watch).
#      No restart may happen.
#   D  the keyed Opus mount squatted while a public listener is connected: the watchdog holds back
#      (only a keyed mount is dead and someone listens); the listener leaves; it restarts.
#   B  the public Opus mount squatted: it restarts (the gap has passed), in place (the same
#      container, the same PID, no restart policy), and the mount carries our programme again.
#   C  the 320 kbit/s MP3 mount squatted: two restarts today already, so it holds back and says
#      so; the squatter leaves and the output connects again by itself.
# On d990cacc (1.3.3, no watchdog) it fails at D: nothing ever restarts. Run it against another
# script with PLAYOUT_DIR=/path/to/playout.
#
# Ports below 32768 (25612 listeners and 25613 beside it, 25615 the feed); set LISTENERS_PORT and
# FEED_PORT to move them. About 15 minutes. Run it inside the stack lock:
#   flock ~/Code/WeaveSignal/tools/1.1.1/stack.lock tests/playout/run-watchdog.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
. "$root/tests/lib/sound.sh"
run="$here/run-watchdog"
# shellcheck source=tests/lib/ports.sh
. "$root/tests/lib/ports.sh"
PLAYOUT_DIR=${PLAYOUT_DIR:-$root/playout}
LISTENERS_PORT=${LISTENERS_PORT:-$(wsp 25612)}
FEED_PORT=${FEED_PORT:-$(wsp 25615)}
CLASH_PORT=${CLASH_PORT:-$(wsp 25622)}
CLASH_FEED_PORT=${CLASH_FEED_PORT:-$(wsp 25625)}
LIQ_IMAGE=${LIQ_IMAGE:-localhost/weavesignal-liquidsoap:2.5.0-rc2-ws3}
SOURCE_PASSWORD=watchdog-test-only
prefix=${WEAVESIGNAL_TEST_PREFIX:-p134}-watchdog
base="http://127.0.0.1:$LISTENERS_PORT"
MOUNTS="programme.opus programme.mp3 programme-high.mp3 programme-keyed.opus programme-keyed.mp3"

ws_ports_check "$LISTENERS_PORT" "$((LISTENERS_PORT + 1))" "$FEED_PORT" "$CLASH_PORT" "$((CLASH_PORT + 1))" "$CLASH_FEED_PORT"
taken() { ss -H -ln "$1" "sport = :$2" | grep -q .; }
for p in "$LISTENERS_PORT" $((LISTENERS_PORT + 1)) "$FEED_PORT" "$CLASH_PORT" $((CLASH_PORT + 1)) "$CLASH_FEED_PORT"; do
  taken -t "$p" && { echo "port $p/tcp is in use; set another" >&2; exit 1; }
done

rm -rf "$run"; mkdir -p "$run/fallback" "$run/sock" "$run/cap" "$run/recordings"
ffmpeg -v error -f lavfi -i "sine=frequency=440:duration=20:sample_rate=48000" -ac 2 "$run/fallback/fallback-440.flac"

cat > "$run/listeners.json" <<JSON
{
  "listeners": { "bind": "127.0.0.1", "host": "127.0.0.1", "port": $LISTENERS_PORT, "mount": "programme.opus", "feed_port": $FEED_PORT, "feed_buffer_s": 0.5,
                 "compat": { "enabled": true, "mount": "programme.mp3", "bitrate": 128 },
                 "compat_high": { "enabled": true, "mount": "programme-high.mp3", "bitrate": 320 },
                 "keyed": { "enabled": true, "mount": "programme-keyed.opus", "compat_mount": "programme-keyed.mp3" },
                 "watchdog": { "enabled": true, "gap_s": 60.0, "per_day": 2, "deadline_s": 45.0 },
                 "control_socket": "/sock/listeners.sock" },
  "fallback": { "dir": "/media/fallback" },
  "logger": { "dir": "/media/recordings" },
  "icecast_out": { "enabled": true, "host": "127.0.0.1", "port": $LISTENERS_PORT, "mount": "programme.opus", "user": "source", "tls": false }
}
JSON
# A second listener process whose keyed MP3 mount repeats the public MP3 mount (a clash a station
# could have run with in 1.3.3): it must start, say so, and never restart for it.
mkdir -p "$run/sock-clash"
python3 -I - "$run/listeners.json" "$run/clash.json" "$CLASH_PORT" "$CLASH_FEED_PORT" <<'PY2'
import json, sys
d = json.load(open(sys.argv[1]))
l = d["listeners"]
l.update(port=int(sys.argv[3]), feed_port=int(sys.argv[4]), control_socket="/sock/listeners.sock")
l["keyed"]["compat_mount"] = "programme.mp3"
d.pop("icecast_out"); d.pop("logger")
json.dump(d, open(sys.argv[2], "w"))
PY2
# Playout's two feeds, as weavesignal.liq sends them (PCM in WAV), with a tone.
cat > "$run/playout.liq" <<LIQ
s = sine(660.)
output.icecast(id="feed", %wav(stereo = true, samplerate = 48000, header = true), format="audio/wav",
  host="127.0.0.1", port=$FEED_PORT, password="$SOURCE_PASSWORD", mount="feed", s)
output.icecast(id="feed_keyed", %wav(stereo = true, samplerate = 48000, header = true), format="audio/wav",
  host="127.0.0.1", port=$FEED_PORT, password="$SOURCE_PASSWORD", mount="feed_keyed", s)
LIQ
# Squatters: one login on SQUAT_MOUNT, never tried again (refused or dropped, it stops for good).
for kind in ogg mp3; do
  if [ "$kind" = ogg ]; then enc='%ogg(%opus(bitrate = 64, channels = 2))'; else enc='%mp3(bitrate = 128)'; fi
  cat > "$run/squat-$kind.liq" <<LIQ
o = output.icecast(id="squat", $enc, host="127.0.0.1", port=$LISTENERS_PORT, password="$SOURCE_PASSWORD",
  mount=environment.get("SQUAT_MOUNT"), sine(300.))
ignore(o.on_error(synchronous=true, fun (~restart_in, _) -> restart_in(null)))
LIQ
done

caps=()
cleanup() {
  for p in "${caps[@]}"; do kill "$p" 2>/dev/null || true; done
  [ -n "${held:-}" ] && kill "$held" 2>/dev/null || true
  [ -n "${lease:-}" ] && kill "$lease" 2>/dev/null || true
  [ -n "${stand:-}" ] && kill -KILL -- "-$stand" 2>/dev/null || true
  for c in listeners clash playout squat; do
    podman logs "$prefix-$c" > "$run/$c.log" 2>&1 || true
    podman rm -f "$prefix-$c" >/dev/null 2>&1 || true
  done
}
trap cleanup EXIT
cleanup

common=(--network host --security-opt label=disable --user 0:0 -v "$run:/r:ro"
        --entrypoint /usr/bin/liquidsoap)
# No restart policy on purpose: the watchdog restarts the process inside its container. A minimal
# init as PID 1, so Liquidsoap is not PID 1 and the watchdog arms its deadline, as under Cloudron's
# supervisord (where Liquidsoap is PID 1, as in the Compose bundle, it sets none and says so).
podman run -d --name "$prefix-listeners" --init "${common[@]}" -v "$PLAYOUT_DIR:/p:ro" -v "$run/sock:/sock" \
  -v "$run/fallback:/media/fallback:ro" -v "$run/recordings:/media/recordings" \
  -e WEAVESIGNAL_PLAYOUT_DATA=/r/listeners.json -e "WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD=$SOURCE_PASSWORD" \
  -e "WEAVESIGNAL_ICECAST_OUT_PASSWORD=$SOURCE_PASSWORD" "$LIQ_IMAGE" /p/listeners.liq >/dev/null
podman run -d --name "$prefix-clash" --init "${common[@]}" -v "$PLAYOUT_DIR:/p:ro" -v "$run/sock-clash:/sock" \
  -e WEAVESIGNAL_PLAYOUT_DATA=/r/clash.json -e "WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD=$SOURCE_PASSWORD" \
  "$LIQ_IMAGE" /p/listeners.liq >/dev/null
start_playout() { podman run -d --name "$prefix-playout" "${common[@]}" "$LIQ_IMAGE" /r/playout.liq >/dev/null; }
start_playout

fail=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; fail=1; fi; }
die() { echo "FAIL  $*"; exit 1; }
say() { printf '%s\nquit\n' "$1" | socat -t 3 - "UNIX-CONNECT:$run/sock/listeners.sock" 2>/dev/null | sed -n '1p'; }
status() { local s; s=$(say watchdog.status || true); case $s in "{"*) echo "$s" ;; *) echo '{}' ;; esac; }
st() { status | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1]))" "$1"; }
llog() { podman logs "$prefix-listeners" 2>&1; }
count() { llog | grep -c -- "$1" || true; }
code() { curl -s -o /dev/null --max-time 2 -w '%{http_code}' "$base/$1" || true; }
t0=$(date +%s)
say_t() { echo "[$(( $(date +%s) - t0 )) s] $*"; }
# Every mount answering 200 and the socket up, within $1 seconds.
up() {
  local i ok st
  for i in $(seq 1 $(( $1 * 2 ))); do
    if [ -S "$run/sock/listeners.sock" ]; then
      ok=1; st=""
      for m in $MOUNTS; do c=$(code "$m"); st="$st $m:$c"; [ "$c" = 200 ] || ok=0; done
      [ "$ok" = 1 ] && return 0
    fi
    sleep 0.5
  done
  echo "  mounts:$st" >&2; return 1
}
# Wait up to $2 seconds for the listener log to hold $3 lines matching $1 (more than now by default).
wait_log() {
  local pat=$1 secs=$2 want=${3:-$(( $(count "$1") + 1 ))} i
  for i in $(seq 1 "$secs"); do [ "$(count "$pat")" -ge "$want" ] && return 0; sleep 1; done
  return 1
}
# kind mount: log in on the mount and stay; returns once the listener server holds it. The squatter's
# own "successful" comes a second or two before the server has taken the source in, and a login made in
# that gap is accepted too, after which the server drops both: the mount is then not held at all. So
# wait for the server's side, then a moment more: its log line (rc1 logs it at the level the listener
# process shows; rc2 logs it only at a more verbose one) or, with rc2, the mount in its /status.json
# (the squatted mount's own output is stopped or refused, so a listed mount is the squatter's).
squat() {
  local i before login="Source logging in at mountpoint \"/$2\""
  podman rm -f "$prefix-squat" >/dev/null 2>&1 || true
  before=$(count "$login")
  podman run -d --name "$prefix-squat" "${common[@]}" -e "SQUAT_MOUNT=$2" "$LIQ_IMAGE" "/r/squat-$1.liq" >/dev/null
  for i in $(seq 1 60); do
    if podman logs "$prefix-squat" 2>&1 | grep -q "Connection setup was successful" &&
      { [ "$(count "$login")" -gt "$before" ] ||
        curl -s --max-time 2 "$base/status.json" | grep -q "\"mount\":\"/$2\""; }; then
      sleep 3; return 0
    fi
    sleep 1
  done
  podman logs "$prefix-squat" 2>&1 | tail -5; return 1
}
unsquat() { podman logs "$prefix-squat" > "$run/squat-$1.log" 2>&1 || true; podman rm -f "$prefix-squat" >/dev/null 2>&1 || true; }
tones() {   # mount: which of 300, 440 and 660 Hz the next 6 s of it carry, as JSON
  local f i
  # An output that has just connected is not served for a second or two: wait for the mount first.
  # Then the mount answers but sends nothing until icecast.server holds its 12 s pre-buffer of the
  # new source (1.4, Liquidsoap patch 0002; tests/lib/sound.sh): listen once it sends, within 30 s.
  for i in $(seq 1 60); do [ "$(code "$1")" = 200 ] && break; sleep 1; done
  sound_wait "$base/$1" 30 || true
  f="$run/cap/$1-$(date +%s)"
  curl -s -N --max-time 6 -o "$f" "$base/$1" || true
  ffmpeg -v error -y -i "$f" -ac 1 -ar 16000 -f s16le "$f.s16" 2>/dev/null || true
  python3 -I "$root/tests/keyed/tones.py" "$f.s16" 16000 300,440,660 2>/dev/null || echo '{"tone_s": {"300": 0, "660": 0}}'
}
tone() { python3 -I -c "import json,sys; print(json.load(sys.stdin)['tone_s'].get(sys.argv[1], 0))" "$1"; }
restarts() { st 'len(d.get("restarts", []))'; }
# The proof that a restart happened in place: Liquidsoap's own PID in the container (execv keeps
# it), and the container's start time and restart count (no container restart).
pid() { echo "$(podman top "$prefix-listeners" pid args 2>/dev/null | awk '$2 ~ /liquidsoap$/ {print $1; exit}') $(podman inspect -f '{{.State.StartedAt}} {{.RestartCount}}' "$prefix-listeners")"; }
# The server's refusal of a taken mount: "409, Conflict" from Liquidsoap 2.5.0-rc2's icecast.server
# (Icecast 2.5's reply), "403, Mountpoint already taken" from rc1's.
refused() { echo "\[$1:2\] Connection failed: \(409, Conflict\|403, Mountpoint already taken\)"; }

# ---- Up ----
up 180 || die "the listener process did not come up"
pid0=$(pid)
say_t "up: every mount answers (listeners :$LISTENERS_PORT, pid $pid0)"
for i in $(seq 1 30); do [ "$(st 'all(o["connected"] for o in d.get("outputs", [])) and len(d.get("outputs", [])) == 5')" = True ] && break; sleep 1; done
outs=$(st 'sorted(o["output"] for o in d.get("outputs", []))')
want="['to-compat', 'to-compat-high', 'to-keyed', 'to-keyed-compat', 'to-listeners']"
check "the watchdog watches the five local outputs and not the outgoing source ($outs)" '[ "$outs" = "$want" ]'

# ---- A: a healthy start ----
# A public listener held from here until D says to leave.
curl -s -N --max-time 3600 -o /dev/null "$base/programme.opus" & held=$!
# The outgoing source, leased every 5 s, to our own Opus mount: refused as taken each time it tries.
( while :; do say "icecast_out.send 10" >/dev/null || true; sleep 5; done ) & lease=$!
# The legal logger on, as the control plane turns it on: a restart must not lose or overwrite it.
say logger.on >/dev/null || true
say_t "A: healthy, until the process has been up 240 s (grace 120 + 90 s of refusals + 30)"
sleep 15; say keyed.stop >/dev/null; sleep 1; say keyed.start >/dev/null; say_t "A: keyed.stop, keyed.start"
sleep 15; podman rm -f "$prefix-playout" >/dev/null; say_t "A: playout killed"
sleep 15; start_playout; say_t "A: playout started again"
sleep 20; say keyed.stop >/dev/null; sleep 1; say keyed.start >/dev/null; say_t "A: keyed.stop, keyed.start"
sleep 40; say keyed.stop >/dev/null; sleep 1; say keyed.start >/dev/null; say_t "A: keyed.stop, keyed.start"
for i in $(seq 1 300); do [ "$(st 'd.get("up_s", 0)')" -ge 240 ] 2>/dev/null && break; sleep 1; done
kill "$lease" 2>/dev/null || true; lease=""
say "icecast_out.stop" >/dev/null || true
io_refused=$(count "$(refused to-icecast-out)")
check "the outgoing source was refused as already taken again and again ($io_refused times)" '[ "$io_refused" -ge 4 ]'
check "no restart in a healthy start with keyed stops, a playout restart and the outgoing source refused" \
  '[ "$(count "RESTARTING THE LISTENER PROCESS")" = 0 ] && [ "$(pid)" = "$pid0" ]'
check "the watchdog held nothing back either (no dead mount)" '[ "$(count "A STREAM MOUNT IS DEAD")" = 0 ]'
check "every mount still answers" 'up 10'
clash_st=$(printf 'watchdog.status\nquit\n' | socat -t 3 - "UNIX-CONNECT:$run/sock-clash/listeners.sock" 2>/dev/null | sed -n 1p || true)
clog=$(podman logs "$prefix-clash" 2>&1 || true)
# The two streams on one mount can stall every mount for 30 s now and then (so in 1.3.3 too), so the
# Opus mount is given a minute to answer.
clash_up=000
for i in $(seq 1 60); do
  clash_up=$(curl -s -o /dev/null --max-time 2 -w '%{http_code}' "http://127.0.0.1:$CLASH_PORT/programme.opus" || true)
  [ "$clash_up" = 200 ] && break; sleep 1
done
check "a keyed mount repeating the MP3 mount: the process runs and serves the Opus mount, as in 1.3.3 ($clash_up)" \
  '[ "$(podman inspect -f "{{.State.Running}}" "$prefix-clash")" = true ] && [ "$clash_up" = 200 ]'
check "it says so loudly" '[[ $clog == *"MOUNT CLASH"* ]]'
check "and the watchdog ignores the mount: no restart, no hold, after grace and 90 s ($clash_st)" \
  '[[ $clash_st == *'"'"'"ignored":["/programme.mp3"]'"'"'* ]] && [[ $clash_st == *'"'"'"restarts":[]'"'"'* ]] && [[ $clog != *"RESTARTING THE LISTENER PROCESS"* ]] && [[ $clog != *"A STREAM MOUNT IS DEAD"* ]]'
podman rm -f "$prefix-clash" >/dev/null 2>&1 || true

# ---- D: a dead keyed mount waits for nobody listening ----
say_t "D: keyed Opus mount squatted, a public listener connected"
say keyed.stop >/dev/null; sleep 1
squat ogg programme-keyed.opus || die "the squatter could not log in on programme-keyed.opus"
say keyed.start >/dev/null
check "the keyed Opus output is refused the real way ($(refused to-keyed))" 'wait_log "$(refused to-keyed)" 30'
check "the watchdog holds back while someone listens" 'wait_log "because only a keyed mount is dead" 150 1'
check "and has not restarted" '[ "$(count "RESTARTING THE LISTENER PROCESS")" = 0 ]'
kill "$held" 2>/dev/null || true; held=""
say_t "D: the public listener left"
check "nobody listening: the watchdog restarts for the keyed mount" 'wait_log "RESTARTING THE LISTENER PROCESS: a stream mount is dead: /programme-keyed.opus" 30 1'
t_restart=$(date +%s)
check "with a deadline behind it (its helper exited 0)" 'wait_log "deadline set" 10 1'
check "and the helper is really waiting in the container (sleep 45)" 'podman top "$prefix-listeners" args 2>/dev/null | grep -q "sleep 45"'
check "Liquidsoap restarts the program in place, and its new run says why" 'wait_log "started again by the watchdog" 120 1'
unsquat keyed
check "every mount answers again" 'up 180'
check "in place: the same Liquidsoap PID, the same container start, no container restart ($(pid))" \
  '[ "$(pid)" = "$pid0" ] && [ -n "${pid0%% *}" ]'
check "the restart is remembered across it (watchdog.status restarts: $(restarts))" '[ "$(restarts)" = 1 ]'
lg=$(say logger.status || true)
check "the legal logger records again without being told ($lg)" '[[ $lg == *'"'"'"on":true'"'"'* ]]'
# The files by the time their names give (UTC): one begun before the restart, kept and not empty;
# one begun after it, growing (the output really records, not only the status).
logfiles() { python3 -I - "$run/recordings" "$t_restart" "$1" <<'PY2'
import calendar, os, sys, time
root, t, want = sys.argv[1], int(sys.argv[2]), sys.argv[3]
for d in sorted(os.listdir(root)):
    for f in sorted(os.listdir(os.path.join(root, d))):
        if not f.endswith(".opus"): continue
        start = calendar.timegm(time.strptime(d + " " + f[:-5], "%Y-%m-%d %H-%M-%S"))
        size = os.path.getsize(os.path.join(root, d, f))
        if (want == "before" and start < t - 2) or (want == "after" and start >= t - 2):
            print(f"{d}/{f}:{size}")
PY2
}
# rc2's file output writes in 64 KiB pieces (8 s of the 64 kbit/s logger), rc1's more often: wait up
# to 20 s for the next piece.
before=$(logfiles before); after1=$(logfiles after)
for i in $(seq 1 20); do sleep 1; after2=$(logfiles after); [ "$after2" != "$after1" ] && break; done
check "the logger's file from before the restart is kept, not empty ($before)" '[[ $before == *:[1-9]* ]]'
check "a new file begun after the restart grows ($after1 then $after2)" \
  '[ -n "$after2" ] && [ "${after2##*:}" -gt "${after1##*:}" ] 2>/dev/null'
# The deadline (45 s in this test) passes over the healthy restarted run without touching it.
while [ $(( $(date +%s) - t_restart )) -lt 60 ]; do sleep 1; done
check "the deadline passed and left the restarted run alone (no DEADLINE line, still running, never restarted by Podman)" \
  '[ "$(count "DEADLINE:")" = 0 ] && [ "$(podman inspect -f "{{.State.Running}}" "$prefix-listeners")" = true ] && [ "$(pid)" = "$pid0" ] && ! podman top "$prefix-listeners" args 2>/dev/null | grep -q "sleep 45"'
# The deadline's helper itself, as the listener process ran it (its copy in the container's /tmp), on stand-ins (a bash whose command
# line names listeners.liq): it must kill one that has not run again, and spare one that has.
helper="$run/deadline.sh"
podman exec "$prefix-listeners" cat /tmp/weavesignal-watchdog-deadline.sh > "$helper" 2>/dev/null || true
check "the listener process left a copy of the deadline's helper in its own /tmp" '[ -s "$helper" ]'
gone() { [ ! -e "/proc/$1" ] || grep -q '^State:.*Z' "/proc/$1/status" 2>/dev/null; }
# Each stand-in in a session of its own, ended as a whole: its `sleep 600` holds what the test inherited,
# the stack lock included, and left alone it kept the lock for ten minutes after the test (2026-11-30).
unstand() { kill -KILL -- "-$stand" 2>/dev/null || true; wait "$stand" 2>/dev/null || true; }
setsid env -i WEAVESIGNAL_LISTENERS_WATCHDOG_RESTARTS=100 bash -c 'sleep 600; :' listeners.liq 2>/dev/null & stand=$!
bash -c "$(cat "$helper")" watchdog-deadline "$stand" 12345 2; sleep 5
check "the helper kills a run that has not executed again by its deadline" 'gone "$stand"'
unstand
setsid env -i WEAVESIGNAL_LISTENERS_WATCHDOG_RESTARTS=100,12345 bash -c 'sleep 600; :' listeners.liq & stand=$!
bash -c "$(cat "$helper")" watchdog-deadline "$stand" 12345 2; sleep 5
check "and spares one whose environment lists the restart (it has executed again)" '! gone "$stand"'
unstand
setsid env -i WEAVESIGNAL_LISTENERS_WATCHDOG_RESTARTS=100 bash -c 'sleep 600; :' other.liq & stand=$!
bash -c "$(cat "$helper")" watchdog-deadline "$stand" 12345 2; sleep 5
check "and spares a process that is not the listener process" '! gone "$stand"'
unstand; stand=""
k=$(tones programme-keyed.opus)
check "the keyed mount carries our keyed feed again (660 Hz $(echo "$k" | tone 660) s, squatter's 300 Hz $(echo "$k" | tone 300) s)" \
  '[ "$(echo "$k" | tone 300)" = 0 ] && python3 -c "import sys; sys.exit(0 if $(echo "$k" | tone 660) > 3 else 1)"'

# ---- B: a dead public mount restarts at once (60 s after the last, the test's gap) ----
say_t "B: public Opus mount squatted"
say to-listeners.stop >/dev/null; sleep 1
squat ogg programme.opus || die "the squatter could not log in on programme.opus"
say to-listeners.start >/dev/null
check "the public Opus output is refused the real way" 'wait_log "$(refused to-listeners)" 30'
check "the watchdog restarts for the public mount (within grace and 90 s of refusals)" \
  'wait_log "RESTARTING THE LISTENER PROCESS: a stream mount is dead: /programme.opus" 240 1'
check "and comes back by itself" 'wait_log "started again by the watchdog" 120 2'
unsquat public
check "every mount answers again" 'up 180'
check "the restart count is 2" '[ "$(restarts)" = 2 ]'
p=$(tones programme.opus)
check "the public mount carries our programme (660 Hz $(echo "$p" | tone 660) s, 300 Hz $(echo "$p" | tone 300) s)" \
  '[ "$(echo "$p" | tone 300)" = 0 ] && python3 -c "import sys; sys.exit(0 if $(echo "$p" | tone 660) > 3 else 1)"'
check "still in place (PID $(pid))" '[ "$(pid)" = "$pid0" ]'

# ---- C: two restarts today: it holds back, and the mount recovers when the squatter goes ----
say_t "C: the 320 kbit/s MP3 mount squatted, two restarts already today"
say to-compat-high.stop >/dev/null; sleep 1
squat mp3 programme-high.mp3 || die "the squatter could not log in on programme-high.mp3"
say to-compat-high.start >/dev/null
check "the MP3 output is refused the real way" 'wait_log "$(refused to-compat-high)" 30'
check "the watchdog says it holds back: two restarts today" 'wait_log "times in 24 hours, the most it may" 240 1'
sleep 20
check "and does not restart (still 2, the same PID)" \
  '[ "$(count "RESTARTING THE LISTENER PROCESS")" = 2 ] && [ "$(restarts)" = 2 ] && [ "$(pid)" = "$pid0" ]'
held_why=$(st 'd.get("held", "")')
check "watchdog.status says why ($held_why)" '[ -n "$held_why" ]'
unsquat compat-high
connected=0
for i in $(seq 1 30); do
  [ "$(st '[o["connected"] for o in d.get("outputs", []) if o["output"] == "to-compat-high"]')" = "[True]" ] && { connected=1; break; }
  sleep 1
done
check "with the squatter gone the MP3 output connects again by itself" '[ "$connected" = 1 ]'
h=$(tones programme-high.mp3)
check "and the mount carries our programme (660 Hz $(echo "$h" | tone 660) s, 300 Hz $(echo "$h" | tone 300) s)" \
  '[ "$(echo "$h" | tone 300)" = 0 ] && python3 -c "import sys; sys.exit(0 if $(echo "$h" | tone 660) > 3 else 1)"'

# ---- What a restart leaves in the log ----
llog > "$run/listeners-so-far.log"
grep -a "\[watchdog" "$run/listeners-so-far.log" | head -20 || true
check "no deadline ever fired in the run" '[ "$(count "DEADLINE:")" = 0 ]'
exit "$fail"
