#!/usr/bin/env bash
# Makes the macOS disk image from a built SkyCtl.app, with its window laid out (background, icon places). Tauri's own bundler asks
# the Finder to arrange the window, which is not reliable on a CI runner; dmgbuild writes the .DS_Store itself.
#   scripts/make-macos-dmg.sh <SkyCtl.app> <out.dmg>
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$1"
OUT="$2"
SHELL_DIR="$ROOT/desktop/shell"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
# Python 3.10 or newer (dmgbuild's need); macOS's own /usr/bin/python3 is older
"${PYTHON:-python3}" -m venv "$WORK/venv"
"$WORK/venv/bin/pip" install --quiet --disable-pip-version-check --require-hashes -r "$ROOT/scripts/macos-dmg-requirements.txt"
# one TIFF with both resolutions, so the picture is sharp on a Retina screen
tiffutil -cathidpicheck "$SHELL_DIR/dmg/background.png" "$SHELL_DIR/dmg/background@2x.png" -out "$WORK/background.tiff"
mkdir -p "$(dirname "$OUT")"
rm -f "$OUT"
"$WORK/venv/bin/dmgbuild" -s "$ROOT/scripts/macos-dmg-settings.py" \
  -D app="$APP" -D conf="$SHELL_DIR/tauri.macos.conf.json" -D background="$WORK/background.tiff" SkyCtl "$OUT"
# signed as the app is: ad hoc, or with the Developer ID identity and a timestamp (notarization asks for both on the image too)
if [ "${SKYCTL_SIGN_IDENTITY:--}" = - ]; then
  codesign --force --sign - "$OUT"
else
  codesign --force --sign "$SKYCTL_SIGN_IDENTITY" --timestamp ${SKYCTL_KEYCHAIN:+--keychain "$SKYCTL_KEYCHAIN"} "$OUT"
fi
