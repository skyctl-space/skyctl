#!/usr/bin/env bash
# Prepares a new set of vendor SDK libraries (ADR 0043): picks out ONLY the arm64 and amd64 libraries RustFlare uses from the SDKs you
# downloaded, computes size and sha256, rewrites vendor/sdk-manifest.json (and the licence texts/headers kept in the repository) and
# collects the release assets in vendor/.cache/upload-<tag>/. It uploads NOTHING: the last lines print the `gh release create` command
# that the owner runs after reviewing the diff.
#
# Usage: scripts/update-vendor-sdks.sh [--tag vendor-sdks-YYYY-MM] --asi <dir|tarball> --efw <dir|tarball> --eaf <dir|tarball> [--caa <dir|tarball>] [--poa-fw <dir|tarball>]
#   --asi     ZWO ASI Camera SDK for Linux and macOS (ASI_linux_mac_SDK_V1.42/ : lib/armv8, lib/x64, include/, license.txt)
#   --efw     ZWO EFW SDK (EFW_Linux_macOS_SDK_V1.8.6.tar.bz2, or its efw/ folder)
#   --eaf     ZWO EAF SDK (EAF_Linux_macOS_SDK_V1.8.5.tar.bz2, or its eaf/ folder)
#   --caa     ZWO CAA rotator SDK (CAA_Linux_macOS_SDK_V1.6.1.tar.bz2, or its caa/ folder; lib/x64 holds libCAA.so.1.6.1, no header copy is needed beyond CAA_API.h)
#   --poa-fw  Player One filter wheel SDK (PlayerOne_FilterWheel_SDK_Linux_V1.2.3.tar): packaged as libPlayerOnePW.so (driver: feature playerone-wheel)
# A tarball is unpacked into a scratch folder (set TMPDIR to a disk with room; it is removed at the end).
# Then: update the version table in vendor/zwo/README.md and docs/reference/hardware.md, compare the declarations in
# crates/*/src/{asi,efw,eaf,caa}.rs with vendor/zwo/include/*.h, run the tests and scripts/build-deb.sh with RUSTFLARE_VENDOR_DIR set to the upload folder.
set -euo pipefail
cd "$(dirname "$0")/.."

TAG="vendor-sdks-$(date +%Y-%m)"; ASI=""; EFW=""; EAF=""; CAA=""; POA=""
while [ $# -gt 0 ]; do
  case "$1" in
    --tag) TAG="$2"; shift ;;
    --asi) ASI="$2"; shift ;;
    --efw) EFW="$2"; shift ;;
    --eaf) EAF="$2"; shift ;;
    --caa) CAA="$2"; shift ;;
    --poa-fw) POA="$2"; shift ;;
    *) sed -n 2,16p "$0" >&2; exit 2 ;;
  esac
  shift
done
[ -n "$ASI" ] && [ -n "$EFW" ] && [ -n "$EAF" ] || { sed -n 2,16p "$0" >&2; exit 2; }

SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/rf-vendor.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
OUT="vendor/.cache/upload-$TAG"
rm -rf "$OUT"; mkdir -p "$OUT"
ROWS="$SCRATCH/rows.tsv"; : > "$ROWS"

# a folder as given, or a tarball unpacked; prints the folder that holds lib/ (the SDK root, one level down at most)
root_of() {
  local src="$1" dir="$SCRATCH/$2"
  if [ -d "$src" ]; then dir="$src"; else mkdir -p "$dir"; tar xf "$src" -C "$dir"; fi
  if [ -d "$dir/lib" ]; then echo "$dir"; else
    local sub; sub=$(find "$dir" -maxdepth 2 -type d -name lib -print | head -1)
    [ -n "$sub" ] || { echo "no lib/ folder in $src" >&2; exit 1; }
    dirname "$sub"
  fi
}

# the one versioned shared library <stem>.so.<version> in lib/<archdir>
pick() {
  local found
  # the real file (not the .so.1 and .so.1.2 links) with the longest name
  found=$(find "$1/lib/$2" -maxdepth 1 -type f -name "$3.so.[0-9]*" 2>/dev/null | awk '{ print length($0) " " $0 }' | sort -rn | head -1 | cut -d' ' -f2-)
  [ -n "$found" ] || { echo "no $3.so.<version> (a regular file) in $1/lib/$2" >&2; exit 1; }
  printf '%s\n' "$found"
}

# add <vendor> <product> <arch> <installed file name> <asset prefix> <source file> <source url> <licence> <packaged> <sdk version>
add() {
  local asset="$5-$3-$4"
  cp "$6" "$OUT/$asset"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "${10}" "$3" "$4" "$asset" "$(basename "$6")" "$7" "$8" "$9" "$OUT/$asset" >> "$ROWS"
}
version_of() { basename "$1" | sed -E 's/.*\.so\.//'; }

