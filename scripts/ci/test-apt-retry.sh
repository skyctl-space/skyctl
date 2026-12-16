#!/usr/bin/env bash
# Tests of scripts/ci/apt-retry.sh against a fake apt-get (bash 3.2 compatible). Run by the job "Docs, translations and script checks".
set -u
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/apt-retry-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT
fail=0
# The fake: its behaviour comes from $FAKE_MODE, the calls are counted in $work/calls (one line each).
cat >"$work/fake-apt" <<'FAKE'
#!/bin/sh
echo "$*" >>"$FAKE_DIR/calls"
case "$*" in *" update"|update) exit_update=1 ;; *) exit_update=0 ;; esac
if [ "$exit_update" = 1 ]; then
  [ "$FAKE_MODE" = always-mirror ] && [ -n "${FAKE_UPDATE_FAILS:-}" ] && { echo "E: Hash Sum mismatch"; exit 100; }
  echo "Reading lists"; exit 0
fi
n=$(grep -c -v update "$FAKE_DIR/calls")
case "$FAKE_MODE" in
  flaky) [ "$n" -ge 2 ] && { echo ok; exit 0; }; echo "E: File has unexpected size (1 != 2). Mirror sync in progress?"; exit 100 ;;
  always-mirror) echo "E: Failed to fetch http://x/y  404  Not Found"; exit 100 ;;
  real) echo "E: Unable to locate package nonesuch"; exit 100 ;;
  ok) echo ok; exit 0 ;;
esac
FAKE
chmod +x "$work/fake-apt"
run() { # mode, expected exit, expected non-update calls, expected update calls, then the arguments
  local mode="$1" want_rc="$2" want_inst="$3" want_upd="$4"; shift 4
  : >"$work/calls"
  FAKE_DIR="$work" FAKE_MODE="$mode" APT_RETRY_CMD="$work/fake-apt" APT_RETRY_SLEEP=0 "$here/apt-retry.sh" "$@" >"$work/out" 2>&1
  local rc=$? inst upd
  inst="$(grep -c -v update "$work/calls")"; upd="$(grep -c update "$work/calls")"
  if [ "$rc" != "$want_rc" ] || [ "$inst" != "$want_inst" ] || [ "$upd" != "$want_upd" ]; then
    echo "FAIL $mode $*: exit $rc (want $want_rc), runs $inst (want $want_inst), updates $upd (want $want_upd)"; cat "$work/out"; fail=1
  fi
}
run ok 0 1 0 install -y curl
run flaky 0 2 1 install -y curl                # one mirror flake: an update, then the second try works
run always-mirror 100 3 2 install -y curl      # three tries, an update before each retry, then it fails loudly
run real 100 1 0 install -y nonesuch           # a real error is not repeated
FAKE_UPDATE_FAILS=1 run always-mirror 100 0 3 update  # an update retries without another update
grep -q "last attempt" "$work/out" || { echo "FAIL: no word about the last attempt"; fail=1; }
[ "$fail" = 0 ] && echo "apt-retry tests passed"
exit "$fail"
