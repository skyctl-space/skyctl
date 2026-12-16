#!/usr/bin/env python3
"""The work of scripts/check-move.sh: prove that a change only MOVED code of the engine (plan stage 1, N2; ADR 0068).

    scripts/check-move.sh <base> [--body]

Compares crates/server/src/engine.rs and every .rs file under crates/server/src/engine/ at <base> (a git ref) with the working tree. Each side
becomes a multiset of lines: whitespace trimmed and collapsed, blank lines dropped, comments KEPT. The two multisets must be equal, except:

  * `use` and `pub use` statements (also over several lines) and `mod x;` lines, which a move adds and changes;
  * a visibility prefix at the start of a line (`pub`, `pub(super)`, `pub(crate)`, `pub(in ..)`): `fn x` and `pub(super) fn x` are the same line;
  * the wrappers of a moved block: `impl Engine {`, `mod x {` and `}` lines. Lone `}` lines are not compared one by one; their number may change
    by exactly the number of wrapper lines that came or went (so a `}` cannot be swallowed without a wrapper to pay for it).

It also names any `std::fs::write` and `thread::sleep` that appears more often than before. It exits 1 and prints the lines that differ (with file
and line), 0 when the change is a pure move, 2 on a usage error.

`--body` is for the pull requests that turn the arms of `handle()` into functions (plan Track C, PR 15 to 17): besides the above, the lines that
make a function header (`fn cmd_x(..) -> Reply {`, its continuation lines) and a match-arm head (`Command::X { .. } => {`, `=> self.cmd_x(..),`) are
ignored on both sides: only `fn cmd_<name>(` (with its continuation lines) and an arm head of the form `Command::X { .. } => {` or
`Command::X { .. } => self.cmd_x(..),`; any other `fn` or `Command::` line is compared like every other line, so a one-line arm that was edited is
caught. The lone `}` rule of the plain mode holds too (a moved arm's closing brace is paid for by its function's). Everything else, the lines of
each arm's body, must still be equal.
"""
import collections
import os
import re
import subprocess
import sys

ROOTS = ("crates/server/src/engine.rs", "crates/server/src/engine/")
NEEDLES = ("std::fs::write", "thread::sleep")
VIS_RE = re.compile(r"^pub(\([^)]*\))?\s+")
WRAP_OPEN_RE = re.compile(r"^(impl Engine\b[^{]*\{|(?:#\[[^\]]*\]\s*)*mod \w+\s*\{)$")
# body mode (PR 15, tightened): only the header of a `fn cmd_x(` and the two forms of an arm head are ignored, nothing else that starts with `fn` or `Command::`
FN_HEAD_RE = re.compile(r"^fn cmd_\w+\(")
ARM_RE = re.compile(r"^Command::[\w:]+(?: \{[^{}]*\})? => (?:\{|self\.cmd_\w+\([^()]*\),)$")


def norm(line):
    return " ".join(line.split())


def normalised(text, body):
    """[(lineno, text)] of the kept lines, and the number of wrapper-open lines and lone `}` lines."""
    out = []
    wraps = closes = 0
    skip_until_semicolon = False
    skip_sig = False
    for no, raw in enumerate(text.split("\n"), 1):
        s = norm(raw)
        if not s:
            continue
        s = VIS_RE.sub("", s)
        if skip_until_semicolon:
            if s.endswith(";"):
                skip_until_semicolon = False
            continue
        if re.match(r"^use\s", s):
            skip_until_semicolon = not s.endswith(";")
            continue
        if re.match(r"^mod \w+;$", s):
            continue
        if WRAP_OPEN_RE.match(s):
            wraps += 1
            continue
        if s == "}":
            closes += 1
            continue
        if body:
            if skip_sig:
                if s.endswith("{") or s.endswith(";"):
                    skip_sig = False
                continue
            if FN_HEAD_RE.match(s):
                skip_sig = not (s.endswith("{") or s.endswith(";"))
                continue
            if ARM_RE.match(s):
                continue
        out.append((no, s))
    return out, wraps, closes


def git(*args, check=True):
    return subprocess.run(("git",) + args, check=check, stdout=subprocess.PIPE, stderr=subprocess.PIPE, universal_newlines=True).stdout


def base_files(base):
    names = git("ls-tree", "-r", "--name-only", base, "--", *ROOTS).split("\n")
    return sorted(n for n in names if n.endswith(".rs"))


def head_files():
    found = []
    for r in ROOTS:
        if os.path.isfile(r):
            found.append(r)
        for d, _, fs in os.walk(r):
            found.extend(os.path.join(d, f).replace(os.sep, "/") for f in fs if f.endswith(".rs"))
    return sorted(set(found))


def collect(files, reader, body):
    items, wraps, closes = [], 0, 0
    for p in files:
        got, w, c = normalised(reader(p), body)
        items.extend((p, no, s) for no, s in got)
        wraps += w
        closes += c
    return items, wraps, closes


def main(argv):
    args = [a for a in argv[1:] if a != "--body"]
    body = "--body" in argv[1:]
    if len(args) != 1 or args[0] in ("-h", "--help"):
        print(__doc__)
        return 0 if args[:1] in (["-h"], ["--help"]) else 2
    base = args[0]
    try:
        root = git("rev-parse", "--show-toplevel").strip()
        os.chdir(root)
        git("rev-parse", "--verify", base + "^{commit}")
    except subprocess.CalledProcessError as e:
        print("check-move: cannot use %r: %s" % (base, e.stderr.strip() or "not a commit"), file=sys.stderr)
        return 2

    def read_base(p):
        return git("show", "%s:%s" % (base, p))

    def read_head(p):
        with open(p, errors="replace") as f:
            return f.read()

    b_items, b_wraps, b_closes = collect(base_files(base), read_base, body)
    h_items, h_wraps, h_closes = collect(head_files(), read_head, body)
    cb = collections.Counter(s for _, _, s in b_items)
    ch = collections.Counter(s for _, _, s in h_items)

    bad = []  # (kind, file, line, text)
    # lines only in base (removed or changed): the ones beyond what HEAD still has
    seen = collections.Counter()
    for p, no, s in b_items:
        seen[s] += 1
        if seen[s] > ch[s]:
            bad.append(("removed", p, no, s))
    seen = collections.Counter()
    for p, no, s in h_items:
        seen[s] += 1
        if seen[s] > cb[s]:
            bad.append(("added", p, no, s))

    notes = []
    dw, dc = h_wraps - b_wraps, h_closes - b_closes
    if dw != dc:  # in body mode too: an arm's `}` is paid for by its function's `}`
        notes.append("braces: %+d wrapper line(s) (impl Engine { / mod x {) but %+d lone `}` line(s); they must change together" % (dw, dc))
    for n in NEEDLES:
        a = sum(s.count(n) for _, _, s in b_items)
        b = sum(s.count(n) for _, _, s in h_items)
        if b > a:
            notes.append("`%s` appears %d time(s) now, %d at the base: a move adds none" % (n, b, a))

    if not bad and not notes:
        print("check-move: OK. %d code lines in %d files at %s, %d in %d files now: the same lines%s." % (
            len(b_items), len(base_files(base)), base, len(h_items), len(head_files()), " (body mode)" if body else ""))
        return 0
    print("check-move: FAILED against %s: this is not a pure move." % base)
    for kind, p, no, s in bad[:200]:
        print("  %-7s %s:%d: %s" % (kind, p, no, s))
    if len(bad) > 200:
        print("  ... and %d more" % (len(bad) - 200))
    for n in notes:
        print("  " + n)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
