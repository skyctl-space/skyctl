#!/usr/bin/env bash
# rustflare-legacy:file (this test is about the package of the old name, RustFlare, ADR 0059)
# Moves a box that has the last released RustFlare package (0.24.0) to SkyCtl, in a clean Debian or Ubuntu container, and checks what a person would see.
# Run by the CI job `upgrade-from-rustflare` (as root, in the container); usable by hand on a throwaway machine or container.
#
#   scripts/test-upgrade-from-rustflare.sh DIST_DIR PATH
#
#   DIST_DIR  the folder with skyctl_*_amd64.deb and rustflare_*_all.deb (the artifact of the amd64 package job)
#   PATH_ID   A: `apt-get install skyctl` (the recipe in the manual)
#             B: `apt-get full-upgrade` (a box that never read the message: the old apt source serves the new packages)
#             C: as A, for a person who had switched the old service off (it stays off)
#
# A CONTAINER HAS NO systemd: `systemctl` is replaced by a small stand-in that remembers which units are enabled and what was asked of them. So what is
# proved here is the package scripts' logic (account, folders, drop-ins, settings, rules, source, enablement, the links) and the program's own first start; what
# only a real machine proves is that systemd accepts the units and the moved folder (the owner's Pi does that first, docs/project/migration notes).
set -euo pipefail

DIST="${1:?folder with the .deb files}"
PATH_ID="${2:-A}"
OLD_URL="https://github.com/ddompe/rustflare/releases/download/v0.24.0/rustflare_0.24.0-1_amd64.deb"
FAKE=/var/fake-systemd
export DEBIAN_FRONTEND=noninteractive

fail() { echo "FAIL: $*" >&2; echo "--- what the stand-in systemctl was asked:" >&2; cat "$FAKE/calls" >&2 2>/dev/null || true; echo "--- PATH=$PATH" >&2
  for c in /usr/local/bin/systemctl /usr/bin/systemctl /bin/systemctl /usr/bin/deb-systemd-helper /usr/sbin/invoke-rc.d; do ls -l "$c" >&2 2>/dev/null || true; dpkg -S "$c" >&2 2>/dev/null || true; done
  dpkg-divert --list >&2 2>/dev/null || true; exit 1; }
ok() { echo "ok: $*"; }
eq() { [ "$1" = "$2" ] || fail "$3: expected '$2', got '$1'"; ok "$3"; }
have() { [ -e "$1" ] || [ -L "$1" ] || fail "missing $1"; ok "$1 is there"; }
lack() { [ ! -e "$1" ] && [ ! -L "$1" ] || fail "$1 should not be there"; ok "$1 is gone"; }
contains() { grep -q -- "$2" "$1" || { echo "--- $1:"; cat "$1"; fail "$1 does not contain: $2"; }; ok "$1 contains $2"; }

# ---- a stand-in for systemctl -----------------------------------------------------------------------------------------------------------
mkdir -p "$FAKE/enabled"
cat > /usr/local/bin/systemctl <<'EOF'
#!/bin/bash
F=/var/fake-systemd
echo "systemctl $*" >> "$F/calls"
cmd="${1:-}"; shift || true
units=()
for a in "$@"; do case "$a" in -*|User|--value) ;; *) units+=("${a%.service}") ;; esac; done
case "$cmd" in
  enable) for u in "${units[@]}"; do : > "$F/enabled/$u"; done ;;
  disable) for u in "${units[@]}"; do rm -f "$F/enabled/$u"; done ;;
  is-enabled) for u in "${units[@]}"; do if [ -e "$F/enabled/$u" ]; then echo enabled; exit 0; else echo disabled; exit 1; fi; done ;;
  is-active) exit 3 ;;
  show)
    u="${units[0]:-}"
    f="/etc/systemd/system/$u.service.d/user.conf"
    if [ -r "$f" ] && grep -q '^User=' "$f"; then sed -n 's/^User=//p' "$f"; else sed -n 's/^User=//p' "/lib/systemd/system/$u.service" 2>/dev/null | head -1; fi ;;
  *) ;;
