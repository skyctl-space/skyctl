# PHD2 port research, round 2: calibration, pulse pipeline, flip, stars, dither/settle, the other algorithms

<!-- rustflare-legacy:file: a dated research note of 2026-12; its body keeps the name RustFlare and the rustflare-* crate names of the time -->

**Status (2027-01-01):** not yet built as this note proposes. Main has a star guider written from PHD2's published description, not ported from its source (`crates/tracking/src/starguide.rs`, `starcal.rs`, `stardither.rs`, `guideassist.rs`, and a PHD2-format log writer in `guidelog.rs`, whose acceptance by PHD2 Log Viewer is unchecked; engine side in `crates/server/src/engine/star_*.rs`). There is no PHD2 golden-vector suite, no replay of PHD2's shipped logs, no `LICENSE.phd2` or PHD2 section in `NOTICE.md`, and no `crates/guide/`. The crate names below (`rustflare-*`) are the old ones: read `skyctl-*`. Owner's decision of 2026-12-31: a faithful core with the equivalence suite first.

Status: research of 2026-12-14 (first kept in the repository 2027-01-01). Continues `phd2-port-research-2026-12-14.md` (round 1, which harnessed Hysteresis and Resist Switch only). Nothing here ran on a mount, a camera or a sky; PHD2 itself was never run as an application. Source: `OpenPHDGuiding/phd2` commit `9174a180` in `.local/research/phd2`; every `file:line` below is to that commit (`src/` unless stated).

**What this round did.** It extended the harness to PHD2's calibration state machine, sanity check, output stage (camera-to-mount transform, `MoveOffset`, `MoveAxis`, Dec guide mode, caps), meridian-flip handling, Dec compensation, adaptive Dec backlash compensation, LowPass, LowPass2, ZFilter, Identity, the star-mass checker, the settle tracker and `Star::Find`. It wrote a Rust port of all of them, about 1,200 lines in `.local/research/phd2-harness/r2/rs/`, and compared the two on 1,549 generated vector files. Every comparison is **byte-identical**. That includes 263 closed-loop calibration and guiding scenarios against a simulated mount: 66,190 frames, 42,965 pulses and 232 completed calibrations, with angle, rate, step count, parity, every pulse in ms, every status and alert text, and the backlash-compensation (BLC) pulse width frame by frame. On the 9 real guide logs, the output-stage formulas reproduce 14,406 of 14,407 camera-to-mount transforms and 11,711 of 11,714 pulse durations within the log's rounding. The Gaussian-process "Predictive PEC" (PPEC) was specified but not harnessed: Eigen is not on this machine, and its oracle reads the wall clock.

| Area | Harnessed | Vectors | Steps compared | Match | Tolerance |
|---|---|---|---|---|---|
| LowPass, LowPass2, ZFilter, Identity (+ Hysteresis, Resist Switch again) | yes, unmodified `.cpp` files | 800 | 967,351 input lines | byte-identical | `%.17g` |
| ZFilter filter design (`zfilterfactory.cpp`) | yes, unmodified | 12 designs | all coefficients | byte-identical **only after emulating the platform's FMA complex division** | `%.17g` |
| Calibration (West, East, clear backlash, North, South, nudge, complete), sanity check, step-size recompute | yes, verbatim line-range extracts | 263 closed-loop | 66,190 frames, 170,425 trace lines | byte-identical | `%.17g` floats, exact ints and texts |
| Output stage: transform, `MoveOffset`, `MoveAxis`, Dec modes, caps, limit alert | same | same 263 | 43,332 guide steps | byte-identical | same |
| Flip (`FlipCalibration`, auto-flip on pier side) | same | 45 flips in the 263 | | byte-identical | same |
| Dec compensation, guide-speed/pier-side alerts (`AdjustCalibrationForScopePointing`) | same | in the 263 | | byte-identical | same |
| Dec backlash compensation, adaptive (`backlash_comp.cpp`) | same | about 100 of the 263 with BLC | | byte-identical | same |
| Same calibration code built with FMA (`-ffp-contract=fast`) vs without | n/a | 263 | | **0 pulse differences**; 2 status texts differ in the last displayed digit (`dist=37.0` vs `37.1`) | decisions |
| Output stage vs the 9 real logs (formulas of the port, Python) | logs | 9 logs | 14,407 rows | transform 14,406/14,407; RA pulse 8,375/8,377; Dec pulse 3,277 + 59 explained by adaptive BLC of 3,337 | 3-decimal log rounding |
| Star-mass checker | yes, verbatim extract | 126 | 30,778 frames, 2,346 rejects | byte-identical | `%.17g` |
| Settle tracker (`SETTLE_WAIT`) | yes, verbatim extract | 200 | 22,296 frames, 481 settles, 115 time-outs | byte-identical | exact |
| `Star::Find` (centroid, peak, SNR, HFD, saturation) | yes, verbatim extract | 160 synthetic frames | 1,434 finds, all 6 result codes | byte-identical | `%.17g` |
| Dither (random, spiral, lock move, fast recentre) | no | | | spec only | |
| Multi-star refinement, AutoFind, distance (jump) checker | no | | | spec only (AutoFind and multi-star need images and are GUI-entangled) | |
| Guiding Assistant measurements, Calibration Assistant | no | | | spec only (formulas are short and pure) | |
| Predictive PEC (Gaussian process) | no | | | spec only: needs Eigen and an injected clock | |

**Boundary mutation test (the round-1 lesson).** Twenty mutants of the calibration port each changed one comparison or constant. Random scenarios alone caught 13 of the 20. Adding 23 targeted `edge-*` scenarios brought it to 18. These scenarios use exact binary step sizes so that a distance lands exactly on a threshold: 25 px, a backlash move of exactly 0.6 times the RA step, exactly 3 px of cumulative clearing, a residual of exactly 2.0 px before nudging, equal distance to both perpendiculars, 12.25 and 12.75 deg of non-orthogonality, and rate ratios of 1.19 and 1.21. Each of those mutants is caught by 1 to 123 of the 263 scenarios. Two mutants are never caught:

- `avg <= -0.1` → `< -0.1` in the BLC: it needs an average miss of exactly -0.1, which a closed loop does not produce.
- `floor(x + 0.5)` → `x.round()`: the two differ only at 0.49999999999999994.

For the algorithms, the LowPass2 mutants were caught by 90 to 160 of 160 files. The ZFilter `<` → `<=` at min-move is equivalent in practice: an infinite impulse response (IIR) output never lands exactly on min-move.

Run everything with `.local/research/phd2-harness/r2/run_all.sh`. It verifies the sources, extracts, builds and compares, in about 70 s.

---

## 1. How the harness was extended (and what is not PHD2's code)

Everything is under `.local/research/phd2-harness/r2/`. Nothing was installed. Toolchains: Apple clang 21 and the repo's Rust in `.local/`.

