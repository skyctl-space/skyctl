# Guiding sources: a guide camera and the main camera

Status: **accepted** (2026-12-20: the owner answered the questions below that night; each answer is marked in section 9). Nothing in this file is built. It answers the owner's walkthrough decision 7 of 2026-12-20 ([asiair-to-skyctl-walkthrough-2026-12-19.md](../asiair-to-skyctl-walkthrough-2026-12-19.md#decisions-owner-2026-12-20)): *the multistar guider takes its picture from both a second guide camera and the main camera, from the start. Devices gets a guide camera slot, and the main camera is a guiding source too.* By [ADR 0073](../../adr/0073-the-deep-sky-ui-is-designed-in-docs-before-it-is-built.md) the panels are designed here before they are built; the rows of [panels.md](panels.md) that change are changed in the same pull request as this file.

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
* **Main camera:** the imaging camera is also the guide camera. **A camera exposes one frame at a time (`Camera::capture`), so there is no guide picture while a 300 s light frame is exposing.** Guiding on the main camera means one measurement per finished frame, from the frame's own stars. **The owner decided on 2026-12-20 that the guider may also correct the measured drift during a light frame** (section 4.1), so the corrections are made between frames and, at the measured drift rate, during them. That catches drift (polar alignment, flexure, refraction) but not periodic error shorter than a frame, because there is still only one measurement per frame. With short frames (seconds, as with the solar guider), it is per-frame guiding as with a guide camera.

Reading a small window of the sensor while a long exposure runs is not possible through our `Camera` trait. Whether any camera we support could do it is unverified, and it is **not planned**. "Cropped star frames" for the main camera means boxes cut out of each finished frame around the guide stars, in software. That is cheap to analyse and cheap to send to the screen.

