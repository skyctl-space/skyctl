#!/usr/bin/env bash
# apt-get with a retry for the flakes of a package mirror (not for real errors).
#   scripts/ci/apt-retry.sh update
#   scripts/ci/apt-retry.sh install -y curl ca-certificates git
# Up to 3 tries, 20 s apart, with -o Acquire::Retries=5. A retry of anything but "update" runs "apt-get update" first (the mirror's index moved).
# It repeats only when the output holds a known mirror/network message; any other failure (a package that does not install) fails at once.
# After the last try it fails with the last attempt's output. For tests: APT_RETRY_CMD (default apt-get), APT_RETRY_SLEEP (default 20), APT_RETRY_TRIES (default 3).
set -u
cmd="${APT_RETRY_CMD:-apt-get}"
pause="${APT_RETRY_SLEEP:-20}"
tries="${APT_RETRY_TRIES:-3}"
patterns='Mirror sync|unexpected size|404|Temporary failure|Could not resolve|Connection timed out|Hash Sum mismatch'
log="$(mktemp "${TMPDIR:-/tmp}/apt-retry.XXXXXX")"
trap 'rm -f "$log"' EXIT
n=1
while :; do
  if [ "$n" -gt 1 ] && [ "${1:-}" != update ]; then
    echo "apt-retry: refreshing the package index before try $n"
    "$cmd" -o Acquire::Retries=5 update >"$log" 2>&1 || true
    cat "$log"
  fi
  DEBIAN_FRONTEND=noninteractive "$cmd" -o Acquire::Retries=5 "$@" >"$log" 2>&1
  rc=$?
  cat "$log"
  [ "$rc" -eq 0 ] && exit 0
  if ! grep -Eq "$patterns" "$log"; then
    echo "apt-retry: failed (exit $rc) and it is not a mirror or network message: not retrying"
    exit "$rc"
  fi
  if [ "$n" -ge "$tries" ]; then
    echo "apt-retry: failed after $n tries (exit $rc); the output above is the last attempt"
    exit "$rc"
  fi
  echo "apt-retry: a mirror or network message (try $n of $tries), waiting ${pause} s"
  sleep "$pause"
  n=$((n + 1))
done
