#!/usr/bin/env bash
# Sample cases for scripts/ci-needs-long-checks.sh and scripts/ci-scope.sh (run by the job "Docs, translations and script checks").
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
check false scripts/ci-scope.sh scripts/test-ci-needs-long-checks.sh
check false ""

# the scope: which parts of CI a change needs (app, rust, packaging, eclipse), one line each
scope() { # expected "app rust packaging eclipse", then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | grep -v '^licences=' | sed 's/^[a-z]*=//' | tr '\n' ' ' | sed 's/ $//')"
  if [ "$got" != "$want" ]; then echo "FAIL: scope expected [$want], got [$got] for: $*"; fail=1; fi
}
# docs only: nothing but the docs checks
scope "false false false false" docs/guide/index.md README.md
scope "false false false false" docs/project/plan-1.0.md assets/brand/mark.svg mkdocs.yml .github/ISSUE_TEMPLATE/bug_report.md
scope "false false false false" .github/pull_request_template.md CONTRIBUTING.md AGENTS.md
scope "false false false false" scripts/ci-needs-long-checks.sh scripts/ci-scope.sh scripts/test-ci-needs-long-checks.sh
scope "false false false false" scripts/local-playwright.sh
scope "false false false false" ""
# the API description is read by a Rust test: not a document
scope "true true false false" docs/reference/openapi.json
scope "true true false false" docs/guide/index.md docs/reference/openapi.json
# web only: the web build and the browser tests, no Rust tests, no packages
scope "true false false false" web/src/App.tsx web/e2e/tour.spec.ts
scope "true false false false" web/src/content/tour.json docs/guide/walkthrough.md
scope "true false false false" web/package.json web/package-lock.json
scope "true true false false" web/public/devices/asi.png web/src/App.tsx
# Rust only (not the engine, not packaging)
scope "true true false false" crates/server/src/api.rs
scope "true true false false" crates/stack/src/lib.rs crates/server/data/messages.en.json
scope "true true false false" crates/server/src/api.rs web/src/App.tsx docs/guide/index.md
# the engine: the eclipse simulations too
scope "true true false true" crates/server/src/engine/guiding.rs
scope "true true false true" crates/tracking/src/guiding.rs
# packaging and what the package is made of
scope "true true true false" packaging/skyctl.postinst
scope "true true true false" scripts/build-deb.sh
scope "true true true false" scripts/test-skyctl-remote.sh
scope "true true true false" packaging/skyctl-remote@.service
scope "true true true false" vendor/sdk-manifest.json
scope "true true true false" crates/stack/Cargo.toml
scope "true true true false" crates/server/build.rs
scope "true true true true" Cargo.lock
scope "true true true true" Cargo.toml
# the workflow itself: everything
scope "true true true true" .github/workflows/ci.yml
scope "true true true false" .github/workflows/release.yml
# a script CI runs is not a low-risk file
scope "true true false false" scripts/smoke.sh
scope "true true false false" scripts/ci-rust-tests.sh
# the licence check runs for what it reads
lic() { # expected true|false, then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | sed -n 's/^licences=//p')"
  if [ "$got" != "$want" ]; then echo "FAIL: licences expected [$want], got [$got] for: $*"; fail=1; fi
}
lic true Cargo.lock
lic true web/package-lock.json
lic true vendor/zwo/README.md
lic true crates/tracking/data/vsop87a_earth.txt
lic true web/public/devices/zwo-am3.webp
lic true NOTICE.md
lic true scripts/licences.json
lic false docs/guide/index.md README.md
lic false crates/server/src/engine.rs
lic false ""
scope "false false false false" scripts/check-licences.mjs scripts/licences.json
[ "$fail" = 0 ] && echo "ci-needs-long-checks: all cases pass"
exit "$fail"
