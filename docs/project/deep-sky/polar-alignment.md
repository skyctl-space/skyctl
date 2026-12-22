# Three-point polar alignment from plate solves

Status: **design approved, partly built** (the owner approved the `PA-*` mockups on 2026-12-17, after reviewing the first version: the bullseye, the edge arrow, Repeat and saving per optical setup come from that review). The approval covers the screens; the [open questions](#open-questions) are not decided, and where this file says *proposal* it stays one. The web side is built as an interim (the pull requests #894, #899 and #911: the page, the bullseye, the measure, adjust and check routes; it moves the mount with a confirmed Go to and keeps its state in the browser); the engine operation (the box's own RA turn, `status.polar`, the cross-hair overlay) is not built: see the [engine plan](polar-alignment-engine-plan.md), whose pure pieces (the state machine, the turn planner, the overlay geometry) are in `crates/server/src/polarrun.rs`, `crates/server/src/polar.rs` and `crates/sky/src/polar.rs`. Frames: `PA-Start`, `PA-Solving`, `PA-Adjust`, `PA-Done`, `PA-Failures`, `PA-Phone`, `PA-Far` in the *Polar alignment* row of the [canvas](README.md#the-canvas). It is built right after aiming, before focus (stage 3b of [plan.md](plan.md), the owner's decision of 2026-12-17); no release is named for it. Panel: `ds.polar` in [panels.md](panels.md).

## The screen

A 480 px **task sheet** beside the live view ([shell.md](shell.md), "a multi-step flow on a tablet"), opened from the Polar alignment panel in Equipment. Not a modal: the stars stay visible while the screws are turned. Closing the sheet does not stop the routine (it runs on the box); the status bar keeps its sentence. *Stop motion* stays in the sheet's footer.

| Step | Frame | Shows |
|---|---|---|
| 1. Before | `PA-Start` | preconditions with reasons, start position, direction, step, exposure, who turns (box or hand), what will move |
| 2. Three solves | `PA-Solving` | which point, try n of 3, what the solver is doing, how far the mount turned, Cancel |
| 3. Adjust | `PA-Adjust`, `PA-Far` | the **bullseye**, numbers with which screw and direction, total, age of the value, *Pause updates*, *Measure again*; on the picture, the secondary star-to-target overlay |
| 4. Done | `PA-Done` | last live value (marked as not re-measured), previous and new, *Repeat*, save and restore, what to redo |
| Failures, manual | `PA-Failures` | no solve, cloud, limit, meridian, stopped, stop not confirmed, turning by hand, weak geometry |
| Phone | `PA-Phone` | one status line and *Stop motion* only |

### The bullseye (primary display)

As on the ASIAIR: the centre is the pole, a dot shows where the RA axis is, horizontally the azimuth error and vertically the altitude error, inside rings. It is drawn from the error alone, so it never depends on a star being in the picture.

* **Seen facing the visible pole:** up = axis too high, right = axis to the right (east in the north). The person drives the dot to the centre. The southern hemisphere mirroring is unverified.
* **Sizes are angles on the sky:** `x = azimuth error x cos(latitude)`, `y = altitude error`; the dot's distance from the centre is the total error (its direction from `x`, `y`). The numbers beside it are the same sky angles. (A screw's own azimuth turn is the sky number divided by `cos(latitude)`; it is not shown.)
* **Rings auto-scale.** Four rings; the outer one is the smallest of 10°, 5°, 2°, 1°, 30′, 20′, 10′, 5′, 2′, 1′, 30″ that is at least 1.25 times the total error. It zooms in only when the error is under 90 percent of what the next scale needs, so it does not flicker. Beyond 10° the dot sits on the rim with its number.
* **Good enough** is a dashed circle (also named in words). Smaller than 5 px it is drawn at 5 px and the screen says it is not to scale.
* Red theme: the dot, rings and dashed circle differ by shape and line style, not colour.

### The picture overlay (secondary)

A ring on a bright star and where that star will be when the axis is right. When that place is **outside the picture**, an arrow from the star reaches the edge, with the distance ("target is outside: 3° 40′ this way"). With no usable star or no current solve, a chip says the overlay is paused; it is never silently missing.

### Repeat, save and restore

