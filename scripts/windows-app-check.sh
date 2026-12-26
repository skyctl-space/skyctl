#!/usr/bin/env bash
# The Windows app on a Windows runner (Git Bash): installs the built installer silently and checks what can be checked without a person:
# the makers' libraries are installed and load, a recording is made and stacked, a stop while recording writes it out, the sidecar serves
# the web UI, the server outlives the window app, a running server is never overwritten by an installer, and "quit"
# stops it cleanly (also with a password set). The tray menu, the dialogs and a real update cannot be clicked here.
# Usage: scripts/windows-app-check.sh <SkyCtl setup.exe>
set -u
export MSYS_NO_PATHCONV=1
SETUP="$1"
DIR="$(cygpath -u "$LOCALAPPDATA")/SkyCtl"
STATE="$(cygpath -u "$LOCALAPPDATA")/app.skyctl.desktop"
APP="$DIR/SkyCtl.exe"
B=http://127.0.0.1:8080
fail() { echo "FAIL: $1" >&2; echo "== server log"; cat "$STATE/server.log" 2>/dev/null; tasklist | grep -i skyctl; exit 1; }
up() { curl -sf -m 3 "$B/api/hello" >/dev/null 2>&1; }
count() { tasklist /FI "IMAGENAME eq $1" /NH 2>/dev/null | grep -ci "${1%.exe}"; }
wait_for() { # <seconds> <what> <command...>
  local n=$(($1 * 2)) what="$2"; shift 2
  for _ in $(seq 1 "$n"); do "$@" && return 0; sleep 0.5; done
  fail "timed out: $what"
}
down() { ! up; }
gone() { [ "$(count "$1")" = 0 ]; }

# it starts from nothing and sets a password: never on a computer somebody uses
[ "${CI:-}" = true ] || { echo "only on a CI runner (set CI=true if this computer is throwaway)" >&2; exit 2; }
rm -rf "$STATE" screen.png

echo "== install (silent, per user)"
"$SETUP" /S || fail "the installer failed"
wait_for 60 "installed files" test -f "$APP"
for f in SkyCtl.exe skyctl-server.exe skyctl-stack.exe web/index.html notices/LICENSE; do [ -f "$DIR/$f" ] || fail "not installed: $f"; done

for f in lib/ASICamera2.dll lib/EFW_filter.dll lib/EAF_focuser.dll lib/CAA_SRC.dll lib/PlayerOnePW.dll lib/PlayerOneCamera.dll lib/toupcam.dll lib/qhyccd.dll lib/SVBCameraSDK.dll \
  notices/LICENSE-ZWO-SDK.txt notices/PlayerOne-FilterWheel-SDK-LICENSE.txt notices/PlayerOne-Camera-SDK-LICENSE.txt notices/NOTICE-TOUPTEK-SDK.txt notices/NOTICE-QHY-SDK.txt; do
  [ -f "$DIR/$f" ] || fail "not installed: $f"
done

echo "== the sky map's base data and its licence texts are installed (the colour picture is not: a silent install downloads nothing)"
pin() { python -I -c 'import json,sys; m=json.load(open(sys.argv[1])); print(eval(sys.argv[2], {"m": m}))' "vendor/$1" "$2" | tr -d '\r'; }
PACK="$(pin sky-pack-manifest.json 'm["pack_version"]')"; DEEP="$(pin sky-deep-manifest.json 'm["version"]')"; VIEW="$(pin skyview-manifest.json 'm["version"]')"
for f in sky/pack/manifest.json sky/pack/licenses "sky/deep/$DEEP/manifest.json" "sky/deep/$DEEP/licenses/LICENSE-DATA-stars-ESA.txt" \
  "sky/skyview/$VIEW/sky-view.js" "sky/skyview/$VIEW/skyview_wasm_bg.wasm" "sky/skyview/$VIEW/LICENSE" "sky/skyview/$VIEW/THIRD_PARTY_LICENSES.md" "sky/skyview/$VIEW/DejaVu-LICENSE.txt"; do
  [ -e "$DIR/$f" ] || fail "not installed: $f"
done
[ ! -e "$STATE/sky/colour" ] || fail "a silent install downloaded the colour picture"

