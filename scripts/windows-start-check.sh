#!/usr/bin/env bash
# The planetary workflow of the Windows build (ADR 0094), run on a Windows runner in Git Bash against the cross-built skyctl-server.exe with
# skyctl-stack.exe next to it: the server starts and runs the stacker, the simulated camera and mount are used (tracking and a guiding
# calibration), bursts are recorded to SER and stacked from memory through the frame ring and the named pipe, a finished recording is
# stacked from the disk, the file routes answer, and nothing is left behind when the server ends.
# Usage: scripts/windows-start-check.sh <skyctl-server.exe>
set -u
BIN="$1"
PORT=18080
A="http://127.0.0.1:$PORT/api"
DATA=./data-windows
CFG=./cfg-windows
rm -rf "$DATA" "$CFG"; mkdir -p "$CFG"
"$BIN" --bind "127.0.0.1:$PORT" --data-dir "$DATA" --config-file "$CFG/skyctl.json" >"$CFG/server.log" 2>&1 &
PID=$!
finish() { kill $PID 2>/dev/null; echo "== server log"; cat "$CFG/server.log"; echo "== stacker log"; cat "$CFG/stacker.log" 2>/dev/null; }
trap finish EXIT
fail() { echo "FAIL: $1" >&2; exit 1; }
call() { curl -s -X "$1" -H 'content-type: application/json' -d "${3:-{\}}" "$A$2"; echo; }
# the value of a Python expression over the status `s`
value() { curl -s "$A/status" | python -c "import sys,json; s=json.load(sys.stdin); print($1)" 2>/dev/null | tr -d '\r'; }
# waits (up to 90 s) for the expression to be true
wait_status() {
  for _ in $(seq 1 180); do
    [ "$(value "bool($1)")" = True ] && return 0
    sleep 0.5
  done
  curl -s "$A/status"; echo
  fail "status never satisfied: $1"
}
count() { find "$DATA" -name "$1" 2>/dev/null | wc -l | tr -d ' '; }
for _ in $(seq 1 60); do curl -sf "$A/hello" >/dev/null && break; sleep 0.5; done
curl -sf "$A/hello" >/dev/null || fail "no answer from the server"

echo "== open camera"; call POST /camera/open '{"driver":"simulator","id":"sim0"}'
wait_status '(s.get("camera") or {}).get("fps", 0) > 0'
echo "== connect mount"; call POST /mount/connect '{"driver":"simulator"}'
wait_status 's.get("mount") is not None'
code=$(curl -s -o "$CFG/snapshot.jpg" -w '%{http_code}' "http://127.0.0.1:$PORT/snapshot.jpg")
[ "$code" = 200 ] || fail "snapshot: HTTP $code"

echo "== tracking and a guiding calibration on the simulators"
call POST /mount/tracking '{"enabled":true}'; sleep 1
call POST /tracking/start '{"mode":"sun_disc"}'
call POST /guiding/calibrate
wait_status 's["guiding"].get("calibration")'
call POST /tracking/stop

echo "== the stacker is running and connected"
wait_status 's["after_burst"]["stacker_connected"]'
curl -s "$A/stack" | python -c 'import sys,json; s=json.load(sys.stdin); print("  service=%s" % s["service"]); sys.exit(s["service"] != "active")' || fail "the stacker is not reported active"

echo "== what the computer says about itself"
value '"  time zone=%s\n  memory=%s\n  guiding priority=%s\n  storage=%s" % (s.get("server_tz"), s.get("memory"), s["after_burst"].get("guiding_priority"), s.get("storage"))'
curl -s "$A/storage"; echo

wait_idle() { wait_status 's["capture"]["state"] == "idle" and s["after_burst"]["stacking"] == 0'; }

echo "== bursts, video and stack (stacked from memory)"
call PUT /capture/after-burst '{"mode":"video_stack","stack_keep_percent":50}'
call POST /capture/bursts '{"name":"vs","frames":24,"interval_s":3,"bursts":3,"format":"ser"}'
sleep 3; wait_idle; sleep 2
[ "$(count '*_vs_*.ser')" = 3 ] || fail "expected three videos, found $(count '*_vs_*.ser')"
[ "$(count 'stack_*_vs_*.fits')" = 3 ] || fail "expected three stacks, found $(count 'stack_*_vs_*.fits')"
[ "$(value 's["after_burst"]["stacked"]')" = 3 ] || fail "the stacks were not made from memory: $(value 's["after_burst"]')"

echo "== bursts, stack only (no video written)"
call PUT /capture/after-burst '{"mode":"stack_only"}'
call POST /capture/bursts '{"name":"so","frames":24,"interval_s":3,"bursts":2,"format":"ser"}'
sleep 3; wait_idle; sleep 2
[ "$(count '*_so_*.ser')" = 0 ] || fail "a video was written for a stack-only burst"
[ "$(count 'stack_*_so_*.fits')" = 2 ] || fail "expected two stacks, found $(count 'stack_*_so_*.fits')"

echo "== a video alone, stacked from the disk once it is finished"
call PUT /capture/after-burst '{"mode":"video"}'
call POST /capture/sequence '{"name":"disk","frames":30,"format":"ser"}'
sleep 3; wait_idle
[ "$(count '*_disk*.ser.ready')" = 1 ] || fail "no finished recording with its .ready marker"
for _ in $(seq 1 120); do [ "$(count 'stack_*_disk*.fits')" -ge 1 ] && break; sleep 0.5; done
[ "$(count 'stack_*_disk*.fits')" -ge 1 ] || fail "the finished recording was not stacked from the disk"
curl -s "$A/stack" | python -c 'import sys,json; s=json.load(sys.stdin); print("  stacks=%s" % s["total"]); sys.exit(s["total"] < 6)' || fail "the stack page does not list the stacks"
curl -sf "$A/files" >/dev/null || fail "the file manager does not answer"

curl -sf "$A/hello" >/dev/null || fail "the server died"
[ "$(value 's.get("error") or ""')" = "" ] || fail "the status holds an error: $(value 's.get("error")')"

echo "== the web page's diagnostics file"
curl -s "$A/diag" | grep -q '"available":true' || fail "diagnostics are not offered: $(curl -s "$A/diag")"
call POST /diag/collect '{"camera_test":false}'
for _ in $(seq 1 120); do curl -s "$A/diag" | grep -q '"name":"skyctl-diag-' && break; sleep 1; done
curl -sf -o "$CFG/diag.zip" "$A/diag/download" || fail "no diagnostics file: $(curl -s "$A/diag")"
python -I "$(dirname "$0")/windows-diag-check.py" "$CFG/diag.zip" --has summary.txt libraries.txt api/status.json settings.json README.txt --contains "summary.txt=answers on port $PORT" || fail "the diagnostics file"

echo "== the stacker ends with the server"
stackers() { tasklist //FI "IMAGENAME eq skyctl-stack.exe" 2>/dev/null | grep -c skyctl-stack; }
[ "$(stackers)" -ge 1 ] || fail "no stacker process"
taskkill //F //IM skyctl-server.exe >/dev/null
for _ in $(seq 1 20); do [ "$(stackers)" = 0 ] && break; sleep 0.5; done
[ "$(stackers)" = 0 ] || fail "the stacker was left running"
echo "== Windows planetary check passed"
