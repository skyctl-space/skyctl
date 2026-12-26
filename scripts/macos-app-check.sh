#!/usr/bin/env bash
# The macOS app on a macOS runner: installs it from the .dmg and checks what can be checked without a person: its signature, the makers'
# libraries load from the bundle, the app starts its server, a recording is made and stacked, the sky data is served, the server outlives the
# window app, and "quit" stops it cleanly. The menu bar menu, the dialogs, Gatekeeper on a downloaded file and a real update cannot be
# clicked here. Usage: scripts/macos-app-check.sh <SkyCtl .dmg>
set -u
DMG="$1"
B=http://127.0.0.1:8080
STATE="$HOME/Library/Application Support/app.skyctl.desktop"
RECORDINGS="$HOME/Pictures/SkyCtl"
APP="$HOME/Applications/SkyCtl.app"
BIN="$APP/Contents/MacOS"
# the faulting thread of the crash reports macOS wrote for our programs (they take a few seconds to appear)
crashes() {
  sleep 8
  python3 -I - "$HOME/Library/Logs/DiagnosticReports" <<'PY'
import glob, json, sys
for path in sorted(glob.glob(sys.argv[1] + "/skyctl*.ips"))[-3:]:
    text = open(path).read()
    r = json.loads(text[text.index("\n") + 1:])
    print("== crash:", path.rsplit("/", 1)[-1], r.get("exception"), r.get("termination"), r.get("asi"))
    images = r.get("usedImages", [])
    t = r["threads"][r.get("faultingThread", 0)]
    print("thread:", t.get("name"))
    for f in t["frames"][:30]:
        print("  ", images[f["imageIndex"]].get("name"), f.get("symbol"), f.get("imageOffset"))
PY
}
# the same request against a server under the debugger, so that a crash shows its stack even where macOS writes no report
backtrace() {
  pkill -9 -x SkyCtl; pkill -9 -x skyctl-server; sleep 2
  local d; d="$(mktemp -d)"
  lldb --batch -o run -o 'thread backtrace all' -o quit -k 'thread backtrace all' -k quit -- "$BIN/skyctl-server" --bind 127.0.0.1:18099 --data-dir "$d/data" --config-file "$d/c.json" --remote-bind off >"$d/lldb.log" 2>&1 &
  local pid=$!
  for _ in $(seq 1 120); do curl -sf -m 2 http://127.0.0.1:18099/api/hello >/dev/null && break; sleep 1; done
  curl -s -m 60 "http://127.0.0.1:18099/api/$1" | head -c 600; echo
  sleep 5; pkill -INT -x skyctl-server; sleep 5; kill $pid 2>/dev/null
  echo "== under lldb"; grep -vE '^\[.*(loaded from)' "$d/lldb.log" | tail -150
}
fail() { echo "FAIL: $1" >&2; crashes; [ -z "${2:-}" ] || backtrace "$2"; echo "== server log"; cat "$STATE/server.log" 2>/dev/null; echo "== shell log"; cat "$STATE/shell.log" 2>/dev/null; pgrep -fl skyctl; exit 1; }
up() { curl -sf -m 3 "$B/api/hello" >/dev/null 2>&1; }
down() { ! up; }
wait_for() { # <seconds> <what> <command...>
  local n=$(($1 * 2)) what="$2"; shift 2
  for _ in $(seq 1 "$n"); do "$@" && return 0; sleep 0.5; done
  fail "timed out: $what"
}

# it installs, starts and stops the app of the account it runs in, and deletes its settings and recordings: never on a computer somebody uses.
# A self-hosted runner (MAC_RUNNER) is somebody's Mac: there the disk image is checked and nothing is installed, started or deleted.
[ "${CI:-}" = true ] || { echo "only on a CI runner" >&2; exit 2; }
if [ "${RUNNER_ENVIRONMENT:-}" != github-hosted ]; then
  M="$(mktemp -d)"
  hdiutil attach "$DMG" -nobrowse -readonly -mountpoint "$M" >/dev/null || { echo "FAIL: the disk image does not attach" >&2; exit 1; }
  codesign --verify --deep --strict "$M/SkyCtl.app"; rc=$?
  hdiutil detach "$M" >/dev/null
  [ $rc = 0 ] || { echo "FAIL: the app's signature does not verify" >&2; exit 1; }
  echo "::warning::not a GitHub runner: the app was built and its signature checked, but not installed or started"
  exit 0
