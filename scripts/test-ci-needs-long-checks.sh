#!/usr/bin/env bash
# Sample cases for scripts/ci-needs-long-checks.sh (run by the job "Unit tests and docs check").
set -u
here="$(cd "$(dirname "$0")" && pwd)"
fail=0
check() { # expected, then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-needs-long-checks.sh")"
  if [ "$got" != "$want" ]; then echo "FAIL: expected $want, got $got for: $*"; fail=1; fi
}
check true  crates/server/src/engine.rs
check true  crates/server/src/engine/guiding.rs
check true  crates/server/src/engine/a/b/c.rs
check true  crates/server/src/sunmodel.rs
check true  crates/server/src/eclipse_tests.rs
check true  crates/tracking/src/guiding.rs
check true  crates/core/src/lib.rs
check true  crates/camera/src/simulator.rs
check true  crates/camera/src/asi.rs
check true  crates/mount/src/zwo.rs
check true  crates/mount/src/simulator.rs
check true  crates/server/tests/qhy_server.rs
check true  Cargo.lock
check true  .github/workflows/ci.yml
check true  docs/README.md crates/server/src/engine/x.rs web/src/App.tsx
check false docs/guide/index.md
check false web/src/App.tsx web/e2e/tour.spec.ts
check false crates/server/src/api.rs
check false crates/stack/src/lib.rs
check false crates/server/src/engines.rs
check false README.md scripts/smoke.sh
check false ""
[ "$fail" = 0 ] && echo "ci-needs-long-checks: all cases pass"
exit "$fail"
