#!/bin/bash
# Rebuild the site into dist/. Needs Node 18+ and `npm ci` once in tools/ (sharp, only for the images).
set -e
cd "$(dirname "$0")"
if [ "$1" = "--check-addresses" ]; then node tools/addresses.mjs; exit; fi
[ "$1" = "--images" ] && node src/images.mjs
node src/build.mjs
