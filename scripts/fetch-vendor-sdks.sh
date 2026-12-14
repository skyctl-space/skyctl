#!/usr/bin/env bash
# Downloads the vendor SDK libraries that the .deb packages bundle (ADR 0043) into vendor/.cache/<release tag>/<arch>/ and verifies every
# sha256 against vendor/sdk-manifest.json. Idempotent: a file that is already there and verified is skipped. Fails loudly on a mismatch.
#
# Usage: scripts/fetch-vendor-sdks.sh [--arch arm64|amd64|all] [--all-files]
#   --all-files   also the libraries that are kept but not packaged (none at present)
# Prints the folder of the (last) architecture on stdout; everything else goes to stderr.
# Environment:
#   RUSTFLARE_VENDOR_DIR   a folder with the release assets (named as in the manifest) to use instead of downloading: for a local build, or for
#                          scripts/update-vendor-sdks.sh's output (vendor/.cache/upload-<tag>) before the release exists
# Exit codes: 0 ok; 1 a hash does not match or another error; 3 the release or an asset does not exist (scripts/build-deb.sh can go on without the
#   libraries when RUSTFLARE_VENDOR_OPTIONAL=1, which CI sets for pull requests only). With that variable set a missing asset does not stop the script:
#   every other file is fetched and verified, the folder is printed, and the exit code is 3 at the end (a pull request that ADDS a library to a release
#   that exists, ADR 0043 addendum for ToupTek).
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH=all; ALL_FILES=0
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH="$2"; shift ;;
    --all-files) ALL_FILES=1 ;;
    *) sed -n 2,13p "$0" >&2; exit 2 ;;
  esac
  shift
done
case "$ARCH" in arm64|amd64|all) ;; *) echo "unknown architecture $ARCH" >&2; exit 2 ;; esac

MANIFEST=vendor/sdk-manifest.json
# one line per file: arch <TAB> installed name <TAB> asset <TAB> sha256 <TAB> size, then the tag and the repository first
LIST=$(python3 -I - "$MANIFEST" "$ARCH" "$ALL_FILES" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
print(m["release_tag"] + "\t" + m["repo"])
for f in m["files"]:
    if sys.argv[2] != "all" and f["arch"] != sys.argv[2]:
        continue
    if not f.get("packaged", True) and sys.argv[3] != "1":
        continue
    print("\t".join([f["arch"], f["file"], f["asset"], f["sha256"], str(f["size"])]))
PY
)
TAG=$(printf '%s\n' "$LIST" | head -1 | cut -f1)
REPO=$(printf '%s\n' "$LIST" | head -1 | cut -f2)

sha_of() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

MISSING=0
while IFS="$(printf '\t')" read -r arch name asset sha size; do
  dir="vendor/.cache/$TAG/$arch"
  dest="$dir/$name"
  if [ -f "$dest" ] && [ "$(sha_of "$dest")" = "$sha" ]; then
    echo "ok (cached)  $arch/$name" >&2
    continue
  fi
  mkdir -p "$dir"
  part="$dest.part"
  rm -f "$part"
  if [ -n "${RUSTFLARE_VENDOR_DIR:-}" ]; then
    if [ ! -f "$RUSTFLARE_VENDOR_DIR/$asset" ]; then
      echo "RUSTFLARE_VENDOR_DIR has no $asset" >&2
      [ -n "${RUSTFLARE_VENDOR_OPTIONAL:-}" ] || exit 3
      MISSING=1; continue
    fi
    cp "$RUSTFLARE_VENDOR_DIR/$asset" "$part"
  else
    url="https://github.com/$REPO/releases/download/$TAG/$asset"
    if ! curl -fsSL --retry 3 -o "$part" "$url" 2>/dev/null; then
      # a private repository or a rate limit: the authenticated client may still get it
      if command -v gh >/dev/null 2>&1 && gh release download "$TAG" -R "$REPO" -p "$asset" -O "$part" --clobber >/dev/null 2>&1; then :; else
        rm -f "$part"
        echo "The release $TAG of $REPO has no asset $asset ($url): it must be created and the files uploaded first (scripts/update-vendor-sdks.sh prints the command)." >&2
        # a pull request that adds an asset (ADR 0043): the others are still fetched, and the script ends with 3 so the caller knows something is missing
        [ -n "${RUSTFLARE_VENDOR_OPTIONAL:-}" ] || exit 3
        MISSING=1; continue
      fi
    fi
  fi
  got=$(sha_of "$part")
  if [ "$got" != "$sha" ]; then
    rm -f "$part"
    echo "SHA256 MISMATCH for $asset: the manifest says $sha, the download is $got. Not used." >&2
    exit 1
  fi
  mv "$part" "$dest"
  echo "ok (fetched) $arch/$name" >&2
done < <(printf '%s\n' "$LIST" | tail -n +2)

if [ "$ARCH" = all ]; then echo "vendor/.cache/$TAG"; else echo "vendor/.cache/$TAG/$ARCH"; fi
# with RUSTFLARE_VENDOR_OPTIONAL (pull requests only) a missing asset did not stop the others: 3 tells scripts/build-deb.sh that the folder is incomplete
[ "$MISSING" = 0 ] || exit 3
