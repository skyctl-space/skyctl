#!/usr/bin/env bash
# Run on your Mac what CI would run for this branch, all the lanes side by side, so a pull request goes to CI only when it is already green here.
# See docs/project/development.md, "Run all of CI before you push".
#
#   scripts/local-ci.sh                       # the lanes the diff against origin/main needs (scripts/ci-scope.sh), three host lanes at a time
#   scripts/local-ci.sh --only rust --only pw # only these lanes
#   scripts/local-ci.sh --rerun-failed        # only what failed in the last run (for the browser tests: only the failed spec files)
#   scripts/local-ci.sh --shards 1,3 --watch-ci 812
#   scripts/local-ci.sh --list                # print the lanes this diff needs and stop
#
# Lanes: docs (the "Docs, translations and script checks" job: guide pages, i18n, HTML sinks, theme contrast, location hop, old name, script tests),
#   rust and scen (the two unit-test jobs of CI: everything else plus the QHY tests, and the engine scenarios; the OpenAPI test is in rust), fmt and clippy (--lint only),
#   licences (scripts/check-licences.mjs, when the scope says so), web (npm ci, type-check, production build, lint), smoke (release server + stacker, scripts/smoke.sh), pw (the browser tests, in Colima, through
#   scripts/local-playwright.sh), slow (the real-time eclipse simulations and the slow scenarios: CI runs them on pushes to main only, so only with --slow).
# Not reproducible here: the arm64 and amd64 package builds and the install tests in Debian and Ubuntu containers (CI only; the amd64 containers are slow
# under Colima on Apple silicon), and the merge queue.
#
# Options:
#   --base REF        diff against REF (default origin/main; the merge base, plus uncommitted and new files)
#   --all             every lane, whatever the diff says (what a push to main does)
#   --only LANE       run this lane (repeat for several); its prerequisites run too unless they passed in the last run
#   --skip LANE       do not run this lane (repeat)
#   --rerun-failed    only the lanes that failed in the last run
#   --jobs N          host lanes at a time (default 3); the browser tests run in Colima next to them
#   --shards LIST     browser shards, comma separated (default 1,2,3,4)
#   --slow            include the slow lane (what a push to main adds: the eclipse simulations, a few minutes)
#   --watch-ci PR     show the checks of this pull request (gh pr checks) while the lanes run, to compare a CI failure with the local result
#   --lint            include fmt and clippy (not in CI, and main is not clean under them today)
#   --ci-risks        print which CI lanes could run less often, with what each catches (for the owner to decide), and stop
#   --list            print the lanes and stop
#   -h, --help
#
# Everything it writes (cargo target, npm cache, browser-test caches and reports, logs, state) goes to <main checkout>/.local (SKYCTL_LOCAL_DIR), because
# the internal disk is small; CARGO_TARGET_DIR is honoured. Colima is started if it is stopped and never stopped. Logs: $LOCAL/local-ci/logs/<time>/<lane>.log.
# The exit status is 0 when every lane that ran passed.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$here/.." && pwd)"
cd "$ROOT"

