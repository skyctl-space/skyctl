#!/usr/bin/env python3
"""Move top-level ITEMS of crates/server/src/engine.rs (struct, enum, const, static, type, free fn, `impl X`) into a file under
crates/server/src/engine/ (ADR 0068; `move.py` does the functions of `impl Engine`, this one does the rest).

    scripts/refactor/move_items.py crates/server/src/engine/command.rs Command Request Handle "impl Handle" PAD_LEASE_MIN_MS

An item is named by its name (`Command`, `spawn`, `PAD_LEASE_MIN_MS`) or `impl Name` (every `impl Name {` block at the top level, also
`impl Trait for Name`). Each item is cut with its `///` lines and attributes. The only edits: an item without `pub` becomes `pub(super)`, the
fields of a moved struct without `pub` become `pub(super)`, a private method of a moved `impl` becomes `pub(super)`, `mod <name>;` and
`pub use <name>::*;` are added to engine.rs (a `use` line is not compared by check-move). The target starts with `use super::*;`. Refuses a
dirty tree. Afterwards run `scripts/check-move.sh <base>`.
"""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rsscan import mask  # noqa: E402

ENGINE = "crates/server/src/engine.rs"
ENGINE_DIR = "crates/server/src/engine/"
HEAD_RE = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?(?:(?:async|const|unsafe)\s+)*(struct|enum|const|static|type|fn|impl)\b\s*(?:<[^>]*>\s*)?([^\s{(<;:=]*)(.*)")


def die(msg):
    print("move_items.py: " + msg, file=sys.stderr)
    sys.exit(2)


def items(src):
    """[(key, first, last)] 0-based inclusive line spans of the top-level items; key is the name or `impl Name`."""
    masked = mask(src)
    lines, ml = src.split("\n"), masked.split("\n")
    out, depth, k = [], 0, 0
    while k < len(ml):
        m = HEAD_RE.match(ml[k]) if depth == 0 else None
        if m:
            kind, name, rest = m.group(1), m.group(2), m.group(3)
            if kind == "impl":
                mm = re.match(r"^impl\s*(?:<[^>]*>\s*)?(?:[\w:<>]+\s+for\s+)?(\w+)", ml[k])
                name = "impl " + (mm.group(1) if mm else name)
            a = k
            while a > 0 and (lines[a - 1].lstrip().startswith("///") or lines[a - 1].lstrip().startswith("#[")):
                a -= 1
            d, j, seen = 0, k, False
            while j < len(ml):
                for ch in ml[j]:
                    if ch == "{":
                        d += 1
                        seen = True
                    elif ch == "}":
                        d -= 1
                if (seen and d == 0) or (not seen and ml[j].rstrip().endswith(";")):
                    break
                j += 1
            out.append((name, a, j, kind))
            k = j + 1
            continue
        depth += ml[k].count("{") - ml[k].count("}")
        k += 1
    return out


def widen(body, kind):
    body = list(body)
    first = next(i for i, ln in enumerate(body) if HEAD_RE.match(ln.strip() and re.sub(r"^\s+", "", ln)))
    if not re.match(r"^pub", body[first]) and kind != "impl":
        body[first] = "pub(super) " + body[first]
    if kind == "struct" and body[first].rstrip().endswith("{"):
        for i in range(first + 1, len(body) - 1):
            if re.match(r"^    [a-z_]\w*\s*:", body[i]):
                body[i] = "    pub(super) " + body[i][4:]
    if kind == "impl" and not re.match(r"^impl\s*(?:<[^>]*>\s*)?[\w:<>]+\s+for\s", body[first]):
        for i in range(first + 1, len(body) - 1):
            if re.match(r"^    (?:(?:async|const|unsafe)\s+)*fn\s", body[i]) and not body[i].lstrip().startswith("pub"):
                body[i] = "    pub(super) " + body[i][4:]
    return body


def main(argv):
    if len(argv) < 3 or argv[1] in ("-h", "--help"):
        print(__doc__)
        return 0 if argv[1:2] in (["-h"], ["--help"]) else 2
    os.chdir(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], universal_newlines=True).strip())
    target = os.path.relpath(os.path.abspath(argv[1]), os.getcwd())
    if not (target.startswith(ENGINE_DIR) and target.endswith(".rs") and "/" not in target[len(ENGINE_DIR):]):
        die("the target must be a file directly under " + ENGINE_DIR)
    stem = os.path.basename(target)[:-3]
    if subprocess.check_output(["git", "status", "--porcelain"], universal_newlines=True).strip():
        die("the working tree is not clean")
    src = open(ENGINE).read()
    lines = src.split("\n")
    found = items(src)
    chunks, cut = [], set()
    for name in argv[2:]:
        hits = [f for f in found if f[0] == name]
        if not hits:
            die("%s is not a top-level item of %s" % (name, ENGINE))
        for _, a, b, kind in hits:
            body = widen(lines[a:b + 1], kind)
            chunks.append((a, name, body))
            cut.update(range(a, b + 1))
            if b + 1 < len(lines) and lines[b + 1].strip() == "" and a > 0 and lines[a - 1].strip() == "":
                cut.add(b + 1)
    chunks.sort()
    new = [ln for k, ln in enumerate(lines) if k not in cut]
    nl = new
    mods = [k for k, ln in enumerate(nl) if re.match(r"^mod \w+;", ln)]
    at = mods[-1] if mods else max(k for k, ln in enumerate(nl) if ln.startswith("use "))
    nl[at + 1:at + 1] = ["mod %s;" % stem, "pub use %s::*;" % stem]
    open(ENGINE, "w").write("\n".join(nl))
    text = "use super::*;\n\n" + "\n\n".join("\n".join(b) for _, _, b in chunks) + "\n"
    if os.path.exists(target):
        die("%s exists already" % target)
    open(target, "w").write(text)
    for a, name, body in chunks:
        print("moved %s (%d lines) -> %s" % (name, len(body), target))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
