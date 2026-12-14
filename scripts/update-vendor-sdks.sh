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
#   --touptek ToupTek's libtoupcam, a folder: arm64/libtoupcam.so (or .bin) and x64/libtoupcam.so (or .bin) and toupcam.h, as in INDI's indi-3rdparty libtoupcam/ folder
#             or ToupTek's own SDK (linux/arm64, linux/x64). Packaged as libtoupcam.so; the header goes to vendor/toupcam/include/ and the acknowledgement
#             notice to vendor/toupcam/NOTICE-TOUPTEK-SDK.txt (ToupTek support, 2026-12-14: no licence needed, acknowledge the SDK and its version).
#             The SDK version is read from the library (the string Toupcam_Version() returns), never typed in.
#   --touptek-source <text>   where the files came from, recorded in the manifest (default: the INDI repository URL); give the URL and commit
#   --touptek-origin <text>   the file name in that source (default: libtoupcam/<arch>/libtoupcam.so as found)
# With --touptek ALONE (no --asi/--efw/--eaf) the files are ADDED to the release the manifest already names (its tag is kept): the script collects only the
# new assets and prints `gh release upload <tag> ...` for the existing release instead of `gh release create`. The other manifest entries stay as they were.
# A tarball is unpacked into a scratch folder (set TMPDIR to a disk with room; it is removed at the end).
# Then: update the version table in vendor/zwo/README.md and docs/reference/hardware.md, compare the declarations in
# crates/*/src/{asi,efw,eaf,caa}.rs with vendor/zwo/include/*.h, run the tests and scripts/build-deb.sh with RUSTFLARE_VENDOR_DIR set to the upload folder.
set -euo pipefail
cd "$(dirname "$0")/.."

TAG="vendor-sdks-$(date +%Y-%m)"; ASI=""; EFW=""; EAF=""; CAA=""; POA=""; TOUP=""; TOUP_SRC=""; TOUP_ORIGIN=""; TAG_GIVEN=0
while [ $# -gt 0 ]; do
  case "$1" in
    --tag) TAG="$2"; TAG_GIVEN=1; shift ;;
    --touptek) TOUP="$2"; shift ;;
    --touptek-source) TOUP_SRC="$2"; shift ;;
    --touptek-origin) TOUP_ORIGIN="$2"; shift ;;
    --asi) ASI="$2"; shift ;;
    --efw) EFW="$2"; shift ;;
    --eaf) EAF="$2"; shift ;;
    --caa) CAA="$2"; shift ;;
    --poa-fw) POA="$2"; shift ;;
    *) sed -n 2,26p "$0" >&2; exit 2 ;;
  esac
  shift
done
# ToupTek alone: add to the release the manifest already names
ADD_ONLY=0
if [ -n "$TOUP" ] && [ -z "$ASI$EFW$EAF$CAA$POA" ]; then
  ADD_ONLY=1
  if [ "$TAG_GIVEN" = 0 ]; then TAG=$(python3 -I -c 'import json; print(json.load(open("vendor/sdk-manifest.json"))["release_tag"])'); fi
else
  [ -n "$ASI" ] && [ -n "$EFW" ] && [ -n "$EAF" ] || { sed -n 2,26p "$0" >&2; exit 2; }
fi

SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/rf-vendor.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
OUT="vendor/.cache/upload-$TAG"
[ "$ADD_ONLY" = 1 ] && OUT="vendor/.cache/upload-$TAG-touptek"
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

if [ -n "$ASI" ]; then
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
fi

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

