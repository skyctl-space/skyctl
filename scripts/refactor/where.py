#!/usr/bin/env python3
"""Print which file of the engine holds a function, as `path:line` (grep-based, no parser).

    scripts/refactor/where.py step_guide

Searches crates/server/src/engine.rs and crates/server/src/engine/**. A feature branch that was open across a move of the engine uses it:
rebase, take main's side of engine.rs, then re-apply the hunk in the file this prints (ADR 0068, AGENTS.md). Exit 0 when found, 1 when not.
"""
import os
import re
import subprocess
import sys


def main(argv):
    if len(argv) != 2 or argv[1] in ("-h", "--help"):
        print(__doc__)
        return 0 if len(argv) == 2 else 2
    name = argv[1]
    try:
        root = subprocess.run(["git", "rev-parse", "--show-toplevel"], check=True, stdout=subprocess.PIPE,
                              universal_newlines=True).stdout.strip()
    except Exception:
        root = os.getcwd()
    pat = re.compile(r"\bfn\s+" + re.escape(name) + r"\b")
    paths = [os.path.join("crates", "server", "src", "engine.rs")]
    for d, _, files in os.walk(os.path.join(root, "crates", "server", "src", "engine")):
        for f in files:
            if f.endswith(".rs"):
                paths.append(os.path.relpath(os.path.join(d, f), root))
    hits = 0
    for p in sorted(set(paths)):
        full = os.path.join(root, p)
        if not os.path.exists(full):
            continue
        with open(full, errors="replace") as fh:
            for no, line in enumerate(fh, 1):
                code = line.split("//")[0]
                if pat.search(code):
                    print("%s:%d" % (p.replace(os.sep, "/"), no))
                    hits += 1
    if not hits:
        print("where.py: no fn %s in crates/server/src/engine.rs or engine/" % name, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