* **Repeat** (step 4) is a fresh three-solve run with the same settings, and then shows previous against new. It turns back along the arc just travelled, so no new ground is entered; limits and the Sun are judged again. By hand: turn back.
* **Saved per optical setup** (no active setup: a box default): the settings (step, direction, exposure, bin, start position, tolerance) and the last 20 results (time in UTC, altitude, azimuth, total, previous total, measured or live). No site coordinates.
* **Restore** loads the settings. It **cannot turn the screws back**, and an old result says nothing about a mount that has been moved since; the screen says both.

**Red theme:** the strict rule (G = B = 0, [ui-guidelines.md](../ui-guidelines.md)) covers the sheet and the overlay. Direction and state are words, arrow shapes and dashed borders, never hue.

## Method

### Idea

With only the RA axis turning, the direction the telescope looks describes a circle around the RA axis. Three solved pictures at three RA positions give three points of that circle, so its centre: **where the RA axis really points**. Compare that with where the celestial pole is for the site.

Cone error (the optical axis not square to the Dec axis) and a camera off the optical axis do not matter: they change the circle's radius, not its centre. What does matter: the Dec axis must not move, and flexure that changes between the three positions becomes error.

### Math

For each solve `i` = 1, 2, 3:

1. The solver gives the picture centre in J2000. Bring it to the apparent place of date at the exposure's **mid time** (`skyctl_sky::apparent::apparent_place`; not the precession-only `platesolve::j2000_to_date`).
2. Turn it into altitude and azimuth for the site (`skyctl_sky::horizon::alt_az`, geometric).
3. Add refraction, so the vector is where the tube physically points: Saemundsson's formula for true to apparent altitude, `R = 1.02 / tan(h + 10.3 / (h + 5.11))` arcminutes, `h` in degrees (J. Meeus, *Astronomical Algorithms*, ch. 16). Standard pressure and temperature.
4. Make the unit vector `v_i` in the horizontal frame (east, north, up).

The `v_i` lie on a small circle whose plane is normal to the RA axis:

```
n = normalise((v2 - v1) x (v3 - v1)),   sign chosen so that n points to the visible pole's side
axis altitude h_a = asin(n_up),   axis azimuth A_a = atan2(n_east, n_north)
```

Target: altitude `|latitude|`, azimuth 0 (north) or 180 (south).

```
altitude error = h_a - |latitude|                      positive: axis too high, lower it
azimuth error  = wrap180(A_a - A_target)               positive: axis turned clockwise seen from above
total error    = angle between n and the target vector
```

The formula's azimuth error is the turn of the azimuth screws; the screen shows its size on the sky, that times `cos(latitude)` (see the bullseye). For an error of several degrees the two numbers are not exactly the two legs of the total, so the total is always computed from the vectors.

Using the horizontal frame means tracking may stay **on** (stars stay round): a camera direction is still on the same circle whether the RA axis was turned by tracking or by the move.

Three points always lie on some circle, so the positions alone cannot say the fit is wrong. The check the screen shows uses something the fit did not: each solve also gives the field rotation. Turning about `n` from point 1 to point 3 predicts the rotation at point 3; "check" is the difference, scaled to the picture's half diagonal. A large value means the Dec axis moved, something flexed or a solve is wrong, and *Measure again* is offered. Its threshold is not set (needs real data).

### How good it can be

Computed with a Monte Carlo of the three-point fit (independent noise on each solved centre), **not measured on a real box**. RMS error of the found axis:

| Step between points | noise 2 arcsec | noise 10 arcsec |
|---|---|---|
| 10 degrees | 2.7 arcmin | 13.5 arcmin |
| 20 degrees | 0.7 arcmin | 3.4 arcmin |
| 30 degrees (default) | 0.3 arcmin | 1.5 arcmin |
| 45 degrees | 0.14 arcmin | 0.7 arcmin |

It hardly depends on the declination of the pointing (checked from 0 to 89.5 degrees; only a 10 degree step at 89.5 with 10 arcsec noise broke down). So the default step is **30 degrees** (60 total), 20 the smallest offered.

Errors from the inputs: a wrong **latitude** goes one to one into the altitude error. A wrong clock or longitude turns all points together about the true pole and has only a second-order effect on the size of the error.

### Live adjustment

The screws turn the whole mount: the camera and the RA axis move by the same rotation. So after the three solves the routine solves again and again, and asks which screw rotation explains the change.

