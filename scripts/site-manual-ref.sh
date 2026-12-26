#!/usr/bin/env bash
# Which git ref builds the user manual at /manual/ of the Site workflow (.github/workflows/apt-repo.yml)? The manual shows the LATEST RELEASE,
# not main (owner's decision of 2026-12-22); a copy built from main is published at /manual/next/.
#
#   site-manual-ref.sh <event> <run-tag> <release-tag...>
#     event        the workflow's github.event_name: workflow_run, push or workflow_dispatch
#     run-tag      for a workflow_run, the Release run's head branch (the tag it was started for); else anything or empty
#     release-tag  the release tags of the repository, newest first (any number; none when there is no release)
#   prints the ref to check out: a release tag of the app, or "main" when there is none yet.
#   A release tag is v<number>.<number>.<number>, or the same with -alphaN, -betaN or -rcN (scripts/version.py: such a beta is published as the
#   latest release). The old form with a dot (v0.31.0-beta.1, a GitHub pre-release), a sky-colour-* release or anything else is skipped.
# Runs on macOS bash 3.2 and Linux; scripts/test-site-manual-ref.sh holds the cases.
set -eu
event="${1:-}"; run_tag="${2:-}"
if [ "$#" -ge 2 ]; then shift 2; else shift "$#"; fi
stable() { printf '%s\n' "$1" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+(-(alpha|beta|rc)[1-9])?$'; }
if [ "$event" = workflow_run ] && stable "$run_tag"; then
  printf '%s\n' "$run_tag"; exit 0
fi
for t in "$@"; do
  if stable "$t"; then printf '%s\n' "$t"; exit 0; fi
done
echo main
