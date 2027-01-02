#!/usr/bin/env bash
# Cross-compile SkyCtl for a Raspberry Pi (arm64, the default) or an x86-64 Linux computer (amd64) and build the .deb into ./dist/
#
# Needs: the rustup target of the architecture, zig, cargo-zigbuild, cargo-deb, node+npm
#   rustup target add aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu
#   cargo install --locked cargo-zigbuild cargo-deb      (zig: https://ziglang.org/download/ or `pip install ziglang`)
# Usage: scripts/build-deb.sh [--arch arm64|amd64] [--skip-web] [--version X.Y.Z-N | X.Y.Z~betaM-N]  (scripts/version.py deb)
# SHA256SUMS in dist/ covers every package there, so building both architectures into one folder gives one checksum file.
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH=arm64
GLIBC=2.35        # Debian 12, Ubuntu 22.04, Raspberry Pi OS bookworm and newer (an older glibc target also runs on newer systems)
SKIP_WEB=0
VERSION=""
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH="$2"; shift ;;
    --skip-web) SKIP_WEB=1 ;;
    --version) VERSION="$2"; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
  shift
done

case "$ARCH" in
  arm64) TARGET=aarch64-unknown-linux-gnu ;;
  amd64) TARGET=x86_64-unknown-linux-gnu ;;
  *) echo "unknown architecture $ARCH (arm64 or amd64)" >&2; exit 2 ;;
esac

if [ "$SKIP_WEB" = 0 ]; then
  (cd web && npm ci --no-audit --no-fund && npm run build)
fi
[ -f web/dist/index.html ] || { echo "web/dist missing: build the UI first" >&2; exit 1; }
# the box sends the page compressed and compresses nothing itself: .br and .gz are written beside the files here (the sky map's component below)
node web/scripts/precompress.mjs web/dist

# a local build says so, with its commit, in the corner of every screen (a CI or release build shows the plain version)
if [ -z "${CI:-}" ] && command -v git >/dev/null 2>&1; then
  SKYCTL_BUILD="local $(git rev-parse --short HEAD 2>/dev/null)$([ -n "$(git status --porcelain 2>/dev/null)" ] && echo '+changes' || true)"
  export SKYCTL_BUILD
fi

# --features eaf: ZWO EAF focusers, loads libEAFFocuser (bundled in /opt/skyctl/lib) at run time
# --features efw: ZWO EFW filter wheels, loads libEFWFilter (bundled in /opt/skyctl/lib) at run time
# --features caa: ZWO CAA rotators, loads libCAA (bundled in /opt/skyctl/lib) at run time
# --features asi: ZWO ASI cameras, loads libASICamera2 (bundled in /opt/skyctl/lib, ADR 0043) at run time, ADR 0014
# --features ble: Bluetooth mount link over BlueZ/D-Bus (pure Rust zbus, bluez is a Recommends), ADR 0015
# --features toupcam: ToupTek cameras and EFW filter wheels, loads libtoupcam (bundled in /opt/skyctl/lib, ADR 0043 addendum) at run time, ADR 0038
# --features qhy: QHY cameras, loads libqhyccd (bundled in /opt/skyctl/lib with the firmware in /opt/skyctl/lib/qhy-firmware, ADR 0055) at run time
# --features svbony: SVBONY cameras, loads libSVBCameraSDK (bundled in /opt/skyctl/lib, ADR 0043 addendum) at run time
# --features playerone-wheel: Player One filter wheels, loads libPlayerOnePW (bundled in /opt/skyctl/lib, ADR 0043) at run time
# --features playerone: Player One camera support (bundles the vendor library, see ADR 0006)
cargo zigbuild --release -p skyctl-server --features playerone,playerone-wheel,asi,eaf,efw,caa,ble,toupcam,qhy,svbony --target "$TARGET.$GLIBC"
# the stacker: no native dependencies, a separate low-priority program (docs/project/proposal-onboard-stacking.md)
cargo zigbuild --release -p skyctl-stack --target "$TARGET.$GLIBC"
# the Wi-Fi helper (ADR 0081): a root helper, std and serde only, started as skyctl-wifi@<verb>.service
cargo zigbuild --release -p skyctl-wifi-helper --target "$TARGET.$GLIBC"
# the update helper (ADR 0098): a root helper, std and serde only, started as skyctl-update@<verb>.service
cargo zigbuild --release -p skyctl-update-helper --target "$TARGET.$GLIBC"

