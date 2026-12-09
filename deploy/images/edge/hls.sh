#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# WeaveSignal's HLS edge: writes nginx's configuration from the environment, then runs nginx.
#
#   EDGE_ORIGIN         required: the station as the edge reaches it, `https://host` or
#                       `http://host:port` (no path). The edge pulls the HLS path from it.
#   EDGE_HTTP_PORT      plain HTTP: viewers, and the steering endpoint's health check (80). With
#                       a certificate mounted it answers `/health` only and redirects the rest
#                       to HTTPS (ADR-0161)
#   EDGE_HTTPS_PORT     HTTPS, only when a certificate is mounted (443)
#   EDGE_BIND           the address both listen on (every interface; 127.0.0.1 on a test bench)
#   EDGE_TLS_DIR        holds fullchain.pem and privkey.pem: the edge pool's wildcard
#                       certificate (/etc/weavesignal-edge/tls)
#   EDGE_HLS_PATH       the only path the edge serves from the origin (/hls/)
#   EDGE_HEALTH_PATH    the station's own health address, which `/health` passes through to
#                       (/health): an edge is healthy only while the station answers it
#   EDGE_PLAYLIST_TTL   how long a playlist is cached (1s: half a 2 s segment, bench 02)
#   EDGE_SEGMENT_TTL    how long a segment is cached (60s; a live window is about 12 s)
#   EDGE_CACHE_MAX      the cache's size on disk (2g)
#   EDGE_RELAY          optional `host:port` of an audio relay beside this edge; its mounts are
#                       then served under /listen/, so HTTPS players reach them too
#   EDGE_WORKERS        nginx worker processes (auto)
#   EDGE_KEYED_PUBLIC_KEY  keyed shows (1.3.2): the station's ECDSA P-256 public key, base64url
#                       (87 characters). With it the edge serves /hls/k/<show>/<token>/... (and
#                       /listen/k/... beside a relay) after checking the token on every request,
#                       cache hits included (keyed.js), and caches each file once for every
#                       holder (the token is not part of the cache key). Without it those paths
#                       answer 404. The key is public: it checks tokens and can make none.
#   EDGE_KEYED_SKEW     seconds of clock difference allowed either side of a token's times (5)
#   EDGE_KEYED_REVOKED_URL  optional: the station's list of revoked keys, read every
#                       EDGE_KEYED_REVOKED_EVERY (30s); a revoked key is refused at once, and its
#                       streams are ended
#   EDGE_RESOLVER       the DNS servers the revoked list's host name is looked up with, separated
#                       by spaces; empty, the default, takes them from /etc/resolv.conf
#
# Nothing here is a secret of the station's: the edge fetches what any viewer may fetch, and
# drops cookies and credentials both ways. `/health` is the station's health answer fetched
# through the edge (ADR-0160), so it fails when nginx, the edge's route to the station or the
# station itself is down.
set -eu

: "${EDGE_ORIGIN:?set EDGE_ORIGIN to the station's address, such as https://station.example}"
http_port=${EDGE_HTTP_PORT:-80}
https_port=${EDGE_HTTPS_PORT:-443}
bind=${EDGE_BIND:-}
tls_dir=${EDGE_TLS_DIR:-/etc/weavesignal-edge/tls}
hls_path=${EDGE_HLS_PATH:-/hls/}
health_path=${EDGE_HEALTH_PATH:-/health}
playlist_ttl=${EDGE_PLAYLIST_TTL:-1s}
segment_ttl=${EDGE_SEGMENT_TTL:-60s}
cache_max=${EDGE_CACHE_MAX:-2g}
workers=${EDGE_WORKERS:-auto}
relay=${EDGE_RELAY:-}
keyed_key=${EDGE_KEYED_PUBLIC_KEY:-}
keyed_skew=${EDGE_KEYED_SKEW:-5}
keyed_revoked_url=${EDGE_KEYED_REVOKED_URL:-}
keyed_every=${EDGE_KEYED_REVOKED_EVERY:-30s}

