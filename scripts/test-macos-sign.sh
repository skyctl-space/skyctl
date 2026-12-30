#!/usr/bin/env bash
# Tries scripts/macos-sign.sh on a small fake app (a program, a sidecar, a library in Resources/lib, a data file), with no Apple account:
#   1. ad hoc (what a build without secrets gets): every Mach-O and the bundle verify, a data file is left alone;
#   2. a throwaway self-signed certificate made here (never kept) with the hardened runtime and a timestamp, so the inside-out order, the
#      options and `verify --signed` are exercised. Skipped with a notice if the timestamp server cannot be reached.
# Notarization cannot be tried without the real account. The same file is in skyctl-space/skyctl and skyctl-space/skyctl-imager.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
kc="$work/test.keychain-db"
cleanup() { security delete-keychain "$kc" 2>/dev/null || true; [ -z "${saved:-}" ] || security list-keychains -d user -s $saved 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT

app="$work/Test App.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/lib/sub"
printf 'int main(void){return 0;}\n' > "$work/m.c"
printf 'int f(void){return 1;}\n' > "$work/l.c"
cc -o "$app/Contents/MacOS/main" "$work/m.c"
cc -o "$app/Contents/MacOS/sidecar" "$work/m.c"
cc -dynamiclib -o "$app/Contents/Resources/lib/sub/libfake.dylib" "$work/l.c"
cp "$app/Contents/Resources/lib/sub/libfake.dylib" "$app/Contents/Resources/lib/libfake.1.dylib"
printf 'firmware\n' > "$app/Contents/Resources/lib/fw.img"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleExecutable</key><string>main</string><key>CFBundleIdentifier</key><string>test.app</string>
<key>CFBundleName</key><string>Test</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>
PLIST
cat > "$work/ent.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict/></plist>
PLIST

echo "== ad hoc"
"$here/macos-sign.sh" sign "$app" - --entitlements "$work/ent.plist"
"$here/macos-sign.sh" verify "$app"
if "$here/macos-sign.sh" verify "$app" --signed 2>/dev/null; then echo "an ad hoc app passed the signed check" >&2; exit 1; fi
echo "(an ad hoc app is refused by the signed check, as it must be)"

cp "$app/Contents/MacOS/sidecar" "$work/bare"
"$here/macos-sign.sh" sign-file "$work/bare" -

echo "== self-signed, hardened runtime and timestamp"
if ! curl -sfI -m 10 http://timestamp.apple.com/ts01 >/dev/null 2>&1 && ! curl -sI -m 10 http://timestamp.apple.com/ts01 >/dev/null 2>&1; then
  echo "::notice::timestamp.apple.com is not reachable: the self-signed part is skipped"; exit 0
fi
cat > "$work/openssl.cnf" <<'CNF'
[req]
distinguished_name=dn
x509_extensions=ext
prompt=no
[dn]
CN=SkyCtl Throwaway Signing Test
[ext]
basicConstraints=critical,CA:false
keyUsage=critical,digitalSignature
extendedKeyUsage=critical,codeSigning
CNF
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 1 -keyout "$work/k.pem" -out "$work/c.pem" -config "$work/openssl.cnf" 2>/dev/null
/usr/bin/openssl pkcs12 -export -inkey "$work/k.pem" -in "$work/c.pem" -out "$work/t.p12" -passout pass:test
saved="$(security list-keychains -d user | tr -d '"')"
security create-keychain -p test "$kc"; security set-keychain-settings -lut 600 "$kc"; security unlock-keychain -p test "$kc"
security import "$work/t.p12" -k "$kc" -P test -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k test "$kc" >/dev/null
# shellcheck disable=SC2086
security list-keychains -d user -s "$kc" $saved
hash="$(security find-identity -p codesigning "$kc" | sed -n 's/^ *1) \([0-9A-F]*\) .*/\1/p')"
[ -n "$hash" ] || { echo "no identity made"; exit 1; }
SKYCTL_KEYCHAIN="$kc" "$here/macos-sign.sh" sign "$app" "$hash" --entitlements "$work/ent.plist"
for f in "$app/Contents/MacOS/sidecar" "$app/Contents/Resources/lib/sub/libfake.dylib" "$app/Contents/Resources/lib/libfake.1.dylib"; do
  info="$(codesign -dvv "$f" 2>&1)"
  grep -Eq 'flags=0x[0-9a-f]+\(.*runtime' <<<"$info" || { echo "no hardened runtime on $f"; echo "$info"; exit 1; }
  grep -q '^Timestamp=' <<<"$info" || { echo "no timestamp on $f"; exit 1; }
done
codesign --verify --deep --strict "$app"
SKYCTL_KEYCHAIN="$kc" "$here/macos-sign.sh" sign-file "$work/bare" "$hash"
# a self-signed certificate has no Team ID, so `verify --signed` is told apart only by what it can check here
res="$("$here/macos-sign.sh" verify "$app" --signed 2>&1 || true)"
grep -q "no Team ID" <<<"$res" || { echo "the signed check missed the missing Team ID"; exit 1; }
echo "ok: inside-out signing with the hardened runtime and a timestamp works (Team ID checked only with a real certificate)"