# The vendor libraries are NOT in the app's package: each vendor is a package of its own, skyctl-driver-<vendor> (ADR 0090: ZWO's camera, filter wheel, EAF and rotator, ToupTek's
# libtoupcam, QHY's libqhyccd with its firmware, Player One's filter wheel), installed in /opt/skyctl/lib (ADR 0043), so each can be updated without the app. They are not in the
# repository either: the fetch script downloads them from the release named in vendor/sdk-manifest.json (or takes them from SKYCTL_VENDOR_DIR) and checks every sha256 (it skips
# what is already in vendor/.cache, verified); scripts/build-driver-debs.py packs them into dist/ after the app's package.
set +e
VENDOR_DIR=$(scripts/fetch-vendor-sdks.sh --arch "$ARCH")
FETCH=$?
set -e
DRIVER_ARGS=()
if [ "$FETCH" = 0 ]; then
  :
elif [ "$FETCH" = 3 ] && [ -n "${SKYCTL_VENDOR_OPTIONAL:-}" ]; then
  # a pull request whose release lacks some assets (CI sets this for pull requests only: a pull request adds a library that the owner uploads after review):
  # the files that were fetched and verified go in, the package says what it lacks, and a vendor with no file at all has no package (the app depends on it: install tests then fail)
  echo "WARNING: some vendor libraries are not in the release yet (SKYCTL_VENDOR_OPTIONAL): building the driver packages with the ones that are" >&2
  DRIVER_ARGS+=(--allow-missing)
else
  echo "the vendor libraries could not be fetched or verified (exit $FETCH): see scripts/fetch-vendor-sdks.sh" >&2
  exit 1
fi
# the app's package depends on every driver package at least at the version its code needs: the numbers live in the manifest, the Cargo.toml line must agree
python3 -I scripts/build-driver-debs.py --check-cargo crates/server/Cargo.toml

# The sky data pack (the objects, the star names and the licence texts the server reads for search and visibility): not in the repository either; the fetch
# script downloads it into vendor/.cache/sky-pack and checks every sha256 against vendor/sky-pack-manifest.json. Staged where the package's asset list looks
# (it ends up in /opt/skyctl/sky/pack). A box without it works and answers "no sky data yet".
SKY_STAGE="${CARGO_TARGET_DIR:-target}/$TARGET/release/sky-pack"
rm -rf "$SKY_STAGE"; mkdir -p "$SKY_STAGE"
set +e
SKY_DIR=$(scripts/fetch-sky-pack.sh)
SKY_FETCH=$?
set -e
if [ "$SKY_FETCH" = 0 ]; then
  cp -R "$SKY_DIR"/. "$SKY_STAGE"/
elif [ "$SKY_FETCH" = 3 ] && [ -n "${SKYCTL_SKY_PACK_OPTIONAL:-}" ]; then
  echo "WARNING: building WITHOUT the sky data pack (SKYCTL_SKY_PACK_OPTIONAL): the computer will say 'no sky data yet'" >&2
  echo "This package was built without the sky data pack (its source was not reachable)." > "$SKY_STAGE/NOT-BUNDLED.txt"
else
  echo "the sky data pack could not be fetched or verified (exit $SKY_FETCH): see scripts/fetch-sky-pack.sh" >&2
  exit 1
fi

# The skyview component (wasm, JS glue, sky-view.js, the font, the licence texts: the code archive only; the data pack is the one above): pinned by sha256 in
# vendor/skyview-manifest.json, fetched by scripts/fetch-skyview.sh into vendor/.cache/skyview/<version>/ and staged as <version>/ where the package's asset
# list looks (it ends up in /opt/skyctl/sky/skyview/<version>/, served read-only at /sky/skyview/<version>/). A fetch that cannot reach the release exits 3:
# only SKYCTL_SKYVIEW_OPTIONAL (CI sets it for pull requests) lets the build go on without it; main and tags may not.
SKYVIEW_STAGE="${CARGO_TARGET_DIR:-target}/$TARGET/release/skyview"
rm -rf "$SKYVIEW_STAGE"; mkdir -p "$SKYVIEW_STAGE"
set +e
SKYVIEW_DIR=$(scripts/fetch-skyview.sh)
SKYVIEW_FETCH=$?
set -e
if [ "$SKYVIEW_FETCH" = 0 ]; then
  SKYVIEW_VERSION=$(basename "$SKYVIEW_DIR")
  mkdir -p "$SKYVIEW_STAGE/$SKYVIEW_VERSION"
  cp -R "$SKYVIEW_DIR"/. "$SKYVIEW_STAGE/$SKYVIEW_VERSION"/
