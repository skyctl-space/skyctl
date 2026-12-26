#!/usr/bin/env python3
"""The makers' macOS libraries (and libusb) for the app, from vendor/macos-libs.json, with their licence texts.

Usage: fetch-macos-vendor-libs.py <lib folder> <notices folder>

<lib folder> is the `lib` folder beside skyctl-server, where the server looks first. It gets the libraries, `qhy-firmware/` and the
`<maker>.sdk-version` files. Every file comes from the project's vendor release (or from the folder named by SKYCTL_MAC_VENDOR_DIR, holding
files named as the release's assets), and only a file with the manifest's sha256 is used. Downloads are kept in vendor/.cache/.
"""
import hashlib
import io
import json
import os
import pathlib
import shutil
import sys
import tarfile
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent


def get(url):
    for attempt in range(1, 5):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "skyctl-build"}), timeout=600) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code < 500 or attempt == 4:
                raise
        except OSError:
            if attempt == 4:
                raise
        print(f"{url}: attempt {attempt} failed, trying again", file=sys.stderr)
        time.sleep(10 * attempt)


def asset(manifest, entry):
    """The bytes of an asset, verified."""
    name, want = entry["asset"], entry["sha256"]
    cache = ROOT / "vendor/.cache" / manifest["release"] / "macos" / name
    local = os.environ.get("SKYCTL_MAC_VENDOR_DIR")
    if local:
        data = (pathlib.Path(local) / name).read_bytes()
    elif cache.is_file() and hashlib.sha256(cache.read_bytes()).hexdigest() == want:
        return cache.read_bytes()
    else:
        data = get(f"https://github.com/{manifest['repo']}/releases/download/{manifest['release']}/{name}")
    found = hashlib.sha256(data).hexdigest()
    if found != want:
        sys.exit(f"{name}: sha256 {found}, expected {want}: not used")
    cache.parent.mkdir(parents=True, exist_ok=True)
    cache.write_bytes(data)
    return data


def main(lib, notices):
    manifest = json.loads((ROOT / "vendor/macos-libs.json").read_text())
    lib, notices = pathlib.Path(lib), pathlib.Path(notices)
    lib.mkdir(parents=True, exist_ok=True)
    notices.mkdir(parents=True, exist_ok=True)
    for f in manifest["files"]:
        (lib / f["file"]).write_bytes(asset(manifest, f))
        os.chmod(lib / f["file"], 0o755)
        if "sdk_slug" in f:
            (lib / f"{f['sdk_slug']}.sdk-version").write_text(f["version"] + "\n")
        print(f"{f['file']} ({f['vendor']} {f['version']})", file=sys.stderr)
    firmware = lib / "qhy-firmware"
    firmware.mkdir(exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(asset(manifest, manifest["qhy_firmware"]))) as tar:
        for member in tar.getmembers():
            # plain files with plain names only
            if not member.isfile() or "/" in member.name or member.name.startswith("."):
                sys.exit(f"qhy firmware: unexpected entry {member.name!r}")
            (firmware / member.name).write_bytes(tar.extractfile(member).read())
    for source, name in (
        ("vendor/zwo/LICENSE-ZWO-SDK.txt", "LICENSE-ZWO-SDK.txt"),
        ("packaging/licenses/PlayerOne-SDK-LICENSE.txt", "PlayerOne-Camera-SDK-LICENSE.txt"),
        ("vendor/playerone/LICENSE-PLAYERONE-SDK.txt", "PlayerOne-FilterWheel-SDK-LICENSE.txt"),
        ("vendor/toupcam/NOTICE-TOUPTEK-SDK.txt", "NOTICE-TOUPTEK-SDK.txt"),
        ("vendor/qhy/NOTICE-QHY-SDK.txt", "NOTICE-QHY-SDK.txt"),
        ("vendor/svbony/NOTICE-SVBONY-SDK.txt", "NOTICE-SVBONY-SDK.txt"),
        ("vendor/libusb/NOTICE-LIBUSB.txt", "NOTICE-LIBUSB.txt"),
        ("vendor/libusb/COPYING", "COPYING-LIBUSB.txt"),
    ):
        shutil.copy(ROOT / source, notices / name)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
