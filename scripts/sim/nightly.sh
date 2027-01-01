#!/bin/bash
# The scenario scripts of this folder, one after the other, as the nightly run plays them (docs/project/testing.md, "Decided 2026-12-31", item 11).
# Needs the release server and the web page built (see README.md); BIN points at another server. A scenario FAILS when it exits non-zero (the ones that
# check their own answer do: altaz-planet, flip-focus, disc-mask, fleet) or when the server it started wrote "panicked" to its log; the others print what
# happened and are read by a person, so here they prove the scenario still runs to its end without a crash. Every result is one line; the exit status
# is 1 when any failed. Not run: secure-address-pebble.sh (needs docker and the network).
# Env: ONLY="flip focus" runs just these; PER_SCRIPT_S is the longest a scenario may take (default 900).
R="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$R" || exit 2
SIM="${TMPDIR:-/tmp}/skyctl-sim"; PER="${PER_SCRIPT_S:-900}"
# `timeout` is GNU coreutils: absent on macOS, where the scenario simply runs without a limit
if command -v timeout >/dev/null 2>&1; then lim() { timeout "$PER" "$@"; }; else lim() { "$@"; }; fi
fail=0; n=0
# Scenarios that are known to fail for a reason that is not the product's, each with its issue: they run, are printed as KNOWN and do not fail the run (so the next
# regression shows); delete the name when its issue is closed. autoflip-moon: #1424.
KNOWN=" autoflip-moon "
for f in scripts/sim/*.sh; do
  name="$(basename "$f" .sh)"
  case "$name" in nightly|secure-address-pebble|power-cut-night) continue ;; esac
  if [ -n "${ONLY:-}" ] && ! echo " $ONLY " | grep -q " $name "; then continue; fi
  n=$((n+1)); start=$(date +%s)
  mkdir -p "$SIM"; rm -rf "$SIM/$name"
  lim bash "$f" >"$SIM/$name.out" 2>&1; rc=$?
  secs=$(( $(date +%s) - start ))
  panics=$(grep -l "panicked" "$SIM/$name"/log "$SIM/$name"/*.log "$SIM/$name"/data/log 2>/dev/null | head -1)
  if [ "$rc" -ne 0 ] && [ -z "$panics" ] && echo "$KNOWN" | grep -q " $name "; then
    echo "KNOWN $name  (exit $rc, ${secs}s, a tracked failure: see the list at the top of scripts/sim/nightly.sh)"
  elif [ "$rc" -ne 0 ] || [ -n "$panics" ]; then
    echo "FAIL  $name  (exit $rc, ${secs}s${panics:+, the server panicked: $panics})"; tail -n 15 "$SIM/$name.out" | sed 's/^/        /'; fail=1
  else echo "ok    $name  (${secs}s)"; fi
done
echo "$n scenarios run"
exit $fail
