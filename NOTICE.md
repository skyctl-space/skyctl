# Notice: third-party code and ideas

## What is MIT and what is not

SkyCtl's own code is MIT: the engine, the server, the web interface (all of `web/`), the sky maths and the tools ([LICENSE](LICENSE), [ADR 0086](docs/adr/0086-the-whole-project-is-mit.md)). The package and the repository also carry things that are **not** SkyCtl's code and are **not** MIT; they keep the terms named below, and this notice never relicenses them:

- The camera, filter wheel and focuser SDK libraries in `/opt/skyctl/lib/` (ZWO, Player One, ToupTek, QHY, SVBONY) and QHY's firmware files, which travel in the packages `skyctl-driver-zwo`, `-playerone`, `-toupcam`, `-qhy` and `-svbony` (one per maker, each with its own licence or notice under `/usr/share/doc/<package>/`, [ADR 0090](docs/adr/0090-the-vendor-libraries-are-packages-of-their-own-one-per-vendor.md)): proprietary, redistributed as described in their own sections here and in [ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md) and [ADR 0055](docs/adr/0055-qhy-cameras-filter-wheels-and-focuser.md). ToupTek's, QHY's and SVBONY's SDKs have no licence text.
- The sky data in `/opt/skyctl/sky/` (see "Sky data" below): the star files (ESA Hipparcos and Tycho-2, CC BY-NC 3.0 IGO) and the DSS2 pictures (CC BY-NC-SA) are for non-commercial use only; OpenNGC is CC BY-SA 4.0; the all-sky picture is CC BY-SA 3.0 IGO; and so on, one file each.
- The manufacturers' product photos in `web/public/devices`.
- Every dependency under its own licence (checked by `scripts/check-licences.mjs`), the code ported from Vidoxide (MIT, its own copyright, below), and PHD2 (BSD-3-Clause, below).

## Vidoxide (MIT)

<https://github.com/GreatAttractor/vidoxide> — Copyright (c) 2020-2024 Filip Szczerek. Licence text: `LICENSE.vidoxide`.

