#!/usr/bin/env bash
# Sample cases for scripts/ci-scope.sh (run by the job "Docs, translations and script checks").
set -u
here="$(cd "$(dirname "$0")" && pwd)"
fail=0
# the scope: which parts of CI a change needs (app, rust, packaging), one line each
scope() { # expected "app rust packaging", then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | grep -E '^(app|rust|packaging)=' | sed 's/^[a-z]*=//' | tr '\n' ' ' | sed 's/ $//')"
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
# the Windows app is a workspace of its own that no Linux job builds (windows-app.yml checks it)
scope "false false false" desktop/shell/src/main.rs desktop/shell/Cargo.lock scripts/windows-app-check.sh scripts/windows-latest-json.py scripts/windows-updater-key-check.py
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
scope "true true true" crates/update-helper/src/refresh.rs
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
# the full suite on a pull request
sens() { # expected true|false, then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | sed -n 's/^sensitive=//p')"
  if [ "$got" != "$want" ]; then echo "FAIL: sensitive expected [$want], got [$got] for: $*"; fail=1; fi
}
sens true crates/server/src/engine.rs
sens true crates/server/src/engine/guiding.rs
sens true crates/server/src/trackguard.rs
sens true crates/server/src/runguide.rs
sens true crates/server/src/flipsearch.rs
sens true crates/server/src/access_http.rs
sens true crates/server/src/security.rs
sens true crates/server/src/webheaders.rs
sens true crates/server/src/securename/tls.rs
sens true crates/server/src/remote/mod.rs
sens true crates/tracking/src/guiding.rs
sens true crates/mount/src/zwo.rs
sens true crates/camera/src/qhy.rs
sens true crates/core/src/lib.rs
sens true crates/access/src/lib.rs
sens true packaging/skyctl.postinst
sens true Cargo.lock
sens true vendor/sdk-manifest.json
sens true .github/workflows/ci.yml
sens false scripts/ci-scope.sh
sens true scripts/ci-test-parts.sh
sens true docs/guide/index.md crates/server/src/engine.rs
sens false crates/server/src/api.rs
sens false crates/stack/src/lib.rs
sens false web/src/App.tsx
sens false web/src/shell/Shell.tsx
sens false docs/guide/index.md README.md
sens false ""
# the browser areas of the fast gate
areas() { # expected, then the changed files
  local want="$1"; shift
  local got; got="$(printf '%s\n' "$@" | "$here/ci-scope.sh" | sed -n 's/^areas=//p')"
  if [ "$got" != "$want" ]; then echo "FAIL: areas expected [$want], got [$got] for: $*"; fail=1; fi
}
areas deepsky web/src/deepsky/DeepSkyApp.tsx
areas deepsky web/src/deepsky/plan/FrameTab.tsx docs/guide/index.md web/src/i18n/en.json
areas deepsky web/e2e/deepsky.spec.ts
areas deepsky web/e2e/night.deepsky.spec.ts web/e2e/plan-target.ts
areas "sky deepsky" web/src/sky/SkyMap.tsx web/e2e/sky-map.spec.ts
areas "sky deepsky" web/src/sky/SkyMap.tsx web/src/deepsky/panels.tsx
areas all web/src/deepsky/plan/api.ts
areas all web/src/deepsky/capture/Exposure.tsx
areas all web/src/shell/Shell.tsx
areas all web/src/drawing/layout.ts
areas all web/src/App.tsx
areas all web/src/components/Rail.tsx
areas all web/src/styles.css
areas all web/e2e/reset.ts
areas all web/playwright.config.ts
areas all web/src/deepsky/panels.tsx web/src/api.ts
areas all web/src/i18n/en.json web/src/content/tour.json
areas all crates/server/src/api.rs
areas all scripts/smoke.sh
areas all .github/workflows/ci.yml
areas "" web/e2e/tour.spec.ts
areas "" docs/guide/index.md
areas "" ""
# the list of deep-sky files the solar screen imports is current
python3 "$here/check-ci-areas.py" || fail=1
# the unit tests split in parts miss none and run none twice
bash "$here/test-ci-test-parts.sh" || fail=1
# the workflow names every deep-sky project of the Playwright config (a new one must join the fast gate's deep-sky lane)
for p in $(grep -oE "name: 'deepsky-desktop'" "$here/../web/playwright.config.ts" | cut -d"'" -f2); do
  grep -q -- "--project=$p" "$here/../.github/workflows/ci.yml" || { echo "FAIL: ci.yml does not run the Playwright project $p"; fail=1; }
done
[ "$fail" = 0 ] && echo "ci-scope: all cases pass"
exit "$fail"
