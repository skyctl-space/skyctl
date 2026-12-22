# Polar alignment: the engine operation, a plan (2026-12-22)

Status: **PA-0 to PA-3 are built and merged (or in review for PA-3); PA-4 (the web) and PA-5 (the saved results) are not.** The owner's decisions since the first draft: the box turns the mount by an RA axis move at a slow speed (Q1 to Q3), the live loop runs on the box (Q5), the cross-hair aims at the TRUE pole (Q7), a start near the pole is allowed (D2 and Q4). Sections 1 to 5 below are the plan as written and still carry its "not built" wording; sections 8 and 9 say what was built. Read with [polar-alignment.md](polar-alignment.md) (the approved design; it says "Nothing is implemented", which is out of date: see section 1). Written from `origin/main` at `455e7ef4`. Lane L7 holds the owner's engine-window exception for this operation (ADR 0068, [development.md](../development.md) line 140): one pull request at a time.

Owner facts this plan starts from: the cross-hair on the picture is **not built**; the box's own RA turn is **not built**; PA-Done offers only *Start over*; the choice between three solves with an RA turn and a plate-solved drift is **open** (section 5, Q1).

**Where the web and the docs disagree, the approved design wins** (ADR 0073: build what is drawn). The built page is an interim: it moves the mount with a confirmed Go to and keeps all of its state in the browser.

---

## 1. What the web expects from the server today

Everything the built page calls. All state lives in React (`PolarAlign.tsx:44-60`): reloading the page or closing the panel loses the points, the measurement and the live loop. That contradicts the design ("closing the sheet does not stop the routine, it runs on the box", polar-alignment.md section "The screen").

