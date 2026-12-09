#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# WeaveSignal on Cloudron: writes every service's settings from Cloudron's environment on every
# start (ports, domains, the database and mail can change between starts), checks them, then
# hands over to supervisord, which runs LiveKit, the listener process (icecast.server), playout,
# the control plane, the chat, the desk, the ingest and nginx as the cloudron user.
#
# Cloudron provides (when the administrator leaves the port or domain enabled):
#   CLOUDRON_APP_DOMAIN, CLOUDRON_APP_ORIGIN, CLOUDRON_POSTGRESQL_URL
#   CLOUDRON_MAIL_*      the sendmail addon: the chat's sign-in codes go out through it
#   LISTENERS_DOMAIN     the listener stream's domain (httpPorts, container port 8001)
#   ROOM_DOMAIN          LiveKit's signalling domain (httpPorts, container port 8002)
#   PUBLIC_DOMAIN        the public pages, the chat, feeds, cards and episodes (httpPorts, 8003)
#   LIVEKIT_MEDIA_PORT   udp, LiveKit's one media port (ADR-0023)
#   TURN_TLS_PORT        tcp, LiveKit's TURN over TLS (ADR-0059, ADR-0080, ADR-0106)
#   TURN_UDP_PORT        udp, LiveKit's TURN over UDP (off by default)
#   LIVEKIT_TCP_PORT     tcp, LiveKit's ICE over TCP (off by default)
#   SOURCE_ICECAST_PORT  tcp, the ingest's Icecast sources, hosts' own studios (1.1, off by default)
#   SOURCE_SRT_PORT      udp, the ingest's SRT sources (1.1, off by default)
#   SOURCE_WHIP_PORT     udp, the ingest's WHIP media from OBS (17d, off by default); the offer
#                        comes over HTTPS on PUBLIC_DOMAIN (/whip/), so WHIP needs that domain
# The public ports have no containerPort in the manifest, so the number inside the container is
# the number outside: LiveKit advertises the port it binds, and guests must reach that number.
#
# The station's own settings, which the administrator may edit, are in /app/data/weavesignal.env;
# generated secrets are in /app/data/secrets.env. The station's setup page (ADR-0237) keeps its
# answers in the database, and the stream password's in /app/data/setup.env (read below).
set -euo pipefail

log() { echo "weavesignal-start: $*"; }

run=/run/weavesignal
data=/app/data
mkdir -p "$run"/{home,gst,tls,nginx,hls} "$data"

# --- The station's settings: written once with every default, then the administrator's ------
if [[ ! -f $data/weavesignal.env ]]; then
    cat > "$data/weavesignal.env" <<'ENV'
# WeaveSignal settings. Restart the app after editing. Every port is a setting (ADR-0075); the
# public ports (media, TURN, ICE over TCP) are chosen in Cloudron's dashboard, not here.
STATION_NAME="This station"
ROOM_NAME=studio
# Listener stream access: "off" leaves the stream open but unlisted, as the Compose bundle does;
# "on" asks for the user `listener` and the password in secrets.env.
LISTENERS_AUTH=off
LISTENERS_MOUNT=programme.opus
# LiveKit's public IPv4 address for ICE candidates. Empty: the A record of this app's domain,
# read at every start; no STUN server is asked (ADR-0290). Set it to the server's public IPv4
# address where that is not the address guests reach: a name behind a proxy such as Cloudflare's,
# or a server behind NAT.
NODE_IP=
# Internal ports, on loopback inside the container (ADR-0075). Change only on a clash.
CONTROL_PORT=7310
LISTENERS_PORT=7312
SRT_INGEST_PORT=7313
LIVEKIT_HTTP_PORT=7880
LOG_LEVEL=info
ENV
fi
# Settings added after a station was installed are appended with their defaults, so the file
# keeps showing every setting; the administrator's own lines are never changed.
added=
setting() {   # name, default, comment
    if ! grep -q "^$1=" "$data/weavesignal.env"; then
        [[ -n $added ]] || { printf '\n# Added by a later package; edit as the lines above.\n' >> "$data/weavesignal.env"; added=1; }
        printf '# %s\n%s=%s\n' "$3" "$1" "$2" >> "$data/weavesignal.env"
    fi
}
setting CHAT_PORT 7311 "The chat's port, on loopback (ADR-0075)."
setting PLAYOUT_FEED_PORT 7315 "Playout's programme to the listener process, on loopback (it also takes the next port)."
setting STUN_SERVERS "" "STUN servers the station may ask (ADR-0290), host:port each, comma-separated, at most four; LiveKit, the desk and the join pages all use them. Empty, the default: no STUN server is contacted. A list of servers that answered is in the packages reference (STUN servers)."
setting CONGESTION_CONTROL gcc "How the desk's senders (each return, the programme picture) control congestion: gcc (the default; GStreamer's free implementation of Google's published algorithm), homegrown (GStreamer's own simple heuristic) or disabled. It looks only at the desk-to-room hop on this server. See the settings reference."
setting DESK_BUFFER_S 1.0 "Playout's cushion of the desk's sound, in seconds (1.4). Too little on a busy server and the desk drops from the air for an instant, which ends the live show and skips automation's next item; each second is a second more delay from the desk to listeners."
setting FEED_BUFFER_S 1.5 "The listener process's cushion of playout's feed, in seconds (ADR-0182). Each second is a second more listener delay; too little on a busy server and listeners hear the fallback for moments."
setting MAIL_MODE cloudron "The chat's sign-in codes: cloudron (Cloudron's mail, else the outbox), outbox (files in /app/data/chat-outbox), or off."
setting AVATAR_UPLOADS true "Chat avatars (ADR-0235): true lets a signed-in chatter upload a picture, held until staff approve it on the Screener tab; false leaves the shipped avatars only. It is the default until an admin uses the switch in Settings > Chat pictures, which then decides (ADR-0259)."
setting AVATARS_DIR /app/data/chat-avatars "Where chatters' uploaded pictures are kept: under /app/data, so they are in Cloudron's backups."
setting CHAT_ATTACHMENTS false "Pictures and documents in the chat (ADR-0262): true lets a trusted chatter attach a picture (PNG, JPEG, WebP) or a document (PDF, OpenDocument, Markdown, text), each held until staff or a moderator approve it, so staff will see every one: add a line to your risk assessment first. false, the default: words only. The studio's switch in Settings > Chat pictures decides once used."
setting ATTACHMENTS_DIR /app/data/chat-attachments "Where pictures and documents posted in the chat are kept: under /app/data, so they are in Cloudron's backups."
setting PUBLISHING_URL "" "The address cards and feeds print. Empty: https:// and the public domain, else the app's own address."
setting PUBLISHING_PLACE "" "Where the station is, printed on the show cards."
setting PUBLISHING_ZONE Europe/London "The station's time zone, for air times on cards and the series' weekly rule."
setting CONSENT_CONTACT "" "How a caller asks for their call to be taken down (an email address or a link), said in the consent words. Call-in stays closed until it is set."
setting CONSENT_TEXT "" "The consent words a caller agrees to (issue #26). Empty, the default: the shipped two sentences. {station}, {kept}, {contact} and {presenter} are filled in. Write them in double quotes, with \\\" for a quote and \\\$ for a dollar sign, e.g. CONSENT_TEXT=\"You'll be live with {presenter} on {station}, and we may keep your call {kept}. To have it taken down, contact {contact}.\" Changing them asks every caller to agree again."
setting PHONE_DEFAULT_VOICE alba "The phone line's consent words until the station records its own (17f; the line itself is not on Cloudron yet): alba, a Scottish woman's voice (the default), edinburgh, a man's voice from Edinburgh, or own, the station's own recording only. The station's own recording, once made, always plays instead."
setting SEARCH_LISTING false "Whether search engines may list the public pages, feeds and cards (ADR-0133): true or false. The studio, the invite page and the echo test are never listed."
setting DIRECTORY_LISTING false "Whether the stream asks internet radio directories to list it (ADR-0129): true or false."
setting COMPAT_STREAM false "The MP3 compatibility stream (ADR-0002) for players that do not take Opus, on the listener domain beside the Opus mount: true or false."
setting COMPAT_MOUNT programme.mp3 "The MP3 stream's mount."
setting COMPAT_BITRATE 128 "The MP3 stream's bitrate in kbit/s."
# --- 1.0.1: the Opus stream's rate (ADR-0233) and a second MP3 stream (ADR-0232) ---
setting OPUS_BITRATE 96 "The Opus stream's constant bit rate in kbit/s (ADR-0233): 64 to 256. Each listener costs this much bandwidth."
setting COMPAT_HIGH_STREAM false "A second MP3 stream (ADR-0232), at a higher rate for music, beside the first on the listener domain; the player offers each stream that is on: true or false."
setting COMPAT_HIGH_MOUNT programme-high.mp3 "The second MP3 stream's mount."
setting COMPAT_HIGH_BITRATE 320 "The second MP3 stream's bitrate in kbit/s (up to 2.5 times the bandwidth of 128 for each listener on it)."
# --- 1.3.4: the stream watchdog (ADR-0296 point 3) ---
setting LISTENERS_WATCHDOG true "Whether the listener process restarts itself when one of its own stream mounts is refused as already taken again and again (the dead-mount fault of 1.3.2 and 1.3.3): true or false. At most once every 30 minutes and three times a day; false only logs it."
# --- 1.0.1: the chat's hours (ADR-0234) ---
setting CHAT_HOURS always "When listeners may post in the chat (ADR-0234): always, or shows (while a scheduled episode is on air by the schedule, and the station's staff at any time; between shows the chat is read-only and the player says when the next show starts)."
setting PROCESSING true "Playout's slow gain control towards a loudness target, before the limiter (ADR-0044): true or false (the limiter stays)."
setting PROCESSING_TARGET_LUFS -16 "The gain control's loudness target, in LUFS (ADR-0044: -16, the internet-radio norm)."
# 0.9.0 moves the target from the old default, -23, to -16 (ADR-0044), once: a station still at
# -23 gets -16 and a marker line, so -23 set again afterwards is kept.
if grep -q '^PROCESSING_TARGET_LUFS=-23$' "$data/weavesignal.env" && ! grep -q '^# weavesignal: loudness default moved to -16' "$data/weavesignal.env"; then
    sed -i 's/^PROCESSING_TARGET_LUFS=-23$/PROCESSING_TARGET_LUFS=-16/' "$data/weavesignal.env"
    printf '# weavesignal: loudness default moved to -16 (0.9.0); set -23 here to keep the old level\n' >> "$data/weavesignal.env"
