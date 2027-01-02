#!/usr/bin/env bash
# Builds the macOS app (ADR 0094): the server and the stacker, the web page, the makers' libraries and the sky data, in the
# Tauri shell of desktop/shell/. On an Apple silicon Mac only. Signed ad hoc, unless SKYCTL_SIGN_IDENTITY names a Developer ID Application
# identity: then every Mach-O in the app is signed with it (hardened runtime, timestamp), and with SKYCTL_NOTARY_KEY_PATH, _KEY_ID and
# _ISSUER the app and the disk image are notarized and stapled (docs/releasing-macos-signing.md; the CI sets these from the secrets).
#
#   scripts/build-macos-app.sh                      SkyCtl.app
#   scripts/build-macos-app.sh --bundles app,dmg    also the .dmg (scripts/make-macos-dmg.sh, not Tauri's bundler; it mounts a volume
#                                                   while it is made)
#
# Further arguments go to `tauri build` (the release workflow adds `--config` files). Needs: the Rust toolchain, Node, the Command Line Tools.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || { echo "the macOS app is built on an Apple silicon Mac" >&2; exit 2; }
export MACOSX_DEPLOYMENT_TARGET=15.0
TAURI_CLI="${TAURI_CLI:-@tauri-apps/cli@2.13.1}"
FEATURES=skyctl-server/asi,skyctl-server/eaf,skyctl-server/efw,skyctl-server/caa,skyctl-server/playerone,skyctl-server/playerone-wheel,skyctl-server/toupcam,skyctl-server/qhy,skyctl-server/svbony,skyctl-server/ble
[ $# -gt 0 ] || set -- --bundles app
# "dmg" is taken out of what Tauri bundles: the disk image is made afterwards, from the finished app
DMG=
args=()
prev=
for a in "$@"; do
  if [ "$prev" = --bundles ]; then
    case ",$a," in *,dmg,*) DMG=1; a=app ;; esac
  fi
  args+=("$a")
  prev="$a"
done
set -- "${args[@]}"

(cd web && { [ -d node_modules ] || npm ci; } && npm run build)
cargo build --release -p skyctl-server -p skyctl-stack --features "$FEATURES"
OUT="${CARGO_TARGET_DIR:-target}/release"

STAGE=desktop/shell/stage
rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/notices" "$STAGE/sky/pack" "$STAGE/sky/deep" "$STAGE/sky/skyview"
for b in skyctl-server skyctl-stack; do cp "$OUT/$b" "$STAGE/bin/$b-aarch64-apple-darwin"; done
cp -R web/dist "$STAGE/web"
cp LICENSE NOTICE.md "$STAGE/notices/"
# the makers' libraries and libusb, checked by hash; not in the repository (ADR 0043)
python3 -I scripts/fetch-macos-vendor-libs.py "$STAGE/lib" "$STAGE/notices"
# libusb is built here (scripts/build-macos-libusb.sh says why) and replaces the fetched one
scripts/build-macos-libusb.sh "$STAGE/lib"
# code on Apple silicon must be signed to load: a library that has no valid signature gets an ad-hoc one
find "$STAGE/lib" -name '*.dylib' -type f | while read -r lib; do codesign --verify "$lib" 2>/dev/null || codesign --force --sign - "$lib"; done
# the sky map's base data with its licence texts, the same pinned files the Linux package puts in /opt/skyctl/sky (the colour picture is
# downloaded on request, ADR 0089)
PACK="$(scripts/fetch-sky-pack.sh)"; DEEP="$(scripts/fetch-sky-deep.sh)"; VIEW="$(scripts/fetch-skyview.sh)"
cp -R "$PACK"/. "$STAGE/sky/pack/"
cp -R "$DEEP" "$STAGE/sky/deep/$(basename "$DEEP")"; rm -f "$STAGE"/sky/deep/*/.pinned
cp -R "$VIEW" "$STAGE/sky/skyview/$(basename "$VIEW")"
node web/scripts/precompress.mjs "$STAGE/sky/skyview"

VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version = "\(.*\)"/\1/p;}' Cargo.toml | head -1)"
cd desktop/shell
# CFBundleVersion takes digits and dots only, so a beta's "-betaN" is left out of it (scripts/version.py numeric)
echo "{\"version\":\"$VERSION\",\"bundle\":{\"macOS\":{\"bundleVersion\":\"$(python3 -I ../../scripts/version.py numeric "$VERSION")\"}}}" > version.conf.json
npx --yes "$TAURI_CLI" build --config version.conf.json "$@" -- --locked
APP="${CARGO_TARGET_DIR:-target}/release/bundle/macos/SkyCtl.app"
# Tauri signed the app ad hoc; here every Mach-O in it is signed again, inside out (its own signing does not reach the makers' libraries)
SIGN="${SKYCTL_SIGN_IDENTITY:--}"
NOTARIZE=
[ "$SIGN" != - ] && [ -n "${SKYCTL_NOTARY_KEY_PATH:-}" ] && NOTARIZE=1
if [ "$SIGN" = - ]; then echo "::notice::signed ad hoc (no Developer ID identity): not notarized"; fi
../../scripts/macos-sign.sh sign "$APP" "$SIGN" --entitlements entitlements.plist
../../scripts/macos-sign.sh verify "$APP" $([ "$SIGN" = - ] || echo --signed)
if [ -n "$NOTARIZE" ]; then ../../scripts/macos-notarize.sh "$APP"; fi
# the updater's archive and its signature are made again from the finished app (Tauri made them before it was signed for real)
UPD="${APP%/SkyCtl.app}/SkyCtl.app.tar.gz"
if [ -f "$UPD" ]; then
  rm -f "$UPD" "$UPD.sig"
  COPYFILE_DISABLE=1 tar -czf "$UPD" -C "$(dirname "$APP")" SkyCtl.app
  npx --yes "$TAURI_CLI" signer sign -k "$TAURI_SIGNING_PRIVATE_KEY" -p "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" "$UPD" >/dev/null
  [ -s "$UPD.sig" ] || { echo "the updater archive has no signature" >&2; exit 1; }
fi
if [ -n "$DMG" ]; then
  D="${APP%/macos/SkyCtl.app}/dmg"
  rm -f "$D"/SkyCtl_*.dmg
  ../../scripts/make-macos-dmg.sh "$APP" "$D/SkyCtl_${VERSION}_aarch64.dmg"
  if [ -n "$NOTARIZE" ]; then ../../scripts/macos-notarize.sh "$D/SkyCtl_${VERSION}_aarch64.dmg"; fi
fi
echo "built desktop/shell: $APP (version $VERSION)"
