#!/usr/bin/env python3
"""Move functions of `impl Engine` out of crates/server/src/engine.rs into a file under crates/server/src/engine/ (ADR 0068, plan stage 1, PR 1).

    scripts/refactor/move.py crates/server/src/engine/wheel.rs fn_a fn_b ...

Each named function is cut out of engine.rs together with the `///` lines and attributes above it and written into a second `impl Engine { }`
block of the target file (the file is created when it does not exist). A function without `pub` becomes `pub(super)`, so that the rest of the
engine still calls it; that is the only edit. The line `mod <name>;` is added to engine.rs when it is missing. Running it again moves nothing
(a name already in the target is reported as done). It refuses to run on a dirty tree. Afterwards run `scripts/check-move.sh <base>`: it must pass.
"""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rsscan import engine_impl_fns, mask  # noqa: E402

ENGINE = "crates/server/src/engine.rs"
ENGINE_DIR = "crates/server/src/engine/"


def die(msg):
    print("move.py: " + msg, file=sys.stderr)
    sys.exit(2)


def git(*args):
    return subprocess.run(("git",) + args, check=True, stdout=subprocess.PIPE, universal_newlines=True).stdout


def main(argv):
    if len(argv) < 3 or argv[1] in ("-h", "--help"):
        print(__doc__)
        return 0 if argv[1:2] in (["-h"], ["--help"]) else 2
    root = git("rev-parse", "--show-toplevel").strip()
    os.chdir(root)
    target = os.path.relpath(os.path.abspath(argv[1]), root)
    names = argv[2:]
    if not (target.startswith(ENGINE_DIR) and target.endswith(".rs") and "/" not in target[len(ENGINE_DIR):]):
        die("the target must be a file directly under %s (got %s)" % (ENGINE_DIR, target))
    stem = os.path.basename(target)[:-3]
    if stem in ("mod", "tests") or not re.match(r"^[a-z][a-z0-9_]*$", stem):
        die("the target's name %r cannot be a module of the engine" % stem)
    if git("status", "--porcelain").strip():
        die("the working tree is not clean; commit or stash first (the tool regenerates, it never merges)")

    with open(ENGINE) as f:
        src = f.read()
    spans = {}
    for name, a, b in engine_impl_fns(src):
        spans.setdefault(name, []).append((a, b))
    tgt_src = open(target).read() if os.path.exists(target) else None
    tgt_names = {n for n, _, _ in engine_impl_fns(tgt_src)} if tgt_src else set()

    todo, done = [], []
    for n in names:
        if n in spans:
            if len(spans[n]) > 1:
                die("%s is defined %d times in impl Engine blocks of engine.rs; name it by hand" % (n, len(spans[n])))
            if n in tgt_names:
                die("%s exists in both engine.rs and %s; refusing to guess" % (n, target))
            if n not in todo:
                todo.append(n)
        elif n in tgt_names:
            done.append(n)
        else:
            die("%s is not a function of an `impl Engine` block in %s or %s" % (n, ENGINE, target))
    for n in done:
        print("already in %s: %s" % (target, n))
    if not todo:
        print("nothing to move")
        return 0

    lines = src.split("\n")
    chunks, cut = [], set()
    for n in todo:
        a, b = spans[n][0]
        body = lines[a - 1:b]
        # the header line: make a private fn visible to the parent (pub(super))
        for k, ln in enumerate(body):
            if re.match(r"^\s*(?:(?:async|const|unsafe)\s+)*fn\s", ln) and not re.match(r"^\s*pub", ln):
                body[k] = re.sub(r"^(\s*)", r"\1pub(super) ", ln, count=1)
                break
        chunks.append((n, body, b - a + 1))
        cut.update(range(a - 1, b))
        # take one neighbouring blank line with it, so the file does not collect blank lines
        if b < len(lines) and lines[b].strip() == "" and a - 2 >= 0 and lines[a - 2].strip() == "":
            cut.add(b)
    new_lines = [ln for k, ln in enumerate(lines) if k not in cut]
    new_src = "\n".join(new_lines)
    mod_line = "mod %s;" % stem
    if not re.search(r"^mod %s;" % re.escape(stem), new_src, re.M):
        mods = [m for m in re.finditer(r"^mod \w+;[^\n]*$", mask(new_src), re.M)]
        nl = new_src.split("\n")
        if mods:
            at = new_src.count("\n", 0, mods[-1].end())
        else:
            uses = [k for k, ln in enumerate(nl) if ln.startswith("use ")]
            if not uses:
                die("no place for `%s` in %s (no `mod` or `use` line at the top)" % (mod_line, ENGINE))
            at = uses[-1]
            while not nl[at].rstrip().endswith(";"):
                at += 1
        nl.insert(at + 1, mod_line)
        new_src = "\n".join(nl)

    moved_text = "\n\n".join("\n".join(body) for _, body, _ in chunks)
    if tgt_src is None:
        header = "use super::*;\n\n"  # no comment of ours: a comment line would be a line the base does not have (check-move compares them)
        tgt_new = header + "impl Engine {\n" + moved_text + "\n}\n"
    else:
        tl = tgt_src.rstrip("\n").split("\n")
        mt = mask(tgt_src).rstrip("\n").split("\n")
        close = None
        in_impl = False
        for k, ln in enumerate(mt):
            if re.match(r"^impl\s+Engine\s*\{", ln):
                in_impl = True
            elif in_impl and ln.rstrip() == "}":
                close = k
        if close is None:
            tgt_new = "\n".join(tl) + "\n\nimpl Engine {\n" + moved_text + "\n}\n"
        else:
            tgt_new = "\n".join(tl[:close] + ["", moved_text] + tl[close:]) + "\n"
    with open(ENGINE, "w") as f:
        f.write(new_src)
    with open(target, "w") as f:
        f.write(tgt_new)
    for n, _, count in chunks:
        print("moved %s (%d lines) -> %s" % (n, count, target))
    print("next: scripts/check-move.sh <base>   (must pass), then cargo test -p skyctl-server")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
