# PHD2 port research: reproducing PHD2's guiding in native Rust, and proving it behaves the same

<!-- rustflare-legacy:file: a dated research note of 2026-12; its body keeps the name RustFlare and the rustflare-* crate names of the time -->

**Status (2027-01-01):** not yet built as this note proposes. Main has a star guider written from PHD2's published description, not ported from its source (`crates/tracking/src/starguide.rs`, `starcal.rs`, `stardither.rs`, `guideassist.rs`, and a PHD2-format log writer in `guidelog.rs`, whose acceptance by PHD2 Log Viewer is unchecked; engine side in `crates/server/src/engine/star_*.rs`). There is no PHD2 golden-vector suite, no replay of PHD2's shipped logs, no `LICENSE.phd2` or PHD2 section in `NOTICE.md`, and no `crates/guide/`. The crate names below (`rustflare-*`) are the old ones: read `skyctl-*`. Owner's decision of 2026-12-31: a faithful core with the equivalence suite first.

Status: research of 2026-12-14 (first kept in the repository 2027-01-01). Read with `deep-sky-idea-2026-12-14.md` and `deep-sky-research-2026-12-14.md`. Nothing here was run on a mount or a sky; PHD2 itself was never run.

**Source read:** `OpenPHDGuiding/phd2` at commit `9174a18034f2423a5365bffea421b282a08f280c` (2026-11-16, "Alpaca bool fix (#1484)"), version string `2.6.14dev1` (`src/phd.h:81-82`), shallow clone in `.local/research/phd2`. All `file:line` references are to that commit.

**Harness built during this research** (all under `.local/research/phd2-harness/`, nothing installed): PHD2's own `guide_algorithm_hysteresis.cpp` and `guide_algorithm_resistswitch.cpp`, byte-identical copies (sha256 checked), compiled headless with Apple clang 21 against a 130-line shim `phd.h` (no wxWidgets), plus a 160-line Rust port (`port.rs`) written from the spec in section (b). Results:

| Test | Steps | Result |
|---|---|---|
| 200 closed-loop synthetic scenarios (periodic error, seeing, drift, gusts, backlash, dithers), 8 parameter sets, PHD2 code vs Rust port | 1,000,200 | **byte-identical** (`%.17g`), 11 s on a laptop |
| Same, PHD2 code built with FMA contraction (`-ffp-contract=fast`, what a release build may do on arm64) vs without | 500,000 | max difference 3.6e-15 px (stable settings), 0 decision flips |
| 3 deliberate bugs in the port (`<=`→`<` at "not getting worse", fast-switch threshold 3.0→3.01, `<`→`<=` at min-move), random inputs | 100 scenarios each | caught 0, 51, 0 of 100: **random continuous inputs miss boundary bugs** |
| Same mutants, inputs quantised to 0.1 px | 100 each | caught 31 and 25 of 100: **boundary vectors are needed** |
| 14 axes of 9 real guide logs shipped in PHD2's repo (`contributions/MPI_IS_gaussian_process/tests/gaussian_process/`), PHD2 code vs port | 29,800 | byte-identical |
| Same logs, PHD2 code vs the outputs the log recorded (3 decimals) | 29,800 | 79 steps (0.27%) differ by more than 0.0015 px; explained by 3-decimal rounding at the min-move boundary, parameter-change lines logged out of order, and logs from an older PHD2 that also logged the post-dither recentre move |

So approach (1) works, for real, at the algorithm level, today, with no wx; approach (2) is what made the port right the first time. Details in (c).

---

## (a) PHD2 code map

PHD2 is ~93,400 lines of C++ in `src/` (290 files), wxWidgets throughout; the guiding behaviour is a small part of it.

| File (lines) | What it does | GUI coupling | Pure function of numbers? |
|---|---|---|---|
| `guide_algorithm.h/.cpp` (114/145) | Base class: `result(input)`, `deduceResult()`, lifecycle hooks (`GuidingStopped/Resumed/Dithered/Enabled` all call `reset()`, `guide_algorithm.cpp:101-135`); smart default min-move | Low (config path, a spin control helper) | Yes, apart from `SmartDefaultMinMove` reading the frame |
| `guide_algorithm_hysteresis.cpp` (373) | Hysteresis (default RA) | Lines 215-373 are dialog panes; algorithm 42-167 | **Yes** (harnessed) |
| `guide_algorithm_resistswitch.cpp` (421) | Resist Switch (default Dec) | Panes from 246 | **Yes** (harnessed) |
| `guide_algorithm_lowpass2.cpp` (337) + `guiding_stats.cpp` (693, no wx at all) | LowPass2: windowed linear fit | Panes; stats are pure | Yes |
| `guide_algorithm_lowpass.cpp` (316) | LowPass (old, kept for compatibility) | Panes | Yes |
| `guide_algorithm_zfilter.cpp` (384) + `zfilterfactory.cpp` (260) | ZFilter: Bessel/Butterworth IIR designed from exposure factor | Panes | Yes |
| `guide_algorithm_gaussian_process.cpp` (1153) + `contributions/MPI_IS_gaussian_process/src/*` (~2,270) | "Predictive PEC" (the Gaussian-process algorithm, `mount.cpp:199-200`) | Wrapper is GUI-heavy; the core `GaussianProcessGuider` has no wx but needs **Eigen** and reads **`std::chrono::steady_clock`** directly (`gaussian_process_guider.h:74`, `.cpp:87-96, 328`) | Not without injecting time |
| `mount.cpp` (1956) | `MoveOffset` (the output pipeline), camera↔mount transforms, `FlipCalibration`, Dec compensation and pier-side/rotator/binning adjustment, calibration storage | Mixed: 139 `wx` mentions; logic in 879-1410 is numeric but calls `pFrame`, `pPointingSource`, `pConfig`, `GuideLog`, `EvtServer` | Logic yes, code no |
| `scope.cpp` (2412) | Calibration state machine (`UpdateCalibrationState`, 1224-1806), sanity checks (890-1007), `MoveAxis` limits and Dec guide mode (725-830), defaults (44-69) | Heavy (181 `wx`); dialogs from 2003 | Logic yes, code no |
| `backlash_comp.cpp` (1293) | Dec backlash compensation with adaptive pulse (36-620); backlash measurement tool (rest) | Medium; uses `wxGetCurrentTime()` for timestamps | Logic yes |
| `calstep_dialog.cpp` (335) | Calibration step and distance calculator (208-240) | Dialog | Two static functions are pure |
| `guider.cpp` (1957) | State machine (`UpdateGuideState`, 1261-1553), lock position, dither move (838-929), error averages (1065-1139) | Heavy (it is a wxWindow) | No |
| `guider_multistar.cpp` (1515) | Star finding per frame, mass check (52-180), distance/jump checker (601-700), multi-star averaging (720-921) | Heavy; mass and distance checkers use wall-clock ms | Checkers yes with injected time |
| `star.cpp` (1154) | Centroid, mass, SNR, HFD, auto-select | Light (`usImage`, `wxRect`) | Yes |
| `phdcontrol.cpp` (583) | Guide/dither/settle controller for the event server (153-216, 480-580) | Light; settle uses stopwatches | Yes with injected time |
| `event_server.cpp` (3057) | JSON-RPC and events on TCP 4400 | Network | n/a (bridge, not port) |
| `guidinglog.cpp` (742) | Guide log writer (format below) | Light | n/a |
| `gear_simulator.cpp` (2482) | Simulated camera and mount: star field, PE (default 5" amplitude), seeing (2" FWHM), drift, Dec backlash, stiction, "reverse Dec pulse on west side" (`gear_simulator.cpp:111-198, 2247`) | Heavy | Its model is a useful reference for our generator |
| `myframe.cpp` | Dither amount and modes (`DitherSpiral`, 2034-2135) | Heavy | Spiral and random draw are pure |

