# 0043. Bundle ZWO's SDK libraries in the package

- Status: Accepted (loader, package and fetch tooling tested without hardware; the ASI462MM ran with SDK 1.42 on a Pi 5 on 2026-12-11)
- Date: 2026-12-11

## Context

ZWO's camera library (`libASICamera2`) came from the distribution's `libasi` package: in Debian *non-free* and Ubuntu *multiverse*,
off by default, so a new user of an x86-64 computer had to find the section, enable it and install the package by hand (a source of
install pain, [ADR 0014](0014-zwo-asi-cameras.md)). Worse, the distribution's copy is old: `libasi` 1.27 (December 2022) **does not know the
ASI462MM** (USB `03c3:462c`): its `libASICamera2` lists the USB device and skips it, 0 cameras. ZWO's current SDK 1.42 lists 1 camera and the
camera runs in the app (8-bit, 64 fps full frame, 127 fps half region, 143 fps quarter region at 7 ms on a Pi 5, USB 3).

## Decision

- The `.deb` ships ZWO's libraries, **arm64 and amd64 only**: `libASICamera2.so` (SDK 1.42), `libEFWFilter.so` (1.8.6), `libEAFFocuser.so` (1.8.5), unmodified,
  in `/opt/rustflare/lib/`: a private folder, not in the system library path, no `ldconfig`, so they never clash with a distribution's
  `libasi`. ZWO's licence (MIT, "Copyright (c) 2015, ZWO Company"; the three SDKs carry the identical text) allows redistribution if the notice
  is kept: it is installed as `/usr/share/doc/rustflare/LICENSE-ZWO-SDK.txt`.
- Only what the app uses: no static libraries, no other CPU architectures, no macOS builds, and not the Bluetooth helpers (`libsdbus-c++`,
  `libWrapperSdbus`) that ZWO's x64 EAF folder adds (the app drives the EAF over USB).
- **Search order** (`rustflare_core::vendorlib`, used by the ASI, EFW and EAF loaders): the environment override (`RUSTFLARE_ASI_LIB`,
  `RUSTFLARE_EFW_LIB`, `RUSTFLARE_EAF_LIB`: a full path, always first), then the bundled copy (`lib/` next to the running binary, then the
  fixed `/opt/rustflare/lib`), then the plain names left to the system loader. A build without the files (a developer build, another
  architecture) falls through to the system and, failing that, says to install `libasi`. The log and `rustflare-server --diag-cameras` say which
  file was loaded, its version and whether it is the bundled copy.
- The package depends on `libusb-1.0-0`, `libudev1`, `libstdc++6` and `libgcc-s1` (what the libraries need, found with `readelf`/`objdump -p`);
  `libasi` is no longer *Recommends*, and the postinst no longer prints the multiverse/non-free steps. The udev rules and the usbfs setting stay.
- The EFW declarations in `crates/filterwheel/src/efw.rs` were compared with the vendored `EFW_filter.h` (`struct EFW_INFO {int ID; char Name[64]; int slotNum;}`
  and the function signatures): they match.

## Where the binaries live: a release, not the repository

The libraries are about 11 MB in all. They are **not committed** (not to Git, not to Git LFS: its free bandwidth would be used up by about twelve
checkouts per CI run). The repository keeps the licence texts, the headers and `vendor/sdk-manifest.json`: per file the vendor, SDK version,
architecture, installed name, asset name, size, sha256, source (where the vendor publishes it) and licence. The files are assets of ONE GitHub
pre-release of `ddompe/rustflare` named in the manifest (`release_tag`, now `vendor-sdks-2026-12`; one asset per library and architecture, such as
`zwo-arm64-libASICamera2.so`).

- `scripts/fetch-vendor-sdks.sh [--arch arm64|amd64|all]` downloads the assets (curl, or `gh` as a fallback; a public repository needs no login)
  into `vendor/.cache/<tag>/<arch>/`, verifies every sha256 and fails loudly on a mismatch (exit 1); exit 3 means the release or an asset does not
  exist. It skips what is already verified. `RUSTFLARE_VENDOR_DIR` takes the assets from a local folder instead.
