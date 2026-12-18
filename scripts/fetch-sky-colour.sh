#!/usr/bin/env bash
# Downloads the DSS2 colour tiles of the sky map (one archive, an asset of a skyview release: see vendor/sky-colour-manifest.json), verifies its size and sha256
# BEFORE unpacking it, and unpacks it into vendor/.cache/sky-colour/<version>/. Idempotent: a folder that carries the pinned sha256 in its `.pinned` file is kept.
# Prints the folder on stdout, everything else on stderr. Never used at request time: the box serves the unpacked folder, it never downloads (issue #654).
#
# Usage: scripts/fetch-sky-colour.sh
# Environment:
#   SKYCTL_SKY_COLOUR_SRC       a downloaded archive to use instead of downloading it (still checked against the pin): for a local build
#   SKYCTL_SKY_COLOUR_OPTIONAL  set (CI sets it for pull requests only): scripts/build-deb.sh then goes on without the tiles when the exit is 3
# Exit codes: 0 ok; 1 the archive does not match its pin (never tolerated); 3 the release cannot be reached.
set -euo pipefail
cd "$(dirname "$0")/.."
MANIFEST="${SKYCTL_SKY_COLOUR_MANIFEST:-vendor/sky-colour-manifest.json}"
LINE=$(python3 -I - "$MANIFEST" <<'PY'
import json, re, sys
m = json.load(open(sys.argv[1])); a = m["archive"]
if not re.fullmatch(r"[0-9a-f]{64}", a["sha256"]) or not re.fullmatch(r"[0-9A-Za-z._+-]{1,60}", m["version"]) or "/" in a["path"] or "/" in a["top_dir"]:
    sys.exit("vendor/sky-colour-manifest.json: a pin is not usable")
print("\t".join([m["version"], m["base_url"], a["path"], a["sha256"], str(a["bytes"]), a["top_dir"]]))
PY
)
IFS="$(printf '\t')" read -r VERSION BASE ARCHIVE ASHA ABYTES TOPDIR <<<"$LINE"
DEST="vendor/.cache/sky-colour/$VERSION"
sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
if [ -f "$DEST/.pinned" ] && [ "$(cat "$DEST/.pinned")" = "$ASHA" ]; then echo "ok (cached)  $VERSION" >&2; echo "$DEST"; exit 0; fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
if [ -n "${SKYCTL_SKY_COLOUR_SRC:-}" ]; then
  cp "$SKYCTL_SKY_COLOUR_SRC" "$WORK/$ARCHIVE" || { echo "cannot read $SKYCTL_SKY_COLOUR_SRC" >&2; exit 3; }
elif ! curl -fsSL --retry 3 --connect-timeout 20 -o "$WORK/$ARCHIVE" "$BASE/$ARCHIVE" 2>/dev/null; then
  echo "cannot download $BASE/$ARCHIVE" >&2; exit 3
fi
got=$(sha_of "$WORK/$ARCHIVE"); size=$(wc -c < "$WORK/$ARCHIVE" | tr -d ' ')
if [ "$got" != "$ASHA" ] || [ "$size" != "$ABYTES" ]; then
  echo "SHA256 or size MISMATCH for $ARCHIVE: the manifest says $ASHA ($ABYTES bytes), the download is $got ($size). Not used." >&2; exit 1
fi
mkdir "$WORK/x"; tar -xzf "$WORK/$ARCHIVE" -C "$WORK/x"
[ -d "$WORK/x/$TOPDIR" ] || { echo "$ARCHIVE has no $TOPDIR/ folder" >&2; exit 1; }
# only plain files and folders of the tile layout may be in it (a link or a stray name is a broken archive)
if find "$WORK/x/$TOPDIR" ! -type d ! -type f -print -quit | grep -q .; then echo "$ARCHIVE holds something that is not a file" >&2; exit 1; fi
rm -rf "$DEST"; mkdir -p "$(dirname "$DEST")"
mv "$WORK/x/$TOPDIR" "$DEST"
echo "$ASHA" > "$DEST/.pinned"
echo "ok (fetched) $VERSION" >&2
echo "$DEST"
