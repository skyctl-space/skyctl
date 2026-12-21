#!/usr/bin/env bash
# Opt-in check of the Secure address's ACME client (ADR 0085, slice H2) against Pebble, Let's Encrypt's own test ACME server, in a container.
# NOT run on pull requests (the unit tests use an in-process fake). Needs docker (Colima is fine) and network access to pull the image once.
#
#   scripts/sim/secure-address-pebble.sh
#
# Pebble is started with PEBBLE_VA_ALWAYS_VALID=1 (it accepts any DNS-01 value, so no DNS is needed) and the test uses an in-process fake relay. What this
# shows: order, wildcard, finalise and chain against an independent RFC 8555 server. What it cannot show: the real relay, real DNS, Let's Encrypt's limits.
set -euo pipefail
cd "$(dirname "$0")/../.."
NAME="skyctl-secure-address-pebble-$$"
WORK="$(mktemp -d)"
cleanup() { docker rm -f "$NAME" >/dev/null 2>&1 || true; rm -rf "$WORK"; }
trap cleanup EXIT
PORT="${PEBBLE_PORT:-14000}"
docker run -d --name "$NAME" -p "127.0.0.1:${PORT}:14000" -e PEBBLE_VA_ALWAYS_VALID=1 -e PEBBLE_VA_NOSLEEP=1 ghcr.io/letsencrypt/pebble:latest >/dev/null
# Pebble's test root (the certificate its own HTTPS endpoint uses); pinned by the image, fetched from the project
curl -fsS https://raw.githubusercontent.com/letsencrypt/pebble/main/test/certs/pebble.minica.pem -o "$WORK/pebble.minica.pem"
for _ in $(seq 1 30); do
  if curl -fsS --cacert "$WORK/pebble.minica.pem" "https://localhost:${PORT}/dir" >/dev/null 2>&1; then break; fi
  sleep 1
done
export SKYCTL_PEBBLE_URL="https://localhost:${PORT}/dir"
export SKYCTL_SECURE_ACME_ROOT="$WORK/pebble.minica.pem"
cargo test -p skyctl-server pebble_issues_a_wildcard_certificate -- --ignored --nocapture
