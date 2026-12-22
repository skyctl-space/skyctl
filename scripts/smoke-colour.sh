#!/usr/bin/env bash
# The colour sky picture package, with and without it (ADR 0089): starts the server and checks what the sky routes say about it.
# Usage: scripts/smoke-colour.sh <server binary> ready|missing [colour folder]
#   ready    the package skyctl-sky-colour is installed: the setup says so, the manifest and a tile are served, byte for byte what is on the disk
#   missing  it is not: the setup says "missing", every colour route is a plain 404, and the rest of the app answers as always
set -u
BIN="${1:?server binary}"; WANT="${2:?ready or missing}"; DIR="${3:-/opt/skyctl/sky/colour}"
PORT=18082; BASE="http://127.0.0.1:$PORT"
D=$(mktemp -d); trap 'kill $PID 2>/dev/null; wait $PID 2>/dev/null; rm -rf "$D"' EXIT
"$BIN" --bind "127.0.0.1:$PORT" --data-dir "$D/data" --config-file "$D/config.json" >"$D/log" 2>&1 &
PID=$!
for _ in $(seq 1 60); do curl -sf "$BASE/api/status" >/dev/null && break; sleep 0.5; done
curl -sf "$BASE/api/status" >/dev/null || { echo "the server did not start"; cat "$D/log"; exit 1; }
fail() { echo "FAIL: $*"; exit 1; }
colour=$(curl -s "$BASE/api/sky/setup" | python3 -c 'import sys,json; print(json.dumps(json.load(sys.stdin)["colour"]))')
echo "setup colour: $colour"
code() { curl -s -o /dev/null -w '%{http_code}' "$BASE$1"; }
if [ "$WANT" = ready ]; then
  VER=$(python3 -c 'import sys,json; print(json.loads(sys.argv[1])["version"])' "$colour") || fail "the setup does not name a version: $colour"
  case "$colour" in *\"ready\"*) ;; *) fail "the setup does not say ready: $colour" ;; esac
  [ "$(code "/sky/colour/$VER/manifest.json")" = 200 ] || fail "manifest.json of $VER is not served"
  tile=$(cd "$DIR/$VER" && find Norder* -name 'Npix*.webp' | sort | head -1); [ -n "$tile" ] || fail "no tile in $DIR/$VER"
  [ "$(curl -s "$BASE/sky/colour/$VER/$tile" | sha256sum | cut -d' ' -f1)" = "$(sha256sum "$DIR/$VER/$tile" | cut -d' ' -f1)" ] || fail "the tile $tile is not served as it is on the disk"
  echo "colour ready: $VER, tile $tile served"
else
  case "$colour" in *\"missing\"*) ;; *) fail "the setup does not say missing: $colour" ;; esac
  PIN=$(python3 -c 'import json; print(json.load(open("vendor/sky-colour-manifest.json"))["version"])')
  [ "$(code "/sky/colour/$PIN/manifest.json")" = 404 ] || fail "a colour route answers although the package is not installed"
  [ "$(code "/sky/colour/$PIN/Norder3/Dir0/Npix1.webp")" = 404 ] || fail "a tile route answers although the package is not installed"
  [ "$(code "/api/status")" = 200 ] && [ "$(code "/api/sky/setup")" = 200 ] || fail "the app does not answer without the colour package"
  echo "colour missing: a calm state, the app answers"
fi
