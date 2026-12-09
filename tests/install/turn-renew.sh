#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# `weavesignal.sh --renew-turn --if-idle` against a real LiveKit, which reads TURN over TLS's
# certificate once, when it starts. The certificate file is swapped under it, and:
#   - an older certificate than LiveKit's start: nothing is done;
#   - a newer one with somebody in a room: nothing is done, and LiveKit still offers the old one;
#   - a newer one with the desk on air, or the station not saying what is: nothing is done;
#   - (1.4) a newer one with a show on air by the schedule, or somebody on air at the desk, while
#     playout's source says automation (a quiet show): nothing is done;
#   - a newer one with only the desk there, off air: LiveKit is restarted and offers the new one;
#   - then nothing again; and when the station or LiveKit's API cannot be asked, it is left alone
#     and that fails. What is on air is a stand-in's answer: no desk and no control plane run here.
# First as a Quadlets station is run (the unit's container, systemctl a stub that restarts it),
# then as the Compose bundle is (the engine a stub that records `compose restart livekit`, with
# Docker's form of the start time), asking the same real LiveKit who is in it.
#
# Needs Podman, openssl, python3, curl and the LiveKit image. LiveKit runs on a network of its
# own with only its HTTP and TURN over TLS ports published, on loopback:
# $((base)) to $((base+2)), WEAVESIGNAL_TURN_TEST_PORT sets the base (default 28880); the
# container is named after WEAVESIGNAL_TEST_PREFIX. `just turn-renew-check`.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
# shellcheck source=tests/lib/ports.sh
. "$root/tests/lib/ports.sh"
script=${WEAVESIGNAL_SCRIPT:-$root/deploy/compose/weavesignal.sh}
run="$root/tests/install/run/turn-renew"
project=${WEAVESIGNAL_TEST_PREFIX:-weavesignal-m1}-turnrenew
lk=$project-livekit
base=${WEAVESIGNAL_TURN_TEST_PORT:-$(wsp 28880)}
ws_ports_check "$base" "$((base + 7))"
http=$base tls=$((base + 1)) control=$((base + 2))
image=$(sed -n 's|^    image: \(docker.io/livekit/livekit-server:.*\)$|\1|p' "$root/deploy/compose/compose.yaml")
domain=station.test
key=APIturnrenewtest
secret=turn-renew-test-only-secret-not-for-use-0000
rm -rf -- "$run"; mkdir -p "$run/bin" "$run/stub" "$run/data/caddy/certificates/local/$domain"
certs=$run/data/caddy/certificates/local/$domain
people=()
cleanup() {
  for p in "${people[@]}"; do kill "$p" 2>/dev/null || true; done
  [ -z "${station:-}" ] || kill "$station" 2>/dev/null || true
  [ -z "${KEEP:-}" ] || { echo "KEEP is set: $lk and $run are left; remove them by hand" >&2; return 0; }
  podman rm -f "$lk" >/dev/null 2>&1 || true
  rm -rf -- "$run"
}
trap cleanup EXIT
fail() { echo "FAIL  $*" >&2; [ ! -f "$run/out.txt" ] || sed 's/^/      | /' "$run/out.txt" >&2; exit 1; }
pass() { echo "pass  $*"; }

certificate() { # name: a new certificate in the proxy's place; prints its fingerprint
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 30 -subj "/CN=$domain" \
    -addext "subjectAltName=DNS:$domain" -keyout "$certs/$1.key" -out "$certs/$1.crt" >/dev/null 2>&1
  openssl x509 -in "$certs/$1.crt" -noout -fingerprint -sha256
  mv "$certs/$1.key" "$certs/$domain.key"; mv "$certs/$1.crt" "$certs/$domain.crt"
  chmod 644 "$certs/$domain.key" "$certs/$domain.crt"
}
offered() { # the fingerprint of what the TURN port offers now
  timeout 10 openssl s_client -connect "127.0.0.1:$tls" -servername "$domain" </dev/null 2>/dev/null \
    | openssl x509 -noout -fingerprint -sha256 2>/dev/null || true
}
started() { podman inspect --format '{{.State.StartedAt}}' "$lk"; }
wait_up() {
  local i
  for i in $(seq 1 60); do
    [ -n "$(offered)" ] && curl -fs -m 2 "http://127.0.0.1:$http/" >/dev/null 2>&1 && return 0
    sleep 0.5
  done
  podman logs --tail 30 "$lk" >&2; fail "LiveKit did not come up"
}

