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
#   sensitive  a pull request runs the FULL suite (as a merge group and main do), not the fast gate: the engine, tracking and guiding, the mount and camera
#              drivers and their traits, access and security, the packaging (the `packaging` list too) and the workflows and test-running scripts
#   areas      which browser tests the fast gate of a pull request runs: empty (none but the specs the pull request changes), `deepsky`, `sky deepsky`,
#              or `all`. Anything shared (the shell, drawing, the server, anything not listed) is `all`; scripts/check-ci-areas.py proves the list of
#              deep-sky files that the solar screen also imports
#
# The fast gate of a pull request builds no package, installs none and runs no licence check, whatever `packaging` and `licences` say; the full suite (a merge
# group, a sensitive or `ci:full` pull request, main, tags, nightly) runs everything (the workflow's job "Which checks are needed" decides). `packaging` and
# `licences` also tell a merge group or a push to main whether only documents changed.
#
# The docs checks (guide pages, translations, the old name) and the job "CI passed" always run. A push to main runs everything unless this says nothing at all
# is needed for what changed since the last green run.
set -eu
files="$(cat)"

# desktop/ is the Windows and macOS app, a workspace of its own that no Linux job builds (windows-app.yml and macos-app.yml check it)
# the files a Rust test or the build reads that look like documents: the API description (test `openapi`)
lowrisk='^(docs/|windows/|desktop/|scripts/windows-(app-check\.sh|latest-json\.py|updater-key-check\.py)$|relay/|assets/brand/|\.github/ISSUE_TEMPLATE/|[^/]+\.md$|mkdocs\.yml$|LICENSE|\.github/(pull_request_template\.md|FUNDING\.yml)$|scripts/(ci-scope|test-ci-scope|test-ci-test-parts|local-playwright|local-ci|test-local-ci)\.sh$|scripts/check-ci-areas\.py$|scripts/(check-licences\.mjs|licences\.json)$)'
webonly='^web/'
packaging='^(packaging/|vendor/|scripts/(build-deb|test-skyctl-remote|test-skyctl-wifi|test-skyctl-update|fetch-vendor-sdks|update-vendor-sdks|fetch-sky-pack|fetch-skyview|update-skyview-pin|test-fetch-skyview|fetch-sky-colour|smoke-colour)\.sh$|scripts/build-colour-deb\.py$|Cargo\.(toml|lock)$|crates/[^/]+/(Cargo\.toml|build\.rs)$|crates/(wifi|update)-helper/|\.github/workflows/(ci|release)\.yml$)'

licencepat='^(Cargo\.(toml|lock)$|crates/[^/]+/Cargo\.toml$|web/package(-lock)?\.json$|vendor/|crates/[^/]+/data/|web/public/devices/|NOTICE\.md$|scripts/(check-licences\.mjs|licences\.json)$|\.github/workflows/ci\.yml$)'
# FULL suite on a pull request (the owner's decision of 2026-12-23); the `packaging` pattern counts too
sensitivepat='^(crates/server/src/(engine(\.rs$|/)|[^/]*(guid|track|flip|access|security|webheaders|auth)[^/]*|securename/|remote/|wifi/)|crates/(tracking|mount|camera|core|access|wifi-helper|update-helper)/|packaging/|\.github/workflows/|scripts/(ci-rust-tests|ci-test-parts)\.sh$)'

# Browser areas. Text catalogs go with whatever uses them: alone they are `all`, with other files they add nothing.
catalogpat='^web/src/(i18n/[^/]+\.json|content/)'
# deep-sky modules that the solar screen (App.tsx) imports, directly or not: a change to one is a change to both (scripts/check-ci-areas.py fails on a stale list)
sharedpat='^web/src/deepsky/(TargetDisc|capture/(Exposure|LiveStack|LiveStackFromMap|liveStackView|store)|limits/(HorizonEditor|grew|horizon|moon)|mosaic/model|plan/(Menu|PlanActions|Tonight|api|recovery))\.tsx?$'
# the spec part mirrors the `testMatch` of the deep-sky projects in web/playwright.config.ts
deepskypat='^(web/src/deepsky/|web/e2e/[^/]*deepsky(-panels-[a-z]+)?\.spec\.ts$|web/e2e/(column|equipment-list|map-tab|monitor-night|overflow|panel-menu|plan-target|still)\.ts$)'
skypat='^(web/src/sky/|web/e2e/(sky-[^/]*|skyview[^/]*)\.ts$)'
# a spec of the solar app changed: the job for changed specs runs it, no area is needed
specpat='^web/e2e/[^/]+\.spec\.ts$'

app=false; rust=false; pack=false; lic=false; sens=false
all=false; deep=false; sky=false; cat=false; other=false
has() { printf '%s\n' "$1" | grep -Eq "$2"; }
while IFS= read -r f; do
  [ -n "$f" ] || continue
  if [ "$f" = docs/reference/openapi.json ] || ! printf '%s\n' "$f" | grep -Eq "$lowrisk"; then
    app=true
    if ! printf '%s\n' "$f" | grep -Eq "$webonly" || printf '%s\n' "$f" | grep -Eq '^web/public/devices/'; then rust=true; fi
  fi
  if has "$f" "$packaging"; then pack=true; sens=true; fi
  if has "$f" "$sensitivepat"; then sens=true; fi
  if printf '%s\n' "$f" | grep -Eq "$licencepat"; then lic=true; fi
  if [ "$f" != docs/reference/openapi.json ] && has "$f" "$lowrisk"; then continue; fi
  if has "$f" "$catalogpat"; then cat=true
  elif has "$f" "$sharedpat"; then all=true
  elif has "$f" "$deepskypat"; then deep=true; other=true
  elif has "$f" "$skypat"; then sky=true; deep=true; other=true
  elif has "$f" "$specpat"; then other=true
  else all=true
  fi
done <<EOT
$files
EOT
echo "app=$app"
echo "rust=$rust"
echo "packaging=$pack"
echo "licences=$lic"
echo "sensitive=$sens"
if [ "$cat" = true ] && [ "$other" = false ]; then all=true; fi
if [ "$all" = true ]; then areas=all
elif [ "$sky" = true ]; then areas="sky deepsky"
elif [ "$deep" = true ]; then areas=deepsky
else areas=""; fi
echo "areas=$areas"