- `sync.sh` copies 18 PHD2 files into `phd2src/` and checks them against `sources.sha256`. It refuses to run if the clone is not at `9174a180` or has local changes. PHD2's files are never edited.
- Algorithm files (`guide_algorithm_*.cpp`, `zfilterfactory.cpp`, `guiding_stats.cpp`) are compiled **whole and unmodified** against `shim_algo/phd.h` (121 lines). The shim is round 1's, plus a variadic `wxString::Format` that turns string arguments into `const char*`.
- `scope.cpp`, `mount.cpp`, `backlash_comp.cpp`, `guider_multistar.cpp`, `phdcontrol.cpp`, `star.cpp` and `calstep_dialog.cpp` mix logic with dialogs. Compiling them whole would need about 40 wx types. Instead `extract.sh` copies **30 verbatim line ranges** into `gen/*.inc`, each prefixed with a `#line` directive, and records each range's SHA-256 in `gen/ranges.sha256`, so a later PHD2 commit that moves code is noticed. Examples: `scope.cpp:1224-1806` (the whole calibration state machine), `scope.cpp:725-838` (`MoveAxis`), `mount.cpp:978-1087` (`MoveOffset`), `mount.cpp:1253-1410` (the adjustment at guiding start), `backlash_comp.cpp:41-583`, `star.cpp:41-483`.
- `shim_cal/phd.h` (273 lines) declares `Mount` and `Scope` **by hand**, with the member names of `mount.h`/`scope.h`. It uses PHD2's own `point.h`, `guide_algorithm*.h`, `guiding_stats.h`, `backlash_comp.h` and the extracted `mount.h:46-151` types. `wxClip`, `wxMin` and `wxMax` have wx's semantics (three template types, so an `int` against an `unsigned` compares as unsigned, as in real wx). Every alert and status message goes into a list the harness prints.
- **Transcribed, not PHD2's code:** the guider loop that drives the extracts, from `guider.cpp:960-1050` (`SetState`) and `:1261-1553` (`UpdateGuideState`). `BeginCalibration` takes the position of the frame on which calibration is requested, `UpdateCalibrationState` runs from the next frame, guiding starts on the frame calibration completes, and the first guide step comes on the frame after. The pieces not reproduced are listed in section 14. Also transcribed: the guide-algorithm base class (`guide_algorithm.cpp:35-145`, as in round 1); the calibration-details profile keys, kept as a struct (`mount.cpp:1595-1648` and `:1781+` format them as text); `AlertLimitReached`, stubbed to one line; the simulated mount.
- **The simulated mount**, identical in C++ and Rust, works in camera pixels:
  `position = p0 + w × (net West ms) + n × (Dec gear output ms) + drift × frame + noise`.
  East pulses count `eastScale` times. The Dec gear has a dead band of `blMs` ms (`out = clamp(out, shaft − blMs, shaft)`), and South counts `decScale` times. A flip negates `w`, and also `n` for a mount whose Dec runs reversed on the picture after the flip. The mount reports its guide speeds, coordinates (from the pulses, with RA and Dec parity), declination and pier side when configured. Noise values are in the scenario file, so no random-number generator has to agree between languages.
- Floating point: built with `-ffp-contract=off` (Rust never contracts). Two platform details had to be matched; see the quirks in section 9.

---

## 2. Calibration, in full (`scope.cpp`)

**Coupling:** the logic is a pure function of (positions, settings, mount answers). The code reaches `pFrame` for status, alerts and `ScheduleAxisMove`, `pPointingSource` for coordinates, speeds, side and declination, `pCamera` for binning, `GuideLog`, `EvtServer` and the profile. It is medium-coupled, and was harnessed through extracts.

**Settings and defaults** (`scope.cpp:44-69, 82-110`; `calstep_dialog.h:76-77`):

| Setting | Default | Range / notes |
|---|---|---|
| step `m_calibrationDuration` | 750 ms | must be > 0, else 750 (`:146-169`) |
| distance `m_calibrationDistance` | 25 px | > 0, else 25 (`:171-193`); recommended `ceil(max(25, 20"/scale))` (`calstep_dialog.cpp:208-215`) |
| `MAX_CALIBRATION_STEPS` | 60 | compare-then-increment: the 62nd frame fails after 61 pulses |
| `CAL_ALERT_MINSTEPS` | 4 | sanity |
| orthogonality / rate tolerances | 12.5 deg / 0.20 / 0.20 | sanity |
| `MAX_NUDGES` | 3 | `<=`, so up to 4 nudges |
| `NUDGE_TOLERANCE` | 2.0 px | |
| `DEC_COMP_LIMIT` | `π/2 × 2/3` (60 deg) | |
| `BL_BACKLASH_MIN_COUNT` / `BL_MAX_CLEARING_TIME` / `BL_MIN_CLEARING_DISTANCE` | 3 / 60,000 ms / 3 px | `scope.h:131-136` |
| `AssumeOrthogonal` | false | |
| `CalFlipRequiresDecFlip` ("Reverse Dec output after meridian flip") | false | |
| `UseDecComp` | true | |
| fast recentre / search region | on / 15 px | `guider.cpp:219`, `guider_multistar.cpp:186` |

**Start** (`BeginCalibration`, `:1072-1109`):
1. `CheckCalibrationDuration` (`:1017-1070`). If the binning changed since the last calibration, the distance becomes `GetCalibrationDistance(focal, pixel, binning)`. If the mount's RA guide speed differs by more than 5% from the one stored with the last calibration, the step becomes `GetCalibrationStepSize(focal, pixel, binning, speedX, 12, dec = 0, distance)` (`calstep_dialog.cpp:226-241`):
   ```
   scale = 206.265 × pixel × bin / focal
   total = distance × scale / (15 × speedX)        # seconds
   pulse = min(total/6 × 1000, total/12 × 1000 / cos(dec))
   step  = ceil(pulse / 50) × 50                   # ms, rounded up to 50
   ```
2. `ClearCalibration()`; the initial location is the current position; state GO_WEST.

**State machine** (`UpdateCalibrationState`, `:1224-1806`). It runs once per frame. Each call sends at most one pulse, through `ScheduleAxisMove` with `MOVEOPTS_CALIBRATION_MOVE`, so no cap, Dec mode or BLC applies. `a.Angle(b) = atan2(a.y − b.y, a.x − b.x)` (`point.h:93-110`).

