#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# Each listener mount holds about 12 s of the programme (1.4). icecast.server takes each of the listener
# process's streams in with a 12 s pre-buffer, so a listener hears the programme about 12 s after the
# listener process sends it, and a listener process that stalls for up to that long leaves no gap. In
# Liquidsoap 2.5.0-rc1 that held (WeaveSignal 1.3.4). In 2.5.0-rc2 a source client counted itself ready as
# soon as it held any data, so the hold was gone: a change reached the mounts 2.4-3.0 s after it was sent,
# and a 5 s stall of the sender reached every listener as a 3.6-5.8 s gap
# (tools/1.4/lB/hold in the project folder, 2026-11-30). The control plane counts on the hold
# (`studio.rs` DEFAULT_MOUNT_HOLD_MS, the delay the presenter is shown; `keyed.rs` MOUNT_LAG_MS). Our
# Liquidsoap image carries the fix (deploy/images/liquidsoap/patches/0002-*).
#
# The real playout/listeners.liq with every mount on (compat, compat_high, keyed), fed by a stand-in
# playout whose tone turns from 660 Hz to 1 kHz at a known moment; a listener on each of the five mounts
# from before that moment. For each mount, how long after the change the 1 kHz arrived (from the times
# the bytes arrived). It must be at least HOLD_MIN_S (8 s) and at most HOLD_MAX_S (25 s): about 12.5 s
# on MP3 and 14 s on Opus with the fix, and on rc1; 2.4-3.0 s without it (it fails then). Opus arrives
# in pieces of about 2 s, so its figure is good to about that.
#
# Ports below 32768 (25632 listeners and 25633 beside it, 25635 the feed); set LISTENERS_PORT and
# FEED_PORT to move them. About 2 minutes. Run it inside the stack lock:
#   flock ~/Code/WeaveSignal/tools/1.1.1/stack.lock tests/playout/run-hold.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
run="$here/run-hold"
# shellcheck source=tests/lib/ports.sh
. "$root/tests/lib/ports.sh"
PLAYOUT_DIR=${PLAYOUT_DIR:-$root/playout}
LISTENERS_PORT=${LISTENERS_PORT:-$(wsp 25632)}
FEED_PORT=${FEED_PORT:-$(wsp 25635)}
LIQ_IMAGE=${LIQ_IMAGE:-localhost/weavesignal-liquidsoap:2.5.0-rc2-ws3}
HOLD_MIN_S=${HOLD_MIN_S:-8}
HOLD_MAX_S=${HOLD_MAX_S:-25}
SOURCE_PASSWORD=hold-test-only
prefix=${WEAVESIGNAL_TEST_PREFIX:-p14}-hold
base="http://127.0.0.1:$LISTENERS_PORT"
MOUNTS="programme.opus programme.mp3 programme-high.mp3 programme-keyed.opus programme-keyed.mp3"

ws_ports_check "$LISTENERS_PORT" "$((LISTENERS_PORT + 1))" "$FEED_PORT" "$((FEED_PORT + 1))"
taken() { ss -H -ln "$1" "sport = :$2" | grep -q .; }
for p in "$LISTENERS_PORT" $((LISTENERS_PORT + 1)) "$FEED_PORT" $((FEED_PORT + 1)); do
  taken -t "$p" && { echo "port $p/tcp is in use; set another" >&2; exit 1; }
done

rm -rf "$run"; mkdir -p "$run/fallback" "$run/sock" "$run/cap"
ffmpeg -v error -f lavfi -i "sine=frequency=440:duration=20:sample_rate=48000" -ac 2 "$run/fallback/fallback-440.flac"

cat > "$run/listeners.json" <<JSON
{
  "listeners": { "bind": "127.0.0.1", "host": "127.0.0.1", "port": $LISTENERS_PORT, "mount": "programme.opus", "feed_port": $FEED_PORT, "feed_buffer_s": 0.5,
                 "compat": { "enabled": true, "mount": "programme.mp3", "bitrate": 128 },
                 "compat_high": { "enabled": true, "mount": "programme-high.mp3", "bitrate": 320 },
                 "keyed": { "enabled": true, "mount": "programme-keyed.opus", "compat_mount": "programme-keyed.mp3" },
                 "control_socket": "/sock/listeners.sock" },
  "fallback": { "dir": "/media/fallback" }
}
JSON
# Playout's two feeds, as weavesignal.liq sends them (PCM in WAV): 660 Hz, then 1 kHz once /r/switch exists.
cat > "$run/playout.liq" <<LIQ
on = {file.exists("/r/switch")}
s = add(normalize=false, [amplify({if on() then 0. else 0.3 end}, sine(660.)),
                          amplify({if on() then 0.3 else 0. end}, sine(1000.))])
output.icecast(id="feed", %wav(stereo = true, samplerate = 48000, header = true), format="audio/wav",
  host="127.0.0.1", port=$FEED_PORT, password="$SOURCE_PASSWORD", mount="feed", s)
