#!/usr/bin/env bash
# Reads changed file names (one per line, as `git diff --name-only` prints them) on stdin and prints "true" when the two real-time eclipse
# simulations must run, "false" when none of the files can affect them. Used by the job "Which long checks are needed" in .github/workflows/ci.yml;
# scripts/test-ci-needs-long-checks.sh holds the sample cases.
#
# The simulations (crates/server/src/eclipse_tests.rs) run the engine, the tracker and the guider against the camera and mount simulators, so they
# depend on: the engine (engine.rs and everything under engine/), the models and files it reads (sunmodel, occluder, sessionlog, status, calstore,
# eclipse_tests), the server's manifest and tests, the tracking crate (tracker, guiding), core (the traits), the camera and mount crates (drivers and
# simulators), the lockfile, this script and its test, and the workflow.
set -eu
if grep -Eq '^(crates/(tracking|core|camera|mount)/|crates/server/src/engine(/|\.rs$)|crates/server/src/(occluder|sunmodel|eclipse_tests|sessionlog|status|calstore)\.rs$|crates/server/(Cargo\.toml|tests/)|Cargo\.(toml|lock)$|scripts/(ci-needs-long-checks|test-ci-needs-long-checks)\.sh$|\.github/workflows/ci\.yml$)'; then
  echo true
else
  echo false
fi
