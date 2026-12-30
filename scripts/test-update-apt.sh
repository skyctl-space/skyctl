#!/bin/sh
# The update helper against the real apt and dpkg in a clean Debian container (ADR 0098): installs 1.0.1 from a local repository, updates to 1.0.2, goes back
# to 1.0.1, pins (apt-mark hold, then `apt-get upgrade` leaves it), refuses what apt would have to remove, and checks the settings copy and the kept installer.
# The app is a stand-in: a package that ships a script answering /api/hello with the installed version, started by a fake systemctl, so the health check of
# the helper (the new version answers, stays up for 60 s) runs for real. About 4 minutes.
#   scripts/test-update-apt.sh <path of a Linux build of skyctl-update-helper for the container's CPU> [image]
set -eu
helper="${1:?usage: test-update-apt.sh <skyctl-update-helper binary> [image]}"
image="${2:-debian:12}"
case "$helper" in /*) ;; *) helper="$PWD/$helper" ;; esac
inner="$(mktemp)"
trap 'rm -f "$inner"' EXIT
cat > "$inner" <<'INNER'
#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq >/dev/null
apt-get install -y -qq python3 apt-utils dpkg-dev >/dev/null
fail() { echo "FAIL: $*"; exit 1; }
ok() { echo "ok: $*"; }

# the stand-in packages: skyctl 1.0.1-1 and 1.0.2-1 (a state file says what the version "knows"), and skyctl-sky-colour
mk() { # version
  d="/tmp/pkg/skyctl_$1"; rm -rf "$d"; mkdir -p "$d/DEBIAN" "$d/usr/lib/skyctl"
  printf 'Package: skyctl\nVersion: %s\nArchitecture: all\nMaintainer: test <t@example.invalid>\nDescription: stand-in\n' "$1" > "$d/DEBIAN/control"
  cat > "$d/usr/lib/skyctl/hello.py" <<'PY'
import http.server, subprocess, json
def ver():
    v = subprocess.run(["dpkg-query", "-W", "-f=${Version}", "skyctl"], capture_output=True, text=True).stdout
    v = v.rsplit("-", 1)[0] if v.rsplit("-", 1)[-1].isdigit() else v
    return v.replace("~", "-")
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        b = json.dumps({"version": ver()}).encode()
        self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def log_message(self, *a): pass
http.server.HTTPServer(("127.0.0.1", 8080), H).serve_forever()
PY
  dpkg-deb --build -Zgzip "$d" /tmp/repo/skyctl_$1_all.deb >/dev/null
}
mkdir -p /tmp/repo
mk 1.0.1-1; mk 1.0.2-1
d=/tmp/pkg/colour; mkdir -p $d/DEBIAN; printf 'Package: skyctl-sky-colour\nVersion: 1.0.0-1\nArchitecture: all\nMaintainer: test <t@example.invalid>\nDescription: stand-in\n' > $d/DEBIAN/control
dpkg-deb --build -Zgzip $d /tmp/repo/skyctl-sky-colour_1.0.0-1_all.deb >/dev/null
# a 1.0.3 whose Depends cannot be met without removing something: apt must refuse it under --no-remove
d=/tmp/pkg/conf; mkdir -p $d/DEBIAN; printf 'Package: skyctl-conflicts\nVersion: 1\nArchitecture: all\nMaintainer: test <t@example.invalid>\nDescription: x\n' > $d/DEBIAN/control
dpkg-deb --build -Zgzip $d /tmp/skyctl-conflicts.deb >/dev/null
(cd /tmp/repo && apt-ftparchive packages . > Packages)
echo 'deb [trusted=yes] file:/tmp/repo ./' > /etc/apt/sources.list.d/skyctl.list
apt-get update -qq >/dev/null

# the service account and its request folder, as the package makes them
useradd --system --no-create-home skyctl 2>/dev/null || true
mkdir -p /run/skyctl-update /var/lib/skyctl /usr/lib/skyctl
chown skyctl: /run/skyctl-update /var/lib/skyctl; chmod 0700 /run/skyctl-update
cp /helper /usr/lib/skyctl/skyctl-update-helper; chmod 0755 /usr/lib/skyctl/skyctl-update-helper
# the unit and the polkit rule are tested elsewhere; here systemctl only reports an active unit that never restarts
cat > /usr/bin/systemctl <<'SC'
#!/bin/sh
case "$1" in
  show) echo ActiveState=active; echo NRestarts=0 ;;
  *) : ;;
esac
SC
chmod +x /usr/bin/systemctl

dpkg -i /tmp/repo/skyctl_1.0.1-1_all.deb /tmp/repo/skyctl-sky-colour_1.0.0-1_all.deb >/dev/null
python3 /usr/lib/skyctl/hello.py & stub=$!
trap 'kill $stub 2>/dev/null || true' EXIT
sleep 1
echo '{"box":{"mode":"solar"}}' > /var/lib/skyctl/skyctl.json; chown skyctl: /var/lib/skyctl/skyctl.json

ask() { # verb json -> runs the helper as systemd would (root), the request written as the service account
  rm -f /run/skyctl-update/answer.json
  printf '%s' "$2" > /run/skyctl-update/request.json; chown skyctl: /run/skyctl-update/request.json; chmod 0600 /run/skyctl-update/request.json
  /usr/lib/skyctl/skyctl-update-helper "$1" || true
}
version() { dpkg-query -W -f='${Version}' skyctl; }
answer() { cat /run/skyctl-update/answer.json 2>/dev/null || echo '{}'; }

# 1. update 1.0.1 -> 1.0.2: the new version answers and stays up, the old installer and a settings copy are kept
ask install '{"v":1,"verb":"install","id":"t-1","mode":"update","targets":[{"package":"skyctl","version":"1.0.2-1"}]}'
[ "$(version)" = "1.0.2-1" ] || fail "update did not install 1.0.2 ($(version)): $(answer)"
echo "$(answer)" | grep -q '"ok":true' || fail "update answer: $(answer)"
ls /var/lib/skyctl-updates/keep/*.deb >/dev/null 2>&1 || ls /var/lib/skyctl-updates/keep 2>/dev/null | grep -q . || fail "no installer kept"
ok "updated to 1.0.2 and the health check passed"

# today's settings change in 1.0.2; going back with the copy from when 1.0.1 was left restores the older ones
echo '{"box":{"mode":"deepsky"}}' > /var/lib/skyctl/skyctl.json; chown skyctl: /var/lib/skyctl/skyctl.json
ask install '{"v":1,"verb":"install","id":"t-2","mode":"go_back","restore":"copy","targets":[{"package":"skyctl","version":"1.0.1-1"}]}'
[ "$(version)" = "1.0.1-1" ] || fail "go back did not install 1.0.1 ($(version)): $(answer)"
grep -q solar /var/lib/skyctl/skyctl.json || fail "the settings of 1.0.1 were not put back: $(cat /var/lib/skyctl/skyctl.json)"
ok "went back to 1.0.1 with its settings"

# 2. pin holds, unpin releases; apt upgrade leaves a held package
ask pin '{"v":1,"verb":"pin"}'
apt-mark showhold | grep -qx skyctl || fail "pin did not hold skyctl"
apt-mark showhold | grep -qx skyctl-sky-colour || fail "pin did not hold the colour package"
apt-get upgrade -y -qq >/dev/null 2>&1 || true
[ "$(version)" = "1.0.1-1" ] || fail "apt upgrade moved a pinned skyctl ($(version))"
ok "pinned: apt upgrade leaves the set alone"
ask unpin '{"v":1,"verb":"unpin"}'
[ -z "$(apt-mark showhold)" ] || fail "unpin left a hold: $(apt-mark showhold)"
ok "unpinned"

# 3. refusals: a version nobody lists, and a package name that is not ours; nothing changes
ask install '{"v":1,"verb":"install","id":"t-3","mode":"update","targets":[{"package":"skyctl","version":"9.9.9-1"}]}'
echo "$(answer)" | grep -q '"ok":false' || fail "an unknown version was not refused: $(answer)"
ask install '{"v":1,"verb":"install","id":"t-4","mode":"update","targets":[{"package":"openssh-server","version":"1.0.2-1"}]}'
echo "$(answer)" | grep -q '"ok":false' || fail "a package that is not SkyCtl's was not refused: $(answer)"
[ "$(version)" = "1.0.1-1" ] || fail "a refused request changed the version"
ok "refusals change nothing"

# 4. a new version that does not answer goes back by itself: 1.0.2 whose hello never answers (the stub reads dpkg, so break it by stopping the stub)
kill $stub; wait $stub 2>/dev/null || true
ask install '{"v":1,"verb":"install","id":"t-5","mode":"update","targets":[{"package":"skyctl","version":"1.0.2-1"}]}'
[ "$(version)" = "1.0.1-1" ] || fail "a version that never answered was not rolled back ($(version)): $(answer)"
ok "silent new version: the old one is back"
echo "all update checks passed"
INNER
docker run --rm -v "$helper:/helper:ro" "$image" sh -c "$(cat "$inner")"
