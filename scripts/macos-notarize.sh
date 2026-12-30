#!/usr/bin/env bash
# Sends a signed .app, .dmg, .zip or single binary to Apple's notary service, waits, and staples the ticket where that is possible.
# The same file is in skyctl-space/skyctl and skyctl-space/skyctl-imager (keep them equal).
#
#   scripts/macos-notarize.sh <path>
#
# Needs SKYCTL_NOTARY_KEY_PATH (an App Store Connect API key, the .p8 file), SKYCTL_NOTARY_KEY_ID and SKYCTL_NOTARY_ISSUER
# (scripts/macos-ci-signing.sh sets them from the secrets). An .app is zipped with ditto for the upload and stapled; a .dmg is uploaded and
# stapled; a bare binary or a .zip is uploaded and CANNOT be stapled (Gatekeeper then asks Apple's servers, so a download works online).
# When Apple says anything but Accepted, its log is printed (that is where "no secure timestamp" or "not signed with hardened runtime" is told,
# file by file) and the script fails.
set -euo pipefail
die() { echo "macos-notarize: $*" >&2; exit 1; }
target="${1:?usage: macos-notarize.sh <app|dmg|zip|binary>}"
: "${SKYCTL_NOTARY_KEY_PATH:?}" "${SKYCTL_NOTARY_KEY_ID:?}" "${SKYCTL_NOTARY_ISSUER:?}"
auth=(--key "$SKYCTL_NOTARY_KEY_PATH" --key-id "$SKYCTL_NOTARY_KEY_ID" --issuer "$SKYCTL_NOTARY_ISSUER")
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

upload="$target"; staple=""
case "$target" in
  *.app|*.app/) target="${target%/}"; upload="$work/$(basename "$target").zip"; ditto -c -k --keepParent "$target" "$upload"; staple=1 ;;
  *.dmg|*.pkg) staple=1 ;;
  *.zip) ;;
  *) [ -f "$target" ] || die "no such file: $target"; upload="$work/$(basename "$target").zip"; ditto -c -k "$target" "$upload" ;;
esac

echo "notarize: uploading $(basename "$upload") and waiting for Apple (usually 2 to 15 minutes)"
out="$work/submit.json"
set +e
xcrun notarytool submit "$upload" "${auth[@]}" --wait --timeout 90m --output-format json > "$out"
rc=$?
set -e
cat "$out" || true
id="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("id",""))' "$out" 2>/dev/null || true)"
status="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("status",""))' "$out" 2>/dev/null || true)"
if [ "$rc" != 0 ] || [ "$status" != Accepted ]; then
  echo "notarize: Apple's answer is \"${status:-none}\" (exit $rc). Its log:" >&2
  [ -z "$id" ] || xcrun notarytool log "$id" "${auth[@]}" >&2 || true
  die "not notarized: $target"
fi
echo "notarize: accepted ($id)"
if [ -n "$staple" ]; then
  # the ticket can take a moment to reach the server stapler asks
  for n in 1 2 3 4 5; do
    xcrun stapler staple "$target" && break
    [ "$n" != 5 ] || die "stapling failed: $target"
    sleep 20
  done
  xcrun stapler validate "$target"
else
  echo "notarize: $(basename "$target") cannot be stapled (not an app, a disk image or a package)"
fi
