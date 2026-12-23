#!/usr/bin/env python3
"""Builds the vendor driver packages `skyctl-driver-<vendor>` (ADR 0090): the closed-source vendor libraries of the app, one package per vendor, apart from the app.

Each package holds the files the vendor's SDK ships, unmodified, exactly where the loaders look (skyctl_core::vendorlib, ADR 0043): /opt/skyctl/lib/ (QHY's firmware in
/opt/skyctl/lib/qhy-firmware/), so no code path changes. The libraries are native, so a package is `Architecture: arm64` or `amd64` (the same manifest, two files). They
are NOT in the repository: scripts/fetch-vendor-sdks.sh downloads them from the vendor release named in vendor/sdk-manifest.json and verifies every sha256; this script only
packs what it was given, with each vendor's licence or acknowledgement text under /usr/share/doc/<package>/ and the SDK version in /opt/skyctl/lib/<vendor>.sdk-version
(the About block reads it, so it names the installed library even when the driver package is newer or older than the app).

The packages are listed in vendor/sdk-manifest.json ("packages"). The .deb is written here (an `ar` of debian-binary, control.tar.gz and data.tar.gz, like
scripts/build-colour-deb.py, whose helpers this reuses) so the same script works on a Mac and in CI, and the output is reproducible: sorted names, no time stamps, owner root.

Usage:
  scripts/build-driver-debs.py --arch arm64|amd64 --src <folder from fetch-vendor-sdks.sh> --out dist/ [--allow-missing]   builds every package, prints each path
  scripts/build-driver-debs.py --print packages                                                                           one line per package: slug, name, version, tag, min
  scripts/build-driver-debs.py --check-cargo crates/server/Cargo.toml                                                      fails unless the app's Depends names every package at its min

Names (one place, so the workflow, the apt index and the redirect agree):
  version   <SDK version of the package's primary file>-<package_revision>      60.33015.20261024-1, 1.42-1, 26.07.28-1, 1.2.3-1 (dpkg sorts them as numbers)
  asset     skyctl-driver-<slug>_<version>_<arch>.deb                            also the name in the apt pool: pool/main/<arch>/<asset>
  tag       driver-<slug>-<version>                                              the release that holds both architectures' assets: created once, by release.yml, when missing
"""
import argparse, importlib.util, io, json, os, re, sys, tarfile

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
ROOT = "opt/skyctl/lib"
# `Replaces` reaches further than `Breaks` (ADR 0090): a local build made before the split owns these files under a version up to 0.31.0+dev<stamp>.<commit>, which dpkg
# sorts ABOVE 0.31.0-1, so no bound of `Breaks` can name it without also breaking the released 0.31.0 app. `Replaces` only lets a file be taken over and changes
# nothing for an app that owns none, so it may cover the released app too.
REPLACES_FILES_BELOW = "0.31.1"


