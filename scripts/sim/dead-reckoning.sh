#!/bin/bash
# Scenario against the simulators (no hardware): needs `cargo build --release -p skyctl-server` and `cd web && npm run build` first.
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/dead-reckoning"; rm -rf "$T"; mkdir -p "$T"
"$R/target/release/skyctl-server" --bind 127.0.0.1:18116 --web-dir "$R/web/dist" --data-dir "$T/data" --config-file "$T/c.json" >"$T/log" 2>&1 & PID=$!
trap 'kill $PID 2>/dev/null' EXIT; sleep 1.5
A=http://127.0.0.1:18116/api; J='content-type: application/json'
post(){ curl -s -X "$1" -H "$J" -d "${3:-{\}}" "$A$2"; echo; }
st(){ curl -s $A/status | python3 -c "import sys,json; s=json.load(sys.stdin); $1"; }
post POST /camera/open '{"driver":"simulator","id":"sim0"}' >/dev/null
post PUT /camera/control '{"id":"sim_zoom","value":0.9}' >/dev/null
post POST /mount/connect '{"driver":"simulator"}' >/dev/null
post POST /mount/tracking '{"enabled":true}' >/dev/null; sleep 2
post POST /tracking/start '{"mode":"limb"}' >/dev/null; sleep 1
post POST /guiding/calibrate >/dev/null
for i in $(seq 1 40); do sleep 2; S=$(st 'print(s["guiding"]["state"], bool(s["guiding"]["calibration"]))'); case "$S" in "off True") break;; esac; done
post POST /guiding/start '{"center":false}' >/dev/null
TARGET=$(st 'print(s["guiding"]["target"])')
echo "target $TARGET; guiding 110 s to learn the drift"
for i in $(seq 1 11); do sleep 10; echo -n "."; done; echo
curl -s $A/debug/state | python3 -c "import sys,json; d=json.load(sys.stdin); print('unguided drift', d['unguided_drift_px_s'])"
echo "-- hide the Sun for 50 s"; post PUT /camera/control '{"id":"sim_zoom","value":8}' >/dev/null
for i in 1 2 3 4 5; do sleep 10; st 'print("  lost", s["tracking"]["lost"], "dead", s["guiding"]["dead_reckoning"], "guide", s["guiding"]["state"])'; done
echo "-- back"; post PUT /camera/control '{"id":"sim_zoom","value":0.9}' >/dev/null; sleep 12
st 'sun=s["sun"]["pos"]; t=s["guiding"]["target"]; import math; print("sun at", round(sun["x"]), round(sun["y"]), "target", [round(v) for v in t], "offset px", round(math.hypot(sun["x"]-t[0], sun["y"]-t[1]),1), "guide", s["guiding"]["state"], "err", s["guiding"]["error_px"])'
echo "== events"; cat "$T"/data/logs/*/events.jsonl | python3 -c 'import sys,json
for l in sys.stdin:
    d=json.loads(l)
    if d["event"] in ("tracking_lost","tracking_found","dead_reckoning_start","dead_reckoning_end","dead_reckoning_gave_up","guiding_stop","guiding_resumed"): print(d["t"][11:23], d["event"], json.dumps(d["detail"])[:110])'
