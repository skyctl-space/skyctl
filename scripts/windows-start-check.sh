#!/usr/bin/env bash
# What stage 0 of the Windows port can be asked (ADR 0094), run on a Windows runner in Git Bash against the cross-built skyctl-server.exe:
# it starts, serves the API, gets frames from the simulated camera, talks to the simulated mount, and a recording is refused with its
# reason (there is no frame ring on Windows yet) without taking the server down. Usage: scripts/windows-start-check.sh <skyctl-server.exe>
set -u
BIN="$1"
PORT=18080
A="http://127.0.0.1:$PORT/api"
DATA=./data-windows
"$BIN" --bind "127.0.0.1:$PORT" --data-dir "$DATA" --config-file "$DATA.config.json" >"$DATA.log" 2>&1 &
PID=$!
finish() { kill $PID 2>/dev/null; echo "== server log"; cat "$DATA.log"; }
trap finish EXIT
fail() { echo "FAIL: $1" >&2; exit 1; }
call() { curl -s -X "$1" -H 'content-type: application/json' -d "${3:-{\}}" "$A$2"; echo; }
# waits for the status to satisfy a Python expression over `s`
wait_status() {
  for _ in $(seq 1 60); do
    curl -s "$A/status" | python -c "import sys,json; s=json.load(sys.stdin); sys.exit(0 if ($1) else 1)" 2>/dev/null && return 0
    sleep 0.5
  done
  curl -s "$A/status"; echo
  fail "status never satisfied: $1"
}
for _ in $(seq 1 60); do curl -sf "$A/hello" >/dev/null && break; sleep 0.5; done
curl -sf "$A/hello" >/dev/null || fail "no answer from the server"
echo "== open camera"; call POST /camera/open '{"driver":"simulator","id":"sim0"}'
wait_status '(s.get("camera") or {}).get("fps", 0) > 0'
echo "== connect mount"; call POST /mount/connect '{"driver":"simulator"}'
wait_status 's.get("mount") is not None'
code=$(curl -s -o snapshot.jpg -w '%{http_code}' "http://127.0.0.1:$PORT/snapshot.jpg")
[ "$code" = 200 ] || fail "snapshot: HTTP $code"
echo "== a recording is refused, with its reason, and the server stays up"
call POST /capture/sequence '{"name":"win","frames":5}'
sleep 3
wait_status '"not available on Windows" in (s.get("error") or "")'
curl -s "$A/status" | python -c 'import sys,json; s=json.load(sys.stdin); print("  capture=%s error=%s" % (s["capture"]["state"], s["error"]))'
curl -sf "$A/hello" >/dev/null || fail "the server died"
echo "== Windows start check passed"
