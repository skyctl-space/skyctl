#!/usr/bin/env bash
# End-to-end smoke test against the built-in simulators (no hardware needed).
# Usage: scripts/smoke.sh [path-to-server-binary] [data-dir]     starts a local server
#        SMOKE_URL=http://<pi-name>.local:8080 scripts/smoke.sh     tests an already running server
set -u
BIN="${1:-./target/release/skyctl-server}"
DATA="${2:-./data-smoke}"
PORT=18080
if [ -n "${SMOKE_URL:-}" ]; then
  BASE="$SMOKE_URL"; REMOTE=1
else
  BASE="http://127.0.0.1:$PORT"; REMOTE=0
  rm -rf "$DATA" "$DATA.config.json"
  # own settings file: the server remembers camera settings etc., and a test must start from a clean slate
  # SKYCTL_CRASH_AT names a crash point of a sim-faults build; the binary under test must ignore it (persistent-run-testing.md). A FITS frame is
  # saved in this run, so a build that had the feature would abort at the first one and the check at the end would fail.
  SKYCTL_CRASH_AT=fits.part_written:1 "$BIN" --bind "127.0.0.1:$PORT" --data-dir "$DATA" --config-file "$DATA.config.json" >"$DATA.log" 2>&1 &
  PID=$!
  trap 'kill $PID 2>/dev/null; wait $PID 2>/dev/null' EXIT
  sleep 1.5
fi
A="$BASE/api"

call() { # method path [json]
  curl -s -X "$1" -H 'content-type: application/json' -d "${3:-{\}}" "$A$2"; echo
}
state() {
  curl -s "$A/status" | python3 -c '
import sys, json
s = json.load(sys.stdin)
c = s["camera"] or {}
t = s["tracking"]
sun = s.get("sun")
print("  sun=%s" % (None if not sun else "(%.0f,%.0f) r=%.0f partial=%s" % (sun["pos"]["x"], sun["pos"]["y"], sun["radius"], sun["partial"])))
print("  guiding=%s calibrated=%s err_px=%s tracking=%s capture=%s/%s error=%s fps=%.1f mean=%.2f" % (
    s["guiding"]["state"], bool(s["guiding"]["calibration"]), s["guiding"]["error_px"],
    (t or {}).get("mode"), s["capture"]["state"], s["capture"]["phase"], s["error"],
    c.get("fps", 0), c.get("mean", 0)))
'
}

echo "== cameras";            curl -s "$A/cameras"; echo
# the sky (the search reads the pack first, so the setup then says it is ready): no pack in a build tree (503, "no sky data yet"), the pack of the package when installed; the setup answers either way
echo "== sky search";         curl -s "$A/sky/objects?q=m31" | python3 -c 'import sys,json; s=json.load(sys.stdin); print("  first=%s" % ((s.get("objects") or [{}])[0].get("id") or s.get("error")))'
echo "== sky setup";          curl -s "$A/sky/setup" | python3 -c 'import sys,json; s=json.load(sys.stdin); print("  pack=%s colour=%s profile=%s" % (s["pack"]["state"], (s.get("colour") or {}).get("state"), s["profile"]))'
# the skyview component is served read-only under /sky/skyview/<version>/ and nothing else under /sky/: an unknown version or path is a 404 with nosniff, never the page
echo "== skyview route";      curl -s -o /dev/null -D - "$BASE/sky/skyview/0.0.0/skyview_wasm_bg.wasm" | tr -d '\r' | awk 'NR==1{print "  " $0} tolower($1)=="x-content-type-options:"{print "  nosniff=" $2}'
echo "== open camera";        call POST /camera/open '{"driver":"simulator","id":"sim0"}'
echo "== connect mount";      call POST /mount/connect '{"driver":"simulator"}'
echo "== mount tracking on";  call POST /mount/tracking '{"enabled":true}'
sleep 1
echo "== track sun disc";     call POST /tracking/start '{"mode":"sun_disc"}'
echo "== calibrate";          call POST /guiding/calibrate
sleep 12; state
echo "== knock the Sun off centre (slew primary 2s), then centre & guide"
call POST /guiding/stop
call POST /mount/slew '{"axis":"primary","speed":8}'; sleep 2
call POST /mount/slew '{"axis":"primary","speed":0}'; sleep 1; state
call POST /guiding/start '{"center":true}'
sleep 25; state
echo "== single frame";       call POST /capture/single '{"name":"smoke"}'
sleep 2; state
echo "== sequence (30 frames)"; call POST /capture/sequence '{"name":"smoke","frames":30}'
sleep 6; state
echo "== scheduled bursts: 3 x 20 frames every 4 s (RAM buffer -> writer thread)"
call POST /capture/bursts '{"name":"smoke","frames":20,"interval_s":4,"bursts":3}'
sleep 2; curl -s "$A/status" | python3 -c 'import sys,json; c=json.load(sys.stdin)["capture"]; print("  mid-run: state=%s burst=%s/%s %s buffer=%s/%s disk=%.0f MB/s" % (c["state"],c["burst"],c["bursts_total"],c["phase"],c["buffer_queued"],c["buffer_capacity"],c["disk_mb_s"]))'
sleep 14; state
echo "== PNG-folder burst (10 frames)"
call POST /capture/sequence '{"name":"smokepng","frames":10,"format":"png"}'
sleep 6; state
echo "== flats: switch sim to flat scene, stop tracking"
call POST /tracking/stop
call PUT /camera/control '{"id":"sim_scene","value":1}'
call PUT /camera/control '{"id":"exposure_us","value":300}'
call POST /capture/flats '{"name":"smoke","frames":10,"level":0.5}'
sleep 8; state
echo "== error handling (expect 400s)"
call POST /capture/flats '{"frames":0}'
call POST /guiding/start
if [ "$REMOTE" = 0 ]; then
  echo "== the simulator-only routes are off without SKYCTL_TEST_ROUTES=1 (expect 404)"
  code=$(curl -s -o /dev/null -w "%{http_code}" -X POST -H 'content-type: application/json' -d '{}' "$A/debug/sim-camera-drop")
  echo "  POST /api/debug/sim-camera-drop: HTTP $code"
  [ "$code" = 404 ] || { echo "  FAIL: a test route is served in production"; exit 1; }
fi
echo "== preview"
curl -s -o /dev/null -w "snapshot: HTTP %{http_code}, %{size_download} bytes\n" "$BASE/snapshot.jpg"
echo "== files"
curl -s "$A/files" | python3 -c 'import sys,json; [print("  %s (%d bytes)" % (f["path"], f["size"])) for f in json.load(sys.stdin)[:12]]'
if [ "$REMOTE" = 0 ]; then
  echo "== the binary ignores SKYCTL_CRASH_AT (crash points are compiled out without the sim-faults feature)"
  nfits=$(find "$DATA" -name '*.fits' ! -name '*.part' 2>/dev/null | wc -l | tr -d ' ')
  if kill -0 "$PID" 2>/dev/null && [ "$nfits" -gt 0 ]; then
    echo "  still running after $nfits FITS saves with SKYCTL_CRASH_AT=fits.part_written:1"
  else
    echo "  FAIL: the server is gone or saved no FITS (running=$(kill -0 "$PID" 2>/dev/null && echo yes || echo no), fits=$nfits): a crash point is live in this build"; exit 1
  fi
  echo "== server log (warnings/errors)"
  grep -iE "warn|error|panic" "$DATA.log" || echo "  none"
fi
