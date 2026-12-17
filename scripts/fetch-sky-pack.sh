#!/usr/bin/env bash
# Downloads the sky data pack's files (what the server reads and what the map draws, with the licence texts: see vendor/sky-pack-manifest.json) into
# vendor/.cache/sky-pack/<pack_version>/ and verifies every size and sha256 against the manifest. Idempotent: a file that is already there and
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
print(m["pack_version"] + "\t" + m["base_url"])
for f in m["files"]:
    print("\t".join([f["path"], f["sha256"], str(f["bytes"])]))
PY
)
VERSION=$(printf '%s\n' "$LIST" | head -1 | cut -f1)
BASE=$(printf '%s\n' "$LIST" | head -1 | cut -f2)
DEST="vendor/.cache/sky-pack/$VERSION"

sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
size_of() { wc -c < "$1" | tr -d ' '; }

MISSING=0
while IFS="$(printf '\t')" read -r path sha size; do
  dest="$DEST/$path"
  if [ -f "$dest" ] && [ "$(sha_of "$dest")" = "$sha" ]; then
    echo "ok (cached)  $path" >&2
    continue
  fi
  mkdir -p "$(dirname "$dest")"
  part="$dest.part"
  rm -f "$part"
  if [ -n "${SKYCTL_SKY_PACK_SRC:-}" ]; then
    if [ ! -f "$SKYCTL_SKY_PACK_SRC/$path" ]; then
      echo "SKYCTL_SKY_PACK_SRC has no $path" >&2
      MISSING=1; continue
    fi
    cp "$SKYCTL_SKY_PACK_SRC/$path" "$part"
  else
    if ! curl -fsSL --retry 3 --connect-timeout 20 -o "$part" "$BASE/$path" 2>/dev/null; then
      rm -f "$part"
      echo "cannot download $BASE/$path" >&2
      MISSING=1; continue
    fi
  fi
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
  echo "the sky pack could not be fetched completely: a box without it says 'no sky data yet' (set SKYCTL_SKY_PACK_OPTIONAL=1 to build anyway)" >&2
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
