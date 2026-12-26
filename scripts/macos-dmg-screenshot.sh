#!/usr/bin/env bash
# Opens the macOS disk image in the Finder and takes a screenshot in light and in dark appearance. It changes the appearance and
# restarts the Finder, so it runs on a GitHub runner only. Usage: scripts/macos-dmg-screenshot.sh <SkyCtl .dmg> <folder>
set -u
[ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] || { echo "only on a GitHub runner" >&2; exit 2; }
DMG="$1"
mkdir -p "$2"
for mode in light dark; do
  dark=false
  [ $mode = dark ] && dark=true
  # without the permission for System Events the second screenshot is the same as the first
  osascript -e "with timeout of 30 seconds" -e "tell application \"System Events\" to tell appearance preferences to set dark mode to $dark" \
    -e "end timeout" || echo "::warning::the appearance was not set to $mode"
  killall Finder Dock 2>/dev/null
  sleep 8
  hdiutil attach "$DMG" -readonly >/dev/null || exit 1
  sleep 3
  # a permission prompt left by the app's check would cover the window
  killall UserNotificationCenter 2>/dev/null
  open /Volumes/SkyCtl
  sleep 8
  screencapture -x "$2/dmg-window-$mode.png"
  hdiutil detach /Volumes/SkyCtl -force >/dev/null
done