# ---- where things live ----
common="$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || echo "$ROOT/.git")"
MAIN="$(dirname "$common")"
LOCAL="${SKYCTL_LOCAL_DIR:-$MAIN/.local}"
STATE_DIR="${SKYCTL_LOCALCI_STATE_DIR:-$LOCAL/local-ci}"
[ -d /opt/homebrew/bin ] && PATH="/opt/homebrew/bin:$PATH"
[ -z "${CARGO_HOME:-}" ] && [ -d "$LOCAL/cargo" ] && export CARGO_HOME="$LOCAL/cargo"
[ -z "${RUSTUP_HOME:-}" ] && [ -d "$LOCAL/rustup" ] && export RUSTUP_HOME="$LOCAL/rustup"
[ -d "${CARGO_HOME:-$HOME/.cargo}/bin" ] && PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
for z in "$LOCAL"/zig/*/; do [ -x "${z}zig" ] && ! command -v zig >/dev/null 2>&1 && PATH="${z%/}:$PATH"; done
export PATH
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$LOCAL/target-localci}"
export npm_config_cache="${npm_config_cache:-$LOCAL/npm-cache}"
export SKYCTL_PW_CACHE="${SKYCTL_PW_CACHE:-$LOCAL/pw-cache}"
export SKYCTL_PW_REPORTS="${SKYCTL_PW_REPORTS:-$LOCAL/pw-report}"
export SKYCTL_PW_TARGET_DIR="${SKYCTL_PW_TARGET_DIR:-$CARGO_TARGET_DIR}"
export COLIMA_HOME="${COLIMA_HOME:-$LOCAL/colima-home}"
export CARGO_TERM_COLOR=never

BASE=origin/main; ALL=0; ONLY=(); SKIP=(); RERUN=0; JOBS=3; SHARDS="1,2,3,4"; SLOW=0; LINT=0; RISKS=0; WATCH=""; LISTONLY=0
FILES_FROM=""   # test hook: read the changed files from this file instead of git
die() { printf 'local-ci: %s\n' "$*" >&2; exit 2; }
while [ $# -gt 0 ]; do
  case "$1" in
    --base) BASE="${2:?}"; shift ;;
    --all) ALL=1 ;;
    --only) ONLY+=("${2:?}"); shift ;;
    --skip) SKIP+=("${2:?}"); shift ;;
    --rerun-failed) RERUN=1 ;;
    --jobs) JOBS="${2:?}"; shift ;;
    --shards) SHARDS="${2:?}"; shift ;;
    --slow) SLOW=1 ;;
    --lint) LINT=1 ;;
    --ci-risks) RISKS=1 ;;
    --watch-ci) WATCH="${2:?}"; shift ;;
    --list) LISTONLY=1 ;;
    --files-from) FILES_FROM="${2:?}"; shift ;;
    -h|--help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) die "unknown argument: $1 (try --help)" ;;
  esac
  shift
done
case "$JOBS" in ''|*[!0-9]*|0) die "--jobs needs a number of 1 or more" ;; esac

ALLLANES="docs licences fmt clippy rust scen web smoke pw slow"
dep_of() { case "$1" in smoke|pw|slow) echo web ;; *) echo "" ;; esac; }
in_list() { local x="$1"; shift; for i in "$@"; do [ "$i" = "$x" ] && return 0; done; return 1; }
for l in ${ONLY[@]+"${ONLY[@]}"} ${SKIP[@]+"${SKIP[@]}"}; do in_list "$l" $ALLLANES || die "no lane named $l (lanes: $ALLLANES)"; done

# ---- what the diff needs ----
if [ -n "$FILES_FROM" ]; then
  changed="$(cat "$FILES_FROM")"
else
  mb="$(git merge-base "$BASE" HEAD 2>/dev/null)" || die "no $BASE: run  git fetch origin  first (or pass --base)"
  changed="$( { git diff --name-only "$mb"; git ls-files --others --exclude-standard | grep -v '__pycache__/'; } | sort -u)"
fi
scope="$(printf '%s\n' "$changed" | "$here/ci-scope.sh")"
sget() { printf '%s\n' "$scope" | sed -n "s/^$1=//p"; }
S_APP="$(sget app)"; S_RUST="$(sget rust)"; S_PACK="$(sget packaging)"; S_LIC="$(sget licences)"
if [ "$ALL" = 1 ]; then S_APP=true; S_RUST=true; S_LIC=true; fi

STATE="$STATE_DIR/state-$(git rev-parse --abbrev-ref HEAD 2>/dev/null | tr '/ ' '__')"
state_status() { [ -f "$STATE" ] && sed -n "s/^lane $1 //p" "$STATE" | head -1; }

wanted=()
add() { in_list "$1" ${wanted[@]+"${wanted[@]}"} || wanted+=("$1"); }
if [ ${#ONLY[@]} -gt 0 ]; then
  for l in "${ONLY[@]}"; do add "$l"; done
elif [ "$RERUN" = 1 ]; then
  [ -f "$STATE" ] || die "no earlier run of this branch (no $STATE)"
  for l in $ALLLANES; do case "$(state_status "$l")" in fail*) add "$l" ;; esac; done
  [ ${#wanted[@]} -gt 0 ] || { echo "local-ci: nothing failed in the last run."; exit 0; }
else
  add docs
  [ "$S_RUST" = true ] && { add rust; add scen; }
  [ "$S_RUST" = true ] && [ "$LINT" = 1 ] && { add fmt; add clippy; }
  [ "$S_APP" = true ] && { add web; add smoke; add pw; }
  [ "$S_LIC" = true ] && add licences
  [ "$SLOW" = 1 ] && [ "$S_RUST" = true ] && add slow
fi
# prerequisites: a lane that needs the web build runs it too, unless it passed in the last run of this tree
run=()
for l in $ALLLANES; do
  in_list "$l" "${wanted[@]}" || continue
  in_list "$l" ${SKIP[@]+"${SKIP[@]}"} && continue
  run+=("$l")
done
for l in ${run[@]+"${run[@]}"}; do
  d="$(dep_of "$l")"
  if [ -n "$d" ] && ! in_list "$d" "${run[@]}" && ! in_list "$d" ${SKIP[@]+"${SKIP[@]}"}; then
    [ -d "$ROOT/web/dist" ] && [ -d "$ROOT/web/node_modules" ] || { run=("$d" "${run[@]}"); }
  fi
done
ORDER=""; for l in $ALLLANES; do in_list "$l" ${run[@]+"${run[@]}"} && ORDER="$ORDER $l"; done

if [ "$LISTONLY" = 1 ]; then
  echo "scope: app=$S_APP rust=$S_RUST packaging=$S_PACK licences=$S_LIC"
  for l in $ORDER; do echo "lane $l"; done
  [ "$S_PACK" = true ] && echo "note: the package builds and install tests are CI only"
  exit 0
fi
if [ "$RISKS" = 1 ]; then cat <<'RISKS'
CI lanes the fast gate of a pull request does NOT run (they run in the full suite: merge queue, main, tags, nightly, ci:full pull requests; see development.md):
  slow (eclipse simulations, flip-search scenarios)  Catches: tracking and guiding regressions over a simulated eclipse.
  packages arm64 + amd64 build   Catches: a Cargo, vendor or packaging change that breaks the .deb.
  install tests (3 images)       Catches: postinst, polkit rules and a library that does not load on Debian 12 or Ubuntu.
  browser tests, other viewport  Catches: UI regressions that show on one viewport only, or in an area the change did not touch.
  licences                       main, tags and nightly.                   Catches: a dependency with a licence we may not ship; only a lockfile change can cause it.
  quarantine                     main and nightly.                         Catches nothing that blocks; it only reports.
  fmt, clippy                    not in CI; run here with --lint when the tree is clean.
RISKS
exit 0; fi
[ -n "$ORDER" ] || { echo "local-ci: no lane to run."; exit 0; }

# ---- the lanes ----
STAMP="$(date +%Y%m%d-%H%M%S)"
LOGS="$STATE_DIR/logs/$STAMP"; mkdir -p "$LOGS" "$STATE_DIR"
ls -1d "$STATE_DIR"/logs/* 2>/dev/null | sort -r | tail -n +11 | while read -r old; do rm -rf "$old"; done

PW_SPECS=""   # failed spec files of the last run, for --rerun-failed
if [ "$RERUN" = 1 ] && [ -f "$STATE" ]; then PW_SPECS="$(sed -n 's/^pwspecs //p' "$STATE" | head -1)"; fi

lane_docs() (
  set -e
  node web/scripts/gen-guide-docs.mjs --check
  node web/scripts/check-i18n.mjs
  node web/scripts/check-deepsky-panels.mjs
  node web/scripts/check-html-sinks.mjs --self-test
  node web/scripts/check-html-sinks.mjs
  node web/scripts/check-time-format.mjs --self-test
  node web/scripts/check-time-format.mjs
  node web/scripts/check-number-fields.mjs --self-test
  node web/scripts/check-number-fields.mjs
  node web/scripts/check-theme-contrast.mjs
  node --test scripts/test-location-hop.mjs
  scripts/rename-to-skyctl.sh --check
  scripts/test-ci-scope.sh
  scripts/test-local-ci.sh
  scripts/test-site-manual-ref.sh
  scripts/ci/test-apt-retry.sh
  sh scripts/test-postinst-bind-migration.sh
  sh scripts/test-postinst-first-install.sh
  sh scripts/test-skyctl-remote.sh
  sh scripts/test-skyctl-wifi.sh
  bash scripts/test-fetch-skyview.sh
  python3 scripts/test_skyctl_mcp.py
  python3 scripts/test_skyctl_connector.py
  python3 scripts/test_skyctl_diag.py
  python3 scripts/test_version.py
  python3 scripts/test_refactor_tools.py
)
lane_licences() { node scripts/check-licences.mjs --self-test && node scripts/check-licences.mjs; }
lane_fmt() { cargo fmt --all --check; }
lane_clippy() { cargo clippy --workspace --all-targets -- -D warnings; }
lane_rust() {
  export GITHUB_STEP_SUMMARY="$LOGS/rust.flaky"
  # CI's two unit jobs in one run; a pull request skips the slow scenarios
  # on macOS one stress test fails whatever the load (skyapi fifty_clients..., a recording answers 503 to more work than it expects; passes on Linux CI)
  local mac=(); [ "$(uname -s)" = Darwin ] && { mac=(--skip fifty_clients_asking_the_sky); echo "== skipping fifty_clients_asking_the_sky_do_not_delay_the_engine_or_the_frames on macOS (fails here, passes on CI)"; }
  scripts/ci-rust-tests.sh --workspace -- --skip engine::scenarios ${mac[@]+"${mac[@]}"} || return 1
  cargo test -p skyctl-camera --features qhy || return 1
  cargo test -p skyctl-server --features qhy sdkcheck || return 1
  cargo test -p skyctl-server --features qhy --test qhy_server || return 1
  cargo test -p skyctl-camera --features svbony || return 1
  cargo test -p skyctl-server --features svbony sdkcheck
}
lane_scen() {
  export GITHUB_STEP_SUMMARY="$LOGS/scen.flaky"
  skip=(); [ "$SLOW" = 1 ] || skip=(--skip scenarios_flip_search --skip refusals_do_not_depend_on_the_profile)
  scripts/ci-rust-tests.sh -p skyctl-server -- engine::scenarios ${skip[@]+"${skip[@]}"}
}
lane_web() { ( cd web && npm ci --no-audit --no-fund && npm run build && npm run lint ); }
lane_smoke() {
  cargo build --release -p skyctl-server -p skyctl-stack || return 1
  # not under .local: on a Mac the server refuses to make its data folder on a mounted volume (/Volumes/...); the data is small and removed after
  local d; d="$(mktemp -d "${TMPDIR:-/tmp}/skyctl-smoke.XXXXXX")"
  scripts/smoke.sh "$CARGO_TARGET_DIR/release/skyctl-server" "$d/data" | tee "$LOGS/smoke.out"
  local ok=1; grep -q "capture=idle/saved" "$LOGS/smoke.out" && ok=0
  rm -rf "$d"; return $ok
}
lane_pw() {
  if ! docker info >/dev/null 2>&1; then
    echo "== Colima is stopped: starting it (it is never stopped by this script)"
    colima start --cpu 4 --memory 8 || return 1
  fi
  if [ -n "$PW_SPECS" ]; then
    # shellcheck disable=SC2086
    scripts/local-playwright.sh $PW_SPECS; return $?
  fi
  # the shards side by side, one container each (the browser tests use one worker, so shards scale until the CPUs of the VM are used). The first one
  # builds or finds the server and installs the node modules; the others start when it reaches the web build, so that they never race on either.
  local s first="" pids="" rc=0 n=0
  for s in $(echo "$SHARDS" | tr ',' ' '); do
    scripts/local-playwright.sh --shard "$s" > "$LOGS/pw-shard-$s.log" 2>&1 &
    pids="$pids $!"; n=$((n + 1))
    if [ -z "$first" ]; then
      first=1
      while ! grep -q "building the web app" "$LOGS/pw-shard-$s.log" 2>/dev/null && kill -0 "${pids##* }" 2>/dev/null; do sleep 2; done
    fi
  done
  while [ "$(ls "$LOGS"/pw-shard-*.log 2>/dev/null | wc -l)" -gt 0 ] && [ -n "$(for p in $pids; do kill -0 "$p" 2>/dev/null && echo $p; done)" ]; do
    for f in "$LOGS"/pw-shard-*.log; do printf '%s: %s\n' "$(basename "$f" .log)" "$(tail -n 1 "$f" | cut -c1-100)"; done | tail -n 8
    sleep 20
  done
  for p in $pids; do wait "$p" || rc=1; done
  for f in "$LOGS"/pw-shard-*.log; do echo "=== $(basename "$f" .log)"; grep -E "failed specs|PASSED|FAILED|flaky|Flaky|passed|failed" "$f" | tail -n 6; done
  return $rc
}
lane_slow() {
  cargo test --release -p skyctl-server -- --ignored --test-threads=1 eclipse_whole eclipse_rehearsal eclipse_beads || return 1
  cargo test --release -p skyctl-server -- scenarios_flip_search refusals_do_not_depend_on_the_profile
}
lane_cmd() { printf 'lane_%s' "$1"; }

# ---- the scheduler (bash 3.2: no wait -n, no associative arrays: one file per lane) ----
T0="$(date +%s)"
lf() { echo "$LOGS/$1.$2"; }   # lane file: .log .rc .t0 .t1 .pid
status_of() { # waiting | running | pass | fail | skipped
  [ -f "$(lf "$1" skip)" ] && { echo skipped; return; }
  [ -f "$(lf "$1" rc)" ] && { [ "$(cat "$(lf "$1" rc)")" = 0 ] && echo pass || echo fail; return; }
  [ -f "$(lf "$1" pid)" ] && { echo running; return; }
  echo waiting
}
fmt_t() { printf '%dm%02ds' $(( $1 / 60 )) $(( $1 % 60 )); }
start_lane() {
  local l="$1"
  date +%s > "$(lf "$l" t0)"
  (
    cd "$ROOT"
    "$(lane_cmd "$l")"; rc=$?
    echo "$rc" > "$(lf "$l" rc)"; date +%s > "$(lf "$l" t1)"
  ) > "$(lf "$l" log)" 2>&1 &
  echo $! > "$(lf "$l" pid)"
  printf '[%s] start  %-8s log %s\n' "$(fmt_t $(( $(date +%s) - T0 )))" "$l" "$(lf "$l" log)"
}
WATCHPID=""
if [ -n "$WATCH" ]; then
  command -v gh >/dev/null || die "--watch-ci needs gh"
  (
    while :; do
      { echo "--- CI of PR $WATCH at $(date +%H:%M:%S)"; gh pr checks "$WATCH" 2>&1 | sed 's/^/    /'; } > "$LOGS/ci.watch.tmp" && mv "$LOGS/ci.watch.tmp" "$LOGS/ci.watch"
      sleep 30
    done
  ) &
  WATCHPID=$!
fi
cleanup() {
  [ -n "$WATCHPID" ] && kill "$WATCHPID" 2>/dev/null
  for l in $ORDER; do
    [ -f "$(lf "$l" pid)" ] && [ ! -f "$(lf "$l" rc)" ] && { pkill -TERM -P "$(cat "$(lf "$l" pid)")" 2>/dev/null; kill "$(cat "$(lf "$l" pid)")" 2>/dev/null; }
  done
  return 0
}
trap 'cleanup; exit 130' INT TERM
echo "local-ci: lanes:$ORDER   (base $BASE; app=$S_APP rust=$S_RUST packaging=$S_PACK licences=$S_LIC; $JOBS host lanes at a time)"
echo "local-ci: cargo target $CARGO_TARGET_DIR, logs $LOGS"

reported=""; lastbeat="$(date +%s)"
while :; do
  # reap and report
  pending=0; running_host=0
  for l in $ORDER; do
    s="$(status_of "$l")"
    case "$s" in
      running) [ "$l" != pw ] && running_host=$((running_host + 1)); pending=1 ;;
      waiting) pending=1 ;;
      pass|fail)
        case " $reported " in *" $l "*) ;; *)
          reported="$reported $l"
          printf '[%s] %-5s  %-8s %s\n' "$(fmt_t $(( $(date +%s) - T0 )))" "$s" "$l" "$(fmt_t $(( $(cat "$(lf "$l" t1)") - $(cat "$(lf "$l" t0)") )))"
          [ "$s" = fail ] && { echo "        last lines of $(lf "$l" log):"; tail -n 8 "$(lf "$l" log)" | sed 's/^/        | /'; } ;;
        esac ;;
    esac
  done
  [ "$pending" = 0 ] && break
  # start what can start
  for l in $ORDER; do
    [ "$(status_of "$l")" = waiting ] || continue
    d="$(dep_of "$l")"
    if [ -n "$d" ] && in_list "$d" $ORDER; then
      case "$(status_of "$d")" in
        pass) ;;
        fail|skipped) echo "blocked by $d" > "$(lf "$l" skip)"; printf '[%s] skip   %-8s (needs %s, which failed)\n' "$(fmt_t $(( $(date +%s) - T0 )))" "$l" "$d"; continue ;;
        *) continue ;;
      esac
    fi
    if [ "$l" = pw ]; then start_lane "$l"
    elif [ "$running_host" -lt "$JOBS" ]; then start_lane "$l"; running_host=$((running_host + 1)); fi
  done
  # a heartbeat every 20 s: what runs now, and the last line of each log
  now="$(date +%s)"
  if [ $(( now - lastbeat )) -ge 20 ]; then
    lastbeat="$now"
    for l in $ORDER; do
      [ "$(status_of "$l")" = running ] || continue
      printf '[%s] ...    %-8s %s\n' "$(fmt_t $(( now - T0 )))" "$l" "$(tail -n 1 "$(lf "$l" log)" 2>/dev/null | tr -d '\r' | cut -c1-90)"
    done
    [ -f "$LOGS/ci.watch" ] && cat "$LOGS/ci.watch"
  fi
  sleep 1
done
[ -n "$WATCHPID" ] && { kill "$WATCHPID" 2>/dev/null; [ -f "$LOGS/ci.watch" ] && cat "$LOGS/ci.watch"; }

# ---- the table, the state, the exit status ----
failed_pw_specs=""; sumsecs=0; wall=$(( $(date +%s) - T0 ))
if [ "$(status_of pw)" = fail ]; then
  failed_pw_specs="$(sed -n 's/.*run only these again:  scripts\/local-playwright.sh //p' "$LOGS"/pw-shard-*.log | tr ' ' '\n' | sort -u | tr '\n' ' ')"
fi
rc=0
echo
printf '%-9s %-8s %-8s %7s %6s\n' LANE RESULT TIME SECONDS SHARE
for l in $ORDER; do
  s="$(status_of "$l")"; res="$s"; t="-"
  [ -f "$(lf "$l" t1)" ] && t="$(fmt_t $(( $(cat "$(lf "$l" t1)") - $(cat "$(lf "$l" t0)") )))"
  if [ "$s" = pass ]; then
    case "$l" in
      rust) [ -s "$LOGS/rust.flaky" ] && res="flaky" ;;
      scen) [ -s "$LOGS/scen.flaky" ] && res="flaky" ;;
      pw) grep -qiE '[0-9]+ flaky|Flaky browser tests' "$LOGS"/pw-shard-*.log 2>/dev/null && res="flaky" ;;
    esac
  fi
  [ "$s" = fail ] || [ "$s" = skipped ] && rc=1
  [ "$res" = flaky ] && echo "  ($l: a test needed its retry: a bug to fix, see the log)" >/dev/null
  secs=0; [ -f "$(lf "$l" t1)" ] && secs=$(( $(cat "$(lf "$l" t1)") - $(cat "$(lf "$l" t0)") ))
  sumsecs=$((sumsecs + secs))
  printf '%-9s %-8s %-8s %7s %5s%%\n' "$l" "$res" "$t" "$secs" "$(( secs * 100 / (wall > 0 ? wall : 1) ))"
done
echo "total     -        $(fmt_t "$wall")  (wall clock; the lanes added up take $(fmt_t $sumsecs), the rest ran side by side)"
[ "$S_PACK" = true ] && echo "not run here: the package builds and the install tests (CI only)."
[ "$S_RUST" = true ] && ! in_list slow $ORDER && echo "not run here: the slow lane (CI runs it on pushes to main only; add --slow)."
[ -n "$failed_pw_specs" ] && echo "browser tests failed in: $failed_pw_specs   (--rerun-failed runs only these)"

{
  for l in $ALLLANES; do
    if in_list "$l" $ORDER; then
      s="$(status_of "$l")"; [ "$s" = skipped ] && s=fail
      echo "lane $l $s"
    else
      prev="$(state_status "$l")"; [ -n "$prev" ] && echo "lane $l $prev"
    fi
  done
  if in_list pw $ORDER; then echo "pwspecs $failed_pw_specs"; else [ -n "$PW_SPECS" ] && echo "pwspecs $PW_SPECS"; fi
} > "$STATE.new" && mv "$STATE.new" "$STATE"
[ "$rc" = 0 ] && echo "local-ci: PASSED. Logs: $LOGS" || echo "local-ci: FAILED. Logs: $LOGS  (scripts/local-ci.sh --rerun-failed)"
exit "$rc"