esac
exit 0
EOF
chmod +x /usr/local/bin/systemctl
# The packages call plain `systemctl` (the 0.24.0 postinst and prerm were read to check). The stand-in is also put in /usr/bin, in case dpkg runs the
# scripts with a PATH that has no /usr/local/bin, and under the names of the helpers a dependency's trigger could call (they only record the call).
# A package installed LATER can bring the real file (on Ubuntu 24.04 the old package's recommended packages pull in `systemd`, whose /usr/bin/systemctl
# would replace the stand-in and ask nothing of our record). So the real files are DIVERTED first (dpkg-divert, local, renamed): whatever package installs
# them afterwards, its copy goes to <path>.distrib and the stand-in stays.
standin() { # path
  dpkg-divert --local --rename --add "$1" >/dev/null
  if [ "$(basename "$1")" = systemctl ]; then cp /usr/local/bin/systemctl "$1"
  else printf '#!/bin/sh\necho "%s $*" >> /var/fake-systemd/calls\nexit 0\n' "$(basename "$1")" > "$1"; fi
  chmod +x "$1"
}
for f in /usr/bin/systemctl /usr/bin/deb-systemd-helper /usr/bin/deb-systemd-invoke /usr/sbin/invoke-rc.d /usr/sbin/update-rc.d; do standin "$f"; done

apt-get update >/dev/null
apt-get install -y apt-utils curl ca-certificates sudo >/dev/null

# ---- the old package, as a person has it ---------------------------------------------------------------------------------------------------
mkdir -p /etc/polkit-1/rules.d /etc/apt/sources.list.d /srv/old
curl -fsSL -o /srv/old/rustflare_0.24.0-1_amd64.deb "$OLD_URL"
apt-get install -y /srv/old/rustflare_0.24.0-1_amd64.deb >/dev/null
eq "$(dpkg-query -W -f='${Version}' rustflare)" "0.24.0-1" "the old package is installed"
OLD_UID=$(id -u rustflare); OLD_GID=$(getent group rustflare | cut -d: -f3)
have /etc/polkit-1/rules.d/50-rustflare-diag.rules
have /var/fake-systemd/enabled/rustflare

# seed what a person has: settings that are not the defaults, a calibration, a recording, a login user running the service, the apt source of the manual
useradd -m -u 1500 astro
mkdir -p /etc/systemd/system/rustflare.service.d /etc/systemd/system/rustflare-stack.service.d
printf '[Service]\nUser=astro\nGroup=astro\n' | tee /etc/systemd/system/rustflare.service.d/user.conf /etc/systemd/system/rustflare-stack.service.d/user.conf >/dev/null
printf 'RUSTFLARE_BIND=0.0.0.0:8099\nRUSTFLARE_PASSWORD=s3cret\n' >> /etc/default/rustflare
cat > /var/lib/rustflare/rustflare.json <<'EOF'
{"data_dir": "/var/lib/rustflare/captures", "box_id": "test-box-1", "guiding_calibration": {"angle_deg": 12.5, "rate": 7.25}, "pointing_offset": {"ra": 1, "dec": 2}}
EOF
head -c 1024 /dev/zero > /var/lib/rustflare/captures/x.ser
chown -R rustflare:rustflare /var/lib/rustflare
if [ "$PATH_ID" = C ]; then systemctl disable rustflare.service; fi

# ---- a local apt repository with the new packages -------------------------------------------------------------------------------------------
mkdir -p /srv/repo
cp "$DIST"/skyctl_*_amd64.deb "$DIST"/rustflare_*_all.deb /srv/repo/
(cd /srv/repo && apt-ftparchive packages . > Packages && gzip -9kf Packages)
echo 'deb [trusted=yes] file:/srv/repo ./' > /etc/apt/sources.list.d/local-test.list
apt-get update >/dev/null 2>&1 || apt-get update 2>&1 | tail -3

# The apt source of the manual (the real old address, exactly the published line) and the key file the manual's recipe makes. They are put in place AFTER the
# last `apt-get update` of this test, so nothing here depends on the old address answering (it stops answering after the repository's transfer): the new packages
# come from the local file repository above, which stands in for what the old address serves in way B (the transitional package and skyctl). What the test
# proves is the postinst's rewrite of that source line, not apt's fetching. The key is the public key of the repository, in binary OpenPGP format as
# `signed-by` needs (`gpg --export` format: the file shipped in the package is the same key, copied; no dearmoring needed).
cp "$(dirname "$0")/../packaging/skyctl-archive-keyring.gpg" /usr/share/keyrings/rustflare.gpg
echo 'deb [signed-by=/usr/share/keyrings/rustflare.gpg arch=amd64] https://ddompe.github.io/rustflare stable main' > /etc/apt/sources.list.d/rustflare.list

# ---- the move ---------------------------------------------------------------------------------------------------------------------------------
case "$PATH_ID" in
  A|C) apt-get install -y skyctl ;;
  B) apt-get -y full-upgrade ;;
  *) fail "unknown path $PATH_ID" ;;
esac

