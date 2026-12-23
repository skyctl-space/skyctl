#!/usr/bin/env python3
"""The installed skyview component holds the files its pin names, the `.br` and `.gz` copies the package build writes beside them
(web/scripts/precompress.mjs, called by scripts/build-deb.sh), and nothing else. Every copy must decompress to its original.

usage: check-skyview-install.py <vendor/skyview-manifest.json> </opt/skyctl/sky/skyview>    (needs the `brotli` command)
"""
import gzip, hashlib, json, os, re, subprocess, sys

# the rule of web/scripts/precompress.mjs (which kinds, from which size); scripts/test-check-skyview-install.sh runs both and fails when they part
KINDS = re.compile(r"\.(js|mjs|css|html|svg|json|wasm|ttf|txt|webmanifest|map)$")
MIN = 1024


def main(manifest, root):
    m = json.load(open(manifest))
    if not m["released"]:
        sys.exit("the manifest is not pinned, yet the package has the component")
    d = os.path.join(root, m["version"])
    pinned = {f["path"]: f for f in m["files"]}
    copies = {p + s: p for p, f in pinned.items() if KINDS.search(p) and f["bytes"] >= MIN for s in (".br", ".gz")}
    want, got = sorted([*pinned, *copies]), sorted(os.listdir(d))
    if want != got:
        sys.exit(f"missing from the package: {sorted(set(want) - set(got))}; not expected: {sorted(set(got) - set(want))}")
    for name in got:
        path = os.path.join(d, name)
        if os.path.islink(path) or not os.path.isfile(path):
            sys.exit(f"{name}: not a regular file")
    for name, f in pinned.items():
        data = open(os.path.join(d, name), "rb").read()
        if len(data) != f["bytes"] or hashlib.sha256(data).hexdigest() != f["sha256"]:
            sys.exit(f"{name}: not the pinned file (size or sha256)")
    for name, original in copies.items():
        path = os.path.join(d, name)
        if name.endswith(".gz"):
            data = gzip.decompress(open(path, "rb").read())
        else:
            data = subprocess.run(["brotli", "-dc", path], check=True, stdout=subprocess.PIPE).stdout
        if data != open(os.path.join(d, original), "rb").read():
            sys.exit(f"{name}: does not decompress to {original}")
    print("skyview", m["version"], "installed:", len(pinned), "files and", len(copies), "compressed copies")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
