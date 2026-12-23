# 0083. A second camera: the guide camera

- Status: Accepted (built; the owner approved slice G3 on 2026-12-21; the design is [guiding-sources.md](../project/deep-sky/guiding-sources.md), accepted 2026-12-20)
- Date: 2026-12-21
- Related: [0004](0004-engine-actor-and-transport.md), [0068](0068-the-engine-is-split-by-moves-first.md), [0005](0005-hardware-abstraction.md), [0030](0030-confirm-our-own-stops-never-interfere.md), [0045](0045-rotators.md) (a device found again by its serial number), [0053](0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)
- Design: [guiding-sources.md](../project/deep-sky/guiding-sources.md) sections 3.1 to 3.4 and slice G3

## Context

Deep-sky guiding takes its pictures from a second camera on a guide scope or an off-axis guider, or from the main camera
([guiding-sources.md](../project/deep-sky/guiding-sources.md)). Until now the engine has one camera, `Engine.cam`, and `Frame.source` has one value,
`SourceId::Main`, with the comment "a second camera adds one. Nothing reads it yet." ADR 0004 says one engine thread owns the hardware; ADR 0068 split
the engine by pure moves and named the second camera as the thing the split makes room for. The move window is closed to feature pull requests on
`crates/server/src/engine*`, except by the owner's named exceptions; the owner approved this slice (G3) as the fifth, on the same terms as the others
(small hooks, new modules, nothing in a pending move, rebase before the last push).

This record fixes how a second camera lives in the engine. It builds no guiding: the star guider is slice G5, its calibration G4/G5, the dither G7.

## Decision

1. **Two roles, one box.** A camera has a role: `main` (today's) or `guide` (new). A guide camera is chosen in its own slot; the main camera's routes,
   status and behaviour do not change. **The same physical camera cannot hold both roles**: the guide route refuses a camera that is open as the main
   camera and the main route refuses the guide camera (same driver and id), with the reason in the answer; the guide list marks a camera in the other
   role as unavailable instead of hiding it.
2. **Roles are remembered by the camera's identity** (the driver and the id the driver reports, which is the serial number or the vendor's stable id),
   in the settings file under its own key, never in the repository or in a log line that leaves the box. After a restart or a re-plug each role opens
   its own camera; the remembered guide camera is looked for as the main camera is (a few minutes, then more slowly), and a connection made on purpose
   is remembered and a disconnection made on purpose is forgotten. The settings of a guide camera (exposure, gain, binning, the guide optics: focal
   length and pixel size) are kept per camera identity, so a camera that changes role or port keeps them.
3. **Thread model.** The guide camera runs on its own camera thread, exactly as the main camera does (ADR 0068 addendum; `ThreadCam` and the
   rendezvous of `camera_thread.rs` are reused, not copied). The engine stays the only thread that drives either (ADR 0004): nothing in a handler
   touches a camera. The guide thread posts its frames into the engine's one inbox; the thread identifier says which port a frame belongs to (the
   guide port's identifiers start far above the main port's, so the two never meet). A guide frame arrives as its own input
   (`Input::GuideFrame`) and is dealt with at once, also while the engine drains its commands, because the guide loop is short and the main camera's
   frame may be minutes away. The guide camera needs the camera thread (the default); with `SKYCTL_CAMERA_THREAD=0` it is refused with that reason.
4. **No cross-contamination.** Every guide frame carries `SourceId::Guide`. It is sent down one path only: its own picture for `/guide.jpg` and its
   own count of stars. It **never** reaches the tracker, the Sun model, the detector, the recorder, the stacker, the live view, the preview thread,
   `last_frame` or the histogram. A test pins this down by feeding a guide frame with a bright disc in it and asserting that `status.sun`, the tracker,
   the recorder's counts and the live view are unchanged. Nothing in the main path reads the guide camera's unit.
5. **Failure isolation.** A guide camera that stops answering raises one notice and one event (`guide_camera_lost`), is closed, and is looked for
   again by itself (`guide_camera_back`). It **never stops a capture, a tracker or a sequence**; the main camera's drop still stops its capture as
   before (issue #95). A stalled guide thread is the guide camera's own stall: it never blocks the engine (calls to it have a deadline and fail at once
   when it is known to be stalled).
6. **Status and routes.** `status.guide_camera` is a new block (connected, name, exposure, gain, binning, the guide optics and the scale they give,
   whether the loop runs, when the last frame came, the star count when known). It is **absent while no guide camera is connected**, so no existing
   golden changes; a client reads "absent" as "no guide camera". The routes are `GET /api/guide-camera/list` (read), `POST /api/guide-camera/connect`
   and `POST /api/guide-camera/disconnect` (session, like the main camera's), `PUT /api/guide-camera/settings` (settings) and `GET /guide.jpg` (read:
   the last guide frame, stretched for the screen, 204 when there is none). Disconnecting is refused while a guider uses the camera (nothing uses it yet;
   the rule is written when the guider lands). All of them are in `api-routes.json` and the OpenAPI file, and their messages are keyed (ADR 0053).
