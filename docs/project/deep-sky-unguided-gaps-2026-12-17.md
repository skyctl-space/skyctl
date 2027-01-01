# Unguided deep-sky night: what exists and what is missing (2026-12-17)

**Status (2027-01-01):** mostly overtaken. #515 is closed; the FITS cards (`IMAGETYP`, `FOCALLEN`, `RA`/`DEC`, `OBJCTRA`/`OBJCTDEC` and more) are written (`crates/capture/src/fits.rs`); star HFR exists (`crates/server/src/starhfr.rs`); the night's flip, end and dither rules are [ADR 0077](../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md) and [ADR 0079](../adr/0079-the-unattended-flip-aims-with-a-learned-jump-waits-for-the-target-and-resumes-the-recording.md); the deep-sky screens exist under `docs/project/deep-sky/`. Still open: plate solving on a real star field (#225) and everything marked hardware below. Line numbers and 'missing' entries in the table are of 2026-12-17 and not re-checked one by one.

Local note of 2026-12-17 (first kept in the repository 2027-01-01). Read on `origin/main` 9e2d40c0; line numbers are of that commit. Nothing was built or run: every "works" below means "the code path exists", and every defect is "from reading", except #515 which a contributor hit on hardware.

**Answer to "do we have all the pieces?"** The devices are all there (camera, cooler, filter wheel, focuser, rotator, mount Go to, plate solve, sky search). A whole unguided night is not: a sequence started from Still mode probably fails at once, there is no star autofocus, the meridian flip needs a disc in view, and the solve to re-centre loop is by hand. With the four S items of step 1 a short night by hand (under the meridian, focus by hand) is plausible.

## Table