output.icecast(id="feed_keyed", %wav(stereo = true, samplerate = 48000, header = true), format="audio/wav",
  host="127.0.0.1", port=$FEED_PORT, password="$SOURCE_PASSWORD", mount="feed_keyed", s)
LIQ

caps=()
cleanup() {
  for p in "${caps[@]}"; do kill "$p" 2>/dev/null || true; done
  for c in listeners playout; do
    podman logs "$prefix-$c" > "$run/$c.log" 2>&1 || true
    podman rm -f "$prefix-$c" >/dev/null 2>&1 || true
  done
}
trap cleanup EXIT
cleanup

common=(--network host --security-opt label=disable --user 0:0 --entrypoint /usr/bin/liquidsoap)
podman run -d --name "$prefix-listeners" "${common[@]}" -v "$run:/r:ro" -v "$PLAYOUT_DIR:/p:ro" -v "$run/sock:/sock" \
  -v "$run/fallback:/media/fallback:ro" \
  -e WEAVESIGNAL_PLAYOUT_DATA=/r/listeners.json -e "WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD=$SOURCE_PASSWORD" \
  "$LIQ_IMAGE" /p/listeners.liq >/dev/null
podman run -d --name "$prefix-playout" "${common[@]}" -v "$run:/r" "$LIQ_IMAGE" /r/playout.liq >/dev/null

code() { curl -s -o /dev/null --max-time 2 -w '%{http_code}' "$base/$1" || true; }
ok=0
for i in $(seq 1 180); do
  ok=1; st=""
  for m in $MOUNTS; do c=$(code "$m"); st="$st $m:$c"; [ "$c" = 200 ] || ok=0; done
  [ "$ok" = 1 ] && break
  sleep 0.5
done
[ "$ok" = 1 ] || { echo "FAIL  not every mount answered within 90 s:$st"; exit 1; }
echo "every mount answers; waiting 20 s for the programme to settle"
sleep 20

# A listener on each mount: the bytes, and when each read arrived.
for m in $MOUNTS; do
  python3 -I - "127.0.0.1" "$LISTENERS_PORT" "/$m" "$run/cap/$m" 40 <<'PY' &
import socket, sys, time
host, port, path, out, secs = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4], float(sys.argv[5])
end = time.time() + secs
s = socket.create_connection((host, port), timeout=5)
s.sendall(f"GET {path} HTTP/1.0\r\nHost: x\r\n\r\n".encode()); s.settimeout(1)
head = b""; body = open(out + ".bin", "wb"); tl = open(out + ".t", "w"); total = 0
while time.time() < end:
    try: b = s.recv(65536)
    except socket.timeout: continue
    if not b: break
    if head is not None:
        head += b
        if b"\r\n\r\n" not in head: continue
        b = head.split(b"\r\n\r\n", 1)[1]; head = None
    body.write(b); total += len(b); tl.write(f"{time.time():.3f} {total}\n")
PY
  caps+=($!)
done
sleep 10
switched=$(date +%s.%N); touch "$run/switch"
wait "${caps[@]}"; caps=()

fail=0
for m in $MOUNTS; do
  r=$(python3 -I - "$run/cap/$m" "$switched" <<'PY'
import subprocess, sys, math, struct
out, T = sys.argv[1], float(sys.argv[2])
pcm = subprocess.run(["ffmpeg", "-v", "error", "-i", out + ".bin", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"],
                     capture_output=True).stdout
n = len(pcm) // 2; x = struct.unpack(f"<{n}h", pcm[:2 * n]); W = 400
def g(seg, f):
    w = 2 * math.pi * f / 8000; s1 = s2 = 0.0
    for v in seg: s0 = v + 2 * math.cos(w) * s1 - s2; s2, s1 = s1, s0
    return s1 * s1 + s2 * s2 - 2 * math.cos(w) * s1 * s2
first = next((i for i in range(0, n - W, W) if g(x[i:i + W], 1000) > 4 * g(x[i:i + W], 660)
              and g(x[i:i + W], 1000) > 1e9), None)
rows = [tuple(map(float, l.split())) for l in open(out + ".t")]
if first is None or not rows: print("none"); sys.exit()
pos = first / n * rows[-1][1]
print(f"{next(t for t, b in rows if b >= pos) - T:.1f}")
PY
)
  if [ "$r" = none ]; then
    echo "FAIL  $m: the change never arrived within 30 s"; fail=1
  elif python3 -I -c "import sys; sys.exit(0 if $HOLD_MIN_S <= float('$r') <= $HOLD_MAX_S else 1)"; then
    echo "ok    $m: the change arrived $r s after the listener process sent it (at least $HOLD_MIN_S s)"
  else
    echo "FAIL  $m: the change arrived $r s after the listener process sent it (wanted $HOLD_MIN_S-$HOLD_MAX_S s)"; fail=1
  fi
done
[ "$fail" = 0 ] && echo "test-hold: every mount holds" || { echo "test-hold: FAILED"; exit 1; }
