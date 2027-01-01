#!/usr/bin/env bash
# The lockstep world against PHD2's own code (PR 1.4): builds the harness, then runs the Rust test that writes the scenarios, drives
# `.cache/phd2-world` (PHD2's Identity, Hysteresis and Resist Switch) on each, and compares the traces.
#   world.sh            check the committed crates/tracking/tests/phd2/world/expected.txt
#   world.sh --update   rewrite it and phd2-ms/ (a deliberate act: the diff is the review)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
"$here/build.sh" >/dev/null
[ "${1:-}" = "--update" ] && export PHD2_WORLD_UPDATE=1
cd "$here/../.."
exec cargo test -p skyctl-tracking --test phd2_closed_loop -- --ignored world_against_cpp
