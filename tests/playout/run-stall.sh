#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# A busy host stalls playout for a moment (1.4): the desk must stay on the air. A stand-in desk (Matroska
# Opus over SRT, as the real one sends) is on air through the real playout and listener process, on
# loopback; playout, then everything, is frozen for 1.5 and 3 s, several times, then for 5 and 10 s
# (1.5, ADR-0310 point 10: while the desk's link is up, a stall of up to 10 s is silence, not the
# fallback). Fails if playout leaves the desk at any of them. Then the desk is stopped (playout must
# leave it) and started (it must come back).
#   LIQ_IMAGE=... tests/playout/run-stall.sh
#   STALLS="playout:5 all:10" tests/playout/run-stall.sh     # only these freezes
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
# shellcheck source=tests/lib/ports.sh
. "$root/tests/lib/ports.sh"
LIQ_IMAGE=${LIQ_IMAGE:-localhost/weavesignal-liquidsoap:2.5.0-rc2-ws3}
PD=${PLAYOUT_DIR:-$root/playout}
LP=${LISTENERS_PORT:-$(wsp 27612)}; FP=$((LP+3)); SP=$((LP+101))
ws_ports_check "$LP" "$((LP+1))" "$FP" "$SP"
c=${WEAVESIGNAL_TEST_PREFIX:-weavesignal-m1}-stall
d=$root/tests/playout/stall-run; rm -rf "$d"; mkdir -p "$d/sock" "$d/fallback" "$d/library" "$d/carts"
ffmpeg -v error -f lavfi -i "sine=frequency=440:duration=60:sample_rate=48000" -ac 2 "$d/fallback/f.flac"
cat > "$d/playout.json" <<JSON
{ "station_id": "00000000-0000-0000-0000-000000000000",
  "srt": { "host": "127.0.0.1", "port": $SP, "format": "matroska", "buffer_s": 1.0 },
  "listeners": { "bind": "127.0.0.1", "host": "127.0.0.1", "port": $LP, "mount": "programme.opus", "feed_port": $FP, "feed_buffer_s": 1.5, "control_socket": "/sock/listeners.sock" },
  "control_socket": "/sock/playout.sock", "carts": { "dir": "/media/carts" }, "library": { "dir": "/media/library" },
  "fallback": { "dir": "/media/fallback" }, "programme": { "mode": "live", "dead_air_s": 4.0, "dead_air_db": -50.0 } }
JSON
cat > "$d/desk.liq" <<LIQ
s = sine(1000.)
output.srt(mode="listener", bind_address="127.0.0.1", port=$SP, %ffmpeg(format="matroska", %audio(codec="libopus", b="128k", ac=2, ar=48000)), s)
LIQ
liq=(--network host --security-opt label=disable --user 0:0 -v "$PD:/p:ro" -v "$d:/r:ro" -v "$d/sock:/sock"
     -v "$d/fallback:/media/fallback:ro" -v "$d/library:/media/library:ro" -v "$d/carts:/media/carts:ro"
     -e WEAVESIGNAL_PLAYOUT_DATA=/r/playout.json -e WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD=stall-only --entrypoint /usr/bin/liquidsoap "$LIQ_IMAGE")
cleanup() { for x in listeners desk playout; do podman logs "$c-$x" > "$d/$x.log" 2>&1 || true; podman rm -f "$c-$x" >/dev/null 2>&1 || true; done; }
trap cleanup EXIT; trap 'exit 143' TERM INT; cleanup
podman run -d --name "$c-listeners" "${liq[@]}" /p/listeners.liq >/dev/null; sleep 3
podman run -d --name "$c-desk" "${liq[@]}" /r/desk.liq >/dev/null; sleep 5
podman run -d --name "$c-playout" "${liq[@]}" /p/weavesignal.liq >/dev/null; sleep 35
count() { local t; t=$(podman logs "$c-playout" 2>&1); grep -c -E "$1" <<< "$t" || true; }
to_desk='\[programme:3\] Switch to desk_live'
away='\[programme:3\] Switch to (default_loop|fallback_files|blank|station_silence|autodj)'
[ "$(count "$to_desk")" -ge 1 ] || { echo "FAIL  the desk never aired"; exit 1; }
fail=0
for k in ${STALLS:-playout:1.5 playout:3 all:1.5 all:3 playout:1.5 all:3 playout:3 all:1.5 playout:1.5 all:3 playout:5 all:5 playout:10 all:10}; do
  who=${k%:*}; s=${k#*:}; set=("$c-playout"); [ "$who" = all ] && set=("$c-desk" "$c-playout" "$c-listeners")
  before=$(count "$away")
  podman pause "${set[@]}" >/dev/null; sleep "$s"; podman unpause "${set[@]}" >/dev/null; sleep 15
  n=$(( $(count "$away") - before ))
  if [ "$n" = 0 ]; then echo "ok    $who frozen $s s: the desk stayed on air"; else echo "FAIL  $who frozen $s s: playout left the desk $n time(s)"; fail=1; fi
done
before=$(count "$away"); podman stop -t 2 "$c-desk" >/dev/null; sleep 15
if [ "$(count "$away")" -gt "$before" ]; then echo "ok    the desk stopped: playout left it"; else echo "FAIL  the desk stopped and playout stayed on it"; fail=1; fi
back=$(count "$to_desk"); podman start "$c-desk" >/dev/null; sleep 25
if [ "$(count "$to_desk")" -gt "$back" ]; then echo "ok    the desk started: back on air"; else echo "FAIL  the desk did not come back"; fail=1; fi
[ "$fail" = 0 ] && echo "test-stall PASS" || { echo "test-stall FAIL"; exit 1; }
