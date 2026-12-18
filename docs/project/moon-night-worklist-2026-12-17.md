# Moon night, 2026-12-17: what we measured and what to do next

Box: Pi 5, ZWO ASI533MC Pro on a SkyMax Maksutov 1500 mm with a 2.75x multiplier (4125 mm, field 9.4 arcmin), ZWO AM5, roughly polar aligned. Build on the box: local `fb1be15b` (main + #745 + #746 + #747). Tested on the real devices; windy, partly cloudy, seeing jumpy.

## Measured tonight

| What | Result |
| --- | --- |
| Go to Moon at the lunar rate, restart with the mount tracking | Passed: the app reads Lunar back, tracking stays on, camera, optics, profile and calibration restored |
| Moon sync | Passed (21.1 arcmin to 0.07 arcmin) once the guide calibration existed |
| 300-frame recording, 19.9 fps | 0 dropped, stack clean, 30 of 300 frames kept |
| Guider priority (#747): 300-frame recording while guiding | Error 95 px recording, 97 px mean and 108 px worst while writing, 0 late frames. Before the fix: 247 px |
| Aggressiveness, Moon: gentle (level 35) vs firm (level 100), bursts running | Gentle: mean 106 px, max 150. Firm: mean 63, max 83. Levels 70, 15 and 0 not tried (script crashed on a bad reply) |
| Dark picture with a real shadow (#217) | `tracking_lost` ("the picture went dark"), found again after 38 s of dead reckoning, guiding went on |
| Outline against the real limb (#107) | FAIL: on a partial Moon the outline (optics radius, modelled position) lies about 4 arcmin outside the real limb |
| Go to Moon after the sync (no offset) | Landed about 24 arcmin from the framed Moon |
| Pointing offset learned on the Moon, then Go to Saturn | Landed 30.4 arcmin off: no better. The error changes across the sky (polar alignment), a one-point offset cannot fix it |
| Park-less drift of Saturn, no guiding, sidereal | about 1 px/s (0.27 arcsec/s by a rough scale) |
| Guiding on Saturn (planet profile, Moon calibration, level 100) | Error grew from 5 to 59 px in 90 s and stayed 55 to 80 px: "off target". Analyse offline |
| Plate solve, Uranus (video mode, then a 10 s still at gain 450) and M45 (10 s still) | Failed every time, no star count reported. Too few stars at 4125 mm; next time without the multiplier |

## Fix list (propose, owner decides)

1. **Handle SIGTERM in `crates/server/src/main.rs`** (only Ctrl-C runs `shutdown()` today): a restart or an install skips the cooler record, the last camera control changes and the RAM buffer flush. Fix `docs/guide/camera.md:46`, `docs/guide/updating.md:32` and the false comment in `packaging/skyctl.service`.
2. **The exposure reset to 7.8 ms twice with no restart**: suspect the page re-sending its remembered exposure (`rf.exposureMemory`, `LongExposure.tsx:131`). Stop the page writing on load unless the person changed it. Not proven.
3. **Persist what a restart loses**: tracker anchor, binning/ROI, auto-stretch, long-exposure mode, session log (or document each).
4. **Moon outline on a partial Moon**: draw the outline from what is measured, or say it is a model. Check the limb and the radius clamp from #745 against the real picture.
5. **Planet profile guiding**: give the planet profile its own aggressiveness range and deadband (25 px is about 5 arcsec here); find out why the error grew (calibration made on the Moon, the other pier side, drift 1 px/s).
6. **Plate solve**: say how many stars were found when it fails and what is needed; skip the 120 s whole-sky search when the field is tiny; tell the person in advance that a field under about 10 arcmin rarely solves.
7. **Aggressiveness**: finish the levels 70, 15 and 0 on the Moon (and 100 vs the rest on a planet).
8. **api_shapes flake**: `POST /api/debug/snapshot` answers 400 ("no frame received yet") on a slow runner; wait for a frame first (seen on #746 and on main).

## Not done tonight

Manual white balance, flat and dark for the Maksutov, the five-minute unguided stay-in-frame test (replaced by the Saturn drift number), a Go to coordinate on the web (the owner went to M45; the mount read about 7 arcmin from the cluster's centre).

## Next night

- Polar alignment (the owner's plan), then repeat the pointing offset test.
- Star field **without the multiplier** (about 26 arcmin field) for the plate solve.
- Moon: levels 70, 15 and 0; Maksutov flat and dark; manual white balance.
- **Moon without the multiplier** (owner's decision, 2026-12-17): 1500 mm, field about 26 arcmin square. The Moon is about 31 arcmin across, so it nearly fills the frame but does not fit whole; a limb tracker and the outline then see most of the disc, which tests #107 and the Moon radius clamp much better than the partial Moon of tonight. Make a second optics setup for it before the night (SkyMax Maksutov, multiplier 1.0) and check the pixel scale shown (about 0.52 arcsec/px) and the exposure (the picture is about 7.5 times brighter per pixel: start near 2 ms).

## Pull requests and releases

- #745 and #746 merged. #747 (guider priority) has auto-merge on.
- 0.29.1 collects everything merged since 0.29.0: release when #747 is in and main CI is green.
- skyview: #60 merged; tag `v0.1.0-beta.3` (pre-release) once its main CI is green, then a SkyCtl change to pin it, serve `.webp` as `image/webp`, and set the Moon and planet images.
- Logs of the night are copied to `.local/pi-logs/2026-12-17/` (ignored, never committed). Run the `session-debrief` skill on them.
