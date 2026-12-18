#!/usr/bin/env bash
# Sample cases for scripts/local-ci.sh: which lanes a change needs (--list with --files-from), --only, --skip, --rerun-failed from a state file, and
# the scheduler's exit status on a lane that fails. Nothing here builds or runs a real lane.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
export SKYCTL_LOCALCI_STATE_DIR="$tmp/state" SKYCTL_LOCAL_DIR="$tmp/local"
fail=0
lanes() { # changed files on the command line, then options after --
  local files=(); while [ $# -gt 0 ] && [ "$1" != -- ]; do files+=("$1"); shift; done; shift
  printf '%s\n' "${files[@]}" > "$tmp/files"
  "$here/local-ci.sh" --list --files-from "$tmp/files" "$@" | sed -n 's/^lane //p' | tr '\n' ' ' | sed 's/ $//'
}
check() { local want="$1"; shift; local got; got="$(lanes "$@")"; [ "$got" = "$want" ] || { echo "FAIL: expected [$want], got [$got] for: $*"; fail=1; }; }

check "docs"                                   docs/guide/index.md --
check "docs"                                   scripts/local-ci.sh --
check "docs web smoke pw"                      web/src/App.tsx --
check "docs licences rust scen web smoke pw" Cargo.lock --
check "docs rust scen web smoke pw"           crates/server/src/api.rs --
check "docs fmt clippy rust scen web smoke pw" crates/server/src/api.rs -- --lint
check "docs rust scen web smoke pw slow"      crates/server/src/api.rs -- --slow
check "rust"                                   crates/server/src/api.rs -- --only rust
check "docs rust scen web smoke pw"           docs/guide/index.md -- --all --skip licences
check "docs rust scen web smoke pw"           crates/server/src/api.rs -- --skip licences
check "docs web smoke pw"                      web/src/App.tsx -- --skip fmt

# --rerun-failed reads the state file of the branch
branch="$(git -C "$here" rev-parse --abbrev-ref HEAD | tr '/ ' '__')"
mkdir -p "$tmp/state"
printf 'lane docs pass\nlane rust fail\nlane pw fail\npwspecs e2e/a.spec.ts\n' > "$tmp/state/state-$branch"
got="$(printf 'crates/server/src/api.rs\n' > "$tmp/files"; "$here/local-ci.sh" --list --files-from "$tmp/files" --rerun-failed | sed -n 's/^lane //p' | tr '\n' ' ')"
# pw needs the web build: it is added unless web/dist and node_modules exist
case "$got" in "rust pw "|"rust web pw ") ;; *) echo "FAIL: --rerun-failed gave [$got]"; fail=1 ;; esac

# unknown lane and bad --jobs are refused
"$here/local-ci.sh" --only nosuch >/dev/null 2>&1 && { echo "FAIL: unknown lane accepted"; fail=1; }
"$here/local-ci.sh" --jobs 0 >/dev/null 2>&1 && { echo "FAIL: --jobs 0 accepted"; fail=1; }

# a real run of a lane that fails and one that passes: the table and the exit status (the docs lane is replaced by a stub through a fake checkout)
fake="$tmp/fake"; mkdir -p "$fake/scripts" "$fake/web/scripts"
cp "$here/local-ci.sh" "$here/ci-scope.sh" "$fake/scripts/"
( cd "$fake" && git init -q . && git add -A && git -c user.email=t@t -c user.name=t commit -qm x ) >/dev/null 2>&1
printf 'docs/x.md\n' > "$tmp/files"
out="$(cd "$fake" && SKYCTL_LOCALCI_STATE_DIR="$tmp/state2" scripts/local-ci.sh --only docs --files-from "$tmp/files" 2>&1)"; rc=$?
[ "$rc" != 0 ] || { echo "FAIL: a failing docs lane gave exit 0"; fail=1; }
printf '%s\n' "$out" | grep -Eq '^docs +fail' || { echo "FAIL: no failing row in the table"; printf '%s\n' "$out"; fail=1; }
grep -q '^lane docs fail' "$tmp"/state2/state-* 2>/dev/null || { echo "FAIL: state file lacks the failed lane"; fail=1; }
[ "$fail" = 0 ] && echo "local-ci: all cases pass"
exit "$fail"