ZWO_URL="https://www.zwoastro.com/software/"
ZWO_LIC="MIT (Copyright (c) 2015, ZWO Company), vendor/zwo/LICENSE-ZWO-SDK.txt"
ASI_ROOT=$(root_of "$ASI" asi); EFW_ROOT=$(root_of "$EFW" efw); EAF_ROOT=$(root_of "$EAF" eaf)
CAA_ROOT=""; [ -n "$CAA" ] && CAA_ROOT=$(root_of "$CAA" caa)
for pair in "arm64:armv8" "amd64:x64"; do
  A=${pair%%:*}; S=${pair##*:}
  f=$(pick "$ASI_ROOT" "$S" libASICamera2); add ZWO "ASI Camera SDK" "$A" libASICamera2.so zwo "$f" "$ZWO_URL" "$ZWO_LIC" true "$(version_of "$f")"
  f=$(pick "$EFW_ROOT" "$S" libEFWFilter);  add ZWO "EFW filter wheel SDK" "$A" libEFWFilter.so zwo "$f" "$ZWO_URL" "$ZWO_LIC" true "$(version_of "$f")"
  f=$(pick "$EAF_ROOT" "$S" libEAFFocuser); add ZWO "EAF focuser SDK" "$A" libEAFFocuser.so zwo "$f" "$ZWO_URL" "$ZWO_LIC" true "$(version_of "$f")"
  if [ -n "$CAA" ]; then f=$(pick "$CAA_ROOT" "$S" libCAA); add ZWO "CAA rotator SDK" "$A" libCAA.so zwo "$f" "$ZWO_URL" "$ZWO_LIC" true "$(version_of "$f")"; fi
done
# licence texts and headers stay in the repository (small, and the licence says to ship its notice)
mkdir -p vendor/zwo/include
cp "$ASI_ROOT/license.txt" vendor/zwo/LICENSE-ZWO-SDK.txt
for l in "$EFW_ROOT/license.txt" "$EAF_ROOT/license.txt" ${CAA_ROOT:+"$CAA_ROOT/license.txt"}; do
  cmp -s "$ASI_ROOT/license.txt" "$l" || echo "WARNING: $l differs from the ASI licence: read it before going on" >&2
done
cp "$ASI_ROOT/include/ASICamera2.h" "$EFW_ROOT/include/EFW_filter.h" "$EAF_ROOT/include/EAF_focuser.h" vendor/zwo/include/
[ -z "$CAA_ROOT" ] || cp "$CAA_ROOT/include/CAA_API.h" vendor/zwo/include/

if [ -n "$POA" ]; then
  POA_ROOT=$(root_of "$POA" poa)
  for pair in "arm64:arm64" "amd64:x64"; do
    A=${pair%%:*}; S=${pair##*:}
    f=$(pick "$POA_ROOT" "$S" libPlayerOnePW)
    add "Player One" "Filter wheel SDK" "$A" libPlayerOnePW.so playerone "$f" "https://player-one-astronomy.com/service/software/" \
      "Player One SDK licence (use in any product without restriction, notice to be kept), vendor/playerone/LICENSE-PLAYERONE-SDK.txt" true "$(version_of "$f")"
  done
  cp "$POA_ROOT/license.txt" vendor/playerone/LICENSE-PLAYERONE-SDK.txt
  cp "$POA_ROOT/include/PlayerOnePW.h" vendor/playerone/
fi

python3 -I - "$TAG" "$ROWS" <<'PY'
import hashlib, json, os, sys
tag, rows = sys.argv[1], sys.argv[2]
files = []
for line in open(rows):
    v, product, ver, arch, name, asset, orig, url, lic, packaged, path = line.rstrip("\n").split("\t")
    data = open(path, "rb").read()
    files.append({"vendor": v, "product": product, "sdk_version": ver, "arch": arch, "file": name, "asset": asset,
                  "size": len(data), "sha256": hashlib.sha256(data).hexdigest(), "origin_file": orig, "source": url,
                  "licence": lic, "packaged": packaged == "true"})
# a library kept from an earlier manifest (a vendor not given this time) stays as it was
old = os.path.join("vendor", "sdk-manifest.json")
if os.path.exists(old):
    for f in json.load(open(old))["files"]:
        if not any(n["vendor"] == f["vendor"] and n["product"] == f["product"] and n["arch"] == f["arch"] for n in files):
            files.append(f)
json.dump({"repo": "ddompe/rustflare", "release_tag": tag, "files": files}, open(old, "w"), indent=2)
open(old, "a").write("\n")
PY

echo
echo "Assets collected in $OUT:"
(cd "$OUT" && ls -l)
echo
echo "Manifest rewritten: vendor/sdk-manifest.json (review the diff, commit it). The owner then uploads the assets (this script uploads nothing):"
echo
echo "  gh release create $TAG --repo ddompe/rustflare --prerelease --title \"$TAG (vendor SDK libraries)\" \\"
echo "     --notes \"Vendor SDK libraries used by the .deb packages; sha256 in vendor/sdk-manifest.json. Not source: do not download for use.\" \\"
echo "     --target main $OUT/*"
echo
echo "Check it with: RUSTFLARE_VENDOR_DIR= scripts/fetch-vendor-sdks.sh --arch all   (downloads from the release and verifies every sha256)"
