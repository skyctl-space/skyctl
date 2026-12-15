#!/usr/bin/env bash
# Build the arm64 package, check that the Pi is not recording, install it there and show the state afterwards.
#   scripts/pi-deploy.sh astropi@astropi.local [--no-build] [--force]
# Needs the cross toolchain described in docs/project/development.md. Installing restarts the service: a running recording would end,
# so it refuses unless --force. Camera and mount reconnect by themselves; tracking, calibration and guiding start again by hand.
set -euo pipefail
cd "$(dirname "$0")/.."
HOST="${1:?usage: scripts/pi-deploy.sh user@host [--no-build] [--force]}"; shift || true
BUILD=1; FORCE=0
for a in "$@"; do case "$a" in --no-build) BUILD=0;; --force) FORCE=1;; *) echo "unknown option $a" >&2; exit 2;; esac; done
[ "$BUILD" = 1 ] && { (cd web && npm ci --no-audit --no-fund && npm run build); scripts/build-deb.sh --skip-web; }
DEB="$(ls -t dist/skyctl_*_arm64.deb | head -1)"; echo "package: $DEB"
# The box answers nobody without a credential when it has a password. It writes a read-only token for its own tools at each start (re-read before every
# call: a restart makes a new one); `sudo cat` over ssh reads it. The token goes to curl on the Pi through its standard input, not its command line.
pi_status() {
  ssh "$HOST" 'T=$(sudo -n cat /var/lib/skyctl/local-read-token 2>/dev/null || cat /var/lib/skyctl/local-read-token 2>/dev/null || true); { [ -n "$T" ] && printf "header = \"Authorization: Bearer %s\"\n" "$T"; } | { curl -sk -m 10 -K - https://localhost:8443/api/status || curl -s -m 10 -K - http://localhost:8080/api/status; }'
}
STATE="$(pi_status | python3 -c 'import sys,json; print(json.load(sys.stdin)["capture"]["state"])' 2>/dev/null || echo unknown)"
echo "capture state on the Pi: $STATE"
if [ "$STATE" = unknown ] && [ "$FORCE" != 1 ]; then echo "cannot read the capture state on the Pi (does the box answer, and may this user read /var/lib/skyctl/local-read-token with sudo?): fix that, or use --force (which also skips the recording guard)" >&2; exit 1; fi
if [ "$STATE" != "idle" ] && [ "$FORCE" != 1 ]; then echo "not idle: stop the recording first, or use --force" >&2; exit 1; fi
# rustflare-legacy:begin
# A box that still has the package of the old name needs the transitional package of that name in the same apt call (until 0.27; ADR 0059): it carries the
# old command names and stops the old units, and without it apt would offer to remove the old package instead
OLD_DEB="$(ls -t dist/rustflare_*_all.deb 2>/dev/null | head -1 || true)"
# rustflare-legacy:end
scp -q "$DEB" "$HOST:/tmp/sc.deb"
[ -n "$OLD_DEB" ] && scp -q "$OLD_DEB" "$HOST:/tmp/sc-transitional.deb"
ssh "$HOST" 'sudo apt-get install -y --allow-downgrades -o Dpkg::Options::=--force-confold /tmp/sc.deb $(ls /tmp/sc-transitional.deb 2>/dev/null) 2>&1 | tail -2; rm -f /tmp/sc.deb /tmp/sc-transitional.deb; sleep 8; systemctl is-active skyctl'
pi_status | python3 -c 'import sys,json; d=json.load(sys.stdin); print("camera:", d["camera"] and d["camera"]["name"], "| mount:", d["mount"] and d["mount"]["info"])' || echo "(the box did not answer after the install: see journalctl -u skyctl)"