**Tests that exist:** no `tests/` directory and no unit tests for the core guider. The only test suite is the Gaussian-process contribution: four GoogleTest executables (`gaussian_process_test.cpp`, `math_tools_test.cpp`, `gp_guider_test.cpp`, `guide_performance_test.cpp`; `CMakeLists.txt:118, 145`; `contributions/MPI_IS_gaussian_process/CMakeLists.txt:96-134`; GoogleTest 1.14 fetched by `thirdparty/thirdparty.cmake:419-432`). `guide_performance_tools.h` already contains a **hand-copied, wx-free Hysteresis** and a log replayer that feeds real guide logs through it (the precedent for our approach). It ships **11 real guide logs** (`dataset01-03.csv`, `performance_dataset01-08.txt`, 390 to 4,313 lines) from HEQ5, AP, CGE2, Gemini mounts. `mount.cpp:755` has a `TEST_TRANSFORMS` self-check behind an `#ifdef`.

**Log formats.** The guide log (`PHD2_GuideLog_*.txt`, log version 2.5, `guidinglog.cpp:41`) is replayable: a header per section with every setting (`Mount::GetSettingsSummary`, `mount.cpp:1878-1942`: `xAngle`, `xRate` in px/s, algorithm and parameters, max durations, Dec guide mode, backlash comp, pier side, declination), calibration lines `Direction,Step,dx,dy,x,y,Dist` and `West calibration complete. Angle = .. deg, Rate = .. px/sec` (`guidinglog.cpp:478-504`), then one CSV row per guide step `Frame,Time,mount,dx,dy,RARawDistance,DECRawDistance,RAGuideDistance,DECGuideDistance,RADuration,RADirection,DECDuration,DECDirection,XStep,YStep,StarMass,SNR,ErrorCode` (`guidinglog.cpp:197, 558-586`) with 3 decimals, `DROP` rows for lost frames, and `INFO:` lines for dither, lock position, settling, parameter changes and server commands. `RAxxRawDistance` is exactly the algorithm's input and `xxGuideDistance` exactly its output (`mount.cpp:1063-1064`), so every row is an input/output pair. The debug log (`PHD2_DebugLog_*.txt`) has more (every `Debug.Write`: algorithm internals, BLC decisions, mass limits, transforms) but only 2 decimals and free text. The event server's `GuideStep` has the same 3 decimals (`event_server.cpp:2882-2905`).

---

## (b) The behaviour, as a spec

Units as in PHD2: offsets in guide-camera pixels, rates in px/ms, pulses in integer ms. "Mount x" is RA, "mount y" is Dec.

### b.1 Per-frame output pipeline (`Mount::MoveOffset`, `mount.cpp:978-1106`; `Scope::MoveAxis`, `scope.cpp:725-830`)

```
cam = star - lock                                  # guider_multistar.cpp:1031 (multi-star may replace it, only if smaller: :900)
hyp = |cam|; th = atan2(cam.y, cam.x)
x = cos(th - xAngle) * hyp                         # mount.cpp:1135-1179
y = sin(th - (xAngle + yErr)) * hyp                # yErr = norm_angle(xAngle - yAngle + pi/2), mount.cpp:1574
BLC.track(raw y)                                   # mount.cpp:1016
x' = algoX.result(x); y' = algoY.result(y)         # mount.cpp:1019-1030
xDir = x' > 0 ? WEST : EAST;  yDir = y' > 0 ? SOUTH : NORTH        # :1034-1035 (LEFT=WEST, DOWN=SOUTH, mount.h:46-57)
xms = floor(|x'| / xRateNow + 0.5)                 # ROUND, phd.h:122; xRateNow is the Dec-compensated rate
yms = floor(|y'| / cal.yRate + 0.5) (+ BLC pulse on a Dec reversal)
for each axis, RA first then Dec:
   Dec only: if mode NONE, or mode NORTH and dir SOUTH, or mode SOUTH and dir NORTH: ms = 0      # scope.cpp:747-752
   if ms > maxDuration[axis]: ms = maxDuration; limited = true                                    # :754-759, :781-786
   5 limited moves in a row in the same direction -> advisory alert (LIMIT_REACHED_WARN_COUNT, scope.cpp:63)
   if ms > 0: pulse(dir, ms)
```