echo "== every maker's library loads (no device)"
"$DIR/skyctl-server.exe" --diag-libraries > libraries.txt 2>&1 || { cat libraries.txt; fail "--diag-libraries failed"; }
cat libraries.txt
# SVBONY's also needs the Visual C++ runtime for x64 (VCOMP140.DLL), which this runner has
for f in ASICamera2 EAF_focuser PlayerOnePW PlayerOneCamera toupcam qhyccd SVBCameraSDK; do
  grep -q "^library $f.dll: loaded" libraries.txt || fail "$f.dll did not load"
done
# EFW and CAA need the Visual C++ 2008 runtime, which this installer does not carry: whether this computer has it is only reported
for f in EFW_filter CAA_SRC; do grep -q "^library $f.dll: " libraries.txt || fail "no word on $f.dll"; done

post() { curl -sf -X "${3:-POST}" -H 'content-type: application/json' -H "Origin: $B" -d "${2:-{\}}" "$B/api$1" >/dev/null || fail "$1 failed"; }
value() { curl -s "$B/api/status" | python -c "import sys,json; s=json.load(sys.stdin); print($1)" 2>/dev/null | tr -d '\r'; }
is() { [ "$(value "bool($1)")" = True ]; }
RECORDINGS="$(cygpath -u "$USERPROFILE")/Pictures/SkyCtl"
rm -rf "$RECORDINGS"
count_files() { find "$RECORDINGS" -name "$1" 2>/dev/null | wc -l | tr -d ' '; }

echo "== the installed app records and stacks on the simulators"
"$APP" >/dev/null 2>&1 &
wait_for 90 "the server answers" up
curl -sf "$B/api/cameras" >/dev/null; curl -sf "$B/api/focusers" >/dev/null; curl -sf "$B/api/filter-wheels" >/dev/null; curl -sf "$B/api/rotators" >/dev/null
sleep 3
post /camera/open '{"driver":"simulator","id":"sim0"}'
wait_for 30 "frames" is '(s.get("camera") or {}).get("fps", 0) > 0'
wait_for 30 "the stacker" is 's["after_burst"]["stacker_connected"]'
post /capture/after-burst '{"mode":"video_stack","stack_keep_percent":50}' PUT
post /capture/bursts '{"name":"app","frames":24,"interval_s":3,"bursts":2,"format":"ser"}'
wait_for 90 "two stacks" bash -c "[ \$(find '$RECORDINGS' -name 'stack_*_app_*.fits' 2>/dev/null | wc -l) = 2 ]"
[ "$(count_files '*_app_*.ser')" = 2 ] || fail "expected two videos in $RECORDINGS"
wait_for 60 "idle" is 's["capture"]["state"] == "idle" and s["after_burst"]["stacking"] == 0'
echo "== the makers' libraries"
grep -E "library|SDK" "$STATE/server.log" || true
grep -q "ZWO SDK .* loaded from .*ASICamera2.dll (bundled" "$STATE/server.log" || fail "the ZWO camera library did not load from lib"
grep -q "ZWO EAF library loaded from .*(bundled" "$STATE/server.log" || fail "the ZWO focuser library did not load from lib"

echo "== stopping as the app does, while it records: the recording is written out whole"
post /capture/sequence '{"name":"cut","frames":100000,"format":"ser"}'
sleep 6
is 's["capture"]["state"] != "idle"' || fail "the long recording is not running"
STOP_PID="$(cat "$STATE/server.pid")" powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w scripts/windows-ctrl-c.ps1)" || fail "could not send Ctrl+C"
wait_for 170 "the server stops" down
wait_for 20 "the processes end" gone skyctl-server.exe
wait_for 20 "the stacker ends" gone skyctl-stack.exe
grep -q "shutdown: the engine stopped" "$STATE/server.log" || fail "the engine did not stop cleanly"
python - "$(cygpath -w "$RECORDINGS")" <<'PY' || fail "the interrupted recording is not whole"
import pathlib, struct, sys
ser = [p for p in pathlib.Path(sys.argv[1]).rglob("*_cut*.ser")]
assert len(ser) == 1, ser
b = ser[0].read_bytes()
width, height, depth, frames = struct.unpack_from("<4I", b, 26)
frame = width * height * (2 if depth > 8 else 1)
print(f"  {ser[0].name}: {frames} frames of {width}x{height}, {len(b)} bytes")
assert frames > 0 and len(b) == 178 + frames * (frame + 8), "the header and the file do not agree"
assert ser[0].with_name(ser[0].name + ".ready").exists(), "no .ready marker"
PY
taskkill /F /IM SkyCtl.exe >/dev/null 2>&1
wait_for 20 "the app ends" gone SkyCtl.exe
# from nothing again: this server would start the cut recording again by itself (and "quit" below would rightly be refused)
rm -rf "$STATE"