# Somebody in a room: the signalling connection alone, which LiveKit lists as a participant.
cat > "$run/join.py" <<'PY'
import base64, hashlib, hmac, json, os, socket, sys, time
port, key, secret, room, who = int(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()
now = int(time.time())
signed = ".".join(b64(json.dumps(x).encode()) for x in ({"alg": "HS256", "typ": "JWT"},
    {"iss": key, "sub": who, "name": who, "nbf": now - 60, "exp": now + 600, "video": {"roomJoin": True, "room": room}}))
token = signed + "." + b64(hmac.new(secret.encode(), signed.encode(), hashlib.sha256).digest())
s = socket.create_connection(("127.0.0.1", port), timeout=10)
s.sendall((f"GET /rtc?access_token={token}&protocol=9&auto_subscribe=0 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
           "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n"
           f"Sec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\n\r\n").encode())
head = s.recv(4096)
if b" 101 " not in head.split(b"\r\n", 1)[0]:
    sys.exit(f"join {who}: {head[:200]!r}")
print("joined", flush=True)
s.settimeout(None)
while s.recv(65536):
    pass
PY
cat > "$run/who.py" <<'WHOPY'
import base64, hashlib, hmac, json, sys, time, urllib.request
port, key, secret = sys.argv[1], sys.argv[2], sys.argv[3]
b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()
def ask(method, grant, body):
    now = int(time.time())
    signed = ".".join(b64(json.dumps(x).encode()) for x in ({"alg": "HS256", "typ": "JWT"}, {"iss": key, "nbf": now - 60, "exp": now + 60, "video": grant}))
    token = signed + "." + b64(hmac.new(secret.encode(), signed.encode(), hashlib.sha256).digest())
    r = urllib.request.Request(f"http://127.0.0.1:{port}/twirp/livekit.RoomService/{method}", json.dumps(body).encode(),
                               {"Authorization": "Bearer " + token, "Content-Type": "application/json"})
    with urllib.request.urlopen(r, timeout=10) as reply:
        return json.load(reply)
for room in ask("ListRooms", {"roomList": True}, {}).get("rooms", []):
    for p in ask("ListParticipants", {"roomAdmin": True, "room": room["name"]}, {"room": room["name"]}).get("participants", []):
        if p.get("state") != "DISCONNECTED":
            print(f"{room['name']}:{p.get('identity')}")
WHOPY
who() { python3 -I "$run/who.py" "$http" "$key" "$secret" | sort | tr '\n' ' '; } # whom LiveKit lists, "room:identity"
gone() { # identity: waits until LiveKit no longer lists it
  local i
  for i in $(seq 1 120); do [[ " $(who)" != *":$1 "* ]] && return 0; sleep 0.5; done
  fail "LiveKit still lists $1: $(who)"
}
join() { # room identity: in the background until killed
  python3 -I "$run/join.py" "$http" "$key" "$secret" "$1" "$2" > "$run/join-$2.log" 2>&1 &
  people+=($!)
  local i
  for i in $(seq 1 50); do grep -q joined "$run/join-$2.log" 2>/dev/null && return 0; sleep 0.2; done
  cat "$run/join-$2.log" >&2; fail "$2 could not join"
}

first=$(certificate first)
cat > "$run/livekit.yaml" <<YAML
port: 7880
rtc:
  udp_port: 7882
  node_ip: 127.0.0.1
  use_external_ip: false
turn:
  enabled: true
  domain: "$domain"
  tls_port: 5349
  udp_port: 0
  external_tls: false
  cert_file: /caddy-data/caddy/certificates/local/$domain/$domain.crt
  key_file: /caddy-data/caddy/certificates/local/$domain/$domain.key
YAML
cat > "$run/station.env" <<ENV
PUBLIC_DOMAIN=$domain
TURN_CERT_DIR=local
LIVEKIT_API_KEY=$key
LIVEKIT_API_SECRET=$secret
LIVEKIT_HTTP_PORT=$http
CONTROL_PORT=$control
CONTROL_ADMIN_TOKEN=turn-renew-test-only-station-key
ENV
# The control plane's stand-in: GET /api/v1/now-playing says what the file `on-air` holds, and
# GET /api/v1/studio (with the station key only) answers the file `studio`.
echo automation > "$run/on-air"
quiet='{"step": {"on_air": false, "show": null}, "sources": []}'
echo "$quiet" > "$run/studio"
python3 -I -c 'import http.server, json, sys
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/api/v1/studio":
            if self.headers.get("Authorization") != "Bearer turn-renew-test-only-station-key": return self.send_error(401)
            body = open(sys.argv[3]).read().encode()
        elif self.path == "/api/v1/now-playing":
            body = json.dumps({"on_air": open(sys.argv[2]).read().strip()}).encode()
        else: return self.send_error(404)
        self.send_response(200); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Answer).serve_forever()' "$control" "$run/on-air" "$run/studio" > "$run/station.log" 2>&1 & station=$!
