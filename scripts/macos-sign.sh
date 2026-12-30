#!/usr/bin/env bash
# Signs every Mach-O file inside a macOS .app, inside out, then the app itself; or checks that it was done.
# The same file is in skyctl-space/skyctl and skyctl-space/skyctl-imager (keep them equal).
#
#   scripts/macos-sign.sh sign   <App.app> <identity | -> [--entitlements FILE] [--entitlements-for NAME=FILE]...
#   scripts/macos-sign.sh verify <App.app> [--signed]
#   scripts/macos-sign.sh sign-file <binary> <identity | ->      one bare command line program (it can be notarized, not stapled)
#
# <identity> is a Developer ID Application identity (a name, or the SHA-1 of the certificate) in the keychain that SKYCTL_KEYCHAIN names
# (default: the keychains on the search list). `-` is an ad hoc signature: no hardened runtime, no timestamp, which is what the app has
# always had when there is no Apple account (code on Apple silicon must be signed to load at all).
#
# A real identity signs with the hardened runtime (`--options runtime`) and a secure timestamp (`--timestamp`), both of which Apple's
# notary service insists on for EVERY Mach-O in the bundle: the sidecars, the makers' libraries, the helpers, not only the main program.
# So: find every Mach-O by its magic number (not by its name or its folder), sign them deepest first, then the app, which seals the
# resources and signs its own executable. Nothing here uses --deep (it signs without options and in an order nobody chose).
#
# --entitlements FILE goes on the app (its executable) and on every Mach-O that has no --entitlements-for of its own. The files we ship are
# empty on purpose (docs/releasing-macos-signing.md says why): never com.apple.security.get-task-allow, which `verify` refuses.
#
# `verify` checks each Mach-O alone and then the bundle with `codesign --verify --deep --strict`. With --signed it also demands the
# hardened runtime, a timestamp, a Team ID and no get-task-allow in every one of them (what notarization will check).
set -euo pipefail

die() { echo "macos-sign: $*" >&2; exit 1; }

# every Mach-O under a folder, deepest first (NUL separated). The magic numbers: thin 32/64 bit in both byte orders and a fat file.
macho_files() {
  python3 -I - "$1" <<'PY'
import os, struct, sys
THIN = {b"\xfe\xed\xfa\xce", b"\xfe\xed\xfa\xcf", b"\xce\xfa\xed\xfe", b"\xcf\xfa\xed\xfe"}
FAT = {b"\xca\xfe\xba\xbe"}  # also a Java class file: told apart by the number of architectures (a class file's version is 45 or more)
found = []
for root, dirs, files in os.walk(sys.argv[1]):
    for n in files:
        p = os.path.join(root, n)
        if os.path.islink(p) or not os.path.isfile(p):
            continue
        try:
            with open(p, "rb") as f:
                head = f.read(8)
        except OSError:
            continue
        if len(head) < 8:
            continue
        if head[:4] in THIN or (head[:4] in FAT and struct.unpack(">I", head[4:8])[0] < 20):
            found.append(p)
found.sort(key=lambda p: (-p.count("/"), p))
sys.stdout.write("\0".join(found) + ("\0" if found else ""))
PY
}

main_executable() { # <app>
  local n
  n="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$1/Contents/Info.plist")" || die "no CFBundleExecutable in $1/Contents/Info.plist"
  printf '%s' "$1/Contents/MacOS/$n"
}

retrying() { # a timestamp server that does not answer is the one thing worth a second try
  local n
  for n in 1 2 3 4; do
    "$@" && return 0
    [ "$n" = 4 ] || { echo "macos-sign: attempt $n failed, trying again in $((n * 10)) s" >&2; sleep $((n * 10)); }
  done
  return 1
}

sign_one() { # <path> <identity> <entitlements or empty>
  local path="$1" id="$2" ent="$3" args
  args=(--force --sign "$id")
  if [ "$id" != "-" ]; then args+=(--options runtime --timestamp); fi
  if [ -n "${SKYCTL_KEYCHAIN:-}" ] && [ "$id" != "-" ]; then args+=(--keychain "$SKYCTL_KEYCHAIN"); fi
  if [ -n "$ent" ]; then args+=(--entitlements "$ent"); fi
  if [ "$id" = "-" ]; then
    codesign "${args[@]}" "$path"
  else
    retrying codesign "${args[@]}" "$path"
  fi
}