echo "== the app starts the server, which serves the web UI"
"$APP" >/dev/null 2>&1 &
wait_for 90 "the server answers" up
curl -sf "$B/" | grep -qi '<div id="root"' || fail "the web UI is not served"
curl -sf "$B/api/status" | grep -q '"capture"' || fail "no status"
[ "$(count skyctl-server.exe)" = 1 ] || fail "not exactly one server"
[ -f "$STATE/server.pid" ] && [ -f "$STATE/skyctl.json" -o -f "$STATE/local-read-token" ] || fail "the state is not in $STATE"
sleep 8
[ "$(count SkyCtl.exe)" -ge 1 ] || fail "the app did not stay"
powershell.exe -NoProfile -Command 'Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.SystemInformation]::VirtualScreen; $i=New-Object System.Drawing.Bitmap $b.Width,$b.Height; [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size); $i.Save("screen.png")' || echo "(no screenshot)"

echo "== the installed server has the sky's base data"
sky() { curl -s "$B/api/sky/setup" | python -c "import sys,json; s=json.load(sys.stdin); print($1)" 2>/dev/null | tr -d '\r'; }
pack_ready() { [ "$(sky 's["pack"]["state"]')" = ready ]; }
wait_for 60 "the sky data pack is read" pack_ready
[ "$(sky 's["deep"]["state"]')" = ready ] || fail "the deep star pack is missing"
# to a file: Windows' NUL counts as a terminal to curl, which then refuses binary output (and `/dev/null` is no path to it here)
for f in "skyview/$VIEW/sky-view.js" "skyview/$VIEW/skyview_wasm_bg.wasm" "skyview/$VIEW/DejaVuSansMono.ttf" "pack/$PACK/manifest.json" "deep/$DEEP/manifest.json"; do
  curl -sSf -o served.bin "$B/sky/$f" || fail "the sky map's file is not served: $f"
done
[ "$(sky 's["colour"]["state"]')" = missing ] || fail "the colour picture should not be there yet"

echo "== the colour sky picture: the installer's download, removal, and the button in Settings"
URL="https://github.com/skyctl-space/skyctl/releases/download/$(pin sky-colour-manifest.json 'm["windows_zip"]["tag"]+"/"+m["windows_zip"]["name"]')"
if curl -sfIL -m 30 "$URL" >/dev/null; then
  colour() { curl -s "$B/api/sky/colour" | python -c "import sys,json; s=json.load(sys.stdin); print($1)" 2>/dev/null | tr -d '\r'; }
  "$DIR/skyctl-server.exe" --sky-colour-installed && fail "it says the picture is installed"
  "$DIR/skyctl-server.exe" --fetch-sky-colour || fail "--fetch-sky-colour failed"
  "$DIR/skyctl-server.exe" --sky-colour-installed || fail "it does not say the picture is installed"
  [ "$(sky 's["colour"]["state"]')" = ready ] || fail "the server does not find the colour picture"
  curl -sf "$B/sky/colour/$(sky 's["colour"]["version"]')/manifest.json" >/dev/null || fail "the colour picture is not served"
  curl -sf -X DELETE -H "Origin: $B" "$B/api/sky/colour" >/dev/null || fail "could not remove the colour picture"
  [ "$(sky 's["colour"]["state"]')" = missing ] || fail "the colour picture was not removed"
  post /sky/colour/download
  wait_for 300 "the download from Settings" bash -c "curl -s $B/api/sky/colour | grep -Eq '\"latest\": ?true'"
  [ "$(sky 's["colour"]["state"]')" = ready ] || fail "the download from Settings did not install the picture: $(colour 's')"
elif [ -n "${SKYCTL_COLOUR_REQUIRED:-}" ]; then
  fail "the release has no $URL"
