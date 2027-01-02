#!/usr/bin/env bash
# Rewrite the committed vectors from tools/phd2-golden (run tools/phd2-golden/run.sh first, on macOS for the data; it needs
# tools/phd2-golden/.cache/out). The heads, the boundary and output bundles and the misc files are copied; the digests come from
# tools/phd2-golden/expected/. The diff of this folder is the review of a change of PHD2's numbers.
set -euo pipefail
here="$(cd "$(dirname "$0")/9174a180" && pwd)"
tools="$here/../../../../../../tools/phd2-golden"
out="$tools/.cache/out"
[ -d "$out" ] || { echo "run tools/phd2-golden/run.sh first" >&2; exit 1; }
rm -rf "$here/heads" "$here/misc"; mkdir -p "$here/heads" "$here/misc"
cp "$out"/heads/*.head "$here/heads/"
cp "$out"/misc/*.csv "$here/misc/"
cp "$tools"/expected/digests*.txt "$here/"
bundle() { # name, dir, pattern...
  local name="$1" dir="$2"; shift 2
  ( cd "$out/$dir"; for f in "$@"; do [ -f "$f" ] && { echo "### ${f%.csv}"; cat "$f"; }; done ) | gzip -9 -n > "$here/$name"
}
bundle boundary.txt.gz boundary $(cd "$out/boundary" && ls boundary-*.csv)
bundle output.txt.gz output $(cd "$out/output" && ls *.csv)
ls -l "$here"
