#!/usr/bin/env bash
# Proves that a change only MOVED code of the engine: scripts/check-move.sh <base> [--body]
#
# Compares crates/server/src/engine.rs and crates/server/src/engine/** at <base> with the working tree: the same lines (whitespace-normalised,
# comments included) in any order and in any file, except use / mod lines, a changed visibility and the `impl Engine {` / `}` wrapper. Prints the
# lines that differ and exits 1 otherwise 0. `--body` is for the pull requests that turn the arms of `handle()` into functions.
# The rules and their reasons are at the top of scripts/refactor/check_move.py (ADR 0068). Needs git and python3 (standard library only).
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
exec python3 "$here/refactor/check_move.py" "$@"
