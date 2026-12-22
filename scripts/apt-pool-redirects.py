#!/usr/bin/env python3
"""Replays the apt pool's redirect rules (packaging/apt-pool-redirects.json) against file names.

The apt host redirects /pool/... to the release assets (GitHub refuses a file over 100 MB in git, ADR 0089). This is the one place the rules are tested:
  scripts/apt-pool-redirects.py selftest                     the rules map the names the build scripts make (no network, no files)
  scripts/apt-pool-redirects.py map <Filename>               prints the URL a Filename maps to (exit 1: no rule, or more than one rule)
  scripts/apt-pool-redirects.py urls <Packages> [...]        prints "<Filename> <URL>" for every package of the Packages files; exit 1 when one maps to nothing
  scripts/apt-pool-redirects.py docs <file.md>               exit 1 unless the file holds every rule's text (request and target) verbatim
Wildcard semantics follow Cloudflare's: `*` matches any characters (here: greedy), `${n}` is the nth match, the whole URL must match.
"""
import json, os, re, subprocess, sys

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
HOST = "https://apt.skyctl.app/"


def rules():
    return json.load(open(os.path.join(REPO, "packaging", "apt-pool-redirects.json")))["rules"]


def to_regex(pattern):
    return re.compile("".join("(.*)" if c == "*" else re.escape(c) for c in pattern) + r"\Z")


def map_filename(fn):
    url = HOST + fn
    hits = []
    for r in rules():
        m = to_regex(r["request"]).match(url)
        if m:
            hits.append((r["name"], re.sub(r"\$\{(\d+)\}", lambda g: m.group(int(g.group(1))), r["target"])))
    if len(hits) != 1:
        raise SystemExit(f"{fn}: {len(hits)} rules match ({[h[0] for h in hits]}): exactly one must")
    return hits[0][1]


def packages_filenames(path):
    return [l[len("Filename: "):].strip() for l in open(path) if l.startswith("Filename: ")]


def selftest():
    cb = __import__("importlib.util").util
    spec = cb.spec_from_file_location("drv", os.path.join(REPO, "scripts", "build-driver-debs.py"))
    drv = cb.module_from_spec(spec); spec.loader.exec_module(drv)
    col = drv.load_colour_helpers()
    m = drv.manifest()
    repo = "https://github.com/skyctl-space/skyctl/releases/download/"
    n = 0
    for pk in m["packages"]:
        nm = drv.names(m, pk)
        for arch in ("arm64", "amd64"):
            a = drv.asset(pk, nm, arch)
            want = f"{repo}{nm['tag']}/{a}"
            got = map_filename(f"pool/main/{arch}/{a}")
            assert got == want, (got, want)
            assert nm['tag'].endswith('-' + nm['version'].rsplit('-', 1)[1]) and '~' not in a and '~' not in nm['tag'], (a, nm)  # the tag carries the Debian revision, no ~ anywhere
            n += 1
    cm = col.names(col.manifest())
    got = map_filename(f"pool/main/all/{cm['asset']}")
    assert got == f"{repo}{cm['tag']}/{cm['asset']}", got
    for v in ("0.30.1", "0.31.0", "1.2.3"):
        for arch in ("arm64", "amd64"):
            assert map_filename(f"pool/main/{arch}/skyctl_{v}-1_{arch}.deb") == f"{repo}v{v}/skyctl_{v}-1_{arch}.deb"
    # a driver name must never be taken for the app's, nor the other way round
    for bad in ("pool/main/arm64/skyctl-driver-zwo_1.42-1.deb", "pool/main/arm64/skyctl_0.30.1-2_arm64.deb", "pool/main/arm64/other_1_arm64.deb"):
        try:
            map_filename(bad)
        except SystemExit:
            continue
        raise AssertionError(bad + " must map to no rule")
    print(f"selftest ok: {n} driver names, the colour package and the app map to their release assets")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "selftest":
        selftest()
    elif cmd == "map" and len(sys.argv) == 3:
        print(map_filename(sys.argv[2]))
    elif cmd == "urls" and len(sys.argv) >= 3:
        for p in sys.argv[2:]:
            for fn in packages_filenames(p):
                print(fn, map_filename(fn))
    elif cmd == "docs" and len(sys.argv) == 3:
        text = open(sys.argv[2]).read()
        bad = [r["name"] for r in rules() if r["request"] not in text or r["target"] not in text]
        if bad:
            sys.exit(f"{sys.argv[2]} does not hold the text of the rules {bad} (packaging/apt-pool-redirects.json)")
    else:
        sys.exit(__doc__)
