#!/usr/bin/env bash
# The install job's check of the skyview component (scripts/check-skyview-install.py) against what the package build really writes (web/scripts/precompress.mjs):
# the install jobs run only on main, so a pull request learns here that the two parted. Sample files only, nothing is downloaded. Needs node, python3, brotli.
set -eu
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
D="$T/root/1.0.0"; mkdir -p "$D"
# every kind the check knows, above and below the smallest size compressed, and a kind that is never compressed
for f in a.js a.mjs a.css a.html a.svg a.json a.wasm a.ttf a.txt a.webmanifest a.map a.d.ts a.webp LICENSE NOTES.md; do python3 -c 'print("skyview " * 400)' > "$D/$f"; done
echo small > "$D/small.js"
python3 -I - "$D" "$T/manifest.json" <<'PY'
import hashlib, json, os, sys
d = sys.argv[1]
files = [{"path": n, "bytes": os.path.getsize(os.path.join(d, n)), "sha256": hashlib.sha256(open(os.path.join(d, n), "rb").read()).hexdigest()} for n in sorted(os.listdir(d))]
json.dump({"released": True, "version": "1.0.0", "files": files}, open(sys.argv[2], "w"))
PY
node web/scripts/precompress.mjs "$T/root" >/dev/null
cp -R "$D" "$T/good"

check() { python3 -I scripts/check-skyview-install.py "$T/manifest.json" "$T/root" >"$T/out" 2>&1; }
check || { cat "$T/out"; echo "FAIL: what the build writes is refused"; exit 1; }
refused() { # <what> <command that spoils the installed folder>
  rm -rf "$D"; cp -R "$T/good" "$D"; (cd "$D" && eval "$2")
  if check; then echo "FAIL: accepted: $1"; exit 1; fi
  echo "ok: refused: $1"
}
refused "a file nobody pins" 'echo x > extra.js'
refused "a missing pinned file" 'rm a.webp'
refused "a changed pinned file" 'echo x >> a.webp'
refused "a missing .br" 'rm a.js.br'
refused "a missing .gz" 'rm a.wasm.gz'
refused "a copy of a kind that is not compressed" 'cp a.js.gz a.webp.gz'
refused "a copy of a small file" 'gzip -9 -c small.js > small.js.gz'
refused "a .gz of other content" 'echo other | gzip -c > a.js.gz'
refused "a .br of other content" 'echo other | brotli -c > a.js.br'
refused "a .br that is not brotli" 'echo junk > a.js.br'
