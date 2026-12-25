#!/usr/bin/env python3
"""Builds the package `skyctl-sky-colour` (ADR 0089): the colour all-sky picture of the sky map, apart from the app.

The package holds the pinned colour pack of vendor/sky-colour-manifest.json, byte for byte as scripts/fetch-sky-colour.sh verified it, installed in
/opt/skyctl/sky/colour/<pack version>/ (where the server looks, crates/server/src/skyview.rs). It is `Architecture: all`, so it is built once and is the same
file for a Raspberry Pi and an x86-64 computer. It has its OWN version, derived from the pack's: the picture changes rarely, the app often, and a person who
updates the app must not download 83 MB again.

The .deb is written here (an `ar` archive of debian-binary, control.tar.gz and data.tar.gz) instead of with dpkg-deb, so the same script works on a Mac and in CI, and
the output is reproducible: sorted names, no time stamps, owner root. Whatever a tool says about it, CI installs it in clean Debian and Ubuntu containers.

Usage:
  scripts/build-colour-deb.py --src <folder holding <pack version>/> --out dist/     builds, prints the path of the .deb
  scripts/build-colour-deb.py --src <folder> --zip --out dist/                        the same files as a zip for Windows (no package there), checked against its pin
  scripts/build-colour-deb.py --print version|asset|tag|filename|zip                   prints one derived name (no files needed)

Names (one place, so the workflow, the apt index and the redirect all agree):
  version   0.1.0-beta.5 -> 0.1.0~beta.5-1      the first "-" of the pack's version becomes "~" (a pre-release sorts BEFORE the release in dpkg: 0.1.0~beta.5 < 0.1.0),
                                                 then "-<package revision>" (the manifest's "package_revision", default 1; raise it only for a change of the packaging itself)
  asset     skyctl-sky-colour_0.1.0.beta.5-1_all.deb      the version with "~" as "." (a character GitHub may rewrite in an asset name is not trusted); also the name in the apt pool
  tag       sky-colour-0.1.0.beta.5-1                      the release that holds the asset: created once, by the release workflow, when it does not exist
  zip       skyctl-sky-colour_0.1.0.beta.5-1_windows.zip   on the same release: what the Windows app downloads (crates/server/src/skycolour.rs), pinned by size and
                                                           sha256 in the manifest's "windows_zip". It holds <pack version>/... exactly as the .deb installs it, and the
                                                           package's copyright text as <pack version>/COPYRIGHT.txt. Stored, not compressed (the tiles are WebP), so the
                                                           bytes do not depend on the machine that writes it
"""
import argparse, gzip, hashlib, io, json, os, re, sys, tarfile, zipfile

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
NAME = "skyctl-sky-colour"
# the files of the app version that last held the pictures (0.30.0 has them inside `skyctl`); the first version without them is the next release after it
REPLACES_BELOW = "0.30.1"
ROOT = "opt/skyctl/sky/colour"


def manifest():
    m = json.load(open(os.path.join(REPO, "vendor", "sky-colour-manifest.json")))
    if not re.fullmatch(r"[0-9A-Za-z._+-]{1,60}", m["version"]):
        sys.exit("vendor/sky-colour-manifest.json: the version is not usable")
    return m


def names(m):
    rev = int(m.get("package_revision", 1))
    ver = f"{m['version'].replace('-', '~', 1)}-{rev}"
    dotted = ver.replace("~", ".")
    return {"version": ver, "asset": f"{NAME}_{dotted}_all.deb", "tag": f"sky-colour-{dotted}", "filename": f"{NAME}_{ver}_all.deb", "zip": f"{NAME}_{dotted}_windows.zip", "min": m.get("package_min") or f"{m['version'].replace('-', '~', 1)}-1"}


def copyright_text(m, ver):
    return f"""Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: skyctl-sky-colour
Source: https://github.com/skyctl-space/skyctl (packaging), https://github.com/{m['repo']} (the pictures, release {m['release']})

Files: *
Copyright: 2026, SkyCtl contributors
License: MIT
 The packaging (this package's scripts and control files) is MIT, like the rest of SkyCtl (see /usr/share/doc/skyctl/copyright).

Files: opt/skyctl/sky/colour/*
Copyright: Digitized Sky Survey, STScI/NASA; coloured and HEALPixed by CDS, Centre de Donnees astronomiques de Strasbourg, CNRS/Unistra
License: ODbL-1.0 (the HiPS), for NON-COMMERCIAL use
 The colour pictures of the sky map: CDS DSS2 colour (P/DSS2/color), DOI 10.26093/cds/aladin/ht9n-7r. The plates are POSS-I and POSS-II,
 (c) California Institute of Technology and UK Schmidt, (c) Anglo-Australian Observatory Board / UK SERC/PPARC, distributed by agreement for
 non-commercial use. Credit: CDS, Strasbourg. The data licence text is installed beside the tiles
 (/opt/skyctl/sky/colour/{m['version']}/{m['licence']}) and is what applies to them. The all-sky picture and the stars of the base
 data pack (CC BY-SA 3.0 IGO and others) are in the `skyctl` package, with their own texts under /opt/skyctl/sky/pack/licenses/.
"""