- `scripts/build-deb.sh` calls it and stages the files for `cargo deb`. CI caches `vendor/.cache` keyed on the manifest's hash.
- **Opt-out for a pull request only.** While the release does not exist (the pull request that adds it), the package jobs set
  `RUSTFLARE_VENDOR_OPTIONAL=1` on `pull_request` events: the package is then built without the libraries (with a `NOT-BUNDLED.txt` in the folder), the checks
  that need the libraries are skipped with a CI warning, and everything else runs. On `main` and on tags the flag is not set: a missing or damaged
  vendor file fails the build. Once the release exists the opt-out is never taken.
- **Updating:** download the vendors' SDKs, run `scripts/update-vendor-sdks.sh --asi ... --efw ... --eaf ... [--poa-fw ...]` (it picks out the
  arm64 and amd64 libraries, rewrites the manifest and the licence/headers, collects the assets and **prints** the `gh release create vendor-sdks-YYYY-MM ...`
  command; it uploads nothing). The owner reviews the diff, runs the command, and the pull request that carries the new manifest builds against the new release.
  Then update the version table in `vendor/zwo/README.md` and `docs/reference/hardware.md`, and compare the declarations in the drivers with the headers in `vendor/zwo/include/`.

## Other vendors (checked 2026-12-11)

- **Player One** (camera SDK 3.11.0, filter wheel SDK 1.2.3): both `license.txt` say "You can use our company's products and this SDK to develop any
  products without any restrictions" and "The above copyright notice and this permission notice shall be included in all copies": redistribution is
  allowed. The camera library already ships in the package through the `playerone-sdk-sys` crate (SDK 3.7.0, [ADR 0006](0006-playerone-via-vendor-sdk.md));
  moving it to the manifest and to 3.11.0 is a separate step. The filter wheel library (`libPlayerOnePW` 1.2.3, arm64 and amd64, 140 KB) is packaged
  since the driver exists (issue #341, 2026-12-12): `"packaged": true`, installed as `/opt/rustflare/lib/libPlayerOnePW.so`, its licence shipped in
  `/usr/share/doc/rustflare/LICENSE-PLAYERONE-SDK.txt`; `RUSTFLARE_PLAYERONE_WHEEL_LIB` overrides it.
- **ToupTek** (`toupcamsdk`): the SDK has **no licence or terms text** (no `license` file, none in the header or the manual), and the library is 50 to 68 MB
  per architecture. Without a grant it was not redistributed (checked 2026-12-11). **Changed on 2026-12-14: see the addendum below.**

## Consequences

- No install step for ZWO cameras, the EFW or the EAF on a Pi or an x86-64 computer; cameras newer than the distribution's `libasi` work.
- The package grows by about 11 MB (about 4 MB compressed). ZWO's libraries are closed source; we ship the files byte for byte.
- A computer with another architecture gets no ZWO libraries; the app says so and points to `libasi`.
- The EFW and EAF libraries are newer (1.8.6, 1.8.5) than the distribution's: a check on the real wheel and focuser is on the hardware checklist.
- A real release must exist before a tag can be built (`release.yml` does not set the opt-out).

## Addendum: ToupTek (2026-12-14)

ToupTek support answered the owner in writing on 2026-12-14. The gist: **no licence is required to use the ToupTek SDK; if it is integrated in your own
software, include an acknowledgement of the ToupTek SDK in an appropriate section such as About or Acknowledgments, as NINA does, and say which SDK version is
used.** The owner reads this as permission to distribute `libtoupcam` and approved bundling it like the ZWO and Player One libraries. No licence text exists to
ship, so the reply is the only grant; it is recorded in the manifest's `licence` field and in `vendor/toupcam/NOTICE-TOUPTEK-SDK.txt`.

- **Bundled:** `libtoupcam.so` for arm64 and amd64, SDK **60.33015.20261024** (`Toupcam_Version()`, also the header's `Version:` line), unmodified, in
  `/opt/rustflare/lib/`; 50.9 MB and 69.6 MB, so the `.deb` grows by about that much compressed or less. Assets `toupcam-arm64-libtoupcam.so` and
  `toupcam-amd64-libtoupcam.so` are ADDED to the existing release `vendor-sdks-2026-12` (`scripts/update-vendor-sdks.sh --touptek <folder>` prints the
  `gh release upload` command; a new release is not needed). The header is kept in `vendor/toupcam/include/toupcam.h`.
- **Source:** ToupTek's own download page lists its SDK only through a script, which could not be read automatically, so the files come from **INDI's
  `indi-3rdparty` repository** (`libtoupcam/arm64/libtoupcam.bin`, `libtoupcam/x64/libtoupcam.bin`, `libtoupcam/toupcam.h`, commit `8275012`, 2026-10-25, "update
  Touptek & oem lib, version: 60.33015.20261024"), which redistributes ToupTek's library per architecture. The git blob hashes of the files at that commit were
  compared with the downloaded bytes: unmodified. The library needs only glibc (`libc`, `libm`, `libpthread`, `libdl`, `librt`: no libusb or libstdc++ of its own).
- **Search order** as for the others (`rustflare_core::vendorlib`): `RUSTFLARE_TOUPCAM_LIB`, then the bundled copy, then the system names (INDI's `libtoupcam`
  package, `/usr/local/lib`). `rustflare-server --diag-cameras` and the log say which file was loaded, its version and whether it is the bundled copy. The udev rule
  for vendor `0547` and the `usbfs_memory_mb` setting stay as they were (ADR 0038); the setting now also covers vendor `03c3`, because the bundled ZWO libraries bring no rule of their own.
- **The acknowledgement** that ToupTek asks for is satisfied in three places: **More, About** in the app (*ToupTek SDK (libtoupcam), version X, (c) ToupTek, used to
  drive ToupTek and compatible cameras*; the version is the loaded library's own `Toupcam_Version()` and, before it is loaded or when it reports none, the version
  the package ships, read from the manifest compiled into the server: `status.toupcam_sdk`), the package's `/usr/share/doc/rustflare/NOTICE-TOUPTEK-SDK.txt`, and
  `NOTICE.md` in the repository. The loaded version is preferred because a user who points `RUSTFLARE_TOUPCAM_LIB` at another SDK is then told the truth.
- **A pull request that adds assets to an existing release** (this one) builds before the owner has uploaded them. `scripts/fetch-vendor-sdks.sh` with
  `RUSTFLARE_VENDOR_OPTIONAL=1` (pull requests only) now fetches every asset that exists, reports the missing ones and exits 3; `scripts/build-deb.sh` then builds
  the package with what it has and puts a `PARTIAL-BUNDLE.txt` in `/opt/rustflare/lib/` (and `NOT-BUNDLED.txt` only when nothing was fetched); CI skips the
  `libtoupcam` checks with a warning for that case on a pull request. On `main` and tags a missing asset still fails the build. Re-run the pull request's CI after the
  upload so the loaded-from check (`driver toupcam: ToupTek SDK ... loaded from /opt/rustflare/lib/libtoupcam.so (bundled with RustFlare)`) runs.
- Not verified: the library with a real ToupTek camera in the package (`docs/project/hardware-checklist.md`, issue #366). It is the library the trial of 2026-12-10 used
  (SDK 60.32226 then), a newer build.

## Addendum: QHY (2026-12-14)

The owner decided on 2026-12-14 to bundle QHY's `libqhyccd` (SDK 26.07.28, arm64 and amd64) and its camera firmware (111 files, one tar asset per architecture) like the others,
**although QHY states no licence anywhere** (see [ADR 0055](0055-qhy-cameras-filter-wheels-and-focuser.md): INDI and PHD2 redistribute it, INDI's packaging claims CC BY 3.0 without a QHY source; an email to QHY
is drafted and not sent). The manifest entries (vendor `QHY`) say so in their `licence` field and are the removal path. The assets `qhy-<arch>-libqhyccd.so` and `qhy-<arch>-qhy-firmware.tar`
are ADDED to the release `vendor-sdks-2026-12` (`scripts/update-vendor-sdks.sh --qhy <folder>` prints the `gh release upload` command); `scripts/build-deb.sh` unpacks the firmware tar into
`/opt/rustflare/lib/qhy-firmware`; the package also carries `NOTICE-QHY-SDK.txt`. RustFlare ships no `qhyccd.ini` and leaves the library's default behaviour (including what it does with a cooler after connecting) alone. Search order as above with `RUSTFLARE_QHY_LIB`.

**Now (ADR 0059):** the libraries are in `/opt/skyctl/lib/` and the variables that point at a library start with `SKYCTL_` (`SKYCTL_ASI_LIB`, and so on; the `RUSTFLARE_` names work until 0.27 with the loader order unchanged). The text above says what it said when it was decided.

## Addendum: SVBONY (2026-12-24)

The owner decided on 2026-12-24 to bundle SVBONY's `libSVBCameraSDK` (SDK 1.13.4, arm64 and amd64) as the package `skyctl-driver-svbony`
([ADR 0090](0090-the-vendor-libraries-are-packages-of-their-own-one-per-vendor.md)), **although no licence or redistribution text was found**, against the research's recommendation to ask SVBONY first
([proposal](../project/svbony-cameras-proposal-2026-12-24.md)). SVBONY has not been asked.

- **Source:** INDI's `indi-3rdparty`, `libsvbony/`, commit `74fe3d4dd2d39ac49342e9a20a1ec859a7f16441`. SVBONY's own download wants an e-mail address; it was not used and no licence was accepted.
  The two files have the sha256 that another public project records for SVBONY's own archive, so they are unmodified.
- **Risk:** without a licence there is no permission to redistribute. INDI's redistribution shows that SVBONY tolerates it there, not what it permits. SVBONY may ask for the file to be removed, from the
  package, the releases `vendor-sdks-2026-12` (its two `svbony-*` assets) and `driver-svbony-*`, and the apt repository.
- **Removal path:** delete the SVBONY package and file entries of `vendor/sdk-manifest.json` and `skyctl-driver-svbony` from the app's `Depends` (`crates/server/Cargo.toml`), delete the assets and releases above.
  The driver stays and loads a library the person installed (INDI's `libsvbony`, SVBONY's zip, `SKYCTL_SVBONY_LIB`).
- **Dependencies:** `libc6`, `libstdc++6`, `libgcc-s1`, `libusb-1.0-0` (at most glibc 2.17). The amd64 file uses libusb without listing it as a dependency, so the driver loads libusb first.
- **Inside it:** libjpeg, libpng and zlib code (the IJG acknowledgement is in the notice and `NOTICE.md`).
- **Assets:** `svbony-arm64-libSVBCameraSDK.so` and `svbony-amd64-libSVBCameraSDK.so`, ADDED to the release `vendor-sdks-2026-12` by the owner.
- **Windows:** this addendum does not cover it; the Windows installer ships a different file (the addendum below).
- Not verified: the library with a real SVBONY camera.

## Addendum: the Windows installer (2026-12-24)

The owner approved on 2026-12-24 that the public Windows installer (experimental, [ADR 0094](0094-windows-is-experimental-and-never-costs-linux.md)) ships the libraries of every camera maker SkyCtl supports, so that the first Windows release works with as many cameras as possible. Each file is taken unmodified from the download below, pinned by sha256 in `desktop/shell/vendor-dlls.json` and fetched when the installer is built; no binary is in the repository. No click-through licence was accepted, no form filled and nobody written to to get them.

| File | Version | From | Licence status |
|---|---|---|---|
| `ASICamera2.dll`, `EFW_filter.dll`, `EAF_focuser.dll`, `CAA_SRC.dll` | ZWO SDKs | ZWO's developer downloads | MIT, the text is shipped |
| `PlayerOneCamera.dll`, `PlayerOnePW.dll` | camera SDK 3.11.0, wheel SDK 1.2.3 | Player One's downloads | Player One's SDK licence ("any products without any restrictions", notice kept), shipped |
| `toupcam.dll` | 60.32549.20260908 | `toupcamsdk.20260908.zip` from ToupTek's download page (touptek-astro.com) | no licence text; ToupTek support's written answer of 2026-12-14 (above) applies, the acknowledgement and version are in the About block and `notices\` |
| `qhyccd.dll` | 26.07.28 | QHY's `sdk_win64_26.07.28.zip` (qhyccd.com) | **no licence text anywhere**, as for Linux ([ADR 0055](0055-qhy-cameras-filter-wheels-and-focuser.md)); QHY has not been asked |
| `SVBCameraSDK.dll` | not stated by the source | **a third party's copy**: the GitHub repository SharpAstro/SVBony.SDK, `lib/win-x64`, commit `7dd8e892eecc46f03f720a83418e01f3d026190f` (SVBONY has no public download of its Windows SDK) | **no licence from SVBONY**; the repository's own licence is not one GitHub recognises and cannot license SVBONY's binary |

**Risk:** a maker may object to the redistribution (most for QHY and SVBONY, where nothing grants it), and the SVBONY file's origin cannot be checked against a maker's copy: the hash only says it is the file that was looked at. **Removal:** delete the entry from `desktop/shell/vendor-dlls.json` (and its line in `scripts/windows-app-check.sh`); the next release's installer is built without it, SkyCtl says the library is missing and names the folder to put one in, and a release asset already published is deleted by hand.

A maker that removes an old download (ToupTek's and QHY's file names carry a date) fails the Windows installer build, never the Linux release. Uploading the files once to the vendor release as `windows-x64-<file>` makes the build independent of those sites.

## Addendum: macOS, Apple silicon (2026-12-25)

The owner approved macOS support with "full hardware and SDK parity, even if not tested" ([proposal](../project/macos-support-proposal-2026-12-25.md)), accepting for QHY and SVBONY the same licence risk as on Linux and Windows. Every maker's library and libusb are pinned in `vendor/macos-libs.json` (source, path inside the download, version, sha256, licence, minimum macOS, what was changed), uploaded to the vendor release as `macos-arm64-<file>` (assets are only added, never replaced) and fetched by `scripts/fetch-macos-vendor-libs.py <lib folder> <notices folder>`. The app puts that `lib` folder beside the server, where `skyctl_core::vendorlib` already looks first; on macOS a bundled `X.dylib` is found under the driver's `X.so` name, and the bundled libusb is loaded before any library that needs it (their `@rpath/libusb-1.0.0.dylib` is then satisfied by it). No click-through licence was accepted and no form filled.

- **Minimum versions:** QHY needs macOS 15, SVBONY 14, the rest 11; **ZWO's EAF library needs macOS 27** (older Macs are told so in the Focuser panel).
- **The one modified file:** ZWO's camera library names Homebrew's libusb by absolute path; that load path is rewritten (MIT permits it) and the file signed ad hoc again.
- **Player One's camera** is loaded at run time, as on Windows (`playerone_dll.rs`): the `playerone-sdk-sys` crate's macOS library is old and its install name cannot be found at run time. Linux keeps the crate.
- **libusb** is a new obligation (LGPL-2.1): dynamic and replaceable, with its licence text, and the exact source published on the same release.
- **ToupTek:** the maker's own macOS file; the written reply of 2026-12-14 did not name it. Asking is open.
- **Removal:** delete the entry from `vendor/macos-libs.json` (and delete the release asset by hand).
- **Not verified:** none of these libraries has been run with a device on a Mac. What was checked: each loads through its driver's loader and has every function the driver calls (`.github/workflows/macos-devices.yml`, which runs on release tags and by hand only; the repository variable `MAC_RUNNER` can name its runner).

