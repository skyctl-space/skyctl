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
# The app depends on the vendor driver packages (ADR 0090) and the colour package (ADR 0089): they are separate files in dist/, made by the same build script, and are
# installed in the SAME apt command as the app. Only the ones the Pi does not have at that version are copied (the colour package is 83 MB).
EXTRA=()          # "name version file" of every package the app depends on
while IFS="$(printf '\t')" read -r slug name ver tag min; do
  EXTRA+=("$name $ver dist/${name}_${ver}_arm64.deb")
done < <(python3 -I scripts/build-driver-debs.py --print packages)
COLOUR_ASSET="$(python3 -I scripts/build-colour-deb.py --print asset)"
COLOUR_VER="$(python3 -I scripts/build-colour-deb.py --print version)"
EXTRA+=("skyctl-sky-colour $COLOUR_VER dist/$COLOUR_ASSET")
# The box answers nobody without a credential when it has a password. It writes a read-only token for its own tools at each start (re-read before every
# call: a restart makes a new one); `sudo cat` over ssh reads it. The token goes to curl on the Pi through its standard input, not its command line.
pi_status() {
  ssh "$HOST" 'T=$(sudo -n cat /var/lib/skyctl/local-read-token 2>/dev/null || cat /var/lib/skyctl/local-read-token 2>/dev/null || true); { [ -n "$T" ] && printf "header = \"Authorization: Bearer %s\"\n" "$T"; } | { curl -sk -m 10 -K - https://localhost:8443/api/status || curl -s -m 10 -K - http://localhost:8080/api/status; }'
}
STATE="$(pi_status | python3 -c 'import sys,json; print(json.load(sys.stdin)["capture"]["state"])' 2>/dev/null || echo unknown)"
echo "capture state on the Pi: $STATE"
if [ "$STATE" = unknown ] && [ "$FORCE" != 1 ]; then echo "cannot read the capture state on the Pi (does the box answer, and may this user read /var/lib/skyctl/local-read-token with sudo?): fix that, or use --force (which also skips the recording guard)" >&2; exit 1; fi
if [ "$STATE" != "idle" ] && [ "$FORCE" != 1 ]; then echo "not idle: stop the recording first, or use --force" >&2; exit 1; fi
INSTALLED="$(ssh "$HOST" "dpkg-query -W -f '\${Package} \${Version}\n' 'skyctl-driver-*' skyctl-sky-colour 2>/dev/null" || true)"
scp -q "$DEB" "$HOST:/tmp/sc-app.deb"
REMOTE="/tmp/sc-app.deb"; i=0
for e in "${EXTRA[@]}"; do
  set -- $e; name="$1"; ver="$2"; f="$3"
  if printf '%s\n' "$INSTALLED" | grep -qx "$name $ver"; then echo "on the Pi already: $name $ver"; continue; fi
  [ -f "$f" ] || { echo "missing $f: the build did not make it (scripts/build-deb.sh)" >&2; exit 1; }
  i=$((i+1)); scp -q "$f" "$HOST:/tmp/sc-extra-$i.deb"; REMOTE="$REMOTE /tmp/sc-extra-$i.deb"; echo "copied: $name $ver"
done
ssh "$HOST" "sudo apt-get install -y --allow-downgrades -o Dpkg::Options::=--force-confold $REMOTE 2>&1 | tail -3; rm -f /tmp/sc-app.deb /tmp/sc-extra-*.deb; sleep 8; systemctl is-active skyctl"
pi_status | python3 -c 'import sys,json; d=json.load(sys.stdin); print("camera:", d["camera"] and d["camera"]["name"], "| mount:", d["mount"] and d["mount"]["info"])' || echo "(the box did not answer after the install: see journalctl -u skyctl)"
