#!/usr/bin/env bash
# libusb for the macOS app, built from the pinned, unmodified release source (LGPL-2.1, vendor/libusb/), into <lib folder>.
#
#   scripts/build-macos-libusb.sh <lib folder>
#
# Built here, and not taken ready-made, because of `ac_cv_func_pipe2=no`: an SDK for macOS 27 declares pipe2(), configure then uses it, and on
# an older macOS the symbol is null, so the first libusb_init() of a camera library crashes the server.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LIB="$(mkdir -p "$1" && cd "$1" && pwd)"
NAME=libusb-1.0.30
SHA=fea36f34f9156400209595e300840767ab1a385ede1dc7ee893015aea9c6dbaf
CACHE="$ROOT/vendor/.cache/libusb"
mkdir -p "$CACHE"
if ! echo "$SHA  $CACHE/$NAME.tar.bz2" | shasum -a 256 -c - >/dev/null 2>&1; then
  curl -sfL --retry 3 -o "$CACHE/$NAME.tar.bz2" "https://github.com/libusb/libusb/releases/download/v1.0.30/$NAME.tar.bz2"
  echo "$SHA  $CACHE/$NAME.tar.bz2" | shasum -a 256 -c - >/dev/null
fi
# the build tools of libusb do not take a path with a space
BUILD="$(mktemp -d /tmp/skyctl-libusb.XXXXXX)"
trap 'rm -rf "$BUILD"' EXIT
tar -xjf "$CACHE/$NAME.tar.bz2" -C "$BUILD"
(
  cd "$BUILD/$NAME"
  export MACOSX_DEPLOYMENT_TARGET=15.0
  ./configure --prefix=/usr/local --disable-static CFLAGS="-O2 -arch arm64" ac_cv_func_pipe2=no >"$BUILD/configure.log" 2>&1 || { cat "$BUILD/configure.log"; exit 1; }
  make >"$BUILD/make.log" 2>&1 || { cat "$BUILD/make.log"; exit 1; }
)
OUT="$LIB/libusb-1.0.0.dylib"
cp "$BUILD/$NAME/libusb/.libs/libusb-1.0.0.dylib" "$OUT"
chmod 755 "$OUT"
install_name_tool -id @rpath/libusb-1.0.0.dylib "$OUT"
codesign --force --sign - "$OUT"
if nm -u "$OUT" | grep -qx _pipe2; then echo "libusb still calls pipe2()" >&2; exit 1; fi
echo "built $OUT"
