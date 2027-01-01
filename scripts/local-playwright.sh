#!/usr/bin/env bash
# Run the browser tests (Playwright, web/e2e) the way CI's job "Browser tests, part N of 5" does, in a Linux arm64 container on Colima, on your Mac,
# against the real release server (cross-compiled for linux arm64, simulators only). See docs/project/development.md, "Browser tests on your own machine
# in a container".
#
#   scripts/local-playwright.sh                          # all five shards, one after the other
#   scripts/local-playwright.sh --shard 3                # shard 3 of 5 only (the one CI said failed)
#   scripts/local-playwright.sh e2e/journal.spec.ts      # only the named specs, both projects (phone and desktop), no sharding
#   scripts/local-playwright.sh -g "rail" --project phone   # anything else after the options goes to `npx playwright test`
#
# Options (before the Playwright arguments):
#   --shard N         run shard N of 5 (repeat for several; default: 1 2 3 4 5). Ignored when specs or other Playwright arguments select tests.
#   --retries N       retry a failed test N times (default 1, like CI); a test that needed a retry is listed at the end as flaky
#   --server PATH     use this linux arm64 skyctl-server binary instead of building one
#   --no-build        never build: use --server, or the cached build of this exact tree, or stop
#   --report-dir DIR  where the reports go (default $SKYCTL_PW_REPORTS or ~/.cache/skyctl-pw/reports); one folder per run
#   --keep-volume     do not remove node_modules volumes of older package-lock.json files
#   -h, --help
#
# Environment: SKYCTL_PW_CACHE (cached server builds, default ~/.cache/skyctl-pw), SKYCTL_PW_REPORTS, SKYCTL_PW_TARGET_DIR (cargo target dir of the arm64
# build, default $CARGO_TARGET_DIR or ./target), COLIMA_HOME, PW_MIN_FREE_GB (default 6). Builds with cargo-zigbuild like scripts/build-deb.sh (needs
# rustup target aarch64-unknown-linux-gnu, zig and cargo-zigbuild on the PATH).
#
# The exit status is the tests'. Nothing is left running: the container is removed on exit, and so is every volume but the one node_modules cache
# of the current package-lock.json and the one Playwright image.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd)"

SHARDS=()
RETRIES=1
SERVER=""
NOBUILD=0
KEEPVOL=0
CACHE="${SKYCTL_PW_CACHE:-$HOME/.cache/skyctl-pw}"
REPORTS="${SKYCTL_PW_REPORTS:-$CACHE/reports}"
MIN_FREE_GB="${PW_MIN_FREE_GB:-6}"
while [ $# -gt 0 ]; do
  case "$1" in
    --shard) SHARDS+=("$2"); shift ;;
    --retries) RETRIES="$2"; shift ;;
    --server) SERVER="$2"; shift ;;
    --no-build) NOBUILD=1 ;;
    --report-dir) REPORTS="$2"; shift ;;
    --keep-volume) KEEPVOL=1 ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --) shift; break ;;
    *) break ;;
  esac
  shift
done
PW_ARGS=("$@")
[ "${#SHARDS[@]}" -gt 0 ] || SHARDS=(1 2 3 4 5)
if [ "${#PW_ARGS[@]}" -gt 0 ]; then SHARDS=(all); fi   # named specs or other selections: one run, no sharding

# Homebrew's tools (colima, docker) are not on every shell's PATH
[ -d /opt/homebrew/bin ] && PATH="/opt/homebrew/bin:$PATH"
export PATH

say() { printf '== %s\n' "$*"; }
die() { printf 'local-playwright: %s\n' "$*" >&2; exit 1; }

command -v docker >/dev/null || die "docker not found (brew install docker colima; colima start --cpu 4 --memory 8)"
docker info >/dev/null 2>&1 || die "no Docker engine answers: start it with  colima start --cpu 4 --memory 8  (and COLIMA_HOME if yours is not the default)"

# the Playwright image must match @playwright/test in the lock file: the browsers it holds are the ones that version expects
PWVER="$(node -e "console.log(require('./web/package-lock.json').packages['node_modules/@playwright/test'].version)")"
IMAGE="mcr.microsoft.com/playwright:v${PWVER}-noble"
LOCKHASH="$(shasum -a 256 web/package-lock.json | cut -c1-12)"
VOLUME="skyctl-pw-nm-$LOCKHASH"

free_gb() { # free space of the VM's docker disk, whole GB
  if command -v colima >/dev/null && colima status >/dev/null 2>&1; then
    colima ssh -- df -BG --output=avail /var/lib/docker 2>/dev/null | tail -1 | tr -dc '0-9'
  else
    docker run --rm -v /var/lib/docker:/d:ro alpine df -BG --output=avail /d 2>/dev/null | tail -1 | tr -dc '0-9' || true
  fi
}
FREE="$(free_gb || true)"
if [ -n "$FREE" ] && [ "$FREE" -lt "$MIN_FREE_GB" ]; then
  docker system df >&2 || true
  die "the VM has only ${FREE} GB free (need $MIN_FREE_GB). Free it:  docker container prune -f; docker volume prune -f; docker image prune -a -f; docker builder prune -a -f"
