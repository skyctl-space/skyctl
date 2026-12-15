"""A small Rust source scanner for the engine-split tools (standard library only).

`mask(src)` returns the source with the inside of comments, strings and character literals blanked (same length, newlines kept), so that braces can
be counted without a parser. `engine_impl_fns(src)` lists the functions of the top-level `impl Engine { }` blocks with their line spans.
"""
import re

FN_RE = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?(?:(?:async|const|unsafe)[ \t]+)*fn[ \t]+(\w+)")
IMPL_RE = re.compile(r"^impl[ \t]+Engine[ \t]*\{")


def mask(src):
    out = list(src)
    n = len(src)
    i = 0

    def blank(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        c = src[i]
        if c == "/" and src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif c == "/" and src.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if src.startswith("/*", j):
                    depth += 1
                    j += 2
                elif src.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif c in "rb" and re.match(r"b?r#*\"", src[i:i + 40]) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            m = re.match(r"b?r(#*)\"", src[i:i + 40])
            close = '"' + m.group(1)
            j = src.find(close, i + m.end())
            j = n if j < 0 else j + len(close)
            blank(i, j)
            i = j
        elif c == '"' or (c == "b" and src.startswith('b"', i) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_"))):
            j = i + (2 if c == "b" else 1)
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            j = min(n, j + 1)
            blank(i, j)
            i = j
        elif c == "'":
            # a character literal ('x', '\n', '\u{1F600}') or a lifetime ('a)
            if i + 1 < n and src[i + 1] == "\\":
                j = src.find("'", i + 2)
                j = n if j < 0 else j + 1
                blank(i, j)
                i = j
            elif i + 2 < n and src[i + 2] == "'" and src[i + 1] != "'":
                blank(i, i + 3)
                i += 3
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


def engine_impl_fns(src):
    """[(name, first_line, last_line)] (1-based, inclusive) of the functions directly inside a top-level `impl Engine {`, attributes and `///`
    lines above a function included in its span."""
    masked = mask(src)
    lines = src.split("\n")
    mlines = masked.split("\n")
    # absolute offset of each line start
    starts = []
    pos = 0
    for ln in mlines:
        starts.append(pos)
        pos += len(ln) + 1
    found = []
    depth = 0
    impl_depth = None
    li = 0
    while li < len(mlines):
        ml = mlines[li]
        if impl_depth is None and depth == 0 and IMPL_RE.match(ml):
            impl_depth = depth
        m = FN_RE.match(ml) if impl_depth is not None and depth == impl_depth + 1 else None
        if m:
            # the body starts at the first `{` after the header
            p = masked.find("{", starts[li] + m.end())
            semi = masked.find(";", starts[li] + m.end())
            if p < 0 or (0 <= semi < p):
                li += 1
                continue
            d, q = 0, p
            while q < len(masked):
                ch = masked[q]
                if ch == "{":
                    d += 1
                elif ch == "}":
                    d -= 1
                    if d == 0:
                        break
                q += 1
            end_line = masked.count("\n", 0, q)  # 0-based
            first = li
            while first > 0 and re.match(r"^\s*(///|#\[|#!\[)", lines[first - 1]):
                first -= 1
            found.append((m.group(1), first + 1, end_line + 1))
            # skip the body, and keep the brace depth in step
            li = end_line + 1
            continue
        depth += ml.count("{") - ml.count("}")
        if impl_depth is not None and depth <= impl_depth:
            impl_depth = None
        li += 1
    return found
