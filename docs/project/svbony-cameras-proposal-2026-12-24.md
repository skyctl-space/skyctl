# SVBONY cameras: research and proposal (2026-12-24)

Status: decided on 2026-12-24 (below); the text after the decisions is the research as it was written before them. Nothing was run on a camera. Statements marked **unverified** come from a web page, a header or another project's code, not from a device.

## Decisions (the owner, 2026-12-24) and what was built

| Question (section 10) | Decision |
|---|---|
| Bundle the library? | **Yes, bundle it**, although no licence text was found (the recommendation was not to). The risk and the removal path are recorded with the packaging change ([ADR 0043](../adr/0043-bundle-zwo-sdk-libraries.md), addendum for SVBONY), which is merged only once the files are in the vendor release |
| A tester? | A friend of the owner has SVBONY cameras and will test, **on Windows**. The camera models are not known yet |
| Scope | Stages A (uncooled) and B (cooled) are built |

Built from this proposal: `crates/camera/src/svbony.rs` (feature `svbony`), tested against a fake library only. Where the build differs from the text below:

- A **cooled** camera that can be triggered stays in soft-trigger mode for every exposure length (one trigger per frame), so the mode never changes and the fan keeps running. Its planetary frame rate is therefore unknown and may be low; an uncooled camera streams.
- Binning is offered on mono cameras only (nobody has checked whether the colour pattern survives).
- **Windows:** the loader tries `SKYCTL_SVBONY_LIB`, `lib\SVBCameraSDK.dll` beside the program, then `SVBCameraSDK.dll` by name. The x64 DLL (1.13.4) needs `VCOMP140.DLL` (Microsoft Visual C++ Redistributable) and, for the camera itself, SVBONY's own Windows driver. No DLL is shipped. [`tools/svbony-probe`](../../tools/svbony-probe/README.txt) is the tester's program.
- INDI's binaries are SVBONY's 1.13.4 unmodified (the sha256 of the two Linux files equal those another public project records for SVBONY's own archive). The x86-64 one uses libusb without naming it as a dependency, so the driver loads libusb first.

## 0. Summary

- SVBONY ships one closed-source C library, **SVBCameraSDK** (`libSVBCameraSDK.so`, `SVBCameraSDK.dll`), for its SV305-and-later astronomy cameras. Its API is a near copy of ZWO's ASI API (open, list controls, set ROI, start video, read frames, pulse guide), so a SkyCtl driver is the `asi.rs` pattern with a fake library like the QHY tests. About **4 to 6 days** for an uncooled stage A, **2 days** more for the cooler.
- **Licence: none found.** SVBONY's download page has no licence or redistribution text, the download link is sent by e-mail (a "Usage Rules" pop-up was not readable), and the header carries no notice. INDI redistributes the Linux binaries in `indi-3rdparty/libsvbony` and its Ubuntu PPA, which tells us SVBONY tolerates that, not what it permits. **Do not bundle until SVBONY answers in writing** (as was done with ToupTek); until then load a copy the person installed (INDI's `libsvbony` package or SVBONY's zip).
- The camera's own ST4 port and its cooler are both in the SDK. SkyCtl guides only through the mount today (`Mount::pulse_guide`; no camera guide port in the `Camera` trait), so ST4 through the camera is a separate feature, not part of the driver.

## 1. What is in the repository today

- Traits: `crates/core/src/camera.rs` (`Camera`, `CameraDriver`, `CoolerStatus`, `RoiLimits`, `fit_roi`, read modes, binning, `housekeeping`). Drivers: `crates/camera/src/{asi,toupcam,qhy,playerone}.rs`, each behind a Cargo feature, registered in `crates/camera/src/lib.rs::drivers`, wrapped by `stamped::StartStampedDriver`.
- Loader order: `skyctl_core::vendorlib` (override `SKYCTL_*_LIB`, then `lib/` beside the binary and `/opt/skyctl/lib`, then system names; never reordered, AGENTS.md). Windows names are a `cfg!(windows)` branch in each driver's `candidates_in` (see `asi.rs`).
- Fake-library tests: `crates/camera/tests/fake_qhy/lib.rs` (a cdylib built by the test) and `tests/qhy_fake_library.rs`, loaded through `SKYCTL_QHY_LIB`, so the real `dlopen`, hand-written signatures and call order are exercised.
- Bundling: ADR 0043 (manifest, release assets, `fetch-vendor-sdks.sh`), amended by ADR 0090 (one `skyctl-driver-<vendor>` package per vendor, `<slug>.sdk-version`, `package_min`). QHY is bundled with no licence text on the owner's decision (ADR 0055); ToupTek on a written reply.
- udev: `packaging/99-skyctl.rules` gives `plugdev` access and raises `usbfs_memory_mb` to 200 for `a0a0|0547|03c3`, 1024 for QHY. Nothing for SVBONY.
- `crates/server/src/layout.rs:77` already strips "SVBony"/"SVBONY" from a maker prefix in names. No issue mentions SVBONY (`gh issue list --search svbony --state all`: none).
- Windows: ADR 0094 (experimental, never costs Linux), `docs/project/windows-support-proposal-2026-12-24.md` (vendor DLLs loaded at run time; ZWO and Player One first; ToupTek and QHY "Off at first").

## 2. The SDK

| Item | What was found | Confidence |
|---|---|---|
| Name and files | `SVBCameraSDK`; Linux `libSVBCameraSDK.so` (INDI installs it as `libSVBCameraSDK.so.1.13.4`, soname `.so.1`), Windows `SVBCameraSDK.dll` (SVBONY's blog: "copy SVBCameraSDK.dll from the lib folder") | names: header and INDI CMake; Windows x64 folder **unverified** |
| Current version | SVBONY's page lists `linux_SVBCameraSDK_v1.13.5` (2025-12-01), `windows_SVBCameraSDK_v1.13.5` (2026-01-15), an ASCOM setup V1.13.5 (for "SV305 and above, excluding SC715C and SC571CC"). INDI carries **1.13.4** (upgraded 2025-02-07) | page text; architectures inside the zips **unverified** |
| Architectures | INDI's copy: amd64, armv8 (arm64), armv7, armv6, x86, macOS universal; about 5 MB each | file list of indi-3rdparty |
| Download | <https://www.svbony.com/downloads/software-driver>; the link is **e-mailed** after entering an address. Not downloaded for this report | page text |
| Licence | **No licence, EULA or redistribution text** on the download page, the blog, the header, or in INDI's `libsvbony` folder (INDI's spec says `License: LGPLv2`, which is INDI's packaging, not SVBONY's binary). The "Usage Rules" pop-up on the product page could not be read | **unknown**; to be asked |
| Dependencies | Not checked (no binary was fetched). Expect libc, libstdc++, libusb-1.0 as with ZWO; check with `readelf -d` once a copy is available | **unverified** |
| USB vendor id | `f266` (INDI's `90-svbonyusb.rules`: `ATTRS{idVendor}=="f266", MODE="0666"`) | INDI rule |

**API shape** (from the header, read for its signatures only; none of it is copied here): `SVBGetNumOfConnectedCameras`, `SVBGetCameraInfo(index)` (name, serial, port type, device id, camera id), `SVBGetCameraProperty` (max width/height as C `long`, colour flag, Bayer pattern RG/BG/GR/GB, supported bins, supported image types, max bit depth, trigger flag), `SVBGetCameraPropertyEx` (`bSupportPulseGuide`, `bSupportControlTemp`), `SVBOpenCamera`/`SVBCloseCamera`, `SVBGetNumOfControls`/`SVBGetControlCaps`/`SVBGet|SetControlValue` (value is C `long`), `SVBSetOutputImageType` (RAW8..RAW16, Y8..Y16, RGB24/32), `SVBSetROIFormat(x, y, w, h, bin)` and an `Ex` form with a mode, `SVBSetCameraMode` (normal video, soft trigger, hardware edges), `SVBStartVideoCapture`/`SVBStopVideoCapture`, `SVBGetVideoData(buf, size, wait_ms)`, `SVBSendSoftTrigger`, `SVBGetDroppedFrames`, `SVBPulseGuide(dir, ms)`, `SVBCanPulseGuide`, `SVBGetSensorPixelSize`, `SVBGetSerialNumber`, `SVBGetSDKVersion`, `SVBGetCameraFirmwareVersion`, `SVBIsCameraNeedToUpgrade`, `SVBSetAutoSaveParam`, `SVBRestoreDefaultParam`. Controls include gain, exposure (microseconds), gamma, white balance R/G/B, flip, frame speed mode (low/medium/high), black level (offset), cooler enable, target and current temperature (**0.1 degree units**), cooler power (0 to 100), bad-pixel correction.

The C `long` fields mean `c_long` in Rust (32 bits on Windows, 64 on Linux), as the ZWO driver already does.

## 3. Cameras it covers

INDI's README: "SV305 or later"; its changelog names the SV305M Pro, SV405CC and SV905C. From SVBONY's catalogue (sensor names from product pages; per-model SDK coverage **unverified**):

| Kind | Models | Notes |
|---|---|---|
| Planetary, uncooled | SV305 / SV305 Pro (IMX290), SV305M Pro (mono), SV505C (IMX464), SV705C (IMX585), SC715C (IMX715, 512 MB buffer, ST4) | the SkyCtl target. The older non-Pro SV305 has forum reports of not being detected by some SDK/SharpCap versions (**unverified**, page rate-limited) |
| Guide | SV905C (IMX415?), SV305 used as a guider | ST4 on the camera |
| Cooled | SV405CC (IMX294), SV605CC / SV605MC (IMX533) | cooler and fan through the SDK |
| **Not the SDK** | SV105, SV205 | UVC webcams (V4L2); out of scope |
| **Unclear** | SC715C, SC571CC, SC432M | SVBONY's ASCOM driver excludes SC715C and SC571CC, so they may use another SDK or a newer one. Ask SVBONY before claiming them |

## 4. Known SDK quirks (behaviour from INDI's LGPL driver, read, nothing copied)

INDI's `indi-svbony` (`svbony_base.cpp`, LGPL 2.1, active: fixes on 2026-11-15 and 2026-11-19) works around these. Each is a test case for the fake library and a hardware-checklist item:

1. **Parameters persist by themselves.** INDI calls `SVBRestoreDefaultParam` and then `SVBSetAutoSaveParam(false)` at connect, so the SDK does not save settings (where it saves them is **unverified**; check for files in the working directory or in the camera). SkyCtl should do the same: a camera opens in a known state, the app owns the settings.
2. **A gain that does not take** until an exposure is set: INDI sets a 1 s exposure right after open ("fix for SDK gain error issue").
3. **The fan of a cooled camera stops when the camera mode changes** (`SVBSetCameraMode`), so INDI stays in soft-trigger mode. For SkyCtl: choose the mode at open and never toggle it during a session (stream for planetary; if long exposures need soft trigger, accept that switching is a cooled-camera hazard and log it).
4. **A frame held back after stop and start**: no frame for about 7 s, then a stale one; INDI restarts the capture after 45 timeouts of a 50-retry loop and drops the held-back frame. SkyCtl's rule "no frame with stale settings" (ADR 0014) needs the same: after a restart, drop the first frame and restart once on a long silence.
5. **Abort races**: INDI fixed hangs after an abort by waiting for the worker before any further SDK call (2026-11-19). SkyCtl's one-thread camera model avoids overlapping calls by design; keep it so (no reader thread of the driver's own).
6. **ROI multiples**: INDI uses width multiple of 8 and height multiple of 2 ("ZWO rules"), the ROI in binned pixels, and the X offset was read wrongly until 2026-11-15. Start conservative (`RoiLimits` like ASI) and measure.
7. Known issues INDI lists: crashes on intensive configuration changes, banding noise, the dead-pixel switch always off. Cooling is stopped at disconnect (INDI fix of 2024-08-06); SkyCtl's cooler rules decide that separately.

Other open projects: a Rust wrapper `svbony`/`svbony-sys` on crates.io (MIT) does not bundle the SDK and says it is "proprietary; refer to SVBony's terms". It is not a dependency to take: the in-house `libloading` pattern keeps the SDK optional at build time and works on Windows.

## 5. Driver design

`crates/camera/src/svbony.rs`, feature `svbony = ["dep:libloading", "dep:log"]`, server feature `svbony = ["skyctl-camera/svbony"]`, driver name `"svbony"`.

- **Loader**: `SKYCTL_SVBONY_LIB`, then bundled `libSVBCameraSDK.so` (only if decision 1 allows bundling), then system names `libSVBCameraSDK.so`, `libSVBCameraSDK.so.1` (INDI's package in `/usr/lib/<triplet>`); Windows `SVBCameraSDK.dll`; macOS `libSVBCameraSDK.dylib`. Same `is_not_found` / install-hint shape as `asi.rs`. The hint names INDI's `libsvbony` (Ubuntu PPA) and SVBONY's zip.
- **Open**: `SVBOpenCamera`, `SVBRestoreDefaultParam`, `SVBSetAutoSaveParam(false)`, read property and property-ex, set exposure once, choose RAW16 (colour) or Y16 (mono) if offered, else RAW8/Y8; `SVBSetCameraMode(NORMAL)`; ROI full sensor at bin 1. Log SDK version, firmware version, `SVBIsCameraNeedToUpgrade` (a camera that needs a firmware update is reported, never updated by the app).
- **Controls** mapped to the well-known ids (`exposure_us`, `gain`, `offset` from black level, `high_bit_depth`), plus frame speed as a choice; white balance and gamma are not offered (raw data is the product; white balance is display only).
- **Capture**: video mode, `SVBGetVideoData` with a wait of the exposure plus a margin; settings change stops the stream, the next `capture` restarts and drops the first frame (quirk 4); `SVBGetDroppedFrames` logged. Long exposures: soft trigger only for a camera with no cooler until quirk 3 is understood.
- **Bit depth and alignment**: whether RAW16 is left-aligned (12-bit data in the high bits, like ZWO) is **unverified**; the driver reports `MaxBitDepth` and the first hardware check measures it.
- **Cooler (stage B)**: `cooler()` from `bSupportControlTemp`, target in 0.1 degree units converted to whole degrees, power read-only, the fan has no switch in the SDK (`fan: None`). Follow the current cooler rules (the restore path in `engine/cooler_restore.rs` treats a SVBONY cooler like ZWO's unless the owner decides otherwise).
- **ST4**: not in this driver. A camera guide port would need a new trait (`GuidePort` next to `Mount::pulse_guide`) and an ADR; useful for a mount whose only guide input is ST4. (The NexStar 6SE has, as far as known, no ST4 input, so it would not help the friend's mount: **unverified**.)
- **Touch points outside the driver**: `crates/camera/src/lib.rs`, the server's `Cargo.toml` feature list and the build scripts that pass features, `sdkcheck.rs` (vendor `f266`, "camera on the bus but no library" message), `--diag-cameras`, About (`status.svbony_sdk`) if bundled, `docs/reference/hardware.md`, the guide's camera list, `hardware-checklist.md`. `engine/cooler_restore.rs` only if the cooler needs a rule of its own, and then after the ADR 0068 move window.

## 6. Tests without a camera

A fake `libSVBCameraSDK` cdylib in `crates/camera/tests/fake_svbony/` with the same exported names, a log of calls, knobs (`fakesvb_set`), and the test loading it through `SKYCTL_SVBONY_LIB`, as `qhy_fake_library.rs` does. Cases: enumerate and open; call order at open (restore defaults, auto-save off, exposure before gain); RAW16 chosen over RAW8; a settings change stops, restarts and drops one frame; a 7 s silence restarts once and then fails cleanly; ROI rounding; `c_long` widths; a mono and a colour camera (Bayer RG/BG/GR/GB to `BayerPattern`); cooler units (0.1 degree); a missing library gives the install hint. A constant test reads `SVBCameraSDK.h` from `/usr/include/libsvbony/` when present (INDI's package) and is skipped otherwise, since the header is not vendored without a licence.

## 7. udev, usbfs, Linux packaging

- Add `SUBSYSTEM=="usb", ATTRS{idVendor}=="f266", MODE="0664", GROUP="plugdev"` and put `f266` into the 200 MB `usbfs_memory_mb` rule: an SV605CC frame is 3008 x 3008 x 2 bytes = 18 MB, over the 8 MiB line seen with Player One. Never 0666 (INDI's rule is world-writable).
- Bundled (decision 1, yes): a `skyctl-driver-svbony` package per ADR 0090 with `svbony.sdk-version`, manifest entries and a NOTICE text. Not bundled: no package; the app's `Depends` does not name one; `sdkcheck` tells the person what to install.

## 8. Windows

- The loader branch is half a day; the DLL is loaded at run time, so the cross-build needs nothing from SVBONY. `extern "C"` is right on x64.
- The person installs SVBONY's Windows camera driver with SVBONY's own installer (as for ZWO); whether the SDK needs a separate USB driver on Windows is **unverified**.
- In ADR 0094's terms: **Off at first** like ToupTek and QHY, unless a Windows tester has a SVBONY camera; then a Windows `svbony-probe` (below) comes first.

## 9. Stages and effort

| Stage | Content | Effort |
|---|---|---|
| 0 | E-mail SVBONY (licence and redistribution, SC-series SDK, RAW16 alignment, where auto-save writes) | 1 hour + waiting |
| A | Uncooled planetary driver, fake library tests, udev, sdkcheck, docs; loads a system or user-placed library | 4-6 days |
| A' (optional, cheap) | A stand-alone `svbony-probe` like `celestron-probe`: lists cameras, opens one, prints properties, controls, 20 frames at two ROIs with timing, bit-depth histogram, pulse-guide capability; a tester runs it on Linux or Windows | 1 day |
| B | Cooler (SV405CC, SV605CC), long exposures by soft trigger with the fan quirk handled | 2 days |
| C | Bundling package (only with a written yes), Windows names on the Windows track | 1-2 days |
| Later | Camera ST4 guide port (trait + ADR) | 2-3 days |

**Needs real hardware**: that enumeration finds each model with SDK 1.13.x; the open sequence (auto-save off really stops persistence); frame rate at full and planetary ROI on a Pi 5 and an x86 box; RAW16 alignment; the held-back-frame behaviour after a settings change; ROI multiples; unplug and re-plug; cooler: units, fan after a mode change, behaviour at disconnect; SC715C at all. Until then everything is "tested on a fake library only", under the `hardware-verification` label.

## 10. Owner decisions (with recommendations)

1. **The library: bundle or not?** No licence text exists that we could find. *Recommendation:* do not bundle; load INDI's `libsvbony` or a user-placed copy, and write to SVBONY (info@svbony.com) asking for written permission to redistribute the Linux arm64/amd64 and Windows x64 library unmodified, with the acknowledgement they want. Bundle only on a yes, as with ToupTek. (The QHY route, bundling without a licence, is possible but is a second unlicensed vendor.)
2. **Is there a tester, and which camera?** Nobody here is known to have a SVBONY camera. *Recommendation:* build stage A only once someone with a planetary SVBONY camera (SV705C, SV305 Pro or SV505C) agrees to run the probe and a checklist; if nobody, ship the probe (A') first and wait, rather than a driver that has never seen a camera. Ask the friend and the users' channels.
3. **Scope of the first version.** *Recommendation:* uncooled planetary cameras on Linux, stage A; cooled cameras (stage B) and Windows after a tester confirms stage A; camera ST4 left for its own decision. SC-series cameras not claimed until SVBONY says which SDK they use.

## Sources

- SVBONY downloads (SDK 1.13.5 Linux and Windows, ASCOM V1.13.5, e-mailed link): <https://www.svbony.com/downloads/software-driver>
- SVBONY blog, replacing `SVBCameraSDK.dll`: <https://svbony.com/blog/how-to-replace-the-latest-version-of-sdk->
- SC715C product page (IMX715, ST4, 512 MB buffer; downloads behind e-mail): <https://www.svbony.com/products/sc715c-planetary-camera>
- INDI `libsvbony` (SDK 1.13.4 binaries, header, udev rule): <https://github.com/indilib/indi-3rdparty/tree/master/libsvbony>
- INDI `indi-svbony` driver (LGPL 2.1, behaviour reference only): <https://github.com/indilib/indi-3rdparty/tree/master/indi-svbony>
- Rust wrapper `svbony` (MIT, does not bundle; "the SDK itself is proprietary"): <https://docs.rs/crate/svbony/0.1.2/source/README.md>