fi
say "VM disk free: ${FREE:-unknown} GB"

# ---- the server: linux arm64, default features (what CI builds), cached by the Rust inputs ----
if [ -z "$SERVER" ]; then
  key="$( { git ls-tree -r HEAD -- crates Cargo.toml Cargo.lock docs web/public/devices; git diff HEAD -- crates Cargo.toml Cargo.lock docs web/public/devices; } | shasum -a 256 | cut -c1-16)"
  SERVER="$CACHE/server/$key/skyctl-server"
  if [ -x "$SERVER" ] && [ -x "$(dirname "$SERVER")/skyctl-stack" ]; then
    say "server: cached build $key"
  else
    [ "$NOBUILD" = 0 ] || die "no cached server for this tree ($key) and --no-build: pass --server PATH"
    TARGET=aarch64-unknown-linux-gnu
    TDIR="${SKYCTL_PW_TARGET_DIR:-${CARGO_TARGET_DIR:-$ROOT/target}}"
    say "server: building for linux arm64 (cargo zigbuild; target dir $TDIR)"
    CARGO_TARGET_DIR="$TDIR" nice -n 10 cargo zigbuild --release -p skyctl-server -p skyctl-stack --target "$TARGET.2.35"
    mkdir -p "$(dirname "$SERVER")"
    cp "$TDIR/$TARGET/release/skyctl-server" "$SERVER"
    cp "$TDIR/$TARGET/release/skyctl-stack" "$(dirname "$SERVER")/skyctl-stack" # the stacker, which the stacking specs run
    # keep the three newest builds
    ls -1t "$CACHE/server" | tail -n +4 | while read -r old; do rm -rf "${CACHE:?}/server/$old"; done
  fi
fi
[ -x "$SERVER" ] || die "$SERVER is not an executable file"
file "$SERVER" 2>/dev/null | grep -qi 'aarch64\|arm64' || die "$SERVER is not a linux arm64 binary ($(file "$SERVER" 2>/dev/null | cut -d: -f2-))"

# ---- the image: one, the one that matches the lock file ----
if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
  say "pulling $IMAGE (once)"
  docker pull --platform linux/arm64 "$IMAGE"
fi

RUN="$(date +%Y%m%d-%H%M%S)"
OUT="$REPORTS/$RUN"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/skyctl-pw.XXXXXX")"
NAME="skyctl-pw-$$"
mkdir -p "$OUT"

