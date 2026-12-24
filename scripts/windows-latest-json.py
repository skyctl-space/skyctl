#!/usr/bin/env python3
"""Writes the latest.json the Windows app's updater reads (Tauri's static format).
   windows-latest-json.py <version> <installer .sig file> <download url of the installer> <output file>"""
import datetime
import json
import sys

version, sig_file, url, out = sys.argv[1:]
with open(sig_file, encoding="utf-8") as f:
    signature = f.read().strip()
with open(out, "w", encoding="utf-8") as f:
    json.dump({"version": version, "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
               "notes": "SkyCtl " + version + " for Windows (experimental)",
               "platforms": {"windows-x86_64": {"signature": signature, "url": url}}}, f, indent=1)
    f.write("\n")
