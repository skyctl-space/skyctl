#!/usr/bin/env bash
# Fetches the skyview component (the code archive: wasm, JS glue, sky-view.js, sky-view.d.ts, the font, the licence texts) pinned in
# vendor/skyview-manifest.json into vendor/.cache/skyview/<version>/ and verifies the archive and every file's size and sha256 against the manifest.
# Idempotent: when every file is already there and verified, nothing is downloaded. Fails loudly on a mismatch and never keeps a file that does not
# match. Prints the folder on stdout, everything else on stderr. The data pack is NOT part of this (scripts/fetch-sky-pack.sh).
#
# The package carries the folder (scripts/build-deb.sh stages it in /opt/skyctl/sky/skyview/<version>/) and the server serves it at
# /sky/skyview/<version>/. The same vendor pattern as the SDK libraries (ADR 0043).
#
# Usage: scripts/fetch-skyview.sh
# Environment:
#   SKYCTL_SKYVIEW_SRC       a folder with the code files (the content of skyview's skyview-X.Y.Z/ folder, as `scripts/assemble.sh` writes it) to copy from
#                            instead of downloading: for a local build and for tests. Every file is still checked against the manifest.
#   SKYCTL_SKYVIEW_OPTIONAL  set (CI sets it for pull requests only): scripts/build-deb.sh then goes on without the component when the exit is 3
#   SKYCTL_SKYVIEW_MANIFEST  another manifest (tests); SKYCTL_SKYVIEW_CACHE another cache folder (tests)
#   SKYCTL_SKYVIEW_ATTEST    set: also run `gh attestation verify` on the downloaded archive (needs gh, signed in)
# Exit codes: 0 ok; 1 a hash or size does not match, or another error (never tolerated); 3 the manifest still holds placeholder pins
# ("released": false), or the source cannot be reached or lacks a file.
set -euo pipefail
cd "$(dirname "$0")/.."

MANIFEST="${SKYCTL_SKYVIEW_MANIFEST:-vendor/skyview-manifest.json}"
CACHE="${SKYCTL_SKYVIEW_CACHE:-vendor/.cache/skyview}"
LIST=$(python3 -I - "$MANIFEST" <<'PY'
import json, re, sys
m = json.load(open(sys.argv[1]))
if not m.get("released"):
    print("UNRELEASED"); sys.exit(0)
hexre = re.compile(r"^[0-9a-f]{64}$")
for k in ("artifact", "archive"):
    if not hexre.match(m[k]["sha256"]): print("BAD\t" + k); sys.exit(0)
print(m["version"] + "\t" + m["base_url"] + "\t" + m["archive"]["path"] + "\t" + m["archive"]["sha256"] + "\t" + str(m["archive"]["bytes"]) + "\t" + m["archive"]["top_dir"] + "\t" + m["artifact"]["path"] + "\t" + m["artifact"]["sha256"] + "\t" + str(m["artifact"]["bytes"]))
for f in m["files"]:
    if not hexre.match(f["sha256"]) or "/" in f["path"] or f["path"].startswith("."): print("BAD\t" + f["path"]); sys.exit(0)
    print("\t".join([f["path"], f["sha256"], str(f["bytes"])]))
PY
)
HEAD1=$(printf '%s\n' "$LIST" | head -1)
case "$HEAD1" in
  UNRELEASED)
    echo "vendor/skyview-manifest.json holds placeholder pins (\"released\": false): skyview has no release to pin yet. After it exists run scripts/update-skyview-pin.sh <version>." >&2
    exit 3;;
  BAD*) echo "vendor/skyview-manifest.json: a pin is not a real sha256 ($HEAD1): not used" >&2; exit 1;;
esac
IFS="$(printf '\t')" read -r VERSION BASE ARCHIVE ASHA ABYTES TOPDIR ART ARTSHA ARTBYTES <<EOF2
$HEAD1
EOF2
case "$VERSION" in *[!0-9A-Za-z.+_-]*|"") echo "bad version in the manifest" >&2; exit 1;; esac
DEST="$CACHE/$VERSION"

sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
size_of() { wc -c < "$1" | tr -d ' '; }
FILES=$(printf '%s\n' "$LIST" | tail -n +2)

all_cached() {
  while IFS="$(printf '\t')" read -r path sha size; do
    [ -f "$DEST/$path" ] && [ "$(sha_of "$DEST/$path")" = "$sha" ] && [ "$(size_of "$DEST/$path")" = "$size" ] || return 1
  done <<EOF3
$FILES
EOF3
}
if all_cached; then echo "ok (cached)  skyview $VERSION" >&2; echo "$DEST"; exit 0; fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
check() { # file sha size what
  if [ "$(sha_of "$1")" != "$2" ] || [ "$(size_of "$1")" != "$3" ]; then
    echo "SHA256 or size MISMATCH for $4: the manifest says $2 ($3 bytes), what we got is $(sha_of "$1") ($(size_of "$1") bytes). Not used." >&2
    exit 1
  fi
}

if [ -n "${SKYCTL_SKYVIEW_SRC:-}" ]; then
  SRC="$SKYCTL_SKYVIEW_SRC"
  [ -d "$SRC" ] || { echo "SKYCTL_SKYVIEW_SRC is not a folder" >&2; exit 3; }
else
  curl -fsSL --retry 3 --connect-timeout 20 -o "$WORK/$ARCHIVE" "$BASE/$ARCHIVE" 2>/dev/null || { echo "cannot download $BASE/$ARCHIVE" >&2; exit 3; }
  check "$WORK/$ARCHIVE" "$ASHA" "$ABYTES" "$ARCHIVE"
  curl -fsSL --retry 3 --connect-timeout 20 -o "$WORK/$ART" "$BASE/$ART" 2>/dev/null || { echo "cannot download $BASE/$ART" >&2; exit 3; }
  check "$WORK/$ART" "$ARTSHA" "$ARTBYTES" "$ART"
  if [ -n "${SKYCTL_SKYVIEW_ATTEST:-}" ]; then
    gh attestation verify "$WORK/$ARCHIVE" --repo "$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["repo"])' "$MANIFEST")" >&2 || { echo "the attestation of $ARCHIVE does not verify" >&2; exit 1; }
  fi
  mkdir "$WORK/x"
  tar -xzf "$WORK/$ARCHIVE" -C "$WORK/x"
  SRC="$WORK/x/$TOPDIR"
  [ -d "$SRC" ] || { echo "$ARCHIVE has no $TOPDIR/ folder" >&2; exit 1; }
fi

MISSING=0
STAGE="$WORK/stage"; mkdir "$STAGE"
while IFS="$(printf '\t')" read -r path sha size; do
  if [ ! -f "$SRC/$path" ] || [ -L "$SRC/$path" ]; then echo "the source has no $path" >&2; MISSING=1; continue; fi
  cp "$SRC/$path" "$STAGE/$path"
  check "$STAGE/$path" "$sha" "$size" "$path"
  echo "ok (fetched) $path" >&2
done <<EOF4
$FILES
EOF4
if [ "$MISSING" != 0 ]; then echo "the skyview component is incomplete in its source" >&2; exit 3; fi
# every file verified: only now does anything enter the cache
rm -rf "$DEST"; mkdir -p "$DEST"
cp -R "$STAGE"/. "$DEST"/
echo "$DEST"