# Viewers' Cache-Control follows the cache times (issue 6): nginx takes 1s, 60s, 2m, 1h or
# 1d; the header wants whole seconds. Other nginx forms (ms, 1m30s) are refused.
seconds() {
  case $1 in
    ''|*[!0-9smhd]*) return 1 ;;
  esac
  n=${1%[smhd]}
  u=${1#"$n"}
  case $n in ''|*[!0-9]*) return 1 ;; esac
  case $u in
    ''|s) echo "$n" ;;
    m) echo $((n * 60)) ;;
    h) echo $((n * 3600)) ;;
    d) echo $((n * 86400)) ;;
    *) return 1 ;;
  esac
}
playlist_age=$(seconds "$playlist_ttl") || { echo "weavesignal-edge: EDGE_PLAYLIST_TTL is a whole number of s, m, h or d, such as 1s" >&2; exit 2; }
segment_age=$(seconds "$segment_ttl") || { echo "weavesignal-edge: EDGE_SEGMENT_TTL is a whole number of s, m, h or d, such as 60s" >&2; exit 2; }

case $EDGE_ORIGIN in
  http://*|https://*) ;;
  *) echo "weavesignal-edge: EDGE_ORIGIN must start with https:// (or http:// on a test bench)" >&2; exit 2 ;;
esac
origin=${EDGE_ORIGIN%/}
case $origin in
  *://*/*) echo "weavesignal-edge: EDGE_ORIGIN is a scheme and host only, without a path" >&2; exit 2 ;;
