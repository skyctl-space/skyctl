#!/bin/bash
# Scenario against the simulators (no hardware): needs `cargo build --release -p skyctl-server` and `cd web && npm run build` first
# (SKYCTL_BIN points at another build). Focus after a meridian flip. Part 1: a flip (Flip and re-centre) with guiding and a focuser that is 150
# steps off the simulated telescope's best focus (4300): the Sun is re-centred, the guider recalibrated, THEN the autofocus runs (baseline,
# sweep, check) and the focuser ends near 4300. Part 2: the same flip with no focuser: no autofocus. Exits non-zero when the order or the
# result is wrong. (The simulated mount never turns the picture over, so the automatic flip retries forever here; the automatic flip that pauses
# a recording and lets it go on after the focus is the engine test
# `the_automatic_flip_focuses_after_the_sun_is_framed_and_before_the_recording_goes_on`.)
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/flip-focus"; rm -rf "$T"; mkdir -p "$T"
PORT=${PORT:-18126}
A=http://127.0.0.1:$PORT/api; J='content-type: application/json'
post(){ curl -s -X "$1" -H "$J" -d "${3:-{\}}" "$A$2"; echo; }
st(){ curl -s $A/status | python3 -c "import sys,json; s=json.load(sys.stdin); $1"; }
FAIL=0
run(){ # $1: with or without a focuser
  rm -rf "$T/data" "$T/logs" "$T/c.json"; mkdir -p "$T/data"
  "${SKYCTL_BIN:-$R/target/release/skyctl-server}" --bind 127.0.0.1:$PORT --web-dir "$R/web/dist" --data-dir "$T/data" --config-file "$T/c.json" >"$T/log-$1" 2>&1 & PID=$!
  trap 'kill $PID 2>/dev/null' EXIT; sleep 1.5
  post PUT /site '{"latitude":40,"longitude":0}' >/dev/null
  post POST /camera/open '{"driver":"simulator","id":"sim0"}' >/dev/null
  post PUT /camera/control '{"id":"sim_zoom","value":0.9}' >/dev/null
  if [ "$1" = with ]; then
    post POST /focuser/open '{"driver":"simulator","id":"sim_eaf"}' >/dev/null
    post POST /focuser/move '{"to":4150}' >/dev/null; sleep 3
    post PUT /mount/flip-autofocus '{"span":300}' >/dev/null   # the default span is what the focuser learned (100 steps on the simulator): 150 steps off is past its edge, so say how far to look
    echo "focuser at: $(st 'print(s["focuser"]["position"])'); focus after the flip: $(st 'print(s["flip_autofocus"])')"
  fi
  post POST /mount/connect '{"driver":"simulator"}' >/dev/null
  post POST /mount/tracking '{"enabled":true}' >/dev/null; sleep 2
  post POST /tracking/start '{"mode":"limb"}' >/dev/null; sleep 1
  post POST /guiding/calibrate >/dev/null
  for i in $(seq 1 40); do sleep 2; S=$(st 'print(s["guiding"]["state"], bool(s["guiding"]["calibration"]))'); case "$S" in "off True") break;; esac; done; echo "calibrated: $S"
  post POST /guiding/start '{"center":false}' >/dev/null; sleep 4
  post POST /mount/flip '{"confirm":true}' >/dev/null
  for i in $(seq 1 150); do
    sleep 3
    S=$(st 'f=s["flip"]; a=(s.get("focuser") or {}).get("autofocus") or {}; print(f["phase"] if f else "-", "focusing" if s["flip_autofocus"]["running"] else "-", a.get("state","-"), (a.get("message") or "")[:70])')
    echo "  $S"
    case "$S" in "- - "*) [ "$i" -gt 3 ] && break;; esac
  done
  sleep 2
  st 'import json; l=s["last_flip"]; print("flip:", l.get("result")); print("autofocus:", json.dumps(l.get("autofocus"))); print("focuser now:", (s.get("focuser") or {}).get("position"))'
  cat "$T"/logs/*/events.jsonl "$T"/data/logs/*/events.jsonl 2>/dev/null | python3 -c '
import sys, json
want = ("flip_done", "flip_autofocus_start", "autofocus_baseline", "autofocus_verify", "autofocus_end", "flip_autofocus_end")
seen = []
for l in sys.stdin:
    d = json.loads(l)
    if d["event"] in want:
        seen.append(d["event"]); print(" ", d["t"][11:23], d["event"], json.dumps(d["detail"])[:110])
open(sys.argv[1], "w").write(" ".join(seen))' "$T/order-$1"
  st 'import json; print(json.dumps(s["last_flip"].get("autofocus")))' > "$T/af-$1"
  kill $PID 2>/dev/null; wait $PID 2>/dev/null
}

echo "== with a focuser (150 steps off focus)"; run with
python3 - "$(cat "$T/order-with")" "$(cat "$T/af-with")" <<'EOF' || FAIL=1
import sys, json
ev = sys.argv[1].split()
af = json.loads(sys.argv[2])
need = ["flip_done", "flip_autofocus_start", "autofocus_baseline", "autofocus_verify", "autofocus_end", "flip_autofocus_end"]
pos = [ev.index(n) if n in ev else -1 for n in need]
ok = all(p >= 0 for p in pos) and pos == sorted(pos)
good = bool(af) and af.get("state") == "done" and abs((af.get("to") or 0) - 4300) <= 60
print("order:", "OK" if ok else "WRONG", ev)
print("result:", "OK" if good else "WRONG", af)
sys.exit(0 if ok and good else 1)
EOF
echo "== without a focuser"; run without
O=$(cat "$T/order-without")
case "$O" in *flip_autofocus_start*) echo "order: WRONG (an autofocus ran with no focuser)"; FAIL=1;; *flip_done*) echo "order: OK $O";; *) echo "order: WRONG $O"; FAIL=1;; esac
echo "exit $FAIL"; exit $FAIL
