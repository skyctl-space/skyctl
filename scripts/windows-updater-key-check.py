#!/usr/bin/env python3
"""Fails unless the updater signature was made by the key whose public half is built into the app (both public, minisign, base64 as Tauri writes them).
   windows-updater-key-check.py <public key> <installer .sig file>"""
import base64
import sys


def key_id(text):
    # line 2 of the minisign file: 2 bytes of algorithm, 8 of key id, then the key or signature
    return base64.b64decode(base64.b64decode(text.strip()).decode().splitlines()[1])[2:10]


pub, sig_file = sys.argv[1:]
with open(sig_file, encoding="utf-8") as f:
    sig = f.read()
if key_id(pub) != key_id(sig):
    sys.exit("the installer is signed with another key than SKYCTL_UPDATER_PUBKEY: nothing is published (docs/project/windows-app.md)")
print("the update signature matches the public key")