def control(m, n, size_kb):
    return f"""Package: {NAME}
Version: {n['version']}
Architecture: all
Maintainer: SkyCtl contributors
Installed-Size: {size_kb}
Section: science
Priority: optional
Homepage: https://skyctl.app
Replaces: skyctl (<< {REPLACES_BELOW})
Breaks: skyctl (<< {REPLACES_BELOW})
Description: SkyCtl: the colour all-sky picture of the sky map
 The DSS2 colour pictures (about 83 MB) that the sky map of SkyCtl draws when
 zoomed in. A separate package so that updating the app does not download them
 again. Without it the map is the same, with the data pack's own all-sky picture.
 For non-commercial use (see /usr/share/doc/{NAME}/copyright).
"""


def tar_bytes(entries):
    """entries: (path, bytes | None for a directory, mode). Reproducible: sorted, mtime 0, root."""
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.GNU_FORMAT) as t:
        for path, data, mode in sorted(entries, key=lambda e: e[0]):
            ti = tarfile.TarInfo(path)
            ti.mtime, ti.uid, ti.gid, ti.uname, ti.gname, ti.mode = 0, 0, 0, "root", "root", mode
            if data is None:
                ti.type = tarfile.DIRTYPE
                t.addfile(ti)
            else:
                ti.size = len(data)
                t.addfile(ti, io.BytesIO(data))
    return gzip.compress(buf.getvalue(), compresslevel=6, mtime=0)


def ar_bytes(members):
    out = bytearray(b"!<arch>\n")
    for name, data in members:
        out += f"{name + '/':<16}{0:<12}{0:<6}{0:<6}{'100644':<8}{len(data):<10}`\n".encode()
        out += data + (b"\n" if len(data) % 2 else b"")
    return bytes(out)


def build_zip(src, outdir, check=True):
    m = manifest()
    n = names(m)
    folder = os.path.join(src, m["version"])
    if not os.path.isdir(folder):
        sys.exit(f"{folder} is missing: run scripts/fetch-sky-colour.sh and pass its folder's parent as --src")
    files = {f"{m['version']}/COPYRIGHT.txt": copyright_text(m, n["version"]).encode()}
    for d, _, fs in os.walk(folder):
        for f in fs:
            if f != ".pinned":
                rel = os.path.relpath(os.path.join(d, f), folder).replace(os.sep, "/")
                files[f"{m['version']}/{rel}"] = open(os.path.join(d, f), "rb").read()
    os.makedirs(outdir, exist_ok=True)
    path = os.path.join(outdir, n["zip"])
    with zipfile.ZipFile(path, "w", zipfile.ZIP_STORED) as z:
        for name in sorted(files):
            zi = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            zi.create_system, zi.external_attr = 3, 0o100644 << 16
            z.writestr(zi, files[name])
    data = open(path, "rb").read()
    got = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
    pin = m.get("windows_zip", {})
    if check and (pin.get("name") != n["zip"] or pin.get("tag") != n["tag"] or pin.get("bytes") != got["bytes"] or pin.get("sha256") != got["sha256"]):
        sys.exit(f"vendor/sky-colour-manifest.json: \"windows_zip\" must be name {n['zip']}, tag {n['tag']}, bytes {got['bytes']}, sha256 {got['sha256']} (the Windows app downloads only that)")
    return path


def build(src, outdir):
    m = manifest()
    n = names(m)
    folder = os.path.join(src, m["version"])
    if not os.path.isdir(folder):
        sys.exit(f"{folder} is missing: run scripts/fetch-sky-colour.sh and pass its folder's parent as --src")
    entries, dirs, total = [], set(), 0
    def add_dirs(p):
        while p:
            dirs.add(p)
            p = os.path.dirname(p)
    for d, ds, fs in os.walk(folder):
        ds.sort()
        rel = os.path.relpath(d, folder)
        base = ROOT + "/" + m["version"] + ("" if rel == "." else "/" + rel)
        add_dirs(base)
        for f in sorted(fs):
            if f == ".pinned":
                continue
            data = open(os.path.join(d, f), "rb").read()
            total += len(data)
            entries.append(("./" + base + "/" + f, data, 0o644))
    doc = f"usr/share/doc/{NAME}"
    add_dirs(doc)
    cr = copyright_text(m, n["version"]).encode()
    total += len(cr)
    entries.append((f"./{doc}/copyright", cr, 0o644))
    entries += [("./" + d, None, 0o755) for d in dirs] + [("./", None, 0o755)]
    data_tar = tar_bytes(entries)
    ctl = control(m, n, (total + 1023) // 1024).encode()
    ctl_tar = tar_bytes([("./", None, 0o755), ("./control", ctl, 0o644)])
    deb = ar_bytes([("debian-binary", b"2.0\n"), ("control.tar.gz", ctl_tar), ("data.tar.gz", data_tar)])
    os.makedirs(outdir, exist_ok=True)
    path = os.path.join(outdir, n["asset"])
    open(path, "wb").write(deb)
    return path


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--src")
    ap.add_argument("--out", default="dist")
    ap.add_argument("--zip", action="store_true")
    ap.add_argument("--unpinned", action="store_true", help="with --zip: do not compare with the pin (to write a new one)")
    ap.add_argument("--print", dest="show", choices=["version", "asset", "tag", "filename", "zip", "min", "splitversion"])
    a = ap.parse_args()
    if a.show == "splitversion":
        print(REPLACES_BELOW)
    elif a.show:
        print(names(manifest())[a.show])
    elif a.src and a.zip:
        print(build_zip(a.src, a.out, check=not a.unpinned))
    elif a.src:
        print(build(a.src, a.out))
    else:
        ap.error("--src or --print")
