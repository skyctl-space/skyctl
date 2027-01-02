#!/usr/bin/env python3
"""Fails when a version of the app that has notes in docs/release-notes/ (1.0.0-beta1 and later) and is OLDER than the newest one in the apt pool is
missing from it: the Updates page offers every version from 1.0.0 on, so a release is never deleted (ADR 0098, decision 10). A note newer than the
newest package is a release that is being prepared (its pull request is merged, the tag is not pushed yet) and is not an error.

  scripts/check-pool-keeps-versions.py <pool/main>      the folder holds arm64/ and amd64/
"""
import importlib.util
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("crn", os.path.join(HERE, "check-release-notes.py"))
crn = importlib.util.module_from_spec(spec)
spec.loader.exec_module(crn)


def asset(arch, v):
    return f"skyctl_{v}-1_{arch}.deb"


def main(pool, notes=None):
    notes = notes or os.path.join(HERE, "..", "docs", "release-notes")
    versions = []
    for n in os.listdir(notes):
        m = re.fullmatch(r"v(.+)\.md", n)
        o = crn.order(m.group(1)) if m else None
        if o and o >= (1, 0, 0, 2, 1):
            versions.append((o, m.group(1)))
    present = []
    for o, v in versions:
        if any(os.path.exists(os.path.join(pool, a, asset(a, v))) for a in ("arm64", "amd64")):
            present.append(o)
    if not present:
        print("no version of 1.0.0 or later in the pool at all")
        return 1
    newest, bad = max(present), 0
    for o, v in sorted(versions):
        if o > newest:
            continue
        for a in ("arm64", "amd64"):
            if not os.path.exists(os.path.join(pool, a, asset(a, v))):
                print(f"MISSING: {asset(a, v)} (the release v{v} was deleted?)")
                bad += 1
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None))
