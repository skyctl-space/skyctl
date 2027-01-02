#!/usr/bin/env bash
# Rebuild every vector from PHD2 and compare the digests with the committed ones.
#   run.sh            build, generate into .cache/out, compare with expected/digests.txt
#   run.sh --update   also rewrite expected/digests.txt (a deliberate act: the PR shows the diff)
# The digests of ZFilter depend on the C runtime's complex division (design note, round 2): they are
# kept per platform in expected/digests-zfilter-<macos|linux>.txt; every other line is identical.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
"$here/build.sh" >/dev/null
out="$here/.cache/out"
rm -rf "$out"
"$here/.cache/phd2-golden" gen "$out"
case "$(uname -s)" in Darwin) plat=macos;; *) plat=linux;; esac
grep -v -e '-zfilter' "$out/digests.txt" > "$out/digests.common.txt"
grep -e '-zfilter' "$out/digests.txt" > "$out/digests.zfilter.txt" || true
if [ "${1:-}" = "--update" ]; then
  mkdir -p "$here/expected"
  cp "$out/digests.common.txt" "$here/expected/digests.txt"
  cp "$out/digests.zfilter.txt" "$here/expected/digests-zfilter-$plat.txt"
  echo "expected digests updated ($plat)"
  exit 0
fi
status=0
diff -u "$here/expected/digests.txt" "$out/digests.common.txt" || status=1
if [ -f "$here/expected/digests-zfilter-$plat.txt" ]; then
  diff -u "$here/expected/digests-zfilter-$plat.txt" "$out/digests.zfilter.txt" || status=1
else
  echo "no committed ZFilter digests for $plat (run.sh --update on this platform to add them)" >&2
fi
[ $status -eq 0 ] && echo "all digests match ($(wc -l < "$out/digests.txt") vectors)"
exit $status
