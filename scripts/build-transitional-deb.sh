#!/usr/bin/env bash
# rustflare-legacy:file (this script builds the package of the OLD name, RustFlare, ADR 0059)
# Builds the transitional package `rustflare` (architecture all) into ./dist/: what a box that has the old package installed gets so that apt moves it to
# `skyctl`, and what keeps the old command names working for a release. No Rust is involved: it is a handful of links, a note and a preinst.
#
#   scripts/build-transitional-deb.sh [--version 0.25.0-1] [--needs 0.25.0] [--tree DIR]
#
#   --version  the package's version; it must sort above the last release of the old package (0.24.0-1), default 0.25.0-1
#   --needs    the version of `skyctl` it depends on (default: the workspace version in Cargo.toml)
#   --tree     only build the folder that dpkg-deb would pack (no dpkg-deb needed: used by the tests on a Mac)
#
# Contents: /usr/bin/rustflare-{stack,diag,user,hotspot,check,memcg} -> skyctl-*, /opt/rustflare/rustflare-server -> /opt/skyctl/skyctl-server, a note in
# /usr/share/doc/rustflare/README.Debian. Its preinst remembers whether the person had switched the old service off, then stops and disables the old
# units (apt's old prerm does nothing on an upgrade, and the new package has no unit of the old name, so without this two servers could fight for the port).
# Remove it after a person has run `sudo apt purge rustflare`; it is dropped from the repository in 0.27.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=0.25.0-1
NEEDS=""
TREE=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="$2"; shift ;;
    --needs) NEEDS="$2"; shift ;;
    --tree) TREE="$2"; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
[ -n "$NEEDS" ] || NEEDS=$(awk '/^\[workspace.package\]/{f=1;next} /^\[/{f=0} f && /^version = /{gsub(/"/,"",$3); print $3; exit}' Cargo.toml)

ROOT="${TREE:-$(mktemp -d)}"
[ -z "$TREE" ] && trap 'rm -rf "$ROOT"' EXIT
rm -rf "$ROOT"; mkdir -p "$ROOT/DEBIAN" "$ROOT/usr/bin" "$ROOT/opt/rustflare" "$ROOT/usr/share/doc/rustflare"

cat > "$ROOT/DEBIAN/control" <<EOF
Package: rustflare
Version: $VERSION
Architecture: all
Section: oldlibs
Priority: optional
Maintainer: SkyCtl contributors
Depends: skyctl (>= $NEEDS)
Description: transitional package: RustFlare is now called SkyCtl
 RustFlare was renamed SkyCtl. This package only pulls in the package
 skyctl and keeps the old command names (rustflare-diag, rustflare-user, ...)
 working as links to the new ones. It can be removed once nothing uses them:
 sudo apt purge rustflare
EOF

cat > "$ROOT/DEBIAN/preinst" <<'EOF'
#!/bin/sh
set -e
case "$1" in
install|upgrade)
    # Did the person switch the old service off? (When apt deconfigures the old package first, its prerm has switched all three units off, so "the main one
    # off and the crash recorder on" is the only sign of a choice that can be told from that.) The new package's postinst reads the mark.
    if command -v systemctl >/dev/null 2>&1 \
       && [ "$(systemctl is-enabled rustflare.service 2>/dev/null || true)" = disabled ] \
       && [ "$(systemctl is-enabled rustflare-diag-watch.service 2>/dev/null || true)" = enabled ]; then
        mkdir -p /run/skyctl-migration
        : > /run/skyctl-migration/was-disabled
    fi
    # The old units go: the server of the old name must not run next to the new one (the same port, the same cameras). The old package's prerm does nothing
    # on an upgrade, and this package ships no unit of that name.
    for u in rustflare-stack rustflare-diag-watch rustflare; do
        systemctl stop "$u.service" >/dev/null 2>&1 || true
        systemctl disable "$u.service" >/dev/null 2>&1 || true
    done
    ;;
esac
exit 0
EOF
chmod 755 "$ROOT/DEBIAN/preinst"

for c in stack diag user hotspot check memcg; do
  ln -s "skyctl-$c" "$ROOT/usr/bin/rustflare-$c"
done
ln -s /opt/skyctl/skyctl-server "$ROOT/opt/rustflare/rustflare-server"

cat > "$ROOT/usr/share/doc/rustflare/README.Debian" <<'EOF'
RustFlare is now called SkyCtl (package skyctl, commands skyctl-diag, skyctl-user,
skyctl-hotspot, ...). This package only keeps the old command names working for a
while, as links, and makes sure the new package is installed.

Nothing of yours was moved or lost: the settings, the guiding calibration and the
recordings are where they were (the settings folder is now /var/lib/skyctl, with a
link at the old path /var/lib/rustflare; a capture drive keeps its rustflare folder).

When you do not use the old names any more:  sudo apt purge rustflare
EOF
chmod 644 "$ROOT/usr/share/doc/rustflare/README.Debian"

if [ -n "$TREE" ]; then echo "tree: $TREE"; exit 0; fi
command -v dpkg-deb >/dev/null || { echo "dpkg-deb not found: run this on Debian or Ubuntu (or pass --tree)" >&2; exit 1; }
mkdir -p dist
dpkg-deb --root-owner-group --build "$ROOT" "dist/rustflare_${VERSION}_all.deb"
ls -la "dist/rustflare_${VERSION}_all.deb"