| Need | Exists (file:line) | Missing | Size | Order |
|---|---|---|---|---|
| Choose the target | Sky sheet: search, card, Tonight (`web/src/sky/`), Go to by id or coordinates with sidereal tracking on arrival (`crates/server/src/engine/goto_point.rs:152-175`, `engine/goto.rs:59-70`), Sun guard 15 degrees and one-use ticket (`goto_point.rs:3`, `:104`) | Nothing for a first night | - | - |
| Still mode, one long exposure | `engine/cmd_capture.rs:474` (mode), `:520` (Expose), presets 2 to 60 s (`web/src/components/LongExposure.tsx:8`), progress (`:36-57`), Save as FITS or PNG (`cmd_capture.rs:489`) | Presets stop at 60 s (the control goes further: ASI 2000 s, `crates/camera/src/asi.rs:793`) | S | 6 |
| **Start a sequence from Still mode** | `cmd_capture_sequence` (`cmd_capture.rs:100`) | [#515](https://github.com/skyctl-space/skyctl/issues/515) (open): `frame_wait` is reset only on a frame, Expose, mode change and camera open (`engine.rs:226`, `:821`, `cmd_capture.rs:486`, `:526`), not when a job starts, so the first 1 s wait of a long exposure counts as a dead camera (`engine.rs:224`). Reported for single and flats; the sequence has the same path (from reading). A second, unexplained stall is in the issue | S | **1** |
| Sequence of N long subs as FITS | One FITS per frame in a folder per burst (`crates/capture/src/sink.rs:777-780`); the server takes `fits` (`cmd_capture.rs:131-135`) and the Record tab offers it (`web/src/components/RecordTab.tsx:181`); frame count or duration; per-filter (`filter`); buffer, stop, pause, resume after camera drop or restart (`seqplan.rs`) | `docs/reference/api.md:102` lists `ser` and `png` only. The default is SER. No per-sub progress in the sequence view (seconds into the sub) | S | **1** |
| Target name in folder and headers | `new_stem` (`engine.rs:1077`); `OBJECT` from the profile only (`engine/capture.rs:459`, `status.rs:1201`) | With profile `other` there is no `OBJECT` and the folder is `other_<camera>_<setup>`; the Go to's name (`GotoState.name`, `goto.rs:19`) is not used | S | **1** |
| FITS headers for stacking tools | `DATE-OBS`, `BAYERPAT`, `INSTRUME`, `FILTER`, `EXPTIME`, `GAIN`, `CCD-TEMP`, `SET-TEMP`, rotator, WCS on a solved single (`crates/capture/src/fits.rs:90-145`) | `IMAGETYP`, `OFFSET`, `XBINNING`, `XPIXSZ`, `FOCALLEN`, `RA`/`DEC`/`OBJCTRA`/`OBJCTDEC`, `FOCUSPOS`, `FOCUSTEMP`; sequence frames carry no WCS (`capture.rs:470`); `DATE-OBS` is the readout, not the exposure start (the card says so); frames of a burst share the metadata taken at its start (`capture.rs:453-471`). No site coordinates by default (privacy) | S | **1** |
| Darks, flats, bias | Darks at the current exposure, flats, flat darks, masters only (`cmd_capture.rs:28`, `:46`, `:80`), matched by gain, offset, exposure, temperature (`calkey.rs:78-90`) | Lights stay raw by design; calibrate in Siril or the like. Check that darks from Still mode work (same #515 path) | S | 1 |
| Cooler | Panel, temperature in headers, restore after restart, off when done | Never run on a real cooled camera for a whole night; QHY cooler untested | - | hardware |
| Filter wheel | Filter per recording and per lane, read back before the first frame (`capture.rs:355-378`) | A plan with several filters in turn: lanes are HDR/prominence shaped (2 to 6 lanes, `cmd_capture.rs:240`), usable but not named for it | M | 7 |
| Plate solve | astrometry.net on the last picture, index download, blind option (`engine/solve.rs:205-257`), WCS into the saved single | Never verified on a real star field ([#225](https://github.com/skyctl-space/skyctl/issues/225)); long focal length solving has a known weak case (`crates/server/src/starfind.rs:1-8`) | - | hardware, first clear night |
| Solve, sync, re-centre | Sync to the solution, with "then Go to" for Sun, Moon, planets (`solve.rs:347-413`, `web/src/components/SolveOverlay.tsx:45-46`) | "Then Go to" takes a body only (`solve.rs:406`): for a DSO it is solve, sync, Go to again by hand, solve again. No automatic loop to a tolerance | M | 2 |
| Autofocus on stars | Focuser sweep and parabola fit (`engine/cmd_devices.rs:198`, `engine/focus.rs:43`, `:135`) | The score is surface texture (RMS gradient) divided by brightness, made for the Sun and Moon (`crates/tracking/src/focus.rs:1-8`): meaningless on stars. No HFR or FWHM; the sweep's timing assumes a fast stream (90 s per phase, `focus.rs:38`). `starfind.rs` is a start for star detection | M | 3 |
| Focus by hand | Focuser pad, live view, Still Expose | No HFR number to judge by (comes with autofocus) | S | 3 |
| Meridian flip for a night target | Flip timeline and auto flip (`engine/flip.rs:96`) | `snapshot_pre` needs a detected disc (`engine.rs:403`), so auto and assisted flip cannot record a night target. By hand: pause the sequence, Go to the target again (the mount flips), solve, sync, Go to, resume. Needed: flip = pause, Go to the coordinates, re-centre by solve, resume. The AM3 stops tracking about 19 min past the meridian, so subs trail or are lost if nobody acts | M | 4 |
| Dithering | Pad moves with leases, guide pulses in the mount trait | Nothing moves the mount between subs, and no API lets a script do it in step with exposures. A nudge between bursts (`bursts` already waits between them) with a settle time and a seed | S to M | 5 |
| Preview stretch | Linear stretch to the 99.8th percentile (`crates/server/src/preview.rs:99-105`), histogram | A midtone or asinh auto-stretch for faint nebulae (display only) | S | 2 |
| Sun safety | Server guard on Go to (`goto_point.rs:104`) while the Sun is up | Nothing ends a sequence or tracking at dawn: a mount left tracking follows the sky into daylight | S | 4 |
| Altitude and pier limits | Go to refuses below -1 degrees (`goto_point.rs:156`); firmware limits of the mount | No minimum altitude, no stop when the target sinks during a sequence; forbidden positions ([#705](https://github.com/skyctl-space/skyctl/pull/705), draft) cover Go to only | M | 4 |
| End of night | Home when done, cooler off, power off ([#155](https://github.com/skyctl-space/skyctl/issues/155) not fully verified) | An end by time, altitude or dawn (today: frame count, duration or number of bursts) | S | 4 |
| Screen | Profile `other` and the Sky sheet's Tonight | The deep-sky UI behind `SKYCTL_DEEPSKY` does not exist; `deepsky` is a refused box mode (`crates/server/src/boxinfo.rs:137`) | L | 8 (in parallel) |
| Without guiding: exposure length | - | Unguided subs are limited by polar alignment and periodic error: expect tens of seconds, not minutes, at long focal lengths. No polar alignment aid in the app. Not measured on this mount | M (aid) | later |

## Order

1. Small fixes that make a night by hand possible: #515 for every job, target name in folder and `OBJECT`, FITS cards, api.md `fits`, a simulator test that runs Still mode, Go to a DSO, then a FITS sequence.
2. Re-centre loop (solve, sync, Go to the same id, repeat to a tolerance) and the faint-object stretch.
3. Star HFR and autofocus on stars.
4. Night safety: flip by coordinates, end at dawn or altitude, then home and cooler off.
5. Dither between subs.
6. to 8. Longer presets, filter plan, the deep-sky screen.

## To check at the telescope (first clear night, nothing run today)

Sequence from Still mode on the real camera at 10 to 60 s; plate solve and sync on stars (#225); a Go to to a DSO and how far off it lands; how long a sub stays round without guiding; the camera thread with long exposures.