Portions of SkyCtl are derived from Vidoxide, Copyright (c) 2020-2024 Filip Szczerek (ga.software@yahoo.com), and (the ZWO mount driver) Copyright (c) 2024 Diego Dompe; both under the MIT licence. See the table below and `LICENSE.vidoxide`. (This paragraph used to be in `LICENSE`; it moved here so that `LICENSE` is the plain MIT text that GitHub recognises. Vidoxide's own notice and licence text are kept unchanged in `LICENSE.vidoxide`, which is what its licence requires.)

| SkyCtl file | Derived from (Vidoxide `src/`) | What changed |
|---|---|---|
| `crates/mount/src/zwo.rs` | `mount/zwo.rs` (also © 2024 Diego Dompe) | Generic I/O + unit tests; guide-rate clamp fix; solar/lunar/sidereal rate; `stop()` keeps tracking (ADR 0007) |
| `crates/core/src/mount.rs` | `mount/mod.rs` | `RadPerSec`, `SlewSpeed`, `Axis`, sidereal constants; trait reshaped |
| `crates/tracking/src/tracker.rs` | `tracking.rs` | Anchor tracker ported to `Frame`; full-disc and limb trackers are new |
| `crates/tracking/src/guiding.rs` | `guiding.rs` | Direction maths and guide loop kept; timing restructured as pure state machines; automatic calibration is new |
| `crates/capture/src/ser.rs` | `output/ser.rs` | Timestamp trailer, standard signature, tests |
| `crates/core/src/camera.rs` | `camera/mod.rs` | Control model simplified to a list of `ControlDesc` |

## PHD2 (BSD-3-Clause)

<https://github.com/OpenPHDGuiding/phd2>, commit `9174a180`. Copyright (c) 2006-2010 Craig Stark; (c) 2012 Bret McKee; (c) 2013-2019 Open PHD Guiding development team; (c) 2013-2020 Bruce Waddington; (c) 2014-2017 Max Planck Society; (c) 2018 Ken Self. Licence text: `LICENSE.phd2`. The star guider's axis algorithms, output stage, calibration checks, smart min move, spiral dither and subframe rule in `crates/tracking/src/phd2/` are ported from PHD2's `src/guide_algorithm*.cpp`, `guiding_stats.cpp`, `zfilterfactory.cpp` (itself based on A. J. Fisher's mkfilter; SkyCtl derives its own filter coefficients and uses no mkfilter code and no table from it, `zfilter_design.rs`), `mount.cpp`, `scope.cpp`, `calstep_dialog.cpp`, `guiding_assistant.cpp`, `myframe.cpp` and `guider.cpp`. The test fixtures in `crates/tracking/tests/phd2/logs/` are the 11 guide logs of PHD2's repository (its Gaussian-process tests, Copyright (c) 2014-2017 Max Planck Society, BSD-3-Clause), gzipped and unchanged, with `LICENSE.phd2` beside them; `crates/tracking/tests/phd2_replay/transform.rs` is a test helper derived from `Mount::TransformCameraCoordinatesToMountCoordinates` in `mount.cpp` and carries PHD2's notice. The log reader `crates/tracking/src/phd2/log.rs` parses PHD2's published text format and holds no PHD2 code. The golden-vector harness in `tools/phd2-golden/` compiles PHD2's files, fetched at that commit and never committed. SkyCtl is not affiliated with or endorsed by the PHD2 project.

Ported so far (stage 2 of [the plan](docs/project/phd2-parity-plan-2027-01-01.md)); each file carries PHD2's notice in its header. The rest of the list above arrives with the later stages of the plan and is added to this table as each file is merged.

| SkyCtl file | Derived from (PHD2 at `9174a180`) | What is changed |
|---|---|---|
| `crates/tracking/src/phd2/algo/hysteresis.rs` | `src/guide_algorithm_hysteresis.cpp` | Rust; the parameter ranges and the clipping are PHD2's; no settings dialog, no configuration profile. |
| `crates/tracking/src/phd2/algo/resist_switch.rs` | `src/guide_algorithm_resistswitch.cpp` | Rust; the ten-entry history, the fast switch and the vetoes are PHD2's; the reason for a veto is kept for the log. |
| `crates/tracking/src/phd2/algo/lowpass.rs` | `src/guide_algorithm_lowpass.cpp` | Rust; the window of ten zeros, the median of eleven, the slope weight, the cap at the input and the ranges are PHD2's; no settings dialog, no configuration profile. |
| `crates/tracking/src/phd2/algo/lowpass2.rs` | `src/guide_algorithm_lowpass2.cpp` | Rust; the four-point start, the outlier rule, the reject count and the ranges are PHD2's (including its `SetAggressiveness`, which keeps the value in use when it refuses one); no settings dialog, no configuration profile. |
| `crates/tracking/src/phd2/stats.rs` | `src/guiding_stats.cpp` and `.h` (`WindowedAxisStats`) | Rust; only what Low-pass and Low-pass 2 read (the window, the running sums added and subtracted in PHD2's order, the median, the slope and the intercept); the minimum, maximum, reversal and sigma statistics are not ported. |
| `crates/tracking/src/phd2/algo/zfilter.rs` | `src/guide_algorithm_zfilter.cpp` | Rust; the running of the filter (`result`), `BuildFilter`'s choice of design (Butterworth under a corner period of 6, else Bessel, always order 4), the setters with their ranges and the reset on every setter are PHD2's. The filter coefficients are not (next row); no settings dialog, no configuration profile. |
| `crates/tracking/src/phd2/zfilter_design.rs` | none (SkyCtl's own) | The Bessel and Butterworth filters derived from their definitions (the roots of the reverse Bessel polynomial, the bilinear transform with pre-warp); no table of poles or coefficients from PHD2 or mkfilter, no code from either. PHD2's values are used only to check it, from the golden vectors. |
| `crates/tracking/src/phd2/algo/identity.rs` | `src/guide_algorithm_identity.cpp` | Rust. |
| `crates/tracking/src/phd2/algo/mod.rs` | `src/guide_algorithm.h` | The interface of an axis algorithm as a Rust trait. |
| `crates/tracking/src/phd2/calcheck.rs` | `src/scope.cpp` (`Scope::SanityCheckCalibration` and its constants), `src/mount.cpp` (the two alerts of `AdjustCalibrationForScopePointing`: guide speed changed, calibrated far from the equator), `src/calstep_dialog.cpp` (`GetCalibrationDistance`, `GetCalibrationStepSize`), `src/myframe.h` (`GetPixelScale`) | Rust; the checks, their order, their thresholds and the details text are PHD2's; no alert dialog and no suppression setting (the caller raises the advice), the previous calibration is an argument, Dec compensation is always on. |
| `crates/tracking/src/phd2/output.rs` | `src/mount.cpp` (`Mount::MoveOffset`, `TransformCameraCoordinatesToMountCoordinates`, the orthogonality error of `SetCalibration`), `src/scope.cpp` (`Scope::MoveAxis`, `AlertLimitReached`, `DeferPulseLimitAlertCheck`), `src/phd.h` (`ROUND`) | Rust; the pulse is a closure the caller gives, the alert's wording is left to the caller, no backlash compensation (SkyCtl has its own, after this stage), no adaptive optics. |
| `crates/tracking/src/phd2/smartmove.rs` | `src/guide_algorithm.cpp` (`SmartDefaultMinMove`), `src/guiding_assistant.cpp` (`GetMinMoveRecs`), `src/guiding_stats.cpp` (`AxisStats` sigma and linear fit, `HighPassFilter`, `DescriptiveStats`) | Rust; the smart default, the sliding two-minute windows, the rounding, the 1.25 arc-second check and the 1 s high-pass are PHD2's; no dialog, no debug log, the series and the image scale are arguments. |
| `crates/tracking/src/phd2/dither.rs` | `src/myframe.cpp` (`DitherSpiral::Reset`, `GetDither`), `src/guider.cpp` (`Guider::MoveLockPosition`, `edgeDist`, the bounds of `SetLockPosition`), `src/guider_multistar.cpp` (`IsValidLockPosition`), `src/mount.cpp` (`TransformMountCoordinatesToCameraCoordinates`) | Rust; the frame, the search region and the calibration are arguments; the fast re-centre state is returned, not stored; the checks that the mount is calibrated and that there is an image are the caller's. |
| `crates/tracking/src/phd2/subframe.rs` | `src/guider_multistar.cpp` (`GuiderMultiStar::GetBoundingBox`, `SubframeRect`), `src/guider.cpp` (`Guider::ForceFullFrame` and its release) | Rust; the square of twice the search region plus one, the centre on the lock position or on the star beyond a third of the search region, and the whole frame when the star was not found are PHD2's; the star, the lock, the binning, the sensor and the driver's limits are arguments, the box keeps its size at an edge and is aligned to the driver's steps, and the margin, the whole frame every minute and the whole frame when the lock leaves the box are SkyCtl's own. |
| `crates/tracking/tests/phd2/legacy_axis.rs`, `crates/tracking/tests/phd2/output_replay.rs`, `crates/tracking/tests/phd2/dither_replay.rs`, `crates/tracking/tests/phd2_replay/ported.rs` | none | SkyCtl's own test code; they read PHD2's numbers from the golden vectors and the logs, never its source. |

`crates/tracking/src/starguide.rs` uses these files for the star guider's correction (the transform of the offset, the algorithms, the output stage); what it adds around them (the outlier guard, the minimum pulse, the Dec backlash take up, the calibration, the tracker) is SkyCtl's own.

## Other references (no code copied)

- Vidoxide `camera/drivers/asi.rs` and `ext/libasicamera-sys` (MIT, see above) — consulted for the ASI SDK call sequence (open, init, video capture). `crates/camera/src/asi.rs` is written from `ASICamera2.h` and declares its own minimal FFI; the vendor library is loaded at run time and not redistributed.
- INDIGO `indigo_mount_asi.c` (<https://github.com/indigo-astronomy/indigo>) — consulted to confirm the ZWO `:TS#`/`:TQ#`/`:TL#` commands and the 0.1–0.9 guide-rate range.
- `playerone-sdk` / `playerone-sdk-sys` crates — used as dependencies. `playerone-sdk-sys` bundles Player One's proprietary `libPlayerOneCamera`; redistributed under the SDK's licence ("any products without any restrictions", copyright notice kept): see `packaging/licenses/PlayerOne-SDK-LICENSE.txt`, installed in `/usr/share/doc/skyctl/`.

## ToupTek SDK (libtoupcam)

ToupTek SDK (libtoupcam), version 60.33015.20261024, (c) ToupTek, used to drive ToupTek and compatible cameras and filter wheels. The library ships unmodified in the package `skyctl-driver-toupcam` (`/opt/skyctl/lib/libtoupcam.so`, this notice as `/usr/share/doc/skyctl-driver-toupcam/NOTICE-TOUPTEK-SDK.txt`; the SDK version in the About block is read from the installed package). ToupTek's SDK has no licence text; ToupTek support wrote on 2026-12-14 that no licence is required and asked that the SDK and its version be acknowledged, as it is here, in More, *About* in the app and in `/usr/share/doc/skyctl/NOTICE-TOUPTEK-SDK.txt` (source `vendor/toupcam/NOTICE-TOUPTEK-SDK.txt`; [ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md), addendum).

## QHY SDK (libqhyccd)

QHY SDK (libqhyccd), version 26.07.28, (c) QHYCCD, used to drive QHY cameras. The library and QHY's camera firmware ship unmodified in the package `skyctl-driver-qhy` (`/opt/skyctl/lib/libqhyccd.so`, `/opt/skyctl/lib/qhy-firmware/`). **QHY's SDK has no licence text** (none in the SDK package, its headers, or QHY's download and developer pages); INDI's Debian packaging of the same library says "Copyright 2015 QHY CCD" and Creative Commons Attribution 3.0 without a source at QHY. The owner decided on 2026-12-14 to ship it anyway; QHY has not been asked yet. The SDK and its version are acknowledged in More, *About* in the app and in `/usr/share/doc/skyctl/NOTICE-QHY-SDK.txt` (source `vendor/qhy/NOTICE-QHY-SDK.txt`); the risk and how to remove the files are in [ADR 0055](docs/adr/0055-qhy-cameras-filter-wheels-and-focuser.md).
- INDI `indi-qhy` and `libqhy` (<https://github.com/indilib/indi-3rdparty>, LGPL for the driver) — consulted for the SDK's call order, its pitfalls and the filter wheel and focuser protocols (behaviour only, no code taken). `crates/camera/src/qhy.rs` is written from the SDK header `qhyccd.h` (SDK 26.07.28, `vendor/qhy/include/`); `crates/filterwheel/src/qhycfw3.rs` (INDI's `qhycfw3`) and `crates/focuser/src/qfocuser.rs` (INDI's `indi_qhy_focuser`) are our own code, written from what those drivers show of the devices' protocols (INDI's code is LGPL and none of it is copied).
- INDI `indi-qhy` and `libqhy` (<https://github.com/indilib/indi-3rdparty>, LGPL for the driver) — consulted for the SDK's call order, its pitfalls and the filter wheel and focuser protocols (behaviour only, no code taken). `crates/camera/src/qhy.rs` is written from the SDK header `qhyccd.h` (SDK 26.07.28, `vendor/qhy/include/`).

## SVBONY camera SDK (libSVBCameraSDK)

SVBONY camera SDK (libSVBCameraSDK), version 1.13.4, (c) SVBONY, used to drive SVBONY cameras. The library ships unmodified in the package `skyctl-driver-svbony` (`/opt/skyctl/lib/libSVBCameraSDK.so`, the notice as `/usr/share/doc/skyctl-driver-svbony/NOTICE-SVBONY-SDK.txt`, source `vendor/svbony/NOTICE-SVBONY-SDK.txt`), taken from INDI's `indi-3rdparty` (`libsvbony`, commit `74fe3d4d`). **SVBONY's SDK has no licence or redistribution text that we could find.** The owner decided on 2026-12-24 to ship it anyway; SVBONY has not been asked. The risk and how to remove it are in [ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md), addendum. The library contains libjpeg (this software is based in part on the work of the Independent JPEG Group), libpng and zlib.

## Libraries in the Windows installer

The Windows installer carries, in `lib\`, the makers' own 64-bit Windows libraries, unmodified, with the licence or notice texts in `notices\`: ZWO (MIT), Player One (camera and filter wheel, Player One's SDK licence), ToupTek (`toupcam.dll`, ToupTek SDK version 60.32549.20260908, (c) ToupTek: no licence text, see the ToupTek section), QHY (`qhyccd.dll` 26.07.28, (c) QHYCCD: no licence text, see the QHY section) and SVBONY (`SVBCameraSDK.dll`, (c) SVBONY: no licence text, taken from a third party's public copy, SharpAstro/SVBony.SDK). Sources, hashes, risk and how to remove a file: [ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md), addendum, and `desktop/shell/vendor-dlls.json`.

## Libraries for macOS (Apple silicon)

The macOS app carries, in its `lib` folder, the libraries listed with their source, version, sha256 and licence status in [vendor/macos-libs.json](vendor/macos-libs.json), with the licence or notice texts beside them:

- ZWO camera (1.42), EFW (1.8.6), EAF (1.8.5) and CAA (1.6.1): from ZWO's developer downloads, MIT. One change: in the camera library, the load path of libusb (ZWO's build names Homebrew's) is rewritten and the file signed ad hoc again.
- Player One camera (3.11.0) and filter wheel (1.2.3): from Player One's download page, Player One's SDK licence, unmodified.
- ToupTek (`libtoupcam.dylib`, SDK 60.32549.20260908, (c) ToupTek): from ToupTek's SDK download, unmodified; no licence text, see the ToupTek section.
- QHY (`libqhyccd.dylib` 26.12.20 and its camera firmware, (c) QHYCCD): from INDI's `indi-3rdparty` (QHY publishes no macOS SDK), unmodified; **no licence from QHY**.
- SVBONY (`libSVBCameraSDK.dylib` 1.13.4, (c) SVBONY): from INDI's `indi-3rdparty`, unmodified; **no licence from SVBONY**.
- **libusb 1.0.30**, (c) the libusb authors, **LGPL-2.1-or-later**: a separate, replaceable dynamic library built from the unmodified release source, which is published beside it (`macos-libusb-1.0.30.tar.bz2` of the vendor release); licence text and build commands in [vendor/libusb/](vendor/libusb/NOTICE-LIBUSB.txt).

The server also uses the Rust crate `btleplug` (MIT OR Apache-2.0 OR BSD-3-Clause) for CoreBluetooth.

## Sun and Moon positions (VSOP87 and ELP2000-82B)

The eclipse support computes the Sun from **VSOP87** (Bretagnon P., Francou G., *Planetary theories in rectangular and spherical variables: VSOP87 solution*, Astronomy and Astrophysics 202, 309, 1988) and the Moon from **ELP2000-82B** (Chapront-Touze M., Chapront J., *The lunar ephemeris ELP 2000*, Astronomy and Astrophysics 124, 50, 1983; *ELP 2000-85*, A&A 190, 342, 1988). The numeric tables are as distributed by IMCCE (Observatoire de Paris, Bureau des longitudes), taken on 2026-12-14 from https://ftp.imcce.fr/pub/ephem/planets/vsop87/ and https://ftp.imcce.fr/pub/ephem/moon/elp82b/, truncated by amplitude (917 of 3538 VSOP87A terms for the Earth, 2282 of 37872 ELP2000-82B terms). Only the numbers were taken; the code that uses them is our own. They are in `crates/tracking/data/` with their credit, and acknowledged in More, Settings, *Help and records*, *Version and acknowledgements* ([ADR 0058](docs/adr/0058-the-sun-from-vsop87-and-the-moon-from-elp2000-82b.md)).

## World Magnetic Model (`crates/sky/src/magnetic.rs`)

The magnetic declination shown for the site is computed from the coefficients of the World Magnetic Model 2025 (WMM2025), developed by the US National Centers for Environmental Information (NOAA/NCEI) and the British Geological Survey, a work of the US Government and in the public domain (<https://www.ncei.noaa.gov/products/world-magnetic-model>). `crates/sky/data/WMM2025.COF` and `WMM2025_TestValues.txt` are NOAA's files, unchanged; the code that evaluates the model is SkyCtl's own (MIT) and is tested against all 100 of NOAA's test values. The coefficients are valid until 2030; a unit test fails a year before they expire as a reminder to take the next model. The idea of showing the declination came from the MIT-licensed project roofless (<https://github.com/SeeSharpist/roofless>); no code was copied.

## qrcode-generator (MIT)

<https://github.com/kazuhikoarase/qrcode-generator> — Copyright (c) 2009 Kazuhiko Arase. Used in the web page (`web/src/access/QrCode.tsx`) to draw the pairing QR code in the browser: the address and its secret are never sent to a service. "QR Code" is a registered trademark of DENSO WAVE INCORPORATED.

## Sky data (the pack in `/opt/skyctl/sky/pack`, ADR 0072)

The code is MIT (the whole project, web UI included, [ADR 0086](docs/adr/0086-the-whole-project-is-mit.md)); the sky data does not become MIT by being in the package: it keeps its own licences, one file each, with the licence texts beside the files (`/opt/skyctl/sky/pack/licenses/`, from skyview's pack, pinned by `vendor/sky-pack-manifest.json`). **The star files are for non-commercial use.**

- Deep-sky objects: OpenNGC (<https://github.com/mattiaverga/OpenNGC>), CC BY-SA 4.0. The file `objects.svo` is a conversion of that data and stays CC BY-SA 4.0.
- Dark nebulae and emission regions (`objects-nebulae.svo`, its own file): Lynds B.T. 1962, ApJS 7, 1 (Lynds' Catalogue of Dark Nebulae, LDN) and Rodgers A.W., Campbell C.T., Whiteoak J.B. 1960, MNRAS 121, 103 (RCW). The tables were obtained from the CDS VizieR catalogues VII/7A and VII/216 (fetched from the CfA mirror) and converted by skyview (B1950 moved to J2000, the LDN area given as the diameter of the circle of that area). **Their terms are not confirmed**: the CDS ReadMes state no licence; the owner decided on 2026-12-18 to bundle them with this credit ([ADR 0076](docs/adr/0076-bundle-the-lynds-and-rcw-catalogues-with-unconfirmed-terms-and-a-removal-path.md)); review before any commercial use.
- Stars: ESA, the Hipparcos Catalogue (1997) and the Tycho-2 Catalogue (Hog et al. 2000), CC BY-NC 3.0 IGO. "Credit: ESA".
- Names of stars: the IAU Working Group on Star Names, CC BY 4.0.
- Constellation figures: d3-celestial, BSD-3-Clause.
- The all-sky picture (`tiles-sky-0.svt`, `tiles-sky-1.svt`): made by skyview from ESA's Gaia DR4 sky map, CC BY-SA 3.0 IGO. Credit: ESA/Gaia/DPAC.
- The detail pictures (`tiles-sky-2.svt`): Digitized Sky Survey (DSS2 red), STScI/NASA; plates POSS-II (c) California Institute of Technology and UK Schmidt (c) Anglo-Australian Observatory Board / UK SERC/PPARC, distributed by agreement; CC BY-NC-SA 4.0, **for non-commercial use**. Cutouts reprojected by skyview.
- The deep stars (`/opt/skyctl/sky/deep/`, `vendor/sky-deep-manifest.json`): Hipparcos and Tycho-2 stars of magnitude 9 to 12 near the ecliptic and the framing targets, ESA, CC BY-NC 3.0 IGO, **for non-commercial use** (the licence text is beside the files). Credit: ESA, the Hipparcos Catalogue (ESA SP-1200, 1997) and the Tycho-2 Catalogue (Hog et al. 2000, A&A 355, L27). The same terms as the base pack's star files; the map reads this pack only when its field is under 3 degrees.
- The colour pictures (the package `skyctl-sky-colour`, installed in `/opt/skyctl/sky/colour/`, `vendor/sky-colour-manifest.json`; its credit is also in `/usr/share/doc/skyctl-sky-colour/copyright`): CDS DSS2 colour (P/DSS2/color), Digitized Sky Survey - STScI/NASA, colored and HEALPixed by CDS, CNRS/Unistra (ODbL-1.0 for the HiPS; the data licence file is beside the tiles). **For non-commercial use.** Credit: CDS, Strasbourg (DOI 10.26093/cds/aladin/ht9n-7r).

On Windows the installer carries the same pack, deep stars and skyview component, in the `sky` folder beside the program, with the same licence texts. The colour pictures are not in it: the app downloads them on request into `%LOCALAPPDATA%\app.skyctl.desktop\sky\colour\`, as a zip of the same files and texts as the package (with the package's copyright file as `COPYRIGHT.txt`), from this project's release. The same terms apply. The macOS app carries the same pack, deep stars and skyview component in its `Resources/sky` folder, with the same licence texts, and downloads the colour pictures on request the same way.

## skyview (MIT, the sky map component in `/opt/skyctl/sky/skyview/<version>/`)

The sky map is skyview (<https://github.com/skyctl-space/skyview>), Copyright (c) 2026 The SkyCtl contributors, MIT licence: its WebAssembly module, its JavaScript and its type file are served by the computer at `/sky/skyview/<version>/`, pinned by sha256 in `vendor/skyview-manifest.json` (fetched by `scripts/fetch-skyview.sh`) and shown with their version in More > About. Its text is drawn with DejaVu Sans Mono (Bitstream Vera licence, `DejaVu-LICENSE.txt` beside the files). The licence texts of the component and of its Rust dependencies (`LICENSE`, `THIRD_PARTY_LICENSES.md`) are installed with it. The data pack is separate (the section above).

The positions of the Sun, the Moon and the planets, and the sky maths (`crates/sky`), are SkyCtl's own and MIT.

## Names and places of features of the Moon (`crates/sky/src/moonterm.rs`)

The names, the selenographic latitude and longitude and the diameters of the 307 features of the Moon that the terminator list can name (`GET /api/sky/moon`) are those of the Gazetteer of Planetary Nomenclature: International Astronomical Union Working Group for Planetary System Nomenclature, "Gazetteer of Planetary Nomenclature", published by the USGS Astrogeology Science Center, <https://planetarynames.wr.usgs.gov/>, read on 2026-12-31 (the Moon's `MOON_nomenclature_center_pts`). The Gazetteer's FAQ says that everything in it is in the public domain, with this citation. The selection is ours. The meteor showers' solar longitudes and rates (`crates/sky/src/coming.rs`) are facts from the International Meteor Organization's calendar (<https://www.imo.net/calendar/>).

## Libration and axis of the Moon (`crates/sky/src/moonview.rs`)

The Moon's optical libration and the position angle of its axis are worked out from Meeus, "Astronomical Algorithms" (2nd ed.), chapter 53, written from the published formulas on the Moon and Sun models already in the crate; the physical libration is left out. Checked (`moonview::tests`) against JPL Horizons' sub-observer longitude and latitude and north-pole position angle (13 epochs, 2024 to 2028, within 0.05 and 0.15 degree); nothing from Horizons is shipped or read at run time. The features placed with it are the Gazetteer's (above).

## Saturn's moons and Mars' rotation (`crates/sky/src/saturnian.rs`, `mars.rs`)

The nine constants a moon of Saturn's (Tethys, Dione, Rhea, Titan, Iapetus) uses in `saturnian.rs` are a least-squares fit (`crates/sky/tools/fit_saturn_moons.py`) of Kepler elements with a precessing node and periapsis to the geometric positions of the JPL satellite ephemeris sat441l as published by JPL Horizons (NASA/JPL, US Government work, public domain), 2024 to 2036, read on 2026-12-31; only the fitted constants are in the program, nothing from Horizons is shipped or read at run time (its tables serve as check values in `tests/fixtures/saturn-horizons.json`, built by `tools/gen_saturn_fixture.py`). Saturn's pole is the IAU 2015 one; Mars' pole and rotation are those of the IAU Working Group on Cartographic Coordinates and Rotational Elements, 2009 edition (Archinal et al., Celestial Mechanics and Dynamical Astronomy 109, 101, 2011), checked against Horizons in `tests/mars.rs`. Meeus' chapters 42, 45 and 46 are not used.

## Device photos (`web/public/devices`)

The cut-out photos of cameras, mounts and focusers in the device cards are the manufacturers' product photos (ZWO, Player One Astronomy, Sky-Watcher, iOptron; the HAE69C from a retailer's page), each with its page in `image_source` of `crates/server/data/catalog.json`. They stay the property of their owners and are shown only to identify the device in use; they are removed if a rights holder asks ([docs/reference/device-images.md](docs/reference/device-images.md)). No permission is on file: `scripts/licences.json` marks them `needs-owner-decision`.

## jpeg-encoder (MIT OR Apache-2.0, and IJG)

The Rust crate `jpeg-encoder` is used to write JPEG pictures. Its licence text adds the Independent JPEG Group's licence for the code derived from IJG's library: "this software is based in part on the work of the Independent JPEG Group".