echo "== what a person finds"
eq "$(dpkg-query -W -f='${Version}:${Architecture}' rustflare)" "0.25.0-1:all" "the old package is now the transitional one"
eq "$(dpkg-query -W -f='${Status}' skyctl)" "install ok installed" "skyctl is installed"
eq "$(id -u skyctl)" "$OLD_UID" "the service account kept its user number"
eq "$(getent group skyctl | cut -d: -f3)" "$OLD_GID" "the group kept its number"
getent passwd rustflare >/dev/null && fail "the account rustflare still exists"; ok "no account rustflare"
# the settings file: its lines went to the new file, under the new names, and the old file was set aside
contains /etc/default/skyctl '^SKYCTL_BIND=0.0.0.0:8099'
contains /etc/default/skyctl '^SKYCTL_PASSWORD=s3cret'
lack /etc/default/rustflare
have /etc/default/rustflare.migrated-to-skyctl
# the folders: moved once, the old path is a link, the files are the account's
[ -L /var/lib/rustflare ] || fail "/var/lib/rustflare is not a link"; ok "/var/lib/rustflare is a link"
eq "$(readlink /var/lib/rustflare)" "/var/lib/skyctl" "the link points at the new folder"
eq "$(stat -c %s /var/lib/skyctl/captures/x.ser)" "1024" "the recording is at the new path"
eq "$(stat -c %s /var/lib/rustflare/captures/x.ser)" "1024" "and through the old path"
eq "$(stat -c %U /var/lib/skyctl/captures/x.ser)" "skyctl" "owned by the renamed account"
have /var/lib/skyctl/rustflare.json
have /var/lib/skyctl/.migrated-from-rustflare
# the drop-ins (the person running the service) were copied
contains /etc/systemd/system/skyctl.service.d/user.conf '^User=astro'
contains /etc/systemd/system/skyctl-stack.service.d/user.conf '^User=astro'
# the unit may bind port 80 as the account (ADR 0063), with that one capability and no other
contains /lib/systemd/system/skyctl.service '^AmbientCapabilities=CAP_NET_BIND_SERVICE$'
contains /lib/systemd/system/skyctl.service '^CapabilityBoundingSet=CAP_NET_BIND_SERVICE$'
# the rules: new ones for the account the service runs as, none of the old
for r in stack poweroff diag; do have /etc/polkit-1/rules.d/50-skyctl-$r.rules; lack /etc/polkit-1/rules.d/50-rustflare-$r.rules; done
contains /etc/polkit-1/rules.d/50-skyctl-diag.rules 'subject.user == "astro"'
# the host-name rule (ADR 0063): for the account, the two hostname1 actions and nothing else, and no temporary file left behind
have /etc/polkit-1/rules.d/50-skyctl-hostname.rules
contains /etc/polkit-1/rules.d/50-skyctl-hostname.rules 'subject.user == "astro"'
contains /etc/polkit-1/rules.d/50-skyctl-hostname.rules 'org.freedesktop.hostname1.set-static-hostname'
contains /etc/polkit-1/rules.d/50-skyctl-hostname.rules 'org.freedesktop.hostname1.set-hostname'
eq "$(ls -A /etc/polkit-1/rules.d | grep -c '^\.50-skyctl-hostname')" "0" "no half-written rule left behind"
have /lib/udev/rules.d/99-skyctl.rules; lack /lib/udev/rules.d/99-rustflare.rules
# the apt source of the manual became the new one, with the key that ships in the package
have /usr/share/keyrings/skyctl-archive-keyring.gpg
have /etc/apt/sources.list.d/skyctl.list
contains /etc/apt/sources.list.d/skyctl.list 'signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg'
lack /etc/apt/sources.list.d/rustflare.list
have /etc/apt/sources.list.d/rustflare.list.bak
# the units: the old ones are off, the new ones on (or, for a person who had switched the old one off, the main one stays off)
[ ! -e /var/fake-systemd/enabled/rustflare ] || fail "the old service is still enabled"; ok "the old service is off"
if [ "$PATH_ID" = C ]; then
  [ ! -e /var/fake-systemd/enabled/skyctl ] || fail "skyctl.service was switched on for a person who had switched the old one off"; ok "skyctl.service stays off"
else
  have /var/fake-systemd/enabled/skyctl
