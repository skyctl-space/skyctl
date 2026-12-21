# Guiding sources: a guide camera and the main camera

Status: **proposed** (2026-12-20). Nothing in this file is built. It answers the owner's walkthrough decision 7 of 2026-12-20 ([asiair-to-skyctl-walkthrough-2026-12-19.md](../asiair-to-skyctl-walkthrough-2026-12-19.md#decisions-owner-2026-12-20)): *the multistar guider takes its picture from both a second guide camera and the main camera, from the start. Devices gets a guide camera slot, and the main camera is a guiding source too.* By [ADR 0073](../../adr/0073-the-deep-sky-ui-is-designed-in-docs-before-it-is-built.md) the panels are designed here before they are built; the rows of [panels.md](panels.md) that change are changed in the same pull request as this file.

The decisions this file keeps: multistar guiding shows the marked stars and a count only, and the guider picks and replaces its stars by itself (README decision 3). When all guide stars are lost the run keeps exposing and tags the frames `unguided` (decision 6). Pause keeps guiding (decision 12). Guiding is native, with no PHD2 bridge. The first release may ship unguided (decision 13).

"Unverified" means that nobody has checked it on real hardware. Every hardware statement below that is not taken from AGENTS.md or an ADR is unverified.

## 1. What exists today (read from the code on 2026-12-20)

| Piece | Where | What it does | What it does not do |
|---|---|---|---|
| The guider | `crates/tracking/src/guiding.rs` (`Guider`, `step`, `judge`) | Built for a disc or a blob measured about 10 times a second. It averages a window (10 s by default), judges after half a window, uses a 3 px dead band (Dec has its own, 5 px at least) and a gain of 0.7, and pulses at most 400 ms (1500 ms when far off). It also has a drift feed-forward, an adaptive rate, a divergence watchdog with backoff (`BACKOFF_*`), self-boost (ADR 0049), Moon and planet presets, and a sparse mode for lane recordings | No star guiding, no multistar, no dither, no settle, no Dec compensation by `cos(dec)` |
| The engine's seam | `crates/server/src/engine/guide.rs`, `trait GuideAlgorithm` | The engine asks a guider these things only: a position, a tick, and an order to judge. The trait comment names "a star guider, stage 2" as its second implementation | Only `SolarGuider` implements it |
| Calibration | `Calibrator` in `guiding.rs` and `begin_calibration` and `step_guide` in `engine/guide.rs` | Moves one axis out and back, then the other, and takes medians. The move is sized to the field (1 to 20 s, 120 s in all). It retries twice and refuses a residual above 50 %. It is given up after 30 s without a position | No backlash clearing, no PHD2-style step calibration |
| Calibration file | `crates/server/src/calstore.rs` | Saved with a `Context`: the camera's name, focal length, pixel size, binning and mount. It records the side of the pier from the hour angle ([ADR 0037](../../adr/0037-guiding-calibration-keeps-its-pier-side.md)). A restore returns `AsSaved`, `TurnedOver` (`flip::flipped_calibration`, using `Mount::dec_guide_follows_pier`) or a refusal. Nothing is saved for the simulator | It has no notion of which camera a calibration belongs to, other than the camera's name |
| Where frames come from | `engine/frame.rs` `on_frame_inner`, then `engine/sun.rs` | The main camera's whole frame, analysed about 10 times a second. The chain is detect, tracker, Sun model, then the guider. During a recording the guider holds its pulses while frames are taken, with a forced correction as an escape (`guide_hold_plan`). Lanes are judged once per burst | No crop for guiding. The camera's ROI is set only by the person (`cmd_set_roi`) |
| Cameras | `Engine.cam: CameraUnit` → `CameraPort` (`engine/camera_port.rs`), one thread per opened camera (`camera_thread.rs`, [ADR 0068 addendum](../../adr/0068-the-engine-is-split-by-moves-first.md)) | **One camera.** `Frame.source: SourceId` has one value, `Main`, and its comment says "a second camera (guide, finder) adds one. Nothing reads it yet." The `Camera` trait has ROI, binning and a blocking `capture(timeout)`. The engine gives the camera's thread a go and waits for the frame in 1 s slices. A camera counts as failed after twice its exposure plus 10 s | No second camera, no guide camera slot |
| Pulse guiding | `Mount::pulse_guide`, `guide_for`, `dec_guide_follows_pier` (`crates/core/src/mount.rs`) | Pulses go through the mount. The ZWO driver splits them into 2.5 s chunks (`MAX_PULSE_CHUNK`) | No ST-4 through a camera: `ASIPulseGuide` is not bound, and the ASI info's `st4` field is read by nothing |
| Dither | `night.rs` `dither_once`, `nudge` ([ADR 0077](../../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md) item 5) | A seeded walk of pad moves with a lease, made between groups of frames | Skipped while guiding is on, so a guided run has no dither today |
| Star measurement | `starfind.rs` (`find_stars`, for the plate solver), `starhfr.rs` (centroid and HFR, `survey`), `starfocus.rs` | Stars with x, y and flux, and a median HFR that leaves out saturated, blended and hot pixels | No signal-to-noise ratio per star, no guide-star choice, no tracking of a star from one frame to the next |
| Simulator | `crates/camera/src/simulator.rs` scene 4 (`star_field`: 70 fixed Gaussian stars that follow focus and `SimSky::offset()`), `crates/core/src/sim.rs` | A steady drift while tracking (`TRACKING_DRIFT`, 0.4 and -0.25 px/s), rotated axes, and `pulse()` | No periodic error, no seeing on the star field, no second camera |
| Logs and routes | `events.jsonl` (`calibration_*`, `guide_correction`, `guide_response`, `guiding_backoff`, `guiding_diverged`, `guiding_stop`, ...), `sessionlog.rs` `note_pulse`; `/api/guiding/calibrate`, `/start`, `/stop`, `/params`, `/aggressiveness` | The solar guide's whole record | No guide log file per step. The deep-sky `ds.guide_log` panel is *Coming soon* |