**One source guides at a time.** It is chosen when guiding starts (the Guiding panel, or the run's `start_guiding` step). If no source is named: the guide camera when one is connected, otherwise the main camera.

## 3. The guide camera as a Devices slot

### 3.1 What the person sees

`ds.devices` gets a **Guide camera** row under **Camera**. It has Connect (the found list with Rescan), Disconnect and the camera's name, the same row as the main camera's (`web/src/deepsky/devices/Device.tsx`). It has these rules:

* **The same camera cannot be both.** A camera that is open as the main camera is shown in the guide camera's found list greyed, with the reason "in use as the main camera", and the other way round. Two cameras of the same model are told apart by their serial number, as the rotator is (`find_rotator`). The serial number is kept in the box's settings and is never written in the repository or a log line that leaves the box.
* **Each role remembers its camera by serial number.** After a re-plug or a restart, each camera opens in the role it had. If two cameras give no serial number, the order in which they were found decides, and the row says "could not tell the cameras apart: check which is which".
* **Disconnect while guiding** is refused with its reason, as for the main camera during a recording today (`busy` in `Device.tsx`).
* **Settings under the row** (shown when it is connected): exposure (0.1 to 10 s, presets 0.5, 1, 2, 4 s, default 2 s), gain (the driver's range, default the driver's unity gain if it reports one, otherwise its middle), binning (what the driver offers, 1 by default), and the **guide optics**. **The guide optics are a setting of each guide camera, never a question to the person** (owner, 2026-12-20): **Focal length of the guide scope** (mm) and **Pixel size** (micrometres; filled in from the driver when it reports one, editable, and kept per camera by serial number like the role). They give the guide camera's scale in arcseconds per pixel and its field of view. The scale is used for the dither amount, the error readout in arcseconds, the guide picture's field, and the **expected move for a pulse** (a pulse of so many milliseconds should move a star about so many pixels at the guide rate: the calibration's first guess and a sanity check on its result). **Calibration still measures the real rates and angle**; the optics only give the first guess and the units. An off-axis guider shares the main telescope's focal length: one switch, **Off-axis guider** (`uses the main telescope`), fills the focal length in from the main telescope's setting and greys the field with that reason. Until the focal length is set, the readouts show pixels and the row says "set the guide optics to read arcseconds". The cooler and readout modes of a guide camera are not offered in this design. A guide camera with a cooler would get the main camera's controls later (`ds.camera_extras`).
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
* **Corrections between frames, and during a light frame (owner's decision, 2026-12-20; this replaces "between frames only").** After the readout and before the next exposure starts, the guider sends the correction for the offset it has just measured, as the dither nudge is today; the next exposure waits until those pulses have ended, plus a short settle (a setting, 2 s by default). **During the exposure** the guider may also send small steady pulses at the **measured drift rate** (the drift the last frames showed, in pixels per second, turned into mount pulses; the solar guider's `DriftModel` does the same for the Sun). What it may do during a light frame, and what it must not:
  * It may send only pulses sized from the measured drift, in short pieces (never one long move), spread over the exposure. The total moved during one frame is limited by a **smear limit** (a setting, default 0.5 px of the main camera per frame, unverified; to be tuned on the simulators in G6), and a pulse that would break it is cut down, not sent whole.
  * It must not send a correction made from a single measurement as one jump during a frame. The offset measured at the end of a frame is applied between frames; only the rate is applied during one.
  * It must not act when the drift estimate is not trusted: fewer than 3 good frames measured since the calibration or the last lost stars, or a rate that changes by more than a set fraction from frame to frame. Then it goes back to between-frame corrections.
  * It never moves the mount during a light frame when the Sun guard or any safety rule would forbid the move (the Sun guard, the limits and the stop rules apply as for any guide pulse), and Stop motion ends it at once.
  * **The plan can switch it off** (a switch in the Guiding panel and in the Target form's guiding options: *Correct drift during a frame*, on by default for this source). A frame taken with it off has no pulse in it, as the first version of this design had.
  * A frame that had in-frame pulses says so in its metadata (the number and total size of the pulses, in the FITS notes and the log), so that a trailed frame can be understood afterwards.
* **What it can and cannot correct:** a steady drift, at one measurement per frame, with the rate applied during the frame. Polar misalignment, flexure and refraction are corrected this way. Periodic error with a period shorter than about two frames is not corrected, and the frames show it as trailing. The panel says so in one line when this source is chosen: "Guiding on the main camera corrects drift between frames, not the mount's periodic error."
* **Drift prediction:** this is the in-frame correction above (**owner question 2, answered 2026-12-20: allowed**). Its risks are in section 4.4.
* **A frame with too few stars** (cloud, a passing tree) gives no measurement. That frame is tagged `unguided`. The next correction waits for the next good frame. Two frames in a row with no measurement raise `guide_stars_lost` (section 6).
* **Calibration** needs pictures of the stars moving, which long frames cannot give. It runs **before the run's first light frame**, and it is the only place where the guider moves the mount to measure rather than to correct (the in-frame drift pulses need its rates and angle, so they never run before it has finished), with short exposures (2 s, binned 2x2 where the camera can bin, gain as the run's), in Still mode. These frames are not saved. The run's start sequence calls it after centring (walkthrough decision 4) and before the first frame.

### 4.2 Short frames

When the main camera's exposure is short (10 s or less: a threshold to tune on the simulators), the main camera is guided as a guide camera would be: one measurement per frame, a correction after each frame, sent during the next frame. This is what the solar guider does now with its own frames. **The solar screen's guiding is not changed by this design.** The Sun, the Moon and the planets keep the solar guider. The star guider's main-camera source is for the `other` profile, where the stars are.

### 4.3 Dither through the guider

With guiding on, the dither goes through the guider, as PHD2 does it and as ASIAIR is described as doing it (walkthrough step 8). ADR 0077's pad nudge stays for a run without guiding. This **amends ADR 0077 item 5** ("skipped while guiding is on"). The slice that builds it (G7) carries an ADR or an addendum.

* **The amount** is in arcseconds (the Target form's field today), converted to the source's pixels with its scale. The walk stays the seeded one of ADR 0077 (the same seed gives the same places, and the walk never wanders from the start). The guider moves its **lock position** by that offset, and a recentring move takes the mount there: PHD2's fast recentre, in steps, with no algorithm in between.
* **Guide camera source: settle by measurement.** The next light frame starts when the error has stayed within the tolerance (1.5 px of the guide camera by default) for the settle time (10 s), or when the time-out ends (60 s). A time-out never stops the run: the frame starts and the dither is logged as not settled (`dither_failed`, as error-handling.md has it).
* **In-frame correction and dither:** see 4.4: no rate is applied between a dither's move and the first measurement after it.
* **Main camera source: settle by time only.** A settle by measurement would cost a whole light frame. So: the calculated move is made between frames, the settle time is waited, and the next frame's measurement shows whether the dither landed. A frame whose measured offset is far from the new lock position (more than 3 times the tolerance) is tagged `guide_suspect`, a new tag that joins error-handling.md's list.
* A dither is never asked for during a settle (PHD2's refusal, the NINA pain point). The runner asks only between frames, after the previous settle has ended.

### 4.4 Risks of correcting during a light frame

* **Smear:** a pulse during an exposure moves the stars in that frame. The pulses are small, at the measured rate and limited per frame (4.1), but a wrong rate (a bad estimate, a mount that did not do what was asked) smears the frame, and there is nothing to check it against until the frame is read out. The measurement after the frame shows the result, and a frame whose own stars are trailed beyond the limit is tagged `guide_suspect`; repeated suspect frames switch the in-frame correction off for the rest of the run (event and notice), going back to between-frame corrections.
* **Long exposures:** the longer the frame, the more drift builds up inside it and the more the rate matters, but also the more a wrong rate costs. The smear limit is per frame, so a long frame gets smaller steady pulses, not larger ones. How well it works on 300 s frames is unverified (G10).
* **Dither:** a dither moves the lock position between frames (4.3). The in-frame rate is held at zero from the dither's move until the first measurement after it, so the dither's jump is never mixed with a drift correction. A dither is never asked for while in-frame pulses are running.
* **Mount behaviour:** the ZWO AM3's guide commands last 3 s at most and a pulse can fail to end (AGENTS.md); the HAE69C's stops may not take. In-frame pulses go through the same pulse path as every guide pulse, with the same confirmations, and many small pulses are more commands for a slow or Bluetooth mount (about 60 ms each on the AM3) than one per frame. Whether a mount copes is unverified; a mount that reports a stuck pulse (`guide_pulse_stuck`) switches the in-frame correction off for the run.
* **Periodic error is still not corrected:** one measurement per frame cannot see it, and the panel's one line says so.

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
| `ds.guiding` | The backend column names both sources and this file: the source chosen at start (a two-way choice, greyed with its reason where a source is missing), the guide picture (the guide frame or the boxes cut out of the main frame) with the marked stars and their count, RMS in arcseconds and pixels, the graph, Calibrate, Start and Stop, the dither and settle line, the "drift only" line and the *Correct drift during a frame* switch for the main camera. GM-* frames stay authoritative for the layout. The source choice is not drawn in them yet: drawing it is part of G4 |
| `ds.devices` | A **Guide camera** row under Camera: connect, disconnect, the found list (a camera in the other role greyed with its reason), exposure, gain, binning, the guide optics (focal length, pixel size), *Off-axis guider*, *Turns with the rotator*. The *not built* list names it |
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
| **G4** | Devices: the Guide camera row and its settings, including the guide optics (focal length, pixel size, scale shown); `ds.guiding` shows the guide picture with the loop and the star count (no Calibrate yet); the source choice drawn into the GM frames first, then built | no (web) | no | browser specs on the simulators (phone and desktop); i18n check; tour and glossary entries for *guide camera* and *off-axis guider* |
| **G5** | **The star guider in the engine**, guide camera source: `StarGuider` as the second `GuideAlgorithm`, calibration (PHD2 core plus our refusals), `calstore` with `source`, Dec compensation, start, stop, Calibrate, the guide log file, the events | **yes** | no | closed-loop tests on the simulators: calibration lands within tolerance on both sides of the pier, guiding holds the RMS under a set bound against the simulated periodic error, the stars-lost and found-again rules, a restore per side |
| **G6** | Main camera source: measurement from finished frames, corrections between frames, **drift-rate pulses during a light frame with the smear limit, the trust rules and the switch** (owner, 2026-12-20), calibration with short frames before the first light, short-frame guiding, the `unguided` and `guide_suspect` tags per frame | **yes** | no | the simulators' drift is held over 20 simulated 60 s frames; a cloud frame is tagged and is followed by no correction; with the switch off nothing is sent during a light frame (the mount simulator's log); with it on, the pulses in one frame never exceed the smear limit, none is sent before 3 good frames, and a wrong rate is cut off after repeated suspect frames |
| **G7** | Dither through the guider and settle (both sources), the runner asking the guider instead of nudging; no in-frame rate around a dither (4.4) | **yes** (and `night.rs`) | no | the seeded walk is the same as ADR 0077's; settle success and time-out; a dither never during a settle; ADR 0077 addendum |
| **G8** | Flip, restart and recovery: turn over per source, guiding after a flip, `start_guiding` in persistent-run's prologue, error-handling's classes as events and tags | **yes** | no | the persistent-run harness (power cut during guiding, during a settle); a flip on the simulators with both sources |
| **G9** | `ds.guide_log`; Glance card 3 on the phone; `docs/guide/` pages | no (web, docs) | no | browser specs |
| **G10** | **Real nights**: a guide camera on a guide scope, then on an off-axis guider if the owner has one; two cameras of one maker; two makers; a guide camera on the main camera's hub and on the other USB controller; a night on the main camera source with 60 to 300 s frames | — | **yes** | hardware-checklist items, a session debrief, numbers against PHD2 on the same sky if the owner can run it |

G1 and G2 can start at once and side by side. G3 is the first engine slice and the gate for the rest. G4 can be built on G3's routes. The first release can stop after any slice and ship guiding as *Coming soon* (decision 13).

## 9. Questions for the owner

Answered on 2026-12-20 (night). Each line says what was decided.

1. **Guide camera and optics: removed.** The owner said the guide optics must be configurable and he should not be asked which he has. They are a per-guide-camera setting (section 3.1). Both an off-axis guider and a guide scope are designed. The first hardware night (G10) uses whatever is at hand.
2. **Main camera source: may the guider correct the measured drift during a light frame? Answered 2026-12-20: yes, it may** (a change to this design: it was "only between frames"). Rules and risks: sections 4.1 and 4.4. The plan can switch it off.
3. **Default source: the guide camera when one is connected, no automatic fallback.** Accepted default, 2026-12-20. The run never switches source by itself when one fails: it goes on unguided and tagged.
4. **Calibration method: PHD2's step calibration with our refusals as a layer.** Accepted default, 2026-12-20.
5. **Guide log in PHD2's format** so PHD2 Log Viewer can read it, beside our own events. Accepted default, 2026-12-20.
6. **No dark library or bad-pixel map for the guide camera in the first version** (a 3x3 median only; *Take guide darks* later). Accepted default, 2026-12-20.
7. **No tapping a star to make it the guide star** (decision 3: no per-star controls). Accepted default, 2026-12-20.
8. **No ST-4 through the guide camera's port.** Pulses go to the mount over its own link. Accepted default, 2026-12-20.
9. **Plate solving through the guide scope with a measured offset (issue #601): later**, not part of these slices. Accepted default, 2026-12-20.
10. **The solar screen does not get the guide camera.** It keeps guiding on its own frames, unchanged. Accepted default, 2026-12-20.
11. **Guide frames on the drive: not saved**, except a few small frames around each loss of the stars, kept with the logs. Accepted default, 2026-12-20.
12. **Short-frame threshold of the main camera source: 10 s**, tuned on the simulators in G6. Accepted default, 2026-12-20.

## 10. Built and not built (kept up to date by each slice; the lane renumbers the slices after G5 as below)

Numbering of the engine lane (the table in section 8 stays the design): **G5** the star guider in the engine (guide camera source), **G6** the calibration run, **G7** dither and settle, **G8** the guide log and the `guide_*` events, and after them the section 8 slices that remain (the main camera source with the in-frame drift pulses and the smear limit, flip and restart recovery, the guide log panel).

| Slice | State |
|---|---|
| G1, G1b, G2, G3, G4 | merged (pure core, watchdog, simulator, the second camera, the Devices row) |
| **G5** | **built, simulators only** (`crates/server/src/engine/star_guide.rs`). `POST /api/guide/start` and `/api/guide/stop`; `status.guide`. The guider picks its stars itself (`StarTracker::lock_on`), measures every guide frame, and sends pulses through the one pulse path every guider uses (`Mount::guide_for`, the stop after the pulse, the `Pulse` record the stop confirmation reads). A correction needs two clean measured frames in a row; a frame whose exposure began before the last pulse ended (plus 0.3 s) is read, never acted on; an offset beyond a quarter of the frame, a mass jump or a low signal is not acted on. Lost stars move nothing (`unguided`), the loop keeps reading and looks over the whole frame again after 30 s; a guide camera that drops stops the pulses and guiding starts again by itself when it is back. Stop motion, a Go to, the tracking switched off, a lost mount and a shutdown all end it (`stop_guiding_quietly`). Refused with a reason: no guide camera, no mount, a parked or not tracking mount, the solar guider or a calibration running, already running, no calibration; the guide camera cannot be disconnected or rebinned while it runs, and the solar guider and a calibration refuse to start beside it. **Deviation from section 8:** it is not a second `GuideAlgorithm` (that trait is solar-shaped: a position in, a speed command out); it is its own unit that shares only the pulse path. **Not built in G5:** the calibration (G6: until then no calibration exists outside a test), `calstore` with `source`, the guide log file, the dither, the main camera source. |
| G6 to G8 | not built |

