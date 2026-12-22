#!/usr/bin/env bash
# The redirect rules of the apt pool (packaging/apt-pool-redirects.json) map every package name the build scripts make to its release asset, and the docs hold the same text.
# Also replays the Filename values of a real or generated Packages file when one is given:  scripts/test-apt-pool-redirects.sh [Packages ...]
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -I scripts/apt-pool-redirects.py selftest
python3 -I scripts/apt-pool-redirects.py docs docs/project/apt-repository.md
if [ $# -gt 0 ]; then python3 -I scripts/apt-pool-redirects.py urls "$@" | head -50; fi