Earlier research on porting PHD2's algorithms (two local research notes of 2026-12-14, not in the repository) reached two conclusions. Calibration, the output stage, `Star::Find`, the mass checker and settle were reproduced exactly against PHD2's own code. The remaining risk is "star detection on real frames, frame and pulse timing with a second camera on the engine thread, and real-night validation". That research also says the solar guider (a 10 s window and a 3 px dead band) would cost a factor of 3 to 6 in bandwidth on 1 to 4 s star frames. **The star guider is therefore a second `GuideAlgorithm`, not a new preset of the solar one.**

## 2. The two sources, in one sentence each

* **Guide camera:** a second camera, on a guide scope or an off-axis guider, takes short exposures in a loop (about 0.5 to 4 s) all night. Every frame is one measurement, and every measurement can give a correction. This is ASIAIR's and PHD2's model.
* **Main camera:** the imaging camera is also the guide camera. **A camera exposes one frame at a time (`Camera::capture`), so there is no guide picture while a 300 s light frame is exposing.** Guiding on the main camera means one measurement per finished frame, from the frame's own stars, with the correction made between frames. That catches drift (polar alignment, flexure, refraction) but not periodic error shorter than a frame. With short frames (seconds, as with the solar guider), it is per-frame guiding as with a guide camera.

Reading a small window of the sensor while a long exposure runs is not possible through our `Camera` trait. Whether any camera we support could do it is unverified, and it is **not planned**. "Cropped star frames" for the main camera means boxes cut out of each finished frame around the guide stars, in software. That is cheap to analyse and cheap to send to the screen.