elif ! grep -q '^# weavesignal: loudness default moved to -16' "$data/weavesignal.env"; then
    printf '# weavesignal: loudness default moved to -16 (0.9.0); set -23 here to keep the old level\n' >> "$data/weavesignal.env"
fi
setting PROCESSING_MAX_GAIN_DB 6 "The most the gain control may raise the programme, in dB."
# --- 1.3.3: the carts' loudness. Written empty, never with a number: empty is the station's own
# default, which keeps a station from before 1.3.3 at -23 (a number here would move it). ---
setting CARTS_LOUDNESS_LUFS "" "The level, in LUFS, every cart's sound is brought to when it is loaded (1.3.3). Empty, the default: -16 for a station installed with 1.3.3 or later, -23 for one from an earlier release. A cart already on the wall keeps its level until its sound is loaded again."
setting DESK_FEED_PORT 7317 "Playout's programme back to the desk, the video's sound (ADR-0172), on loopback; used only with VIDEO=true."
# --- 1.1: hosts in their own studios (ADR-0280) ---
setting DESK_SOURCES_PORT 7318 "Hosts' own studios from the ingest to the desk (ADR-0280), on loopback. The public ports for hosts' software are chosen in Cloudron's dashboard."
setting INGEST_WHIP_PORT 7319 "WHIP's requests from the control plane to the ingest (17d), on loopback; WHIP's own UDP port is chosen in Cloudron's dashboard."
# --- cloudron-video (ADR-0227): the video path, off by default ---------------------------------
setting REHEARSAL false "The rehearsal studio (1.3): true or false. On, a second desk with no way to the air runs beside the live one, where a show's people rehearse and fire its carts before they move to the live studio on the same links. It opens no port of its own, and costs memory and CPU while people rehearse; under memory pressure it is stopped before anything else. Off, the default: the studio app says it is off here. Restart the app after changing it."
setting VIDEO false "The desk's video path (ADR-0009, ADR-0227): true or false. On, the desk takes guests' cameras, mixes the picture, encodes AV1 on the CPU with SVT-AV1 and writes CMAF HLS that the public domain serves at /hls/; the join pages offer a camera check. It costs memory and CPU (see the install guide); restart the app after changing it."
# --- icecast-out (ADR-0226): send the programme to another Icecast server ---------------------
setting ICECAST_OUT false "Send the programme to another Icecast server as a source, for a DJ's AzuraCast (ADR-0226): true or false. Needs the server below and its password in secrets.env (ICECAST_OUT_PASSWORD). The studio's Settings choose when it sends."
setting ICECAST_OUT_HOST "" "The other server's address, such as radio.example.org (no https://)."
setting ICECAST_OUT_PORT 8005 "Its port for sources. For AzuraCast: the Port under Connection Information on the station's Streamers/DJ Accounts page."
setting ICECAST_OUT_MOUNT / "The mount to send to. For AzuraCast: the Mount Name there, likely /"
setting ICECAST_OUT_USER source "The user name: for AzuraCast, the Streamer/DJ account's username."
setting ICECAST_OUT_TLS false "Connect over TLS (true or false). AzuraCast's DJ port is plain unless its administrator set it up otherwise."
setting ICECAST_OUT_BITRATE 128 "The MP3 bit rate sent, in kbit/s."
# --- rtmp-out (ADR-0230) ---
# RTMP out to Rumble, Odysee, PeerTube or any RTMP server: its destinations and stream keys are
# set in the studio app (Settings, RTMP out). It needs VIDEO=true; VIDEO_CANVAS is the desk's
# [video] canvas.
setting VIDEO_CANVAS "" "RTMP out (with video on): the picture composed; empty is 480p20; 720p30, 720p25 or 1080p30 lets RTMP send more."
setting RTMP_RUNG "" "RTMP out: the picture sent, at most the canvas; empty is the canvas."
setting RTMP_H264 openh264 "RTMP out's H.264 encoder: openh264 on the CPU (a Cloudron app has no GPU), auto or nvenc."
setting RTMP_VIDEO_KBPS 0 "RTMP out's H.264 bitrate in kbit/s; 0 is the picture's default (480p20: 700, 720p30: 2500)."
# --- 1.2: video's encoder (17e). A Cloudron app is given no GPU, so SVT-AV1 on the CPU encodes. ---
setting VIDEO_ENCODER svt "Video's AV1 encoder (with VIDEO=true): svt, SVT-AV1 on the CPU (the default: a Cloudron app has no GPU), or auto and nvenc, which find no NVIDIA card here and fall back to SVT-AV1, saying so in the log. The GPU route is Compose or the Quadlets on a server of your own (Use a GPU for video)."
# --- 1.1: the show, the rundown and steering (issue 5) ---
# Empty is the control plane's own default; station.toml, when it exists, replaces a whole section.
setting STUDIO_SHOW "" "The show the desk heads, as plain text. Empty: the desk says No show set."
setting STUDIO_PLAYER_ALLOWANCE_MS "" "What a listener's own player is taken to add, in ms: a whole number, added to the listener mount's fixed 12 s hold in the estimate the desk shows (ADR-0289). Empty: 3000."
setting STUDIO_LISTENER_DELAY_MS "" "The older way to set the mount's 12 s and the allowance as one figure, in ms, with the listener process's buffer's 0.5 s inside it (ADR-0103). Used only while the line above is empty. Empty: 13000."
setting STUDIO_RUNDOWN "" "What is coming up on the desk: TOML inline tables, comma-separated, in single quotes, e.g. '{ at = \"10:00\", title = \"News\", detail = \"hard post\", hard_post = true, key = \"F2\" }, { at = \"10:06\", title = \"Weather\" }'. Empty: none."
setting STUDIO_BANNED "" "Callers banned before: TOML inline tables as above, e.g. '{ identity = \"tavish\", date = \"2026-09-12\", reason = \"Abuse on air\" }'. Empty: none."
setting STEERING_EDGES "" "HLS content steering among your edges (ADR-0051): TOML inline tables, comma-separated, in single quotes, e.g. '{ pathway = \"edge-1\", host = \"edge-1.edges.example\", check_url = \"http://edge-1.edges.example/health\" }'. Empty: steering is off."
setting STEERING_TTL_S "" "Steering: how long a player keeps its manifest, in seconds. Empty: 300."
setting STEERING_CHECK_EVERY_S "" "Steering: each edge's health check, in seconds. Empty: 5."
setting STEERING_CHECK_TIMEOUT_MS "" "Steering: how long one health check may take, in ms. Empty: 2000."
setting STEERING_DOWN_AFTER "" "Steering: failed checks in a row before an edge leaves the order. Empty: 2."
setting STEERING_CLONE_FROM "" "Steering: the pathway the playlist declares, which edges with a host are cloned from. Empty: a dot (.)."
# shellcheck source=/dev/null
source "$data/weavesignal.env"
CHAT_PORT=${CHAT_PORT:-7311}
PLAYOUT_FEED_PORT=${PLAYOUT_FEED_PORT:-7315}
DESK_FEED_PORT=${DESK_FEED_PORT:-7317}
DESK_SOURCES_PORT=${DESK_SOURCES_PORT:-7318}
MAIL_MODE=${MAIL_MODE:-cloudron}
# Settings written into JSON and TOML as they are: a wrong value would stop both Liquidsoaps in
# a restart loop, so it stops the start here instead, with the setting named.
is_bool() { [[ ${!1} == true || ${!1} == false ]] || { log "$1=${!1} in weavesignal.env is not true or false"; exit 1; }; }
is_number() { [[ ${!1} =~ ^-?[0-9]+(\.[0-9]+)?$ ]] || { log "$1=${!1} in weavesignal.env is not a number"; exit 1; }; }
for b in SEARCH_LISTING DIRECTORY_LISTING COMPAT_STREAM COMPAT_HIGH_STREAM LISTENERS_WATCHDOG PROCESSING VIDEO REHEARSAL; do is_bool "$b"; done
for n in COMPAT_BITRATE PROCESSING_TARGET_LUFS PROCESSING_MAX_GAIN_DB DESK_FEED_PORT DESK_SOURCES_PORT FEED_BUFFER_S DESK_BUFFER_S; do is_number "$n"; done
# rtmp-out
is_number RTMP_VIDEO_KBPS
[[ $RTMP_H264 == openh264 || $RTMP_H264 == auto || $RTMP_H264 == nvenc ]] || { log "RTMP_H264=$RTMP_H264 in weavesignal.env is not openh264, auto or nvenc"; exit 1; }
[[ $VIDEO_ENCODER == svt || $VIDEO_ENCODER == auto || $VIDEO_ENCODER == nvenc ]] || { log "VIDEO_ENCODER=$VIDEO_ENCODER in weavesignal.env is not svt, auto or nvenc"; exit 1; }
# The desk refuses a picture it does not know and would restart in a loop, video on or off.
for r in VIDEO_CANVAS RTMP_RUNG; do
    [[ ${!r} =~ ^(|480p20|360p20|240p15|720p30|720p25|1080p30)$ ]] \
        || { log "$r=${!r} in weavesignal.env is not empty or one of 480p20, 360p20, 240p15, 720p30, 720p25, 1080p30"; exit 1; }
