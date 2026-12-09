#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# The local proxy for the idle-vs-production memory gate, run after test-local.sh, which leaves
# the app running. It reads an idle snapshot, then loads every service for LOAD_S seconds:
# 3 tone publishers (a presenter and two guests; a caller's token needs consent, M3) through
# LiveKit and the desk, LISTENERS listeners through nginx and the listener process, an SSE
# client on the studio events, and CHAT_SOCKETS chat readers with posters (the chat's own load generator, through nginx on the
# station domain), repeated until the window ends. With SOURCE_ICE_PORT (test-local.sh's 27405) and
# SOURCES=1, a host's own studio too (1.1, ADR-0280): ffmpeg sends an MP3 source over Icecast to
# the ingest for the whole window, standing by at the desk, so the ingest, its decoding worker and
# the desk's source are in the figure. The peak is read through one file
# descriptor after a reset (cgroup v2). Test tones only. The real gate runs on a Cloudron.
#
# With REHEARSAL_LOAD=3 (the default; 0 is none) and the rehearsal studio on (test-local.sh's main
# run turns it on), the rehearsal studio is opened for a show of the gate's own and that many tone
# publishers rehearse in it for the whole window, through rehearsal invitations, so the rehearsal
# desk is in the figure beside the live one (1.3; the plan's pass mark: a peak of at most 1,500 MiB).
#
# With the app run by `VIDEO=true test-local.sh` and CAMERAS=1, each publisher also sends a
# 640x360, 20 fps VP8 camera (a moving test picture), as a browser would, so the desk decodes
# three cameras and encodes AV1 with SVT-AV1 (ADR-0227). The desk's CPU and the app's are read
# over the steady part of the load (after 30 s) from /proc and the cgroup, as a share of one core.
#
#   cargo build --release -p weavesignal-chat --bin weavesignal-chat-load   # once, for CHAT_LOAD
#   deploy/cloudron/memory-gate.sh
#
# Settings: LOAD_S=300 LISTENERS=50 CHAT_SOCKETS=1000 HTTP_PORT=27400 LISTEN_PORT=27401 CAMERAS=0
#   SOURCES=1 SOURCE_ICE_PORT=27405 REHEARSAL_LOAD=3
#   CHAT_LOAD=<repository>/target/release/weavesignal-chat-load  (missing: no chat load, said so)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
P=weavesignal-cloudron-local-app
L=weavesignal-cloudron-local-load
LOAD_S=${LOAD_S:-300}
LISTENERS=${LISTENERS:-50}
CAMERAS=${CAMERAS:-0}
CHAT_SOCKETS=${CHAT_SOCKETS:-1000}
SOURCES=${SOURCES:-1}
REHEARSAL_LOAD=${REHEARSAL_LOAD:-3}
SOURCE_ICE_PORT=${SOURCE_ICE_PORT:-27405}
HTTP_PORT=${HTTP_PORT:-27400}
LISTEN_PORT=${LISTEN_PORT:-27401}
DESK_IMAGE=${DESK_IMAGE:-localhost/weavesignal-desk-dev:m1}
CHAT_LOAD=${CHAT_LOAD:-$here/../../target/release/weavesignal-chat-load}
out=${OUT:-$here/.test-local/memory-gate}
rm -rf "$out"; mkdir -p "$out"
cg=/sys/fs/cgroup$(podman inspect -f '{{.State.CgroupPath}}' $P)
limit=$(cat "$cg/memory.max")
sec() { podman exec $P sh -c ". /app/data/secrets.env; printf %s \"\$$1\""; }
admin=$(sec CONTROL_ADMIN_TOKEN); lp=$(sec LISTENERS_PASSWORD)
rss() { podman exec $P sh -c 'ps -eo rss,args --sort=-rss | head -10 | cut -c1-80'; }

# Idle: the app as test-local.sh left it, at rest.
{
    echo "idle: current $(($(cat "$cg/memory.current") / 1048576)) MiB, peak since start $(($(cat "$cg/memory.peak") / 1048576)) MiB, limit $((limit / 1048576)) MiB"
    grep '^oom_kill ' "$cg/memory.events"
    rss
} > "$out/idle.txt"

