#!/bin/bash
# A night of power cuts on the real binary (docs/project/deep-sky/persistent-run-testing.md, "A night of power cuts on the real binary").
# Scenario against the simulators (no hardware). It builds nothing: it needs the server built WITH the crash points,
#   cargo build --release -p skyctl-server --features sim-faults
# (never the package: the feature aborts the process at SKYCTL_CRASH_AT), and `cd web && npm run build` if you want the page (the API needs none).
#
# A model night: two targets, 1 s frames, a plan that ends by itself. A seed picks N crash points; for each the script starts the server with
# SKYCTL_CRASH_AT=<point>[:<count>], waits for the process to abort (a power cut: no destructors), starts it again on the SAME data folder, presses
# Resume through the API when the status says the run waits (as a person would), and checks the folder at the end:
#   * no `.part` file is left behind and no frame file is listed twice;
#   * every line of every run journal parses (`{json}#<crc32>`), `n` goes 1, 2, 3 without a gap;
#   * the run is no longer active, and the frames on the drive are the plan's, or fewer because a cut cost the frame in hand (never more);
#   * after the restart the box answered (the API is up).
# A point that this night never reaches (the process does not abort in time) is reported "not reached", not as a failure.
# Prints the seed; `SEED=<n>` runs the same cuts again. Exits non-zero on the first wrong answer (after all rounds are run and printed).
# Env: BIN, PORT, SEED, ROUNDS (default 6), WEB (the web folder; an empty one is used if there is none), KEEP=1 keeps the folders.
R="$(cd "$(dirname "$0")/../.." && pwd)"; T="${TMPDIR:-/tmp}/skyctl-sim/power-cut-night"; rm -rf "$T"; mkdir -p "$T"
BIN="${BIN:-$R/target/release/skyctl-server}"; PORT="${PORT:-18131}"; ROUNDS="${ROUNDS:-6}"; SEED="${SEED:-$(( $(date +%s) % 100000 ))}"
WEB="${WEB:-$R/web/dist}"; [ -d "$WEB" ] || { WEB="$T/web"; mkdir -p "$WEB"; echo '<!doctype html>' >"$WEB/index.html"; }
A=http://127.0.0.1:$PORT/api; J='content-type: application/json'
FRAMES=4; TARGETS=2; PLANNED=$((FRAMES * TARGETS))
# the points a night of this shape reaches, and how often: name[:nth]. The picks below are seeded.
POINTS=(
  run.start.before_run_started run.active.before_rename run.active.after_rename
  run.document.before_rename run.state.before_rename:2 run.state.after_rename:3
  run.journal.mid_line:3 run.journal.before_sync:4 run.journal.after_sync:5 run.journal.after_sync:12
  run.frame.before_line:2 run.frame.after_line:2 run.frame.before_line:5
  fits.part_written:2 fits.part_synced:3 fits.renamed:2
)
PID=""
stop() { [ -n "$PID" ] && kill "$PID" 2>/dev/null && wait "$PID" 2>/dev/null; PID=""; }
trap 'stop' EXIT
start() { # $1 data dir, $2 optional crash spec
  if [ -n "$2" ]; then SKYCTL_CRASH_AT="$2" "$BIN" --bind 127.0.0.1:$PORT --web-dir "$WEB" --data-dir "$1" --config-file "$1/c.json" >>"$1/log" 2>&1 & PID=$!
  else "$BIN" --bind 127.0.0.1:$PORT --web-dir "$WEB" --data-dir "$1" --config-file "$1/c.json" >>"$1/log" 2>&1 & PID=$!; fi
  for _ in $(seq 1 60); do curl -sf $A/status >/dev/null && return 0; kill -0 "$PID" 2>/dev/null || return 1; sleep 0.5; done; return 1
}
post() { curl -s -X POST -H "$J" -d "$2" "$A/$1"; }
js() { python3 -c "import sys,json; d=json.load(sys.stdin); $1" 2>/dev/null; }
pick() { python3 - "$SEED" "$1" "${#POINTS[@]}" <<'PY'
import random,sys
r=random.Random(int(sys.argv[1])); print(*[r.randrange(int(sys.argv[3])) for _ in range(int(sys.argv[2]))])
PY
}
# the devices and the site: a box that restarts has its camera and mount connected again by the person or the box's own settings; the simulators need telling
devices() {
  post camera/open '{"driver":"simulator","id":"sim_cooled"}' >/dev/null; sleep 1
  local lon; lon=$(python3 -c "import time; h=(time.time()%86400)/3600; print(round(((24-h)%24)*15 if (24-h)%24<=12 else ((24-h)%24-24)*15, 2))")
  curl -s -X PUT -H "$J" -d "{\"latitude\":50,\"longitude\":$lon}" $A/site >/dev/null
  post mount/connect '{"driver":"simulator"}' >/dev/null; sleep 1
}
# plan and run on a fresh server; prints nothing; the server may abort at any call
begin() {
  devices
  local ids="" d rev id
  for d in 75 80; do
    rev=$(curl -s $A/sky/user-objects | js "print(d['rev'])")
    id=$(curl -s -X POST -H "$J" -H "If-Match: \"$rev\"" -d "{\"name\":\"Cut field $d\",\"ra_deg\":45,\"dec_deg\":$d}" $A/sky/user-objects | js "print(d['object']['id'])")
    ids="$ids $id"
  done
  local plan; plan=$(python3 - $ids <<PY
import json,sys
block={"filter":None,"exposure_s":1,"count":$FRAMES,"enabled":True}
targets=[{"object":{"id":i},"blocks":[block],"centre_on_start":False} for i in sys.argv[1:]]
print(json.dumps({"name":"Power cut night","form":{"targets":targets,"start":{"when_sun_below_deg":0},"end":{"when_sun_above_deg":0,"then":"park","cooler_off":False}}}))
PY
)
  local pid; pid=$(curl -s -X POST -H "$J" -d "$plan" $A/plans | js "print(d['id'])")
  post run "{\"plan_id\":\"$pid\"}" >/dev/null
}
fail=0; reached=0; n=0
echo "power-cut-night: seed $SEED, $ROUNDS rounds, binary $BIN"
for idx in $(pick "$ROUNDS"); do
  n=$((n+1)); spec="${POINTS[$idx]}"; D="$T/round$n"; mkdir -p "$D"
  printf 'round %d: cut at %s ... ' "$n" "$spec"
  if ! start "$D" "$spec"; then echo "FAIL (the server did not start; see $D/log)"; fail=1; continue; fi
  begin
  # the cut: the process aborts when the point is reached (at most 90 s)
  for _ in $(seq 1 180); do kill -0 "$PID" 2>/dev/null || break; sleep 0.5; done
  if kill -0 "$PID" 2>/dev/null; then echo "not reached"; stop; continue; fi
  wait "$PID" 2>/dev/null; PID=""; reached=$((reached+1))
  # power back: the same folder, no cut armed
  if ! start "$D" ""; then echo "FAIL (the server did not come back; see $D/log)"; fail=1; continue; fi
  devices
  # a person presses Resume when the run waits; otherwise the run carries on by itself
  done_run=0
  for _ in $(seq 1 240); do
    st=$(curl -s $A/status)
    phase=$(echo "$st" | js "print((d.get('run_recovery') or {}).get('phase') or '')")
    if [ "$phase" = "waiting_for_resume" ]; then
      rid=$(echo "$st" | js "print(d['run_recovery']['run_id'])"); post "run/$rid/resume" '{"confirm":true}' >/dev/null
    fi
    # the run is over when the box has no active run any more (`runs/active` is removed or empty)
    if [ -z "$(cat "$D"/runs/active 2>/dev/null)" ]; then done_run=1; break; fi
    sleep 0.5
  done
  stop
  # the checks on what is on the disk
  out=$(python3 - "$D" "$PLANNED" <<'PY'
import os,sys,json,re,zlib
root,planned=sys.argv[1],int(sys.argv[2]); bad=[]; frames=[]
for dp,dn,fn in os.walk(root):
    for f in fn:
        p=os.path.join(dp,f)
        if f.endswith('.part'): bad.append('a .part file was left: '+p)
        if f.lower().endswith(('.fits','.fit')) and 'recovered' not in f and not f.endswith('.part'): frames.append(os.path.relpath(p,root))
        if f=='run.journal':
            last=0
            for i,l in enumerate(open(p,'rb').read().split(b'\n')):
                if not l: continue
                body,_,crc=l.rpartition(b'#')
                ok=_==b'#' and int(crc,16)==zlib.crc32(body)&0xffffffff
                try: n=json.loads(body)['n']
                except Exception: ok=False; n=None
                if not ok:
                    # only the LAST line may be half written (a cut mid-append)
                    if any(x for x in open(p,'rb').read().split(b'\n')[i+1:]): bad.append(f'a bad line in the middle of {p}: {i+1}')
                    break
                if n!=last+1: bad.append(f'a gap in n at line {i+1} of {p}'); break
                last=n
if len(frames)!=len(set(frames)): bad.append('a frame file name twice')
if len(frames)>planned: bad.append(f'{len(frames)} frames, the plan has {planned}')
print(len(frames)); [print(b) for b in bad]
PY
)
  nfr=$(echo "$out" | head -1); probs=$(echo "$out" | tail -n +2)
  if [ -n "$probs" ] || [ "$done_run" != 1 ]; then
    echo "FAIL (frames $nfr of $PLANNED; run over: $done_run)"; [ -n "$probs" ] && echo "$probs" | sed 's/^/    /'; fail=1
  else echo "ok (frames $nfr of $PLANNED)"; fi
done
echo "$reached of $n cuts were reached"
[ "$reached" -gt 0 ] || { echo "FAIL: no crash point was reached (is the binary built with --features sim-faults?)"; fail=1; }
[ "${KEEP:-}" = 1 ] || { [ "$fail" = 0 ] && rm -rf "$T"; }
exit $fail