done
[[ $COMPAT_MOUNT =~ ^[A-Za-z0-9._-]+$ && $COMPAT_MOUNT != "$LISTENERS_MOUNT" ]] \
    || { log "COMPAT_MOUNT=$COMPAT_MOUNT is not a mount name (letters, digits, . _ -) other than LISTENERS_MOUNT"; exit 1; }
# The rates go into JSON and TOML as whole numbers; the listener process refuses an Opus rate
# outside 64 to 256 and would restart in a loop.
is_int_in() { [[ ${!1} =~ ^[0-9]+$ ]] && (( ${!1} >= $2 && ${!1} <= $3 )) || { log "$1=${!1} in weavesignal.env is not a whole number from $2 to $3"; exit 1; }; }
is_int_in OPUS_BITRATE 64 256
[[ $CHAT_HOURS == always || $CHAT_HOURS == shows ]] || { log "CHAT_HOURS=$CHAT_HOURS in weavesignal.env is not always or shows"; exit 1; }
is_int_in COMPAT_HIGH_BITRATE 32 320
[[ $COMPAT_HIGH_MOUNT =~ ^[A-Za-z0-9._-]+$ && $COMPAT_HIGH_MOUNT != "$LISTENERS_MOUNT" ]] \
    && [[ $COMPAT_HIGH_STREAM != true || $COMPAT_STREAM != true || $COMPAT_HIGH_MOUNT != "$COMPAT_MOUNT" ]] \
    || { log "COMPAT_HIGH_MOUNT=$COMPAT_HIGH_MOUNT is not a mount name (letters, digits, . _ -) other than LISTENERS_MOUNT and COMPAT_MOUNT"; exit 1; }