```
on every call: if start invalid: start = cur; startCoords = mount RA/Dec
   dx, dy = start − cur ; dist = |start − cur| ; crit = distance setting

GO_WEST (:1264-1341):
   record step; if dist < crit:
       if steps++ > 60: FAIL "RA Calibration Failed: star did not move enough"
       pulse WEST step; status "West step %3d, dist=%4.1f"; return
   xAngle = start.Angle(cur)                   # the reverse of the West motion
   xRate  = dist / (steps × step)              # px/ms; int product
   raParity: if coords known: dRA = end − start (hours); < −1" → EVEN; > +1" → ODD; else UNKNOWN
   remaining = steps × step
   recenter  = fastRecenter ? clamp(floor(searchRegion / xRate), step, maxRa) : step
   steps = ceil(remaining / recenter); eastStart = cur; → GO_EAST (falls through)

GO_EAST (:1343-1422):
   if remaining > 0: d = min(recenter, remaining); pulse EAST d; remaining −= d; steps−−; return
   if !CanPulseGuide (ST-4 cable): advisory if east moved < 25% of west or > 30 deg off the reverse vector
   steps = 0; start = cur; dist = dx = dy = 0
   if DecMode == NONE: yAngle = norm(xAngle + π/2); yRate = 123e4 ("uncalibrated"); state COMPLETE; return
       # completes on the NEXT frame
   marker = cur; expected = xRate × step × 0.6 × (decSpeed/raSpeed if known, non-zero and different)
   maxPulses = max(8, 60000 / step)   # integer division
   → CLEAR_BACKLASH (falls through)

CLEAR_BACKLASH (:1424-1537):
   delta = |marker − cur|; cum = dist (from start)
   if steps == 0: pulse NORTH step; steps = 1; return
   if delta >= expected: accepted = (accepted == 0 || cum > lastCum) ? accepted + 1 : 0
   else if cum < lastCum: accepted = 0
   if accepted < 3:
       if steps < maxPulses && cum < crit:
           pulse NORTH; steps++; marker = cur; startCoords = coords; lastCum = cum; return
       elif cum >= 3: steps = 0; start = cur; dist = 0       # go on; North starts from here
       else: FAIL "Backlash Clearing Failed: star did not move enough"
   else: steps = 1; start = marker; dist = |marker − cur|    # the last clearing move is North step 1
   blMoved = |marker − initial|; → GO_NORTH

GO_NORTH (:1539-1633): as GO_WEST with NORTH pulses, failing "DEC Calibration Failed: star did not move enough"
   assumeOrtho: a1, a2 = norm(xAngle ± π/2); m = cur.Angle(start)
                yAngle = |norm(a1 − m)| < |norm(a2 − m)| ? a1 : a2       # tie → a2
                yRate = dist × cos(m − yAngle) / (steps × step)
   else:        yAngle = cur.Angle(start)        # direction of North motion (note: reversed from RA)
                yRate = dist / (steps × step)
   decParity: dDec > 1" → EVEN, < −1" → ODD
   recenter = fastRecenter ? clamp(floor(0.8 × searchRegion / yRate), step, maxDec) : step
   → GO_SOUTH

GO_SOUTH (:1635-1715): return the North time (not the clearing time) in recenter pulses
   (the "little south movement" advisory here is computed but only logged: the alert is commented out, :1689-1694)
   northCos = (initial − southStart)/|…|;  totalSouth = MountCoords(southStart − cur).y
   → NUDGE_SOUTH

NUDGE_SOUTH (:1717-1772):
   amt = |cur − initial|; cosθ = ((cur − initial)/amt) · northCos; θ = acos(cosθ)
   if |θ° − 180| < 40 && steps <= 3 && amt > 2.0 && amt < crit + blMoved:
       decAmt = MountCoords(cur − initial).y
       if decAmt × totalSouth > 0:
           pulse SOUTH min(floor(min(|decAmt|, searchRegion) / yRate), step); steps++; return
   → COMPLETE

COMPLETE (:1774-1793): cal.declination = mount dec (rad) or 997; pierSide; rotatorAngle; binning
   SetCalibration; details (step counts, guide speeds deg/s, focal, image scale, orthoError, origBinning, origPierSide)
   sanity check; "Calibration complete"
```

`MountCoords` (`:1185-1193`) is the same decomposition as the guiding transform:
```
hyp = |v|; θ = atan2(v)
x = hyp × cos(θ − xA)
y = hyp × sin(θ − (xA + norm(xA − yA + π/2)))
```

**What the angle and rate really are.** They are a two-point estimate: start and end of the run. There is no fit through the steps, which are only logged. The rate is the total distance divided by the total pulse time, so a frame of noise at the last step goes straight into both. The East and South moves measure nothing; they only return the star.

**Sanity check** (`SanityCheckCalibration`, `:890-1007`). It is advisory only and alerts on the first issue found, in this order:
1. **Steps:** RA steps < 4, or 0 < Dec steps < 4.
2. **Angle:** `| |norm(xA − yA)| − 90° | > 12.5°`.
3. **Rates:** declination known, Dec calibrated, `|dec| <= 60°` and Dec compensation on: `|cos(dec) − xRate × (decSpeed/raSpeed or 1) / yRate| > 0.20`.
4. **Different:** only if none of the above, a previous calibration exists, the image scale is within 0.1, and the xAngle is within 5°: `|1 − oldYRate/newYRate| > 0.20`.

The issue type is stored as `last_issue`. Each issue type has a per-profile "don't show again" key (`:840-868`). The calibration is kept whatever the issue.

**Data structure and profile serialisation.** Calibration (`mount.h:83-97`), under `/scope/calibration/` (`mount.cpp:1572-1592`):

| Key | Unit / meaning |
|---|---|
| `xRate`, `yRate` | px/ms at the calibration guide speed; `yRate = 123e4` means Dec not calibrated |
| `xAngle`, `yAngle` | rad |
| `declination` | rad, 997 = unknown |
| `pierSide` | −1, 0 East, 1 West |
| `raGuideParity`, `decGuideParity` | 1 even, −1 odd, 0 unknown |
| `rotatorAngle` | deg, −1 = unknown |
| `binning`, `timestamp` | |

Details (`:1595-1648`):

| Key | Unit / meaning |
|---|---|
| `focal_length`, `image_scale` | |
| `ra_guide_rate`, `dec_guide_rate` | **deg/s** as ASCOM reports them; −1 if unknown or implausible (outside 0.1-1.2 × sidereal, `scope.cpp:1919-1944`) |
| `ortho_error` | |
| `orig_binning`, `orig_timestamp`, `orig_pierside` | |
| `ra_steps`, `dec_steps` | text `"{dx dy}, …"` to 0.1 px |
| step counts, `last_issue` | |

"Calibration Details" (`calreview_dialog.cpp`) only displays these. The guide log writes `xAngle`, `xRate` and the rest (`mount.cpp:1878-1942`). Its `xRate` is the **Dec-compensated** rate in px/s (`mount.h:380-383`), which the log checker relies on.

**Calibration Assistant** (`calibration_assistant.cpp`, spec only): suggests HA ±5° and Dec 0 (raised if the equator is below 30° altitude, `:477-534`); warns below 0.5× guide speed or a step 30% off the recommendation (`:304-360`).

**Differences from ours** are in section 8.

---

## 3. The pulse pipeline (`mount.cpp`, `scope.cpp`, `backlash_comp.cpp`)

**Coupling:** pure numbers, apart from the `ScheduleAxisMove` worker-thread indirection and the alerts. Harnessed.

