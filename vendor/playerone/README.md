# Player One filter wheel library (bundled in the package, ADR 0043, issue #341)

`libPlayerOnePW.so.1.2.3` for arm64 and amd64 (not in this repository: an asset of the vendor release in `../sdk-manifest.json`; it is
installed as `/opt/skyctl/lib/libPlayerOnePW.so`, a private folder outside the system library path), from
`PlayerOne_FilterWheel_SDK_Linux_V1.2.3.tar` (Player One's download page), with `PlayerOnePW.h` and its `license.txt`: "You can use our
company's products and this SDK to develop any products without any restrictions" and "The above copyright notice and this permission notice
shall be included in all copies" (the rest is the MIT warranty disclaimer). Redistribution is therefore allowed with that notice, which the
package `skyctl-driver-playerone` ships as `/usr/share/doc/skyctl-driver-playerone/LICENSE-PLAYERONE-SDK.txt` (ADR 0090). The library needs libudev.so.1, libstdc++6, libgcc-s1 and libc.

The driver is `crates/filterwheel/src/playerone.rs` (feature `playerone-wheel`). It loads the library with `dlopen` in this order: `SKYCTL_PLAYERONE_WHEEL_LIB`,
the bundled copy, the system names (`libPlayerOnePW.so`, `libPlayerOnePW.so.1`). Its declarations are compared with `PlayerOnePW.h` (kept
here): `PWProperties` is 136 bytes (`Name[64]`, `Handle`, `PositionCount`, `SN[32]`, `Reserved[32]`).

The Player One *camera* library is not kept here: the `playerone-sdk-sys` crate carries it (SDK 3.7.0) and the package installs it next to
the binary (ADR 0006). The current camera SDK is 3.11.0; updating the crate or bundling 3.11.0 is a separate step.

Update: `scripts/update-vendor-sdks.sh ... --poa-fw <dir|tarball>` (see ADR 0043).
