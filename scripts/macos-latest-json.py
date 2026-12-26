#!/usr/bin/env python3
"""Writes the latest-macos.json the macOS app's updater reads (Tauri's static format).
   macos-latest-json.py <version> <app archive .sig file> <download url of the .app.tar.gz> <output file>"""
import datetime
import json
import sys

version, sig_file, url, out = sys.argv[1:]
with open(sig_file, encoding="utf-8") as f:
    signature = f.read().strip()
with open(out, "w", encoding="utf-8") as f:
    json.dump({"version": version, "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
               "notes": "SkyCtl " + version + " for macOS (experimental)",
               "platforms": {"darwin-aarch64": {"signature": signature, "url": url}}}, f, indent=1)
    f.write("\n")