python3 - "$cg" "$out/samples.tsv" "$LOAD_S" <<'PY' &
import os, sys, time
cg, path, load = sys.argv[1], sys.argv[2], int(sys.argv[3])
fd = os.open(f"{cg}/memory.peak", os.O_RDWR)
os.write(fd, b"reset")
end = time.time() + load + 40
with open(path, "w") as f:
    f.write("t\tcurrent_mib\tpeak_mib\n")
    t0 = time.time()
    while time.time() < end:
        cur = int(open(f"{cg}/memory.current").read())
        os.lseek(fd, 0, 0); peak = int(os.read(fd, 64))
        f.write(f"{time.time()-t0:.0f}\t{cur/2**20:.0f}\t{peak/2**20:.0f}\n"); f.flush()
        time.sleep(5)
PY
sampler=$!

tok() { curl -fsS -X POST "http://127.0.0.1:$HTTP_PORT/api/v1/room/tokens" -H "Authorization: Bearer $admin" \
  -H 'content-type: application/json' -d "{\"identity\":\"$1\",\"role\":\"$2\",\"subscribe\":false}" \
  | python3 -c 'import json,sys; print(json.load(sys.stdin)["token"])'; }
for spec in "eilidh:presenter:440" "morag:guest:1000" "fraser:guest:2500"; do
  IFS=: read -r id role f <<<"$spec"
  t=$(tok "$id" "$role")
  if [[ $CAMERAS == 1 ]]; then
    podman run -d --rm --name "$L-$id" --network container:$P "$DESK_IMAGE" \
      gst-launch-1.0 -q livekitwebrtcsink name=s stun-server=NULL video-caps=video/x-vp8 signaller::ws-url=ws://127.0.0.1:8002 \
        signaller::auth-token="$t" signaller::room-name=studio \
        audiotestsrc is-live=true wave=sine freq="$f" volume=0.3 samplesperbuffer=480 \
        ! audio/x-raw,format=S16LE,rate=48000,channels=2 ! queue ! s. \
        videotestsrc is-live=true pattern=ball ! video/x-raw,width=640,height=360,framerate=20/1 ! queue ! s. >/dev/null
  else
    podman run -d --rm --name "$L-$id" --network container:$P "$DESK_IMAGE" \
      gst-launch-1.0 -q audiotestsrc is-live=true wave=sine freq="$f" volume=0.3 ! audioconvert ! audioresample \
      ! livekitwebrtcsink stun-server=NULL signaller::ws-url=ws://127.0.0.1:8002 signaller::auth-token="$t" \
        signaller::room-name=studio >/dev/null
  fi