7. **Simulator.** `SimGuideCamera` (`skyctl-tracking`, no I/O, not a `Camera`) is wrapped in a `Camera`/`CameraDriver` in the server crate. It is
   listed only in the guide camera's list, as "Simulated guide camera" with its own id, never in the main camera's list. It **shares the simulated
   mount's pulse path**: before each exposure it reads how far the simulated sky has moved since its last exposure (pulses, tracking drift, hand
   moves, all of which the simulated mount already applies to `SimSky`), turns that movement from the main image's axes into its own with
   `nudge_px`, and renders the frame. It therefore sees the same drift and the same pulses as the main camera, in its own scale and angle, and keeps
   its own seeing and periodic error. Its own linear drift is set to zero (the sky model's drift is the one there is).
8. **Bandwidth and USB.** No warning in advance (the rule of issue #105, ADR-wide): the app reports only trouble it saw. A guide camera that drops is
   counted in `status.usb_trouble` like the main camera, and the event and the notice say which camera. Two cameras of one maker in one process,
   two makers' libraries at once, the load of a second camera on the bus, and `usbfs_memory_mb` for two cameras have **not** been run on real hardware:
   they are items of the hardware checklist (slice G10). The simulator proves only our side.
9. **ADR 0068.** The code goes into new modules (`engine/guide_camera.rs` and a simulated camera module) and a few lines of hook in files the move
   window protects: the field in `Engine`, the `Input` variant and its `classify`/`turn` arms, the command match, the run loop's step. No line a
   pending move pull request moves is edited; each hook is found with `scripts/refactor/where.py`. The slice states this in its description.

## Alternatives considered

- **Make `cam` a list of cameras.** Rejected: every site that reads `cam` (the recorder, the tracker, the calibration library, the status) would have
  to say which one; the risk is in the main camera path that works, and the guide camera needs almost none of it.
- **Poll the guide camera on the engine thread (no camera thread).** Rejected: a blocking `capture` would stall the engine for the loop's exposure,
  and the vendor libraries want one thread per handle.
- **Show the guide camera in the main list.** Rejected: it would change every existing list and golden, and a person could pick it as the main
  camera. Roles have their own lists; the exclusion rule is by identity.
- **Fall back to the main camera when the guide camera is lost.** Rejected by the design (default source decision of 2026-12-20): the run goes on
  unguided and tagged, never switching source by itself.

## Consequences

- Easier: the star guider (G5) and the pages (G4) have a real second camera to build on, on the simulators, with no hardware.
- Harder: the engine has two inputs that can arrive in any order. Tests wait for conditions, never for times, and drive both cameras together: a long
  main exposure with a short guide loop beside it, a guide camera that drops during a recording, role exclusivity, the remembered role after a
  restart.
- **With no guide camera connected the behaviour is unchanged byte for byte**: no new field in the status, no new line in a log, no new event;
  the goldens and scenarios do not change. A change to one is wrong until it says why.
- Unverified until a real second camera: two cameras of one maker in one process, two vendors' libraries in one process, the USB load, and the
  USB transfer memory (see 8).

## Amendment 2026-12-23: stored guide corrections, Dec backlash compensation and the one-way Dec modes

The owner approved Dec backlash compensation and a one-direction Dec mode for the first deep-sky release. Server only: there is no screen yet, and
the Guiding Assistant is not built. Star guider only (`starguide.rs`, `starsettings.rs`); the solar guider is left as it is (another correction
law, over a window).

- **Stored like the calibration**, for one guide camera, optics, binning and mount; `GET`/`PUT /api/guide/settings`; read when the guider starts and
  taken by a running one at its next frame. The defaults are the guider as it was.
- **Compensation is off (`backlash_ms` 0) until set.** The calibration measures the play (the travel the way back of the Dec leg did not make up;
  under half a pixel or twice the scatter of the steps is none) and keeps it, but does not switch it on.
- **Bounded and gated.** At most 3000 ms; no pulse over 2.5 s (the ZWO AM3 ends a move at 3 s), the rest goes with the next, through the same pulse
  path, stop and stuck-pulse confirmation as every other. It is added only when two frames agree, less what uncompensated pulses the new way already
  took up, and adjusted (0 to 1.5 times) only when two frames after it say the same, never across a dither.
- **One way** is by the guide command's sign, anchored on the side of the pier where it was chosen; on a mount whose Dec command changes sense with
  the side it swaps on the other side (measured on the AM3: the Dec direction in the picture does not reverse across a flip). Which way is north on
  the sky is not established on a real mount. Dithers are then along RA only. A drift the mode cannot correct is said once after 5 minutes.
