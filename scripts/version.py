#!/usr/bin/env python3
"""The one place that says how the version of Cargo.toml is written everywhere else (docs/project/development.md, "Cutting a beta").

  scripts/version.py check [version]        exit 1 unless the version has a shape a release may have
  scripts/version.py upstream [version]     the Debian upstream version   1.0.0-beta1 -> 1.0.0~beta1   (dpkg sorts "~" BEFORE the release)
  scripts/version.py deb [version]          the Debian package version    1.0.0-beta1 -> 1.0.0~beta1-1
  scripts/version.py asset <arch> [version] the file name of the package  skyctl_1.0.0-beta1-1_<arch>.deb (no "~": GitHub rewrites it in asset names,
                                            and apt.skyctl.app's redirect rule takes the tag from the file name, packaging/apt-pool-redirects.json)
  scripts/version.py numeric [version]      digits and dots only          1.0.0-beta1 -> 1.0.0         (macOS CFBundleVersion)

Without [version] the one of Cargo.toml's [workspace.package] is used. A text that is not of the release shape is an error, except for `upstream`,
which also takes what a local build may be made from. The tag, the app's own version, latest.json and the installers' file names use the
Cargo.toml text unchanged.

The shape: X.Y.Z, or X.Y.Z-alphaN, -betaN, -rcN with N from 1 to 9. The updaters compare as SemVer, which reads "beta10" as a word and sorts it
BEFORE "beta2" (dpkg would not: the two would disagree), so there is no tenth beta: go on to rc1.
"""
import os
import re
import sys

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
_NUM = r"(?:0|[1-9][0-9]*)"
RELEASE = re.compile(rf"{_NUM}\.{_NUM}\.{_NUM}(?:-(?:alpha|beta|rc)[1-9])?")


def cargo_version():
    section = ""
    with open(os.path.join(REPO, "Cargo.toml"), encoding="utf-8") as f:
        for line in f:
            if line.startswith("["):
                section = line.strip()
            m = re.match(r'version\s*=\s*"([^"]+)"', line)
            if m and section == "[workspace.package]":
                return m.group(1)
    raise SystemExit("no [workspace.package] version in Cargo.toml")


def check(v):
    if not RELEASE.fullmatch(v):
        raise SystemExit(f"{v!r} is not a release version: X.Y.Z or X.Y.Z-alphaN, -betaN, -rcN with N from 1 to 9")
    return v


def upstream(v):
    return v.replace("-", "~", 1)


def deb(v):
    return upstream(check(v)) + "-1"


def asset(v, arch):
    return f"skyctl_{check(v)}-1_{arch}.deb"


def numeric(v):
    return check(v).split("-", 1)[0]


def main(argv):
    what, args = (argv[0], argv[1:]) if argv else ("", [])
    arch = args.pop(0) if what == "asset" and args else None
    if what not in ("check", "upstream", "deb", "asset", "numeric") or (what == "asset" and not arch) or len(args) > 1:
        raise SystemExit(__doc__)
    v = args[0] if args else cargo_version()
    print(asset(v, arch) if what == "asset" else {"check": check, "upstream": upstream, "deb": deb, "numeric": numeric}[what](v))


if __name__ == "__main__":
    main(sys.argv[1:])
