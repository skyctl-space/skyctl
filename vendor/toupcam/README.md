# ToupTek vendor library (bundled in the package, ADR 0043 addendum)

ToupTek's closed-source `libtoupcam.so` ships unmodified in the package `skyctl-driver-toupcam` (ADR 0090; arm64 and amd64 only) in `/opt/skyctl/lib/`, with ZWO's and Player One's
libraries. The driver (`crates/camera/src/toupcam.rs`) opens it with `dlopen`; search order: `SKYCTL_TOUPCAM_LIB` (a full path), the bundled copy (`lib/` next
to the binary, then `/opt/skyctl/lib`), then the system names (INDI's `libtoupcam` package, `/usr/local/lib`).

**The binaries are not in this repository.** `../sdk-manifest.json` lists them (vendor `ToupTek`, product `Toupcam SDK`, version, architecture, size, sha256,
source, licence note); they are assets of the GitHub release `vendor-sdks-2026-12` (`toupcam-arm64-libtoupcam.so`, `toupcam-amd64-libtoupcam.so`), fetched and
verified by `scripts/fetch-vendor-sdks.sh`. What is here: `include/toupcam.h` (the header the declarations in the driver are compared with) and
`NOTICE-TOUPTEK-SDK.txt` (shipped as `/usr/share/doc/skyctl-driver-toupcam/NOTICE-TOUPTEK-SDK.txt`).

| Library | SDK version | Source | Needs at run time |
|---|---|---|---|
| `libtoupcam.so` | 60.33015.20261024 (`Toupcam_Version()`) | INDI `indi-3rdparty`, `libtoupcam/{arm64,x64}/libtoupcam.bin`, commit `8275012` (2026-10-25) | glibc only (`libc`, `libm`, `libpthread`, `libdl`, `librt`): libusb is inside it |

## Licence: there is none, and an acknowledgement is required

ToupTek's SDK carries no licence text. **ToupTek support, 2026-12-14: no licence is required to use the ToupTek SDK; if it is integrated in your own software,
include an acknowledgement of the ToupTek SDK in an appropriate section such as About or Acknowledgments, and say which SDK version is used.** SkyCtl does
that in More, *About* (the version is the loaded library's own `Toupcam_Version()`, else the packaged one from the manifest), in NOTICE.md and in the notice
file here. Do not remove the acknowledgement while the library ships.

## Updating

Download the new library (ToupTek's SDK, or INDI's `indi-3rdparty/libtoupcam`), then
`scripts/update-vendor-sdks.sh --touptek <folder with arm64/, x64/, toupcam.h> --touptek-source "<URL and commit>"`: it reads the version from the library (it does
not run it), rewrites the manifest and the header and notice here, and prints the `gh release upload` command for the release the manifest names (a new
version of a file needs `--clobber`, or a new release tag with `--tag`). Then update `docs/reference/hardware.md`, and the version in More, *About* follows by itself.