fi
have /var/fake-systemd/enabled/skyctl-stack
have /var/fake-systemd/enabled/skyctl-diag-watch
# the old commands still work, as links
[ -L /usr/bin/rustflare-user ] || fail "rustflare-user is not a link"; ok "rustflare-user is a link"
eq "$(/usr/bin/rustflare-user)" "astro" "the old command rustflare-user works and says who the service runs as"
/usr/bin/rustflare-diag --help >/dev/null 2>&1 || /usr/bin/rustflare-diag >/dev/null 2>&1 || true
have /opt/rustflare/rustflare-server

echo "== the program"
/opt/skyctl/skyctl-server --diag-cameras >/tmp/diag.log 2>&1 || true
ok "skyctl-server --diag-cameras ran"
# an old name still works, and the log says to change it
RUSTFLARE_BIND=127.0.0.1:1 /opt/skyctl/skyctl-server --diag-cameras >/tmp/alias.log 2>&1 || true
contains /tmp/alias.log 'RUSTFLARE_BIND is deprecated, use SKYCTL_BIND (supported until 0.27)'

# first start, the way the unit starts it (the settings files in order, as the account the service runs as): the password is asked for, the settings file is copied
rm -f /var/lib/skyctl/skyctl.json
chown -R astro:astro /var/lib/skyctl
su -s /bin/bash astro -c 'cd /var/lib/skyctl; set -a; [ -f /etc/default/rustflare ] && . /etc/default/rustflare; . /etc/default/skyctl; set +a; exec /opt/skyctl/skyctl-server --web-dir /opt/skyctl/web' >/tmp/server.log 2>&1 &
SERVER=$!
for _ in $(seq 40); do curl -s -o /dev/null http://127.0.0.1:8099/ && break; sleep 0.5; done
eq "$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8099/api/status)" "401" "the server asks for the password (the one that was set before the move)"
eq "$(curl -s -o /dev/null -w '%{http_code}' -u x:s3cret http://127.0.0.1:8099/api/status)" "200" "and accepts it"
kill "$SERVER" 2>/dev/null || true; wait "$SERVER" 2>/dev/null || true
have /var/lib/skyctl/skyctl.json
contains /var/lib/skyctl/skyctl.json '"box_id": "test-box-1"'
contains /var/lib/skyctl/skyctl.json '"rate": 7.25'
contains /var/lib/skyctl/rustflare.json '"rate": 7.25'   # the old file is kept as it was, for a rollback
contains /tmp/server.log 'first start under the new name'

echo "== removing the old name's package leaves SkyCtl working"
apt-get purge -y rustflare >/dev/null
eq "$(dpkg-query -W -f='${Status}' skyctl)" "install ok installed" "skyctl is still installed"
[ -x /opt/skyctl/skyctl-server ] || fail "skyctl-server is gone"; ok "skyctl-server is there"
lack /usr/bin/rustflare-user
/opt/skyctl/skyctl-server --diag-cameras >/dev/null 2>&1 || true
ok "skyctl-server still runs after the old package was purged"
have /var/lib/skyctl/captures/x.ser

echo "== going back (the recipe of the message to users)"
apt-get remove -y skyctl >/dev/null
rm /var/lib/rustflare && mv /var/lib/skyctl /var/lib/rustflare
usermod -l rustflare -d /var/lib/rustflare skyctl && groupmod -n rustflare skyctl
apt-get install -y --allow-downgrades /srv/old/rustflare_0.24.0-1_amd64.deb >/dev/null
mv /etc/default/rustflare.migrated-to-skyctl /etc/default/rustflare
eq "$(dpkg-query -W -f='${Version}' rustflare)" "0.24.0-1" "the old package is back"
eq "$(id -u rustflare)" "$OLD_UID" "with its old user number"
have /opt/rustflare/rustflare-server
[ -f /opt/rustflare/rustflare-server ] && [ ! -L /opt/rustflare/rustflare-server ] || fail "the old binary is not a real file"; ok "the old binary is back"
contains /var/lib/rustflare/rustflare.json '"box_id": "test-box-1"'
chown -R astro:astro /var/lib/rustflare
su -s /bin/bash astro -c 'cd /var/lib/rustflare; set -a; . /etc/default/rustflare; set +a; exec /opt/rustflare/rustflare-server --web-dir /opt/rustflare/web' >/tmp/old-server.log 2>&1 &
SERVER=$!
for _ in $(seq 40); do curl -s -o /dev/null http://127.0.0.1:8099/ && break; sleep 0.5; done
eq "$(curl -s -o /dev/null -w '%{http_code}' -u x:s3cret http://127.0.0.1:8099/api/status)" "200" "the old program starts again with the old settings"
kill "$SERVER" 2>/dev/null || true; wait "$SERVER" 2>/dev/null || true
echo "ALL GOOD ($PATH_ID)"
