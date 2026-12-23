#!/usr/bin/env bash
# Sample cases for scripts/ci-scope.sh (run by the job "Docs, translations and script checks").
set -u
here="$(cd "$(dirname "$0")" && pwd)"
fail=0
# the scope: which parts of CI a change needs (app, rust, packaging), one line each
scope() { # expected "app rust packaging", then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | grep -vE '^(licences|deepsky)=' | sed 's/^[a-z]*=//' | tr '\n' ' ' | sed 's/ $//')"
  if [ "$got" != "$want" ]; then echo "FAIL: scope expected [$want], got [$got] for: $*"; fail=1; fi
}
# docs only: nothing but the docs checks
scope "false false false" docs/guide/index.md README.md
scope "false false false" docs/project/plan-1.0.md assets/brand/mark.svg mkdocs.yml .github/ISSUE_TEMPLATE/bug_report.md
scope "false false false" .github/pull_request_template.md CONTRIBUTING.md AGENTS.md
scope "false false false" scripts/ci-scope.sh scripts/test-ci-scope.sh
scope "false false false" scripts/local-playwright.sh
# the Secure address relay is its own small job (.github/workflows/relay.yml): it starts none of the app checks
scope "false false false" relay/src/handler.ts relay/package-lock.json relay/test-vectors.json
scope "false false false" ""
# the API description is read by a Rust test: not a document
scope "true true false" docs/reference/openapi.json
scope "true true false" docs/guide/index.md docs/reference/openapi.json
# web only: the web build and the browser tests, no Rust tests, no packages
scope "true false false" web/src/App.tsx web/e2e/tour.spec.ts
scope "true false false" web/src/content/tour.json docs/guide/walkthrough.md
scope "true false false" web/package.json web/package-lock.json
scope "true true false" web/public/devices/asi.png web/src/App.tsx
# Rust only (not the engine, not packaging)
scope "true true false" crates/server/src/api.rs
scope "true true false" crates/stack/src/lib.rs crates/server/data/messages.en.json
scope "true true false" crates/server/src/api.rs web/src/App.tsx docs/guide/index.md
# the engine
scope "true true false" crates/server/src/engine/guiding.rs
scope "true true false" crates/tracking/src/guiding.rs
# packaging and what the package is made of
scope "true true true" packaging/skyctl.postinst
scope "true true true" scripts/build-deb.sh
scope "true true true" scripts/test-skyctl-remote.sh
scope "true true true" packaging/skyctl-remote@.service
scope "true true true" crates/wifi-helper/src/ops.rs
scope "true true true" scripts/test-skyctl-wifi.sh
scope "true true true" packaging/skyctl-wifi@.service
scope "true true true" vendor/sdk-manifest.json
scope "true true true" crates/stack/Cargo.toml
scope "true true true" crates/server/build.rs
scope "true true true" Cargo.lock
scope "true true true" Cargo.toml
# the workflow itself: everything
scope "true true true" .github/workflows/ci.yml
scope "true true true" .github/workflows/release.yml
# a script CI runs is not a low-risk file
scope "true true false" scripts/smoke.sh
scope "true true false" scripts/ci-rust-tests.sh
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
scope "false false false" scripts/check-licences.mjs scripts/licences.json
# the deep-sky browser projects instead of the second shard
deep() { # expected true|false, then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | sed -n 's/^deepsky=//p')"
  if [ "$got" != "$want" ]; then echo "FAIL: deepsky expected [$want], got [$got] for: $*"; fail=1; fi
}
deep true web/src/deepsky/DeepSkyApp.tsx
deep true web/src/deepsky/plan/FrameTab.tsx docs/guide/index.md
deep true web/src/shell/Shell.tsx
deep true web/src/drawing/builtin/index.ts
deep true web/e2e/deepsky.spec.ts
deep true web/e2e/deepsky-panels-mount.spec.ts
deep true web/e2e/night.deepsky.spec.ts
deep true web/e2e/plan-target.ts
deep true web/playwright.config.ts
deep true .github/workflows/ci.yml
deep true crates/server/src/api.rs web/src/deepsky/panels.tsx
deep false web/src/App.tsx web/src/components/Rail.tsx
deep false web/src/sky/SkyMap.tsx web/e2e/sky-map.spec.ts
deep false web/src/i18n/en.json web/src/i18n/es.json web/src/content/tour.json
deep false web/e2e/deepsky-off.spec.ts web/e2e/reset.ts
deep false docs/project/deep-sky/panels.md
deep false crates/server/src/engine.rs
deep false ""
# the workflow names every deep-sky project of the Playwright config (a new one must join the lane)
for p in $(grep -oE "name: 'deepsky-[a-z-]+'" "$here/../web/playwright.config.ts" | cut -d"'" -f2); do
  grep -q -- "--project=$p" "$here/../.github/workflows/ci.yml" || { echo "FAIL: ci.yml does not run the Playwright project $p"; fail=1; }
done
[ "$fail" = 0 ] && echo "ci-scope: all cases pass"
exit "$fail"
