#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# check-free BINARY: fails unless the Liquidsoap binary and every library it loads are free of
# fdk-aac and of any FFmpeg built `--enable-nonfree` (ADR-0105, ADR-0229):
#   1. its --build-config does not offer FDK-AAC;
#   2. neither it nor any library `ldd` resolves holds `--enable-nonfree`, "unredistributable" or
#      `libfdk` (an FFmpeg built nonfree says "nonfree and unredistributable" in each library);
#   3. every one of those libraries comes from an Ubuntu package in main or universe, not
#      multiverse or restricted, except those built from source in the image: anything under
#      /usr/local, and the files named in CHECK_FREE_BUILT (space-separated; the Cloudron image's
#      libsrt 1.5.7, which replaces Ubuntu's under the same name);
#   4. libavcodec's own configure line says --enable-gpl and not --enable-nonfree.
# Run on Savonet's binary it fails at step 1 and 2 (lane E's fail-first proof).
set -eu
bin=${1:?usage: check-free BINARY}
fail() { echo "check-free: FAIL: $*" >&2; exit 1; }

cfg=$("$bin" --build-config)
echo "$cfg" | grep -q 'FDK-AAC *: *yes' && fail "$bin offers FDK-AAC (--build-config)"
echo "$cfg" | grep -q 'fdkaac=' && fail "$bin links Liquidsoap's fdkaac module (--build-config)"

libs=$(ldd "$bin" | awk '/=> \//{print $3}')
[ -n "$libs" ] || fail "ldd found no libraries for $bin"
for f in "$bin" $libs; do
  if grep -a -q -E -e '--enable-nonfree|unredistributable|libfdk' "$f"; then
    fail "$f holds --enable-nonfree, 'unredistributable' or libfdk"
  fi
done

built=""
for b in ${CHECK_FREE_BUILT:-}; do built="$built $(readlink -f "$b") "; done
for f in $libs; do
  real=$(readlink -f "$f")
  case "$real" in /usr/local/*) continue ;; esac
  case "$built" in *" $real "*) continue ;; esac
  pkg=$(dpkg -S "$real" 2>/dev/null | head -1 | cut -d: -f1)
  [ -n "$pkg" ] || pkg=$(dpkg -S "$f" 2>/dev/null | head -1 | cut -d: -f1)
  [ -n "$pkg" ] || fail "$f ($real) belongs to no Ubuntu package"
  sec=$(dpkg-query -W -f '${Section}' "$pkg")
  case "$sec" in multiverse/*|restricted/*) fail "$f is from $pkg, section $sec" ;; esac
done

avc=$(echo "$libs" | grep '/libavcodec\.so' | head -1)
[ -n "$avc" ] || fail "$bin does not link libavcodec (FFmpeg support missing)"
conf=$(grep -a -o -E -e '--prefix=[^[:cntrl:]]*' "$avc" | head -1)
echo "$conf" | grep -q -e '--enable-gpl' || fail "libavcodec's configure line has no --enable-gpl: $conf"
echo "$conf" | grep -q -e '--enable-nonfree' && fail "libavcodec was configured --enable-nonfree"

echo "check-free: OK: $bin and its $(echo "$libs" | wc -l) libraries: no FDK-AAC, no nonfree FFmpeg, nothing from multiverse or restricted"