```
MoveOffset(ofs, opts)   (mount.cpp:978-1087)
  if opts has ALGO_DEDUCE: x, y = algoX.deduce(), algoY.deduce(); if both 0: return    # only PPEC deduces
  else:
     mount = camera_to_mount(ofs.camera)                    # :1135-1179, below
     BLC.track(opts, mount.y)                               # raw Dec offset, before the algorithm
     if opts has ALGO_RESULT: x = algoX.result(mount.x); y = algoY.result(mount.y)
  xDir = x > 0 ? WEST : EAST ;  yDir = y > 0 ? SOUTH : NORTH
  msX = floor(|x / xRateNow| + 0.5)                         # xRateNow: Dec-compensated, never stored
  MoveAxis(xDir, msX, opts)
  msY = floor(|y / yRate| + 0.5);  BLC.apply(opts, y, &msY) # adds the BLC pulse on a Dec reversal
  MoveAxis(yDir, msY, opts)                                 # RA first, then Dec

camera_to_mount(c):  hyp = |c|; θ = atan2(c)
   x = cos(θ − xAngle) × hyp
   y = sin(θ − (xAngle + yErr)) × hyp,   yErr = norm(xAngle − yAngle + π/2) (set by SetCalibration, :1544-1593)

MoveAxis(dir, ms, opts)   (scope.cpp:725-838)
  only for ALGO_RESULT | ALGO_DEDUCE moves:
     Dec: if mode OFF, or (SOUTH and mode NORTH), or (NORTH and mode SOUTH): ms = 0
     if ms > maxDur(axis): ms = maxDur; limited
     5 limited moves in a row in the same direction → AlertLimitReached
         (throttled to 30 s, deferrable 120 s, :645-723)
  if ms > 0: driver.Guide(dir, ms)
```

- **Aggressiveness, hysteresis and min-move** live inside the algorithms (round 1, b.2-b.3; LowPass, LowPass2 and ZFilter in section 7). There is no separate minimum pulse: a 0.4 px result at 0.0044 px/ms is a 91 ms pulse.
- **Max duration:** default 2500 ms on each axis, UI range 50-8000.
- **Recovery and calibration moves are not capped and ignore the Dec guide mode.** The fast recentre after a dither is a `RECOVERY_MOVE` (`mount.h:136-142`). It goes North in a "South only" setting and can exceed the cap.
- **Dec guide mode:** Off, Auto (default), North, South. Setting a mode other than Auto disables BLC ("no recovery from over-shoots", `scope.cpp:314-322`). Dithers in a one-direction mode are RA only, unless settling is requested; see section 5.
- **"Reverse Dec output after meridian flip"** is `CalFlipRequiresDecFlip`. It affects only the flip (section 4), not individual pulses.
- **Rates:** px/ms at the guide speed used during calibration. Nothing rescales them when the guide speed changes. `AdjustCalibrationForScopePointing` only alerts ("Mount guide speeds are different…", `mount.cpp:1265-1290`) on a change of more than 5% on either axis, and the next calibration recomputes the step (section 2).

**Dec backlash compensation** (BLC, `backlash_comp.cpp`). Off by default. The pulse is 20-8000 ms, set by the user or the Guiding Assistant.

```
SetCompValues(req, floor, ceil)   (:415-429)
   pulse = wxClip(req, 0, 8000)                         # negative → 0
   floor = (floor > pulse || floor < 20u) ? 20 : floor  # unsigned compare: a NEGATIVE floor is kept
   ceil  = ceil < pulse ? (int)min(1.5 × pulse, 8000) : min(ceil, 8000)
   fixed = |ceil − floor| < 20                          # fixed size: never adapts
   if pulse > maxDec && active: maxDec = pulse          # raises the user's Max Dec duration

apply(opts, y, &ms)   (:549-583): only moves with USE_BLC, active, pulse > 0, y != 0
   if lastDir != NONE && dir(y) != lastDir: ms += pulse;
       record an event (algorithm moves) or close the window (others)
   lastDir = dir(y)            # updated even when the Dec mode zeroes the pulse

track(opts, rawY)   (:478-547), before the algorithm on each guide step:
   a non-BLC move (calibration) resets lastDir; a non-algorithm BLC move closes the window
   if window open && !fixed:
       miss = (dir(rawY) == lastDir) ? |rawY| : −|rawY|    # + undershoot, − overshoot
       add to the current event (up to 3 entries: trigger, 1st and 2nd follow-up)
       2nd entry > minMove: initial under/overshoot; 3rd entry < 0 after a positive 2nd: stiction
       adjust = AdjustmentNeeded(miss, minMove(Dec algorithm), yRate)        # :257-368
       if adjust: nominal = pulse + adj
                  new = nominal > pulse ? min(ROUND(min(1.1 × pulse, nominal)), ceil)
                                        : max(ROUND(max(0.8 × pulse, nominal)), floor)
                  SetCompValues(new, floor, ceil)

AdjustmentNeeded, over the last 10 events (only when |miss| >= minMove):
   corr = floor(|avgInitialMiss| / yRate)          # floor, not round: floor(x) + 0.5 then (int)
   miss > 0: if avgInitialMiss > 0 and the event has 3 entries and stiction <= 2 and overshoots < 2: +corr
             if avgInitialMiss <= 0: close the window
   miss < 0: if this event saw stiction and stiction count > 1: −floor(|avgStiction| / yRate), drop the oldest stiction event
             elif overshoots > undershoots and index >= 4: −corr, drop the 2 oldest overshoots
             elif avgInitialMiss <= −0.1: −corr
             else close the window
```

The Guiding Assistant's backlash measurement (`BacklashTool`, `:620+`, spec only) clears North with 500 ms pulses, steps North then South the same total, and takes the difference corrected for the measured Dec drift.

---

## 4. Meridian flip (`mount.cpp:891-957, 1253-1410`)

**Coupling:** pure, given the pier side and declination from the mount. Harnessed.

```
At every guiding start (guider.cpp:1020-1040 → AdjustCalibrationForScopePointing):
   alert if the guide speeds changed > 5% since calibration
   alert if the mount now reports a pier side but the calibration has none
   binning changed: rates × calBin/newBin
       (the image-scale ratio uses INTEGER division binning / cal.binning, :1319)
   if pier side is the opposite of the calibration's (both known): FlipCalibration()
   rotator moved > 0.05 deg: both angles −= delta
   Dec compensation (section 6)

FlipCalibration():  requires IsCalibrated
   x' = norm(xAngle + π)
   y' = norm(yAngle_derived + (reverseDecOutput ? π : 0))      # yAngle_derived = norm(xA − yErr + π/2)
   pierSide' = opposite
   decParity' = reverseDecOutput ? decParity : opposite(decParity)
   rates, declination, binning, RA parity unchanged; stored like a new calibration;
   status "CAL: East(a,b)->West(c,d)"
```

