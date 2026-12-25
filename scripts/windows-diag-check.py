#!/usr/bin/env python3
"""Checks a diagnostics zip of the Windows build (scripts/windows-app-check.sh, windows-start-check.sh).

    windows-diag-check.py <zip> --has name ... --contains name=text ... --absent text ...
"""
import argparse
import sys
import zipfile

p = argparse.ArgumentParser()
p.add_argument("zip")
p.add_argument("--has", nargs="*", default=[])
p.add_argument("--contains", nargs="*", default=[])
p.add_argument("--absent", nargs="*", default=[])
a = p.parse_args()
with zipfile.ZipFile(a.zip) as z:
    files = {n: z.read(n).decode("utf-8", "replace") for n in z.namelist()}
print("  " + " ".join(sorted(files)))
bad = [f"not in the zip: {n}" for n in a.has if n not in files]
for pair in a.contains:
    name, _, text = pair.partition("=")
    # a name ending in / means any file below it
    found = [t for n, t in files.items() if n == name or (name.endswith("/") and n.startswith(name))]
    if not any(text in t for t in found):
        bad.append(f"{name} does not say {text!r}: {found[0][-1500:] if found else '(missing)'}")
bad += [f"{t!r} is in {n}" for t in a.absent if t for n, body in files.items() if t.lower() in body.lower()]
if bad:
    sys.exit("\n".join(bad))
