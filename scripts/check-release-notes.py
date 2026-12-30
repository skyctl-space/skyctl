#!/usr/bin/env python3
"""Every release's notes start with `## In short` (ADR 0098, decision 9), from 1.0.0-beta5 on.

  scripts/check-release-notes.py [folder]        check every v*.md of docs/release-notes (or of the folder)
  scripts/check-release-notes.py --tag vX.Y.Z    also require the file of that tag to exist (release.yml)

The shape: the first `## ` heading of a note is `In short`, with one to three lines of text under it (a bullet counts as a line), at most 400
characters in all; when there is a `## Before you update` section it is the second `## ` heading and has some text. The page of Settings > Updates
shows exactly these two parts, so a note without them would leave the person with nothing to read before pressing Install. Notes of versions before
1.0.0-beta5 are not checked (they were written before the rule). The notes are only ever shown as text (ADR 0070).
"""
import os
import re
import sys

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
FROM = (1, 0, 0, 1, 5)  # 1.0.0-beta5
_RANK = {"alpha": 1, "beta": 2, "rc": 3}


def order(v):
    """(major, minor, patch, kind, n) with a release above every pre-release of the same number; None for a name that is not a version."""
    m = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)([1-9]))?", v)
    if not m:
        return None
    a, b, c, kind, n = m.groups()
    return (int(a), int(b), int(c), 9 if kind is None else _RANK[kind], 0 if n is None else int(n))


def from_beta5(o):
    # kind rank: alpha 1 < beta 2 < rc 3 < release 9; beta5 is (1,0,0,2,5)
    return o >= (1, 0, 0, 2, 5)


def sections(text):
    out, cur = [], None
    for line in text.splitlines():
        if line.startswith("## "):
            cur = (line[3:].strip(), [])
            out.append(cur)
        elif cur is not None:
            cur[1].append(line)
    return out


def problems(text):
    s = sections(text)
    if not s or s[0][0] != "In short":
        return ["the first `## ` heading must be `## In short`"]
    body = [l for l in s[0][1] if l.strip()]
    out = []
    if not 1 <= len(body) <= 3:
        out.append(f"`## In short` has {len(body)} lines of text; it needs one to three")
    if sum(len(l) for l in body) > 400:
        out.append("`## In short` is longer than 400 characters")
    names = [n for n, _ in s]
    if "Before you update" in names:
        if names.index("Before you update") != 1:
            out.append("`## Before you update` must come right after `## In short`")
        elif not any(l.strip() for l in s[1][1]):
            out.append("`## Before you update` is empty")
    return out


def main(argv):
    tag = None
    args = argv[1:]
    if args[:1] == ["--tag"]:
        tag, args = args[1], args[2:]
    folder = args[0] if args else os.path.join(REPO, "docs", "release-notes")
    bad = 0
    if tag is not None:
        o = order(tag)
        if o is not None and from_beta5(o) and not os.path.isfile(os.path.join(folder, f"{tag}.md")):
            print(f"docs/release-notes/{tag}.md is missing: a release from 1.0.0-beta5 on needs its notes (## In short)")
            bad += 1
    for name in sorted(os.listdir(folder)):
        m = re.fullmatch(r"(v.+)\.md", name)
        o = order(m.group(1)) if m else None
        if o is None or not from_beta5(o):
            continue
        with open(os.path.join(folder, name), encoding="utf-8") as f:
            for p in problems(f.read()):
                print(f"{name}: {p}")
                bad += 1
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
