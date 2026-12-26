#!/usr/bin/env python3
"""The makers' Windows libraries for the installer (desktop/shell/vendor-dlls.json), with their licence texts.

Usage: fetch-windows-vendor-dlls.py <lib folder> <notices folder>

Each file comes from the project's vendor release when it is there (assets named windows-x64-<file>), else from the maker's own download
(a zip, or a zip in a zip; an empty path: the download is the file). Only a file with the manifest's sha256 is written.
"""
import hashlib
import http.client
import io
import json
import pathlib
import shutil
import sys
import time
import urllib.error
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPO = "skyctl-space/skyctl"


def get(url):
    """The bytes at url. A maker's server may drop a long download (ToupTek's SDK is 300 MB): tried 4 times. A refusal (404) is not retried."""
    for attempt in range(1, 5):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "skyctl-build"}), timeout=600) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code < 500 or attempt == 4:
                raise
        except (OSError, http.client.HTTPException):
            if attempt == 4:
                raise
        print(f"{url}: attempt {attempt} failed, trying again", file=sys.stderr)
        time.sleep(20 * attempt)


def main(lib, notices):
    manifest = json.loads((ROOT / "desktop/shell/vendor-dlls.json").read_text())
    lib, notices = pathlib.Path(lib), pathlib.Path(notices)
    lib.mkdir(parents=True, exist_ok=True)
    notices.mkdir(parents=True, exist_ok=True)
    downloads = {}

    def download(url):
        if url not in downloads:
            downloads[url] = get(url)
        return downloads[url]

    for f in manifest["files"]:
        try:
            data = get(f"https://github.com/{REPO}/releases/download/{manifest['release']}/windows-x64-{f['file']}")
            where = "the vendor release"
        except OSError:
            data = download(f["url"])
            for member in f["path"]:
                data = zipfile.ZipFile(io.BytesIO(data)).read(member)
            where = "the maker's download"
        found = hashlib.sha256(data).hexdigest()
        if found != f["sha256"]:
            sys.exit(f"{f['file']}: sha256 {found}, expected {f['sha256']} ({f['version']}, from {where}): not used")
        (lib / f["file"]).write_bytes(data)
        print(f"{f['file']} ({f['version']}) from {where}")
        if "licence" in f:
            text = zipfile.ZipFile(io.BytesIO(download(f["url"]))).read(f["licence"])
            (notices / f["licence_as"]).write_bytes(text)
    shutil.copy(ROOT / "vendor/zwo/LICENSE-ZWO-SDK.txt", notices / "LICENSE-ZWO-SDK.txt")
    for vendor, name in (("toupcam", "NOTICE-TOUPTEK-SDK.txt"), ("qhy", "NOTICE-QHY-SDK.txt")):
        shutil.copy(ROOT / "vendor" / vendor / name, notices / name)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
