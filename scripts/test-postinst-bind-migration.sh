#!/bin/sh
# Tests the postinst's migration of the old default SKYCTL_BIND=0.0.0.0:8080 (ADR 0063, addendum) on temporary files: the function is cut out of
# packaging/postinst (between the bind-migration markers) and run as it is. Run by the CI job "Docs, translations and script checks".
set -u
here="$(cd "$(dirname "$0")" && pwd)"
tmpd=$(mktemp -d)
trap 'rm -rf "$tmpd"' EXIT
sed -n '/# bind-migration:begin/,/# bind-migration:end/p' "$here/../packaging/postinst" > "$tmpd/fn.sh"
[ -s "$tmpd/fn.sh" ] || { echo "FAIL: markers not found in packaging/postinst"; exit 1; }
. "$tmpd/fn.sh"
fail=0
active() { grep -c -E '^[[:space:]]*SKYCTL_BIND' "$1" || true; }
run() { migrate_old_default_bind "$1" 2>/dev/null; }
expect() { [ "$1" = "$2" ] || { echo "FAIL: $3 (expected '$2', got '$1')"; fail=1; }; }

f="$tmpd/a"; printf '# x\nSKYCTL_BIND=0.0.0.0:8080\nSKYCTL_DATA_DIR=/var/lib/skyctl/captures\n' > "$f"
run "$f"; expect "$(active "$f")" 0 "old default is commented out"
grep -q '^#SKYCTL_BIND=0.0.0.0:8080$' "$f" || { echo "FAIL: original line not kept as a comment"; fail=1; }
grep -q 'commented out by the package: this was the old default; the box now answers on 80 and 8080 (ADR 0063); set SKYCTL_BIND to choose' "$f" || { echo "FAIL: marker missing"; fail=1; }
grep -q '^SKYCTL_DATA_DIR=/var/lib/skyctl/captures$' "$f" || { echo "FAIL: other lines changed"; fail=1; }
cp "$f" "$tmpd/a1"; run "$f"; cmp -s "$f" "$tmpd/a1" || { echo "FAIL: second run changed the file"; fail=1; }
# the person sets the same value again after the migration: left alone (the marker says it was done once)
printf 'SKYCTL_BIND=0.0.0.0:8080\n' >> "$f"; cp "$f" "$tmpd/a2"; run "$f"; cmp -s "$f" "$tmpd/a2" || { echo "FAIL: migrated twice"; fail=1; }

for v in 'SKYCTL_BIND=0.0.0.0:9090' 'SKYCTL_BIND=127.0.0.1:8080' 'SKYCTL_BIND=0.0.0.0:80' 'SKYCTL_BIND=[::]:8080' 'SKYCTL_BIND=0.0.0.0:80800' 'RUSTFLARE_BIND=0.0.0.0:8080'; do # rustflare-legacy
  f="$tmpd/b"; printf '%s\nSKYCTL_DATA_DIR=/x\n' "$v" > "$f"; cp "$f" "$tmpd/b0"; run "$f"
  cmp -s "$f" "$tmpd/b0" || { echo "FAIL: $v was changed"; fail=1; }
done
# two active lines, one of them a choice: nothing is touched
f="$tmpd/c"; printf 'SKYCTL_BIND=0.0.0.0:8080\nSKYCTL_BIND=0.0.0.0:9090\n' > "$f"; cp "$f" "$tmpd/c0"; run "$f"
cmp -s "$f" "$tmpd/c0" || { echo "FAIL: mixed lines were changed"; fail=1; }
# spaces and quotes
f="$tmpd/d"; printf '  SKYCTL_BIND = "0.0.0.0:8080"  \n' > "$f"; run "$f"; expect "$(active "$f")" 0 "spaces and quotes"
# a commented line (the new default), a missing file
f="$tmpd/e"; printf '#SKYCTL_BIND=0.0.0.0:8080\n' > "$f"; cp "$f" "$tmpd/e0"; run "$f"; cmp -s "$f" "$tmpd/e0" || { echo "FAIL: new default changed"; fail=1; }
run "$tmpd/none"; expect "$?" 0 "missing file is no error"
[ "$fail" = 0 ] && echo "ok: the old default bind is migrated, every other value is left alone"
exit $fail