# --- STUN servers from Settings (ADR-0290) ---------------------------------------------------
# The studio's Settings may name the STUN servers (PUT /api/v1/setup/stun); the control plane
# writes the answer to setup.env (see the setup page's block below), and it applies here, at the
# next start, over weavesignal.env. Read as text, never sourced: the last STUN_SERVERS= line is
# taken only if every entry is host:port as the check below wants it and there are at most four;
# otherwise it is ignored and weavesignal.env decides, so a bad file never stops the station.
if [[ -f $data/setup.env ]] && grep -q '^STUN_SERVERS=' "$data/setup.env"; then
    v=$(sed -n 's/^STUN_SERVERS=//p' "$data/setup.env" | tail -n 1)
    ok=true
    IFS=',' read -ra stun_items <<< "$v"
    (( ${#stun_items[@]} <= 4 )) || ok=false
    for s in "${stun_items[@]}"; do
        if [[ ! $s =~ ^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*:[0-9]{1,5}$ ]] \
            || (( 10#${s##*:} < 1 || 10#${s##*:} > 65535 )); then
            ok=false
        fi
    done
    if [[ $ok == true ]]; then
        STUN_SERVERS=$v
    else
        log "setup.env: STUN_SERVERS is not up to four host:port entries; ignored"
    fi
fi
# STUN (ADR-0290): none unless the administrator names a server. The one setting is written as
# LiveKit's list, the desk's and the control plane's alike; the rule is weavesignal-proto's
# parse_stun_servers (host:port each, a DNS name or an IPv4 address, at most four).
stun_servers=
IFS=', ' read -ra stun_items <<< "${STUN_SERVERS:-}"
for s in "${stun_items[@]}"; do
    s=${s,,}
    if [[ ! $s =~ ^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*:[0-9]{1,5}$ ]] \
        || (( 10#${s##*:} < 1 || 10#${s##*:} > 65535 )); then
        log "STUN_SERVERS in weavesignal.env: '$s' is not host:port (a DNS name or an IPv4 address, a colon and a port, without stun:)"
        exit 1
    fi
    [[ ,$stun_servers, == *",$s,"* ]] || stun_servers+=${stun_servers:+,}$s
done
stun_commas=${stun_servers//[^,]/}
(( ${#stun_commas} < 4 )) || { log "STUN_SERVERS in weavesignal.env names more than four servers"; exit 1; }

# The desk's congestion control: gcc (the default), homegrown or disabled.
congestion_control=${CONGESTION_CONTROL:-gcc}
congestion_control=${congestion_control,,}
case $congestion_control in
    gcc|homegrown|disabled) ;;
    *) log "CONGESTION_CONTROL in weavesignal.env is '$congestion_control'; it must be gcc, homegrown or disabled"; exit 1 ;;
esac
[[ -z ${NODE_IP:-} || $NODE_IP =~ ^[0-9a-fA-F:.,]+$ ]] || { log "NODE_IP=$NODE_IP in weavesignal.env is not an IP address"; exit 1; }
# The phone line's shipped voice (17f): alba (the default), edinburgh or own.
phone_default_voice=${PHONE_DEFAULT_VOICE:-alba}
phone_default_voice=${phone_default_voice,,}
case $phone_default_voice in
    alba|edinburgh|own) ;;
    *) log "PHONE_DEFAULT_VOICE in weavesignal.env is '$phone_default_voice'; it must be alba, edinburgh or own"; exit 1 ;;
esac
# icecast-out: words that go into JSON as they are.
is_bool ICECAST_OUT; is_bool ICECAST_OUT_TLS
for n in ICECAST_OUT_PORT ICECAST_OUT_BITRATE; do is_number "$n"; done
for w in ICECAST_OUT_HOST ICECAST_OUT_MOUNT ICECAST_OUT_USER; do
    [[ ${!w} =~ ^[^\"\\[:space:]]*$ ]] || { log "$w in weavesignal.env holds a quote, a backslash or a space"; exit 1; }
done
# Liquidsoap reads these two as floats.
float() { [[ $1 == *.* ]] && echo "$1" || echo "$1.0"; }

# --- Secrets: generated on first start, kept in /app/data (backed up) ------------------------
rand() { openssl rand -hex "$1"; }
if [[ ! -f $data/secrets.env ]]; then
    log "first start: generating the station identifier and secrets"
    station_id=$(/app/code/bin/weavesignal-control sample-config | sed -n 's/^id = "\(.*\)"$/\1/p' | head -1)
    [[ -n $station_id ]] || { log "could not make a station identifier"; exit 1; }
    umask 077
    cat > "$data/secrets.env" <<ENV
# Generated on first start. STATION_ID is the station's identity for its whole life (ADR-0047).
STATION_ID=$station_id
LIVEKIT_API_KEY=weavesignal
LIVEKIT_API_SECRET=$(rand 32)
LISTENERS_SOURCE_PASSWORD=$(rand 24)
CONTROL_ADMIN_TOKEN=$(rand 32)
LISTENERS_PASSWORD=$(rand 12)
ENV
    umask 022
fi
# Secrets added after a station was installed, generated once and then kept. The two email keys
# key the hashes of chatters' and staff's email addresses (ADR-0125, ADR-0127), so a new key
# would find none of the accounts made under the old one: they live here, backed up with the
# database.
secret_setting() {   # name, comment
    if ! grep -q "^$1=" "$data/secrets.env"; then
        log "generating $1"
        (umask 077; printf '# %s\n%s=%s\n' "$2" "$1" "$(rand 32)" >> "$data/secrets.env")
    fi
}
secret_setting CHAT_EMAIL_KEY "Keys the hash of chatters' email addresses (0.8.0). Never change it: the chat would find no account made before."
secret_setting CONTROL_EMAIL_KEY "Keys the hash of staff email addresses for emailed sign-in codes (0.8.0). Never change it."
secret_setting CONTROL_TOKEN_KEY "Keys API tokens and webhook secrets (0.9.2, ADR-0202). Never change it: every token would be revoked."
secret_setting INGEST_TOKEN "The ingest's bearer for the control plane's internal routes (1.1, ADR-0280). Any new value works after a restart."
secret_setting DESK_SOURCES_PASSWORD "The password the ingest sends the desk with each host's source (1.1, ADR-0280). Any new value works after a restart."
# icecast-out (ADR-0226): the other server's password is the administrator's to type here; it
# is a secret, so it lives in this file (mode 0600), not in weavesignal.env.
if ! grep -q '^ICECAST_OUT_PASSWORD=' "$data/secrets.env"; then
    (umask 077; printf '# The password of the Icecast server the programme is sent to (ICECAST_OUT in weavesignal.env; ADR-0226). Type it after the = and restart the app.\nICECAST_OUT_PASSWORD=\n' >> "$data/secrets.env")
fi
# The generated secrets are hex, safe for the shell to read. ICECAST_OUT_PASSWORD is typed by
# hand and is someone else's password: it is taken as written (an & or a space sourced as shell
# stopped the start, and $$ became a process number), less one pair of quotes around it.
# shellcheck source=/dev/null
source <(grep -v '^ICECAST_OUT_PASSWORD=' "$data/secrets.env")
ICECAST_OUT_PASSWORD=$(sed -n 's/^ICECAST_OUT_PASSWORD=//p' "$data/secrets.env" | tail -n 1)
ICECAST_OUT_PASSWORD=${ICECAST_OUT_PASSWORD%$'\r'}
if [[ $ICECAST_OUT_PASSWORD =~ ^\"(.*)\"$ || $ICECAST_OUT_PASSWORD =~ ^\'(.*)\'$ ]]; then
    ICECAST_OUT_PASSWORD=${BASH_REMATCH[1]}
fi

# --- The station's setup page (ADR-0237): the stream password's answer ------------------------
# The page (served at /setup/ on the app's own domain, an admin's) keeps what it can in the
# database. The stream's password cannot live there: nginx, written below, enforces it. So the
# control plane writes the page's answer to setup.env, and it applies here, at the next start,
# over weavesignal.env and secrets.env. The file is written by a web service, so it is never
# sourced: the two keys are read as text and each is checked; anything else in it is ignored.
setup_env=$data/setup.env
if [[ -f $setup_env ]]; then
    v=$(sed -n 's/^LISTENERS_AUTH=//p' "$setup_env" | tail -n 1)
    if [[ $v == on || $v == off ]]; then
        LISTENERS_AUTH=$v
    elif [[ -n $v ]]; then
        log "setup.env: LISTENERS_AUTH is not on or off; ignored"
    fi
    v=$(sed -n 's/^LISTENERS_PASSWORD=//p' "$setup_env" | tail -n 1)
    if [[ $v =~ ^[A-Za-z0-9._~-]{8,64}$ ]]; then
        LISTENERS_PASSWORD=$v
    elif [[ -n $v ]]; then
        log "setup.env: LISTENERS_PASSWORD is not 8 to 64 letters, digits, . _ ~ or -; ignored"
    fi
fi
stream_auth=false; [[ ${LISTENERS_AUTH:-off} != on ]] || stream_auth=true

: "${CLOUDRON_APP_DOMAIN:?CLOUDRON_APP_DOMAIN is not set}"
: "${CLOUDRON_POSTGRESQL_URL:?the postgresql addon is missing}"
CLOUDRON_APP_ORIGIN=${CLOUDRON_APP_ORIGIN:-https://$CLOUDRON_APP_DOMAIN}
LISTENERS_DOMAIN=${LISTENERS_DOMAIN:-}
ROOM_DOMAIN=${ROOM_DOMAIN:-}
PUBLIC_DOMAIN=${PUBLIC_DOMAIN:-}
[[ -n $ROOM_DOMAIN ]] || log "ROOM_DOMAIN is not set: guests cannot reach LiveKit's signalling"
[[ -n $LISTENERS_DOMAIN ]] || log "LISTENERS_DOMAIN is not set: the listener stream is not published"

# --- The station's files, all under /app/data so they are backed up --------------------------
# carts: the media worker's FLAC (the control plane writes, the desk and playout read);
# library: the music library; fallback: files played while playout or the desk is away;
# recordings: retention's directory, the listener process's legal logger in logger/;
# show-cards and episodes: M8's cards and episode files; chat-outbox: sign-in codes as files.
mkdir -p "$data"/{carts,library,fallback,recordings/logger,show-cards,episodes,chat-outbox}
# Chatters' uploaded pictures (ADR-0235); the root is read-only, so anywhere else fails.
case $AVATARS_DIR in /app/data/*) ;; *) log "AVATARS_DIR=$AVATARS_DIR is outside /app/data (not writable, not backed up): using /app/data/chat-avatars"; AVATARS_DIR=/app/data/chat-avatars ;; esac
mkdir -p "$AVATARS_DIR"
# Pictures and documents posted in the chat (ADR-0262), likewise.
case $ATTACHMENTS_DIR in /app/data/*) ;; *) log "ATTACHMENTS_DIR=$ATTACHMENTS_DIR is outside /app/data (not writable, not backed up): using /app/data/chat-attachments"; ATTACHMENTS_DIR=/app/data/chat-attachments ;; esac
mkdir -p "$ATTACHMENTS_DIR"

# --- The public address cards and feeds print (ADR-0056) -------------------------------------
# The public domain sits outside Cloudron's login, which a podcast app or a card's reader
# cannot pass; the app's own domain is behind it when the station uses Cloudron's users.
if [[ -n ${PUBLISHING_URL:-} ]]; then
    public_url=$PUBLISHING_URL
elif [[ -n $PUBLIC_DOMAIN ]]; then
    public_url=https://$PUBLIC_DOMAIN
else
    public_url=$CLOUDRON_APP_ORIGIN
    log "PUBLIC_DOMAIN is not set: cards and feeds print $public_url, which may be behind Cloudron's login"
fi
# Listen in the studio (1.5): an audio element cannot pass Cloudron's login, so the station gives
# its listening tickets as whole addresses on the public domain, which passes those two routes
# with a ticket only (nginx below). Only when the public address is this app's public domain.
listen_public=false
if [[ -n $PUBLIC_DOMAIN && ${public_url%/} == "https://$PUBLIC_DOMAIN" ]]; then
    listen_public=true
else
    log "Listen in the studio uses the app's own domain: an audio element cannot pass Cloudron's login there (set the public domain, and leave PUBLISHING_URL empty or at it)"
fi

# --- Public ports: present only when the administrator enabled them --------------------------
LIVEKIT_MEDIA_PORT=${LIVEKIT_MEDIA_PORT:-}
LIVEKIT_TCP_PORT=${LIVEKIT_TCP_PORT:-}
TURN_TLS_PORT=${TURN_TLS_PORT:-}
TURN_UDP_PORT=${TURN_UDP_PORT:-}
# Hosts' own studios (1.1, ADR-0280): off unless enabled in the dashboard; the ingest listens on
# an enabled one only while a show key exists. Disabled is 0 to the control plane: that way is off.
SOURCE_ICECAST_PORT=${SOURCE_ICECAST_PORT:-}
SOURCE_SRT_PORT=${SOURCE_SRT_PORT:-}
SOURCE_WHIP_PORT=${SOURCE_WHIP_PORT:-}
if [[ -n $SOURCE_WHIP_PORT && -z $PUBLIC_DOMAIN ]]; then
    log "WARNING: SOURCE_WHIP_PORT is enabled but the public domain is not: OBS posts its WHIP offer to https://<public domain>/whip/, so WHIP cannot be reached. Enable the public domain in the app's Location settings."
fi
# The bridge (Phase 17g): the studio app's WebSocket reaches the ingest on this loopback port
# through the public domain's nginx (no Cloudron port: it rides 443). VBAN is never offered on
# Cloudron (no [kit] here, and the control plane refuses it whenever CLOUDRON is set).
SOURCE_BRIDGE_PORT=7320
if [[ -z $LIVEKIT_MEDIA_PORT ]]; then
    log "LIVEKIT_MEDIA_PORT is disabled: media only through TURN"
fi

# TURN over TLS needs the app's certificate (the tls addon). The key is root's; copy it while
# still root, for the cloudron user, into /run so it never enters a backup.
turn_tls=$TURN_TLS_PORT
if [[ -n $turn_tls ]]; then
    if [[ -r /etc/certs/tls_cert.pem && -r /etc/certs/tls_key.pem ]]; then
        install -m 0644 -o cloudron -g cloudron /etc/certs/tls_cert.pem "$run/tls/cert.pem"
        install -m 0640 -o cloudron -g cloudron /etc/certs/tls_key.pem "$run/tls/key.pem"
    else
        log "no certificate in /etc/certs: TURN over TLS is off"
        turn_tls=
    fi
fi

# --- LiveKit ----------------------------------------------------------------------------------
# Its public address, the one in its ICE candidates (ADR-0290): NODE_IP; else the A record of this
# app's own domain, read now; no STUN server is asked. IPv4 only: LiveKit's TURN relays from it.
a_record() {   # name: its first IPv4 address, not a loopback or link-local one (a hosts-file entry)
    local ip _
    while read -r ip _; do
        [[ $ip =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ && ! $ip =~ ^(0|127)\. && ! $ip =~ ^169\.254\. ]] && { echo "$ip"; return 0; }
    done < <(timeout 5 getent ahostsv4 "$1" 2>/dev/null)
    return 1
}
node_ip=${NODE_IP:-}; node_from=NODE_IP
# The last address the name gave. DNS may not be up yet when a server restarts, and without this a
# moment's failure would leave calls from outside broken until the app's next restart.
last_node_ip=$data/livekit-node-ip
if [[ -z $node_ip ]]; then
    for attempt in 1 2 3; do
        for name in "${ROOM_DOMAIN:-}" "$CLOUDRON_APP_DOMAIN"; do
            [[ -n $name ]] || continue
            if node_ip=$(a_record "$name"); then node_from="the A record of $name"; break; fi
            node_ip=
        done
        [[ -n $node_ip ]] && break
        (( attempt == 3 )) || sleep 2
    done
    if [[ -n $node_ip ]]; then
        echo "$node_ip" > "$last_node_ip" || log "WARNING: could not keep LiveKit's address in $last_node_ip"
    elif [[ -r $last_node_ip ]] && read -r kept < "$last_node_ip" && [[ $kept =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        node_ip=$kept; node_from="the last address the name gave"
        log "WARNING: ${ROOM_DOMAIN:-$CLOUDRON_APP_DOMAIN} gave no IPv4 address at this start, so LiveKit keeps the last one it had, $node_ip. If the server's address has changed, calls from outside will not connect until the name answers and the app restarts."
    fi
fi
if [[ -z $node_ip ]]; then
    # The stream, the chat and the studio need none of this, so the app starts without it: calls
    # from outside cannot connect until the address is known, and the desk, on this machine, can.
    log "WARNING: no IPv4 address for LiveKit: ${ROOM_DOMAIN:-$CLOUDRON_APP_DOMAIN} has no A record this app can read. Calls from outside will not connect. Give the name an A record, or set NODE_IP in weavesignal.env to the server's public IPv4 address, and restart the app."
    node_ip=127.0.0.1; node_from="none found; loopback"
elif [[ $node_from != NODE_IP && $node_ip =~ ^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.|100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.) ]]; then
    log "WARNING: LiveKit's address $node_ip ($node_from) is a private one: guests outside reach it only if this server forwards it. If the server's public address differs (a name behind a proxy, or NAT), set NODE_IP in weavesignal.env."
fi
log "LiveKit's public address is $node_ip ($node_from); STUN servers: ${stun_servers:-none}"
{
    echo "# Written by start.sh on every start; edit /app/data/weavesignal.env instead."
    echo "port: $LIVEKIT_HTTP_PORT"
    echo 'bind_addresses: ["127.0.0.1"]'
    echo "rtc:"
    echo "  udp_port: ${LIVEKIT_MEDIA_PORT:-0}"
    echo "  tcp_port: ${LIVEKIT_TCP_PORT:-0}"
    # Always an address of its own and never `use_external_ip`: LiveKit then asks no STUN server
    # for it (with it set, even beside a node_ip, it asks Twilio's and Google's), and with no
    # node_ip it gives its own connections Google's by default (ADR-0290).
    echo "  use_external_ip: false"
    echo "  node_ip: $node_ip"
    # What LiveKit tells browsers to ask. Empty, it tells them Twilio's and Google's unless UDP
    # TURN is on; the pages drop every one the station did not name.
    echo "  stun_servers: [$stun_servers]"
    if [[ -n $turn_tls || -n $TURN_UDP_PORT ]]; then
        echo "turn:"
        echo "  enabled: true"
        echo "  domain: $CLOUDRON_APP_DOMAIN"
        if [[ -n $turn_tls ]]; then
            echo "  tls_port: $turn_tls"
            echo "  cert_file: $run/tls/cert.pem"
            echo "  key_file: $run/tls/key.pem"
        fi
        [[ -z $TURN_UDP_PORT ]] || echo "  udp_port: $TURN_UDP_PORT"
    fi
    # With video on, the room offers what the desk decodes and the pages publish (0004 §4):
    # Opus, and VP8, VP9 and AV1 for cameras; no H.264 or H.265 (ADR-0227, as the Compose bundle).
    if [[ $VIDEO == true ]]; then
        echo "room:"
        echo "  enabled_codecs:"
        echo "    - mime: audio/opus"
        echo "    - mime: audio/red"
        echo "    - mime: video/vp8"
        echo "    - mime: video/vp9"
        echo "    - mime: video/av1"
    fi
    echo "logging:"
    echo "  level: $LOG_LEVEL"
    echo "  json: true"
} > "$run/livekit.yaml"

# --- Playout and the listener process (one data file, read by the two fixed scripts) ---------
# Playout takes the desk's programme over SRT and sends it, as PCM in WAV, to the listener
# process on the feed port; the listener process holds the mount, its own fallback and the
# legal logger (M4). Both ports, and icecast.server's /status.json, stay on loopback. Both play
# the default loop shipped in the image while the fallback folder holds nothing (ADR-0130).
# The desk feed (playout back to the desk, ADR-0172) is for video: enabled with VIDEO=true; its
# port stays in the registry either way so check-ports knows it.
cat > "$run/playout.json" <<JSON
{
  "station_id": "$STATION_ID",
  "srt": { "host": "127.0.0.1", "port": $SRT_INGEST_PORT, "buffer_s": $(float "$DESK_BUFFER_S") },
  "listeners": { "bind": "127.0.0.1", "host": "127.0.0.1", "port": $LISTENERS_PORT, "mount": "$LISTENERS_MOUNT", "feed_port": $PLAYOUT_FEED_PORT, "feed_buffer_s": $FEED_BUFFER_S, "directory": $DIRECTORY_LISTING, "bitrate": $OPUS_BITRATE, "compat": { "enabled": $COMPAT_STREAM, "mount": "$COMPAT_MOUNT", "bitrate": $COMPAT_BITRATE }, "compat_high": { "enabled": $COMPAT_HIGH_STREAM, "mount": "$COMPAT_HIGH_MOUNT", "bitrate": $COMPAT_HIGH_BITRATE }, "keyed": { "enabled": true, "mount": "programme-keyed.opus", "compat_mount": "programme-keyed.mp3" }, "watchdog": { "enabled": $LISTENERS_WATCHDOG }, "control_socket": "$run/listeners.sock" },
  "desk_feed": { "host": "127.0.0.1", "port": $DESK_FEED_PORT, "enabled": $VIDEO },
  "control_socket": "$run/playout.sock",
  "carts": { "dir": "$data/carts" },
  "library": { "dir": "$data/library" },
  "fallback": { "dir": "$data/fallback", "default_file": "/app/code/default-loop/default-loop.flac" },
  "processing": { "enabled": $PROCESSING, "target_lufs": $(float "$PROCESSING_TARGET_LUFS"), "max_gain_db": $(float "$PROCESSING_MAX_GAIN_DB") },
  "icecast_out": { "enabled": $ICECAST_OUT, "host": "$ICECAST_OUT_HOST", "port": $ICECAST_OUT_PORT, "mount": "$ICECAST_OUT_MOUNT", "user": "$ICECAST_OUT_USER", "tls": $ICECAST_OUT_TLS, "bitrate": $ICECAST_OUT_BITRATE, "name": "WeaveSignal" },
  "logger": { "dir": "$data/recordings/logger" },
  "keyed": { "enabled": true, "window_file": "$run/keyed-window", "lead_s": 0.2, "hold_s": 0.2 }
}
JSON

# --- The desk -----------------------------------------------------------------------------------
cat > "$run/desk.toml" <<TOML
# Written by start.sh on every start.
[livekit]
url = "ws://127.0.0.1:$LIVEKIT_HTTP_PORT"
api_key = "$LIVEKIT_API_KEY"
room = "$ROOM_NAME"
# The desk asks no STUN server unless the station names one (ADR-0290).
stun_servers = "$stun_servers"

# How the desk's senders control congestion (CONGESTION_CONTROL in weavesignal.env).
[desk]
congestion_control = "$congestion_control"

[programme]
srt_bind = "127.0.0.1"
srt_port = $SRT_INGEST_PORT

[control]
socket = "$run/desk.sock"

# The cart files the media worker wrote: the desk decodes and plays them (ADR-0117).
[carts]
dir = "$data/carts"

# Hosts' own studios (ADR-0280): the ingest hands each source standing by to the desk here, on
# loopback, with WEAVESIGNAL_DESK_SOURCES_PASSWORD.
[sources]
port = $DESK_SOURCES_PORT
TOML
# cloudron-video (ADR-0227): the video path, with the Compose bundle's defaults (the 480p20 rung,
# SVT-AV1, 2 s segments). The HLS is written under /run, which is never backed up, and served
# by the control plane (`join.hls_dir`) at /hls/. The slate's picture is the control plane's
# `video.still_file`, a file the desk watches.
station_toml=${STATION_NAME//\\/\\\\}
station_toml=${station_toml//\"/\\\"}
cat >> "$run/desk.toml" <<TOML

[video]
enabled = $VIDEO
# A Cloudron app has no GPU: SVT-AV1 on the CPU, whatever VIDEO_ENCODER asks (the desk falls back).
encoder = "$VIDEO_ENCODER"
station = "$station_toml"
still_file = "$data/carts/stills/slate.png"
canvas = "$VIDEO_CANVAS"

[video.hls]
dir = "$run/hls"

# Playout's output back to the desk: the video's sound while nobody is live (ADR-0172).
[video.playout_feed]
enabled = $VIDEO
port = $DESK_FEED_PORT

# rtmp-out: RTMP out's picture and H.264 encoder (ADR-0230); read only with video on.

[video.rtmp]
rung = "$RTMP_RUNG"

[video.rtmp.compatible]
h264 = "$RTMP_H264"
video_kbps = $RTMP_VIDEO_KBPS
TOML

# --- The rehearsal desk (1.3) -------------------------------------------------------------------
# The same desk in rehearsal mode: it mixes the rehearsal room with no way to the air, so it has
# no [programme], no [video] and no [sources] (it refuses to start with either on) and opens no
# port. Written whether or not REHEARSAL is on; supervisord starts it only when it is.
cat > "$run/desk-rehearsal.toml" <<TOML
# Written by start.sh on every start.
[livekit]
url = "ws://127.0.0.1:$LIVEKIT_HTTP_PORT"
api_key = "$LIVEKIT_API_KEY"
room = "$ROOM_NAME-rehearsal"
stun_servers = "$stun_servers"

# No way to the air: no programme output, no video, no sources, no VBAN.
[desk]
mode = "rehearsal"
identity = "desk-rehearsal"
realtime = false
workers = 2
congestion_control = "$congestion_control"

[control]
socket = "$run/desk-rehearsal.sock"

[carts]
dir = "$data/carts"
TOML

# --- The control plane ------------------------------------------------------------------------
# Disabled public ports keep their defaults in the registry: nothing listens on them.
stream_url=
[[ -z $LISTENERS_DOMAIN ]] || stream_url="https://$LISTENERS_DOMAIN/$LISTENERS_MOUNT"
# The takedown contact, as a TOML string: backslashes and quotes escaped.
consent_contact=${CONSENT_CONTACT:-}
consent_contact=${consent_contact//\\/\\\\}
consent_contact=${consent_contact//\"/\\\"}
# --- The consent words (issue #26) ---
# The station's own words as a TOML line in [join], or no line (the default words) when
# CONSENT_TEXT is empty or blank. Backslashes, quotes, tabs and line breaks are escaped; any
# other control character stops the start here, as the control plane would refuse the file.
consent_text_line=
if [[ ${CONSENT_TEXT:-} == *[![:space:]]* ]]; then
    consent_text=${CONSENT_TEXT//\\/\\\\}
    consent_text=${consent_text//\"/\\\"}
    consent_text=${consent_text//$'\n'/\\n}
    consent_text=${consent_text//$'\r'/\\r}
    consent_text=${consent_text//$'\t'/\\t}
    [[ $consent_text != *[[:cntrl:]]* ]] \
        || { log "CONSENT_TEXT in weavesignal.env holds a control character; write the words as text"; exit 1; }
    consent_text_line="consent_text = \"$consent_text\""
fi
cat > "$run/control.toml" <<TOML
# Written by start.sh on every start.
[station]
id = "$STATION_ID"
name = "$STATION_NAME"

[listen]
internal = "127.0.0.1"

[ports]
control = $CONTROL_PORT
chat = $CHAT_PORT
listeners = $LISTENERS_PORT
srt_ingest = $SRT_INGEST_PORT
playout_feed = $PLAYOUT_FEED_PORT
desk_feed = $DESK_FEED_PORT
desk_sources = $DESK_SOURCES_PORT
ingest_whip = $INGEST_WHIP_PORT
livekit_http = $LIVEKIT_HTTP_PORT
livekit_media = ${LIVEKIT_MEDIA_PORT:-7882}
livekit_tcp = ${LIVEKIT_TCP_PORT:-7881}
turn_udp = ${TURN_UDP_PORT:-3478}
turn_tls = ${TURN_TLS_PORT:-15349}
# Hosts' own studios: the dashboard's ports, which the station's rules cannot change; 0 is off.
source_icecast = ${SOURCE_ICECAST_PORT:-0}
source_srt = ${SOURCE_SRT_PORT:-0}
source_whip = ${SOURCE_WHIP_PORT:-0}
source_bridge = $SOURCE_BRIDGE_PORT

[room]
public_url = "wss://${ROOM_DOMAIN:-$CLOUDRON_APP_DOMAIN}"
api_key = "$LIVEKIT_API_KEY"
api_url = "http://127.0.0.1:$LIVEKIT_HTTP_PORT"
name = "$ROOM_NAME"

[desk]
socket = "$run/desk.sock"

[playout]
socket = "$run/playout.sock"
listeners_socket = "$run/listeners.sock"
library_dir = "$data/library"
# Cloudron's own proxy refuses any upload over 100 MiB (413, before the app's login) and gives up
# on one the station has not answered within about a minute (1.5 candidate on the test station,
# 2026-12-06, tools/1.5/logs-T). 99 MB keeps the station's own refusal, in its own words, ahead of it.
library_max_upload_mb = 99

[carts]
media_dir = "$data/carts"
demo_pack = "/app/code/carts-demo"

# The slate's picture (ADR-0010, ADR-0200): the control plane writes it where the desk looks.
# Under /app/data, not the image's default under /var/lib, which the read-only root lacks.
[video]
still_file = "$data/carts/stills/slate.png"

# nginx serves the pages from /app/code/www; listed is whether search engines may list the public
# address (ADR-0133), for the control plane's own answers (feeds, cards). nginx says the same of
# the pages.
[web]
listed = $SEARCH_LISTING

# The setup page's one answer that is not in the database (ADR-0237): see setup.env above.
[setup]
overrides_file = "$setup_env"
stream_auth = $stream_auth

[join]
hls_dir = "$run/hls"
stream_url = "$stream_url"
# The player offers the Opus stream and each MP3 stream that is on (ADR-0232, ADR-0233).
stream_kbps = $OPUS_BITRATE
mp3 = [
  { enabled = $COMPAT_STREAM, mount = "$COMPAT_MOUNT", kbps = $COMPAT_BITRATE },
  { enabled = $COMPAT_HIGH_STREAM, mount = "$COMPAT_HIGH_MOUNT", kbps = $COMPAT_HIGH_BITRATE },
]
consent_contact = "$consent_contact"
$consent_text_line
# The STUN servers the join pages may ask (ADR-0290); none unless named.
stun_servers = "$stun_servers"
# nginx in this container resolves the client from Cloudron's X-Forwarded-For (the rightmost
# address that is not private) and sends each service that one address only, so it does not
# matter whether a service reads the header's first entry or its last.
forwarded_for = true

[publishing]
public_url = "$public_url"
listen_public = $listen_public
place = "${PUBLISHING_PLACE:-}"
zone = "${PUBLISHING_ZONE:-Europe/London}"
cards_dir = "$data/show-cards"
episodes_dir = "$data/episodes"

[retention]
recordings_dir = "$data/recordings"

# The rehearsal studio (1.3): REHEARSAL in weavesignal.env; off by default.
[rehearsal]
enabled = $REHEARSAL
socket = "$run/desk-rehearsal.sock"

# The telephone line (17f): off on Cloudron for now; its shipped voice is a setting already.
[phone]
default_voice = "$phone_default_voice"
defaults_dir = "/app/code/phone-words"
words_dir = "$data/phone-words"

[log]
format = "json"
filter = "$LOG_LEVEL"
TOML

# --- The chat (M6): its own process on the station's database ----------------------------------
# Sign-in codes: through Cloudron's sendmail addon by msmtp (the chat pipes each email to a
# sendmail-compatible program), else as files in the outbox, else off.
mail_mode=$MAIL_MODE
mail_from=chat@$CLOUDRON_APP_DOMAIN
if [[ $mail_mode == cloudron ]]; then
    if [[ -n ${CLOUDRON_MAIL_SMTP_SERVER:-} ]]; then
        umask 077
        cat > "$run/msmtprc" <<MSMTP
# Written by start.sh on every start from Cloudron's sendmail addon.
defaults
# Cloudron's mail relay is inside the server, without TLS on this port; msmtp chooses no
# plain-text method by itself without TLS, so PLAIN is named.
auth plain
tls off
syslog off
account cloudron
host $CLOUDRON_MAIL_SMTP_SERVER
port $CLOUDRON_MAIL_SMTP_PORT
user ${CLOUDRON_MAIL_SMTP_USERNAME:-}
password ${CLOUDRON_MAIL_SMTP_PASSWORD:-}
from ${CLOUDRON_MAIL_FROM:-$mail_from}
account default : cloudron
MSMTP
        umask 022
        mail_mode="command"
        mail_from=${CLOUDRON_MAIL_FROM:-$mail_from}
    else
        log "the sendmail addon gave no SMTP server: the chat's sign-in codes go to $data/chat-outbox"
        mail_mode=outbox
    fi
fi
case $mail_mode in command|outbox|off) ;; *) log "MAIL_MODE=$MAIL_MODE is not cloudron, outbox or off"; exit 1 ;; esac
# Staff sign-in codes by email (ADR-0127) go out the same way, from the station's address; with
# mail off, staff sign in with a password only. The key that hashes staff addresses is
# CONTROL_EMAIL_KEY in secrets.env.
mkdir -p "$data/staff-outbox"
cat >> "$run/control.toml" <<TOML

[mail]
mode = "$mail_mode"
from = "$mail_from"
command = ["/usr/bin/msmtp", "-C", "$run/msmtprc", "-t"]
outbox_dir = "$data/staff-outbox"
TOML
# The show, the rundown and steering, from weavesignal.env (issue 5); nothing is written for
# a setting left empty. A mistake in a list stops the control plane's check below, naming the line.
# shellcheck source=/dev/null
source /app/code/station-sections.sh
station_sections >> "$run/control.toml"
cat > "$run/chat.toml" <<TOML
# Written by start.sh on every start.
[station]
id = "$STATION_ID"
name = "$STATION_NAME"

[listen]
address = "127.0.0.1"
port = $CHAT_PORT
forwarded_for = true

[control]
url = "http://127.0.0.1:$CONTROL_PORT"

# When listeners may post (ADR-0234): always, or while a scheduled show is on air.
[hours]
open = "$CHAT_HOURS"

[mail]
mode = "$mail_mode"
from = "$mail_from"
command = ["/usr/bin/msmtp", "-C", "$run/msmtprc", "-t"]
outbox_dir = "$data/chat-outbox"

[avatars]
uploads = $AVATAR_UPLOADS
dir = "$AVATARS_DIR"

[attachments]
uploads = $CHAT_ATTACHMENTS
dir = "$ATTACHMENTS_DIR"

[log]
format = "json"
filter = "$LOG_LEVEL"
TOML

# --- nginx: the container's one web listener, in front of loopback services ---------------------
listeners_auth=""
if [[ ${LISTENERS_AUTH:-off} == on ]]; then
    printf 'listener:%s\n' "$(openssl passwd -apr1 "$LISTENERS_PASSWORD")" > "$run/nginx/listeners.htpasswd"
    listeners_auth="auth_basic \"WeaveSignal\"; auth_basic_user_file $run/nginx/listeners.htpasswd;"
fi
# The chat's public routes (crates/chat/src/http.rs); its studio and admin routes are served on
# the station's own domain only.
chat_public='^/api/v1/chat/(info|socket|signin/start|signin/finish|guest|notices|me|me/avatar|me/avatar/stock|avatars/[^/]+|attachments|pictures/[^/]+|pictures/[^/]+/thumb|files/[^/]+|signout|reports|statements/[^/]+/review)$'
# The control plane's public routes for the pages (crates/control/src/public.rs, now playing).
# The station's look (ADR-0237) is read by every public page: the three branding routes, GET only
# (their PUT and DELETE are an admin's, on the app's own domain).
# Keyed shows (1.3.2): the listener's redeem, renew, devices and lost-key routes (the key is the
# credential: crates/control/src/access_listen.rs), and the revoked list edges read.
control_public='^/api/v1/(station|player|call-in|call-in/challenge|pass|pass/token|pass/events|pass/leave|now-playing|now-playing/events|steering|keyed/(redeem|renew|devices|devices/end|lost|revoked))$'
branding_public='^/api/v1/branding(/icon|/banner)?$'
# WHIP from a host's OBS (17d): the show key's secret is the bearer, so it needs no login; the
# control plane passes the offer on to the ingest. POST an offer, DELETE a session, OPTIONS.
whip_public='^/whip/[a-z2-7]+(/[0-9a-zA-Z]+)?$'
# A host's monitor link (ADR-0280): its own secret is the bearer, so it needs no login. The
# page itself (monitor/) is served beside the join and echo-test pages.
monitor_public='^/api/v1/monitor(/(token|events|go|not-yet|cue|handover|end-show|dump))?$'
# Calendar files (ADR-0281): the schedule and each show's, for a person's own calendar; and the
# read-only JSON for a station's own website (ADR-0282, crates/control/src/open.rs). GET only.
calendar_public='^/api/v1/public/(station|schedule|episodes|keyed-shows|schedule\.ics|shows/[a-z0-9-]+\.ics)$'
# Listen in the studio (1.5): a library track's and a published episode's audio, with a ticket
# from the station's `listen` routes (crates/control/src/library.rs, podcast.rs) as the only
# credential: one file, 15 minutes, in the control plane's memory. GET only, and only with a
# ticket; quoted in nginx (it has braces).
library_listen_public='^/api/v1/(library/tracks/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/audio|shows/[a-z0-9]+(-[a-z0-9]+)*/series/[0-9]+/episodes/[0-9]+/podcast/audio)$'
# The listener stream's mounts: the Opus one, and each MP3 one the station turns on
# (ADR-0002, ADR-0232). Each read only, behind the stream's password when it has one, without ICY.
stream_location() {
    cat <<LOC
        location = /$1 {
            limit_except GET { deny all; }
            $listeners_auth
            proxy_pass http://127.0.0.1:$LISTENERS_PORT;
            proxy_buffering off;
            proxy_request_buffering off;
            proxy_read_timeout 1d;
            proxy_send_timeout 1d;
            proxy_set_header Icy-MetaData "";
        }
LOC
}
stream_locations=$(stream_location "$LISTENERS_MOUNT")
# The listener domain's bare address: someone who types it meets the player on the public
# domain, not a 404 (noted 2026-11-04). Without a public domain it stays 404: the app's own
# domain is behind Cloudron's login.
if [[ -n $PUBLIC_DOMAIN ]]; then
    listener_root="location = / { return 302 https://$PUBLIC_DOMAIN/; }"
else
    listener_root=""
fi
[[ $COMPAT_STREAM != true ]] || stream_locations+=$'\n'$(stream_location "$COMPAT_MOUNT")
[[ $COMPAT_HIGH_STREAM != true ]] || stream_locations+=$'\n'$(stream_location "$COMPAT_HIGH_MOUNT")
# Search engines (ADR-0133). nginx alone says it, for every domain: the control plane's own
# header is hidden so no answer carries it twice. Unlisted (the default), every answer says
# noindex and /robots.txt disallows everything. Listed, the public domain's player, feeds and
# cards may be listed; its API, invite page and echo test never are. The station, stream and
# room domains are never listed.
noindex='add_header X-Robots-Tag "noindex, nofollow" always;'
if [[ $SEARCH_LISTING == true ]]; then
    pub_noindex=        # on the server: nothing
    pub_never=$noindex  # on the API, the invite page and the echo test
    pub_robots='User-agent: *\nDisallow: /api/\nDisallow: /join/\nDisallow: /echo-test/\nDisallow: /setup/\nDisallow: /monitor/\nDisallow: /not-set-up/\n'
else
    pub_noindex=$noindex
    pub_never=          # inherited from the server
    pub_robots='User-agent: *\nDisallow: /\n'
fi
cat > "$run/nginx.conf" <<NGINX
# Written by start.sh on every start.
worker_processes 2;
pid $run/nginx/nginx.pid;
error_log stderr warn;
events { worker_connections 4096; }
http {
    include /etc/nginx/mime.types;
    access_log off;
    server_tokens off;
    client_body_temp_path $run/nginx/body;
    proxy_temp_path $run/nginx/proxy;
    fastcgi_temp_path $run/nginx/fastcgi;
    uwsgi_temp_path $run/nginx/uwsgi;
    scgi_temp_path $run/nginx/scgi;
    map \$http_upgrade \$connection_upgrade { default upgrade; '' close; }

    # The client's address: Cloudron's proxy reaches this container from a private address
    # and appends the address it saw to X-Forwarded-For; the rightmost address that is not
    # private is the client's. Each service then gets that one address, never the client's own
    # header (call-in's per-address limit and the chat's address are counted on it).
    set_real_ip_from 10.0.0.0/8;
    set_real_ip_from 172.16.0.0/12;
    set_real_ip_from 192.168.0.0/16;
    set_real_ip_from 127.0.0.0/8;
    real_ip_header X-Forwarded-For;
    real_ip_recursive on;
    proxy_http_version 1.1;
    proxy_set_header X-Forwarded-For \$remote_addr;
    proxy_set_header Host \$host;
    proxy_hide_header X-Robots-Tag;

    # The station (Cloudron's httpPort): everything, behind Cloudron's login when the station
    # uses Cloudron's users. The studio app uses this domain with its bearer token.
    server {
        listen 8000 default_server;
        root /app/code/www;
        add_header X-Robots-Tag "noindex, nofollow" always;
        location = /health { proxy_pass http://127.0.0.1:$CONTROL_PORT; }
        location = /robots.txt { return 200 "User-agent: *\nDisallow: /\n"; }
        # The chat (its own process), the socket included; its studio routes too. A chatter's
        # picture or a file posted in the chat: the chat itself takes at most avatars.max_upload_kb
        # and attachments.max_picture_kb (32 MB at the most).
        location /api/v1/chat/ {
            client_max_body_size 33m;
            proxy_pass http://127.0.0.1:$CHAT_PORT;
            # nginx passes none of the server's proxy headers to a location that sets its own:
            # the client's address and the host are restated (per-address limits count on them).
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Upgrade \$http_upgrade;
            proxy_set_header Connection \$connection_upgrade;
            proxy_buffering off;
            proxy_read_timeout 1d;
            proxy_send_timeout 1d;
        }
        # The ingest's routes (ADR-0280) are for the ingest in this container, on loopback, and
        # never through a proxy. The control plane refuses a request that carries a proxy's
        # header, but the location below sets headers of its own, so nginx sends it none of the
        # server's (X-Forwarded-For included): the routes are closed here instead.
        location /api/v1/internal/ { return 404; }
        # The control plane. Its event streams are server-sent events: no buffering. Uploads:
        # carts to 64 MB, library tracks and episode files to 700 MB (1.5).
        location /api/ {
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            # nginx passes none of the server's proxy headers to a location that sets its own:
            # the client's address and the host are restated (per-address limits count on them).
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_buffering off;
            proxy_request_buffering off;
            client_max_body_size 700m;
            proxy_read_timeout 1d;
        }
        location ~ ^/(feeds|cards|media/episodes)/ {
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
        }
        # The pages are revalidated on every load and their hashed files kept for good, as the
        # control plane serves them (web.rs): a page cached across an update named code files the
        # update had removed (the talk station, 2026-11-11). By expires, not add_header, so the
        # server's own headers still apply.
        location /assets/ { expires max; try_files \$uri =404; }
        # The front page (1.1): until the station is set up, this address shows the page that says
        # so and where to begin, not the listeners' player. The control plane decides, live: it
        # answers 200 with X-Accel-Redirect to that page while setup is open and the station has
        # the name the install gave it, and 404 otherwise; and the player stays when it does not
        # answer at all. The public pages' domain below never asks.
        location = / {
            proxy_pass http://127.0.0.1:$CONTROL_PORT/api/v1/front;
            # nginx passes none of the server's proxy headers to a location that sets its own:
            # the client's address and the host are restated (per-address limits count on them).
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_intercept_errors on;
            error_page 404 502 503 504 = @player;
        }
        location @player { expires epoch; try_files /index.html =404; }
        location / { expires epoch; try_files \$uri \$uri/index.html =404; }
    }

    # The listener stream (httpPorts LISTENERS_DOMAIN): only the mount, read only, unlisted.
    # icecast.server's /status.json and admin pages are never served here. A client asking for
    # ICY metadata would get blocks spliced into the Ogg stream (bench 02), so the request
    # header is dropped.
    server {
        listen 8001;
        add_header X-Robots-Tag "noindex, nofollow" always;
        location = /robots.txt { return 200 "User-agent: *\nDisallow: /\n"; }
$stream_locations
        $listener_root
        location / { return 404; }
    }

    # LiveKit's signalling and API (httpPorts ROOM_DOMAIN). Media goes straight to the UDP port.
    server {
        listen 8002;
        add_header X-Robots-Tag "noindex, nofollow" always;
        location / {
            proxy_pass http://127.0.0.1:$LIVEKIT_HTTP_PORT;
            proxy_set_header Upgrade \$http_upgrade;
            proxy_set_header Connection \$connection_upgrade;
            proxy_buffering off;
            proxy_read_timeout 1d;
            proxy_send_timeout 1d;
        }
    }

    # The public pages (httpPorts PUBLIC_DOMAIN), outside Cloudron's login: the player with
    # call-in and the chat, the join and echo-test pages, the feeds, cards and episode files,
    # and only the public routes behind them. Unlisted unless SEARCH_LISTING is true.
    server {
        listen 8003;
        root /app/code/www;
        $pub_noindex
        location = /robots.txt { $pub_never return 200 "$pub_robots"; }
        # The station's health, for the edges' pass-through check (ADR-0160): this domain is
        # outside Cloudron's login, and the answer says only ok, the version and the database.
        location = /health { $pub_never proxy_pass http://127.0.0.1:$CONTROL_PORT; }
        location ~ ^/(join|echo-test|monitor)(/|\$) { $pub_never expires epoch; try_files \$uri \$uri/index.html =404; }
        location ~ $chat_public {
            $pub_never
            # A chatter's picture (ADR-0235) or a file posted in the chat (ADR-0262): the chat
            # itself takes at most avatars.max_upload_kb and attachments.max_picture_kb (32 MB at
            # the most), route by route.
            client_max_body_size 33m;
            proxy_pass http://127.0.0.1:$CHAT_PORT;
            # nginx passes none of the server's proxy headers to a location that sets its own:
            # the client's address and the host are restated (per-address limits count on them).
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Upgrade \$http_upgrade;
            proxy_set_header Connection \$connection_upgrade;
            proxy_buffering off;
            proxy_read_timeout 1d;
            proxy_send_timeout 1d;
        }
        # The bridge (Phase 17g): the studio app's one WebSocket, a host's own software carried
        # to the ingest on loopback. The upgrade only; the ingest counts wrong keys by the
        # client's address, restated here (nginx's inheritance rule, as above).
        location = /api/v1/sources/bridge {
            $pub_never
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$SOURCE_BRIDGE_PORT;
            proxy_http_version 1.1;
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Upgrade \$http_upgrade;
            proxy_set_header Connection \$connection_upgrade;
            proxy_buffering off;
            proxy_request_buffering off;
            proxy_read_timeout 1h;
            proxy_send_timeout 1h;
        }
        location ~ $control_public {
            $pub_never
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            # nginx passes none of the server's proxy headers to a location that sets its own:
            # the client's address and the host are restated (per-address limits count on them).
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_buffering off;
            proxy_read_timeout 1d;
        }
        # The monitor link's routes. A location that sets any proxy_set_header sends none of the
        # server's (nginx's inheritance rule), so the client's address and the host are restated:
        # the control plane counts wrong secrets by that address.
        location ~ $monitor_public {
            $pub_never
            limit_except GET POST { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_buffering off;
            # monitor/events is a stream that stays open for the show.
            proxy_read_timeout 1d;
        }
        # WHIP's offers and ends (17d). The client's address is restated, as for the monitor link:
        # the control plane counts wrong keys by it.
        location ~ $whip_public {
            $pub_never
            limit_except POST DELETE OPTIONS { deny all; }
            client_max_body_size 64k;
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
        }
        location ~ $branding_public {
            $pub_never
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
        }
        location ~ $calendar_public {
            $pub_never
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
        }
        # Listen in the studio (1.5): the two ticket audio routes, outside Cloudron's login (the
        # studio's own domain keeps it). Without a ticket, 404 here; with a wrong or ended one,
        # the control plane's 401. A bearer is never passed on: the ticket is the credential.
        # Ranges pass; the station's Cache-Control (private, no-store) is kept.
        location ~ "$library_listen_public" {
            $pub_never
            limit_except GET { deny all; }
            if (\$arg_ticket = "") { return 404; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_set_header Authorization "";
            proxy_buffering off;
            proxy_read_timeout 1h;
        }
        # The setup page is the admin's, on the app's own domain only (ADR-0237).
        location ~ ^/setup(/|\$) { return 404; }
        # So is the not-set-up page, which is the app's own domain's front page (1.1).
        location ~ ^/not-set-up(/|\$) { return 404; }
        location ~ ^/(feeds|cards|media/episodes)/ {
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
        }
        # The desk's HLS (M5): the control plane serves it only while the desk has video on.
        # A keyed show's (/hls/k/<show>/<token>/..., 1.3.2) goes the same way: the control plane
        # checks the token in the path.
        location /hls/ {
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            proxy_buffering off;
        }
        # A keyed show's stream (1.3.2): the control plane checks the token in the path and
        # carries the stream, so it can end it when the key is revoked or the show ends.
        location ^~ /listen/k/ {
            $pub_never
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_set_header Icy-MetaData "";
            proxy_buffering off;
            proxy_read_timeout 1d;
        }
        # A key's personal stream address (1.5): /members/<address>.opus for a radio app. The
        # control plane looks the address up and carries the keyed stream as above. Never logged
        # here: the address is a long-lived secret.
        location ^~ /members/ {
            $pub_never
            access_log off;
            limit_except GET { deny all; }
            proxy_pass http://127.0.0.1:$CONTROL_PORT;
            proxy_set_header X-Forwarded-For \$remote_addr;
            proxy_set_header Host \$host;
            proxy_set_header Connection "";
            proxy_set_header Icy-MetaData "";
            proxy_buffering off;
            proxy_read_timeout 1d;
        }
        location /api/ { $pub_never return 404; }
        location /assets/ { expires max; try_files \$uri =404; }
        location / { expires epoch; try_files \$uri \$uri/index.html =404; }
    }
}
NGINX

# --- Ownership, every start (a restore can reset it) -----------------------------------------
chown -R cloudron:cloudron "$data" "$run"
chmod 0600 "$data/secrets.env"

# --- The environment the services inherit --------------------------------------------------------
export HOME=$run/home XDG_CACHE_HOME=$run/home/.cache
export GST_REGISTRY_1_0=$run/gst/registry.bin
export LIQ_CACHE_USER_DIR=/app/code/liq-cache   # built with the image; see the Dockerfile
export RUST_LOG=${RUST_LOG:-$LOG_LEVEL}
export WEAVESIGNAL_DATABASE_URL=$CLOUDRON_POSTGRESQL_URL
# The station's own [studio] (the show, the rundown, the banned list) and [steering]: written
# from STUDIO_* and STEERING_* in weavesignal.env, and replaced, section by section, by
# /app/data/station.toml, which the control plane reads when it exists (issue 5). It may hold
# only those two sections.
export WEAVESIGNAL_CONTROL_EXTRA=/app/data/station.toml
export WEAVESIGNAL_LIVEKIT_API_SECRET=$LIVEKIT_API_SECRET
export WEAVESIGNAL_CONTROL_ADMIN_TOKEN=$CONTROL_ADMIN_TOKEN
export WEAVESIGNAL_CHAT_EMAIL_KEY=$CHAT_EMAIL_KEY WEAVESIGNAL_CONTROL_EMAIL_KEY=$CONTROL_EMAIL_KEY
export WEAVESIGNAL_CONTROL_TOKEN_KEY=$CONTROL_TOKEN_KEY
export WEAVESIGNAL_CARTS_LOUDNESS_LUFS=${CARTS_LOUDNESS_LUFS:-}   # 1.3.3; empty: the station's own
export WEAVESIGNAL_PLAYOUT_DATA=$run/playout.json
export WEAVESIGNAL_LISTENERS_SOURCE_PASSWORD=$LISTENERS_SOURCE_PASSWORD
export WEAVESIGNAL_PLAYOUT_FEED_PASSWORD=$LISTENERS_SOURCE_PASSWORD   # the desk's video feed (ADR-0172)
export WEAVESIGNAL_ICECAST_OUT_PASSWORD=${ICECAST_OUT_PASSWORD:-}   # icecast-out (ADR-0226)
export LIVEKIT_KEYS="$LIVEKIT_API_KEY: $LIVEKIT_API_SECRET"
# Hosts' own studios (ADR-0280): the ingest's bearer for the control plane, and the password it
# sends the desk. Every service here runs as one user in one container, so, like every secret
# above, they are in each one's environment; on Compose and Quadlets only the two ends get each.
export WEAVESIGNAL_INGEST_TOKEN=$INGEST_TOKEN
export WEAVESIGNAL_DESK_SOURCES_PASSWORD=$DESK_SOURCES_PASSWORD
export WEAVESIGNAL_INGEST_CONTROL=http://127.0.0.1:$CONTROL_PORT
export WEAVESIGNAL_INGEST_DESK=127.0.0.1:$DESK_SOURCES_PORT
# Every address in the container: Cloudron forwards the ports to it.
export WEAVESIGNAL_INGEST_BIND=0.0.0.0
# WHIP (17d): the requests from the control plane on loopback, and the station's public IPv4
# address as WHIP's one ICE candidate, the one LiveKit uses (ADR-0290). Without one, WHIP stays off.
export WEAVESIGNAL_INGEST_WHIP=127.0.0.1:$INGEST_WHIP_PORT
# Loopback only when NODE_IP says so (a test bench), never as the fallback for no address.
if [[ $node_ip =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ && ( $node_from == NODE_IP || $node_ip != 127.0.0.1 ) ]]; then
    export WEAVESIGNAL_INGEST_PUBLIC_IP=$node_ip
elif [[ -n $SOURCE_WHIP_PORT ]]; then
    log "WARNING: SOURCE_WHIP_PORT is enabled but the station has no public IPv4 address ($node_ip): WHIP stays off. Set NODE_IP in weavesignal.env."
fi

# The settings must parse, and every port must be free, before anything starts: a mistake here
# would otherwise be a restart loop in one service's log.
if ! out=$(/app/code/bin/weavesignal-control --config "$run/control.toml" check-ports 2>&1); then
    log "the control plane's settings or ports are wrong:"; echo "$out"; exit 1
fi

log "station $STATION_ID; room wss://${ROOM_DOMAIN:-?}; media udp ${LIVEKIT_MEDIA_PORT:-off}; TURN/TLS ${turn_tls:-off}; TURN/UDP ${TURN_UDP_PORT:-off}; ICE/TCP ${LIVEKIT_TCP_PORT:-off}; sources icecast ${SOURCE_ICECAST_PORT:-off} srt ${SOURCE_SRT_PORT:-off} whip ${SOURCE_WHIP_PORT:-off}; listeners https://${LISTENERS_DOMAIN:-?}/$LISTENERS_MOUNT (auth ${LISTENERS_AUTH:-off}); public pages ${PUBLIC_DOMAIN:-off}; cards and feeds $public_url; chat mail $mail_mode; video $VIDEO; rehearsal $REHEARSAL"
# supervisord reads REHEARSAL for the rehearsal desk's autostart (%(ENV_REHEARSAL)s), and would
# refuse its whole configuration were it unset: it is always exported, true or false (checked above).
export REHEARSAL
exec /usr/bin/supervisord --configuration /app/code/supervisord.conf --nodaemon
