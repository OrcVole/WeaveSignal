#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# The stack tests' ports from WEAVESIGNAL_TEST_PREFIX (1.5), so two worktrees can run their stack
# tests side by side. Their container, network, volume and Compose project names already carry the
# prefix; this gives them ports of their own.
#
# Slot 0, the ports written in each test (what every gate before 1.5 ran), is kept when the prefix
# is unset or the justfile's default, weavesignal-m1. Any other prefix takes a slot from 1 to 9:
#   ws-a .. ws-i (either case)     slot 1 .. 9, so the lanes' prefixes never share one
#   any other prefix                a slot from its checksum (two can meet: see the lock below)
#   WEAVESIGNAL_TEST_SLOT=N         slot N outright, whatever the prefix
# A slot is a band of 1,000 ports below the ephemeral range (32768 up), clear of the tests' own
# written ports (17000 to 34000) and of what listens on the workstation: each written port P moves
# to band + (P mod 1000). A test's ports are distinct mod 1000 (ws_ports_check says so at the start
# of every run), and one prefix runs one test at a time, so a test never meets another's port.
#
# A slot is held with a lock for the whole run of a test (flock on a file in XDG_RUNTIME_DIR, the
# lock held by flock itself, not by the test's containers), so two prefixes that land on one slot
# wait for each other rather than collide; a test started inside another (WS_SLOT_HELD) does not
# lock again. Slot 0 takes no lock: it is what it was, under the gates' own stack lock.
#
# In a test, at its top, after root=:   . "$root/tests/lib/ports.sh"
#   LISTENERS_PORT=${LISTENERS_PORT:-$(wsp 27612)}
#   ws_ports_check "$LISTENERS_PORT" "$((LISTENERS_PORT + 1))" ...
# From a shell or the justfile:  tests/lib/ports.sh show | port 17432 | band

ws_bands=(0 2000 3000 9000 10000 12000 13000 14000 15000 16000)

ws_slot_of() {
  local p=${1:-}
  if [ -n "${WEAVESIGNAL_TEST_SLOT:-}" ]; then
    case $WEAVESIGNAL_TEST_SLOT in [0-9]) echo "$WEAVESIGNAL_TEST_SLOT"; return ;; esac
    echo "WEAVESIGNAL_TEST_SLOT must be 0 to 9, not '$WEAVESIGNAL_TEST_SLOT'" >&2; return 1
  fi
  case $p in
    ''|weavesignal-m1) echo 0 ;;
    [wW][sS]-[aA]) echo 1 ;; [wW][sS]-[bB]) echo 2 ;; [wW][sS]-[cC]) echo 3 ;;
    [wW][sS]-[dD]) echo 4 ;; [wW][sS]-[eE]) echo 5 ;; [wW][sS]-[fF]) echo 6 ;;
    [wW][sS]-[gG]) echo 7 ;; [wW][sS]-[hH]) echo 8 ;; [wW][sS]-[iI]) echo 9 ;;
    *) echo $(( $(printf '%s' "$p" | cksum | cut -d' ' -f1) % 9 + 1 )) ;;
  esac
}

WS_SLOT=$(ws_slot_of "${WEAVESIGNAL_TEST_PREFIX:-}") || exit 2
WS_BAND=${ws_bands[$WS_SLOT]}

# A written port, moved into this slot's band.
wsp() {
  if [ "$WS_SLOT" = 0 ]; then echo "$1"; else echo $(( WS_BAND + $1 % 1000 )); fi
}

# Every port a test uses (derived ones too, such as icecast.server's port + 1): distinct, below
# 32768 and in the slot's band. Slot 0 is not checked: its ports are as written, or as set.
ws_ports_check() {
  [ "$WS_SLOT" = 0 ] && return 0
  local p seen=" "
  for p in "$@"; do
    if [ "$p" -lt "$WS_BAND" ] || [ "$p" -ge $((WS_BAND + 1000)) ] || [ "$p" -ge 32768 ]; then
      echo "port $p is outside slot $WS_SLOT's band ($WS_BAND to $((WS_BAND + 999)))" >&2; return 1
    fi
    case $seen in *" $p "*) echo "port $p is used twice in slot $WS_SLOT" >&2; return 1 ;; esac
    seen="$seen$p "
  done
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case ${1:-show} in
    show) echo "prefix '${WEAVESIGNAL_TEST_PREFIX:-}' → slot $WS_SLOT$([ "$WS_SLOT" = 0 ] && echo ' (the written ports)' || echo ", ports $WS_BAND to $((WS_BAND + 999))")" ;;
    port) wsp "$2" ;;
    band) echo "$WS_BAND" ;;
    *) echo "usage: tests/lib/ports.sh [show | port N | band]" >&2; exit 2 ;;
  esac
  exit 0
fi

if [ "$WS_SLOT" != 0 ] && [ "${WS_SLOT_HELD:-}" != "$WS_SLOT" ]; then
  export WS_SLOT_HELD=$WS_SLOT
  ws_lock="${XDG_RUNTIME_DIR:-/tmp}/weavesignal-test-slot-$WS_SLOT.lock"
  if ! flock -n "$ws_lock" true; then
    echo "slot $WS_SLOT is in use by another stack test; waiting for it (WEAVESIGNAL_TEST_SLOT picks another)" >&2
  fi
  exec flock -o -w "${WS_SLOT_WAIT_S:-14400}" "$ws_lock" "$BASH" "$0" "$@"
fi
