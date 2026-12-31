#!/usr/bin/env bash
# Runs the full CI suite (the eclipse simulations included) on a branch on demand: scripts/ci-full.sh [branch]   (default: the current branch)
# The branch must be pushed. See docs/project/development.md, "CI tiers".
set -eu
branch="${1:-$(git rev-parse --abbrev-ref HEAD)}"
[ "$branch" != HEAD ] || { echo "ci-full: not on a branch; name one" >&2; exit 2; }
git ls-remote --exit-code --heads origin "$branch" >/dev/null 2>&1 || { echo "ci-full: branch '$branch' is not pushed to origin" >&2; exit 1; }
gh workflow run ci.yml --ref "$branch"
echo "Started the full suite on $branch; looking for the run..."
sleep 5
gh run list --workflow ci.yml --event workflow_dispatch --branch "$branch" --limit 1 --json url --jq '.[0].url'