- **What triggers it:** only the pier side the mount reports (ASCOM `SideOfPier`, INDI `TELESCOPE_PIER_SIDE`), compared at guiding start. The declination guide direction is never observed. The "Meridian Flip Calibration Tool" (`pierflip_tool.cpp:198`) is the only place PHD2 measures whether the Dec output must be reversed. It calibrates on both sides and stores the option. **With an unknown pier side** (calibration or mount), nothing is flipped and guiding starts with the pre-flip calibration; harnessed in `edge-flip-unknown-pier`. That is our ADR 0037 failure (issue #304) on the ZWO AM3, which reports no pier side.
- **What flips:** the RA direction always. The Dec direction on the picture only with "reverse Dec output" set: the PHD2 setting says the mount keeps sky North as North, so the picture's Dec reverses. The default `false` encodes the ASCOM convention that a GEM's North pulse moves the sky the other way after a flip, which cancels the picture's half turn. Dec parity is inverted unless the option is set.
- **What does not flip:** rates, the guide algorithms' state (they are reset by the stop and restart, `mount.cpp:1680-1700`), BLC direction state (reset at stop), the orthogonality error (preserved, since x and y rotate together).

**Our AM3 finding mapped to PHD2:** the RA direction turned about 154° and Dec about 7° (ADR 0037 addendum). That is exactly PHD2's default flip (`reverseDecOutput = false`). PHD2 would do the right thing on the AM3 **if it knew the pier side**, which the AM3 does not report.

---

## 5. Dither and settle

**Coupling:** the dither and lock-move code is GUI-free numerically but lives in the wxWindow `Guider`. Settle is pure with injected time. **Settle was harnessed**; dither is specified only.

**Dither** (`myframe.cpp:2017-2135`, `guider.cpp:838-929`, `phdcontrol.cpp:153-216`):

- Amount: `amount × ditherScale` (scale default 1.0), in mount-axis pixels.
- Random mode (default): `dRa = amount × U(−1,1)`, `dDec = raOnly ? 0 : amount × U(−1,1)`, from the C library's `rand()`, which is not seedable through the API.
- Spiral mode: a square spiral reset at every guiding start (`:2017-2068`). RA only gives x = 0, 1, −1, −2, 2, 3, … The step on each axis is `amount × (−1, 0 or 1)`, rotated whenever `x == y`, or `x > 0 && x == −y`, or `x <= 0 && y == 1 − x`.
- RA only: from the server request, or the UI's "RA only", or forced when the Dec mode is Off. When the Dec mode is North or South and settling is requested, Dec dithers anyway and the Dec mode is temporarily Auto until settle finishes (`phdcontrol.cpp:174-196, 500-506, 569-576`).
- `MoveLockPosition`: mount offset → camera offset through `TransformMountCoordinatesToCameraCoordinates`. That transform uses **only** xAngle, and mirrors when `|yErr| > 90°` (`mount.cpp:1181-1223`), so the orthogonality error is ignored. It tries the 4 sign reflections in the order (+,+), (−,+), (+,−), (−,−) and takes the first lock position at least `searchRegion + 1` from every edge; failing that, the one furthest from the edge. Then:
  - `SetLockPosition`, which resets the algorithms through `NotifyGuidingDithered`;
  - the camera distance and the RA distance are **added** to all four error averages at once;
  - if fast recentre is on and the distance is non-zero: remaining = |mount offset|, step = 0.7 × searchRegion along it.
- Fast recentre, per frame (`guider.cpp:1485-1512`): `step = min(remaining, step)` per axis, sent as `RECOVERY_MOVE` (algorithms bypassed, no caps, no Dec mode, BLC applied, algorithms told through `DirectMoveApplied`, a no-op except for PPEC). It ends when both remaining components are < 0.5 px, and then the error average is reset.
- A dither during settling is refused: "Cannot initiate dither while dither is in progress" (`phdcontrol.cpp:120-124, 156-160`).

**Error average used by settle** (`guider.cpp:1065-1139`), per accepted frame while guiding:
```
avg   += 0.3   × (d − avg)                       # d = camera distance (RA-only: |mount x|)
avgLong: mean of the first 9, then += 0.045 × (d − avgLong)
CurrentError = 100 px if no star for more than 20 s (wall clock, whole seconds)
```

**Settle** (harnessed, `phdcontrol.cpp:497-567`). On dither or guide: Dec mode override, then `inRangePrior = false`, `frames = dropped = 0`, timeout stopwatch started (at the dither, not at a frame). Per guide frame:

```
frames++; if !locked: dropped++
if frames >= settle.frames: SUCCESS                       # checked first; 99,999 from the event server
inRange = locked && CurrentError <= tolerancePx           # <=
if inRange:
   if !prior: if settleTime <= 0: SUCCESS; else start the in-range stopwatch
   elif (elapsedInRange_ms / 1000) >= settleTime: SUCCESS  # integer seconds
if (sinceDither_ms / 1000) >= timeout: FAIL "timed-out waiting for guider to settle"   # after the success checks
emit Settling(distance, in-range s, settleTime, locked); prior = inRange
```

`time` and `timeout` are integers on the wire (`event_server.cpp:1630-1640`). Two consequences fall out of the harness:
- **an out-of-range frame does not stop the in-range stopwatch.** It only makes the next in-range frame restart it.
- **the success check reads the stopwatch only on in-range frames after an in-range frame.**

The `SettleDone` event carries the status, total frames and dropped frames (`event_server.cpp`).

---

## 6. Dec compensation (`mount.cpp:1375-1409`)

```
if guiding-start declination != cal.declination and both known:
   if |cal.declination| > 60 deg: alert "Calibration was too far from equator, recalibration is needed." (no compensation)
   elif DecComp enabled (default): d = clamp(dec, ±89 deg); xRateNow = (xRate / cos(cal.dec)) × cos(d)
if no compensation was applied: xRateNow = xRate
```

- It is computed only at guiding start: a guiding session that drifts in declination is not recompensated. A change of pointing means stopping and restarting guiding.
- The declination comes from the mount (radians). Unknown declination means no compensation.
- `xRateNow` is never stored; `yRate` is never compensated.

The sanity check uses the same 60° limit and the same switch (section 2). The step calculator divides the step by cos(dec) for the calibration declination, limited to `total/6` (`calstep_dialog.cpp:226-241`; the UI forces |dec| ≤ 60°).

---

## 7. The other algorithms

All are pure functions of the input sequence plus settings; the GUI coupling is only in their dialog panes. LowPass, LowPass2, ZFilter and Identity were harnessed: 800 files, byte-identical.

- **Identity** (`guide_algorithm_identity.cpp:58-64`): returns its input. It has no min-move (`GetMinMove() = −1`, so BLC uses 0).
- **LowPass2** (`:72-121`): `minMove` 0.2 (≥ 0), `aggressiveness` 80 (%, ≥ 0). The window is `WindowedAxisStats(10)`, x = step index from 0, y = input.
  ```
  add(input); n = count; a = aggr/100
  if n < 4: r = in × a
  elif |in| > 4 × minMove: r = in × a; reset()              # history cleared AFTER adding this point
  else: r = slope × n × a; if in × r < 0: r = 0
  if |r| > |in|: r = in × a; rejects++; if rejects > 3: reset()   else rejects = 0
  if |in| < minMove: r = 0
  ```
  The slope comes from running sums added and subtracted in PHD2's order (`guiding_stats.cpp:322-360, 524-570, 660-693`). The port reproduces them term by term.
  **Quirk:** a negative aggressiveness keeps the old value and writes the default to the profile; at construction the old value is uninitialised (`:180-205`).
- **LowPass (v1)** (`:77-100`): `minMove` 0.2, `slopeWeight` 5.0. Ten zeros at reset. Each input: add it, take the median of the **11** entries, drop the oldest, fit the slope over 10. `r = median + slopeWeight × slope`; capped at the input; 0 under min-move.
- **ZFilter** (`guide_algorithm_zfilter.cpp:71-160`, `zfilterfactory.cpp`): `minMove` 0.1, `expFactor` 2.0 (≥ 1). Order 4; corner period `4 × expFactor` frames. **Butterworth when the corner is < 6, i.e. expFactor < 1.5, else Bessel**. The filter is designed with A. J. Fisher's mkfilter (bilinear transform with pre-warp, gain = |H(1)|).
  ```
  xv.push_front((in + sumCorr) / gain); yv.push_front(0)
  yv[0] = Σ xv[i] × xc[i] + Σ_{i>=1} yv[i] × yc[i]
  r = yv[0] − sumCorr; if |r| < minMove: r = 0; sumCorr += r
  ```
  Changing either setting rebuilds the filter **and resets its history**.
- **Predictive PEC** (RA only; `guide_algorithm_gaussian_process.cpp`, `contributions/MPI_IS_gaussian_process/src/gaussian_process_guider.cpp`). Defaults (`:55-74`):

  | Parameter | Default |
  |---|---|
  | control gain | 0.6 |
  | prediction gain | 0.5 |
  | min-move | 0.2 |
  | periods before full inference | 2.0 |
  | kernels (SE0 / periodic / SE1), length scale | 700 / 10 / 25 |
  | kernels (SE0 / periodic / SE1), signal variance | 20 / 20 / 10 |
  | period | 200 s, re-estimated by FFT after 2 periods (`compute period` on) |
  | GP approximation | 100 points |
  | keep the model on stop/resume | if < 40% of a period has passed |

  Per step (`:260-370`):
  ```
  hyst = 0.6 × ((1 − 0.1) × in + 0.1 × lastControl)
  ctrl = 0.6 × in                                   # both 0 under min-move
  if > 10 measurements:
     ctrl += 0.5 × (GP prediction of the gear error over the next exposure)
     blend linearly from hyst to ctrl until 2 periods have elapsed
  ```
  - During a dither: 10 frames of plain proportional control, with dead reckoning to keep the model.
  - `deduceResult` (lost star): the prediction alone, once past 2 periods.
  - Time comes from `std::chrono::steady_clock` unless a prediction point is passed. The GoogleTest suite passes it, which is the way to inject time.

  **Harnessing would need:** Eigen headers fetched into `.local`, a fake clock (the `clock` typedef in `gaussian_process_guider.h:74`), and GoogleTest for the existing tests. **Equivalence must be tolerance-based:** Eigen's vectorised reductions and Cholesky decomposition do not reproduce bit for bit in `nalgebra`. A realistic target is predictions within 1e-9 px and identical zero/non-zero decisions away from min-move.

---

## 8. Star selection and measurement

**Coupling:**
- `Star::Find` is pure image arithmetic; **harnessed**.
- The mass and distance checkers are pure with an injected clock; the mass checker is **harnessed**.
- Multi-star refinement and AutoFind live in GUI classes and need images; specified only.

**`Star::Find`** (`star.cpp:126-477`), defaults from `guider.cpp:225-238` and `guider_multistar.cpp:182-192`:

| Setting | Default |
|---|---|
| search region | 15 px (7-50) |
| min HFD | 1.5 |
| max HFD | 20 |
| AutoFind min SNR | 6 |
| mode | centroid |

```
window = base ± searchRegion, clipped to the frame (or subframe); empty → ERROR
centroid mode: over the window minus its border, find the max of the 3x3 kernel (4 centre, 2 edges, 1 corners);
               peak_val = that / 16; also track the top 3 raw pixels
peak mode:     brightest raw pixel
background:    annulus 7 < r <= 12 around the peak, up to 9 passes of sigma-clipping at ±2σ
               (Welford mean/variance; stop when the mean moves < 0.5 ADU, or fewer than 10 pixels after pass 1)
thresh = (u16)(mean + 3σ + 0.5)
centroid:      pixels within r <= 7 and >= thresh, weight (v − mean):
               X = peak_x + Σ dx×w / Σ w, Y likewise; mass = Σ w; n = count
SNR = mass / sqrt(mass / 0.5 + σ² × n × (1 + 1/n_bg))
if peak_val <= thresh: SNR = min(SNR, 2.9)
fail: mass < 10 → LOWMASS; SNR < 3 → LOWSNR; HFD < min → LOWHFD; HFD > max → HIHFD (centroid mode only)
HFD = 2 × half-flux radius (sort pixels by r², linear interpolation at half the mass; 0.25 for a single pixel)
saturation, a warning that still counts as found:
   with a saturation ADU: top pixel − pedestal >= ADU
   else: a flat top, i.e. (max − 3rd max) × 191 < max (8-bit) or × 65535 < 32 × max (≥ 12-bit)
```

**Lost star and checks, per frame while guiding** (`guider_multistar.cpp:925-1050`):
1. `Find` fails → `StarLost`, a `DROP` guide-log row, distance checker armed, a deduced move (only PPEC acts on it), guiding goes on (`guider.cpp:1340-1359`).
2. **Mass checker** (`:52-180`, harnessed). The median of the masses of the last 45 s (twice 22,500 ms) is the upper median (`nth_element` at n/2). It needs 5 samples. The high-water mark only rises; the low-water mark takes the minimum and then creeps 5% toward the median each check. The frame is rejected if `m < low × (1 − t)`, `m > high × (1 + t)` or `m > median × (1 + 2t)`, with t = 0.5 by default (enabled when t ≠ 1). **A rejected mass is still appended**, so a lasting change becomes the new normal within about 45 s. Under auto-exposure the masses are divided by the exposure; any exposure or mode change resets the checker.
3. **Distance ("jump") checker** (`:601-704`, spec): off unless "tolerate jumps" (threshold 4.0); a lost or rejected frame forces tolerance 2.0 for 5 s; it rejects a frame farther than tolerance × the smoothed error (`avgLong`), only while guiding, unpaused, not settling, with ≥ 10 frames; after 5 s it accepts ("recovering"). `m_forceTolerance` relies on static zero-initialisation (`:923`).
4. **Multi-star** (`:720-921`, off by default, up to 9 stars): after a stabilising period (more than 5 samples; again after a jump of the primary over 5σ, until under 2σ), secondaries' displacements are averaged with the primary's, weight SNR/SNR_primary; those beyond 2.5σ are skipped, exact zeros dropped as hot pixels; **the average is used only if smaller than the primary's offset**.
5. **AutoFind** (`star.cpp:718+`, spec): median 3×3, downsample ×2 at ≤ 0.6"/px, a fixed 9×9 PSF convolution (`:574-633`), local maxima over ±4 px scoring `(val − local mean)/global σ ≥ 0.1`, the top 100 kept in a `std::set` by score (**equal scores collapse**), close pairs and edge stars removed, then three passes brightest first (unsaturated with peak < 90% of saturation and SNR ≥ 6; unsaturated with SNR ≥ 6; anything); secondaries need SNR ≥ 6 and 25 px separation. Defect maps and darks feed it on real cameras.

---

## 9. Guiding Assistant, and quirks found on the way

**Guiding Assistant** (`guiding_assistant.cpp`, spec; the arithmetic is pure, the window is not). It runs while guiding with guide output disabled and multi-star forced off.
- Per step (`:1904-1995`): RMS = σ of a 1 s high-pass of RA and Dec (`α = 1/(1 + max(1, exposure))`); peak RA drift from a low-pass with cutoff `max(6, 3 × exposure)` s.
- Dec drift = linear-fit slope against **whole seconds** (`wxGetCurrentTime`) × 60; polar alignment error = `3.8197 × |decDrift px/min| × scale / cos(dec)` arcmin (cos = 1 if unknown).
- Min-move (`:1144-1279`): seeing = min(Dec σ, drift-corrected RMS), over sliding 2-min windows for runs over 2.4 min; Dec = `max(round(seeing × k/0.05 + 0.5) × 0.05, 0.05)`, k = 1.28 below 1.5"/px else 1.65 (the `+ 0.5` inside `round` adds up to one step); RA = `max(0.1, 0.65 × Dec)`; if `scale × Dec > 1.25"` both fall back to the smart default.
- Backlash: the BacklashTool (section 3) recommends a BLC pulse.

**Quirks and portability traps found:**
1. **ZFilter coefficients depend on the C runtime's complex division.** `std::complex` division compiles to compiler-rt's `__divdc3`. On this Mac that library uses fused multiply-add: it matched `fma(a,c,b·d)/fma(c,c,d·d)` on 100,000 of 100,000 random quotients, against 49,273 for the plain formula. The port matched PHD2 only after emulating that. An MSVC (Windows) or GCC (Linux) build of PHD2 will differ in the last bits of the filter coefficients, and so will its filter outputs, by about 1e-16 relative. For ZFilter, "like PHD2" can only mean "within 1e-12".
2. **BLC `abs(double)`** (`backlash_comp.cpp:282, 327`): this build resolved it to the double overload. A build whose headers expose only C's `int abs(int)` would truncate the average miss to whole pixels. The mutant that does that changes 19 of 263 traces, so the two behaviours are distinguishable. Which one real Linux and Windows builds use was not verified.
3. **BLC limits compare signed with unsigned:** a negative floor stays negative; a negative pulse becomes 0. The BLC correction is `floor(|miss|/yRate)`, not a rounding. Raising the BLC pulse silently raises the user's Max Dec duration.
4. The binning adjustment uses integer division (`mount.cpp:1319`).
5. With Dec mode Off, calibration completes one frame later than it could (a `break` into COMPLETE).
6. "Little south movement" is computed and never shown (the alert is commented out).
7. AutoFind's `std::set` drops distinct stars with identical scores.
8. The HFD's `std::sort` is not stable. Ties in r² can order differently between standard libraries; the 1,434 harnessed finds matched a stable Rust sort.
9. The Guiding Assistant's Dec drift fit uses whole-second timestamps.
10. Dither fast recentre ignores the Dec guide mode and the max durations.
11. The default guide algorithms never see the camera position. A pier-side-less mount gets no automatic flip and no warning, unless the mount reports a side and the calibration has none.

---

## 10. The Rust port: modules and API

The prototype (`r2/rs/`, compiled with `rustc` directly) is laid out so it can become the crate the round-1 report proposed (`rustflare-guide`, L2). Files and what they would become:

| Prototype file | Lines | Content | Becomes |
|---|---|---|---|
| `algos.rs` | 286 | `trait Algo { result, reset, set, min_move }`; `Identity`, `Hysteresis`, `ResistSwitch`, `LowPass`, `LowPass2`, `ZFilter` (+ `zfilter_design`, with the libc++/compiler-rt complex arithmetic emulated), `AxisStats` with running sums | `algo/{mod, hysteresis, resist_switch, lowpass, lowpass2, zfilter}.rs`, `stats.rs` |
| `cal.rs` | 692 | `Calibration`, `Details` (the profile keys), the calibrator (`begin_calibration`, `update_calibration` → status/alerts/pulses), `sanity`, `check_calibration_duration`, `camera_to_mount`, `move_offset`, `move_axis`, `flip_calibration`, `adjust_for_pointing`, `Blc`, the simulated mount and its driver loop | `calibration.rs`, `transform.rs`, `output.rs` (`OutputStage`), `blc.rs`, `flip.rs`, `sim.rs` (test-only) |
| `masscheck.rs` | 46 | `MassChecker { set_exposure, append, check }` | `checks/mass.rs` |
| `settle.rs` | 45 | `SettleTracker::begin(settle, now) / frame(now, locked, err) -> Settling or Done` | `settle.rs` |
| `star.rs` | 100 | `find(img, search, x, y, peak_mode, min_hfd, max_hfd, max_adu) -> Found` | `star/find.rs` (AutoFind and multi-star to add) |

**Production API** (it refines round 1's; time and mount answers are injected, nothing reads a clock):

```rust
pub struct CalSettings { pub step_ms: i32, pub distance_px: i32, pub max_ra_ms: i32, pub max_dec_ms: i32, pub dec_mode: DecMode,
                         pub assume_orthogonal: bool, pub dec_comp: bool, pub reverse_dec_after_flip: bool,
                         pub fast_recenter: bool, pub search_region_px: f64 }
pub struct MountInfo { pub coords: Option<(f64 /*RA h*/, f64 /*Dec deg*/)>, pub guide_speeds_deg_s: Option<(f64, f64)>,
                       pub pier: PierSide, pub dec_rad: Option<f64>, pub can_pulse_guide: bool }
pub enum CalOutput { Pulse(Pulse), Status(String), Advisory(CalIssue, String), Done(Phd2Calibration, CalDetails), Failed(String) }
impl Calibrator {
    pub fn begin(s: &CalSettings, at: Vec2, prev: Option<&CalDetails>, m: &MountInfo) -> Self;  // incl. step-size recompute
    pub fn on_frame(&mut self, pos: Option<Vec2>, m: &MountInfo) -> Vec<CalOutput>;            // None = lost: "blundering on"
}
pub struct OutputStage { /* caps, Dec mode, limit counters, Option<Blc> */ }
impl OutputStage {
    pub fn start_guiding(&mut self, cal: &mut Phd2Calibration, m: &MountInfo) -> Vec<Alert>;     // flip, binning, Dec comp
    pub fn step(&mut self, cam_offset: Vec2, ra: &mut dyn Algo, dec: &mut dyn Algo) -> StepRecord;
        // StepRecord ⊇ a guide-log row
    pub fn recovery(&mut self, mount_offset: Vec2) -> [Pulse; 2];                              // dither recentre
}
pub fn camera_to_mount(c: &Phd2Calibration, cam: Vec2) -> Vec2;
pub fn mount_to_camera(c: &Phd2Calibration, m: Vec2) -> Vec2;
```

`Pulse { dir, ms }` leaves the guider, and the engine's existing chunker splits it for the AM3's 3-second limit (`MAX_PULSE_CHUNK`).

**Tests in the crate:**
- the vectors' seeds plus SHA-256 hashes of PHD2's traces;
- the C++ harness kept outside the repository (BSD notice carried), re-run when the PHD2 commit is bumped;
- the 9-log check as an integration test.

---

## 11. Our solar guider against PHD2: where it differs, and what each difference costs or gives

The comparison is against `crates/tracking/src/guiding.rs` and `crates/server/src/guidediag.rs`, ADR 0037, 0047 and 0049.

| # | Ours | PHD2 | Cost / gain (for star guiding) |
|---|---|---|---|
| 1 | Mean of 10 s of positions, judged every ≥ 6 s (3 px dead band, gain 0.7); sparse mode for lane bursts | One correction per frame through the axis algorithm | Ours suppresses solar seeing on a 10 Hz disc; on 1-4 s star frames it would cost a factor 3-6 in bandwidth. Keep for the Sun, PHD2's loop for stars |
| 2 | Dead band 3 px | min-move 0.15-0.2 px | Different noise; not transferable |
| 3 | Pulse = speed (0.2-0.8×) × time, self-raised speed when capped (ADR 0049) | Fixed speed, ms, cap 2500, an alert after 5 capped moves | Ours keeps up with drifts PHD2 only warns about; keep as an optional layer. PHD2's rates are invalid after a speed change, ours scale |
| 4 | One 4 s move per axis out and back, medians of positions, sized to the field; refused above 50% return residual or 25° off perpendicular | 750 ms steps to 25 px, two-point angle and rate, backlash clearing, nudge, advisories only | Ours resists one bad frame and partial limbs and refuses bad results; PHD2 never refuses. Faithful mode reproduces PHD2; our refusals become a switchable layer |
| 5 | No Dec backlash clearing | 3 clearing moves before measuring North | Ours can under-measure the Dec rate on a mount with play; PHD2's costs time |
| 6 | Image→axes by matrix inverse | Angle decomposition `cos(θ − xA)`, `sin(θ − xA − yErr)` | Same for orthogonal axes, different otherwise; faithful mode must use PHD2's |
| 7 | px/s at 1× sidereal, unit vectors | px/ms at the calibration speed, angles | Lossless: `rate_ms = rate_1x × speed / 1000`; RA angle = `atan2(−dir)` (PHD2 stores the reverse of West), Dec = `atan2(dir)` |
| 8 | Side by hour angle, flip record, Dec turned over only where the Dec command does not follow the pier (ADR 0037) | Side from the mount, RA always reversed, Dec by an option | Ours works on the AM3, which reports no side. Feed PHD2's `FlipCalibration` our side; `dec_guide_follows_pier = true` ⇔ `reverse_dec_after_flip = false` |
| 9 | No Dec compensation | `xRate × cos(dec)/cos(calDec)` at guiding start | Irrelevant for the Sun (±23.4°, recalibrated daily); needed for stars up to 70° (a factor 3) |
| 10 | Divergence watchdog and trend rule | Nothing: a wrong sign guides away | Ours caught #304; keep as an optional layer |
| 11 | Drift model, feed-forward, dead reckoning in cloud | Only PPEC deduces | Ours for the Sun; for stars PHD2's "do nothing" is conservative |
| 12 | Integral term for planets | none | Keep for planets |
| 13 | `guide_correction`/`guide_response` diagnostics | Guide log rows | Keep, and also write a PHD2-format log |
| 14 | No Dec modes, BLC, dither, settle | All | Needed for deep sky; ported (BLC, settle) or specified (dither) |
| 15 | Pulses chunked at 2.5 s (AM3) | none | Keep: a 4000 ms PHD2 cap on an AM3 gives 3 s pulses |

---

## 12. What PHD2 has that we do not need

- AO/step guiders; the camera and ASCOM/INDI mount drivers (ours are native, plus the planned Alpaca client).
- Drift Align, Static PA, Polar Drift, Star-Cross Test, lock shift and comet tracking, Manual Guide, the Meridian Flip Calibration Tool (our drivers know `dec_guide_follows_pier`), the Calibration Assistant's slew dialog.
- The wx GUI, profile wizard, image logger, uploader, i18n; the event server except in the PHD2 bridge.
- LowPass v1 and probably ZFilter in a first release (rare; ZFilter cannot be bit-faithful across platforms).
- Later: PPEC (tolerance-based), the Guiding Assistant's formulas as a report, multi-star after single-star.
- Not in PHD2's numbers but needed: dark library and defect maps.

---

## 13. Revised effort estimate (one owner plus coding agents)

| Stage (round 1) | Round 1 | Done in this research | Left | Revised (person-weeks) |
|---|---|---|---|---|
| 0 Pin, harness script, spec | 0.5 | harness, extraction with range hashes, `run_all.sh` | move into a repo script with the BSD notice | 0.25 |
| 1 Algorithms + vectors + log replay | 1.5 | all six non-GP algorithms ported and byte-identical, 800 vectors, mutation tests | crate structure, settings and validation, PHD2 setter quirks as tests | 0.5 |
| 2 Calibration, transform, flip, Dec comp, sanity, output stage, BLC | 3 | all ported and byte-identical on 263 closed-loop scenarios; 9-log pulse check | production API (`CalOutput`, `OutputStage`), our safety layer as a switch, converters to and from our `Calibration`, persistence with our side record (ADR 0037) | 1.25 |
| 3 Star measurement | 2.5 | `Star::Find` byte-identical, mass checker byte-identical | AutoFind (port plus image vectors), multi-star, distance checker, defect map/dark subtraction, tests on real frames | 1.75 |
| 4 Guider state machine, dither, settle, events, log writer, second camera | 3 | settle tracker byte-identical | dither (random seeded, spiral, lock move, fast recentre), guider states, `Guider` trait, PHD2-format log writer, guide camera in the engine | 2.5 |
| 5 Closed-loop scenarios, watchdog layer, UI basics | 2 | the closed-loop simulator model exists (C++/Rust identical) | port the simulator to the crate's tests, UI | 1.75 |
| 6 Real nights | 2 | n/a | unchanged (weather-bound) | 2 |
| **Total without PPEC** | **14** | | | **≈ 10** |
| Later: PPEC | 3 | specified | Eigen-free GP, tolerance oracle (needs Eigen in `.local`) | 3 |

The algorithmic risk has fallen further: calibration and the output stage, the biggest numeric pieces, were reproduced exactly in a day. The remaining risk is unchanged: star detection on real frames, frame and pulse timing with a second camera on the engine thread, and real-night validation.

---

## 14. What I could not verify

- **PHD2 as built by its maintainers:** the oracle is its code compiled by Apple clang on arm64 with my shims. Known platform effects: FMA (no pulse differs), complex division (ZFilter's last bits), `abs` overloads (BLC, if a build truncates; which one Linux and Windows builds use was not determined). No Windows or Linux build was tried.
- **The guider loop around the extracts is transcribed:** frame sequencing and "blundering on" during calibration. Not reproduced: the worker thread's asynchronous pulses (they may overlap the next exposure), slew detection, sticky lock, lock shift, AO.
- **Calibration details are held as a struct, not wxConfig text**; the precision of the stored "previous calibration" was not checked. The rotator, pixel-size and binning branches of `AdjustCalibrationForScopePointing` ran only their default path; `HandleImageScaleChange` and `AlertLimitReached`'s wording and throttling are stubs (only the 5-move trigger was compared).
- **Real logs:** the pulse check uses the port's formulas in Python, not the Rust binary; the 59 adaptive-BLC rows were accepted within the adaptive range, not replayed (the logs do not record BLC state); 4 rows are unexplained.
- **Not harnessed:** dither, distance checker, multi-star, AutoFind, Guiding Assistant, PPEC.
- **Nothing ran against a real mount, camera or sky.** The flip semantics on the AM3 rest on the owner's two measured flips (ADR 0037 addendum).