for i in $(seq 1 50); do curl -fs -m 2 "http://127.0.0.1:$control/api/v1/now-playing" >/dev/null 2>&1 && break; sleep 0.1; [ "$i" = 50 ] && { cat "$run/station.log" >&2; echo "the stand-in did not start" >&2; exit 1; }; done
podman rm -f "$lk" >/dev/null 2>&1 || true
sleep 2   # the certificate is plainly older than LiveKit's start
podman run -d --name "$lk" --security-opt label=disable -p "127.0.0.1:$http:7880" -p "127.0.0.1:$tls:5349" \
  -v "$run/data:/caddy-data:ro" -v "$run/livekit.yaml:/etc/livekit.yaml:ro" -e "LIVEKIT_KEYS=$key: $secret" \
  "$image" --config /etc/livekit.yaml --bind 0.0.0.0 >/dev/null
wait_up
[ "$(offered)" = "$first" ] || fail "LiveKit does not offer the first certificate"

# --- as a Quadlets station ---------------------------------------------------------------------
calls="$run/calls.log"; : > "$calls"
cat > "$run/bin/systemctl" <<STUB
#!/usr/bin/env bash
echo "systemctl \$*" >> "$calls"
case "\$*" in
  "--user is-active --quiet $lk.service") [ "\$(podman inspect --format '{{.State.Running}}' "$lk" 2>/dev/null)" = true ] ;;
  "--user --job-mode=ignore-dependencies restart $lk.service") podman restart -t 5 "$lk" >/dev/null ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$run/bin/systemctl"
renew() { # expected-status words: runs --renew-turn --if-idle; the output in out.txt
  local rc=0
  PATH="$run/bin:$PATH" "$script" --renew-turn --if-idle --engine podman --project "$project" --env-file "$run/station.env" > "$run/out.txt" 2>&1 || rc=$?
  if [ "$1" = fails ]; then [ "$rc" != 0 ] || fail "it succeeded where it should have failed"
  else [ "$rc" = 0 ] || fail "it failed (exit $rc)"; fi
  grep -qF -- "$2" "$run/out.txt" || fail "it does not say '$2'"
}

at=$(started)
renew ok "nothing to do"
[ "$(started)" = "$at" ] || fail "LiveKit was restarted for a certificate older than its start"
pass "an older certificate: nothing done"

sleep 1.2
second=$(certificate second)
sleep 1
[ "$second" != "$first" ] && [ "$(offered)" = "$first" ] || fail "LiveKit read the new certificate by itself (then none of this is needed)"
pass "a swapped certificate: LiveKit still offers the old one"

join studio desk
join studio gregor
there=$(who)
[ "$there" = "studio:desk studio:gregor " ] || fail "LiveKit should list the desk and gregor, it lists: $there"
renew ok "somebody is in a room"
[ "$(started)" = "$at" ] && [ "$(offered)" = "$first" ] || fail "LiveKit was restarted with somebody in a room"
pass "a newer certificate and somebody in the room: left alone"
# A caller alone in a booth room counts too: gregor gone first, so that only isla can hold it back.
kill "${people[1]}" 2>/dev/null || true
gone gregor
join studio-booth-isla isla
there=$(who)
[[ " $there" == *" studio-booth-isla:isla "* && " $there" != *":gregor "* ]] || fail "LiveKit should list isla in her booth and not gregor: $there"
renew ok "somebody is in a room"
[ "$(started)" = "$at" ] || fail "somebody alone in another room did not hold the restart back"
pass "somebody alone in another room: left alone (listed: $there)"

