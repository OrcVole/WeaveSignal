#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# `just advisories`: known flaws in what we depend on, as the public databases list them today.
# Rust: `cargo deny check advisories` over the one Cargo.lock (what is left in, and why, is in
# deny.toml). The website, the studio app and the public pages: `pnpm audit` over their three
# lockfiles (what is left in, and why, is in pnpm-ignored.txt beside this script). Any advisory
# not listed fails, and so does a check that could not be made (no network, no report).
# Reads the network (the RustSec database, the npm registry's audit service); changes nothing.
# Needs cargo-deny, pnpm 10 and jq. Not in `ci`: it fails when the world changes, not the code, and
# needs the network; the release's gates run it.
#   check.sh [rust|pnpm]        PNPM_IGNORED=<file> and DENY_CONFIG=<file> replace the two lists
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
what=${1:-all}
ignored=${PNPM_IGNORED:-$here/pnpm-ignored.txt}
case $what in all | rust | pnpm) ;; *) echo "usage: $0 [rust|pnpm]" >&2; exit 2 ;; esac
fail=0

if [ "$what" != pnpm ]; then
  echo "== Rust: cargo deny check advisories"
  config=()
  [ -n "${DENY_CONFIG:-}" ] && config=(--config "$DENY_CONFIG")
  (cd "$root" && cargo deny --all-features "${config[@]}" check advisories) || { echo "FAIL  Rust advisories (above), or the check could not be made"; fail=1; }
fi

if [ "$what" != rust ]; then
  [ -r "$ignored" ] || { echo "cannot read $ignored" >&2; exit 2; }
  for dir in docs apps/studio apps/web; do
    echo "== pnpm audit: $dir"
    # Exit 1 means "found something": the report is what is judged. No report is a failure.
    report=$(cd "$root/$dir" && timeout 180 pnpm audit --json 2>&1) || true
    if ! jq -e '(.advisories | type == "object") and (.metadata.vulnerabilities | type == "object")' >/dev/null 2>&1 <<<"$report"; then
      echo "FAIL  $dir: pnpm audit gave no report: $(head -c 300 <<<"$report")"; fail=1; continue
    fi
    found=$(jq -r '.advisories[] | [.github_advisory_id, .severity, .module_name, ([.findings[].version] | unique | join(",")), .title] | @tsv' <<<"$report") ||
      { echo "FAIL  $dir: could not read the report"; fail=1; continue; }
    ids=' '
    while IFS=$'\t' read -r id severity module versions title; do
      [ -n "$id" ] || continue
      ids+="$id "
      if grep -q -E "^$dir $id " "$ignored"; then
        echo "left in  $id ($severity) $module $versions: $(sed -n "s|^$dir $id ||p" "$ignored" | head -1)"
      else
        echo "FAIL  $dir: $id ($severity) $module $versions: $title"; fail=1
      fi
    done <<<"$found"
    while read -r _ id _; do
      [[ $ids == *" $id "* ]] || echo "note  $dir: $id is listed in $(basename "$ignored") and no longer found"
    done < <(grep -E "^$dir GHSA-" "$ignored")
    # A count the lines above did not name (a report in another shape) must not pass.
    total=$(jq '[.metadata.vulnerabilities[]] | add' <<<"$report")
    [ "$total" = 0 ] || [ -n "$found" ] || { echo "FAIL  $dir: $total counted, none named"; fail=1; }
  done
fi
[ "$fail" = 0 ] && echo "ADVISORIES OK" || echo "ADVISORIES FAILED"
exit "$fail"