**One source guides at a time.** It is chosen when guiding starts (the Guiding panel, or the run's `start_guiding` step). If no source is named: the guide camera when one is connected, otherwise the main camera.

## 3. The guide camera as a Devices slot

### 3.1 What the person sees

`ds.devices` gets a **Guide camera** row under **Camera**. It has Connect (the found list with Rescan), Disconnect and the camera's name, the same row as the main camera's (`web/src/deepsky/devices/Device.tsx`). It has these rules:

* **The same camera cannot be both.** A camera that is open as the main camera is shown in the guide camera's found list greyed, with the reason "in use as the main camera", and the other way round. Two cameras of the same model are told apart by their serial number, as the rotator is (`find_rotator`). The serial number is kept in the box's settings and is never written in the repository or a log line that leaves the box.
* **Each role remembers its camera by serial number.** After a re-plug or a restart, each camera opens in the role it had. If two cameras give no serial number, the order in which they were found decides, and the row says "could not tell the cameras apart: check which is which".
* **Disconnect while guiding** is refused with its reason, as for the main camera during a recording today (`busy` in `Device.tsx`).
* **Settings under the row** (shown when it is connected): exposure (0.1 to 10 s, presets 0.5, 1, 2, 4 s, default 2 s), gain (the driver's range, default the driver's unity gain if it reports one, otherwise its middle), binning (what the driver offers, 1 by default), and **Focal length of the guide scope** (mm). The focal length and the pixel size give the guide camera's scale, which the dither amount in arcseconds and the error in arcseconds need. An off-axis guider shares the main telescope's focal length: one switch, **Off-axis guider** (`uses the main telescope`), fills it in and greys the field with that reason. The cooler and readout modes of a guide camera are not offered in this design. A guide camera with a cooler would get the main camera's controls later (`ds.camera_extras`).
* **Turns with the rotator** (a switch, shown only when a rotator is connected). Off by default (a guide scope). On for an off-axis guider behind the rotator. It decides whether a rotation makes the guide camera's calibration out of date (section 5).

### 3.2 What the engine needs

* **A second `CameraUnit`, `guide_cam`, beside `cam`, with its own `CameraPort` and its own camera thread.** The thread already exists per opened camera (ADR 0068 addendum). The engine stays the one thread that drives both (ADR 0004). No handler touches either camera.
* **`SourceId::Guide`** is added. Every frame of the guide camera carries it. **A guide frame never reaches the tracker, the Sun model, the recorder, the stacker or the live view's histogram.** `on_frame_inner` sends a `Guide` frame down one path only: star measurement for the guider, and the guide picture for the screen. A test pins this down: a guide frame with a bright disc in it changes nothing in `status.sun` or the recorder's counts.
* **A guide exposure loop** that the engine runs as it runs the main camera's: a go, then a rendezvous with the camera's thread, with waits in slices and never a block. The two cameras are independent. A 300 s main exposure and a 2 s guide loop run side by side. The engine's inbox has to accept a frame from either camera thread in any order. This is the timing risk the research named; the slice proposed below (G3) proves it on the simulators with a short loop beside a long exposure.
* **A guide camera that stops answering** is handled as the main camera's drop is today (issue #95): a notice, an event `guide_camera_lost`, the engine finds it again by itself, and guiding starts again by itself once it is back (section 6). **A main camera that drops still stops its capture.** A guide camera that drops never stops the capture.
* **Status:** `status.guide_camera` (connected, name, exposure, gain, binning, scale, loop running, last frame time). It is a new block, so the main camera's `status.camera` does not change shape. The API-shape goldens gain the new block. The other goldens must not change while no guide camera is connected.
* **Routes** (in `crates/server/data/api-routes.json`, with the OpenAPI file rewritten): `GET /api/guide-camera/list` (read), `POST /api/guide-camera/connect` and `/disconnect` (control), `PUT /api/guide-camera/settings` (control), `GET /guide.jpg` (read: the last guide frame, stretched for the screen, or the cut-out boxes in the main-camera source). The existing `/api/guiding/start` and `/api/guiding/calibrate` take an optional `source` (`guide_camera` or `main_camera`). Without it they keep today's behaviour on the solar screen, so the solar screen does not change.

### 3.3 The ADR 0068 window

The move window of ADR 0068 closed on 2026-12-16 (plan-1.0.md). The refactor still goes on one pull request at a time (P4.6, the seams). The second camera is exactly what that ADR made room for ("leave the file as it is and add the second camera beside it" was the rejected alternative). So:

* The slices that touch `crates/server/src/engine*` (G3, G5, G6, G7 below) are **feature pull requests on the engine**. Each goes in when no refactor pull request is open on the same files, rebases on the refactor's main, and states in its description which seam it uses.
* **The goldens (`engine/scenarios`) must not change** with no guide camera connected. A slice that changes one is wrong until it says why.
* The pure work (the star guider's algorithms, the star finder, settle, dither planning, the simulator) is **outside the engine** and can start at once.

### 3.4 USB

* Issue #105 rule: **no warning in advance** (owner's decision). The app reports only trouble it has seen (`status.usb_trouble`, event `usb_trouble`). With two cameras, the event and the message say **which** camera dropped.
* What a guide camera adds to the bus has not been measured. Guide frames are small next to a main camera's frames, but where the guide camera is plugged in (the same controller as the main camera or the drive, or a hub on the main camera) may matter. On the Pi 5 the two blue ports are on different controllers (AGENTS.md). A guide camera hung from the main camera's own hub, as the EAF is, shares that camera's link. Whether that causes trouble is **unverified**: an item for the hardware checklist (G10).
* `usbfs_memory_mb`: a guide frame is far below 8 MiB, but the 16 MB default is **shared by all devices**. Whether two cameras on the default limit are enough is **unverified**. The udev rule already raises it for ZWO (through libasi), Player One, ToupTek and QHY.
* **Two cameras of one maker in one process**, through one vendor library (for example two ZWO cameras through libasi, opened by index), has not been run in this app. **Two makers at once** (a ZWO main camera and a QHY guide camera, both libraries loaded) has not been run either. Both are unverified, and both are G10 checklist items. The simulator proves only our side.

## 4. Guiding on the main camera

### 4.1 Long frames (the usual deep-sky case)

* **Measurement:** when a light frame has been read out, the guider finds its stars (the same finder as for the guide camera; `starhfr.rs` can be reused for the centroids), matches them against the reference stars by position, and takes the multistar offset (section 5.3). The frame itself is saved untouched (raw data is the product). The boxes around the guide stars are cut out of it for the screen.
* **Correction between frames only.** The correction is sent after the readout and before the next exposure starts, as the dither nudge is today. The next exposure waits until the pulses have ended, plus a short settle (a setting, 2 s by default). No pulse is sent during a light frame in this source. A pulse during a long exposure would move the stars while the frame is taken, and with one measurement per frame there is nothing to check it against until the frame is over.
* **What it can and cannot correct:** a steady drift, at one correction per frame. Polar misalignment, flexure and refraction are corrected this way. Periodic error with a period shorter than about two frames is not corrected, and the frames show it as trailing. The panel says so in one line when this source is chosen: "Guiding on the main camera corrects drift between frames, not the mount's periodic error."
* **Drift prediction:** a correction that runs continuously during the exposure, at the drift rate the guider has measured (the solar guider's `DriftModel` does this for the Sun), would catch more. It means pulses during light frames, so it is **owner question 2** (default: no).
* **A frame with too few stars** (cloud, a passing tree) gives no measurement. That frame is tagged `unguided`. The next correction waits for the next good frame. Two frames in a row with no measurement raise `guide_stars_lost` (section 6).
* **Calibration** needs pictures of the stars moving, which long frames cannot give. It runs **before the run's first light frame**, with short exposures (2 s, binned 2x2 where the camera can bin, gain as the run's), in Still mode. These frames are not saved. The run's start sequence calls it after centring (walkthrough decision 4) and before the first frame.

### 4.2 Short frames

When the main camera's exposure is short (10 s or less: a threshold to tune on the simulators), the main camera is guided as a guide camera would be: one measurement per frame, a correction after each frame, sent during the next frame. This is what the solar guider does now with its own frames. **The solar screen's guiding is not changed by this design.** The Sun, the Moon and the planets keep the solar guider. The star guider's main-camera source is for the `other` profile, where the stars are.

### 4.3 Dither through the guider

With guiding on, the dither goes through the guider, as PHD2 does it and as ASIAIR is described as doing it (walkthrough step 8). ADR 0077's pad nudge stays for a run without guiding. This **amends ADR 0077 item 5** ("skipped while guiding is on"). The slice that builds it (G7) carries an ADR or an addendum.

* **The amount** is in arcseconds (the Target form's field today), converted to the source's pixels with its scale. The walk stays the seeded one of ADR 0077 (the same seed gives the same places, and the walk never wanders from the start). The guider moves its **lock position** by that offset, and a recentring move takes the mount there: PHD2's fast recentre, in steps, with no algorithm in between.
* **Guide camera source: settle by measurement.** The next light frame starts when the error has stayed within the tolerance (1.5 px of the guide camera by default) for the settle time (10 s), or when the time-out ends (60 s). A time-out never stops the run: the frame starts and the dither is logged as not settled (`dither_failed`, as error-handling.md has it).
* **Main camera source: settle by time only.** A settle by measurement would cost a whole light frame. So: the calculated move is made between frames, the settle time is waited, and the next frame's measurement shows whether the dither landed. A frame whose measured offset is far from the new lock position (more than 3 times the tolerance) is tagged `guide_suspect`, a new tag that joins error-handling.md's list.
* A dither is never asked for during a settle (PHD2's refusal, the NINA pain point). The runner asks only between frames, after the previous settle has ended.

## 5. Calibration, stars and the guide log

### 5.1 Calibration per source and per side of the pier

* **The calibration is kept per source.** `calstore::Context` gets a `source` field (`guide_camera` or `main_camera`). A guide camera calibration and a main camera calibration live side by side and never stand in for each other. The camera's name, focal length, pixel size and binning are already in the context, so a change of guide scope, binning or camera makes the old calibration not fit, as now. An old saved calibration with no `source` field is the solar main camera's.
* **The side of the pier: unchanged ([ADR 0037](../../adr/0037-guiding-calibration-keeps-its-pier-side.md)).** The side comes from the mount's hour angle and is saved with the calibration. After a flip it is turned over (`flipped_calibration`, which asks `dec_guide_follows_pier`). On the other side a restore turns it over or refuses it. A mount at home or parked is not judged. This holds for both sources.
* **Dec compensation, new:** star guiding happens at declinations up to about 70 degrees, where the RA rate in pixels per second shrinks with `cos(dec)`. The calibration records the declination it was made at, and the RA rate is scaled by `cos(dec)/cos(dec_cal)` when guiding starts and after each Go to. This is a known PHD2 behaviour. The Sun never needed it (±23.4 degrees, recalibrated every day).
* **Rotation:** a rotator that turns invalidates the main camera's calibration and, when **Turns with the rotator** is on, the guide camera's. The calibration is turned by the measured angle, as a first guess, and is marked "rotated: recalibrate when you can". A rotator never turns during a recording (ADR 0045), so this happens only between targets.
* **The calibration method:** PHD2's step calibration (steps until the star has moved about 25 px, backlash clearing in Dec, the RA rate and angle from the steps) as the faithful core, with **our refusals as a layer around it** (a residual above 50 %, axes more than 25 degrees off perpendicular, the trend and divergence watchdog). The research recommends this. PHD2 only warns where ours refuses, and ours caught issue #304. This is **owner question 4**.
* **Unattended:** `guide_calibration_failed` keeps its error-handling.md rule: 2 attempts, then the run goes on unguided and tagged. A calibration is never made during a light frame.

### 5.2 After a restart or a flip

* After a flip, guiding starts again with the turned-over calibration and settles before the next frame. The flip's re-centre comes first (ADR 0077, ADR 0079).
* After a restart or a power cut ([persistent-run.md](persistent-run.md)): `start_guiding` is a step that "carries on" (it moves the mount only by guide pulses). The calibration is restored from `calstore` for the source and the side. If the side is unknown (persistent-run.md: "a move is needed"), guiding waits with the rest of the run for Resume. It never guesses a side.
* A guide camera that does not come back after a restart: the run goes on unguided and tagged (`guide_camera_lost`), and guiding starts by itself when the camera is back.

### 5.3 Stars: picking, multistar, losing them

* **The guider picks its stars itself** (README decision 3): no star list, no tapping a star, no per-star numbers. The panel shows the marked stars and a count. Tapping to choose a star is **owner question 7** (default: not offered).
* Picking (PHD2's AutoFind, ported): local maxima on a smoothed frame. Unsaturated stars come first (a peak under 90 % of saturation), with a signal-to-noise ratio of 6 or more, away from the edge, at least 25 px apart. Up to 9 stars: the primary and the secondaries.
* Measuring: PHD2's `Star::Find` (the centroid inside a search box, a sigma-clipped background, the SNR and HFD). The mass check rejects a frame whose star suddenly brightens or fades (cloud, a satellite).
* **Multistar:** the secondaries' movements are averaged with the primary's, weighted by SNR, and outliers are left out. As PHD2 does it, the average is used only when it is smaller than the primary's own offset. A primary that is lost is **replaced** by the best secondary, and the lock position moves with it so that nothing jumps. The panel shows "star replaced" for 5 s.
* **Hot pixels:** a 3x3 median before picking, so a hot pixel is never taken as a star. A dark library for the guide camera is **owner question 6** (default: not in the first version).

### 5.4 The guide log and the events

* **The per-step record** (time, frame number, source, the offset in camera and mount axes, RA and Dec pulses, star count, SNR of the primary, HFD, lost or kept, the dither and settle state) is written as one line per measurement to `logs/<date>/guide-<local stamp>.log` beside the session's events. Names are local and the contents are UTC (ADR 0031). The format is PHD2's guide log, so that PHD2 Log Viewer can read it. Whether to write that format is **owner question 5**. Our `guide_correction` and `guide_response` events go on as now.
* **`ds.guide_log`** (Logs) reads that file: a table of the last steps and a graph of the RA and Dec error, which is the same graph as in the Guiding panel, larger.
* **Events** (all in `messages.en.json` with keys, ADR 0053): `guide_camera_connected`, `guide_camera_lost`, `guide_camera_back`, `guide_star_replaced`, `guide_stars_lost`, `guide_stars_back`, `guide_calibration_done` and `failed` (with the source and the side), `dither_settled` and `dither_not_settled`.

## 6. Unattended behaviour and alerts

This uses [error-handling.md](error-handling.md) and [unattended-nights.md](unattended-nights.md) as they stand. It proposes two new classes and one new tag (`guide_suspect`, section 4.3); they are added to error-handling.md by the slice that builds them (G8), not by this file.

| Class | Noticed | Default | Message (severity) |
|---|---|---|---|
| `guide_stars_lost` (exists) | Guide camera: no star found for 10 s. Main camera: two frames in a row with no measurement | **Keep exposing; frames tagged `unguided`** (decision 6). The guide camera's loop goes on and looks for stars at the last lock position, then over the whole frame. Guiding starts again by itself when stars are found again, with a settle before the next frame, and moves the mount only by guide pulses. No pause, skip or park | "Guiding lost its stars: frames are tagged unguided" (warning, once per loss), then "Guiding found its stars again" (note) |
| `guide_camera_lost` (new) | The guide camera stops answering (the engine's own detection, as for the main camera) | Keep exposing, frames tagged `unguided`; the engine finds the camera again by itself; guiding starts again and settles. **The main camera's capture is never stopped by it** | "The guide camera stopped answering: going on unguided" (warning) |
| `guide_source_unusable` (new) | At the start: the source asked for is missing (no guide camera; or the main camera source with no star in the calibration frames) | The start's `start_guiding` step fails as `guide_calibration_failed`: 2 attempts, then the run goes on unguided and tagged. It never switches source by itself (**owner question 3** has the default source, not a fallback) | "No guide camera: the run goes on unguided" (warning) |
| `guide_calibration_failed`, `guiding_diverged` (exist) | as error-handling.md | as error-handling.md, per source | as error-handling.md |

* **A frame is tagged `unguided`** when the guider had no lock for more than 10 % of its exposure (guide camera), or when its own measurement failed (main camera).
* Pause keeps guiding (decision 12). Stop motion halts every axis ([shell.md](shell.md)), so guiding stops with it and the run waits.
* The phone's Glance card 3 shows the state, the RMS and the star count, and nothing to press other than Stop motion.

## 7. The panels

What changes in [panels.md](panels.md) with this file (changed in this pull request):

| Panel | Change |
|---|---|
| `ds.guiding` | The backend column names both sources and this file: the source chosen at start (a two-way choice, greyed with its reason where a source is missing), the guide picture (the guide frame or the boxes cut out of the main frame) with the marked stars and their count, RMS in arcseconds and pixels, the graph, Calibrate, Start and Stop, the dither and settle line, the "drift only" line for the main camera. GM-* frames stay authoritative for the layout. The source choice is not drawn in them yet: drawing it is part of G4 |
| `ds.devices` | A **Guide camera** row under Camera: connect, disconnect, the found list (a camera in the other role greyed with its reason), exposure, gain, binning, guide focal length, *Off-axis guider*, *Turns with the rotator*. The *not built* list names it |
| `ds.guide_log` | The per-step file and its table and graph (section 5.4), both sources |
| `ds.live_view` | Nothing changes. The guide picture is in `ds.guiding`, not in Live view |

No new panel id is registered. The Guiding panel has the guide picture already (`GuidingSoon` reserves `guide_frame`, `guide_rms` and `guide_graph`).

## 8. Build plan, in small slices

Each slice is one pull request, tested on the simulators, says "tested on simulators only", and updates panels.md where a panel changes. "Engine" marks a feature pull request on `crates/server/src/engine*` (section 3.3).

| Slice | What | Engine | Needs hardware | Tests |
|---|---|---|---|---|
| **G1** | The star guider's pure core in a new crate (or a module of `skyctl-tracking`): `Star::Find`, AutoFind, the mass check, multistar, the Hysteresis and Resist Switch algorithms, the output stage with Dec compensation, the settle tracker, the seeded dither planner. Everything injected-time, pixels in and pulses out, with PHD2's licence notice where code is ported (BSD) | no | no | golden vectors from PHD2's code (layer A of the research), synthetic star fields, mutation tests |
| **G2** | The simulator: periodic error (a sine, its period and amplitude as settings) and seeing on the star field in `SimSky`; a **simulated guide camera**, a second simulated camera with its own scale, angle and field on the same sky, found in the list as "Simulated guide camera", with its own serial number | no (core and camera crates) | no | the sky model's own tests; the guide camera sees the same drift as the main one, scaled and turned |
| **G3** | **The second camera in the engine**: `guide_cam`, `SourceId::Guide`, the guide loop beside a long main exposure, `guide_camera_lost` and finding it again, `status.guide_camera`, the routes, `/guide.jpg`. No guiding yet (a loop only) | **yes** | no | the goldens unchanged with no guide camera; a 300 s simulated exposure with a 2 s guide loop beside it (every guide frame arrives, the main frame on time); a guide frame never reaches the tracker or recorder; a dropped guide camera leaves the capture running. ADR: "a guide camera is a second camera of the engine; guiding has two sources" |
| **G4** | Devices: the Guide camera row and its settings; `ds.guiding` shows the guide picture with the loop and the star count (no Calibrate yet); the source choice drawn into the GM frames first, then built | no (web) | no | browser specs on the simulators (phone and desktop); i18n check; tour and glossary entries for *guide camera* and *off-axis guider* |
| **G5** | **The star guider in the engine**, guide camera source: `StarGuider` as the second `GuideAlgorithm`, calibration (PHD2 core plus our refusals), `calstore` with `source`, Dec compensation, start, stop, Calibrate, the guide log file, the events | **yes** | no | closed-loop tests on the simulators: calibration lands within tolerance on both sides of the pier, guiding holds the RMS under a set bound against the simulated periodic error, the stars-lost and found-again rules, a restore per side |
| **G6** | Main camera source: measurement from finished frames, corrections between frames, calibration with short frames before the first light, short-frame guiding, the `unguided` tag per frame | **yes** | no | the simulators' drift is held over 20 simulated 60 s frames; a cloud frame is tagged and is followed by no correction; nothing is sent during a light frame (the mount simulator's log) |
| **G7** | Dither through the guider and settle (both sources), the runner asking the guider instead of nudging; `guide_suspect` | **yes** (and `night.rs`) | no | the seeded walk is the same as ADR 0077's; settle success and time-out; a dither never during a settle; ADR 0077 addendum |
| **G8** | Flip, restart and recovery: turn over per source, guiding after a flip, `start_guiding` in persistent-run's prologue, error-handling's classes as events and tags | **yes** | no | the persistent-run harness (power cut during guiding, during a settle); a flip on the simulators with both sources |
| **G9** | `ds.guide_log`; Glance card 3 on the phone; `docs/guide/` pages | no (web, docs) | no | browser specs |
| **G10** | **Real nights**: a guide camera on a guide scope, then on an off-axis guider if the owner has one; two cameras of one maker; two makers; a guide camera on the main camera's hub and on the other USB controller; a night on the main camera source with 60 to 300 s frames | — | **yes** | hardware-checklist items, a session debrief, numbers against PHD2 on the same sky if the owner can run it |

G1 and G2 can start at once and side by side. G3 is the first engine slice and the gate for the rest. G4 can be built on G3's routes. The first release can stop after any slice and ship guiding as *Coming soon* (decision 13).

## 9. Questions for the owner

Each has a default that this design follows if it is not answered.

1. **Which guide camera and optics do you have** (guide scope or off-axis guider, which camera)? *Default:* both are designed. The first hardware night (G10) uses whatever is at hand.
2. **Main camera source: may the guider correct the measured drift during a light frame** (a steady correction at the predicted rate), or only between frames? *Default: only between frames.* Simpler, nothing moves during a light frame, and it catches the drift without periodic error.
3. **Which source is the default** when both are available? *Default: the guide camera.* The run never switches source by itself when one fails: it goes on unguided and tagged.
4. **Calibration method:** PHD2's step calibration with our refusals as a layer (*default*), or the solar calibrator moved to stars?
5. **Write the guide log in PHD2's format** so PHD2 Log Viewer can read it? *Default: yes*, beside our own events.
6. **A dark library or bad-pixel map for the guide camera** in the first version? *Default: no.* A 3x3 median only; *Take guide darks* later.
7. **May a person tap a star to make it the guide star?** That would go against decision 3 (no per-star controls). *Default: no.*
8. **ST-4 through the guide camera's port** (the camera relays the pulses)? *Default: not supported.* Pulses go to the mount over its own link, as for the Sun. `ASIPulseGuide` is not bound today.
9. **Plate solving through the guide scope with a measured offset** (issue #601)? *Default: later*, not part of these slices. The guide camera slot makes it possible.
10. **Does the solar screen get the guide camera too** (for example guiding on a guide scope while the main camera records the Sun)? *Default: no.* The solar screen keeps guiding on its own frames, unchanged.
11. **Guide frames on the drive:** *Default:* not saved, except a few frames around each loss of the stars, kept with the logs as the lost-tracking frames are today, and small.
12. **The short-frame threshold** of the main camera source (per-frame guiding at or below it, between-frame guiding above it). *Default: 10 s*, tuned on the simulators in G6.