elif [ "$SKYVIEW_FETCH" = 3 ] && [ -n "${SKYCTL_SKYVIEW_OPTIONAL:-}" ]; then
  echo "WARNING: building WITHOUT the skyview component (SKYCTL_SKYVIEW_OPTIONAL): the sky page has no map" >&2
  echo "This package was built without the skyview component (its release could not be reached)." > "$SKYVIEW_STAGE/NOT-BUNDLED.txt"
else
  echo "the skyview component could not be fetched or verified (exit $SKYVIEW_FETCH): see scripts/fetch-skyview.sh" >&2
  exit 1
fi

# The DSS2 colour tiles of the map (an 86 MB archive) are NOT in the app's package: they are the package `skyctl-sky-colour` (ADR 0089), architecture "all", built here by
# scripts/build-colour-deb.py from the pinned archive (vendor/sky-colour-manifest.json, fetched and verified by scripts/fetch-sky-colour.sh, byte for byte) and installed in
# /opt/skyctl/sky/colour/<version>/ (served read-only at /sky/colour/<version>/). The app works without it: the map then draws the data pack's own all-sky picture.
# Exit 3 (release not reachable) is tolerated only with SKYCTL_SKY_COLOUR_OPTIONAL (CI sets it for pull requests), and SKYCTL_SKY_COLOUR=0 leaves the package out on
# purpose (a small local build).
COLOUR_STAGE="${CARGO_TARGET_DIR:-target}/$TARGET/release/sky-colour"
rm -rf "$COLOUR_STAGE"; mkdir -p "$COLOUR_STAGE"
if [ "${SKYCTL_SKY_COLOUR:-1}" = 0 ]; then
  echo "no colour package (SKYCTL_SKY_COLOUR=0)" >&2
else
  set +e
  COLOUR_DIR=$(scripts/fetch-sky-colour.sh)
  COLOUR_FETCH=$?
  set -e
  if [ "$COLOUR_FETCH" = 0 ]; then
    COLOUR_VERSION=$(basename "$COLOUR_DIR")
    mkdir -p "$COLOUR_STAGE/$COLOUR_VERSION"
    (cd "$COLOUR_DIR" && tar -cf - --exclude=.pinned .) | (cd "$COLOUR_STAGE/$COLOUR_VERSION" && tar -xf -)
  elif [ "$COLOUR_FETCH" = 3 ] && [ -n "${SKYCTL_SKY_COLOUR_OPTIONAL:-}" ]; then
    echo "WARNING: building WITHOUT the colour package (SKYCTL_SKY_COLOUR_OPTIONAL)" >&2
    echo "no colour package (their release could not be reached)" >&2
  else
    echo "the colour tiles could not be fetched or verified (exit $COLOUR_FETCH): see scripts/fetch-sky-colour.sh" >&2
    exit 1
  fi
fi

# The deep star pack of the map (a 4 MB archive, stars of magnitude 9 to 12 near the ecliptic and the framing targets, non-commercial like the base pack's stars):
# pinned by sha256 in vendor/sky-deep-manifest.json, fetched and verified by scripts/fetch-sky-deep.sh, staged as <version>/ (it ends up in
# /opt/skyctl/sky/deep/<version>/, served read-only at /sky/deep/<version>/). A box without it draws the base pack's stars (to magnitude 9). Exit 3 is tolerated
# only with SKYCTL_SKY_DEEP_OPTIONAL (CI sets it for pull requests), and SKYCTL_SKY_DEEP=0 leaves it out on purpose.
DEEP_STAGE="${CARGO_TARGET_DIR:-target}/$TARGET/release/sky-deep"
rm -rf "$DEEP_STAGE"; mkdir -p "$DEEP_STAGE"
if [ "${SKYCTL_SKY_DEEP:-1}" = 0 ]; then
  echo "This package was built without the deep star pack (SKYCTL_SKY_DEEP=0)." > "$DEEP_STAGE/NOT-BUNDLED.txt"
