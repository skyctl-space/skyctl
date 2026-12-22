#!/usr/bin/env bash
# Reads changed file names (one per line, as `git diff --name-only` prints them) on stdin and prints which parts of CI a change needs, as `key=true|false`
# lines for $GITHUB_OUTPUT. Used by the job "Which checks are needed" in .github/workflows/ci.yml; scripts/test-ci-scope.sh holds the sample cases.
#
#   app        build the app and run the smoke test and the browser tests: anything but a low-risk file (documents, brand images, issue templates, the
#              scripts that only decide what CI runs)
#   rust       run the Rust unit tests and build both packages: a file that is neither low-risk nor part of the web page (web/ only, except web/public/devices,
#              which a Rust test reads). A web-only change cannot change the Rust build; the web build and the browser tests still run.
#   packaging  install the amd64 package in clean containers and run the install tests: the package, how it is built, the lockfile and the
#              manifests, the vendor libraries, or the workflows
#   licences   the licence check (scripts/check-licences.mjs): a lockfile or manifest, vendor/, bundled data (crates/*/data, web/public/devices), NOTICE.md or the check itself
#
# Since 2026-12-18 a pull request does not build the packages, run the install tests or the licence check, whatever this says (they run on main, tags and nightly;
# the workflow's job "Which checks are needed" decides); `rust`, `app`, `packaging` and `licences` here are still what each lane would need, and `packaging` and
# `licences` still tell a push to main whether only documents changed.
#
# The docs checks (guide pages, translations, the old name) and the job "CI passed" always run. A push to main runs everything unless this says nothing at all
# is needed for what changed since the last green run.
set -eu
files="$(cat)"

# the files a Rust test or the build reads that look like documents: the API description (test `openapi`)
lowrisk='^(docs/|relay/|assets/brand/|\.github/ISSUE_TEMPLATE/|[^/]+\.md$|mkdocs\.yml$|LICENSE|\.github/(pull_request_template\.md|FUNDING\.yml)$|scripts/(ci-scope|test-ci-scope|local-playwright|local-ci|test-local-ci)\.sh$|scripts/(check-licences\.mjs|licences\.json)$)'
webonly='^web/'
packaging='^(packaging/|vendor/|scripts/(build-deb|test-skyctl-remote|test-skyctl-wifi|fetch-vendor-sdks|update-vendor-sdks|fetch-sky-pack|fetch-skyview|update-skyview-pin|test-fetch-skyview|fetch-sky-colour|smoke-colour)\.sh$|scripts/build-colour-deb\.py$|Cargo\.(toml|lock)$|crates/[^/]+/(Cargo\.toml|build\.rs)$|crates/wifi-helper/|\.github/workflows/(ci|release)\.yml$)'

licencepat='^(Cargo\.(toml|lock)$|crates/[^/]+/Cargo\.toml$|web/package(-lock)?\.json$|vendor/|crates/[^/]+/data/|web/public/devices/|NOTICE\.md$|scripts/(check-licences\.mjs|licences\.json)$|\.github/workflows/ci\.yml$)'

app=false; rust=false; pack=false; lic=false
while IFS= read -r f; do
  [ -n "$f" ] || continue
  if [ "$f" = docs/reference/openapi.json ] || ! printf '%s\n' "$f" | grep -Eq "$lowrisk"; then
    app=true
    if ! printf '%s\n' "$f" | grep -Eq "$webonly" || printf '%s\n' "$f" | grep -Eq '^web/public/devices/'; then rust=true; fi
  fi
  if printf '%s\n' "$f" | grep -Eq "$packaging"; then pack=true; fi
  if printf '%s\n' "$f" | grep -Eq "$licencepat"; then lic=true; fi
done <<EOT
$files
EOT
echo "app=$app"
echo "rust=$rust"
echo "packaging=$pack"
echo "licences=$lic"
