#!/usr/bin/env bash
# Tests scripts/fetch-skyview.sh and scripts/update-skyview-pin.sh on a small synthetic release made here (no network, no skyview checkout):
# the committed manifest is refused while it holds placeholders; a pinned release is fetched, from a folder and from an archive, and cached;
# a changed file, a changed archive, a missing file and a placeholder hash are refused and leave nothing in the cache.
set -uo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
fail=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }
expect() { # name want_exit command...
  local name=$1 want=$2; shift 2
  "$@" >"$T/out" 2>"$T/err"; local rc=$?
  if [ "$rc" = "$want" ]; then ok "$name"; else bad "$name (exit $rc, wanted $want): $(tail -2 "$T/err" | tr '\n' ' ')"; fi
}

V=9.8.7
mkdir -p "$T/rel/skyview-$V"
R="$T/rel/skyview-$V"
printf '\0asm fake wasm' > "$R/skyview_wasm_bg.wasm"
echo 'export default 1' > "$R/skyview_wasm.js"
echo 'export class SkyViewElement {}' > "$R/sky-view.js"
echo 'export class SkyViewElement {}' > "$R/sky-view.d.ts"
echo 'font' > "$R/DejaVuSansMono.ttf"
echo 'licence' > "$R/DejaVu-LICENSE.txt"
echo 'MIT' > "$R/LICENSE"
echo 'third party' > "$R/THIRD_PARTY_LICENSES.md"
echo 'sums' > "$R/SHA256SUMS"
sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
python3 -I - "$T/rel" "$V" <<'PY'
import hashlib, json, os, sys
rel, v = sys.argv[1:3]
d = os.path.join(rel, f"skyview-{v}")
files = []
for n in sorted(os.listdir(d)):
    if n == "SHA256SUMS": continue
    b = open(os.path.join(d, n), "rb").read()
    files.append({"path": "code/" + n, "sha256": hashlib.sha256(b).hexdigest(), "bytes": len(b), "spdx": "MIT"})
files.append({"path": "pack/manifest.json", "sha256": "0" * 64, "bytes": 2, "spdx": "see the files below"})
json.dump({"format": "skyview-artifact", "format_version": 1, "name": "skyview", "version": v, "commit": "a" * 40, "pack": {"pack_version": "2026.12.1", "format_version": 1}, "files": files}, open(os.path.join(rel, "skyview-artifact.json"), "w"))
PY
(cd "$T/rel" && tar czf "skyview-$V.tgz" "skyview-$V")
(cd "$T/rel" && for f in skyview-artifact.json "skyview-$V.tgz"; do echo "$(sha "$f")  $f"; done > SHA256SUMS)

export SKYCTL_SKYVIEW_CACHE="$T/cache"
# 1. the committed manifest is pinned (real hashes, no placeholder), and a manifest with placeholders is refused with exit 3 (nothing is fetched)
grep -q '"released": true' vendor/skyview-manifest.json && ! grep -q '"sha256": "UNPINNED"' vendor/skyview-manifest.json && ok "the committed manifest is pinned" || bad "the committed manifest holds placeholder pins"
sed 's/"released": true/"released": false/' vendor/skyview-manifest.json > "$T/unpinned.json"
SKYCTL_SKYVIEW_MANIFEST="$T/unpinned.json" expect "a manifest with placeholder pins is refused" 3 scripts/fetch-skyview.sh

# 2. update-skyview-pin.sh writes a manifest from the release
export SKYCTL_SKYVIEW_MANIFEST="$T/manifest.json"
export SKYCTL_SKYVIEW_RELEASE_DIR="$T/rel"
expect "update-skyview-pin.sh pins a release" 0 scripts/update-skyview-pin.sh "$V"
grep -q '"released": true' "$T/manifest.json" && ok "the written manifest is released" || bad "the written manifest is not released"
expect "update-skyview-pin.sh does not find a release that is not there" 3 scripts/update-skyview-pin.sh 9.8.6
cp "$T/rel/skyview-artifact.json" "$T/art.bak"; echo ' ' >> "$T/rel/skyview-artifact.json"
expect "update-skyview-pin.sh refuses an artifact that is not the one in SHA256SUMS" 1 scripts/update-skyview-pin.sh "$V"
cp "$T/art.bak" "$T/rel/skyview-artifact.json"
unset SKYCTL_SKYVIEW_RELEASE_DIR

# 3. a folder as the source
export SKYCTL_SKYVIEW_SRC="$R"
expect "fetch from a folder" 0 scripts/fetch-skyview.sh
[ "$(cat "$T/out")" = "$T/cache/$V" ] && ok "it prints the cache folder" || bad "printed '$(cat "$T/out")'"
[ -f "$T/cache/$V/skyview_wasm_bg.wasm" ] && [ ! -e "$T/cache/$V/SHA256SUMS" ] && ok "the pinned files are in the cache, nothing else" || bad "the cache holds the wrong files"
SKYCTL_SKYVIEW_SRC=/nonexistent expect "a second run takes everything from the cache" 0 scripts/fetch-skyview.sh

# 4. a changed file is refused and nothing enters the cache
rm -rf "$T/cache"
cp "$R/sky-view.js" "$T/sv.bak"; echo 'tampered' >> "$R/sky-view.js"
expect "a changed file is refused" 1 scripts/fetch-skyview.sh
[ ! -e "$T/cache/$V" ] && ok "and nothing is kept" || bad "a refused fetch left files in the cache"
cp "$T/sv.bak" "$R/sky-view.js"
# 5. a changed cached file is fetched again, not trusted
expect "fetch again" 0 scripts/fetch-skyview.sh
echo 'tampered' >> "$T/cache/$V/skyview_wasm.js"
expect "a damaged cached file is replaced from the source" 0 scripts/fetch-skyview.sh
[ "$(sha "$T/cache/$V/skyview_wasm.js")" = "$(sha "$R/skyview_wasm.js")" ] && ok "the replaced file is the pinned one" || bad "the damaged file is still there"
# 6. a missing file is exit 3
rm -rf "$T/cache"; mv "$R/LICENSE" "$T/LICENSE.bak"
expect "a missing file is exit 3" 3 scripts/fetch-skyview.sh
mv "$T/LICENSE.bak" "$R/LICENSE"
unset SKYCTL_SKYVIEW_SRC

# 7. the archive path (a file:// base: curl reads it), the archive and the artifact are checked against the pins
rm -rf "$T/cache"
sed "s#https://github.com/skyctl-space/skyview/releases/download/v$V#file://$T/rel#" "$T/manifest.json" > "$T/manifest-file.json"
export SKYCTL_SKYVIEW_MANIFEST="$T/manifest-file.json"
expect "fetch from the archive" 0 scripts/fetch-skyview.sh
[ -s "$T/cache/$V/skyview_wasm_bg.wasm" ] && ok "the archive's files are in the cache" || bad "no file from the archive"
rm -rf "$T/cache"; cp "$T/rel/skyview-$V.tgz" "$T/tgz.bak"; head -c 100 /dev/urandom > "$T/rel/skyview-$V.tgz"
expect "a changed archive is refused" 1 scripts/fetch-skyview.sh
cp "$T/tgz.bak" "$T/rel/skyview-$V.tgz"
# 8. a placeholder inside an otherwise released manifest is refused
sed 's/"sha256": "[0-9a-f]\{64\}"/"sha256": "UNPINNED"/' "$T/manifest.json" > "$T/manifest-bad.json"
SKYCTL_SKYVIEW_MANIFEST="$T/manifest-bad.json" expect "a placeholder hash in a released manifest is refused" 1 scripts/fetch-skyview.sh

exit $fail
