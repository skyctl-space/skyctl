#!/bin/bash
# Scenario against the simulators (no hardware): needs `cargo build --release -p skyctl-server` and `cd web && npm run build` first.
# An alt-az mount: no meridian flip, a calibration with its altitude and no pier side, guiding that holds. Exits non-zero on a wrong answer.
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/altaz"; rm -rf "$T"; mkdir -p "$T"
SKYCTL_SIM_MOUNT_ALTAZ=1 "${SKYCTL_BIN:-$R/target/release/skyctl-server}" --bind 127.0.0.1:18131 --web-dir "$R/web/dist" --data-dir "$T/data" --config-file "$T/c.json" >"$T/log" 2>&1 & PID=$!
trap 'kill $PID 2>/dev/null' EXIT; sleep 1.5
A=http://127.0.0.1:18131/api; J='content-type: application/json'; FAIL=0
post(){ curl -s -X "$1" -H "$J" -d "${3:-{\}}" "$A$2"; echo; }
st(){ curl -s $A/status | python3 -I -c "import sys,json; s=json.load(sys.stdin); $1"; }
expect(){ if [ "$2" = "$3" ]; then echo "ok   $1: $2"; else echo "FAIL $1: $2 (wanted $3)"; FAIL=1; fi; }
# a site where the Sun is about two hours past the meridian now
LON=$(python3 -I -c "import time; u=(time.time()/3600)%24; print(round(((14-u)*15+180)%360-180,2))")
post PUT /site "{\"latitude\":10,\"longitude\":$LON}" >/dev/null
post POST /camera/open '{"driver":"simulator","id":"sim0"}' >/dev/null
post PUT /camera/control '{"id":"sim_zoom","value":0.9}' >/dev/null
post POST /mount/connect '{"driver":"simulator"}' >/dev/null
post POST /mount/goto '{"target":"sun","confirm":true,"allow_unsynced_clock":true,"allow_below_horizon":true}' >/dev/null; sleep 5
post POST /mount/tracking '{"enabled":true}' >/dev/null; sleep 3
expect "the mount says alt-az" "$(st 'print(s["mount"]["alt_az"])')" True
post POST /tracking/start '{"mode":"limb"}' >/dev/null; sleep 1
echo "a flip is refused:"; post POST /mount/flip '{"record_only":true}'
post POST /guiding/calibrate >/dev/null
for i in $(seq 1 60); do sleep 2; S=$(st 'print(s["guiding"]["state"], bool(s["guiding"]["calibration"]))'); case "$S" in "off True") break;; esac; done
expect "calibrated" "$S" "off True"
expect "the calibration keeps its altitude" "$(st 'print(s["guiding"]["calibration"]["altaz"]["altitude_deg"] is not None)')" True
post POST /guiding/start >/dev/null; sleep 40
expect "guiding" "$(st 'print(s["guiding"]["state"])')" guiding
st 'print("error px", s["guiding"]["error_px"])'
exit $FAIL