else
  set +e
  DEEP_DIR=$(scripts/fetch-sky-deep.sh)
  DEEP_FETCH=$?
  set -e
  if [ "$DEEP_FETCH" = 0 ]; then
    DEEP_VERSION=$(basename "$DEEP_DIR")
    mkdir -p "$DEEP_STAGE/$DEEP_VERSION"
    (cd "$DEEP_DIR" && tar -cf - --exclude=.pinned .) | (cd "$DEEP_STAGE/$DEEP_VERSION" && tar -xf -)
  elif [ "$DEEP_FETCH" = 3 ] && [ -n "${SKYCTL_SKY_DEEP_OPTIONAL:-}" ]; then
    echo "WARNING: building WITHOUT the deep star pack (SKYCTL_SKY_DEEP_OPTIONAL)" >&2
    echo "This package was built without the deep star pack (its release could not be reached)." > "$DEEP_STAGE/NOT-BUNDLED.txt"
  else
    echo "the deep star pack could not be fetched or verified (exit $DEEP_FETCH): see scripts/fetch-sky-deep.sh" >&2
    exit 1
  fi
fi

# (the component's wasm and script; the same .br and .gz as the page's)
if ls "$SKYVIEW_STAGE"/*/*.wasm >/dev/null 2>&1; then node web/scripts/precompress.mjs "$SKYVIEW_STAGE"; fi

# the app's package DEPENDS on the colour package (ADR 0089, amended) at least at the version that first held the pictures: the one number lives in the manifest, the Cargo.toml line must agree
COLOUR_MIN=$(python3 -I scripts/build-colour-deb.py --print min)
grep -q "^depends = .*skyctl-sky-colour (>= $COLOUR_MIN)" crates/server/Cargo.toml || { echo "crates/server/Cargo.toml: depends must name skyctl-sky-colour (>= $COLOUR_MIN) (ADR 0089)" >&2; exit 1; }

mkdir -p dist
# A local build without --version must sort ABOVE the released version it is based on (dpkg: 0.2.6 < 0.2.6+dev...
# < 0.2.7), so it can be installed over it (a plain `apt install ./x.deb`) and the next release still upgrades it.
# The base is never below the first version that has the split packages (the colour package and the drivers say Breaks: skyctl (<< that), ADR 0089 and 0090),
# because Cargo.toml on main can be older than the last release: the app of a local build must satisfy those ranges or apt refuses the set.
if [ -z "$VERSION" ]; then
  WS=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
  SPLIT=$(python3 -I scripts/build-colour-deb.py --print splitversion)
  BASE=$(printf '%s\n%s\n' "$WS" "$SPLIT" | sort -V | tail -1)
  # 1.0.0-beta1 is 1.0.0~beta1 to dpkg (before 1.0.0, not after it)
  VERSION="$(python3 -I scripts/version.py upstream "$BASE")+dev$(date +%Y%m%d%H%M).$(git rev-parse --short HEAD 2>/dev/null || echo nogit)"
  echo "using dev version $VERSION"
fi
DEB_ARGS=(--no-build --no-strip --target "$TARGET" -p skyctl-server --output dist/)
[ -n "$VERSION" ] && DEB_ARGS+=(--deb-version "$VERSION")
cargo deb "${DEB_ARGS[@]}"
# the FILE name of a beta's package has "-" where its version has "~" (scripts/version.py asset): GitHub rewrites "~" in asset names and the
# apt host's redirect takes the release tag from the file name; dpkg and apt read the version from inside the package
for f in dist/skyctl_*~*.deb; do
  if [ -e "$f" ]; then mv -f "$f" "$(printf '%s' "$f" | tr '~' '-')"; fi
done

# the colour package: one file for every architecture, rebuilt only when the pinned picture changes (ADR 0089); the same bytes every time
if [ -d "$COLOUR_STAGE" ] && [ -n "$(ls -A "$COLOUR_STAGE" 2>/dev/null)" ]; then
  python3 -I scripts/build-colour-deb.py --src "$COLOUR_STAGE" --out dist/
fi

# the vendor driver packages (ADR 0090): one per vendor and architecture, rebuilt only when the manifest changes them, the same bytes every time
python3 -I scripts/build-driver-debs.py --arch "$ARCH" --src "$VENDOR_DIR" --out dist/ ${DRIVER_ARGS[@]+"${DRIVER_ARGS[@]}"}

(cd dist && for f in skyctl_*.deb; do if [ -e "$f" ]; then sha256sum "$f" 2>/dev/null || shasum -a 256 "$f"; fi; done > SHA256SUMS)
ls -la dist
