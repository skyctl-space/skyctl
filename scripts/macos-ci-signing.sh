#!/usr/bin/env bash
# Signing on a GitHub macOS runner: a temporary keychain with the Developer ID certificate, and the App Store Connect key as a file.
# The same file is in skyctl-space/skyctl and skyctl-space/skyctl-imager (keep them equal).
#
#   scripts/macos-ci-signing.sh setup     reads APPLE_CERTIFICATE (base64 .p12), APPLE_CERTIFICATE_PASSWORD, APPLE_SIGNING_IDENTITY (optional),
#                                         APPLE_TEAM_ID (optional), APPLE_API_KEY_ID, APPLE_API_ISSUER, APPLE_API_KEY_P8 (the .p8 text)
#   scripts/macos-ci-signing.sh cleanup   deletes the keychain and the key file (run it with `if: always()`)
#
# No secret set at all: nothing happens except a warning, `enabled=false` is the step's output, and the build is signed ad hoc as before.
# Some set and some not: it fails and names the missing ones (a half-set account must not ship an unsigned release by accident).
# All set: `enabled=true`, and SKYCTL_SIGN_IDENTITY, SKYCTL_KEYCHAIN, SKYCTL_NOTARY_KEY_PATH, SKYCTL_NOTARY_KEY_ID and SKYCTL_NOTARY_ISSUER
# go to the later steps through GITHUB_ENV. They are called SKYCTL_* on purpose: Tauri reads APPLE_CERTIFICATE and APPLE_API_* itself and
# would sign and notarize a second time, in its own way.
set -euo pipefail
die() { echo "macos-ci-signing: $*" >&2; exit 1; }
out="${GITHUB_OUTPUT:-/dev/null}"
env_file="${GITHUB_ENV:-/dev/null}"
tmp="${RUNNER_TEMP:-${TMPDIR:-/tmp}}"
kc="$tmp/skyctl-signing.keychain-db"
key_dir="$tmp/skyctl-notary-key"

case "${1:-}" in
  setup)
    missing=(); set_n=0
    for v in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_API_KEY_ID APPLE_API_ISSUER APPLE_API_KEY_P8; do
      if [ -n "${!v:-}" ]; then set_n=$((set_n + 1)); else missing+=("$v"); fi
    done
    if [ "$set_n" = 0 ]; then
      echo "::warning::Apple signing secrets are not set: signing was skipped, the app is signed ad hoc and not notarized (docs/releasing-macos-signing.md)"
      echo "enabled=false" >> "$out"; exit 0
    fi
    [ "${#missing[@]}" = 0 ] || die "some Apple signing secrets are set and some are not; missing: ${missing[*]}"
    if [ "${RUNNER_ENVIRONMENT:-github-hosted}" != github-hosted ]; then
      echo "::warning::not a GitHub-hosted runner: signing was skipped (it would change that Mac's keychains)"
      echo "enabled=false" >> "$out"; exit 0
    fi
    echo "::add-mask::$APPLE_API_KEY_ID"
    pw="$(openssl rand -base64 24)"
    echo "::add-mask::$pw"
    security create-keychain -p "$pw" "$kc"
    security set-keychain-settings -lut 21600 "$kc"
    security unlock-keychain -p "$pw" "$kc"
    p12="$tmp/skyctl-cert.p12"
    printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$p12"
    security import "$p12" -k "$kc" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign -T /usr/bin/security >/dev/null
    rm -f "$p12"
    security set-key-partition-list -S apple-tool:,apple: -s -k "$pw" "$kc" >/dev/null
    # codesign looks in the search list: ours first, the others kept (cleanup puts the list back)
    security list-keychains -d user | tr -d '"' > "$tmp/skyctl-keychains.list"
    # shellcheck disable=SC2046
    security list-keychains -d user -s "$kc" $(cat "$tmp/skyctl-keychains.list")
    id="${APPLE_SIGNING_IDENTITY:-}"
    if [ -z "$id" ]; then
      id="$(security find-identity -v -p codesigning "$kc" | sed -n 's/^ *[0-9]*) [0-9A-F]* "\(Developer ID Application: .*\)"$/\1/p' | head -1)"
      [ -n "$id" ] || die "no \"Developer ID Application\" identity in the certificate (is it the right kind of certificate?)"
    fi
    security find-identity -v -p codesigning "$kc" | grep -qF "$id" || die "the identity \"$id\" is not in the certificate you gave"
    if [ -n "${APPLE_TEAM_ID:-}" ]; then
      case "$id" in *"($APPLE_TEAM_ID)"*) ;; *) die "the identity \"$id\" is not of the team APPLE_TEAM_ID names" ;; esac
    fi
    mkdir -p "$key_dir"; chmod 700 "$key_dir"
    keyfile="$key_dir/AuthKey_${APPLE_API_KEY_ID}.p8"
    (umask 077; printf '%s\n' "$APPLE_API_KEY_P8" > "$keyfile")
    {
      echo "SKYCTL_SIGN_IDENTITY=$id"
      echo "SKYCTL_KEYCHAIN=$kc"
      echo "SKYCTL_NOTARY_KEY_PATH=$keyfile"
      echo "SKYCTL_NOTARY_KEY_ID=$APPLE_API_KEY_ID"
      echo "SKYCTL_NOTARY_ISSUER=$APPLE_API_ISSUER"
    } >> "$env_file"
    echo "enabled=true" >> "$out"
    echo "signing is on: identity \"$id\""
    ;;
  cleanup)
    if [ -f "$tmp/skyctl-keychains.list" ]; then
      # shellcheck disable=SC2046
      security list-keychains -d user -s $(cat "$tmp/skyctl-keychains.list") || true
    fi
    security delete-keychain "$kc" 2>/dev/null || true
    rm -rf "$key_dir" "$tmp/skyctl-cert.p12" "$tmp/skyctl-keychains.list"
    ;;
  *) die "usage: macos-ci-signing.sh setup|cleanup" ;;
esac
