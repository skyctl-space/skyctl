#!/usr/bin/env bash
# The Windows app on a Windows runner (Git Bash): installs the built installer silently and checks what can be checked without a person:
# the sidecar serves the web UI, the server outlives the window app, a running server is never overwritten by an installer, and "quit"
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

echo "== quit stops the server cleanly, with a password set (the status is read with the box's own token)"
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