cleanup() {
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker container prune -f >/dev/null 2>&1 || true
  rm -rf "$WORK"
  if [ "$KEEPVOL" = 0 ]; then # older node_modules caches and older Playwright images
    for v in $(docker volume ls -q --filter name=skyctl-pw-nm- 2>/dev/null); do [ "$v" = "$VOLUME" ] || docker volume rm "$v" >/dev/null 2>&1 || true; done
    for i in $(docker image ls --format '{{.Repository}}:{{.Tag}}' mcr.microsoft.com/playwright 2>/dev/null); do [ "$i" = "$IMAGE" ] || docker rmi "$i" >/dev/null 2>&1 || true; done
  fi
  docker image prune -f >/dev/null 2>&1 || true
  say "docker disk"; docker system df || true
  if command -v colima >/dev/null && colima status >/dev/null 2>&1; then colima ssh -- df -h /var/lib/docker 2>/dev/null || true; fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# the files of the repository (tracked and new, as they are on disk now) that the tests can read: node_modules and build output stay out
{ git ls-files -z --cached --others --exclude-standard | tr '\0' '\n' | while IFS= read -r f; do [ -e "$f" ] && printf '%s\n' "$f"; done; } > "$WORK/files.lst"

# what runs inside: copy the sources into the container's own disk (virtiofs is slow for node_modules), install (cached in the volume), build, test
mkdir -p "$WORK/stage"
cat > "$WORK/stage/inner.sh" <<'INNER'
#!/bin/bash
set -uo pipefail
mkdir -p /work/repo /work/out
tar -xf /in.tar -C /work/repo
mkdir -p /work/repo/target/release
mv /work/repo/.skyctl-pw/skyctl-server /work/repo/target/release/skyctl-server
chmod +x /work/repo/target/release/skyctl-server
[ -f /work/repo/.skyctl-pw/skyctl-stack ] && mv /work/repo/.skyctl-pw/skyctl-stack /work/repo/target/release/skyctl-stack && chmod +x /work/repo/target/release/skyctl-stack
if [ ! -f /nm/.ok ]; then
  echo "== npm ci (first run for this package-lock.json; cached afterwards)"
  rm -rf /nm/pkg; mkdir -p /nm/pkg
  cp /work/repo/web/package.json /work/repo/web/package-lock.json /nm/pkg/
  (cd /nm/pkg && npm ci --no-audit --no-fund) || exit 1
  touch /nm/.ok
fi
ln -s /nm/pkg/node_modules /work/repo/web/node_modules
chown -R pwuser:pwuser /work /nm
cat > /work/run.sh <<'RUN'
#!/bin/bash
set -uo pipefail
cd /work/repo/web
export HOME=/home/pwuser PLAYWRIGHT_HTML_OPEN=never
echo "== building the web app"
npm run build >/work/out/web-build.log 2>&1 || { cat /work/out/web-build.log; exit 1; }
rc=0
for s in $SHARDS; do
  d=/work/out/shard-$s; mkdir -p "$d"
  export PLAYWRIGHT_JSON_OUTPUT_NAME=$d/report.json PLAYWRIGHT_HTML_OUTPUT_DIR=$d/html
  if [ "$s" = all ]; then sel=(); label="selected tests"; else eval "files=\${SHARD_ARGS_$s}"; sel=($files --grep-invert @quarantine); label="part $s of 5"; fi
  echo "== browser tests, $label"
  t0=$(date +%s)
  SKYCTL_BIN=/work/repo/target/release/skyctl-server npx playwright test "${sel[@]}" --retries="$RETRIES" --reporter=list,html,json --output="$d/test-results" "$@"
  r=$?
  echo "== shard $s: exit $r, $(( $(date +%s) - t0 )) s"
  [ $r = 0 ] || rc=$r
  node scripts/flaky-summary.mjs "$d/report.json" "$label" || true
done
exit $rc
RUN
chmod +x /work/run.sh
setpriv --reuid=pwuser --regid=pwuser --init-groups env SHARDS="$SHARDS" RETRIES="$RETRIES" /work/run.sh "$@"
exit $?
INNER

# no folder of the Mac is mounted into the VM (Colima shares only the home folder): the sources and the server go in as one tar, the reports come out with docker cp
mkdir -p "$WORK/stage/.skyctl-pw"
mv "$WORK/stage/inner.sh" "$WORK/stage/.skyctl-pw/inner.sh"
cp "$SERVER" "$WORK/stage/.skyctl-pw/skyctl-server"
[ -x "$(dirname "$SERVER")/skyctl-stack" ] && cp "$(dirname "$SERVER")/skyctl-stack" "$WORK/stage/.skyctl-pw/skyctl-stack"
export COPYFILE_DISABLE=1 # no macOS extended attributes in the tar (the container would warn about each)
tar --no-xattrs -cf "$WORK/in.tar" -C "$ROOT" -T "$WORK/files.lst"
tar --no-xattrs -rf "$WORK/in.tar" -C "$WORK/stage" .skyctl-pw

# the shards are spec files placed by duration (scripts/ci-browser-shards.py), the same five as CI's
SHARD_ENV=()
for k in 1 2 3 4 5; do SHARD_ENV+=(-e "SHARD_ARGS_$k=$(python3 -I "$ROOT/scripts/ci-browser-shards.py" plan 5 | python3 -c "import sys,json; print(json.load(sys.stdin)[$k-1]['args'])")"); done
say "running $(printf '%s ' "${SHARDS[@]}")(image $IMAGE, retries $RETRIES), reports in $OUT"
docker create --init --ipc=host --name "$NAME" -v "$VOLUME":/nm \
  -e SHARDS="${SHARDS[*]}" -e RETRIES="$RETRIES" -e CI= "${SHARD_ENV[@]}" \
  "$IMAGE" bash /work-inner.sh ${PW_ARGS[@]+"${PW_ARGS[@]}"} >/dev/null
docker cp "$WORK/in.tar" "$NAME":/in.tar
docker cp "$WORK/stage/.skyctl-pw/inner.sh" "$NAME":/work-inner.sh
set +e
docker start -a "$NAME"
RC=$?
set -e
docker cp "$NAME":/work/out/. "$OUT" >/dev/null 2>&1 || true

# what to re-run: the spec files of the tests that failed
FAILED="$(node -e "
const fs=require('fs'),p=require('path');const files=new Set();
for (const d of fs.readdirSync('$OUT')) { const f=p.join('$OUT',d,'report.json'); if(!fs.existsSync(f)) continue;
  const walk=(s)=>{ for(const sp of s.specs??[]) for(const t of sp.tests??[]) if(t.status==='unexpected') files.add('e2e/'+sp.file.replace(/^.*e2e\//,'')); for(const c of s.suites??[]) walk(c) };
  for (const s of JSON.parse(fs.readFileSync(f,'utf8')).suites??[]) walk(s) }
console.log([...files].sort().join(' '))" 2>/dev/null || true)"
say "reports: $OUT/shard-*/html/index.html (npx playwright show-report <that folder>), traces of failures in shard-*/test-results"
if [ "$RC" != 0 ]; then
  [ -z "$FAILED" ] || say "failed specs; run only these again:  scripts/local-playwright.sh $FAILED"
  say "FAILED (exit $RC)"
else
  say "PASSED"
fi
exit "$RC"
