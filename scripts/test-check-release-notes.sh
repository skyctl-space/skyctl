#!/usr/bin/env bash
# Cases for scripts/check-release-notes.py (ADR 0098, decision 9).
set -eu
cd "$(dirname "$0")"
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
fail=0
run() { # name, expected exit, file text
  rm -f "$W"/*.md; printf '%s\n' "$3" > "$W/$1.md"
  set +e; python3 -I check-release-notes.py "$W" >/dev/null; got=$?; set -e
  [ "$got" = "$2" ] || { echo "FAIL: $1 exited $got, wanted $2"; fail=1; }
}
run v1.0.0-beta4 0 $'# SkyCtl\n\nno short part, written before the rule'
run v1.0.0-beta5 0 $'# SkyCtl\n\n## In short\n\nOne line.\n\n## Files\n\n- x'
run v1.0.0-beta5 1 $'# SkyCtl\n\n## Files\n\n- x'
run v1.0.0-beta5 1 $'# SkyCtl\n\n## In short\n\n## Files\n\n- x'
run v1.0.0-beta5 1 $'# SkyCtl\n\n## In short\n\na\nb\nc\nd\n'
run v1.0.0-beta5 0 $'# SkyCtl\n\n## In short\n\na\nb\nc\n\n## Before you update\n\nBack up first.'
run v1.0.0-beta5 1 $'# SkyCtl\n\n## In short\n\na\n\n## Files\n\nx\n\n## Before you update\n\nBack up first.'
run v1.0.0-beta5 1 $'# SkyCtl\n\n## In short\n\na\n\n## Before you update\n\n## Files'
run v1.0.0 1 $'# SkyCtl\n\n## Files\n\nx'
run v1.0.1 0 $'# SkyCtl\n\n## In short\n\nok'
# a tag whose file is missing
rm -f "$W"/*.md
set +e; python3 -I check-release-notes.py --tag v1.0.0-beta5 "$W" >/dev/null; got=$?; set -e
[ "$got" = 1 ] || { echo "FAIL: a missing file of a tag exited $got"; fail=1; }
set +e; python3 -I check-release-notes.py --tag v1.0.0-beta4 "$W" >/dev/null; got=$?; set -e
[ "$got" = 0 ] || { echo "FAIL: a tag before the rule needs no file, exited $got"; fail=1; }
# the pool check: a deleted release older than the newest one is found, a newer note (a release being prepared) is not
N="$(mktemp -d)"; P="$(mktemp -d)"; trap 'rm -rf "$W" "$N" "$P"' EXIT
for v in 1.0.0-beta1 1.0.0-beta2 1.0.0-beta3; do printf '# x\n' > "$N/v$v.md"; done
mkdir -p "$P/arm64" "$P/amd64"
for v in 1.0.0-beta1 1.0.0-beta2; do for a in arm64 amd64; do : > "$P/$a/skyctl_$v-1_$a.deb"; done; done
python3 -I check-pool-keeps-versions.py "$P" "$N" >/dev/null || { echo "FAIL: a note newer than the pool is a release in preparation"; fail=1; }
for a in arm64 amd64; do : > "$P/$a/skyctl_1.0.0-beta3-1_$a.deb"; rm "$P/$a/skyctl_1.0.0-beta1-1_$a.deb"; done
if python3 -I check-pool-keeps-versions.py "$P" "$N" >/dev/null; then echo "FAIL: a deleted release was not found"; fail=1; fi
# the repository's own notes pass
python3 -I check-release-notes.py >/dev/null || { echo "FAIL: the repository's release notes"; fail=1; }
[ "$fail" = 0 ] && echo "check-release-notes: all cases pass"
exit "$fail"