kill "${people[2]}" 2>/dev/null || true
gone isla
# Only the desk's stand-in now, and it must be there at the moment of the restart.
[[ " $(who)" == *" studio:desk "* ]] || join studio desk
there=$(who)
[ "$there" = "studio:desk " ] || fail "LiveKit should list the desk alone, it lists: $there"
# The desk on air with every other room empty (a host in their own studio, carts): held back.
echo desk > "$run/on-air"
renew ok "the desk is on air"
echo unknown > "$run/on-air"
renew ok "the station does not say what is on air (unknown)"
[ "$(started)" = "$at" ] || fail "LiveKit was restarted with the desk on air, or not knowing"
pass "the desk on air, or not known: left alone"
# (1.4) Playout's source says automation, but the schedule has a show on air (a quiet host in
# their own studio, a pull), or somebody at the desk is on air: held back.
echo automation > "$run/on-air"
echo '{"step": {"on_air": true, "show": {"slug": "tea-break", "name": "Tea Break"}}, "sources": []}' > "$run/studio"
renew ok "a show is on air by the schedule (Tea Break)"
echo '{"step": {"on_air": false, "show": null}, "sources": [{"identity": "source-mrqstyz2", "on_air": true}]}' > "$run/studio"
renew ok "somebody at the desk is on air"
[ "$(started)" = "$at" ] || fail "LiveKit was restarted with a show on air by the schedule, or somebody on air at the desk"
echo "$quiet" > "$run/studio"
pass "a show on air by the schedule, or somebody on air at the desk, through a quiet programme: left alone"
echo fallback > "$run/on-air"
there=$(who)
[ "$there" = "studio:desk " ] || fail "LiveKit should still list the desk alone, it lists: $there"
: > "$calls"
renew ok "Restarted LiveKit: it read the proxy's newer certificate. The desk was not on air and nobody was in a room."
grep -qF "systemctl --user --job-mode=ignore-dependencies restart $lk.service" "$calls" || fail "the Quadlets unit alone was not what was restarted"
wait_up
[ "$(started)" != "$at" ] && [ "$(offered)" = "$second" ] || fail "after the restart LiveKit does not offer the new certificate"
pass "only the desk there (listed just before: $there): restarted, and the new certificate is offered"

at=$(started)
renew ok "nothing to do"
[ "$(started)" = "$at" ] || fail "restarted twice for one certificate"
pass "the next run: nothing done"

sleep 1.2; certificate third >/dev/null; sleep 1
sed -i "s/^LIVEKIT_HTTP_PORT=.*/LIVEKIT_HTTP_PORT=$((base + 7))/" "$run/station.env"
renew fails "could not ask the station what is on air and LiveKit who is in its rooms"
[ "$(started)" = "$at" ] || fail "restarted without knowing who is in the rooms"
pass "LiveKit's API not answering: left alone, and the run fails"
sed -i "s/^LIVEKIT_HTTP_PORT=.*/LIVEKIT_HTTP_PORT=$http/" "$run/station.env"
sed -i "s/^CONTROL_PORT=.*/CONTROL_PORT=$((base + 7))/" "$run/station.env"
renew fails "could not ask the station what is on air"
[ "$(started)" = "$at" ] || fail "restarted without knowing what is on air"
pass "the control plane not answering: left alone, and the run fails"
sed -i "s/^CONTROL_PORT=.*/CONTROL_PORT=$control/" "$run/station.env"

# --- as the Compose bundle: the engine a stub, the room question asked of the same LiveKit -------
real=$(command -v podman)
cat > "$run/stub/podman" <<STUB
#!/usr/bin/env bash
echo "podman \$*" >> "$calls"
case "\$*" in
  "compose version"*) echo "Docker Compose version v5" ;;
  compose*" ps -q livekit") echo c0ffee ;;
  "exec c0ffee stat -c %Y "*) cat "$run/stub/cert-time" ;;
  "inspect --format {{json .State.StartedAt}} c0ffee") printf '"%s"\n' "\$(cat "$run/stub/started")" ;;
  compose*" restart livekit") ;;
  *) exit 1 ;;
esac
STUB
chmod +x "$run/stub/podman"
compose_renew() { # certificate's time, LiveKit's start (Docker's form)
  : > "$calls"; echo "$1" > "$run/stub/cert-time"; echo "$2" > "$run/stub/started"
  PATH="$run/stub:$PATH" "$script" --renew-turn --if-idle --engine podman --project "$project" --env-file "$run/station.env" > "$run/out.txt" 2>&1 || fail "the Compose form failed"
}
restarted() { grep -qE '^podman compose .* -f public\.yaml restart livekit$' "$calls"; }
t=$(date -d 2026-11-20T10:00:00Z +%s)
compose_renew $((t - 60)) 2026-11-20T10:00:00.123456789Z; ! restarted || fail "Compose: restarted for an older certificate"
# The restart above emptied the rooms.
there=$(who)
[ -z "$there" ] || fail "the rooms should be empty after the restart: $there"
compose_renew $((t + 60)) 2026-11-20T10:00:00.123456789Z
restarted && grep -qF "nobody was in a room." "$run/out.txt" || fail "Compose: an empty room and a newer certificate did not restart LiveKit"
join studio desk
join studio eilidh
compose_renew $((t + 60)) 2026-11-20T11:00:00.5+01:00; ! restarted && grep -qF "somebody is in a room" "$run/out.txt" || fail "Compose: restarted with somebody in a room"
pass "the Compose bundle: compose restart livekit only for a newer certificate and empty rooms ($("$real" --version))"
echo "turn-renew: all passed"
