#!/usr/bin/env bash
# Downloads the deep star pack of the sky map (one archive, an asset of a skyview release: see vendor/sky-deep-manifest.json), verifies its size and sha256
# BEFORE unpacking it, unpacks it into vendor/.cache/sky-deep/<version>/ and checks the pack's own manifest.json against its pin and every file against that
# manifest (sha256 and size, and nothing else in the folder). Idempotent: a folder that carries the pinned sha256 in its `.pinned` file is kept.
# Prints the folder on stdout, everything else on stderr. Never used at request time: the box serves the unpacked folder, it never downloads.
#
# Usage: scripts/fetch-sky-deep.sh
# Environment:
#   SKYCTL_SKY_DEEP_SRC       a downloaded archive to use instead of downloading it (still checked against the pin): for a local build
#   SKYCTL_SKY_DEEP_OPTIONAL  set (CI sets it for pull requests only): scripts/build-deb.sh then goes on without the pack when the exit is 3
#   SKYCTL_SKY_DEEP_MANIFEST  another manifest (tests); SKYCTL_SKY_DEEP_CACHE another cache folder (tests)
# Exit codes: 0 ok; 1 the archive or a file does not match its pin (never tolerated); 3 the release cannot be reached.
set -euo pipefail
cd "$(dirname "$0")/.."
MANIFEST="${SKYCTL_SKY_DEEP_MANIFEST:-vendor/sky-deep-manifest.json}"
CACHE="${SKYCTL_SKY_DEEP_CACHE:-vendor/.cache/sky-deep}"
LINE=$(python3 -I - "$MANIFEST" <<'PY'
import json, re, sys
m = json.load(open(sys.argv[1])); a = m["archive"]; f = m["manifest"]
hexre = re.compile(r"[0-9a-f]{64}")
if not hexre.fullmatch(a["sha256"]) or not hexre.fullmatch(f["sha256"]) or not re.fullmatch(r"[0-9A-Za-z._+-]{1,60}", m["version"]) or "/" in a["path"] or "/" in a["top_dir"] or "/" in f["path"]:
    sys.exit("vendor/sky-deep-manifest.json: a pin is not usable")
print("\t".join([m["version"], m["base_url"], a["path"], a["sha256"], str(a["bytes"]), a["top_dir"], f["path"], f["sha256"], str(f["bytes"])]))
PY
)
IFS="$(printf '\t')" read -r VERSION BASE ARCHIVE ASHA ABYTES TOPDIR MPATH MSHA MBYTES <<<"$LINE"
DEST="$CACHE/$VERSION"
sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
if [ -f "$DEST/.pinned" ] && [ "$(cat "$DEST/.pinned")" = "$ASHA" ]; then echo "ok (cached)  $VERSION" >&2; echo "$DEST"; exit 0; fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
if [ -n "${SKYCTL_SKY_DEEP_SRC:-}" ]; then
  cp "$SKYCTL_SKY_DEEP_SRC" "$WORK/$ARCHIVE" || { echo "cannot read $SKYCTL_SKY_DEEP_SRC" >&2; exit 3; }
elif ! curl -fsSL --retry 3 --connect-timeout 20 -o "$WORK/$ARCHIVE" "$BASE/$ARCHIVE" 2>/dev/null; then
  echo "cannot download $BASE/$ARCHIVE" >&2; exit 3
fi
got=$(sha_of "$WORK/$ARCHIVE"); size=$(wc -c < "$WORK/$ARCHIVE" | tr -d ' ')
if [ "$got" != "$ASHA" ] || [ "$size" != "$ABYTES" ]; then
  echo "SHA256 or size MISMATCH for $ARCHIVE: the manifest says $ASHA ($ABYTES bytes), the download is $got ($size). Not used." >&2; exit 1
fi
mkdir "$WORK/x"; tar -xzf "$WORK/$ARCHIVE" -C "$WORK/x"
[ -d "$WORK/x/$TOPDIR" ] || { echo "$ARCHIVE has no $TOPDIR/ folder" >&2; exit 1; }
if find "$WORK/x/$TOPDIR" ! -type d ! -type f -print -quit | grep -q .; then echo "$ARCHIVE holds something that is not a file" >&2; exit 1; fi
P="$WORK/x/$TOPDIR"
if [ "$(sha_of "$P/$MPATH")" != "$MSHA" ] || [ "$(wc -c < "$P/$MPATH" | tr -d ' ')" != "$MBYTES" ]; then echo "$ARCHIVE: its manifest.json is not the pinned one. Not used." >&2; exit 1; fi
# every file the pack's manifest lists, hashed and sized, and no file it does not list
python3 -I - "$P" <<'PY' || exit 1
import hashlib, json, os, sys
root = sys.argv[1]
m = json.load(open(os.path.join(root, "manifest.json")))
listed = {"manifest.json"}
for f in m["files"]:
    p = f["path"]
    if p.startswith("/") or ".." in p.split("/") or "\\" in p: sys.exit("deep pack: unsafe path " + p)
    d = open(os.path.join(root, p), "rb").read()
    if len(d) != f["bytes"] or hashlib.sha256(d).hexdigest() != f["sha256"]: sys.exit("deep pack: " + p + " does not match its manifest")
    listed.add(p)
for dp, _, fs in os.walk(root):
    for n in fs:
        rel = os.path.relpath(os.path.join(dp, n), root)
        if rel not in listed: sys.exit("deep pack: " + rel + " is not in its manifest")
PY
rm -rf "$DEST"; mkdir -p "$(dirname "$DEST")"
mv "$P" "$DEST"
echo "$ASHA" > "$DEST/.pinned"
echo "ok (fetched) $VERSION" >&2
echo "$DEST"
