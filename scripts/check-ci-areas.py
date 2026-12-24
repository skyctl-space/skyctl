#!/usr/bin/env python3
"""The fast gate runs only the deep-sky browser tests for a change under web/src/deepsky, except for the modules the solar screen imports
(`sharedpat` in scripts/ci-scope.sh). This walks the imports from web/src/App.tsx and fails when such a module is not in that list."""
import os
import re
import sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
src = os.path.join(root, 'web', 'src')
# a value import or re-export, or a lazy import(); `import type` is erased from the build
IMPORT = re.compile(r"""(?:^(?:import|export)\b(?! type)[^'"]*?from\s+|^import\s+|import\()'(\.[^']*)'""", re.M)


def resolve(base, spec):
    path = os.path.normpath(os.path.join(os.path.dirname(base), spec))
    for ext in ('', '.ts', '.tsx', '/index.ts', '/index.tsx'):
        if os.path.isfile(path + ext):
            return path + ext


def main():
    seen = {os.path.normpath(os.path.join(src, 'App.tsx'))}
    stack = list(seen)
    while stack:
        f = stack.pop()
        if not f.endswith(('.ts', '.tsx')):
            continue
        with open(f, encoding='utf-8') as fh:
            text = fh.read()
        for m in IMPORT.finditer(text):
            r = resolve(f, m.group(1))
            if r and r not in seen:
                seen.add(r)
                stack.append(r)
    with open(os.path.join(root, 'scripts', 'ci-scope.sh'), encoding='utf-8') as fh:
        pat = re.compile(re.search(r"^sharedpat='(.*)'$", fh.read(), re.M).group(1))
    used = sorted(os.path.relpath(f, root).replace(os.sep, '/') for f in seen)
    missing = [f for f in used if f.startswith('web/src/deepsky/') and f.endswith(('.ts', '.tsx')) and not pat.search(f)]
    for f in missing:
        print(f'FAIL: the solar screen imports {f}; add it to sharedpat in scripts/ci-scope.sh')
    return 1 if missing else 0


sys.exit(main())