| What | Where (web) | Server side |
|---|---|---|
| `GET /api/polar/plan` → `{ok, step_deg?, refusal {key,params,text}\|null, warnings[], steps[{ra_hours, dec_deg, ra_j2000_hours, dec_j2000_deg, altitude_deg, hour_angle_deg}]}` | `web/src/components/PolarAlign.tsx:9`, `:67` (asked again when the mount's RA, the field or the site changes, `:68`) | `crates/server/src/polar.rs:305` `plan()`: **4 steps of 20 degrees toward the east** (`STEPS`, `STEP_DEG`, `:288-290`), refuses `|dec| > 70` (`MAX_DEC_DEG`, `:300`), altitude under 25, past the meridian by over 5 degrees, more than 100 degrees east |
| `POST /api/solve {}` and `status.solve {phase, at_unix, seconds, ra_j2000_hours, dec_j2000_deg, message_key, message_params, message}` | `:112`, `:62-84`, `:193` | `engine/solve.rs:243` `cmd_plate_solve` (solves `cam.last_frame`, hint = the mount's position, radius 5 degrees, 120 s limit), `:297` `step_solve` |
| `POST /api/camera/expose` and `status.camera {manual_exposure, frames, exposing, picture_ready}` | `:115-124` (the live loop takes a Still picture, then solves) | `engine/cmd_capture.rs:526` `cmd_expose` |
| `POST /api/polar/measure {points[{ra_j2000_hours, dec_j2000_deg, at_unix}]}` → `{error {axis_alt_deg, axis_az_deg, total_arcmin, move_alt_arcmin, move_az_arcmin}, fit_rms_arcmin, reference, points, bullseye}` | `:11-12`, `:91` | `polar.rs:186` `measure`, `:408` route. Refuses a sky spread under 15 degrees, a circle radius under 10 degrees, a fit RMS over 3 arcminutes (`:109-113`) |
| `POST /api/polar/adjust {axis_alt_deg, axis_az_deg, reference, point, tracking, previous_ring_arcmin}` → `{error, bullseye, turned_az_arcmin, turned_alt_arcmin}` | `:98` | `polar.rs:221` `adjust` (Gauss-Newton, 6 steps), refuses `|v . north| < 0.3` and a residual over 3 arcminutes |
| `bullseye {x_arcmin, y_arcmin, total_arcmin, ring_arcmin}` | `web/src/components/PolarBullseye.tsx:4`, `:21` | `polar.rs:390` `bullseye`, ring scale from `crates/sky/src/polar.rs:42` |
| `POST /api/mount/goto {coords {ra_hours, dec_deg, epoch:"j2000"}, name, confirm:true}`: the "box turns" mode | `:165` | the ordinary Go to (ADR 0070 path) |
| `status.mount {pointing.ra_hours, tracking, slewing}`, `status.goto`, `status.solver {ready, reason, field_arcmin}`, `status.site` | `:43`, `:68`, `:98`, `:125`, `:159` | existing status |
| Panel data and actions: `['mount.*','camera.*','solver.*','solve','goto','site']`; actions `solve` (session) and `goto` (moves, inline confirm) | `web/src/deepsky/polar.tsx:9-13` | n/a |
| `POST /api/polar/check` (judges a planned RA turn, moves nothing) | **not called by the page** | `polar.rs:487` `check_route`; takes `limits` **from the request body** |

**Not present anywhere:** `status.polar`, `/api/polar/start|continue|return|measure-again|updates|saved|finish`, `PUT /api/debug/sim-polar`, the overlay fields, a server-side live loop.

### Disagreements, and which wins

| # | Built | Design | Winner, and what changes |
|---|---|---|---|
| D1 | 4 points, 20 degrees each, always toward the east (`plan()`) | 3 points, step 30 (20 to 45), west or east, chosen in PA-Start | **Design.** The engine plans the turn; `/api/polar/plan` stays only for the interim page and goes with it |
| D2 | Start must be at `|dec| <= 70`; `measure` refuses a circle under 10 degrees and a spread under 15 degrees **on the sky** | PA-Start's default start is "near the pole, counterweight down" (the PA-Solving frame shows Dec 88.6); the Monte Carlo in the design is good from Dec 0 to 89.5 | **Design**, but the merged refusals must change: measure the turn as the **angle about the fitted axis** (or from the solves' field rotation), not the separation on the sky, and refuse only a circle under about 0.3 degrees ("move the declination 2 degrees off the pole and start again"). Owner question Q4 |
| D3 | The box mode is a confirmed **Go to** per position | An **axis move on RA only** ("a Go to may move Dec, flip, and on ZWO ends tracking") | **Design.** The Go to stays as the interim until PR PA-4 replaces it |
| D4 | The point's time is `solve.at_unix - seconds` (when the solve started, `PolarAlign.tsx:84`) | the exposure's **mid time** | **Design.** With tracking on, 1 s of error is 15 arcseconds on the sky; a solve taking 3 to 8 s puts a few arcminutes of uneven error into the points. The engine has `frame.captured_at` (exposure START, `crates/core/src/frame.rs:78`) and adds half the exposure |
| D5 | `apparent_vec` uses `platesolve::j2000_to_date` (precession only) and Bennett's refraction (`polar.rs:55-66`) while `fix_of` inverts with Saemundsson (`:336`) | `skyctl_sky::apparent::apparent_place` and Saemundsson, as in `crates/sky/src/polar.rs:13` | **Design.** Aberration and nutation are up to about 30 arcseconds, comparable to the noise; one refraction formula, the sky crate's |
| D6 | Targets the **refracted** pole (`refraction: true` by default, `pole_vec`) | Open question 1, the proposal is the **true** pole | Undecided: owner question Q7 |
| D7 | The live loop runs in the browser and stops when the page goes | The loop runs on the box; the sheet can close | **Design** (PR PA-3) |
| D8 | `/api/polar/check` trusts `limits` from the body | ADR 0070: the server is the authority | The engine reads the active setup's limits itself (`setups.rs:169` `active_setup().limits`); the body field stays only for the check route's preview |

---

## 2. The engine operation

### 2.1 What is added (names)

New file `crates/server/src/engine/polar.rs` (not a move, so allowed under the exception), and the pure parts outside the engine:

| Piece | Where | I/O |
|---|---|---|
| `PolarRun` state machine, as data plus a `next(event) -> actions` function | `crates/server/src/polarrun.rs` (new, pure, no engine) | none |
| The turn planner: speed, expected time, cap, stop-short distance, the arc check (`skyctl_sky::polar::check_turn`, merged) | `crates/sky/src/polar.rs` (extend) | none |
| The overlay geometry (section 4) and the TAN projection both ways (`FitsWcs` has `crval`, `crpix`, `cd` only, `crates/capture/src/fits.rs:53`) | `crates/server/src/polar.rs` | none |
| The engine operation: `cmd_polar_start`, `cmd_polar_continue`, `cmd_polar_return`, `cmd_polar_measure_again`, `cmd_polar_updates`, `cmd_polar_finish`, `step_polar`, `polar_turn_begin`, `polar_turn_end`, `polar_on_solved`, `polar_on_frame` | `engine/polar.rs` | the mount through `self.mnt.mount.port()`, the camera through `cmd_expose`, the solver through `cmd_plate_solve` |
| `PolarStatus` in `status.polar` | `crates/server/src/status.rs` (`Status`, line 1154) | |

Commands (`engine/command.rs`): `PolarStart(PolarStartReq)`, `PolarContinue { action }`, `PolarReturn { confirm }`, `PolarMeasureAgain { confirm }`, `PolarUpdates { on }`, `PolarFinish`. Each goes into the exhaustive `touches_mount` (`engine/cmd_mount.rs:293`): Start, Continue, Return and MeasureAgain are `true`, Updates and Finish are `true` too (Finish may stop a turn).

### 2.2 States

```
idle
 -> checking            preconditions + the whole arc judged (check_turn, the active setup's limits, the Sun); nothing moves
 -> solving(n, try)     n = 1..3, try = 1..3: Still exposure, then the solve (hint: the previous solve, else the mount; known scale)
 -> turning(n)          n = 1, 2: the RA axis move, sub-phases starting | moving | stopping | confirming | settling
    or waiting_for_hand(n)   manual mode: nothing moves; "turn RA about 30 degrees west, then press Solve"
 -> adjusting           the live loop: expose, solve, adjust, publish (section 4); updates on | paused | idle_stopped
 -> done                last live value kept (marked "not re-measured"), previous and new
stopped(reason)         Stop motion, Finish during a turn, the person's Cancel: never continues by itself; Continue or Return or Finish
failed(reason key)      no solve after 3 tries, refusal of the arc, stop not confirmed, link lost, time cap, Dec moved, no motion
```

* A failed solve: try 2 with the same exposure, try 3 with double (up to the camera's Still limit), then `failed(polar.solve.no_solve)` with *Retry*, *Longer exposure*, *Stop here*; solved points are kept.
* `measure_again` (PA-Adjust *Measure again*, PA-Done *Repeat*): three new points, turning back along the last arc (no new ground; the arc is judged again).
* `return`: back to point 1 along the same arc, same rules.
* Nothing resumes after a restart: `status.polar` is not persisted (the saved results are, PR PA-5).

### 2.3 Preconditions (each a key with a reason; `checking` refuses with the first that fails)

From `polar.rs:474` `precondition()` (merged): mount connected, not alt-az, not parked or parking, not slewing, no Go to, capture idle, guiding off, a known position. Add: camera open and in Still mode (the run sets the exposure and binning and restores them at the end, as it restores tracking); solver ready and the index files cover the field; site and clock set (`mount_clock` not in doubt); no flip, no sequence run, no calibration frames, no autofocus, no star-guider calibration, no solve running; **the main camera is not the guide camera's only source**. Manual mode skips the mount items and says on the sheet that the meridian and limit rules cannot be enforced. The Sun profiles are greyed by the page ("needs stars"); the API refuses nothing because of the profile (ADR 0021).

### 2.4 The turn (the only thing that moves the mount)

Chosen in this order: **an axis move on `Axis::Primary` only, at a fixed speed, followed by the reported position, ended by our stop**; never a Go to, never `Axis::Secondary`, never a guide pulse.

1. **Speed**: the fastest of `slew_speeds()` that is at most 256x and for which `slewing_speed_supported` is true (the design's rule). That gives:

   | Mount | Speed | Commands (driver) | 30 degrees takes | Stop |
   |---|---|---|---|---|
   | ZWO AM3/AM5 | 60x (`:R7#`; 720x is the next) | `:R7#` then `:Me#` (Primary positive) or `:Mw#` (`crates/mount/src/zwo.rs:561`); no reply over BLE (60 ms each) | 120 s | `:Q#` (zero-speed slew, `zwo.rs:563`): **may also stop tracking** (unverified, AGENTS.md); the run sends `set_tracking(true)` after every stop and reads the `:GU#` flags (lower case = not tracking) |
   | iOptron (CEM70, HAE69C) | 256x (`:SR7#`) | `:SR7#` then `:mw#` (RA+) / `:me#` (`ioptron.rs:363`) | 28 s | `:qR#` (about 310 ms); `stop()` sends `:Q#`, `:qR#`, `:qD#`; ADR 0030 confirms and resends `:Q#` up to 3 times 700 ms apart |
   | OnStep | 48x (`:RF#`) | `:RF#` then `:Mw#`/`:Me#` (`onstep.rs:347`) | 150 s | `:Qe#` `:Qw#` |
   | Sky-Watcher | 128x | advanced `:X` set (`skywatcher.rs:692`) | 56 s | about 1.3 s to stop at 800x, less here |
   | Simulator | 256x | | 28 s | |

   **Not** the AM3 guide commands: `:Mg...` lasts 3 s at most and runs at the guide rate (well under 1x); turning 30 degrees that way is impossible.

2. **Before the first command**: the arc (twice `step_deg`) is judged with `check_turn` against the active setup's limits widened by the margin (5 degrees until a measurement exists, then the last total error), the meridian rule (never toward counterweight-up; within 5 degrees the person's `tube_side`), near the pole (Dec over 75: `counterweight_down` or at home, at most 80 degrees), the Sun (above -1 degree and any sample within 15 degrees: refused, **no ticket**, unlike Go to). The person's confirmation (`confirm: true`) names the direction and total turn. A refusal sends the mount **nothing**.
3. **Start**: `self.mnt.intent.begin("polar_turn", false)` (a **continuous** record: after a crash or a kill, the next start sends our stop, `engine/intent.rs:151` `recover_intent`), then `m.slew(Primary, speed)`. A new `MotionOwner::PolarTurn` (`engine/motion.rs`) set while the turn runs: it `blocks_lease_stop`, `explains_tracking_off`, `voids_stop_confirmation`, `is_ours`, `may_move_by_itself` and `pointing_read_is_moving` (the truth-table test grows one column).
4. **Follow**: read the position every second (`read_mount_pointing`; on the iOptron the pad cadence of 1 s already exists, `engine/mount.rs:10` `pointing_every_ms`: the turn counts as the pad there). The turned angle is the change of hour angle from the start reading (RA reading plus the sidereal time elapsed, so tracking on or off does not matter).
5. **Stop** when `turned >= step_deg - stop_short`, `stop_short` = speed x 1 s on the first turn, then the overshoot measured on the previous turn. `send_our_stop()` (`engine/cmd_mount.rs:101`, so ADR 0030's confirmation, the stop watch and the 10 s own-stop window apply), then `set_tracking(true)` if tracking was on before the run.
6. **Settle**: the next point's exposure must START at least 2 s after the mount reported stopped and the stop was confirmed (`frame.t_mono`).

Exact angle is not needed: 20 to 45 degrees all work; the solves measure what happened.

**Hard limits during a turn** (each: our stop, then `failed(key)`):

| Check | Value | Key |
|---|---|---|
| Time cap | twice the expected time plus 10 s (ZWO at 60x, 30 degrees: 250 s) | `polar.turn.time_cap` |
| No motion | under 0.5 degree turned after 5 s (a move command lost over BLE, a clutch open) | `polar.turn.no_motion` |
| Wrong way | the hour angle moves the other way by over 0.5 degree | `polar.turn.wrong_way` |
| Dec moved | the Dec reading changes by over 0.5 degree | `polar.turn.dec_moved` |
| Position stale | no position read for 3 s | `polar.turn.link_lost` |
| A limit during the turn | a reading breaks the setup's limit or the meridian rule | `polar.turn.limit` |
| Stop not confirmed | ADR 0030 `Verdict::Unconfirmed` | `polar.turn.stop_unconfirmed` (PA-Failures "mount did not stop") |

**Stop motion** (`stop_now`, `cmd_mount_stop`) ends a turn and puts the run in `stopped("stop")`: one line in `cmd_mount_stop` (`self.polar_stopped("stop")`), like `cancel_flip`. Disconnecting the mount, closing the camera, starting a recording, a Go to, a flip or guiding are refused while a run is active (keyed reasons), except Stop and Finish, which are never refused.

**If the browser disappears**: nothing changes. The run is on the box; a turn is bounded by the engine (planned arc, time cap, position follow), so it needs no lease from the page (the pad needs one because a finger is the dead man; here the engine is). The live loop moves nothing and stops after 15 minutes without a change.

**If the process dies during a turn**: the continuous intent record makes the next start send our stop and confirm it (`motion_intent_recovered`). **If the engine thread hangs**: nothing stops the mount but its own limits: the same hazard as a held pad; the moderate speed bounds it (hardware check H2).

### 2.5 What is logged (journal events, no site coordinates)

* `polar_run`: `{state, from, reason}` on every state change; settings at start `{mode, direction, step_deg, exposure_s, bin, start_dec_deg}`.
* `polar_turn`: started `{n, direction, speed_x, planned_deg, ha_deg, dec_deg, tracking}`; ended `{n, turned_deg, overshoot_deg, dec_change_deg, seconds, reason, stop_latency_ms}`. The mount's own log (`mount.jsonl`, `GET /api/debug/mount`) already has every command and reply.
* `polar_point`: `{n, try, solved, stars, solve_s, exposure_s, mid_unix, ra_j2000_hours, dec_j2000_deg, rotation_deg}`.
* `polar_align`: `{alt_error_arcmin, az_error_arcmin, total_arcmin, fit_rms_arcmin, check_arcmin, circle_radius_deg, turn_deg, kind: "measured"|"live"}`; a live one at most once a minute and on every change of 0.5 arcminute or more.
* The existing `plate_solve`, `mount_stop_confirmed`, `mount_stop_retry`, `mount_stop_unconfirmed` events come for free.

---

## 3. Pull requests

One lane (L7), one engine pull request at a time. The pure and simulator work (PA-0, PA-1) has no engine file and can go first or alongside another lane's work.

| PR | Content | Engine files and hunks (`scripts/refactor/where.py`) | Tests |
|---|---|---|---|
| **PA-0** (no engine) | The pure pieces: `polarrun.rs` state machine; D2 (turn angle, not sky spread), D4 helper (mid time), D5 (apparent place, one refraction formula); the turn planner (speed choice, cap, stop-short); the overlay geometry and the TAN inverse | none | unit: the state machine's every transition; the fit recovers injected errors at Dec 0, 45, 85, 88.6, 89.5 with 3 points of 30 degrees; refusal under a 0.3 degree circle; the speed table per driver's `slew_speeds()`; the overlay target for a known rotation; the edge-arrow distance |
| **PA-1** (no engine) | **Simulator with a polar axis**: `crates/mount/src/simulator.rs` integrates `slew` into its `pointing` over time (today `equatorial()` ignores `slew`, line 159); an RA axis with settable altitude and azimuth error; the simulated solve computed from that geometry and the clock with noise and forced failures (`platesolve::sim_sky` becomes time-dependent; `cmd_plate_solve` already asks it, `engine/solve.rs:259`); `PUT /api/debug/sim-polar` `{alt_error_arcmin, az_error_arcmin, solve_noise_arcsec, fail_solves, screw_alt_arcmin, screw_az_arcmin}` (tag `test`) setting a hook as `set_sim_pointing` does | none | the simulated mount turns 30 degrees in the expected time; a solve of the simulated sky at three positions with the existing `/api/polar/measure` returns the injected error (this closes the loop on the merged arithmetic before the engine changes) |
| **PA-2** (engine, L7) | **The turn alone**: `polar_turn_begin`, `step_polar` (turn part), `polar_turn_end`; `MotionOwner::PolarTurn`; the intent kind `polar_turn`; the Stop hook; reachable only through `POST /api/debug/polar-turn {direction, deg, confirm}` (tag `test`, refused unless the mount is a simulator or `SKYCTL_DEBUG_ROUTES`) | new `engine/polar.rs`; `engine/motion.rs:111` `motion_facts` (+1 fact) and the predicate set; `engine/cmd_mount.rs:86` `cmd_mount_stop` (+1 line); `engine/cmd_mount.rs:293` `touches_mount` (+1 arm); `engine.rs:184` the tick (`self.step_polar();` after `self.step_goto();`); `engine/state.rs` (+1 field); `engine/command.rs` (+1 variant); `engine/intent.rs:151` unchanged (a continuous record already sends the stop) | engine scenarios (`until(...)`, `real_time_turn()`): turns 30 degrees west and east and stops within the overshoot; Stop motion mid-turn; time cap; no motion (simulator hook that ignores the slew); Dec moved; link lost; a refused arc (meridian, limit, Sun) sends the mount **nothing** (the simulator's command log is empty); tracking restored after the stop; a kill mid-turn (drop the engine, start a new one on the same state folder) sends our stop |
| **PA-3** (engine, L7) | **The run**: `checking`, `solving`, `turning`, `waiting_for_hand`, the measurement with the field-rotation check, `adjusting` (the live loop on the box, section 4), `done`, `stopped`, `failed`; `status.polar`; the routes `POST /api/polar/start`, `continue`, `return`, `measure-again`, `updates`, `finish` (api-routes.json, OpenAPI, api.md, messages.en.json); the debug turn route stays `test` | `engine/polar.rs`; `engine/solve.rs:297` `step_solve` (+1 line: `self.polar_on_solved(...)` with the solution and `job.frame_at`); `engine/cmd_capture.rs:526` `cmd_expose` unchanged (called); the frame path (+1 line `polar_on_frame` where `last_frame` is set: find it with `where.py`); `engine/command.rs`, `engine.rs` dispatch arms | scenarios: the whole run with an injected 30 by 20 arcminute error finds it within 1 arcminute (noise 2 arcseconds); a failed solve then a retry with double exposure; a solve that never succeeds leaves the points; a recording or a Go to refused during a run; "screws" moved by the debug route move the live value the right way; a trailed picture is skipped; the 30 arcminute jump waits for a second solve; idle stop after 15 minutes (on a test clock) |
| **PA-4** (web, L8/K7) | The task sheet (480 px) driven by `status.polar`: PA-Start (the six checks, direction, step, exposure, who turns, confirm), PA-Solving, PA-Adjust and PA-Far (bullseye, numbers with arrows and the screw named, overlay), PA-Done (*Repeat*, previous and new, *Solve and sync*, *Finish*), PA-Failures, PA-Phone (one line and Stop motion). Removes the interim Go to mode, the browser state, and `/api/polar/plan` from the page | none | Playwright on phone and tablet: reasons, progress, Stop motion present, the overlay chip when paused; `tour.json`/glossary; `docs/guide/` |
| **PA-5** (no engine) | Saved per optical setup: the `polar` entry in `setups.rs` (settings and the last 20 results, no site coordinates), `GET`/`PUT /api/polar/saved`; Restore loads settings only | none | unit and route golden |

### Hardware checklist (add to `docs/project/hardware-checklist.md` section 17 when PA-2 merges; per mount: AM3, HAE69C, CEM70, Sky-Watcher, OnStep)

1. **H1** A 30 degree turn moves RA only (the Dec reading unchanged), in the direction the sheet named, in about the expected time, and stops; note the overshoot.
2. **H2** Kill the server (`systemctl kill -s KILL skyctl`) during a turn: what the mount does; restart: the stop is sent at once (`motion_intent_recovered`).
3. **H3** Stop motion during a turn: it stops; on the HAE69C note whether the resend was needed (`mount_stop_retry`).
4. **H4** AM3: after the turn's `:Q#`, is tracking still on (`:GU#` case)? (The open AGENTS.md item about `:Q#` and tracking.) The run re-asserts it either way; record which.
5. **H5** AM3 over Bluetooth: a lost `:Me#` (no reply exists) is caught by the 5 s no-motion check, not by the time cap.
6. **H6** Turn the altitude screw a known way: the dot and the words agree; same for azimuth; write down which screw does what on each mount.
7. **H7** Measure, adjust, measure again: the second measurement agrees with the last live value within 1 to 2 arcminutes; compare with another tool and with Dec drift.
8. **H8** Three measurements without touching anything: the scatter (the real noise, for the "check" threshold).
9. **H9** Start at home (counterweight down, near the pole): the run solves and fits; the field-rotation check is small.
10. **H10** At the longest focal length used: the live cadence (expose plus solve), and whether 4 to 8 s holds on a Pi 5.
11. **H11** The overlay: the ring is on a real star, the target moves the way the screws move it, and the live view's flip or rotation does not mirror it.

What only hardware can show: the AM3 tracking after `:Q#` (H4), a lost BLE move command (H5), what each mount does when the process dies (H2), the real stop latency and overshoot (H1), the screws' directions and play (H6), the solve noise and the cadence (H8, H10), and the southern hemisphere signs (nobody can check that here).

---

## 4. The cross-hair live adjust (not built)

### What the server computes each update

The live loop (state `adjusting`, on the box): Still exposure (the run's exposure and bin) → solve with the **previous solution as the hint** and the known scale (radius 2 degrees; a whole-sky search only after two misses, #428) → `adjust()` from the measurement's reference → publish. Cadence: as fast as expose plus solve allows (expected 4 to 8 s, not measured), no fixed timer; at most one exposure in flight. A trailed picture that does not solve is skipped without an error. A jump of over 30 arcminutes is published only when the next solve agrees within 5 arcminutes (the rule the page has today, moved to the server). Updates stop after 15 minutes without a change of 0.5 arcminute (`idle_stopped`), and on *Pause updates*.

The overlay, from the solve's WCS and the latest error:

1. **The star**: the brightest unsaturated star from `starfind::find_stars` at least 5 percent of the width from the edges; the same star is kept across updates (the one nearest to where the last one was), so the ring does not jump.
2. **The correction** `C`: the turn about the vertical by `dA` and about the east-west line by `dh` that takes the current axis onto the pole (the same two rotations `adjust()` fits, `polar.rs:238`).
3. **The target**: the star's direction `s` (its pixel through the WCS to J2000, then to the horizontal frame at the exposure's mid time, refraction added). After the correction the camera has turned with the mount by `C`, so the star will be where the direction `C^-1 s` projects in the **current** camera frame: `target_px = WCS^-1(C^-1 s)` (TAN inverse, PA-0).
4. **Edge arrow**: when `target_px` is outside the picture, the arrow goes from the star toward it; its length on screen is the edge, its number is `angle(s, C^-1 s)` in arcminutes (about the total error).

### What `status.polar` carries (published on the existing watch channel, only when a value changes)

```jsonc
"polar": {
  "state": "adjusting",                       // section 2.2
  "mode": "box" | "hand",
  "settings": { "direction": "west", "step_deg": 30, "exposure_s": 2, "bin": 2 },
  "point": 3, "try": 1,                        // solving
  "points": [{ "n": 1, "solved": true, "stars": 34, "solve_s": 2.3, "mid_unix": 1797000000.4 }],
  "turn": { "n": 2, "direction": "west", "planned_deg": 30, "turned_deg": 12.4, "speed_x": 60, "seconds": 49, "limit_s": 250 },
  "measurement": { "error": { ... PolarError ... }, "fit_rms_arcmin": 0.2, "check_arcmin": 0.4, "turn_deg": 60.3, "at_unix": ... },
  "live": {
    "error": { ... PolarError ... },           // move_alt_arcmin: + raise; move_az_arcmin: + east (sky arcminutes)
    "bullseye": { "x_arcmin": ..., "y_arcmin": ..., "total_arcmin": ..., "ring_arcmin": ... },
    "words": { "alt": "raise" | "lower", "az": "east" | "west" },   // keys, the page translates; the screw is named by the page
    "at_unix": ..., "frame_mid_unix": ..., "residual_arcmin": 0.3,
    "pending_jump": false, "updates": "on" | "paused" | "idle_stopped"
  },
  "overlay": {                                  // sensor pixels of the frame the solve used; null with a reason when there is none
    "frame_seq": 412, "width": 3008, "height": 3008,
    "star_px": [1420.5, 980.2], "target_px": [4210.0, -1300.0], "inside": false,
    "distance_arcmin": 220.0, "angle_deg": 312.0,
    "paused": null | { "key": "polar.overlay.no_star" | "polar.overlay.no_solve" | "polar.overlay.paused" }
  },
  "previous_total_arcmin": 34.1,
  "reason": null | { "key", "params", "text" }
}
```

The value's age is computed by the page from `at_unix` and the server clock offset it already keeps (dimmed after 30 s), not sent as a number that would republish every second.

### What the web needs

* Draw the overlay on the live picture with the **same transform as the picture** (binning, the flip rotation of the live view, any crop and zoom): the server gives sensor pixels; `frame_seq` says which picture they belong to, so a ring is never drawn on a newer picture with older numbers (the chip "overlay paused" then).
* The bullseye and words come from `live` (no arithmetic in the page); *Pause updates*, *Measure again*, *Finish* are routes; nothing is kept in React that the server does not also have.

---

## 5. Open questions for the owner (each with a recommendation)

**Q1. The "three-point" question: three solves with an RA turn, or a plate-solved drift?**
* **Three solves with an RA turn** (the approved design): three pictures with the RA axis turned 30 degrees between them; the circle through them has the RA axis at its centre. About 2 minutes of turning on an AM3 at 60x, plus three solves; then the live loop. Error from the Monte Carlo: 0.3 arcminute at 2 arcseconds of noise with 30 degree steps. Needs a mount that can turn one axis (or a person turning it by hand). Moves the mount: the safety section applies.
* **Plate-solved drift**: the mount only tracks; solve every 10 to 20 s for 10 to 20 minutes and read the drift of the solved centre. With a polar error `e`, the drift is at most `e x 2 pi x t / 1 sidereal day`: 1 arcminute of error gives 2.6 arcseconds in 10 minutes, the size of the solve noise. One pointing measures mostly one component (near the meridian: azimuth; low in the east or west: altitude), so a full answer needs two pointings and 20 to 40 minutes, and periodic error and a wrong tracking rate leak into it. Nothing moves except tracking, so it works on a star tracker. As a circle fit it would be hopeless (2.5 degrees of turn in 10 minutes; the error grows roughly with the inverse square of the turn).
* **Recommendation: three solves with the box's RA turn**, as approved; keep *I turn it by hand* for mounts that cannot turn one axis; **no drift method in 1.0** (it is slower, one axis at a time, and the "Dec drift" comparison in hardware check H7 already covers what it would verify).

**Q2. Turn speed on the AM3: 60x (120 s for 30 degrees) or 720x (10 s)?** The design's rule (at most 256x) gives 60x. 720x is 3 degrees per second: if the engine thread hung, cables would wrap within seconds. *Recommendation: 60x for 1.0; revisit after H1 and H2 on the real mount.*

**Q3. An axis move, or a bounded Go to along RA, for the turn?** A Go to is ended by the mount itself (safer if our process hangs) but may flip, may touch Dec, ends tracking on ZWO, and is undefined from home near the pole. *Recommendation: the axis move as designed; the Go to stays as the interim until PA-4 lands, then is removed.*

**Q4. The near-pole start (D2).** The design's default starts near the pole (counterweight down); the merged `measure` and `plan` refuse it (Dec over 70, circle under 10 degrees, sky spread under 15 degrees). *Recommendation: change the refusals to the turn angle about the axis and a circle of at least 0.3 degrees, with the hint "move the declination 2 degrees off the pole" below that; start at home by default.* (Exactly at home the telescope may look along the RA axis and the circle shrinks to nothing: that case needs the hint.)

**Q5. The live loop on the box (D7).** *Recommendation: yes, as designed* (it survives a closed sheet or a phone that sleeps; one place applies the jump and idle rules).

**Q6. Exposure and camera mode.** Should the run switch to Still mode by itself and restore the camera after, or require Still mode first? *Recommendation: require Still mode as a precondition (one fewer thing to restore), set exposure and bin for the run and restore them at Finish.*

**Q7. Which pole (design open question 1)?** The merged code aims at the refracted pole by default. *Recommendation: the true pole, as the design proposed* (the mount's tracking model is the sky's, not the refracted one), with the refraction still applied to the solved points; a one-line default change in PA-0.

**Q8. Manual mode in the first build (design open question 4).** It is already built in the page. *Recommendation: keep it; the engine run supports `waiting_for_hand` from PA-3.*

**Q9. Limits (design open question 5).** *Recommendation: ship with the altitude and hour-angle checks merged in #705, the margin, and the Sun guard; ADR 0051's zones join `check_turn` when they exist.*

**Q10. The "check" threshold (field rotation).** No real data. *Recommendation: show the number from PA-3 and offer Measure again above 2 arcminutes; set the threshold from H8.*

**Q11. After the screws are turned.** *Recommendation: PA-Done offers Solve and sync, says guiding needs a new calibration, and forgets the learned pointing offset (ADR 0047), as the design says; none of it automatic.*

---

## 8. What PA-2 built (2026-12-22)

The turn alone, internal: no route, no web, no status field. `crates/server/src/engine/polar.rs`; hooks are additive: `Command::PolarTurn(Box<TurnReq>)`, `MotionOwner::PolarTurn` (a 14th fact in `motion.rs`, in the five predicates and their truth table), `step_polar()` after `step_goto()`, `polar_cancel()` at the top of `cmd_mount_stop`, `polar_busy()` at the top of `handle`, the arm in `touches_mount`, and the `polar` field of the engine.

- **Refusals (`check_polar_turn`, nothing is sent to the mount):** no mount, a turn already running, a recording or sequence, no site, an alt-az mount, parked, a position that is not trusted or not readable, the solar guider, the tracker or the star guider running, another owner of the mount (pad, Go to, flip, calibration, pulse, a stop being confirmed, the mount says it slews), a mount that does not say whether it tracks (`polar.check.no_tracking`: the box could not put tracking back), no usable speed (`polar.turn.no_speed`: `choose_turn_speed` over the driver's `slew_speeds()`; a driver that states none, such as the simulator, is refused), then the merged `check_turn` (meridian side, near-pole rules, limits of the active setup, horizon, Sun within 15 degrees while up).
- **The move:** `slew(Primary)` at the chosen speed (west is negative: the right ascension of the reading falls), written first in the motion-intent record as `polar_turn` (continuous: a start after a kill sends our stop). Never `:Mg` pulses.
- **The watch (every 250 ms, as often as the engine's loop turns):** the angle is the sum of the reading's changes. Stop (always `send_our_stop`, then confirmed by the stop watch) at `plan.stop_at_deg()`; failures with their keys: `dec_moved` (over 0.5 degree), `wrong_way` (after 2 s, a quarter of the expected travel the other way), `no_motion` (after 5 s, under a quarter of the expected travel), `limit` (the setup's limits, margin 0), `time_cap` (twice the expected time plus 10 s), `link_lost` (4 failed reads in a row, or the driver gone), `stop_unconfirmed` (the mount still says it slews when the confirmation ends or after 12 s). A Stop motion ends the turn as `stopped`. The next turn at the same speed is stopped short by the overshoot this one measured.
- **The end:** tracking is set on again if it was on (a failure says `polar.turn.tracking_not_restored`), the outcome is kept in `PolarUnit::last` for PA-3 and said in the events `polar_turn_started`, `polar_turn_done`, `polar_turn_stopped`, `polar_turn_failed` (with `key` and `params`; a failure also raises a keyed warning notice) and `polar_turn_refused`.
- **Nothing else takes the mount meanwhile:** every command that touches the mount except Stop motion (and the stops of the capture and the guiders) is refused with `polar.turn.busy`, and so is the start of a recording.
- **Not covered:** the automatic flip and the resume steps are not blocked by the turn (a polar run is not a Sun session); the limits path is checked at the start by `check_turn` and while turning against the setup's limits at the reading; a real mount's reply to a slow RA move, its overshoot, whether `:Q#` ends tracking and what each mount does when the process dies are in the hardware checklist, section 17. Tested on simulators only (`engine/scenarios/polar_turn.rs`, with the simulated polar axis of PA-1).

---

## 9. What PA-3 built (2026-12-22)

The run: `crates/server/src/engine/polar.rs` (additive hunks; the pure machine is `polarrun.rs`), `status.polar`, the routes `POST /api/polar/start|continue|return|measure-again|updates|finish|stop` ([api.md](../../reference/api.md): the shape of `status.polar` is there), the near-pole relaxation and the true pole.

- **The machine drives the real pieces.** `Start` judges everything first (`check_run`: site, camera open, Still mode, solver ready or simulated camera, no solve or autofocus, and in `box` mode the whole arc with PA-2's `check_polar_turn`, plus: the picture where the run ends must have a north-south component of 0.3 or more, or the live loop could never tell the two screws apart: `polar.error.cannot_tell_the_knobs` NOW, not after three pictures) and answers a refusal with a key, the mount sent nothing, no state. Then `Checking -> Solving(1) -> Turning(1) -> Solving(2) -> Turning(2) -> Solving(3) -> Measuring -> Adjusting`. A picture is: wait 2 s after the stop was confirmed, ask the camera for ONE exposure (the camera's current exposure; the third try of a failed solve doubles it, up to the camera's limit, and it is put back), take the first frame made after the request, `cmd_plate_solve`, and read the answer in `polar_on_solved` (one line at the end of `step_solve`). Each point is timed at the MIDDLE of its exposure (`frame.captured_at` plus half the exposure, D4). Three tries, then `failed(polar.solve.no_solve)`.
- **The turns** are PA-2's (`cmd_polar_turn`), now sent by the run: `step_deg` between pictures (8 to 60; 20 to 45 is the design's range, 8 is what three pictures need to turn by the 15 degrees the fit asks for and what the tests use), the first picture where the mount is. The angle each turn made is counted (`status.polar.turned_deg`): **Return** turns back by that angle, not by a fixed one, and **Measure again** goes back along the arc the other way (when the mount is at the far end) or the same way again (when it is back at the start). Those are turns over ground the run has just covered: `skyctl_sky::polar::check_turn_covered` does not ask again the rules for new ground (the side of the meridian, the start from home near the pole) but still asks the angle, the limits, the horizon and the Sun. A failed or refused turn is `failed(key)` with the key and parameters of PA-2's reasons.
- **Stop motion** (`cmd_mount_stop` already called `polar_cancel`, which now also tells the run): in a turn, the turn's own stop (ADR 0030) and `stopped`; while a picture is being taken or solved, the solve is cancelled and the exposure restored, `stopped`; while adjusting it is ignored (nothing moves). `stopped`, `failed` and `waiting_for_hand` are left only by **Continue**, **Return** or **Finish**; nothing resumes by itself, a late solve or turn end is ignored. Finish is never refused, and during a turn it is a stop too. A restart leaves no run: the intent record `polar_turn` (PA-2's) is what a restart acts on, and a run is not persisted.
- **Nothing else moves the mount, takes the camera's exposure or solves during a run** (`polar_busy`: every command that touches the mount except Stop motion, Finish and the stops of the capture and the guiders; a recording; Expose, Plate solve, Still mode, opening a camera): `polar.run.busy`.
- **The live loop** (state `adjusting`, on the box): expose, solve (the mount's position as the hint), `adjust_aim` against the measurement's reference with the mount tracking, publish; as fast as exposure and solve allow. A solve that does not fit the two-screw model (a trailed picture, a wrong solve) is skipped and counted. A value that jumps by over 30 arcminutes waits for a second solve within 5 (`pending_jump`). The updates stop by themselves after 15 minutes without a change of 0.5 arcminute (`idle_stopped`; a test shortens it) and by `POST /api/polar/updates {on:false}`. `Finish` ends the loop: `done`, the last value is kept, and it is the "previous" total of the next run.
- **The cross-hair** (`status.polar.overlay`): the star is the first of `starfind::find_stars` or, when the stars are too narrow for its width test (a well focused picture at a short focal length), of the new `starfind::bright_spots` (an extended bright spot, not a hot pixel) that is at least 5 percent of the width from the edge; it is then kept as a place on the sky and found again through the solve's WCS, so the ring does not jump and the stars are searched once, not every update (the search is on the engine's thread: hardware check H10). The target is `polar::overlay` with `correction_for_aim`; a picture with no solution says `polar.overlay.no_solve`, with no star `polar.overlay.no_star`, paused updates `polar.overlay.paused`. Pixels are the sensor's (FITS numbering) of the frame the solve used.
- **The pole.** The points carry the refraction (the camera looks along the apparent direction); they are judged against the TRUE pole (`measure_aim`, `adjust_aim`, `correction_for_aim` with `aim_refracted = false`). The old routes (`/api/polar/measure|adjust`) still aim at the refracted pole by default, so the interim page is unchanged. The simulated axis (`SimPolar`) measures its errors from the true pole unless `aim_refracted_pole` is set (the old closed-loop tests set it).
- **Near the pole (D2/Q4).** The circle limit is 0.3 degree (was 10; `polar.error.too_near_the_pole` says to move the declination 2 degrees off the pole) and the interim plan's declination band is 89.7. The spread (turn about the fitted axis, 15 degrees) was always measured about the axis. Tested: the measurement finds a 25 by -18 arcminute error at Dec 85 (2 arcseconds of noise, within 1.5 arcminute), 88.6 and 89.5 (no noise, within 0.5 and 1.5), refuses 89.9; an engine run from Dec 88.6 with the counterweight down converges and returns.
- **Not built:** the field-rotation check of the three points (`check_arcmin`, Q10): the solve's `rotation_deg` is kept per point in `status.polar.points` and nothing judges it yet; ``previous`/`new` and the saved results (built in PA-5, see section 10); the web (PA-4). The three pictures are taken with the camera's current exposure and binning, not with settings of the run (Q6: require Still mode; the exposure is set by the person). A run is not restarted after a restart of the server.
- **What the simulators cannot show:** the simulated sky moves the star field with the mount's slews, so right after a turn the picture of scene 4 has no stars in it (the test puts the field back with `SimSky::recentre()` once the run is adjusting); the simulated solve answers at the time of the solve, not at the middle of the exposure (the difference is a fraction of a second here); a real mount's reply to a slow RA move, its overshoot, whether the AM3's `:Q#` ends tracking, and the live cadence on a Pi are in the hardware checklist, section 17.
- **Tests** (`engine/scenarios/polar_run.rs`, simulators only, conditions not times, about 2 minutes together): a whole run with 30 by 20 arcminutes injected finds it within 1.5, the live value follows the screws to under 1.5, idles, resumes, pauses, measures again, is stopped and returns; a failed solve is retried (third with double exposure, restored) and fails with a key, Continue tries again; Stop motion mid-turn leaves the run stopped and nothing goes on; a refused start changes nothing (nine refusals, the mount's log unchanged); nothing else moves the mount during a run; by hand; near the pole.

---

## 10. What PA-5 built (2026-12-22)

Saved settings and results: `crates/server/src/polarsaved.rs`, `GET /api/polar/saved` ([api.md](../../reference/api.md)), two small hooks in `engine/polar.rs` (`polar_remember_start` at the end of `cmd_polar_start`, `polar_remember_end` from `polar_on_change`), the start screen (`components/PolarRun.tsx`).

- **Where:** the settings file, key `polar_saved`, one entry per optical setup name (`""` is the box default when none is active), each `{settings {direction, step_deg}, results [...]}`. Not on the optical setup record itself (`setups.rs`): a setup would then carry results through every save, apply and delete of it, and the design's `PUT /api/polar/saved` is not needed because the engine saves what it knows at the two moments (a run starts, a run ends with a value). An entry of a deleted setup stays in the file (a few hundred bytes).
- **What:** results are the design's (UTC time, altitude and azimuth to move, total, previous total, measured or live), newest first, 20 kept. Settings are only the two choices the screen has today (direction, turn); the design's exposure, bin, start position and tolerance have no screen choice yet and are not saved. No site coordinates are stored (the design says none).
- **When a result is written:** once, when the run reaches `done` (Finish from the live loop, or Return) or goes idle from another state while it holds a live value; `done` then Finish does not write twice. A failed or stopped run writes nothing.
- **"Previous":** a process with no earlier run takes the newest saved total as `previous_total_arcmin` at the next start, so the "before this run" line survives a restart.
- **Policy not built:** no warning that a result is "old" and no limit in days. The design says only that an old result says nothing about a mount that has been moved since, and the screen says that in words.
- **Open (not built):** the field-rotation check (Q10): the design describes it (the rotation predicted at point 3 from turning about the fitted axis, against the solve's `rotation_deg`, scaled to the picture's half diagonal), but its threshold needs real data (H8) and its sign and mirroring convention for a flipped or rotated live view is unverified without a real mount. `rotation_deg` stays in `status.polar.points`.
