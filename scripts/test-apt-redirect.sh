#!/usr/bin/env bash
# T1 of docs/project/skyctl-app-cutover.md: does apt follow a redirect to the signed repository?
# Runs in clean containers (Debian 12, Ubuntu 22.04, Ubuntu 24.04) with the project's own keyring, the one-line and the
# deb822 form of the source, then `apt-get update`, `apt-cache policy skyctl` and a download-only install (a .deb is fetched
# through the redirect). Nothing is installed on this machine; needs a running Docker (Colima is fine).
#
#   scripts/test-apt-redirect.sh <apt base URL> [platform]
#
# <apt base URL> is what goes in the source line, for example https://skyctl-space.github.io/skyctl (answers 301 today),
# https://apt-test.skyctl.app (the throwaway record of the checklist) or the real https://apt.skyctl.app.
# platform: linux/amd64 (default) or linux/arm64.
set -euo pipefail
URL="${1:?usage: $0 <apt base URL> [linux/amd64|linux/arm64]}"
PLATFORM="${2:-linux/amd64}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
KEYRING="$ROOT/packaging/skyctl-archive-keyring.gpg"
[ -f "$KEYRING" ] || { echo "missing $KEYRING" >&2; exit 2; }
docker info >/dev/null 2>&1 || { echo "docker is not running" >&2; exit 2; }
URL="${URL%/}"
case "$URL" in https://*) ;; *) echo "the base URL must be https" >&2; exit 2 ;; esac

inner='
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq >/dev/null
apt-get install -y -qq ca-certificates curl >/dev/null
ARCH=$(dpkg --print-architecture)
install -m 644 /keyring.gpg /usr/share/keyrings/skyctl-archive-keyring.gpg
for form in oneline deb822; do
  rm -f /etc/apt/sources.list.d/skyctl.list /etc/apt/sources.list.d/skyctl.sources
  if [ "$form" = oneline ]; then
    echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$ARCH] $APT_URL stable main" > /etc/apt/sources.list.d/skyctl.list
  else
    printf "Types: deb\nURIs: %s\nSuites: stable\nComponents: main\nArchitectures: %s\nSigned-By: /usr/share/keyrings/skyctl-archive-keyring.gpg\n" "$APT_URL" "$ARCH" > /etc/apt/sources.list.d/skyctl.sources
  fi
  rm -rf /var/lib/apt/lists/*
  echo "--- [$form] apt-get update"
  apt-get update 2>&1 | tee /tmp/update.log
  if grep -Eq "^(E:|W: .*(GPG|signature|not signed|NO_PUBKEY))" /tmp/update.log; then echo "FAIL [$form]: apt update reported a problem"; exit 1; fi
  grep -q "skyctl" /tmp/update.log || { echo "FAIL [$form]: the repository was not read"; exit 1; }
  CAND=$(apt-cache policy skyctl | awk "/Candidate:/ {print \$2}")
  echo "candidate [$form]: $CAND"
  [ -n "$CAND" ] && [ "$CAND" != "(none)" ] || { echo "FAIL [$form]: no candidate for skyctl"; exit 1; }
  apt-get install --download-only -y -qq skyctl >/tmp/dl.log 2>&1 || { cat /tmp/dl.log; echo "FAIL [$form]: the package could not be fetched"; exit 1; }
  ls /var/cache/apt/archives/skyctl_*.deb >/dev/null || { echo "FAIL [$form]: no .deb downloaded"; exit 1; }
  apt-get clean
done
echo "PASS $(. /etc/os-release; echo "$PRETTY_NAME") $ARCH"
'

fail=0
for image in debian:12 ubuntu:22.04 ubuntu:24.04; do
  echo "=== $image ($PLATFORM) against $URL"
  # docker cp, not a bind mount: a file outside the VM's shared folders would turn into an empty directory
  cid=$(docker create --platform "$PLATFORM" -e APT_URL="$URL" "$image" bash -c "$inner")
  docker cp "$KEYRING" "$cid:/keyring.gpg"
  if ! docker start -a "$cid"; then
    echo "FAIL $image"; fail=1
  fi
  docker rm -f "$cid" >/dev/null
done
[ "$fail" = 0 ] && echo "ALL PASSED" || { echo "SOME FAILED"; exit 1; }
