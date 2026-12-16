#!/usr/bin/env python3
"""Turns arms of `Engine::handle()` into functions (plan stage 1, Track C, PR 15 to 17; ADR 0068). NOT a pure move, but the bodies do not change.

    scripts/refactor/arms_to_fns.py <file-stem> <Variant> [<Variant> ...]

For each named variant: the arm `Command::X { a, b } => { BODY }` in crates/server/src/engine.rs is cut out and BODY (indented 8 columns less; a line
with fewer than 16 columns is left as it is) becomes `pub(super) fn cmd_x(&mut self, a: TypeA, b: TypeB) -> Reply { BODY }` in the `impl Engine` block
at the end of crates/server/src/engine/<file-stem>.rs (created, with `use super::*;`, when it is not there; `mod <file-stem>;` is added to engine.rs).
The arm becomes the router `Command::X { a, b } => self.cmd_x(a, b),`. The field types come from the `Command` enum (engine/command.rs).
A variant whose arm is not a plain `=> {` block that closes at 12 columns is refused: it stays in handle().
Prove the result with `scripts/check-move.sh <base> --body`. Needs python3 (standard library only).
"""
import re
import sys

ENGINE = "crates/server/src/engine.rs"
COMMAND = "crates/server/src/engine/command.rs"


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def field_types(variant):
    src = open(COMMAND).read()
    m = re.search(r"^    %s(?: \{ (.*) \})?,$" % variant, src, re.M)
    if not m:
        raise SystemExit("no one-line variant %s in command.rs" % variant)
    if not m.group(1):
        return []
    out, depth, cur = [], 0, ""
    for ch in m.group(1):
        if ch in "<([":
            depth += 1
        elif ch in ">)]":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return [tuple(p.split(": ", 1)) for p in out]


def main():
    stem, variants = sys.argv[1], sys.argv[2:]
    lines = open(ENGINE).read().split("\n")
    funcs = []
    for v in variants:
        start = next((i for i, l in enumerate(lines) if re.match(r"^            Command::%s\b.* => \{$" % v, l)), None)
        if start is None:
            raise SystemExit("no block arm for %s" % v)
        end = next(i for i in range(start + 1, len(lines)) if lines[i] == "            }")
        body = lines[start + 1:end]
        pat = re.match(r"^            Command::%s(?: \{ (.*) \})? => \{$" % v, lines[start])
        if not pat:
            raise SystemExit("arm head of %s is not a plain pattern: %s" % (v, lines[start]))
        names = [n.strip() for n in pat.group(1).split(",")] if pat.group(1) else []
        types = field_types(v)
        if [t[0] for t in types] != names:
            raise SystemExit("%s: pattern fields %s differ from the enum's %s" % (v, names, types))
        fn = "cmd_" + snake(v)
        params = "".join(", %s: %s" % t for t in types)
        out = ["    pub(super) fn %s(&mut self%s) -> Reply {" % (fn, params)]
        for b in body:
            lead = len(b) - len(b.lstrip(" "))
            out.append(b[8:] if b.strip() and lead >= 16 else b)
        out.append("    }")
        funcs.append(out)
        shown = " { %s }" % ", ".join(names) if names else ""
        lines[start:end + 1] = ["            Command::%s%s => self.%s(%s)," % (v, shown, fn, ", ".join(names))]
    path = "crates/server/src/engine/%s.rs" % stem
    try:
        text = open(path).read().rstrip("\n").split("\n")
        assert text[-1] == "}"
        text = text[:-1]
    except FileNotFoundError:
        text = ["use super::*;", "", "impl Engine {"]
        mods = [i for i, l in enumerate(lines) if re.match(r"^mod \w+;", l)]
        lines.insert(mods[-1] + 1, "mod %s;" % stem)
    for f in funcs:
        text += f
    text.append("}")
    open(path, "w").write("\n".join(text) + "\n")
    open(ENGINE, "w").write("\n".join(lines))


main()