esac
# How many certificates may stand between the station's own and a trusted root. nginx's default,
# 1, refuses a chain with two intermediates (current Let's Encrypt certificates can have more).
verify_depth=5
case $hls_path in
  /*/) ;;
  *) echo "weavesignal-edge: EDGE_HLS_PATH starts and ends with /, such as /hls/" >&2; exit 2 ;;
esac
case $health_path in
  /*[!A-Za-z0-9/._~-]*|'') echo "weavesignal-edge: EDGE_HEALTH_PATH starts with / and holds letters, digits and /._~- only, such as /health" >&2; exit 2 ;;
  /*) ;;
  *) echo "weavesignal-edge: EDGE_HEALTH_PATH starts with /, such as /health" >&2; exit 2 ;;
esac
for v in "$http_port" "$https_port"; do
  case $v in ''|*[!0-9]*) echo "weavesignal-edge: ports are numbers ($v)" >&2; exit 2 ;; esac
done
at() { if [ -n "$bind" ]; then echo "$bind:$1"; else echo "$1"; fi; }
if [ -n "$keyed_key" ]; then
  case $keyed_key in
    *[!A-Za-z0-9_-]*) echo "weavesignal-edge: EDGE_KEYED_PUBLIC_KEY is base64url (87 characters)" >&2; exit 2 ;;
  esac
  [ ${#keyed_key} = 87 ] || { echo "weavesignal-edge: EDGE_KEYED_PUBLIC_KEY is 87 characters of base64url" >&2; exit 2; }
  case $keyed_skew in ''|*[!0-9]*) echo "weavesignal-edge: EDGE_KEYED_SKEW is a number of seconds" >&2; exit 2 ;; esac
  case $keyed_revoked_url in ''|http://*|https://*) ;; *) echo "weavesignal-edge: EDGE_KEYED_REVOKED_URL is an http(s) address" >&2; exit 2 ;; esac
  seconds "$keyed_every" >/dev/null || { echo "weavesignal-edge: EDGE_KEYED_REVOKED_EVERY is a whole number of s, m, h or d" >&2; exit 2; }
fi

plain="listen $(at "$http_port") reuseport;"
secure=""
tls=""
port_suffix=""
if [ -f "$tls_dir/fullchain.pem" ] && [ -f "$tls_dir/privkey.pem" ]; then
  secure="listen $(at "$https_port") ssl reuseport;"
  tls="ssl_certificate $tls_dir/fullchain.pem;
    ssl_certificate_key $tls_dir/privkey.pem;
    ssl_protocols TLSv1.2 TLSv1.3;
    ssl_session_cache shared:tls:10m;"
  [ "$https_port" = 443 ] || port_suffix=":$https_port"
  echo "weavesignal-edge: HTTPS on $https_port with the certificate in $tls_dir; plain HTTP on $http_port answers /health and redirects the rest"
else
  echo "weavesignal-edge: no certificate in $tls_dir; plain HTTP only"
fi

relay_block=""
if [ -n "$relay" ]; then
  # Listener streams are long responses: unbuffered, never cached, no time limit while bytes flow.
  relay_block="location ^~ /listen/ {
      proxy_pass http://$relay/;
      proxy_buffering off;
      proxy_cache off;
      proxy_read_timeout 30s;
      proxy_set_header Icy-MetaData \"\";
    }"
fi

# Keyed shows (1.3.2 spike): the check runs as an auth_request, in the access phase, so before
# the cache is looked at, for every method and every range; the cache key drops the token, so
# one copy serves every holder and none is ever reachable on a public path (the keyed prefix is
# its own location, longer than the public one). Keyed answers are `private`: no cache between
# the edge and the viewer may keep one for someone else.
keyed_http=""
keyed_load=""
keyed_block="location ^~ ${hls_path}k/ { return 404; }
    location ^~ /listen/k/ { return 404; }"
if [ -n "$keyed_key" ]; then
  keyed_load="load_module /usr/lib/nginx/modules/ngx_http_js_module.so;"
  # The revoked list is fetched by njs, not proxied: a host name is looked up through nginx's own
  # resolver (which reads neither /etc/resolv.conf nor /etc/hosts), and an https certificate is
  # checked only against the roots named here.
  keyed_fetch=""
  if [ -n "$keyed_revoked_url" ]; then
    resolvers=${EDGE_RESOLVER:-}
    if [ -z "$resolvers" ] && [ -r /etc/resolv.conf ]; then
      # A link-local server with a zone (fe80::1%eth0) is one nginx cannot be given.
      resolvers=$(awk '$1 == "nameserver" && $2 !~ /%/ { printf "%s%s", sep, ($2 ~ /:/ ? "[" $2 "]" : $2); sep = " " }' /etc/resolv.conf)
    fi
    if printf '%s' "$resolvers" | grep -q '[;{}"$#\\]'; then
      echo "weavesignal-edge: EDGE_RESOLVER is DNS server addresses separated by spaces" >&2; exit 2
    fi
    keyed_fetch="js_fetch_trusted_certificate /etc/ssl/certs/ca-certificates.crt;
  js_fetch_verify_depth $verify_depth;"
    [ -z "$resolvers" ] || keyed_fetch="resolver $resolvers valid=30s;
  $keyed_fetch"
  fi
  keyed_http="js_path /usr/local/share/weavesignal-edge;
  js_import keyed from keyed.js;
  js_shared_dict_zone zone=keyed_revoked:1m;
  js_var \$keyed_public_key $keyed_key;
  js_var \$keyed_skew $keyed_skew;
  js_var \$keyed_revoked_url $keyed_revoked_url;
  js_fetch_timeout 5s;
  $keyed_fetch
  map \$uri \$keyed_hls_key { \"~^${hls_path}k/([^/]+)/[^/]+/(.+)\$\" ${hls_path}k/\$1/\$2; default \"\"; }
  map \$uri \$keyed_listen_mount { \"~^/listen/k/[^/]+/[^/]+/([A-Za-z0-9._-]+)\$\" \$1; default \"\"; }"
  keyed_common="proxy_pass $origin;
        proxy_http_version 1.1;
        proxy_set_header Connection \"\";
        proxy_set_header Host \$proxy_host;
        proxy_ssl_server_name on;
        proxy_ssl_verify on;
        proxy_ssl_verify_depth $verify_depth;
        proxy_ssl_trusted_certificate /etc/ssl/certs/ca-certificates.crt;
        proxy_set_header Cookie \"\";
        proxy_set_header Authorization \"\";
        proxy_hide_header Set-Cookie;
        proxy_ignore_headers Cache-Control Expires Set-Cookie;
        proxy_hide_header Cache-Control;
        proxy_hide_header Expires;
        proxy_cache hls;
        proxy_cache_key \$keyed_hls_key;
        proxy_cache_lock on; proxy_cache_lock_timeout 3s; proxy_cache_lock_age 3s;
        proxy_cache_use_stale updating error timeout http_502 http_503 http_504;
        proxy_cache_background_update on;
        auth_request /_keyed_check;"
  keyed_listen="location ^~ /listen/k/ { return 404; }"
  if [ -n "$relay" ]; then
    keyed_listen="location ^~ /listen/k/ {
      auth_request /_keyed_check;
      # buffer_type=buffer: njs's default hands the filter text, which garbles a binary stream
      # (the holder's player lost the Ogg pages within a second; 1.5's relay test).
      js_body_filter keyed.cut buffer_type=buffer;
      rewrite ^ /\$keyed_listen_mount break;
      proxy_pass http://$relay;
      proxy_buffering off;
      proxy_cache off;
      proxy_read_timeout 30s;
      proxy_set_header Icy-MetaData \"\";
      add_header Cache-Control \"no-store\" always;
    }"
  fi
  periodic=""
  [ -z "$keyed_revoked_url" ] || periodic="location @keyed_revoked { js_periodic keyed.refresh interval=$keyed_every; }"
  keyed_block="location = /_keyed_check { internal; js_content keyed.check; }
    $periodic
    location ^~ ${hls_path}k/ {
      $keyed_common
      add_header X-Cache \$upstream_cache_status always;
      add_header Access-Control-Allow-Origin \"*\" always;
      location ~ \.m3u8\$ {
        $keyed_common
        proxy_cache_valid 200 $playlist_ttl; proxy_cache_valid 404 1s;
        add_header Cache-Control \"private, max-age=$playlist_age\" always;
        add_header X-Cache \$upstream_cache_status always;
        add_header Access-Control-Allow-Origin \"*\" always;
      }
      location ~ \.(m4s|mp4|m4a|ts|vtt)\$ {
        $keyed_common
        proxy_cache_valid 200 $segment_ttl; proxy_cache_valid 404 1s;
        add_header Cache-Control \"private, max-age=$segment_age\" always;
        add_header X-Cache \$upstream_cache_status always;
        add_header Access-Control-Allow-Origin \"*\" always;
      }
      return 404;
    }
    $keyed_listen"
  echo "weavesignal-edge: keyed shows on (tokens checked with the station's public key)"
fi

# The edge's /health is the station's own health answer, fetched through the edge (ADR-0160): it
# fails, quickly, while nginx, the edge's route to the station or the station is down. The
# answer is the station's (a 2xx while it is well), never cached.
health_block="location = /health {
      access_log off;
      proxy_pass $origin$health_path;
      proxy_http_version 1.1;
      proxy_set_header Connection \"\";
      proxy_set_header Host \$proxy_host;
      proxy_ssl_server_name on;
      proxy_ssl_verify on;
      proxy_ssl_verify_depth $verify_depth;
      proxy_ssl_trusted_certificate /etc/ssl/certs/ca-certificates.crt;
      proxy_set_header Cookie \"\";
      proxy_set_header Authorization \"\";
      proxy_cache off;
      proxy_connect_timeout 2s; proxy_send_timeout 2s; proxy_read_timeout 2s;
      add_header Cache-Control \"no-store\" always;
    }"

# What the edge serves to viewers: the HLS path, the relay's mounts, nothing else.
content="    $keyed_block
    location ^~ $hls_path {
      proxy_pass $origin;
      proxy_http_version 1.1;
      proxy_set_header Connection \"\";
      proxy_set_header Host \$proxy_host;
      proxy_ssl_server_name on;
      proxy_ssl_verify on;
      proxy_ssl_verify_depth $verify_depth;
      proxy_ssl_trusted_certificate /etc/ssl/certs/ca-certificates.crt;
      # Nothing personal crosses the edge, and the edge's rules, not the origin's headers,
      # decide what is cached. The query string is not part of the key: it cannot bust the cache.
      proxy_set_header Cookie \"\";
      proxy_set_header Authorization \"\";
      proxy_hide_header Set-Cookie;
      proxy_ignore_headers Cache-Control Expires Set-Cookie;
      # And viewers get the edge's Cache-Control only: passed on, the origin's sat beside it
      # (a playlist said both no-cache and max-age=1, a segment max-age=30 and max-age=60).
      proxy_hide_header Cache-Control;
      proxy_hide_header Expires;
      proxy_cache hls;
      proxy_cache_key \$uri;
      # One fill per key: simultaneous misses wait for it (bench 02's cold start: 46 origin
      # requests for 4,000 viewers arriving in 0.2 s).
      proxy_cache_lock on; proxy_cache_lock_timeout 3s; proxy_cache_lock_age 3s;
      proxy_cache_use_stale updating error timeout http_502 http_503 http_504;
      proxy_cache_background_update on;
      add_header X-Cache \$upstream_cache_status always;
      add_header Access-Control-Allow-Origin \"*\" always;
      location ~ \.m3u8\$ {
        proxy_pass $origin;
        proxy_cache_valid 200 $playlist_ttl; proxy_cache_valid 404 1s;
        add_header Cache-Control \"max-age=$playlist_age\" always;
        add_header X-Cache \$upstream_cache_status always;
        add_header Access-Control-Allow-Origin \"*\" always;
      }
      location ~ \.(m4s|mp4|m4a|ts|vtt)\$ {
        proxy_pass $origin;
        proxy_cache_valid 200 $segment_ttl; proxy_cache_valid 404 1s;
        add_header Cache-Control \"max-age=$segment_age\" always;
        add_header X-Cache \$upstream_cache_status always;
        add_header Access-Control-Allow-Origin \"*\" always;
      }
      return 404;
    }
    $relay_block
    location / { return 404; }"

if [ -n "$secure" ]; then
  # Plain HTTP answers the health check and sends everyone else to HTTPS (ADR-0161).
  servers="server {
    $plain
    $health_block
    location / { return 301 https://\$host$port_suffix\$request_uri; }
  }
  server {
    $secure
    $tls
    $health_block
$content
  }"
else
  servers="server {
    $plain
    $health_block
$content
  }"
fi

cat > /etc/nginx/nginx.conf <<CONF
# Written by weavesignal-edge at start; edit the environment, not this file.
$keyed_load
worker_processes $workers;
pid /run/nginx/nginx.pid;
error_log /dev/stderr warn;
events { worker_connections 16384; }
http {
  sendfile on; tcp_nopush on; keepalive_requests 100000;
  server_tokens off;
  types {
    application/vnd.apple.mpegurl m3u8;
    video/mp4 mp4 m4s;
    audio/mp4 m4a;
    video/mp2t ts;
    text/vtt vtt;
  }
  access_log off;
  proxy_cache_path /var/cache/weavesignal-edge levels=1:2 keys_zone=hls:16m max_size=$cache_max inactive=5m use_temp_path=off;
  $keyed_http
  $servers
}
CONF
nginx -t -q
echo "weavesignal-edge: pulling $hls_path from $origin, listening on $http_port"
exec nginx -g 'daemon off;'
