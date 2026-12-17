#!/usr/bin/env bash
# Rebuilds the integration branch `fd-field-day` for the supervised field day (docs/project/field-day-runbook.md): current origin/main, then each
# field-day branch merged in a fixed order, then ONE commit that lets CI run on a push to the branch (so the package is built without a pull
# request). The branch is thrown away and made again every time: never work on it, never merge it into main, never open a pull request for it.
#
#   scripts/field-day-branch.sh              build it in a work folder, report what was merged and what was not there; push nothing
#   scripts/field-day-branch.sh --push       the same, then push it (force-with-lease: the branch is always rebuilt)
#   FIELD_DAY_EXTRA="origin/some-branch origin/other" scripts/field-day-branch.sh   more branches (for example the mount-lane's PR 28 while it is open)
#
# The branches, in order (one that is not on origin yet is skipped and said so): fd-timed-pulse (PR 22c), fd-probe-pulse-script (spike P),
# (FIELD_DAY_NO_CAMERA=1 leaves it out) fd-camera-thread-27b (PR 26, 27a and 27b stacked: the camera thread), then FIELD_DAY_EXTRA. A merge that conflicts stops the script and leaves the folder for a human.
set -eu
cd "$(dirname "$0")/.."
PUSH=0
for a in "$@"; do case "$a" in --push) PUSH=1;; *) echo "unknown option $a" >&2; exit 2;; esac; done
BRANCH=fd-field-day
CAMERA="origin/fd-camera-thread-27b"
[ "${FIELD_DAY_NO_CAMERA:-0}" = 1 ] && CAMERA=""   # until the camera-thread branch merges cleanly with main
BRANCHES="origin/fd-timed-pulse origin/fd-probe-pulse-script $CAMERA ${FIELD_DAY_EXTRA:-}"
WORK=".local/wt-field-day"

git fetch -q origin
if [ -d "$WORK" ]; then git worktree remove --force "$WORK"; fi
git branch -D "$BRANCH" >/dev/null 2>&1 || true
git worktree add -q "$WORK" -b "$BRANCH" origin/main
cd "$WORK"
merged=""; missing=""
for b in $BRANCHES; do
  if ! git rev-parse -q --verify "refs/remotes/$b" >/dev/null; then missing="$missing $b"; echo "not on origin yet, skipped: $b"; continue; fi
  if git merge --no-ff -q -m "field day: merge $b" "$b"; then merged="$merged $b"; echo "merged: $b"
  else echo "CONFLICT merging $b: fix it in $PWD, or leave that branch out (git merge --abort)" >&2; git status --short | head -20 >&2; exit 1; fi
done
# CI runs on a push to main and on pull requests only: let it run on this branch too, so the arm64 package is built (artifact skyctl-arm64-deb)
python3 - <<'PY'
p = ".github/workflows/ci.yml"
s = open(p).read()
old = "  push:\n    branches: [main]\n"
assert old in s, "the push trigger of ci.yml changed: update this script"
open(p, "w").write(s.replace(old, "  push:\n    branches: [main, fd-field-day]\n", 1))
PY
git commit -q -am "field day: CI runs on a push to fd-field-day (this commit is never merged)"
echo
echo "branch $BRANCH at $(git rev-parse --short HEAD); merged:${merged:- none}; not there:${missing:- none}"
git log --oneline origin/main..HEAD | cat
if [ "$PUSH" = 1 ]; then git push -q --force-with-lease -u origin "$BRANCH"; echo "pushed: CI starts on it; the package is the artifact skyctl-arm64-deb of that run"; else echo "not pushed (use --push)"; fi