if [ -n "$TOUP" ]; then
  [ -d "$TOUP" ] || { echo "--touptek takes a folder (arm64/, x64/, toupcam.h)" >&2; exit 1; }
  TOUP_URL="${TOUP_SRC:-https://github.com/indilib/indi-3rdparty/tree/master/libtoupcam (INDI redistributes the ToupTek library; give the commit with --touptek-source)}"
  TOUP_LIC="ToupTek's SDK has no licence text. ToupTek support, 2026-12-14: no licence is required to use the SDK; when it is integrated in your own software, acknowledge the SDK and say which version is used (About block, vendor/toupcam/NOTICE-TOUPTEK-SDK.txt)"
  TOUP_VER=""
  for pair in "arm64:arm64" "amd64:x64"; do
    A=${pair%%:*}; S=${pair##*:}
    f=""
    for c in "$TOUP/$S/libtoupcam.so" "$TOUP/$S/libtoupcam.bin" "$TOUP/linux/$S/libtoupcam.so"; do [ -f "$c" ] && { f="$c"; break; }; done
    [ -n "$f" ] || { echo "no libtoupcam.so (or .bin) for $A in $TOUP ($S/, linux/$S/)" >&2; exit 1; }
    # the SDK version is the string Toupcam_Version() returns, found in the file (60.<build>.<yyyymmdd>); the file is not executed
    v=$(python3 -I -c 'import re,sys; d=open(sys.argv[1],"rb").read(); m=sorted(set(re.findall(rb"(?<![0-9.])60\.[0-9]{4,6}\.[0-9]{8}(?![0-9.])", d))); print(m[-1].decode() if len(m)==1 else "")' "$f")
    [ -n "$v" ] || { echo "cannot find ONE version string (60.<build>.<date>) in $f: not going on" >&2; exit 1; }
    [ -z "$TOUP_VER" ] || [ "$TOUP_VER" = "$v" ] || { echo "arm64 and amd64 libraries differ in version ($TOUP_VER, $v): not going on" >&2; exit 1; }
    TOUP_VER="$v"
    asset="toupcam-$A-libtoupcam.so"
    cp "$f" "$OUT/$asset"
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "ToupTek" "Toupcam SDK" "$v" "$A" libtoupcam.so "$asset" "${TOUP_ORIGIN:-libtoupcam/$S/$(basename "$f")}" "$TOUP_URL" "$TOUP_LIC" true "$OUT/$asset" >> "$ROWS"
  done
  [ -f "$TOUP/toupcam.h" ] || { echo "no toupcam.h in $TOUP" >&2; exit 1; }
  grep -q "Version: $TOUP_VER" "$TOUP/toupcam.h" || echo "WARNING: toupcam.h does not say Version: $TOUP_VER: is the header from the same SDK?" >&2
  mkdir -p vendor/toupcam/include
  cp "$TOUP/toupcam.h" vendor/toupcam/include/toupcam.h
  cat > vendor/toupcam/NOTICE-TOUPTEK-SDK.txt <<NOTICE
ToupTek SDK (libtoupcam), version $TOUP_VER
Copyright ToupTek. libtoupcam.so is ToupTek's library, shipped unmodified in /opt/rustflare/lib/ and used by RustFlare to drive ToupTek
cameras, ToupTek filter wheels and the OEM cameras built on the same SDK.

ToupTek's SDK carries no licence text. ToupTek support (2026-12-14): no licence is required to use the ToupTek SDK; if it is integrated in
your own software, include an acknowledgement of the ToupTek SDK in an appropriate section such as About or Acknowledgements, and say which
SDK version is used. RustFlare does that in its About block (More tab, Help and records) and in this file.

Source of this copy: $TOUP_URL
NOTICE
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
# an entry of an earlier manifest is replaced in place by the new one of the same vendor, product and architecture; the others stay as they were; new ones go last
old = os.path.join("vendor", "sdk-manifest.json")
merged = []
if os.path.exists(old):
    for f in json.load(open(old))["files"]:
        same = [n for n in files if n["vendor"] == f["vendor"] and n["product"] == f["product"] and n["arch"] == f["arch"]]
        merged.append(same[0] if same else f)
for n in files:
    if not any(m is n for m in merged):
        merged.append(n)
files = merged
json.dump({"repo": "ddompe/rustflare", "release_tag": tag, "files": files}, open(old, "w"), indent=2)
open(old, "a").write("\n")
PY

echo
echo "Assets collected in $OUT:"
(cd "$OUT" && ls -l)
echo
echo "Manifest rewritten: vendor/sdk-manifest.json (review the diff, commit it). The owner then uploads the assets (this script uploads nothing):"
echo
if [ "$ADD_ONLY" = 1 ]; then
  echo "  gh release upload $TAG $OUT/* --repo ddompe/rustflare      # ADDS to the existing release $TAG (--clobber only to replace an asset)"
else
  echo "  gh release create $TAG --repo ddompe/rustflare --prerelease --title \"$TAG (vendor SDK libraries)\" \\"
  echo "     --notes \"Vendor SDK libraries used by the .deb packages; sha256 in vendor/sdk-manifest.json. Not source: do not download for use.\" \\"
  echo "     --target main $OUT/*"
fi
echo
echo "Check it with: RUSTFLARE_VENDOR_DIR= scripts/fetch-vendor-sdks.sh --arch all   (downloads from the release and verifies every sha256)"