def load_colour_helpers():
    spec = importlib.util.spec_from_file_location("build_colour_deb", os.path.join(REPO, "scripts", "build-colour-deb.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def manifest():
    return json.load(open(os.path.join(REPO, "vendor", "sdk-manifest.json")))


def primary_version(m, pk):
    vs = {f["arch"]: f["sdk_version"] for f in m["files"] if f["file"] == pk["primary"] and f.get("packaged", True)}
    if not vs:
        sys.exit(f"{pk['name']}: the manifest has no entry for {pk['primary']}")
    if len(set(vs.values())) != 1:
        sys.exit(f"{pk['name']}: the SDK version of {pk['primary']} differs between architectures {vs}: one package version cannot name both")
    v = next(iter(vs.values()))
    if not re.fullmatch(r"[0-9][0-9A-Za-z.]*", v):
        sys.exit(f"{pk['name']}: the SDK version {v!r} is not usable as a package version, tag and asset name (digits, letters and dots only: GitHub rewrites other characters in asset names, and the live redirect rule needs the names unchanged)")
    return v


def names(m, pk):
    ver = f"{primary_version(m, pk)}-{int(pk.get('package_revision', 1))}"
    assert "~" not in ver and "+" not in ver, ver
    return {"version": ver, "tag": f"driver-{pk['slug']}-{ver}", "min": pk["package_min"], "name": pk["name"]}


def asset(pk, n, arch):
    return f"{pk['name']}_{n['version']}_{arch}.deb"


def copyright_text(m, pk, n, arch):
    prim = next(f for f in m["files"] if f["file"] == pk["primary"] and f["arch"] == arch)
    docs = ", ".join(d for _, d in pk["docs"])
    return f"""Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: {pk['vendor']} SDK ({', '.join(pk['files'])})
Source: {prim['source']}

Files: *
Copyright: 2026, SkyCtl contributors
License: MIT
 The packaging (this package's scripts and control file) is MIT, like the rest of SkyCtl (see /usr/share/doc/skyctl/copyright).

Files: {ROOT}/*
Copyright: {pk['vendor']}
License: Vendor-SDK
 {pk['summary']}, SDK version {primary_version(m, pk)}, shipped unmodified (the same bytes as the vendor's download; sha256 in vendor/sdk-manifest.json of the project).
 Licence or acknowledgement, as recorded in that manifest: {prim['licence']}
 The vendor's own text, where there is one, is installed beside this file ({docs}), and the project's NOTICE.md (/usr/share/doc/skyctl/NOTICE.md) says what is
 known about each SDK. The libraries are opened at run time (dlopen) by the app and are not linked into it.
"""


def control(m, pk, n, arch, size_kb, below):
    return f"""Package: {pk['name']}
Version: {n['version']}
Architecture: {arch}
Maintainer: SkyCtl contributors
Installed-Size: {size_kb}
Depends: {pk['depends']}
Section: science
Priority: optional
Homepage: https://skyctl.app
Replaces: skyctl (<< {REPLACES_FILES_BELOW})
Breaks: skyctl (<< {below})
Description: SkyCtl driver: {pk['summary']}
 {pk['vendor']}'s SDK library for SkyCtl (SDK version {primary_version(m, pk)}), in a package of its own so that it can be
 updated without the app and the app without it. The app depends on it. Installed in
 /opt/skyctl/lib, the private folder the app looks in first; nothing is put in the
 system library path. The vendor's licence or acknowledgement is in
 /usr/share/doc/{pk['name']}/.
"""


def build_one(cb, m, pk, arch, src, out, allow_missing):
    n = names(m, pk)
    below = cb.REPLACES_BELOW
    entries, dirs, total = [], set(), 0

    def add_dirs(p):
        while p:
            dirs.add(p)
            p = os.path.dirname(p)

    def add(path, data, mode):
        nonlocal total
        total += len(data)
        add_dirs(os.path.dirname(path))
        entries.append(("./" + path, data, mode))

    present = [f for f in pk["files"] if os.path.isfile(os.path.join(src, f))]
    missing = [f for f in pk["files"] if f not in present]
    fw_tar = os.path.join(src, pk["firmware_tar"]) if pk.get("firmware_tar") else None
    if fw_tar and not os.path.isfile(fw_tar):
        missing.append(pk["firmware_tar"])
        fw_tar = None
    if missing:
        if not allow_missing:
            sys.exit(f"{pk['name']}: {missing} are not in {src}: run scripts/fetch-vendor-sdks.sh --arch {arch}")
        if not present:
            print(f"WARNING: {pk['name']} not built: none of its files is in {src} (--allow-missing)", file=sys.stderr)
            return None
        print(f"WARNING: {pk['name']} is built without {missing} (--allow-missing)", file=sys.stderr)
        add(f"{ROOT}/PARTIAL-BUNDLE.txt", b"This package was built with an incomplete set of vendor libraries (a pull request before the vendor release had them all).\n", 0o644)
    for f in present:
        add(f"{ROOT}/{f}", open(os.path.join(src, f), "rb").read(), 0o755)
    if fw_tar:
        with tarfile.open(fw_tar) as t:
            for ti in sorted(t.getmembers(), key=lambda x: x.name):
                if not ti.isfile():
                    continue
                name = os.path.normpath(ti.name)
                if name.startswith("..") or os.path.isabs(name):
                    sys.exit(f"{fw_tar}: unsafe name {ti.name}")
                add(f"{ROOT}/{pk['firmware_dir']}/{name}", t.extractfile(ti).read(), 0o644)
    add(f"{ROOT}/{pk['slug']}.sdk-version", (primary_version(m, pk) + "\n").encode(), 0o644)
    doc = f"usr/share/doc/{pk['name']}"
    for srcpath, dest in pk["docs"]:
        add(f"{doc}/{dest}", open(os.path.join(REPO, srcpath), "rb").read(), 0o644)
    add(f"{doc}/copyright", copyright_text(m, pk, n, arch).encode(), 0o644)
    entries += [("./" + d, None, 0o755) for d in sorted(dirs)] + [("./", None, 0o755)]
    data_tar = cb.tar_bytes(entries)
    ctl = control(m, pk, n, arch, (total + 1023) // 1024, below).encode()
    ctl_tar = cb.tar_bytes([("./", None, 0o755), ("./control", ctl, 0o644)])
    deb = cb.ar_bytes([("debian-binary", b"2.0\n"), ("control.tar.gz", ctl_tar), ("data.tar.gz", data_tar)])
    os.makedirs(out, exist_ok=True)
    path = os.path.join(out, asset(pk, n, arch))
    open(path, "wb").write(deb)
    return path


def check_cargo(path):
    m = manifest()
    text = open(path).read()
    line = next((l for l in text.splitlines() if l.startswith("depends = ")), "")
    bad = []
    for pk in m["packages"]:
        want = f"{pk['name']} (>= {pk['package_min']})"
        if want not in line:
            bad.append(want)
    if bad:
        sys.exit(f"{path}: `depends` must name {bad} (vendor/sdk-manifest.json package_min, ADR 0090)")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--arch", choices=["arm64", "amd64"])
    ap.add_argument("--src")
    ap.add_argument("--out", default="dist")
    ap.add_argument("--allow-missing", action="store_true")
    ap.add_argument("--print", dest="show", choices=["packages"])
    ap.add_argument("--check-cargo")
    a = ap.parse_args()
    m = manifest()
    if a.show:
        for pk in m["packages"]:
            n = names(m, pk)
            print("\t".join([pk["slug"], pk["name"], n["version"], n["tag"], n["min"]]))
    elif a.check_cargo:
        check_cargo(a.check_cargo)
    elif a.arch and a.src:
        cb = load_colour_helpers()
        for pk in m["packages"]:
            p = build_one(cb, m, pk, a.arch, a.src, a.out, a.allow_missing)
            if p:
                print(p)
    else:
        ap.error("--arch and --src, --print or --check-cargo")
