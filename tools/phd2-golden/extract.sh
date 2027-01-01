#!/usr/bin/env bash
# Cut the verbatim line ranges of ranges.txt out of PHD2 into .cache/build/ext_<name>.inc,
# each with a #line directive, and check each range against ranges.sha256
# (a moved range after a pin bump is noticed here).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
src="$here/.cache/phd2"; out="$here/.cache/build"
mkdir -p "$out"
sha() { if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi | cut -d' ' -f1; }
status=0
while read -r name file a b; do
  case "$name" in ''|'#'*) continue;; esac
  text="$(sed -n "${a},${b}p" "$src/$file")"
  want="$(grep " $name\$" "$here/ranges.sha256" | cut -d' ' -f1 || true)"
  have="$(printf '%s\n' "$text" | sha)"
  if [ "$want" != "$have" ]; then echo "range $name ($file $a-$b) differs: $have" >&2; status=1; fi
  { printf '#line %s "%s"\n' "$a" "$file"; printf '%s\n' "$text"; } > "$out/ext_$name.inc"
done < "$here/ranges.txt"
exit $status
