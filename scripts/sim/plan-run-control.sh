#!/bin/bash
# Scenario against the simulators (no hardware): a plan run is paused, resumed, a target skipped and the night ended.
# Needs `cargo build --release -p skyctl-server` and `cd web && npm run build` first. BIN and PORT may be overridden.
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/plan-run-control"; rm -rf "$T"; mkdir -p "$T/data"
BIN="${BIN:-$R/target/release/skyctl-server}"; PORT="${PORT:-18116}"
"$BIN" --bind 127.0.0.1:$PORT --web-dir "$R/web/dist" --data-dir "$T/data" --config-file "$T/c.json" >"$T/log" 2>&1 & PID=$!
trap 'kill $PID 2>/dev/null' EXIT; sleep 1.5
A=http://127.0.0.1:$PORT/api; J='content-type: application/json'
post() { curl -s -X POST -H "$J" -d "$2" "$A/$1"; echo; }
run() { curl -s $A/status | python3 -c "import sys,json; p=json.load(sys.stdin).get('plan_run') or {}; print('  run:', p.get('state'), 'target', p.get('target_index'), '/', p.get('targets_total'), 'pending', p.get('pending'), 'frames', sum(f['done'] for f in p.get('frames', [])), '-', p.get('message'))"; }
post camera/open '{"driver":"simulator","id":"sim_cooled"}' >/dev/null; sleep 2
# a place where it is night now: the longitude where the local time is about midnight
LON=$(python3 -c "import time; h=(time.time()%86400)/3600; print(round(((24-h)%24)*15 if (24-h)%24<=12 else ((24-h)%24-24)*15, 2))")
curl -s -X PUT -H "$J" -d "{\"latitude\":50,\"longitude\":$LON}" $A/site; echo
post mount/connect '{"driver":"simulator"}' >/dev/null; sleep 2
# two objects of your own near the pole: up at any hour (the answer is kept in OBJ)
object() {
  local rev; rev=$(curl -s $A/sky/user-objects | python3 -c "import sys,json; print(json.load(sys.stdin)['rev'])")
  curl -s -X POST -H "$J" -H "If-Match: \"$rev\"" -d "{\"name\":\"Sim field $1\",\"ra_deg\":45,\"dec_deg\":$1}" $A/sky/user-objects >"$T/obj"
  OBJ=$(python3 -c "import sys,json; print(json.load(open(sys.argv[1]))['object']['id'])" "$T/obj")
}
object 75; ONE=$OBJ; object 80; TWO=$OBJ
PLAN=$(python3 - "$ONE" "$TWO" <<'PY'
import json,sys
block={"filter":None,"exposure_s":1,"count":20,"enabled":True}
targets=[{"object":{"id":i},"blocks":[block],"centre_on_start":False} for i in sys.argv[1:]]
print(json.dumps({"name":"Sim night","form":{"targets":targets,"start":{"when_sun_below_deg":0},"end":{"when_sun_above_deg":0,"then":"park","cooler_off":False}}}))
PY
)
ID=$(curl -s -X POST -H "$J" -d "$PLAN" $A/plans | python3 -c "import sys,json; print(json.load(sys.stdin)['id'])")
echo "start"; post run "{\"plan_id\":\"$ID\"}"; sleep 15; run
echo "pause"; post run/active/pause '{}'; sleep 5; run
# confirm: at some hours the pause is past the flip limit (tracking off), and then Resume goes to the target again
echo "resume"; post run/active/resume '{"confirm":true}'; sleep 5; run
echo "skip (without confirm, then with)"; post run/active/skip '{}'; post run/active/skip '{"confirm":true}'; sleep 30; run
echo "end the night"; post run/active/end '{"confirm":true}'; sleep 15; run
curl -s $A/status | python3 -c "import sys,json; print('  mount:', json.load(sys.stdin)['mount'].get('park'))"
