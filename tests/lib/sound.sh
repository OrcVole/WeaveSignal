# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# Sourced by the stack tests that read a listener mount (1.4). A mount whose source has just logged in
# (the listener process starting or restarting, the watchdog's restart, keyed.start at a keyed show's
# end) answers a listener at once but sends nothing until icecast.server holds 12 s of the new source
# (our Liquidsoap patch 0002; test-hold). A reader that counts from its connection then sees a stall
# that no listener hears as one. So a reader first waits, for a bounded time, until the mount sends
# stream, and starts its clock there; a mount that answers and never sends still fails, at the bound.
#
# sound_wait URL [SECONDS] [CURL_ARGS...]: return 0 once URL sends its first stream bytes (not only its
# headers), within SECONDS (30 unless given); else say so on stderr and return 1.
sound_wait() {
  local url=$1 secs=${2:-30} start n
  shift; [ $# -gt 0 ] && shift
  start=$(date +%s)
  while [ $(( $(date +%s) - start )) -lt "$secs" ]; do
    # -f: an error page (a 404 while the mount is not there yet) is not stream.
    n=$( { curl -sf -N "$@" --max-time 3 "$url" 2>/dev/null || true; } | head -c 1 | wc -c || true)
    [ "${n:-0}" -ge 1 ] && return 0
    sleep 0.5
  done
  echo "sound_wait: $url answered no stream within $secs s" >&2
  return 1
}