Points to copy exactly: the transform is **not** a matrix inverse (with non-orthogonal axes it decomposes differently from our `img_to_axes`); the algorithm sees and remembers its output even when the Dec guide mode or the cap then changes what is sent (Hysteresis's `m_lastMove` is the unclipped output); **min-move is applied inside each algorithm, there is no separate minimum pulse**; a zero result sends nothing. Defaults (`scope.cpp:44-55`): max RA and Dec 2500 ms (range 50-8000 in the UI, `scope.cpp:47-51`), Dec mode Auto, RA Hysteresis, Dec Resist Switch.

### b.2 Hysteresis (`guide_algorithm_hysteresis.cpp`)

Parameters (`:42-46`, setters `:93-167`, UI `:229-248`): `minMove` default 0.2 px (invalid if < 0, UI 0-20 step 0.01), `hysteresis` default 0.1 (clipped to 0..0.99, UI in percent), `aggression` default 0.7 (0..2, UI 0-200%). State `lastMove = 0`.

```
result(in):                                       # :75-91
   r = ((1 - h) * in + h * lastMove) * aggression
   if |in| < minMove: r = 0
   lastMove = r ; return r
SetAggression also sets lastMove = 0              # :163
```

### b.3 Resist Switch (`guide_algorithm_resistswitch.cpp`)

Parameters: `minMove` 0.2 (invalid if <= 0, setting it also sets `side = 0`, `:179-200`), `aggression` 1.0 (0..1, UI 1-100%, `:207-232, 305`), `fastSwitch` true (`:53`). State: `history` = 10 zeros (`HISTORY_SIZE`, `.h:45`), `side` in {-1, 0, 1}.

```
result(in):                                       # :93-171
   push in to history, drop the oldest
   veto (r = 0) when:
     |in| < minMove                                                                 # :101
   if fastSwitch and sign(in) != side and |in| > 3 * minMove:                       # :107-121
     side = 0; history[0..7] = 0; history[7..10] = in
   d = sum of sign(h) over history entries with |h| > minMove                      # :125-131
   if side == 0 or sign(side) == -sign(d):                                          # :133
     veto if |d| < 3                       ("not compelling enough")
     oldest = h0 + h1 + h2 ; newest = h9 + h8 + h7 (summed in that order)
     veto if |newest| <= |oldest|          ("not getting worse")                   # :150
     side = sign(d)
   veto if side != sign(in)                ("must have overshot")                   # :161-164
   return (vetoed ? 0 : in) * aggression
```

This is the "direction-reversal decision" the owner asked to compare: log `side` after each step and compare it, not only the output.

### b.4 LowPass2, LowPass, ZFilter, Predictive PEC (summaries, port later)

- **LowPass2** (`guide_algorithm_lowpass2.cpp:72-121`): `minMove` 0.2, `aggressiveness` 80 (percent, UI 0-100). Window of 10 (auto-windowed `WindowedAxisStats`, x = step index). Fewer than 4 points: `in * a`. Else if `|in| > 4 * minMove`: `in * a` and clear history. Else `slope * n * a`, zeroed if opposite in sign to `in`. If `|r| > |in|`: `r = in * a`, and after more than 3 such rejects in a row clear history. Finally `|in| < minMove` gives 0. The fit uses running sums that are added and subtracted as the window slides (`guiding_stats.cpp:524-570, 685-693`): port the running sums, not a recomputed fit, or results differ in the last bits.
- **LowPass** (`guide_algorithm_lowpass.cpp:77-100`): median of the last 10 plus `slopeWeight` (5.0) times the slope, capped at the input, min-move 0.2.
- **ZFilter** (`guide_algorithm_zfilter.cpp:71-110, 132`): IIR on `(in + sumCorr)/gain`, order 4, Bessel (Butterworth if `4 * expFactor < 6`), corner `4 * expFactor` (default 2.0), min-move 0.1; returns filtered minus accumulated correction.
- **Predictive PEC** (RA only, `mount.cpp:228-229`; `gaussian_process_guider.cpp:260-370`): proportional `controlGain` 0.6 times input plus `predictionGain` 0.5 times a GP prediction of the gear error one exposure ahead, blended with a built-in hysteresis (`HYSTERESIS 0.1`, `:61`) until `2.0` periods have elapsed; period 200 s by default, re-estimated by FFT after 2 periods; 10 frames of proportional control after a dither (`MAX_DITHER_STEPS`, `:57`); dead reckoning when the star is lost (`deduceResult`, `:372-406`). Kernel defaults in `guide_algorithm_gaussian_process.cpp:55-74`. It is the only algorithm with a `deduceResult`; all others return 0 when the star is lost.

**Smart default min-move** (`guide_algorithm.cpp:64-69`): `max(0.1515 + 0.1548 / scale, 0.15)` px, `scale` in arc-seconds per pixel (0.2 if the focal length is unknown).

### b.5 Calibration (`scope.cpp:1072-1110, 1224-1806`)

Settings: step `calDuration` 750 ms (`scope.cpp:44`), distance `dist_crit` 25 px or `ceil(max(25, 20" / scale))` (`calstep_dialog.cpp:208-214`); the calculator proposes `ceil(min(total/12, total/6) / cos(dec) / 50) * 50` ms with `total = distance * scale / (15 * guideSpeed)` s (`calstep_dialog.cpp:230-240`); at the start the step is recomputed if binning or the mount's guide speed changed by more than 5% (`scope.cpp:1017-1070`). One state step per frame; each step sends at most one pulse. Note `a.Angle(b) = atan2(a.y - b.y, a.x - b.x)` (`point.h:64-110`).

```
WEST:  while |cur - start| < dist_crit: pulse WEST calDuration; fail "star did not move enough" after ~60 steps (MAX_CALIBRATION_STEPS, compare-then-increment, :1274)
       xAngle = start.Angle(cur)            # direction of EAST motion
       xRate  = dist / (steps * calDuration)                                         # :1290-1291
       RA parity from mount RA before/after (> 1" of RA, westward must decrease RA)  # :1293-1308
EAST:  return the same total time; pulse = floor(searchRegion / xRate) clamped to [calDuration, maxRa] if fast recentre, else calDuration  # :1322-1335
       (ST-4 only) advisory if east moved < 25% of west or > 30 deg off the reverse direction                                             # :1367-1384
       if Dec mode NONE: yAngle = xAngle + 90 deg, yRate = uncalibrated, done                                                              # :1391-1401
CLEAR_BACKLASH:                                                                                                                             # :1403-1537
       expected = xRate * calDuration * 0.6 (times decSpeed/raSpeed if they differ); maxPulses = max(8, 60000 / calDuration)
       pulse NORTH calDuration each frame; a move counts if >= expected and the cumulative distance grew; a reversal resets the count
       3 counted moves (BL_BACKLASH_MIN_COUNT): the last one becomes NORTH step 1
       out of pulses or cumulative >= dist_crit: continue if cumulative >= 3 px (BL_MIN_CLEARING_DISTANCE) else fail
NORTH: as WEST; yAngle = cur.Angle(start) (direction of NORTH motion), yRate = dist / (steps * calDuration)
       with "assume orthogonal": yAngle = whichever of xAngle +/- 90 deg is nearer, rate from the projected distance   # :1565-1583
       Dec parity from mount Dec (> 1")
SOUTH: return the north time; fast-recentre pulse = floor(0.8 * searchRegion / yRate) clamped [calDuration, maxDec]   # :1614-1629
NUDGE_SOUTH: up to MAX_NUDGES = 3 (`<=`, so 4 at most) extra south pulses while the remaining offset to the start is > 2 px,
       < dist_crit + backlash distance, within 40 deg of the reverse of the north vector, and still south of it;
       pulse = min(floor(min(decAmt, searchRegion) / yRate), calDuration)                                               # :1717-1770
COMPLETE: store declination, pier side, rotator angle, binning; sanity check; never rejects                              # :1774-1793
```

**Sanity checks** (`scope.cpp:890-1007`, advisory only): RA steps < 4 or 0 < Dec steps < 4 (`CAL_ALERT_MINSTEPS`); axes more than 12.5 deg from perpendicular; if declination known and within 60 deg and Dec compensation on, `|cos(dec) - xRate * (decSpeed/raSpeed) / yRate| > 0.20`; else, against the previous calibration at the same image scale and an xAngle within 5 deg, `|1 - oldYRate / newYRate| > 0.20`.

**Flip** (`Mount::FlipCalibration`, `mount.cpp:891-957`): `xAngle += pi`; `yAngle += pi` only if "Reverse Dec output after meridian flip" (`CalFlipRequiresDecFlip`, default false, `scope.cpp:103-104`; the pier-flip tool measures it, `pierflip_tool.cpp:198`); Dec parity inverted unless that option is set; pier side swapped. Applied automatically when guiding starts on the side opposite to the calibration (`mount.cpp:1338`).

**Adjustment at every guide start** (`mount.cpp:1253-1410`): alert if guide speeds changed by more than 5%; binning change scales both rates by `calBin / newBin`; rotator change rotates both angles; Dec compensation `xRateNow = xRate / cos(calDec) * cos(clamp(dec, +/-89 deg))` if enabled (default on, `scope.cpp:109`) and `|calDec| <= 60 deg` (`DEC_COMP_LIMIT`, `scope.cpp:68`), never stored.

### b.6 Backlash compensation (`backlash_comp.cpp`)

Off by default (`:379`). On a Dec reversal of an algorithm or recovery move, `pulseWidth` ms is added (`ApplyBacklashComp`, `:549-575`). Adaptive unless floor and ceiling are within 20 ms (`:415-430`): after a compensated reversal the next one or two raw Dec offsets are recorded (positive = undershoot); history of 10 events (`:116-120`); increase by the average first miss / yRate after two follow-ups if fewer than 3 stiction cases and fewer than 2 overshoots, at most +10% per change and below the ceiling (default 1.5 times the pulse); decrease on overshoot, at most -20% and above the floor (`:257-330, 478-547`). Settings: pulse 20-8000 ms (`:41-42`).

### b.7 Lost star, mass and jump checks

- **Find fails** (`star.cpp:126-475`): mass < 10, SNR < 3 (`SNR = mass / sqrt(mass/0.5 + sigma_bg^2 * n * (1 + 1/nbg))`, `:366`), HFD outside the limits, saturation, edge. While guiding: `StarLost` event, a `DROP` row, a dead-reckoning move (`MOVEOPTS_DEDUCED_MOVE`, which only Predictive PEC turns into a pulse), **guiding continues** (`guider.cpp:1340-1359`). While only selected: back to uninitialised. During calibration: "blundering on", no step taken (`:1333-1339`).
- **Mass change** (`guider_multistar.cpp:52-180`): median of the masses of the last 45 s (twice `DefaultTimeWindowMs` 22,500), needs 5 samples; reject if below `low * (1 - t)`, above `high * (1 + t)` or above `median * (1 + 2t)`; the low-water mark creeps 5% toward the median each frame; `t` = 0.5 (`:182`), enabled by default; masses divided by exposure under auto-exposure.
- **Jump check** (`guider_multistar.cpp:601-700, 1006`): off unless "tolerate jumps" is set (threshold 4.0); after any lost or rejected frame it is forced to 2.0 times the smoothed error for 5 s, then accepts (needs 10 frames of statistics; inactive while settling or paused).
- **Multi-star** (off by default, `:277`; up to 9 stars, stability sigma 5, `:184-192`): SNR-weighted mean of secondary-star displacements, used only if smaller than the primary's (`:720-921`).

### b.8 Dither and settle

- **Dither** (`myframe.cpp:2076-2135`): amount times scale (default 1.0); mode random by default (`:61`): `dRa = amount * U(-1,1)`, `dDec = raOnly ? 0 : amount * U(-1,1)` **in mount-axis pixels**; spiral mode: a deterministic square spiral (`:2034-2068`). If Dec mode is not Auto: RA only, unless North/South with settling, in which case Dec mode is Auto for the settle (`phdcontrol.cpp:174-196, 500-506`). The lock position moves by the transformed offset, trying the four sign reflections to stay inside the frame (`guider.cpp:864-895`); the algorithms are reset (`SetLockPosition` → `NotifyGuidingDithered` → `reset`, `guider.cpp:798-804`); the dither distance is added to the error averages at once (`:904-908`). **Fast recentre** (on by default, `guider.cpp:219`): pulses bypass the algorithms in steps of 0.7 times the search region (15 px) until under 0.5 px remains on both axes (`guider.cpp:912-919, 1485-1512`).
- **Error used by settle** (`guider.cpp:1065-1139`): `avg += 0.3 * (dist - avg)` per frame (RA-only distance in RA-only mode); 100 px if no star for 20 s.
- **Settle** (`phdcontrol.cpp:497-564`): per frame: count it; success if count reaches `frames` (99,999 from the event server, 10 for the old dither API); in range = star locked and error <= `pixels`; first in-range frame starts a stopwatch (or succeeds at once if `time` <= 0); success when consecutive in-range frames have lasted `time` whole seconds; any out-of-range frame restarts; failure when `timeout` whole seconds have passed (the check comes after the success checks). `time` and `timeout` are floored to integers (`event_server.cpp:1630-1640`). A second dither while settling is refused ("cannot ... while ... in progress", `phdcontrol.cpp:156-160`), the NINA pain point.

---

## (c) How to be sure the port behaves like PHD2

Use both ideas, in layers: the spec (2) gives the port, golden vectors (1) prove it, real logs catch what both missed, a closed-loop simulator checks the whole loop.

### c.1 Layer A: golden vectors from PHD2's own code (exact)

What it is: PHD2's unmodified algorithm `.cpp` files compiled against a shim `phd.h` (in-memory profile store, captured `Debug.Write`, empty GUI stubs; `WXUNUSED`, `wxString::Format`, `ArrayOfDbl`), driven by a CLI that reads a scenario (header with parameters, one input per line, `RESET`, `SET k=v`) and prints `input,output[,state]` with `%.17g`. **Done for Hysteresis and Resist Switch in this research** (`phd2-harness/harness.cpp`, `shim/phd.h`). It compiles in about 2 s; the files are copied verbatim because `#include "phd.h"` resolves next to the source first.

Feasibility of the rest, from reading the code:

| Piece | Harness effort | Blocker |
|---|---|---|
| LowPass, LowPass2, ZFilter | Small (add `guiding_stats.cpp`, `zfilterfactory.cpp`, the same shim) | None |
| Predictive PEC core | Medium | Eigen headers (not on this machine; header-only, can be fetched into `.local`), and a fake `steady_clock` (`-include fakeclock.h` redefining the `clock` typedef, or a one-line patch); the existing GoogleTest suite also needs GoogleTest |
| Calibration (`UpdateCalibrationState`), `FlipCalibration`, Dec comp, `MoveOffset`, `MoveAxis` | Medium-large: compile `scope.cpp`/`mount.cpp` with a bigger shim (`pFrame`, `pPointingSource`, `pCamera`, `GuideLog`, `EvtServer`, `ScheduleAxisMove` recording the pulse instead of sending it) or extract the functions by line range | Both files also contain dialogs: a stub set of ~40 wx types, or extraction. Plan 2-3 days |
| BLC | Medium (`wxGetCurrentTime` stub) | None |
| Mass checker, distance checker, settle controller | Small-medium (inject the ms clock) | Wall-clock reads |
| `Star::Find` | Medium (`usImage`, `wxRect`) | Synthetic star images needed |
| Guider state machine (`UpdateGuideState`) | Not worth it | A wxWindow; spec it and test the port in our simulator instead |

**Vectors:** (i) seeded closed-loop scenarios (the generator in `port.rs`: sinusoidal PE 0.5-6.5 px with period 200-600 s, seeing 0.05-0.85 px rms, drift, 1% gusts of 8 px, optional Dec backlash, a dither reset every 400 frames, 5,000 frames; plus parameter sweeps across the UI ranges); (ii) **boundary vectors**, because the mutation test showed random floats never hit `|in| == minMove` or `|newest| == |oldest|`: inputs quantised to 0.1 and 0.001 px, inputs exactly at minMove, 3 times minMove and their next floats, histories built to make `|d| = 3` and equal oldest/newest sums; (iii) state traces: Resist Switch `side`, Hysteresis `lastMove`, BLC pulse width, calibration state and every pulse with its ms.

**Storing them:** commit the generator's seeds and parameters, and per scenario the SHA-256 of PHD2's output plus a short head of the vector for diagnosis (a few kB in total), under `crates/<guider>/tests/phd2-golden/<phd2-commit>/`. CI runs only the Rust side (regenerates inputs from seeds, runs the port, compares hashes; on a mismatch it prints the first differing step). The C++ harness runs on a developer machine or in a manual workflow when PHD2's commit is bumped; it never needs to be in the default CI. CI cost: under 1 s for 10^5 steps.

**Tolerances:** the algorithms use only `+ - * fabs`: require **bit-exact** against our harness (built with `-ffp-contract=off`; Rust never contracts). Against a release PHD2 build the measured difference from FMA contraction is about 1e-15 px, so "behaves like PHD2" for continuous outputs is `|Δ| <= 1e-9 px` and **identical decisions** (zero/non-zero, sign, Resist Switch `side`, pulse ms after `ROUND`) except where an input lies within 1e-9 of a threshold. Calibration uses `atan2`/`cos`/`sin`/`acos`, whose last bit can differ between libm and Rust: angles within 1e-12 rad, rates within 1e-12 relative, step counts, directions and pulse ms identical.

### c.2 Layer B: real guide logs (realistic, approximate)

Feed `RA/DECRawDistance` through the port, compare with `RA/DECGuideDistance`, reset on `DITHER`/`SET LOCK POSITION`/`RESUME`, apply `Guiding parameter change` lines (percent values /100), skip `DROP` rows. Done in this research for the 9 logs in PHD2's repo (`replay_log.py`, `compare_logs.sh`): PHD2's code and the port agree with each other exactly; both agree with the logs to 0.0015 px on 99.73% of 29,800 steps. The rest are log artefacts: inputs are rounded to 3 decimals (a logged 0.150 can be 0.1496, under a min-move of 0.15, so one side says 0 and the other moves), the UI logs each spin-button click and its order relative to the step rows is not exact, and these 2017 logs come from a PHD2 that also logged the recentre move after a dither. So **logs are a regression and plausibility oracle (tolerance 0.0015 px, decision agreement >= 99.5%), never the exact oracle.** The calibration lines (`Direction,Step,dx,dy,x,y,Dist` and the reported angle and rate) can be replayed the same way: positions in, step decisions, angle and rate out (to the logged 1 decimal / 3 decimals).

How to get more: PHD2 users upload logs to the forum all the time (`log_uploader.cpp`). Ask for contributions under CC0 or BSD, anonymise profile and equipment names (logs carry no coordinates), keep 20-50 logs covering each algorithm, Dec modes, BLC, dithers, flips. Our PHD2 bridge should record every `GuideStep` event and the starting settings in a guide-log-compatible file, so its first users produce test data on night one.

### c.3 Layer C: closed-loop simulator (behaviour of the whole loop)

Parts proven one by one can still be wired differently (frame timing, pulse versus next exposure, Dec mode after a dither). Build one Rust simulator (star field optional; offsets are enough for the controller): PE (PHD2's simulator defaults: 5" amplitude, plus custom 2" / 240 s, `gear_simulator.cpp:148-163`), seeing 2" FWHM, drift, Dec backlash and stiction, cloud dropouts (mass drops), wind gusts, a meridian flip with and without Dec reversal, wrong calibration sign. Metrics per run: RA/Dec RMS, peak, number of pulses, settle time after dither, frames lost, and for the PHD2-equivalence claim: **same calibration result** (angle within 1e-12 rad, rate within 1e-12 relative, same step count) given the same position sequence, **same settle success frame index** given the same error sequence and frame times, **same Resist Switch decisions** frame by frame. These are checked by running the PHD2 harness pieces in lockstep with the simulator once (scenario files in, traces out), and thereafter by hashes.

### c.4 What cannot be tested without a real night

Star detection on real guide frames (hot pixels, OAG coma, saturation, satellites); real seeing and wind; whether real mounts honour short pulses and how they overlap RA and Dec pulses (PHD2 sends RA then Dec, `mount.cpp:1039-1049`; what drivers do with simultaneous pulses is driver-specific); Dec backlash and stiction of a real gear train; timing jitter of USB guide cameras on the Pi; flip handling on each mount (ADR 0037's AM3 finding applies here); RMS on sky against PHD2 on the same night (the honest final test: same mount, same night, alternate 30 minutes of each, or the guide camera split by our bridge). A night with PHD2 running on the owner's mount, logs saved, gives both a real oracle (Layer B) and a baseline.

---

## (d) Recommended Rust API

Principles: everything pure and time-injected like today's `rustflare-tracking`; PHD2's units at the algorithm boundary (pixels in, pixels out), a separate conversion to pulses; state machines that take a measurement and return actions; every decision explainable in an event (our `guide_correction` / `guide_response` diagnostics carry over).

```rust
// rustflare-core (L0): the trait both implementations (native, PHD2 bridge) satisfy.
pub struct Instant(u64 /* ns, monotonic, injected */);
pub struct Px(f64);                    // guide-camera pixels
pub enum AxisDir { RaPlus /*West*/, RaMinus /*East*/, DecPlus /*North*/, DecMinus /*South*/ }
pub struct Pulse { pub dir: AxisDir, pub ms: u32 }
pub enum GuideAction { Pulse(Vec<Pulse>), StartExposure, Nothing }
pub enum GuiderEvent { Step(StepRecord), StarLost(LostReason), CalibrationStep(..), CalibrationDone(Calibration, Vec<CalIssue>),
                       CalibrationFailed(String), SettleBegin, Settling { err_px: f64, in_range_s: f64 }, SettleDone(Result<(), String>), Alert(String) }

pub trait Guider {
    fn on_measurement(&mut self, now: Instant, m: Measurement) -> GuideAction;  // a star position or a loss, one per frame
    fn calibrate(&mut self, now: Instant) -> Result<(), GuiderError>;
    fn guide(&mut self, now: Instant, settle: Settle) -> Result<(), GuiderError>;
    fn dither(&mut self, now: Instant, px: f64, ra_only: bool, settle: Settle) -> Result<(), GuiderError>; // refuses while settling
    fn pause(&mut self, now: Instant, paused: bool);
    fn stop(&mut self, now: Instant);
    fn pointing_changed(&mut self, p: Pointing);           // dec, pier side, rotator angle, guide speeds, binning
    fn take_events(&mut self) -> Vec<GuiderEvent>;
    fn state(&self) -> GuiderState;
}
pub struct Settle { pub pixels: f64, pub time_s: u32, pub timeout_s: u32, pub frames: u32 }
```

The PHD2 bridge implements the same trait: `on_measurement` is unused (PHD2 measures), its events map to `GuiderEvent`, `dither` sends `dither` and waits for `SettleDone`.

Inside the native implementation (L2 crate, e.g. `rustflare-guide`):

```rust
pub trait AxisAlgorithm { fn result(&mut self, input_px: f64) -> f64; fn deduce(&mut self) -> f64 { 0.0 }
                          fn reset(&mut self); fn on_dither(&mut self, amt_px: f64) { self.reset() }
                          fn set_param(&mut self, name: &str, v: f64) -> bool; fn trace(&self) -> AlgoTrace; }
// Hysteresis, ResistSwitch, LowPass2, LowPass, ZFilter, (later) PredictivePec { clock: Instant injected }
pub struct Phd2Calibration { pub x_angle: f64, pub y_angle: f64, pub x_rate: f64 /*px/ms*/, pub y_rate: f64,
                             pub declination: Option<f64>, pub pier_side: PierSide, pub ra_parity: Parity, pub dec_parity: Parity,
                             pub rotator_deg: Option<f64>, pub binning: u16 }
pub fn camera_to_mount(c: &Phd2Calibration, cam: Vec2) -> Vec2;     // mount.cpp:1135
pub struct Calibrator { /* scope.cpp state machine */ } impl Calibrator { pub fn step(&mut self, pos: Vec2, mount: Option<RaDec>) -> CalStep }
pub struct OutputStage { max_ra_ms: u32, max_dec_ms: u32, dec_mode: DecMode, blc: Option<BacklashComp> }  // MoveOffset + MoveAxis
pub struct MassChecker, DistanceChecker, SettleTracker, DitherPlanner { mode: Random(rng seed) | Spiral }
```

Fitting the solar guider and diagnostics:

- Our solar `Guider` becomes another `AxisAlgorithm`-style controller plus its own front end (windowed mean, dead band, gain, drift feed-forward, self-boost, ADR 0049). Keep it; it answers a different problem (a disc measured at 10 Hz, judged every ~6 s). Share `OutputStage` only in spirit: our mounts take a speed and a duration (`GuideCommand`), PHD2 assumes a fixed guide rate and ms. Make the output stage produce `Pulse { ms }` at the mount's current guide speed and let our existing chunking (`MAX_PULSE_CHUNK` 2.5 s for the AM3) split it.
- Calibration: convert between ours and PHD2's (`rate px/s at 1x` vs `px/ms at the current guide speed`; directions as angles or unit vectors). Our divergence watchdog and trend rule (`guiding.rs:395-411`) and the pier-side rule (ADR 0037) are better than PHD2's advisory-only checks: keep them as a **separate safety layer** around the faithful core, switchable, so "faithful mode" stays provably identical while the default can be "PHD2 plus our watchdog".
- Diagnostics: every step emits a `StepRecord`, a superset of the PHD2 guide-log row plus the algorithm trace, also written as a PHD2-format guide log so PHD2 Log Viewer and the PHD2 community can read it.
- Time: an injected monotonic `Instant` everywhere; frames carry their mid-exposure time; no wall clock in the core.

---

## (e) Licence handling

PHD2 is BSD-3-Clause (`LICENSE.txt`: "Copyright (c) 2013-2019, Open PHD Guiding development team; Copyright (c) 2014-2015, Max Planck Society"), and each file carries its own BSD notice with its own holders: Hysteresis/ResistSwitch/LowPass2 "2012 Bret McKee" and "2006-2010 Craig Stark", `mount.cpp`/`guider.cpp` Bret McKee, `scope.cpp` Craig Stark, `backlash_comp.cpp` "2015 Bruce Waddington and Andy Galasso", `phdcontrol.cpp` "2013 Andy Galasso", `guiding_stats.cpp` and `calstep_dialog.cpp` Bruce Waddington, `guider_multistar.cpp` adds "2020 Bruce Waddington", `guide_algorithm_zfilter.cpp` "2018 Ken Self", the GP code "Max Planck Society".

- A port that follows the code line by line (as `port.rs` does, and as the faithful port should) is a derivative work. BSD-3 allows it, inside our MIT project, with three duties: keep the copyright notices and the conditions and disclaimer in the source (put the notice in the header of each ported file, naming the holders of the files it came from), reproduce them in the documentation of binary distributions (the `.deb`'s `/usr/share/doc/rustflare/`), and never use the names of PHD2, Stark Labs, Dad Dog Development, the Max Planck Society or the contributors to endorse or promote RustFlare without permission (saying "port of PHD2's algorithms, compatible logs" is a factual attribution; "PHD2-certified" is not).
- A clean-room (spec written by one person, code by another who never saw the source) is **not needed**: BSD imposes no copyleft. It would only matter if someone disputed copyright, and the attribution solves that. The spec-first method is still worth doing for correctness, not for the licence.
- Repo text, following the Vidoxide precedent: add `LICENSE.phd2` (the BSD text from `LICENSE.txt` plus the per-file holders listed above), a section in `NOTICE.md`:

> ## PHD2 (BSD-3-Clause)
> <https://github.com/OpenPHDGuiding/phd2>, commit `9174a180`. Copyright (c) 2006-2010 Craig Stark; (c) 2012 Bret McKee; (c) 2013-2019 Open PHD Guiding development team; (c) 2013 Andy Galasso; (c) 2013-2020 Bruce Waddington; (c) 2014-2015 Max Planck Society; (c) 2018 Ken Self. Licence text: `LICENSE.phd2`. The guide algorithms, calibration, backlash compensation, dither and settle logic in `crates/guide/` are ported from PHD2's `src/guide_algorithm_*.cpp`, `scope.cpp`, `mount.cpp`, `backlash_comp.cpp`, `phdcontrol.cpp`, `guider_multistar.cpp`. RustFlare is not affiliated with or endorsed by the PHD2 project.

  and the packaging step that installs `LICENSE.phd2` next to the others. The golden-vector harness (C++ copies of PHD2 files plus shim) is also BSD-covered: keep it out of the repository (fetched by a script at a pinned commit) or carry the notice with it. The real logs from PHD2's repository come under the same BSD licence; logs contributed by users need their own consent.

---

## (f) Staged plan (one owner plus coding agents)

| Stage | Content | Effort (person-weeks) |
|---|---|---|
| 0 | Pin the PHD2 commit; harness repo-script (fetch, verify sha, build); spec document reviewed against the source (this report's (b), extended) | 0.5 |
| 1 | `AxisAlgorithm` + Hysteresis, Resist Switch, LowPass2, LowPass, ZFilter; golden vectors incl. boundary sets; log replay test on the 9 shipped logs | 1.5 |
| 2 | Calibration state machine, transforms, flip, Dec compensation, sanity checks, output stage (caps, Dec mode, rounding), BLC; harness for `scope.cpp`/`mount.cpp` via a bigger shim; golden vectors for position sequences | 3 |
| 3 | Star measurement: centroid/mass/SNR/HFD (port `Star::Find` or take `seiza`'s and test it against PHD2's on synthetic stars), auto-select, mass and distance checkers, lost-star handling, multi-star | 2.5 |
| 4 | Guider state machine, dither (random and spiral, fast recentre), settle tracker, `Guider` trait, events, PHD2-format log writer; second camera in the engine (the deep-sky idea's gap 7) | 3 |
| 5 | Closed-loop simulator scenarios, our watchdog as an optional layer, UI basics (graph, target, settings with PHD2's names and ranges) | 2 |
| 6 | Real nights: side-by-side with PHD2 on the owner's mount, log comparison, fixes | 2 (calendar much longer: weather) |
| Later | Predictive PEC (Eigen-free GP in Rust, or `nalgebra`), with injected time and its own GoogleTest datasets as vectors | 3 |

Total to a faithful single-star guider with calibration, BLC, dither/settle: **about 14 person-weeks**, PPEC and weather excluded; more than the earlier "6-8 weeks" because it includes the harness, BLC, multi-star and the proof. Without LowPass/ZFilter/multi-star/BLC in a first release: about 9.

**Riskiest part:** star measurement and frame/pulse timing on real hardware (stages 3, 4, 6), not the algorithms, which proved portable bit for bit in an afternoon. A faithful controller on a worse centroid, or with pulses landing in the next exposure, will not guide like PHD2 whatever the vectors say. Second risk: a guide camera in the one-engine-thread design without stalling the imaging camera.

---

## (g) What not to copy

- **wxWidgets and the global singletons** (`pFrame`, `pMount`, `pCamera`, `pConfig`, `pPointingSource`) that every logic file reaches into; the worker-thread `ScheduleAxisMove` indirection. Our engine-owns-hardware rule replaces them.
- **Wall-clock reads inside logic** (`wxGetUTCTimeMillis` in the mass and distance checkers, `steady_clock` in the GP, stopwatches in settle): inject time.
- **Exceptions as control flow** (`throw THROW_INFO("not compelling enough")` to veto a move): plain returns.
- **Profile writes inside setters** (every `Set*` writes the registry): settings are data, persisted by the caller.
- **Advisory-only safety**: calibration sanity issues and "limit reached" are alerts, never actions; a wrong-sign Dec keeps guiding. Keep our divergence watchdog and pier-side rule (ADR 0037, ADR 0049) as an optional layer.
- **The random dither from `rand()`**: use a seeded RNG (reproducible tests, and it makes dither patterns loggable).
- **LowPass (v1)** and probably ZFilter for the first release: rarely used; port them only if the log corpus shows users.
- **The tools** (Guiding Assistant, Calibration Assistant, drift align, static PA, polar drift, star-cross test, lock-position shift, comet tracking, AO/step guiders, the 20+ camera and mount drivers): separate products or later.
- **The event-server protocol as our internal API**: the bridge speaks it; the native guider reports a dither while settling to the sequencer instead of failing it.

---

## (h) What I could not verify

- Behaviour of a real PHD2 build: PHD2 was never run; the golden vectors come from its source compiled with our shim and transcribed base-class methods (`GuidingDithered` etc., `guide_algorithm.cpp:101-135`, ten lines). A real build could differ if a wx type changes semantics (none used in the algorithm paths) or by FMA (measured: 1e-15 px).
- LowPass, LowPass2, ZFilter, Predictive PEC, calibration, BLC, mass/distance checkers, settle: specified from reading, **not harnessed**. Eigen and GoogleTest are not on this machine (wx 3.3 and Boost headers are, in Homebrew, unused).
- The 79 log mismatches were explained by inspection of a sample (rounding at min-move, parameter-change order, older-version recentre rows); not every one was traced. The logs' PHD2 version is unknown (headers trimmed, "phdlab_placeholder").
- How drivers handle RA and Dec pulses that overlap (ASCOM/INDI asynchronous pulse guiding); PHD2 issues them in sequence from its worker thread, but whether a driver returns before the pulse ends was not checked.
- Whether the guide-speed and pier-side values PHD2 reads (`pPointingSource`) exist on our mounts (the AM3 reports no pier side, AGENTS.md); Dec compensation and the automatic flip depend on them.
- `Star::Find` details between the peak search and the HFD limits (lines 200-300) were skimmed, not specified.
- Maintainers' stance on a Rust port or on reusing their shipped logs as fixtures (licence allows it; courtesy suggests telling them).