fi
rm -rf "$STATE" "$RECORDINGS" "$APP"

echo "== install from the disk image"
MOUNT="$(mktemp -d)"
hdiutil attach "$DMG" -nobrowse -readonly -mountpoint "$MOUNT" >/dev/null || fail "the disk image does not attach"
mkdir -p "$HOME/Applications" && cp -R "$MOUNT/SkyCtl.app" "$APP" || fail "no SkyCtl.app in the disk image"
hdiutil detach "$MOUNT" >/dev/null
codesign --verify --deep --strict "$APP" || fail "the app's signature does not verify"
for f in MacOS/SkyCtl MacOS/skyctl-server MacOS/skyctl-stack Resources/lib/libusb-1.0.0.dylib Resources/web/index.html Resources/notices/LICENSE Resources/sky/pack/manifest.json; do
  [ -f "$APP/Contents/$f" ] || fail "not in the app: $f"
done
[ "$(/usr/libexec/PlistBuddy -c 'Print :NSBluetoothAlwaysUsageDescription' "$APP/Contents/Info.plist")" != "" ] || fail "no Bluetooth usage text"

echo "== every maker's library loads from the bundle (no device)"
"$BIN/skyctl-server" --diag-libraries > libraries.txt 2>&1 || { cat libraries.txt; fail "--diag-libraries failed"; }
cat libraries.txt
# ZWO's EAF library needs macOS 27: below that it says so instead of loading
for f in libASICamera2 libPlayerOneCamera libtoupcam libqhyccd libSVBCameraSDK libEFWFilter libPlayerOnePW libCAA; do
  grep -q "^library $f.dylib: loaded" libraries.txt || fail "$f did not load"
done
grep -q "^library libEAFFocuser.dylib: " libraries.txt || fail "no word on the EAF library"

post() { curl -sf -X "${3:-POST}" -H 'content-type: application/json' -H "Origin: $B" -d "${2:-{\}}" "$B/api$1" >/dev/null || fail "$1 failed"; }
is() { [ "$(curl -s "$B/api/status" | python3 -c "import sys,json; s=json.load(sys.stdin); print(bool($1))" 2>/dev/null)" = True ]; }

echo "== the installed app records and stacks on the simulators"
open -a "$APP" || fail "the app does not open"
wait_for 90 "the server answers" up
curl -s "$B/api/status" | grep -q '"platform":"macos"' || fail "the server does not say it is on macOS"
sleep 3
# every list the page asks for, with the makers' libraries looking for devices (there is none here): none may take the server down
for l in cameras focusers filter-wheels rotators mount/ports; do
  curl -sf -m 60 "$B/api/$l" >/dev/null || fail "listing $l failed" "$l"
  up || fail "the server ended while listing $l" "$l"
done
post /camera/open '{"driver":"simulator","id":"sim0"}'
wait_for 30 "frames" is '(s.get("camera") or {}).get("fps", 0) > 0'
wait_for 30 "the stacker" is 's["after_burst"]["stacker_connected"]'
post /capture/after-burst '{"mode":"video_stack","stack_keep_percent":50}' PUT
post /capture/bursts '{"name":"app","frames":24,"interval_s":3,"bursts":2,"format":"ser"}'
stacks() { [ "$(find "$RECORDINGS" -name 'stack_*_app_*.fits' 2>/dev/null | wc -l | tr -d ' ')" = 2 ]; }
wait_for 120 "two stacks" stacks
wait_for 60 "idle" is 's["capture"]["state"] == "idle" and s["after_burst"]["stacking"] == 0'
curl -sf "$B/api/sky/setup" | grep -q '"state":"ready"' || fail "the sky data is not found"

echo "== quit stops the server cleanly, and the stacker with it"
"$BIN/SkyCtl" --quit >/dev/null 2>&1 &
wait_for 90 "the server stops" down
gone() { ! pgrep -x "$1" >/dev/null; }
wait_for 30 "the app ends" gone SkyCtl
wait_for 30 "the stacker ends" gone skyctl-stack
grep -q "shutdown: the engine stopped" "$STATE/server.log" || fail "the server did not stop cleanly"

echo "== the server outlives the window app, and the stacker ends with the server"
open -a "$APP"
wait_for 90 "the server answers again" up
pkill -9 -x SkyCtl
sleep 2
up || fail "the server ended with the app"
pkill -9 -x skyctl-server
wait_for 30 "the stacker ends when its server dies" gone skyctl-stack
echo "== all checks passed"
