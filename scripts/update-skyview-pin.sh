#!/usr/bin/env bash
# Pins a skyview release: reads its skyview-artifact.json and SHA256SUMS (and checks the code archive against them) and rewrites
# vendor/skyview-manifest.json with the version, the commit, the archive and every code file (sha256, size, licence), "released": true.
# This is the one step that turns the placeholder pins into real ones once skyview's release exists (docs/project/development.md, "skyview").
# It never writes a pin it could not check: the sha256 of skyview-artifact.json and of the archive must be the ones in SHA256SUMS, and every
# file of the archive must be the one the artifact lists. Review the diff and open a pull request that names the skyview commit.
#
# Usage: scripts/update-skyview-pin.sh <version>        e.g. 0.1.0 (no leading v)
# Environment:
#   SKYCTL_SKYVIEW_RELEASE_DIR  a folder with skyview-artifact.json, SHA256SUMS and skyview-<version>.tgz (a local build) instead of the release
#   SKYCTL_SKYVIEW_MANIFEST     the manifest to write (default vendor/skyview-manifest.json): for tests
# Exit codes: 0 written; 1 something does not match (nothing is written); 2 usage; 3 the release cannot be reached.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-}"
case "$VERSION" in [0-9]*.[0-9]*.[0-9]*) ;; *) echo "usage: scripts/update-skyview-pin.sh <version>   (e.g. 0.1.0, no leading v)" >&2; exit 2;; esac
MANIFEST="${SKYCTL_SKYVIEW_MANIFEST:-vendor/skyview-manifest.json}"
REPO=skyctl-space/skyview
BASE="https://github.com/$REPO/releases/download/v$VERSION"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

get() { # name
  if [ -n "${SKYCTL_SKYVIEW_RELEASE_DIR:-}" ]; then
    [ -f "$SKYCTL_SKYVIEW_RELEASE_DIR/$1" ] || { echo "$SKYCTL_SKYVIEW_RELEASE_DIR has no $1" >&2; exit 3; }
    cp "$SKYCTL_SKYVIEW_RELEASE_DIR/$1" "$WORK/$1"
  else
    curl -fsSL --retry 3 --connect-timeout 20 -o "$WORK/$1" "$BASE/$1" || { echo "cannot download $BASE/$1" >&2; exit 3; }
  fi
}
get skyview-artifact.json
get SHA256SUMS
get "skyview-$VERSION.tgz"

python3 -I - "$WORK" "$VERSION" "$BASE" "$REPO" "$MANIFEST" "vendor/sky-pack-manifest.json" <<'PY'
import hashlib, json, os, sys, tarfile
work, version, base, repo, out, packman = sys.argv[1:7]
def sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""): h.update(b)
    return h.hexdigest()
def die(m): print(m, file=sys.stderr); sys.exit(1)
sums = {}
for line in open(os.path.join(work, "SHA256SUMS")):
    parts = line.split()
    if len(parts) == 2: sums[parts[1].lstrip("*")] = parts[0]
art_path = os.path.join(work, "skyview-artifact.json")
tgz_name = f"skyview-{version}.tgz"
tgz = os.path.join(work, tgz_name)
for n, p in (("skyview-artifact.json", art_path), (tgz_name, tgz)):
    if sums.get(n) != sha(p): die(f"{n}: its sha256 is not the one in SHA256SUMS ({sums.get(n)}): not pinned")
a = json.load(open(art_path))
if a.get("format") != "skyview-artifact" or a.get("format_version") != 1 or a.get("name") != "skyview": die("skyview-artifact.json is not a skyview artifact, format 1")
if a.get("version") != version: die(f"the artifact is version {a.get('version')}, not {version}")
commit = a.get("commit", "")
if len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit): die("the artifact has no 40-character commit")
files = []
for f in a["files"]:
    p = f["path"]
    if not p.startswith("code/"): continue
    name = p[5:]
    if not name or "/" in name or name.startswith("."): die(f"unexpected code path {p}")
    files.append({"path": name, "bytes": f["bytes"], "sha256": f["sha256"], "spdx": f["spdx"]})
if not files: die("the artifact lists no code files")
# the archive holds exactly those files, byte for byte
with tarfile.open(tgz) as t:
    members = {m.name: m for m in t.getmembers() if m.isfile()}
    for f in files:
        m = members.get(f"skyview-{version}/{f['path']}")
        if m is None: die(f"{tgz_name} does not hold {f['path']}")
        d = t.extractfile(m).read()
        if hashlib.sha256(d).hexdigest() != f["sha256"] or len(d) != f["bytes"]: die(f"{f['path']} in the archive is not the file the artifact lists")
names = {f["path"] for f in files}
for need in ("skyview_wasm_bg.wasm", "skyview_wasm.js", "sky-view.js", "sky-view.d.ts"):
    if need not in names: die(f"the code lacks {need}")
try:
    pv = json.load(open(packman))["pack_version"]
    if a.get("pack", {}).get("pack_version") != pv:
        print(f"NOTE: this skyview release carries pack {a.get('pack', {}).get('pack_version')}; vendor/sky-pack-manifest.json pins {pv}: bump that pin too if the pages need the new pack", file=sys.stderr)
except OSError:
    pass
m = {
    "_comment": "The skyview component (code archive only: wasm, JS glue, sky-view.js, sky-view.d.ts, the font, the licence texts) the page loads (docs/project/skyview-integration-plan-2026-12-16.md, milestone I5). The data pack is pinned separately in vendor/sky-pack-manifest.json. Written by scripts/update-skyview-pin.sh from the release's skyview-artifact.json; scripts/fetch-skyview.sh downloads the archive, checks it and every file against this list and prints vendor/.cache/skyview/<version>/; the package stages the files in /opt/skyctl/sky/skyview/<version>/ and the server serves them at /sky/skyview/<version>/. A change of this file is a pin bump: a pull request that names the skyview commit.",
    "released": True,
    "version": version,
    "commit": commit,
    "repo": repo,
    "base_url": base,
    "licence": "MIT",
    "artifact": {"path": "skyview-artifact.json", "bytes": os.path.getsize(art_path), "sha256": sha(art_path)},
    "archive": {"path": tgz_name, "top_dir": f"skyview-{version}", "bytes": os.path.getsize(tgz), "sha256": sha(tgz)},
    "files": sorted(files, key=lambda f: f["path"]),
}
with open(out, "w") as fh:
    json.dump(m, fh, indent=1)
    fh.write("\n")
print(f"{out}: skyview {version} ({commit[:12]}), {len(files)} files, pinned", file=sys.stderr)
PY
