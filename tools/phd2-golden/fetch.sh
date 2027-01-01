#!/usr/bin/env bash
# Fetch PHD2 at the pinned commit into .cache/phd2 and check the sources we use.
# PHD2's source is never committed (it is BSD-3-Clause, see LICENSE.phd2, but we only compile it here).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
pin="$(tr -d '[:space:]' < "$here/pin.txt")"
dir="$here/.cache/phd2"
sha() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
if [ ! -d "$dir/.git" ]; then
  mkdir -p "$here/.cache"
  git init -q "$dir"
  git -C "$dir" remote add origin https://github.com/OpenPHDGuiding/phd2.git
fi
if [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null || true)" != "$pin" ]; then
  git -C "$dir" fetch -q --depth 1 origin "$pin"
  git -C "$dir" checkout -q --detach FETCH_HEAD
fi
head="$(git -C "$dir" rev-parse HEAD)"
[ "$head" = "$pin" ] || { echo "PHD2 is at $head, not the pin $pin" >&2; exit 1; }
[ -z "$(git -C "$dir" status --porcelain)" ] || { echo "PHD2 tree in $dir is dirty" >&2; exit 1; }
( cd "$dir" && sha -c "$here/sources.sha256" >/dev/null ) || { echo "a PHD2 source differs from sources.sha256" >&2; exit 1; }
echo "PHD2 $pin ok"