done
# The rehearsal studio (1.3): a show of the gate's own opened in it, and REHEARSAL_LOAD tone
# publishers through rehearsal invitations, in the rehearsal room for the whole window.
rehearsing=0
if (( REHEARSAL_LOAD > 0 )); then
  ra() { curl -fsS -X "$1" -H "Authorization: Bearer $admin" -H 'Content-Type: application/json' "http://127.0.0.1:$HTTP_PORT$2" ${3:+-d "$3"}; }
  if ra GET /api/v1/rehearsal | python3 -c 'import json,sys; sys.exit(0 if json.load(sys.stdin)["enabled"] else 1)'; then
    ra PUT /api/v1/shows/gate-rehearsal '{"name":"Gate Rehearsal","colour_slot":4}' >/dev/null
    ra PUT /api/v1/shows/gate-rehearsal/step '{"step":"full"}' >/dev/null   # a guest needs a seat
    lk=$(sec LIVEKIT_API_KEY); ls_=$(sec LIVEKIT_API_SECRET)
    ra POST /api/v1/rehearsal/open '{"show":"gate-rehearsal"}' >/dev/null
    for n in $(seq 1 "$REHEARSAL_LOAD"); do
      pass=$(ra POST /api/v1/invites "{\"role\":\"guest\",\"studio\":\"rehearsal\",\"show\":\"gate-rehearsal\"}" | python3 -c 'import json,sys; print(json.load(sys.stdin)["pass"])')
      # A page's token may subscribe, and a publishing sink whose token may subscribe sends no
      # media (M1): sign the page's claims again, publish-only, with the station's own secret.
      t=$(curl -fsS -X POST -H "Authorization: Bearer $pass" -H 'Content-Type: application/json' "http://127.0.0.1:$HTTP_PORT/api/v1/pass/token" -d '{}' \
        | python3 -c '
import base64, hashlib, hmac, json, sys
page = json.load(sys.stdin)["token"]
key, secret = sys.argv[1], sys.argv[2]
b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=")
claims = json.loads(base64.urlsafe_b64decode(page.split(".")[1] + "=" * 3))
assert claims["iss"] == key, "the page token is not signed by the station key"
claims["video"]["canSubscribe"] = False
head = b64(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
body = b64(json.dumps(claims).encode())
sig = b64(hmac.new(secret.encode(), head + b"." + body, hashlib.sha256).digest())
print((head + b"." + body + b"." + sig).decode())' "$lk" "$ls_")
      podman run -d --rm --name "$L-rehearse-$n" --network container:$P "$DESK_IMAGE" \
        gst-launch-1.0 -q audiotestsrc is-live=true wave=sine freq=$((1700 + 33 * n)) volume=0.3 ! audioconvert ! audioresample \
        ! livekitwebrtcsink stun-server=NULL signaller::ws-url=ws://127.0.0.1:8002 signaller::auth-token="$t" \
          signaller::room-name=studio-rehearsal >/dev/null
    done
    rehearsing=$REHEARSAL_LOAD
  else
    echo "no rehearsal load: the rehearsal studio is off (REHEARSAL=false)" > "$out/rehearsal.txt"
  fi
fi
# CPU over the steady part of the load: the desk's utime+stime from /proc, the app's from the cgroup.
desk_pid=$(podman exec $P supervisorctl -c /app/code/supervisord.conf pid desk)
tick=$(getconf CLK_TCK)
desk_cpu() { podman exec $P awk '{print $14 + $15}' "/proc/$desk_pid/stat"; }
app_cpu() { awk '/^usage_usec/ {print $2}' "$cg/cpu.stat"; }

curl -s -N --max-time "$LOAD_S" -H "Authorization: Bearer $admin" "http://127.0.0.1:$HTTP_PORT/api/v1/studio/events" -o "$out/sse.txt" &
# The listeners' load from the start: a mount sends a new source only once it holds 12 s of it (1.4).
. "$here/../../tests/lib/sound.sh"
sound_wait "http://127.0.0.1:$LISTEN_PORT/programme.opus" 30 -u "listener:$lp" || { echo "memory gate: the listener mount answered but sent no stream within 30 s" >&2; exit 1; }
for n in $(seq 1 "$LISTENERS"); do
  curl -s -u "listener:$lp" --max-time "$LOAD_S" "http://127.0.0.1:$LISTEN_PORT/programme.opus" -o "$out/l$n.opus" &
done
chat_runs=0
if [[ -x $CHAT_LOAD ]]; then
  ( end=$((SECONDS + LOAD_S - 90))
    while (( SECONDS < end )); do
      "$CHAT_LOAD" --base "http://127.0.0.1:$HTTP_PORT" --admin "$admin" --sockets "$CHAT_SOCKETS" \
        --slow 10 --reconnect 50 >> "$out/chat-load.txt" 2>&1 || echo "chat load run failed: $?" >> "$out/chat-load.txt"
    done ) &
  chat_runs=1
else
  echo "no chat load: $CHAT_LOAD is missing" > "$out/chat-load.txt"
fi
# A host's own studio (ADR-0280): a key for a show on air now, and an MP3 source over Icecast.
source_key=''
if [[ $SOURCES == 1 ]]; then
  a() { curl -fsS -X "$1" -H "Authorization: Bearer $admin" -H 'Content-Type: application/json' "http://127.0.0.1:$HTTP_PORT$2" ${3:+-d "$3"}; }
  air_at="$(TZ=Europe/London date -d "@$(( $(date +%s) - 600 ))" +%Y-%m-%dT%H:%M:%S%:z)[Europe/London]"
  a PUT /api/v1/shows/gate-source '{"name":"Gate Source","colour_slot":2}' >/dev/null
  a PUT /api/v1/shows/gate-source/step '{"step":"full"}' >/dev/null   # the load's guests stay welcome
  a PUT /api/v1/shows/gate-source/series/1 '{}' >/dev/null
  a GET /api/v1/shows/gate-source/series/1/episodes/1 >/dev/null 2>&1 || a POST /api/v1/shows/gate-source/series/1/episodes '{"count":1}' >/dev/null
  a PATCH /api/v1/shows/gate-source/series/1/episodes/1 "{\"air_at\":\"$air_at\",\"minutes\":$(( LOAD_S / 60 + 30 ))}" >/dev/null
  key=$(a POST /api/v1/shows/gate-source/keys '{"label":"Iona Stewart","hint":"icecast"}')
  source_key=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["key"]["key_id"])' "$key")
  pass=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["details"]["icecast"]["password"])' "$key")
  ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=660:sample_rate=44100:d=60" -ac 2 -c:a libmp3lame -b:a 128k "$out/source.mp3"
  sleep 6   # the ingest asks for its settings every 5 s
  timeout "$LOAD_S" ffmpeg -hide_banner -loglevel error -re -stream_loop -1 -i "$out/source.mp3" -c:a copy -content_type audio/mpeg -f mp3 \
    "icecast://source:$pass@127.0.0.1:$SOURCE_ICE_PORT/live" > "$out/source-ffmpeg.txt" 2>&1 &
