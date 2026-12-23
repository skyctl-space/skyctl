#!/bin/bash
# Scenario against the simulators (no hardware): needs `cargo build --release -p skyctl-server` and `cd web && npm run build` first.
# Focus after a meridian flip. Part 1: the automatic flip with guiding, a running lane recording and a focuser that is 150 steps off the simulated
# telescope's best focus (4300): the recording pauses, the mount flips, the Sun is re-centred, the guider recalibrated, THEN the autofocus runs
# (baseline, sweep, check) and only after it ends does the recording go on. Part 2: the same flip with no focuser: no autofocus, the recording
# goes on as before. Exits non-zero when the order or the result is wrong.
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/flip-focus"; rm -rf "$T"; mkdir -p "$T"
PORT=${PORT:-18126}
A=http://127.0.0.1:$PORT/api; J='content-type: application/json'
post(){ curl -s -X "$1" -H "$J" -d "${3:-{\}}" "$A$2"; echo; }
st(){ curl -s $A/status | python3 -c "import sys,json; s=json.load(sys.stdin); $1"; }
FAIL=0
run(){ # $1: with or without a focuser
  rm -rf "$T/data" "$T/c.json"; mkdir -p "$T/data"
  "$R/target/release/skyctl-server" --bind 127.0.0.1:$PORT --web-dir "$R/web/dist" --data-dir "$T/data" --config-file "$T/c.json" >"$T/log-$1" 2>&1 & PID=$!
  trap 'kill $PID 2>/dev/null' EXIT; sleep 1.5
  post PUT /site '{"latitude":40,"longitude":0}' >/dev/null
  M=$(st 'print(s["sky_sun"]["minutes_to_meridian"])')
  LON=$(python3 -c "print(($M-0.6)/4)")   # the Sun crosses the meridian in 0.6 min
  post PUT /site "{\"latitude\":40,\"longitude\":$LON}" >/dev/null
  post POST /camera/open '{"driver":"simulator","id":"sim0"}' >/dev/null
  post PUT /camera/control '{"id":"sim_zoom","value":0.9}' >/dev/null
  if [ "$1" = with ]; then
    post POST /focuser/open '{"driver":"simulator","id":"sim_eaf"}' >/dev/null
    post POST /focuser/move '{"to":4150}' >/dev/null; sleep 3
    echo "focuser at: $(st 'print(s["focuser"]["position"])'); focus after the flip: $(st 'print(s["flip_autofocus"])')"
  fi
  post POST /mount/connect '{"driver":"simulator"}' >/dev/null
  post POST /mount/tracking '{"enabled":true}' >/dev/null; sleep 2
  post POST /tracking/start '{"mode":"limb"}' >/dev/null; sleep 1
  post POST /guiding/calibrate >/dev/null
  for i in $(seq 1 40); do sleep 2; S=$(st 'print(s["guiding"]["state"], bool(s["guiding"]["calibration"]))'); case "$S" in "off True") break;; esac; done; echo "calibrated: $S"
  post POST /guiding/start '{"center":false}' >/dev/null; sleep 4
  post POST /capture/lanes '{"name":"seq","cycles":600,"cycle_interval_s":8,"format":"ser","lanes":[{"name":"disc","exposure_us":2000,"frames":10},{"name":"prom","exposure_us":20000,"frames":5}]}' >/dev/null
  post PUT /mount/autoflip '{"enabled":true,"record_min":5,"flip_min":0.1}' >/dev/null
  for i in $(seq 1 150); do
    sleep 3
    S=$(st 'f=s["flip"]; a=(s.get("focuser") or {}).get("autofocus") or {}; print(s["auto_flip"]["stage"], f["phase"] if f else "-", "focusing" if s["flip_autofocus"]["running"] else "-", a.get("state","-"), s["capture"]["state"], (s["auto_flip"].get("message") or "")[:70])')
    echo "  $S"
    case "$S" in done\ -\ -*) [ "$(st 'print(bool(s["last_flip"] and s["capture"]["state"]!="idle"))')" = True ] && break;; esac
  done
  sleep 3
  st 'import json; l=s["last_flip"]; print("flip:", l.get("result")); print("autofocus:", json.dumps(l.get("autofocus")))'
  cat "$T"/data/logs/*/events.jsonl | python3 -c '
import sys, json
want = ("capture_paused", "flip_done", "flip_autofocus_start", "autofocus_baseline", "autofocus_verify", "autofocus_end", "flip_autofocus_end", "capture_resumed")
seen = []
for l in sys.stdin:
    d = json.loads(l)
    if d["event"] in want:
        seen.append(d["event"]); print(" ", d["t"][11:23], d["event"], json.dumps(d["detail"])[:110])
open(sys.argv[1], "w").write(" ".join(seen))' "$T/order-$1"
  kill $PID 2>/dev/null; wait $PID 2>/dev/null
}

echo "== with a focuser (150 steps off focus)"; run with
O=$(cat "$T/order-with")
python3 - "$O" <<'EOF' || FAIL=1
import sys
ev = sys.argv[1].split()
need = ["capture_paused", "flip_done", "flip_autofocus_start", "autofocus_baseline", "autofocus_end", "flip_autofocus_end", "capture_resumed"]
pos = [ev.index(n) if n in ev else -1 for n in need]
ok = all(p >= 0 for p in pos) and pos == sorted(pos)
print("order:", "OK" if ok else "WRONG", ev)
sys.exit(0 if ok else 1)
EOF
echo "== without a focuser"; run without
O=$(cat "$T/order-without")
case "$O" in *flip_autofocus_start*) echo "order: WRONG (an autofocus ran with no focuser)"; FAIL=1;; *capture_resumed*) echo "order: OK $O";; *) echo "order: WRONG $O"; FAIL=1;; esac
exit $FAIL
