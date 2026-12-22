# ZWO vendor libraries (bundled in the package, ADR 0043)

ZWO's closed-source SDK libraries ship unmodified in the package `skyctl-driver-zwo` (ADR 0090; arm64 and amd64 only, built by `scripts/build-driver-debs.py`) in `/opt/skyctl/lib/`, a private folder
that is not in the system library path (no `ldconfig`), so they never clash with a distro `libasi`. The drivers open them with `dlopen` at
run time; search order: `SKYCTL_ASI_LIB` / `SKYCTL_EFW_LIB` / `SKYCTL_EAF_LIB` / `SKYCTL_CAA_LIB` first, then the bundled copy (`lib/` next to the
binary, then `/opt/skyctl/lib`), then the system names.

**The binaries are not in this repository** (and not in Git LFS). `../sdk-manifest.json` lists every file: vendor, SDK version, architecture,
installed name, release asset name, size, sha256, where the vendor publishes it, licence. The files are assets of one GitHub release
(`vendor-sdks-2026-12`, a pre-release with no source changes); `scripts/fetch-vendor-sdks.sh` downloads them into `vendor/.cache/` (ignored by
the repository) and verifies every sha256, failing loudly on a mismatch. `scripts/build-deb.sh` calls it; CI caches the folder keyed on the
manifest's hash. What is in this folder: the licence text (shipped in the package), the four headers the declarations in the Rust drivers are
compared with, and this file.

| Library | SDK version | ZWO's file (arm64: `lib/armv8`, amd64: `lib/x64`) | Needs at run time |
|---|---|---|---|
| `libASICamera2.so` (cameras) | 1.42 | `libASICamera2.so.1.42` | libusb-1.0-0, libstdc++6, libgcc-s1, libc |
| `libEFWFilter.so` (filter wheel) | 1.8.6 | `libEFWFilter.so.1.8.6` | libstdc++6, libgcc-s1, libc (libudev1 is opened by the app first) |
| `libEAFFocuser.so` (focuser) | 1.8.5 | `libEAFFocuser.so.1.8.5` | libstdc++6, libgcc-s1, libc (libudev1 is opened by the app first) |
| `libCAA.so` (camera angle adjuster, rotator) | 1.6.1 | `libCAA.so.1.6.1` | libstdc++6, libgcc-s1, libc (libudev1 is opened by the app first) |

Not shipped on purpose: the static `.a` files, the x86/armv7/macOS builds, and the Bluetooth helpers that ZWO's x64 EAF folder adds
(`libsdbus-c++.so.2`, `libWrapperSdbus.so`): SkyCtl talks to the EAF over USB only.

## Source and licence

- Camera SDK: ZWO "ASI Camera SDK" for Linux and macOS, `ASI_linux_mac_SDK_V1.42`, from <https://www.zwoastro.com/software/> (Developers, SDK).
- Filter wheel SDK: `EFW_Linux_macOS_SDK_V1.8.6.tar.bz2`, same page.
- Focuser SDK: `EAF_Linux_macOS_SDK_V1.8.5.tar.bz2`, same page.
- Rotator SDK: `CAA_Linux_macOS_SDK_V1.6.1.tar.bz2`, same page (`lib/x64` and `lib/armv8`; the header is `CAA_API.h`; the SDK's `caa.rules` is a udev rule for `03c3:1f20`, which the package's own rule already covers).
- All four `license.txt` files are identical: an MIT licence, "Copyright (c) 2015, ZWO Company", "Permission is hereby granted, free of
  charge, ... to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software ... subject to the following
  conditions: The above copyright notice and this permission notice shall be included in all copies". The text is `LICENSE-ZWO-SDK.txt`,
  installed to `/usr/share/doc/skyctl/`.

## Updating

`scripts/update-vendor-sdks.sh --asi <dir|tarball> --efw <dir|tarball> --eaf <dir|tarball> [--caa <dir|tarball>] [--poa-fw ...]` picks out the arm64 and amd64
libraries, rewrites `../sdk-manifest.json`, refreshes the licence and headers, collects the assets and prints the `gh release create` command
that the owner runs (the script uploads nothing). Then edit the versions in this table and `docs/reference/hardware.md`, and see ADR 0043.
