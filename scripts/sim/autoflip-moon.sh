#!/bin/bash
# Scenario against the simulators (no hardware): the Moon profile's automatic meridian flip follows the MOON's meridian and
# restores the LUNAR tracking rate. The simulated camera shows a disc, which stands in for the Moon.
# Needs `cargo build --release -p skyctl-server` and `cd web && npm run build` first.
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/autoflip-moon"; rm -rf "$T"; mkdir -p "$T"
"$R/target/release/skyctl-server" --bind 127.0.0.1:18114 --web-dir "$R/web/dist" --data-dir "$T/data" --config-file "$T/c.json" >"$T/log" 2>&1 & PID=$!
trap 'kill $PID 2>/dev/null' EXIT; sleep 1.5
A=http://127.0.0.1:18114/api; J='content-type: application/json'
post(){ curl -s -X "$1" -H "$J" -d "${3:-{\}}" "$A$2"; echo; }
st(){ curl -s $A/status | python3 -c "import sys,json; s=json.load(sys.stdin); $1"; }
post PUT /profile '{"id":"moon"}' >/dev/null
# Put the site where the Moon crosses the meridian in 0.6 min. The status is published a little after a PUT, so each turn waits for the site it asked for to
# be the one the status shows before it reads the Moon's minutes (reading at once gave the minutes of the PREVIOUS site, and the script's three corrections
# missed the window at some hours of the day: #1424); the answer is then checked, and the scenario stops with a clear message when the Moon cannot be placed.
LON=0; PLACED=""
for i in 1 2 3 4 5 6 7 8; do   # move the site east or west by the minutes left (4 min per degree, a little more for the Moon)
  post PUT /site "{\"latitude\":40,\"longitude\":$LON}" >/dev/null
  M=""
  for w in $(seq 1 40); do
    M=$(st "import sys
if abs(s['site']['longitude'] - ($LON)) > 1e-6 or s.get('flip_target') is None or s['flip_target']['id'] != 'moon': sys.exit(1)
print(s['flip_target']['minutes_to_meridian'])") && break
    M=""; sleep 0.25
  done
  [ -n "$M" ] || { echo "FAIL: the status never showed the Moon as the flip target at the site (longitude $LON)"; exit 1; }
  if python3 -c "import sys; sys.exit(0 if abs($M-0.6) < 0.25 else 1)"; then PLACED=yes; break; fi
  LON=$(python3 -c "print($LON + ($M-0.6)/4*0.966)")
done
[ -n "$PLACED" ] || { echo "FAIL: the Moon could not be placed 0.6 min from the meridian (last: $M min at longitude $LON): the scenario cannot test the flip"; exit 1; }
echo "target: $(st 'print(s["flip_target"]["name"], s["flip_target"]["rate"], round(s["flip_target"]["minutes_to_meridian"],2), "min; the Sun is", round(s["sky_sun"]["minutes_to_meridian"],1), "min")')"
post POST /camera/open '{"driver":"simulator","id":"sim0"}' >/dev/null
post PUT /camera/control '{"id":"sim_zoom","value":0.9}' >/dev/null
post POST /mount/connect '{"driver":"simulator"}' >/dev/null
# The mount's own hour angle decides the flip (not the sky's): the simulated mount starts wherever the clock puts it, so at most hours of the day it is nowhere
# near the Moon and the flip never came (#1424). A Go to the Moon puts it there, whatever the hour, and the scenario waits for the slew to end.
post POST /mount/goto '{"target":"moon","confirm":true,"allow_unsynced_clock":true,"allow_below_horizon":true}' >/dev/null
for i in $(seq 1 60); do sleep 1; [ "$(st 'print(s["goto"] is None and s["mount"]["slewing"] is not True)')" = "True" ] && break; done
post POST /mount/tracking '{"enabled":true}' >/dev/null; sleep 2
post POST /tracking/start '{"mode":"limb"}' >/dev/null; sleep 1
post PUT /mount/autoflip '{"enabled":true,"record_min":5,"flip_min":0.1}'
for i in $(seq 1 40); do sleep 3; S=$(st 'f=s["flip"]; print(s["auto_flip"]["stage"], f["phase"] if f else "-", round(s["flip_target"]["minutes_to_meridian"],2), s["mount"]["rate"], s["error"])'); echo "  $S"; case "$S" in done\ -*) break;; esac; done
st 'l=s["last_flip"]; print("result:", l.get("result")); print("recorded for:", l["pre"].get("target")); print("mount rate after the flip:", s["mount"]["rate"])'