* `v_ref` and `n0`: the reference direction and axis from the measurement, at time `t0`.
* At time `t`: `v_expected = Rot(n0, θ) v_ref`, with `θ` the sidereal angle turned while tracking (0 with tracking off).
* The screws apply `S = Rz(ΔA) · Re(Δh)` (`z` vertical; `e` the horizontal axis square to the mount's azimuth heading). The solved vector is `v = S v_expected`. Two unknowns, two equations: solve by a few Gauss-Newton steps from the last value.
* The axis now is `S n0`; the errors follow as above. Nothing drifts: every update is computed from the same reference, not from the previous update.

**Geometry limit:** the two screws move the picture in independent directions only if the pointing has a north-south component. The determinant is `v · north`: looking due east or west the two cannot be told apart. Require `|v · north| >= 0.3`; otherwise offer *Return to start* (the first point). Near the pole this holds below about 72 degrees of latitude.

**Updates:** expose, solve with the previous solution as the hint and the known scale, publish, repeat (expected 4 to 8 s; not measured). A picture taken while a screw is being turned is trailed and does not solve: that is normal, not a failure. After 30 s without a solve the value is dimmed with its time. One solve moves nothing, so showing each solve does not break the rule "never act on a single measurement"; still, a jump larger than 30 arcminutes is shown only when a second solve agrees. Updates stop after 15 minutes without a change or a viewer (proposal).

The overlay is `S⁻¹` applied to the pixel of a bright star with the solve's WCS. It is drawn from the model, never used to decide anything.

### A large first error (several degrees)

* **The fit is exact at any size:** the circle and the rotations use no small-angle approximation.
* **The live solve converges** in a noise-free simulation of the Gauss-Newton step (3000 random cases each, latitudes 10 to 65, `|v · north| >= 0.3`): every case up to 10 degrees of error and of screw movement from the reference; 0.7 percent failed at 20 degrees and 3 percent at 30. A step that does not converge, or a residual above the solve noise, is shown as *Measure again*, never as a number. Each update starts from the last value.
* **Elsewhere:** the first solve's mount-position hint is off by about the error, so the solver may need its whole-sky search ([#428](https://github.com/skyctl-space/skyctl/issues/428)). The meridian and limit checks use the mount's reading, which is off by about as much: keep a margin of the last measured error (unknown before the first run: 5 degrees). A screw can reach the end of its travel: move the tripod and measure again.
* **Not verified:** noisy data and real screws with large errors (play, a base that is not level). A tilted base makes the azimuth screw also change altitude a little; the live loop fits two named rotations, so the error of that is unknown. Repeat after a large correction.

### Sources, and what is not verified

* The circle and rotation geometry above is derived here. No code was read or copied from another program.
* Refraction: Meeus, ch. 16 (Saemundsson). Not checked against the book's worked example yet.
* Prior art for the workflow only: [KStars Ekos Polar Alignment Assistant](https://kstars-docs.kde.org/en/user_manual/ekos-align.html) (three captures, turn from a position near the pole with counterweights down, or elsewhere near the meridian; live re-estimate while turning the knobs), and N.I.N.A.'s *Three Point Polar Alignment* plugin (three points along RA, then continuous solving). The plugin's math and settings were **not** verified first-hand.
* Not verified: the southern hemisphere wording and signs, that each mount's axis move turns RA only, how screws behave under load on any real mount, the solve noise at the owner's focal lengths, the whole method on a real sky.

## What exists today

| Piece | Where | Note |
|---|---|---|
| Plate solve job, progress, cancel, simulated answer | `crates/server/src/engine/solve.rs` (`cmd_plate_solve`, `step_solve`, `cmd_solve_cancel`) | 120 s limit; solves `cam.last_frame`; hint is the mount's position, 5 degrees ([#428](https://github.com/skyctl-space/skyctl/issues/428)) |
| Solver process, attempts, WCS | `crates/server/src/platesolve.rs`, `starfind.rs`, `solverdata.rs` | returns J2000 centre, scale, rotation, WCS |
| Apparent place, alt/az | `crates/sky/src/apparent.rs`, `horizon.rs` | no refraction |
| Axis move, stop | `Mount::slew`, `Mount::stop` in `crates/core/src/mount.rs`; all four drivers | the pad uses it |
| Pad command and dead-man lease | `engine/cmd_mount.rs` (`cmd_mount_slew`, `stop_now`), `engine/mount.rs` (`step_pad_lease`) | |
| Stop confirmation | `engine/mount.rs` (`verify_our_stop`), [ADR 0030](../../adr/0030-confirm-our-own-stops-never-interfere.md) | |
| Who is moving the mount | `engine/motion.rs` (`MotionOwner`) | needs a new owner |
| Sun guard, Go to preflight | `engine/goto_point.rs` ([ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md)) | guards Go to only |
| Position limits per optical setup | [ADR 0051](../../adr/0051-software-limits-for-mount-positions-per-optical-setup.md) (proposed), [#430](https://github.com/skyctl-space/skyctl/issues/430); a first part is merged (#705): `crates/server/src/mountlimits.rs` (lowest altitude, hour-angle range), judged by `limits_guard` in `engine/goto_point.rs` | **Go to only**; does not cover axis moves. No zones yet |
| Simulated mount and sky | `crates/mount/src/simulator.rs`, `crates/core/src/sim.rs`, the simulated solve | no polar axis, no geometry: the solve answers where the mount says |

## What is missing

1. A pure module (`crates/tracking/src/polar.rs`): axis from three directions, the screw solve, refraction, conditioning, the path check of a planned turn. No I/O.
2. An engine operation `engine/polar.rs` with its states and `status.polar`.
3. A timed one-axis move with a dead man (below).
4. A `polar` entry on the optical setup (`crates/server/src/setups.rs`) for the saved settings and results.
5. Routes, the panel and sheet, strings, a guide page, a tour or glossary entry.
6. A simulator with a real polar axis.

## The engine operation

`idle → checking → solving(1) → turning(1) → solving(2) → turning(2) → solving(3) → adjusting → done`, plus `waiting_for_hand` (manual, in place of `turning`), `stopped`, `failed(reason)`. A failed solve is retried twice more (the second time with double the exposure, up to the camera's Still limit), then waits for the person: *Retry*, a longer exposure, or *Stop here*. Solved points are kept. Nothing resumes after a restart.

**Preconditions** (each a written reason): camera open and able to take a Still exposure; solver and index files ready; site and clock set; for the box to turn: mount connected, equatorial (not alt-az), not parked; no recording, sequence run, calibration frames, guiding or solar tracking, Go to, flip or another solve. The Sun profiles grey it with "needs stars" in the screen; the API refuses nothing because of the profile (ADR 0021).

It takes its own exposures and waits for a frame whose start is at least 2 s after the mount reported stopped. It switches sidereal tracking on if it is off (part of the confirmation) and restores the previous state at the end.

### Moving the mount

An **axis move on RA only**, not a Go to: a Go to may move Dec, flip, and on ZWO ends tracking. The engine calls `slew(Primary)` at the offered speed nearest below 256x (about 1 degree per second), follows the reported position every second, stops short by the measured stopping distance and confirms the stop. The exact angle is not important (20 to 45 degrees all work); the solves measure what happened.

Safety rules:

* **Confirm** on start, naming the direction and the total turn. **Stop motion** at any moment ends the turn; the routine goes to `stopped` and never continues by itself.
* A **time cap** per turn (twice the expected time); over it, stop and fail. The engine is the dead man: if the box's process dies during a turn the mount keeps moving until its own limit. Same hazard as the pad; the moderate speed bounds it. Hardware check below.
* **Meridian:** away from home, the whole turn must go away from the meridian on the side the mount is on (never toward counterweight-up). Within 5 degrees of the meridian the person says which side the tube is on. The other direction is greyed with the reason.
* **Near the pole** (Dec above 75 degrees) the hour angle says nothing about the axis: require the mount at home, or the person's word that the counterweight is down, and at most 80 degrees of turn from there.
* **Limits (#430):** check the planned arc (sampled every degree) against the active setup's lowest altitude and hour-angle range (and zones once ADR 0051's are built) **before** moving, and stop if a reading during the turn breaks one. Today's code judges Go to only, so this is a new caller of the same judge (`mountlimits::check_slew`). No override here.
* **Sun:** refused when the Sun is above -1 degree and any point of the arc is within 15 degrees of it. No ticket.
* **Never during a recording** or a run.
* A stop that cannot be confirmed, or a lost link: the routine ends with the message in `PA-Failures`; only stops are sent (ADR 0030).

### Mounts that cannot do it

| Case | What happens |
|---|---|
| Alt-az mode | refused with the reason |
| No mount connected, a star tracker, or a driver that cannot turn one axis | **manual mode**: "turn RA about 30 degrees west, then press Solve". The routine moves nothing. The meridian and limit rules cannot be enforced and the sheet says so |
| Clutches used on a mount without encoders | its position is lost: say so, home it afterwards |
| Speeds | OnStep offers 1x, 8x, 20x, 48x and top: take 48x (about 150 s for 30 degrees). Sky-Watcher: at most 400x, takes about 1.3 s to stop |
| HAE69C | a stop may not take; the confirmation and resend of ADR 0030 apply. Verify before unattended use |

After screws are turned the mount's pointing model is stale: offer *Solve and sync*, say that guiding needs a new calibration, and forget the learned pointing offset (ADR 0047).

## API

In `crates/server/data/api-routes.json`, then OpenAPI and `docs/reference/api.md`. State is `status.polar`: step, try, points solved, turned angle, errors (arcminutes), age of the value, reason.

| Route | Tag | Body and effect |
|---|---|---|
| `POST /api/polar/start` | `moves` | `{confirm:true, mode:"box"\|"hand", direction:"west"\|"east", step_deg, exposure_s, bin}`; `"check_only":true` judges the preconditions and the arc and moves nothing |
| `POST /api/polar/continue` | `moves` | retry a solve, carry on after `stopped`, or (manual) "I turned it, solve" |
| `POST /api/polar/return` | `moves` | `{confirm:true}`: back to the first point, same rules |
| `POST /api/polar/measure` | `moves` | `{confirm:true}`: three new points (*Repeat* and *Measure again*), turning back along the last arc |
| `POST /api/polar/updates` | `session` | `{on}`: pause or resume live updates |
| `GET /api/polar/saved` | `read` | the active setup's saved settings and results |
| `PUT /api/polar/saved` | `settings` | save settings, or add the last result. Restore is the screen loading these into step 1; it moves nothing |
| `POST /api/polar/finish` | `session` | ends the routine, keeps the last result, stops a turn; never refused |
| `POST /api/mount/stop` | `session` | unchanged; also ends a turn |
| `PUT /api/debug/sim-polar` | `test` | `{alt_error_arcmin, az_error_arcmin, solve_noise_arcsec, fail_solves}` |

Journal events: `polar_align` with step, errors and reason. No coordinates of the site.

## Simulator and tests

**Simulator work:** the simulated mount needs a real geometry: an RA axis with a settable altitude and azimuth error, axis counts changed by `slew` and tracking, a Dec value, and a simulated solve computed from that geometry and the clock (with noise and forced failures) in place of "where the mount says". Moving the "screws" (the debug route) changes the axis while the routine adjusts. Without this nothing here can be tested end to end.

| Test | What it pins |
|---|---|
| Unit (`polar.rs`) | recovers injected errors over latitudes, declinations, steps, both hemispheres, across the azimuth wrap; refraction; screw solve with tracking on and off; refuses weak geometry; noise table above |
| Engine scenarios | the whole run; a failed solve and retry; Stop in a turn; meridian, limit and Sun refusals send the mount **nothing**; refused during a recording; time cap; lost link; previous tracking restored |
| Browser | the sheet on tablet and phone: reasons, progress, error words, Stop motion present |

## Hardware checks

Add to [hardware-checklist.md](../hardware-checklist.md) when built; all unverified today. Per mount (AM3, HAE69C, Sky-Watcher, OnStep):

1. A 30 degree turn moves RA only (the Dec reading unchanged), in the direction shown, at the expected speed, and stops.
2. Kill the server during a turn: what the mount does.
3. Stop motion during a turn: it stops; on the HAE69C check the resend.
4. Turn the altitude screw a known way: the arrow and the sign agree; same for azimuth; write down which screw does what.
5. Measure, adjust, measure again: the second measurement agrees with the last live value; compare with another tool (hand control routine or N.I.N.A.) and with declination drift.
6. Three measurements without touching anything: the scatter (the real noise).
7. At the longest focal length used: solve time, and whether updates are usable.

## Open questions

1. **Which pole:** the true celestial pole, or the refracted one (higher by about 1.7 arcminutes at 30 degrees of latitude, more at low latitudes)? Proposal: the true pole.
2. **"Good enough" threshold:** 2 arcminutes is drawn and is saved per setup; should the default be computed from focal length and exposure?
3. **Does the solar UI get it too** (daytime is impossible, but the same box at night)? Not drawn.
4. **Manual mode in the first build**, or only box-driven?
5. **Depends on #430:** ship with the altitude and hour-angle checks merged in #705, or wait for the full limits of ADR 0051?