fi
sleep 30   # every service loaded; then the CPU window starts
if [[ -n $source_key ]]; then
  curl -fsS -H "Authorization: Bearer $admin" "http://127.0.0.1:$HTTP_PORT/api/v1/sources" \
    | python3 -c 'import json,sys; s=[x for x in json.load(sys.stdin)["sources"] if x["key_id"]==sys.argv[1]]; print("host source:", (s[0]["state"], s[0]["way"], s[0]["format"]) if s else "not connected")' "$source_key" > "$out/source.txt"
fi
if (( rehearsing > 0 )); then
  r_pid=$(podman exec $P supervisorctl -c /app/code/supervisord.conf pid desk-rehearsal)
  curl -fsS -H "Authorization: Bearer $admin" "http://127.0.0.1:$HTTP_PORT/api/v1/rehearsal" \
    | python3 -c 'import json,sys; v=json.load(sys.stdin); print("rehearsal:", len([p for p in v["people"] if p["present"]]), "present of", sys.argv[1], "at the rehearsal desk")' "$rehearsing" > "$out/rehearsal.txt"
  podman exec $P sh -c "grep VmRSS /proc/$r_pid/status" | sed 's/^/rehearsal desk /' >> "$out/rehearsal.txt"
fi
cpu0_desk=$(desk_cpu); cpu0_app=$(app_cpu); t_cpu0=$(date +%s.%N)
sleep $((LOAD_S / 2 - 30))
rss > "$out/rss-mid.txt"
# shellcheck disable=SC2046  # one pid a word
wait $(jobs -p | grep -v "^$sampler$") 2>/dev/null || true
cpu1_desk=$(desk_cpu); cpu1_app=$(app_cpu); t_cpu1=$(date +%s.%N)
desk_threads=$(podman exec $P sh -c "ls /proc/$desk_pid/task | wc -l")
python3 - "$cpu0_desk" "$cpu1_desk" "$cpu0_app" "$cpu1_app" "$t_cpu0" "$t_cpu1" "$tick" "$desk_threads" "$CAMERAS" > "$out/cpu.txt" <<'PY'
import sys
d0, d1, a0, a1, t0, t1, tick, thr, cams = map(float, sys.argv[1:])
dt = t1 - t0
print(f"cpu over {dt:.0f} s of steady load, cameras {'on' if cams else 'off'}: "
      f"desk {100 * (d1 - d0) / tick / dt:.0f} % of one core ({thr:.0f} threads); "
      f"whole app {100 * (a1 - a0) / 1e6 / dt:.0f} % of one core")
PY
podman rm -f "$L-eilidh" "$L-morag" "$L-fraser" >/dev/null 2>&1 || true
if (( rehearsing > 0 )); then
  podman exec $P sh -c "grep VmRSS /proc/$r_pid/status" | sed 's/^/rehearsal desk at the end /' >> "$out/rehearsal.txt"
  for n in $(seq 1 "$rehearsing"); do podman rm -f "$L-rehearse-$n" >/dev/null 2>&1 || true; done
  curl -fsS -X POST -H "Authorization: Bearer $admin" "http://127.0.0.1:$HTTP_PORT/api/v1/rehearsal/end" >/dev/null || true
fi
[[ -z $source_key ]] || curl -fsS -X DELETE -H "Authorization: Bearer $admin" "http://127.0.0.1:$HTTP_PORT/api/v1/shows/gate-source/keys/$source_key" >/dev/null || true
wait $sampler || true
{ grep '^oom_kill ' "$cg/memory.events"; rss; } > "$out/after.txt"
peak=$(tail -1 "$out/samples.tsv" | cut -f3)
echo "loaded peak ${peak} MiB of $((limit / 1048576)) MiB ($((100 * peak * 1048576 / limit)) %); chat load runs: $(grep -c '^# weavesignal-chat load test' "$out/chat-load.txt" 2>/dev/null || echo 0) (enabled: $chat_runs)"
cat "$out/idle.txt" "$out/cpu.txt" "$out/source.txt" "$out/rehearsal.txt" 2>/dev/null; tail -3 "$out/samples.tsv"; cat "$out/rss-mid.txt" "$out/after.txt"
ls -la "$out"/l1.opus "$out/l$LISTENERS.opus" 2>/dev/null; wc -c < "$out/sse.txt"
