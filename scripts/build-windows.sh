#!/usr/bin/env bash
# Cross-builds the Windows (experimental) server and stacker from macOS or Linux, or only checks that they still build. ADR 0094.
#
#   scripts/build-windows.sh           release skyctl-server.exe and skyctl-stack.exe (x86_64-pc-windows-gnu)
#   scripts/build-windows.sh check     type-check the whole workspace, tests included, for Windows (what CI runs on a pull request)
#
# Needs: rustup target add x86_64-pc-windows-gnu, zig (https://ziglang.org/download/), cargo install --locked cargo-zigbuild.
# The gnu target on purpose: it needs no Microsoft SDK (and accepts no licence); the vendors' libraries are loaded at run time.
set -euo pipefail
cd "$(dirname "$0")/.."
TARGET=x86_64-pc-windows-gnu
# svbony: SVBCameraSDK.dll is not shipped, the person puts it beside the program. No playerone (the maker's wrapper crate does not build for Windows), no ble (no BlueZ), no toupcam and qhy (off at first).
FEATURES=skyctl-server/asi,skyctl-server/eaf,skyctl-server/efw,skyctl-server/caa,skyctl-server/playerone-wheel,skyctl-server/svbony

case "${1:-build}" in
  check) cargo-zigbuild check --workspace --all-targets --target "$TARGET" --features "$FEATURES" ;;
  build)
    cargo zigbuild --release -p skyctl-server -p skyctl-stack --features "$FEATURES" --target "$TARGET"
    out="${CARGO_TARGET_DIR:-target}/$TARGET/release"
    echo "built $out/skyctl-server.exe and $out/skyctl-stack.exe" ;;
  *) echo "usage: scripts/build-windows.sh [build|check]" >&2; exit 2 ;;
esac