cmd_sign() {
  local app="$1" id="$2"; shift 2
  local default_ent="" ent_names=() ent_files=()
  while [ $# -gt 0 ]; do
    case "$1" in
      --entitlements) default_ent="${2:?}"; shift 2 ;;
      --entitlements-for) ent_names+=("${2%%=*}"); ent_files+=("${2#*=}"); shift 2 ;;
      *) die "unknown option $1" ;;
    esac
  done
  [ -d "$app/Contents" ] || die "not an app: $app"
  [ -z "$default_ent" ] || [ -f "$default_ent" ] || die "no such entitlements file: $default_ent"
  local main n i ent f
  main="$(main_executable "$app")"
  [ -f "$main" ] || die "the app's executable is not there: $main"
  n=0
  while IFS= read -r -d '' f; do
    [ "$f" != "$main" ] || continue # the app's own executable is signed with the bundle
    ent="$default_ent"
    for i in "${!ent_names[@]}"; do [ "$(basename "$f")" != "${ent_names[$i]}" ] || ent="${ent_files[$i]}"; done
    echo "sign: ${f#"$app"/}"
    sign_one "$f" "$id" "$ent"
    n=$((n + 1))
  done < <(macho_files "$app")
  echo "sign: the app ($n files inside)"
  sign_one "$app" "$id" "$default_ent"
}

cmd_verify() {
  local app="$1"; shift
  local signed=""
  [ "${1:-}" != --signed ] || signed=1
  [ -d "$app/Contents" ] || die "not an app: $app"
  local f info bad=0 n=0 main
  main="$(main_executable "$app")"
  while IFS= read -r -d '' f; do
    n=$((n + 1))
    if ! codesign --verify --strict "$f" 2>/dev/null; then echo "verify: no valid signature: ${f#"$app"/}" >&2; bad=1; continue; fi
    info="$(codesign -dvv --entitlements - "$f" 2>&1 || true)"
    if grep -q 'get-task-allow' <<<"$info"; then echo "verify: get-task-allow in ${f#"$app"/}" >&2; bad=1; fi
    if [ -n "$signed" ]; then
      grep -q 'Signature=adhoc' <<<"$info" && { echo "verify: ad hoc signature: ${f#"$app"/}" >&2; bad=1; }
      grep -Eq 'flags=0x[0-9a-f]+\([^)]*runtime' <<<"$info" || { echo "verify: no hardened runtime: ${f#"$app"/}" >&2; bad=1; }
      grep -q '^Timestamp=' <<<"$info" || { echo "verify: no secure timestamp: ${f#"$app"/}" >&2; bad=1; }
      grep -Eq '^TeamIdentifier=[A-Z0-9]+' <<<"$info" || { echo "verify: no Team ID: ${f#"$app"/}" >&2; bad=1; }
    fi
  done < <(macho_files "$app")
  [ "$n" -gt 0 ] || die "no Mach-O file found in $app"
  codesign --verify --deep --strict --verbose=2 "$app" || bad=1
  [ -f "$main" ] || { echo "verify: the app's executable is not there" >&2; bad=1; }
  [ "$bad" = 0 ] || die "the signature of $app is not what it should be (see above)"
  echo "verify: $n Mach-O files and the bundle are signed${signed:+ with the hardened runtime and a timestamp}"
}

cmd_sign_file() {
  [ -f "$1" ] || die "no such file: $1"
  sign_one "$1" "$2" ""
  codesign --verify --strict "$1"
  if [ "$2" != - ]; then
    local info; info="$(codesign -dvv "$1" 2>&1)"
    grep -Eq 'flags=0x[0-9a-f]+\([^)]*runtime' <<<"$info" || die "no hardened runtime on $1"
    grep -q '^Timestamp=' <<<"$info" || die "no secure timestamp on $1"
  fi
}

[ $# -ge 2 ] || die "usage: macos-sign.sh sign <App.app> <identity|-> [options] | verify <App.app> [--signed]"
mode="$1"; shift
case "$mode" in
  sign) [ $# -ge 2 ] || die "sign needs an app and an identity"; cmd_sign "$@" ;;
  verify) cmd_verify "$@" ;;
  sign-file) [ $# -eq 2 ] || die "sign-file needs a file and an identity"; cmd_sign_file "$@" ;;
  *) die "unknown command $mode" ;;
esac