else
  echo "::notice::the pinned colour picture is not published yet: its download is not checked"
fi

echo "== a second start hands over and ends"
"$APP" >/dev/null 2>&1 & second=$!
wait_for 20 "the second instance ends" bash -c "! kill -0 $second 2>/dev/null"
[ "$(count skyctl-server.exe)" = 1 ] || fail "a second server"

echo "== an installer run by hand refuses while the server runs"
"$SETUP" /S; rc=$?
[ "$rc" != 0 ] || fail "the installer ran over a running server"
up || fail "the installer stopped the server"

echo "== the server outlives the window app, and the next start attaches to it"
pid="$(cat "$STATE/server.pid")"
taskkill /F /IM SkyCtl.exe >/dev/null || fail "could not kill the app"
sleep 3
up || fail "the server died with the app"
"$APP" --hidden >/dev/null 2>&1 &
sleep 6
up && [ "$(cat "$STATE/server.pid")" = "$pid" ] && [ "$(count skyctl-server.exe)" = 1 ] || fail "did not attach to the running server"

echo "== diagnostics: with the server running, after it was killed (crash record and camera test), and nothing private in them"
curl -sf -X PUT -H 'content-type: application/json' -H "Origin: $B" -d '{"latitude":9.93457,"longitude":-84.08123}' "$B/api/site" >/dev/null || fail "could not set a site"
sleep 2
# rm first: a zip of an earlier run must not pass the check
rm -f diag-up.zip diag-dead.zip
"$APP" --diagnostics "$(cygpath -w "$PWD")\diag-up.zip" || fail "--diagnostics failed"
# runneradmin is this runner's account: it may stand nowhere, neither in a path nor alone in a path's short form
python -I scripts/windows-diag-check.py diag-up.zip --has summary.txt ports.txt libraries.txt camera-test.txt settings.json api/status.json api/cameras.json logs/server.log logs/shell.log README.txt \
  --contains "libraries.txt=library ASICamera2.dll: loaded" "summary.txt=answers on port 8080" "camera-test.txt=the server is running" "logs/shell.log=started the server" \
  --absent 9.93457 84.08123 'Users\runneradmin' 'Users\\runneradmin' "$(cat "$STATE/local-read-token")" "$COMPUTERNAME" || fail "the diagnostics zip (server running)"
taskkill /F /IM skyctl-server.exe >/dev/null || fail "could not kill the server"
wait_for 20 "a crash record" bash -c "ls '$STATE'/crashes/crash-*.txt >/dev/null 2>&1"
"$APP" --diagnostics "$(cygpath -w "$PWD")\diag-dead.zip" || fail "--diagnostics failed with the server dead"
python -I scripts/windows-diag-check.py diag-dead.zip --has summary.txt libraries.txt camera-test.txt logs/server.log \
  --contains "summary.txt=does not answer" "camera-test.txt=diag-cameras done" "crashes/=ended unexpectedly" "logs/shell.log=crash recorded" \
  --absent 9.93457 84.08123 'Users\runneradmin' 'Users\\runneradmin' "$COMPUTERNAME" || fail "the diagnostics zip (server dead)"
"$APP" >/dev/null 2>&1 &
wait_for 90 "the server answers again" up

echo "== quit stops the server cleanly, with a password set (the status is read with the computer's own token)"
curl -sf -X PUT -H 'content-type: application/json' -H "Origin: $B" -d '{"new":"windows-runner-check"}' "$B/api/auth/password" >/dev/null || fail "could not set a password"
[ "$(curl -s -o /dev/null -w '%{http_code}' "$B/api/status")" = 401 ] || fail "the status is not protected"
"$APP" --quit
wait_for 60 "the server stops" down
wait_for 20 "the processes end" gone skyctl-server.exe
wait_for 20 "the app ends" gone SkyCtl.exe
grep -q "shutting down" "$STATE/server.log" || fail "the server was not asked to stop"
grep -q "shutdown: the engine stopped" "$STATE/server.log" || fail "the engine did not stop cleanly"

echo "== uninstall keeps the settings"
"$DIR/uninstall.exe" /S || fail "uninstall failed"
wait_for 60 "removed" test ! -f "$APP"
[ -d "$STATE" ] || fail "the settings were removed"
echo "== Windows app check passed"
