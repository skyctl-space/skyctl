# QHY vendor files (bundled in the package, ADR 0055)

QHY's closed-source `libqhyccd.so` and its camera firmware ship unmodified in RustFlare's `.deb` (arm64 and amd64 only), in `/opt/rustflare/lib/` (the library and
`qhyccd.ini`) and `/opt/rustflare/lib/qhy-firmware/` (111 files). The driver (`crates/camera/src/qhy.rs`) opens the library with `dlopen`; search order:
`RUSTFLARE_QHY_LIB` (a full path), the bundled copy (`lib/` next to the binary, then `/opt/rustflare/lib`), then the system names (`libqhyccd.so.20`: QHY's own
installer in `/usr/local/lib`, INDI's `libqhy` package).

**The binaries are not in this repository.** `../sdk-manifest.json` lists them (vendor `QHY`: product `Camera SDK` and `Camera firmware`, per architecture: version,
size, sha256, source, licence note); they are assets of the GitHub release `vendor-sdks-2026-12` (`qhy-arm64-libqhyccd.so`, `qhy-amd64-libqhyccd.so`,
`qhy-arm64-qhy-firmware.tar`, `qhy-amd64-qhy-firmware.tar`), fetched and verified by `scripts/fetch-vendor-sdks.sh`; `scripts/build-deb.sh` unpacks the firmware tar into
the folder the package installs. What is here:

| File | What |
|---|---|
| `include/*.h` | QHY's five headers of SDK 26.07.28, byte for byte. The declarations in `qhy.rs` are written from `qhyccd.h`; a test reads `qhyccdstruct.h` and checks the control ids. |
| `qhyccd.ini` | QHY's own settings file of that SDK with ONE change, `disable_auto_cooler=true`. The library reads it from the working directory of the thread that starts it; the app starts it in a thread-private directory that holds this file. Installed in `/opt/rustflare/lib`. |
| `NOTICE-QHY-SDK.txt` | The acknowledgement and what is known about the licence; installed as `/usr/share/doc/rustflare/NOTICE-QHY-SDK.txt`. |

| Library | SDK version | Source | Needs at run time |
|---|---|---|---|
| `libqhyccd.so` (arm64) | 26.07.28 (build `.10`), `libqhyccd.so.26.7.28.10`, 5 175 400 bytes | `https://www.qhyccd.com/file/repository/publish/SDK/260728/sdk_linux_arm64_26.07.28.tar.gz` (QHY's update log <https://www.qhyccd.com/html/prepub/log_en.md> links it) | `libusb-1.0`, `libstdc++`, `libm`, `libgcc_s`, glibc 2.17 |
| `libqhyccd.so` (amd64) | 26.07.28 (build `.15`), `libqhyccd.so.26.7.28.15`, 5 389 544 bytes | `https://www.qhyccd.com/file/repository/publish/SDK/260728/sdk_linux64_26.07.28.tar.gz` | the same |
| `qhy-firmware.tar` | the 111 files of `lib/firmware/qhy` in both tarballs (identical), 12 830 720 bytes | the same tarballs | nothing: the library uploads them to the camera |

## Licence: there is none, and the owner decided to ship it

QHY's SDK carries **no licence, EULA or terms text** (checked 2026-12-14: none in the tarballs, the headers, QHY's download page or developer page). INDI's `libqhy`
Debian packaging says "Copyright 2015 QHY CCD" and Creative Commons Attribution 3.0 without a source at QHY; INDI and PHD2 redistribute the library. The owner decided on
2026-12-14 to bundle it, accepting the risk; an email to QHY is drafted and not sent. **To remove it:** delete the four QHY entries of `../sdk-manifest.json`, the three
QHY lines of `crates/server/Cargo.toml`'s asset list (the firmware folder, `qhyccd.ini`, the notice), the firmware unpacking in `scripts/build-deb.sh` and the
About line; the driver then falls back to a library the user installs. [ADR 0055](../../docs/adr/0055-qhy-cameras-filter-wheels-and-focuser.md).

## Updating

Download QHY's two Linux SDK tarballs of one release (`sdk_linux_arm64_<v>.tar.gz`, `sdk_linux64_<v>.tar.gz`; the release list is <https://www.qhyccd.com/html/prepub/log_en.md>)
into one folder, then `scripts/update-vendor-sdks.sh --qhy <folder>`: it reads the version from the file name, builds the firmware tar (the same files always give the
same bytes), rewrites the manifest, the headers, `qhyccd.ini` and the notice here, and prints the `gh release upload` command for the release the manifest names (the owner
runs it). Then compare the declarations in `qhy.rs` with `include/qhyccd.h` (the header test checks the control ids), and check `docs/reference/hardware.md`.
**Never run the SDK's `install.sh`**: it replaces the system's `fxload`.
