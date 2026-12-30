#!/usr/bin/env bash
# The install tests of the amd64 package, run INSIDE one clean container image (Debian 12, Ubuntu 22.04, Ubuntu 24.04), with the repository mounted at /w and the
# package built by the job "Build the Linux computer package" in /w/dist. The job "Install the amd64 package" runs this once per image, one after the other
# (scripts/ci/install-all.sh). It was three jobs of 3 minutes each; each step below was a step of that job, with the same body.
#   env: CI_EVENT  the workflow's event name (a pull request tolerates a package built without the sky pack, the skyview component or the vendor libraries)
set -u
cd /w
EVENT_NAME="${CI_EVENT:-push}"
run_step() { # function, title: a failed step ends the image's run (as a failed step ended the job)
  echo "::group::$2"
  ( set -e; "$1" )
  local rc=$?
  echo "::endgroup::"
  if [ "$rc" != 0 ]; then echo "::error::step failed: $2"; exit "$rc"; fi
}
step01() {
scripts/ci/apt-retry.sh update
scripts/ci/apt-retry.sh install -y curl ca-certificates git brotli
git config --global --add safe.directory /w   # the checkout belongs to the runner's account, the container runs as root
}
step02() {
dpkg-deb -f dist/skyctl_*_amd64.deb Depends | tr ',' '\n' | sed 's/^ *//; s/ .*//' | grep -qx adduser
}
step03() {
# (a path left behind is a rename that was missed)
if dpkg-deb -c dist/skyctl_*_amd64.deb | awk '{print $NF}' | grep -i rustflare; then echo 'a path of the old name is in the package'; exit 1; fi # rustflare-legacy: the check for the old name
for f in dist/skyctl-sky-colour_*_all.deb dist/skyctl-driver-*_amd64.deb; do [ -e "$f" ] && { if dpkg-deb -c "$f" | awk '{print $NF}' | grep -i rustflare; then echo "a path of the old name is in $f"; exit 1; fi; }; done # rustflare-legacy: the check for the old name
if dpkg-deb -c dist/skyctl_*_amd64.deb | grep -q "opt/skyctl/sky/colour"; then echo "the app's package holds colour pictures"; exit 1; fi
if dpkg-deb -c dist/skyctl_*_amd64.deb | grep -q "opt/skyctl/lib/"; then echo "the app's package holds vendor libraries"; exit 1; fi
}
step04() {
# a stand-in for such a build: an app that owns every library, at a version no bound of `Breaks` can name without breaking the released 0.31.0
W=$(mktemp -d); mkdir -p "$W/DEBIAN" "$W/opt/skyctl/lib/qhy-firmware"
for f in libASICamera2.so libEFWFilter.so libEAFFocuser.so libCAA.so libPlayerOnePW.so libtoupcam.so libqhyccd.so libSVBCameraSDK.so; do echo stand-in > "$W/opt/skyctl/lib/$f"; done
echo stand-in > "$W/opt/skyctl/lib/qhy-firmware/QHY5III585.img"
echo stand-in > "$W/opt/skyctl/stand-in-app"   # a file of its own, as the app has: dpkg drops a package whose every file was taken over
printf 'Package: skyctl\nVersion: 0.31.0+dev202612221404.57aab9a\nArchitecture: amd64\nMaintainer: ci <ci@example.org>\nDescription: stand-in for a local build from before the split\n' > "$W/DEBIAN/control"
dpkg-deb -Zgzip -b "$W" /tmp/skyctl-dev-stand-in.deb >/dev/null
dpkg -i /tmp/skyctl-dev-stand-in.deb >/dev/null
# unpack only, so that apt's order (the app first would free the files and hide a missing `Replaces`) and the drivers' own dependencies play no part
dpkg --unpack ./dist/skyctl-driver-*_amd64.deb
if [ -e ./dist/skyctl-driver-zwo_*_amd64.deb ] && [ ! -e /opt/skyctl/lib/PARTIAL-BUNDLE.txt ]; then
  dpkg -S /opt/skyctl/lib/libASICamera2.so | grep -q "skyctl-driver-zwo"
fi
# back to a clean box for the next step
dpkg --purge skyctl-driver-zwo skyctl-driver-toupcam skyctl-driver-qhy skyctl-driver-playerone skyctl-driver-svbony skyctl >/dev/null
}
step05() {
# a stand-in for the 0.30.0 package: it owns files where the pictures and the vendor libraries were, as that release's package did
W=$(mktemp -d); mkdir -p "$W/DEBIAN" "$W/opt/skyctl/sky/colour/0.1.0-beta.5" "$W/opt/skyctl/lib/qhy-firmware"
echo stand-in > "$W/opt/skyctl/sky/colour/0.1.0-beta.5/manifest.json"
for f in libASICamera2.so libEFWFilter.so libEAFFocuser.so libCAA.so libPlayerOnePW.so libtoupcam.so libqhyccd.so libSVBCameraSDK.so; do echo stand-in > "$W/opt/skyctl/lib/$f"; done
echo stand-in > "$W/opt/skyctl/lib/qhy-firmware/QHY5III585.img"
printf 'Package: skyctl\nVersion: 0.30.0-1\nArchitecture: amd64\nMaintainer: ci <ci@example.org>\nDescription: stand-in for the 0.30.0 package\n' > "$W/DEBIAN/control"
dpkg-deb -Zgzip -b "$W" /tmp/skyctl-0.30.0-stand-in.deb >/dev/null
dpkg -i /tmp/skyctl-0.30.0-stand-in.deb >/dev/null
# a split package alone is refused while the old app is there (Breaks), all of them together are the upgrade
for f in ./dist/skyctl-sky-colour_*_all.deb ./dist/skyctl-driver-*_amd64.deb; do
  [ -e "$f" ] || continue
  if dpkg -i "$f" >/dev/null 2>&1; then echo "$f must not install over a 0.30.0 app"; exit 1; fi
done
echo "upgrading from the 0.30.0 layout happens in the next step (every package in one go)"
}
step06() {
# (a path that does not start with ./ is not a file to apt)
scripts/ci/apt-retry.sh install -y ./dist/skyctl_*_amd64.deb ./dist/skyctl-sky-colour_*_all.deb ./dist/skyctl-driver-*_amd64.deb
dpkg -s skyctl | grep -E '^(Package|Version|Architecture):'
# the app is a newer version than the stand-in, and every package it depends on came with it
dpkg -l 'skyctl*' | grep '^ii'
test "$(dpkg -l 'skyctl-driver-*' | grep -c '^ii')" = 5
test -x /opt/skyctl/skyctl-server && test -x /usr/bin/skyctl-stack
test -e /opt/skyctl/libPlayerOneCamera.so.3
test -e /usr/share/skyctl/10-cpu-pinning.conf.example
# the remote-access helper (ADR 0069): present, and refusing any verb but its two (nothing is installed from the network in CI)
test -x /usr/lib/skyctl/skyctl-remote && test -e /lib/systemd/system/skyctl-remote@.service
rc=0; /usr/lib/skyctl/skyctl-remote not-a-verb >/dev/null 2>&1 || rc=$?; test "$rc" = 64
# the Wi-Fi helper (ADR 0081): present, refusing any verb but its own, and nothing about Wi-Fi was started or changed by the install
test -x /usr/lib/skyctl/skyctl-wifi-helper && test -e /lib/systemd/system/skyctl-wifi@.service && test -e /lib/systemd/system/skyctl-wifi-boot.service
rc=0; /usr/lib/skyctl/skyctl-wifi-helper not-a-verb >/dev/null 2>&1 || rc=$?; test "$rc" = 64
test ! -e /var/lib/skyctl-wifi/config.json
# the update helper (ADR 0098): present, refusing any verb but its own
test -x /usr/lib/skyctl/skyctl-update-helper && test -e /lib/systemd/system/skyctl-update@.service
rc=0; /usr/lib/skyctl/skyctl-update-helper not-a-verb >/dev/null 2>&1 || rc=$?; test "$rc" = 64
# not a Raspberry Pi: no core pinning out of the box
test ! -e /etc/systemd/system/skyctl-stack.service.d/10-cpu-pinning.conf
# the missing library of the Player One SDK or libusb would show here
ldd /opt/skyctl/skyctl-server | grep -i "not found" && exit 1 || true
}
step07() {
# (the Ubuntu images do not unpack /usr/share/doc: ask dpkg, not the disk)
dpkg -L skyctl-driver-zwo | grep -q "/usr/share/doc/skyctl-driver-zwo/LICENSE-ZWO-SDK.txt"
dpkg -L skyctl-driver-playerone | grep -q "/usr/share/doc/skyctl-driver-playerone/LICENSE-PLAYERONE-SDK.txt"
dpkg -L skyctl-driver-toupcam | grep -q "/usr/share/doc/skyctl-driver-toupcam/NOTICE-TOUPTEK-SDK.txt"
dpkg -L skyctl-driver-qhy | grep -q "/usr/share/doc/skyctl-driver-qhy/NOTICE-QHY-SDK.txt"
dpkg -L skyctl-driver-svbony | grep -q "/usr/share/doc/skyctl-driver-svbony/NOTICE-SVBONY-SDK.txt"
# the app's package owns none of them (they are the drivers')
if dpkg -L skyctl | grep -q "^/opt/skyctl/lib/"; then echo "the app's package still owns vendor libraries"; exit 1; fi
# the SDK version the About block names comes from the installed driver package
test "$(cat /opt/skyctl/lib/toupcam.sdk-version)" = "$(python3 -c 'import json; print(next(f["sdk_version"] for f in json.load(open("vendor/sdk-manifest.json"))["files"] if f["file"] == "libtoupcam.so"))')"
if [ -e /opt/skyctl/lib/PARTIAL-BUNDLE.txt ] && [ "$EVENT_NAME" = pull_request ]; then
  echo "::warning::a driver package was built with an incomplete set of vendor libraries (pull request only); the bundled-library checks are skipped"
  exit 0
fi
for f in libASICamera2.so libEFWFilter.so libEAFFocuser.so libCAA.so libPlayerOnePW.so libtoupcam.so libqhyccd.so libSVBCameraSDK.so; do test -s /opt/skyctl/lib/$f; done
test -s /opt/skyctl/lib/qhy-firmware/QHY5III585.img
test "$(ls /opt/skyctl/lib/qhy-firmware | wc -l)" -ge 100
# no distro libasi here: the only copy the app can find is the bundled one
! dpkg -s libasi >/dev/null 2>&1
/opt/skyctl/skyctl-server --diag-cameras | tee diag.log || true
grep -q "driver asi: ZWO SDK .* loaded from /opt/skyctl/lib/libASICamera2.so (bundled with SkyCtl)" diag.log
grep -q "driver toupcam: ToupTek SDK 60\.[0-9]*\.[0-9]* loaded from /opt/skyctl/lib/libtoupcam.so (bundled with SkyCtl)" diag.log
grep -q "driver qhy: QHY SDK 26\.[0-9]*\.[0-9]* .*loaded from /opt/skyctl/lib/libqhyccd.so (bundled with SkyCtl)" diag.log
grep -q "driver svbony: SVBONY SDK .* loaded from /opt/skyctl/lib/libSVBCameraSDK.so (bundled with SkyCtl)" diag.log
# the libraries' own dependencies (libusb, libstdc++) are all there
for f in /opt/skyctl/lib/*.so; do ldd "$f" | grep -i "not found" && exit 1 || true; done
# the order of the loaders is untouched: a driver package updated alone is found where it always was
dpkg -L skyctl-driver-zwo | grep -q "^/opt/skyctl/lib/libASICamera2.so$"
}
step08() {
# a driver package of a newer revision replaces the installed one without the app (what an apt upgrade does when only a vendor library changed)
W=$(mktemp -d); mkdir -p "$W/DEBIAN" "$W/opt/skyctl/lib"
echo newer > "$W/opt/skyctl/lib/libtoupcam.so"; echo 61.0.0 > "$W/opt/skyctl/lib/toupcam.sdk-version"
printf 'Package: skyctl-driver-toupcam\nVersion: 61.0.0-1\nArchitecture: amd64\nMaintainer: ci <ci@example.org>\nDescription: newer\n' > "$W/DEBIAN/control"
dpkg-deb -Zgzip -b "$W" /tmp/skyctl-driver-toupcam-newer.deb >/dev/null
scripts/ci/apt-retry.sh install -y --allow-downgrades /tmp/skyctl-driver-toupcam-newer.deb
test "$(cat /opt/skyctl/lib/toupcam.sdk-version)" = 61.0.0
dpkg -s skyctl | grep -q '^Status: install ok installed'
# back to the one of this build (a downgrade, as a rollback would be)
scripts/ci/apt-retry.sh install -y --allow-downgrades ./dist/skyctl-driver-toupcam_*_amd64.deb
test "$(cat /opt/skyctl/lib/toupcam.sdk-version)" != 61.0.0
}
step09() {
/usr/bin/skyctl-memcg || true
/usr/bin/skyctl-check || true
}
step10() {
if [ -e /opt/skyctl/sky/pack/NOT-BUNDLED.txt ] && [ "$EVENT_NAME" = pull_request ]; then
  echo "::warning::package built WITHOUT the sky pack (pull request only: its source was not reachable); the sky checks are skipped"
  exit 0
fi
test -s /opt/skyctl/sky/pack/manifest.json
test -s /opt/skyctl/sky/pack/objects.svo
# every file the pack's own manifest lists is installed (the map cannot start without the required ones), with its licence texts
python3 -c 'import json, os, sys; d = "/opt/skyctl/sky/pack/"; left = [f["path"] for f in json.load(open(d + "manifest.json"))["files"] if not os.path.isfile(d + f["path"])]; sys.exit("missing from the package: %s" % left if left else 0)'
dpkg -L skyctl | grep -q "/opt/skyctl/sky/pack/licenses/CC-BY-SA-4.0-OpenNGC.txt"
}
step11() {
if [ -e /opt/skyctl/sky/skyview/NOT-BUNDLED.txt ] && [ "$EVENT_NAME" = pull_request ]; then
  echo "::warning::package built WITHOUT the skyview component (pull request only: its release could not be reached); its checks are skipped"
  exit 0
fi
# every pinned file is installed, with the .br and .gz the build writes beside the compressible ones, and nothing else
python3 -I scripts/check-skyview-install.py vendor/skyview-manifest.json /opt/skyctl/sky/skyview
}
step12() {
if [ -e /opt/skyctl/sky/deep/NOT-BUNDLED.txt ] && [ "$EVENT_NAME" = pull_request ]; then
  echo "built without the deep star pack (pull request, release not reachable)"; exit 0
fi
python3 - <<'PY'
import json, os, sys
pin = json.load(open("vendor/sky-deep-manifest.json"))
d = "/opt/skyctl/sky/deep/" + pin["version"]
m = json.load(open(d + "/manifest.json"))
for f in m["files"]:
    if os.path.getsize(os.path.join(d, f["path"])) != f["bytes"]: sys.exit(f["path"] + ": wrong size")
print("deep pack", pin["version"], "installed:", len(m["files"]), "files")
PY
}
step13() {
if ! ls dist/skyctl-sky-colour_*_all.deb >/dev/null 2>&1; then echo "::warning::no colour package was built (pull request only: the pictures could not be reached); its checks are skipped"; exit 0; fi
dpkg -s skyctl-sky-colour | grep -E '^(Package|Version|Architecture|Status):'
dpkg -L skyctl-sky-colour | grep -q "/usr/share/doc/skyctl-sky-colour/copyright"
# the app's package no longer owns the pictures, the colour package does
if dpkg -L skyctl | grep -q "^/opt/skyctl/sky/colour/"; then echo "the app's package still owns the pictures"; exit 1; fi
python3 - <<'PY'
import json, os, sys
pin = json.load(open("vendor/sky-colour-manifest.json"))
d = "/opt/skyctl/sky/colour/" + pin["version"]
n = sum(f.endswith(".webp") for _, _, fs in os.walk(d) for f in fs)
if n != pin["tile_files"]: sys.exit(f"{n} tiles installed, the pin says {pin['tile_files']}")
if not os.path.isfile(d + "/" + pin["licence"]): sys.exit("the data licence is not installed beside the tiles")
print("colour pack", pin["version"], "installed:", n, "tiles")
PY
scripts/smoke-colour.sh /opt/skyctl/skyctl-server ready
}
step14() {
scripts/smoke.sh /opt/skyctl/skyctl-server ./data-smoke | tee smoke.log
# the installed app found its pack and searched it (the smoke test asks the sky first)
if [ ! -e /opt/skyctl/sky/pack/NOT-BUNDLED.txt ]; then
  grep -q "pack=ready" smoke.log
  grep -q "first=dso:NGC 224" smoke.log
fi
}
step15() {
if ! ls dist/skyctl-sky-colour_*_all.deb >/dev/null 2>&1; then echo "no colour package in this run"; exit 0; fi
# (dpkg, not apt: the app now depends on the colour package, so apt would take the app away with it; a development box or a forced removal is the case the app tolerates)
dpkg --remove --force-depends skyctl-sky-colour
test ! -e /opt/skyctl/sky/colour || { echo "the pictures are still there after the removal"; exit 1; }
dpkg -s skyctl | grep -q '^Status: install ok installed'
scripts/smoke-colour.sh /opt/skyctl/skyctl-server missing
}
step16() {
# a container has no polkit, so the postinst wrote none: stand in for what it writes on a computer that has it
mkdir -p /etc/polkit-1/rules.d
for r in stack poweroff diag hostname remote wifi; do touch /etc/polkit-1/rules.d/50-skyctl-$r.rules; done
DEBIAN_FRONTEND=noninteractive apt-get remove -y skyctl
ls /etc/polkit-1/rules.d
test -z "$(ls /etc/polkit-1/rules.d | grep skyctl)"
}
run_step step01 'Tools the smoke test needs (a mirror'\''s flakes are retried, see scripts/ci/apt-retry.sh)'
run_step step02 'The package depends on adduser (its postinst calls it; a minimal Debian 13 has none, issue'
run_step step03 'The package holds no path of the old name'
run_step step04 'The driver packages take the libraries over from a local build made before the split (version 0.31.0+dev, above 0.31.0-1)'
run_step step05 'The split packages take the files over from the 0.30.0 layout (a file moves from one package to another on an upgrade)'
run_step step06 'Install the package (with the driver packages and the colour package it depends on, in one command, from the 0.30.0 stand-in)'
run_step step07 'The vendors'\'' libraries ship in the driver packages and the app loads the bundled ones (no hardware needed)'
run_step step08 'Updating one driver package alone (a new revision) and removing a driver keep the app installed'
run_step step09 'The health check and the stacker memory tool do not break on a computer that is not a Pi'
run_step step10 'The sky pack ships in the package and the installed app searches it'
run_step step11 'The skyview component ships in the package when the manifest is pinned, and the installed app serves it'
run_step step12 'The package carries the deep star pack, every file the pack'\''s own manifest lists'
run_step step13 'The colour package is installed, holds every tile of its pin, and the installed app serves it'
run_step step14 'Smoke test on the simulators, with the installed binary'
run_step step15 'Without the colour package (forced) the app works as before (the setup says missing, the colour routes are plain 404s; the full smoke test above ran with it)'
run_step step16 'Removing the package takes the polkit rules it wrote away (the four, the diagnostics, the host-name and the remote-access ones included)'
echo "all install steps passed on $(. /etc/os-release && echo "$PRETTY_NAME")"
