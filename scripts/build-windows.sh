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
# Every maker's library is loaded at run time (Player One's through src/playerone_dll.rs, the maker's wrapper crate does not build for Windows). No ble (no BlueZ).
FEATURES=skyctl-server/asi,skyctl-server/eaf,skyctl-server/efw,skyctl-server/caa,skyctl-server/playerone-wheel,skyctl-server/svbony,skyctl-server/playerone,skyctl-server/toupcam,skyctl-server/qhy

case "${1:-build}" in
  check) cargo-zigbuild check --workspace --all-targets --target "$TARGET" --features "$FEATURES" ;;
  build)
    cargo zigbuild --release -p skyctl-server -p skyctl-stack --features "$FEATURES" --target "$TARGET"
    out="${CARGO_TARGET_DIR:-target}/$TARGET/release"
    echo "built $out/skyctl-server.exe and $out/skyctl-stack.exe" ;;
  *) echo "usage: scripts/build-windows.sh [build|check]" >&2; exit 2 ;;
esac
