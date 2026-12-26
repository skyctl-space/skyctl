#!/usr/bin/env bash
# Downloads the sky data pack's files (what the server reads and what the map draws, with the licence texts: see vendor/sky-pack-manifest.json) into
# vendor/.cache/sky-pack/<pack_version>/ and verifies every size and sha256 against the manifest. The files come from one archive, an asset of a skyview release
# (base_url and archive in the manifest), which is checked too before it is unpacked. Idempotent: a file that is already there and
# verified is skipped. Fails loudly on a mismatch and never keeps a file that does not match. Prints the folder on stdout, everything else on stderr.
#
# The package carries the folder (scripts/build-deb.sh stages it in /opt/skyctl/sky/pack); a box without it answers "no sky data yet" and works.
#
# Usage: scripts/fetch-sky-pack.sh
# Environment:
#   SKYCTL_SKY_PACK_SRC   a folder with the pack (as skyview's packer writes it) to copy from instead of downloading: for a local build
#   SKYCTL_SKY_PACK_OPTIONAL   set (CI sets it for pull requests only): scripts/build-deb.sh then goes on without the pack when the exit is 3
# Exit codes: 0 ok; 1 a hash or size does not match, or another error (never tolerated); 3 the source cannot be reached or lacks a file.
set -euo pipefail
cd "$(dirname "$0")/.."

MANIFEST=vendor/sky-pack-manifest.json
LIST=$(python3 -I - "$MANIFEST" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
a = m["archive"]
print("\t".join([m["pack_version"], m["base_url"], a["path"], a["sha256"], str(a["bytes"]), a["top_dir"]]))
for f in m["files"]:
    print("\t".join([f["path"], f["sha256"], str(f["bytes"])]))
PY
)
VERSION=$(printf '%s\n' "$LIST" | head -1 | cut -f1)
BASE=$(printf '%s\n' "$LIST" | head -1 | cut -f2)
ARCHIVE=$(printf '%s\n' "$LIST" | head -1 | cut -f3)
ASHA=$(printf '%s\n' "$LIST" | head -1 | cut -f4)
ABYTES=$(printf '%s\n' "$LIST" | head -1 | cut -f5)
TOPDIR=$(printf '%s\n' "$LIST" | head -1 | cut -f6)
DEST="vendor/.cache/sky-pack/$VERSION"

sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
size_of() { wc -c < "$1" | tr -d ' '; }

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
SRC="${SKYCTL_SKY_PACK_SRC:-}"
# downloads and unpacks the archive, once, when the first file is not in the cache; sets SRC (left empty when the release cannot be reached)
fetch_archive() {
  local a="$WORK/$ARCHIVE" got
  if ! curl -fsSL --retry 3 --connect-timeout 20 -o "$a" "$BASE/$ARCHIVE" 2>/dev/null; then
    echo "cannot download $BASE/$ARCHIVE" >&2
    return 0
  fi
  got=$(sha_of "$a")
  if [ "$got" != "$ASHA" ] || [ "$(size_of "$a")" != "$ABYTES" ]; then
    echo "SHA256 or size MISMATCH for $ARCHIVE: the manifest says $ASHA ($ABYTES bytes), the download is $got. Not used." >&2
    exit 1
  fi
  mkdir "$WORK/x"
  tar -xzf "$a" -C "$WORK/x"
  SRC="$WORK/x/$TOPDIR"
  [ -d "$SRC" ] || { echo "$ARCHIVE has no $TOPDIR/ folder" >&2; exit 1; }
}

MISSING=0
TRIED=0
while IFS="$(printf '\t')" read -r path sha size; do
  dest="$DEST/$path"
  if [ -f "$dest" ] && [ "$(sha_of "$dest")" = "$sha" ]; then
    echo "ok (cached)  $path" >&2
    continue
  fi
  mkdir -p "$(dirname "$dest")"
  part="$dest.part"
  rm -f "$part"
  if [ -z "$SRC" ] && [ "$TRIED" = 0 ]; then TRIED=1; fetch_archive; fi
  if [ -z "$SRC" ]; then MISSING=1; continue; fi
  if [ ! -f "$SRC/$path" ] || [ -L "$SRC/$path" ]; then
    echo "the source has no $path" >&2
    MISSING=1; continue
  fi
  cp "$SRC/$path" "$part"
  got=$(sha_of "$part")
  if [ "$got" != "$sha" ] || [ "$(size_of "$part")" != "$size" ]; then
    rm -f "$part"
    echo "SHA256 or size MISMATCH for $path: the manifest says $sha ($size bytes), the download is $got. Not used." >&2
    exit 1
  fi
  mv "$part" "$dest"
  echo "ok (fetched) $path" >&2
done < <(printf '%s\n' "$LIST" | tail -n +2)

if [ "$MISSING" != 0 ]; then
  if [ -n "${SKYCTL_SKY_PACK_OPTIONAL:-}" ]; then exit 3; fi
  echo "the sky pack could not be fetched completely: a computer without it says 'no sky data yet' (set SKYCTL_SKY_PACK_OPTIONAL=1 to build anyway)" >&2
  exit 3
fi
# the map loads every file the pack's own manifest lists (and cannot start without the required ones): a pin that leaves one out is a broken package
python3 -I - "$MANIFEST" "$DEST/manifest.json" <<'PY' >&2 || exit 1
import json, sys
pinned = {f["path"] for f in json.load(open(sys.argv[1]))["files"]}
left = sorted({f["path"] for f in json.load(open(sys.argv[2]))["files"]} - pinned)
if left:
    sys.exit("the pack's manifest.json lists files that vendor/sky-pack-manifest.json does not pin: " + ", ".join(left))
PY
echo "$DEST"
