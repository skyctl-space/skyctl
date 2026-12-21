# From ASIAIR to SkyCtl deep sky: a walk-through of a night (2026-12-19)

A project note, not user documentation. The owner asked for "a walk-through of the typical workflows you do in ASIAIR of doing goto, view, frame, add to plan, etc". For each step of a typical ASIAIR night it says (a) what the person does in ASIAIR, (b) where SkyCtl's deep-sky UI puts it, (c) its state, and (d) gaps and open questions. Nothing here is a decision: the decisions to take are listed at the end.

**How this was checked.** Read on `origin/main` at `91fa682a`, from the code: `web/src/deepsky/` (panels, Target form, Run state, Live view, Centre, Focus, Mount, Devices, Review, Logs), `web/src/shell/`, `web/src/sky/` (the sky sheet), `web/src/components/PolarAlign.tsx`, `crates/server/src/night.rs`, `nightnodes.rs`, `recentre.rs` and `crates/server/data/api-routes.json`; then compared with `docs/project/deep-sky/` (the agreed design) and the dated deep-sky notes. Nothing was run, in a browser or on hardware. "Built" below means "the code is on main and, per `docs/project/deep-sky/panels.md`, works on the simulators"; **nothing of deep sky is verified on real hardware** (plate solving on real stars is issue #225). The ASIAIR side is described from general knowledge of the ASIAIR app and from `deep-sky-research-2026-12-14.md`; it was not checked against the current ASIAIR firmware, and button names may differ.

**Where the deep-sky UI is.** Off by default: the server offers the mode only with `SKYCTL_DEEPSKY=1` (`crates/server/src/boxinfo.rs`), and then the setup wizard's Mode step (`web/src/setup/steps/Mode.tsx`) or Settings, Box chooses it. The screen is `web/src/deepsky/DeepSkyApp.tsx` on the shell `web/src/shell/Shell.tsx`: a left rail with seven workspaces (Plan, Frame, Sequence, Monitor, Review, Equipment, Logs, `web/src/shell/types.ts`), panels registered in `web/src/deepsky/panels.tsx`, and overlays (the sky sheet, Settings, the file manager, the darks and flats sheet). A phone shows status and rescue actions only (decision of 2026-12-17). A panel whose body is `Soon` (`web/src/deepsky/Soon.tsx`) shows *Coming soon* on screen.

State words used here: **built** (works on the simulators), **partly** (some of it built, or built on the server but not reachable from the deep-sky screen), **coming soon** (a registered placeholder, or drawn in the design and not built), **not planned** (no place in the agreed design that I could find).

## The two screens side by side

| ASIAIR screen or mode | SkyCtl deep sky |
|---|---|
| Equipment list (main camera, guide camera, mount, EAF, EFW, CAA) | Equipment workspace, **Devices** panel (`ds.devices`) |
| Sky Atlas / Goto, search | The **sky sheet** overlay (`web/src/sky/SkySheet.tsx`), opened from the Target form's *Find target* button or the Mount panel's sky row. The Plan workspace's own panels are all *Coming soon* |
| Preview mode | Monitor workspace, **Live view** (`ds.live_view`) |
| Focus mode | Equipment workspace, **Focus** (`ds.focus`), autofocus only |
| Polar align | Equipment workspace, **Polar alignment** (`ds.polar`) |
| Autorun (one target) | Sequence workspace, **Target form** (`ds.target_form`) with **Run state** (`ds.run_state`) |
| Plan mode (several targets with times) | Sequence workspace, **Sequence tree** (`ds.sequence_tree`): *Coming soon* |
| Guide screen (PHD2-like) | Monitor workspace, **Guiding** (`ds.guiding`): *Coming soon* |
| Image management | Review workspace, **Library**, **Viewer**, **Storage** |
| Live stack | Not in the first release (design: "later") |

## 1. Connect and set up the gear

**(a) ASIAIR.** Pick the main camera, guide camera, mount, focuser, filter wheel and rotator in the equipment list; set the main camera's cooling target, gain, offset and bin; name the filters; enter the telescope's focal length.

**(b) SkyCtl.** Equipment workspace:
- **Devices** (`web/src/deepsky/devices/Device.tsx`, `devices/index.tsx`): one list for camera, mount, focuser, filter wheel, rotator and flat cover, each with Connect (a found list with Rescan) and Disconnect. The camera and mount cannot be let go while a recording or guiding runs. The mount's connect form is the solar screen's `MountConnect`.
- **Optics** (`devices/index.tsx`, `Optics`): saved optical setups (pick, apply, manage), focal length, pixel size and image scale.
- **Cover and flat panel** (`ds.cover`): connect, open or close the cap (asks first), light and brightness.
- Gain is set in the Target form (Sequence workspace), not here.

**(c) State.** Devices: **built**. Optics: **built**. Cover: **built**. Connect-all (`ds.connect`), Camera extras (`ds.camera_extras`, dew heater, readout mode, USB limit), Ready checks (`ds.ready`): **coming soon**. Cooler target, fan and anti-dew: **partly** (the route `PUT /api/camera/cooler` and the solar screen's `CoolerPanel.tsx` exist; no deep-sky panel uses them, I found no cooler control under `web/src/deepsky/` other than "cooler off at the end"). Filter names (`PUT /api/filter-wheel/settings`, solar `FilterWheelPanel.tsx`): **partly**, same reason. Offset and bin: **partly** (camera controls exist on the server; the deep-sky screen shows gain only).

**(d) Gaps and questions.**
- There is no **guide camera** concept: Devices has one camera. ASIAIR's guide camera has no place yet (see step 8).
- To cool the camera or name filters today a person would have to switch the box to the solar mode (Settings, Box); not checked whether that is safe or intended mid-night.
- No "connect everything I used last time". ASIAIR remembers the equipment profile.

## 2. Polar alignment

**(a) ASIAIR.** *PA*: the app solves, turns the RA axis about 60 degrees by itself, solves again, then shows the error and refreshes it live while the person turns the altitude and azimuth knobs.

**(b) SkyCtl.** Equipment workspace, **Polar alignment** (`web/src/deepsky/polar.tsx`), which renders the solar screen's `components/PolarAlign.tsx` bare: the server proposes four positions of the RA axis (`GET /api/polar/plan`); at each one the person presses *Go there* (asks first, `POST /api/mount/goto`) and the app solves; from three solves `POST /api/polar/measure` gives the error as "raise/lower the axis by N arcminutes, move east/west by N"; then each new solve after turning the knobs (`POST /api/polar/adjust`) shows what is left. Greyed with its reason without a mount, camera or solver.

**(c) State.** **Partly.** The solve-based method above is built (simulators; plate solving on real stars unverified). The approved task sheet (`PA-*` frames, bullseye, *Repeat*, saved per optical setup, `docs/project/deep-sky/polar-alignment.md`) is **not built**; panels.md lists the panel as "on simulators", meaning the older card.

**(d) Gaps and questions.**
- Each position is a Go to the person confirms; ASIAIR turns the axis itself in one flow. The approved design has a timed RA move: not built.
- The adjust step is one solve per press, not a continuous refresh.
- The polar alignment open questions in `polar-alignment.md` are still open.

## 3. Go to a target

**(a) ASIAIR.** Open the Sky Atlas (or search by name), tap an object, read its altitude and visibility, press *Goto*.

**(b) SkyCtl.** The **sky sheet** overlay (`web/src/sky/SkySheet.tsx`): a sky map, search over the catalogue (`GET /api/sky/objects`), an **object card** with tonight's visibility and a Framing block, *Add to list*, and the **Go to** foot (`web/src/sky/GotoFoot.tsx`), which asks for a confirmation the server decides on (ADR 0070: Sun guard, below-the-horizon warning, one-use ticket). While the mount moves a strip shows *Stop* and, on arrival, *Show camera* (goes to Monitor). A **Tonight** list (`sky/SkyTonight.tsx`, `GET /api/sky/tonight`) suggests objects. The sheet is reached from the Target form's *Find target* button (`deepsky/capture/TargetForm.tsx`) and from the sky row (`sky/SkyEntry.tsx`) inside the **Mount** panel (Frame workspace, `deepsky/mount/index.tsx`). The Mount panel also has the hold-to-move pad, Stop motion, tracking, Send home, Park, Unpark and Set park position.

**(c) State.** Sky sheet, search, card, Go to with confirmation, Tonight: **built**. Mount panel: **built** (Park not run on a real mount). Plan workspace panels (`ds.target_planner`, `ds.target_card`, `ds.tonight`, `ds.framing`): **coming soon**; the Plan toolbar (Tonight, Month, Projects, Search) is drawn with no behaviour.

**(d) Gaps and questions.**
- The Plan workspace, which a newcomer opens first, is all placeholders; the working Go to is two clicks away inside other workspaces. There is no rail item or top-bar button for the sky (a solar-screen decision, "Q3 of the sky plan", carried over).
- The object you looked at **last** in the sky becomes the Target form's target, its *Centre on* object and the flip's object (`lastObjectOf()` in `deepsky/capture/store.ts`, read from the page's own recent list). There is no explicit "use this target". Looking at another object after setting up a run silently changes what *Centre on* and the flip use for the next run.

## 4. Plate solve and centre

**(a) ASIAIR.** After the Goto, *Auto center* (or *Solve* in Preview, then *Sync* and *Goto* again) until the object is in the middle; a single *Solve* shows where the picture points.

**(b) SkyCtl.** Sequence workspace, Target form, **Centre on <object>** (`deepsky/capture/Centre.tsx`): asks first, then the server runs Go to, solve, sync and Go to again until the picture is within the tolerance (`POST /api/night/recentre`, `crates/server/src/recentre.rs`), with the round and stage shown and a Stop. Needs Still mode, a mount, a camera, a ready solver and a catalogue object (not the Sun, Moon or a planet).

**(c) State.** Centre on: **built** (simulators; the simulated solver, not real stars). A single *Solve* and *Sync to the solution* button: **partly** (the routes `POST /api/solve` and `POST /api/solve/sync` exist; in the deep-sky screen only polar alignment and Centre on call them; the Mount panel's Sync is the solar list of Sun, Moon and planets). **Last solve** panel (`ds.last_solve`, Frame workspace): **coming soon**.

**(d) Gaps and questions.**
- No way to solve the current picture and see RA, Dec, angle and scale without starting Centre on or polar alignment.
- Centre on is not part of the run: a plan does not centre at its start (it re-centres only after a flip, `flip_recentre`). ASIAIR's Autorun centres at the start.
- Plate solving on real stars, and at long focal length, is unverified (#225).

## 5. Preview and focus

**(a) ASIAIR.** Preview with a short exposure, adjust the stretch, check the histogram; Focus mode with a zoomed star, HFR readout, manual EAF steps or a Bahtinov mask; *Autofocus* to run a V-curve.

**(b) SkyCtl.**
- Monitor workspace, **Live view** (`deepsky/capture/LiveView.tsx`): video or Still mode, exposure presets up to 600 s, *Test exposure* (Still only), screen stretch (off, auto, faint; the files stay raw), the histogram of the raw frame, an exposure progress bar. On a phone, the picture only.
- Equipment workspace (Monitor on desktop), **Focus** (`deepsky/focus/index.tsx`): the focuser's position and **Autofocus on stars** (asks first, `POST /api/night/autofocus`): a sweep, the half-flux radius at each position in a table and a curve, the focuser put on the minimum; Stop.

**(c) State.** Live view: **built**. Autofocus: **built** (synthetic star fields and simulators; the simulators have no stars). Manual focuser moves: **partly** (`POST /api/focuser/move` and the solar `FocuserPanel.tsx`, `FocusCard.tsx` exist; the deep-sky Focus panel has no step buttons). HFR of the live picture: **partly** (`GET /api/focus/star-size` and the solar `StarSize.tsx` exist; not in the deep-sky screen). Zoom on a star, star chips on the picture: **coming soon** (panels.md lists "star statistics, chips" as missing for Live view). Bahtinov mask aid: **not planned** as far as I found.

**(d) Gaps and questions.**
- A person cannot focus by hand in the deep-sky screen: no focuser buttons and no HFR number. Only the full autofocus sweep.
- No zoom into part of the picture.

## 6. Frame and rotate the field

**(a) ASIAIR.** In the Sky Atlas, the camera's rectangle is drawn on the target; the person turns it to the wanted angle (or builds a mosaic), and with a CAA rotator the app turns the camera to match, or tells the person how far to turn it by hand.

**(b) SkyCtl.**
- In the sky sheet: the object card's **Framing** block (`web/src/sky/Framing.tsx`, `GET /api/sky/framing`): the field of view of the active optics, the object's size in it, the sampling, and a schematic of the frame with north and east arrows at the current camera angle (from the rotator or the last solve; ADR 0071). The map's **Frame** button (`SkySheet.tsx`, `mapApi.frame()`) puts the camera's field on the selected object.
- Frame workspace, **Rotator** (`deepsky/mount/index.tsx`, `rotator`): connect, a dial, steps, turn to a sky angle (asks first), Halt, direction, set sky angle.

**(c) State.** Framing block and Frame button: **built**. Rotator panel: **built**. Choosing an angle on the map, mosaics, survey images (`ds.framing`, `ds.framing_numbers`): **coming soon**. Solve and rotate (turn until the solved angle matches): **coming soon** ("later" in the parity table).

**(d) Gaps and questions.**
- The framing shows the angle the camera has; it does not yet let the person choose an angle and carry it into the run. The run has no angle field.
- With no rotator, no "turn the camera N degrees clockwise" advice was found.

## 7. Add to a plan (exposure, filters, count, dither)

**(a) ASIAIR.** Autorun: one target, a list of exposure rows (light frames, exposure, bin, count, filter), dither every N, autofocus options, then *Go*. Plan mode: several targets, each with a start and end time and its own rows; the plan runs through the night.

**(b) SkyCtl.**
- Sky sheet, **Add to list** (`web/src/sky/AddToList.tsx`): puts the object on an observation list (make a list, Undo). Lists (`sky/SkyLists.tsx`, `/api/sky/lists*`) can be reordered, given a *next* marker, exported and imported. A list holds references only: no exposures and no times, and a row never moves the mount.
- Sequence workspace, **Target form** (`deepsky/capture/TargetForm.tsx`, `capture/store.ts`): the target's name (from the last object looked at, editable), *Find target*, *Centre on*, mode, exposure (presets and typed), gain, frames, filter; **Add a filter** adds further steps (filter, frames, seconds), with **Rounds** to repeat them; when the night ends (at dawn, when the target is below an altitude, at a clock time), switch the cooler off, then Send home or Park; meridian flip (minutes past the meridian); dither (every N frames, arcseconds, settle); files FITS per frame or SER; a total frame count and time. *Start* sends `POST /api/capture/sequence` for one filter and no options, otherwise `POST /api/night/plan`.
- Sequence tree, Inspector, Dry run (`ds.sequence_tree`, `ds.inspector`, `ds.dry_run`): placeholders that show the tree's three areas (start, targets, end).

**(c) State.** Lists: **built**. Target form (one target, several filters, rounds, end conditions, flip, dither): **built**. Several targets in one run, start times, the tree, dry run, templates: **coming soon**. Per-step gain: **partly** (the plan's `PlanStep.gain` exists in `night.rs`; the form does not send it). Offset and bin per step: **coming soon** (in the sequencer design).

**(d) Gaps and questions.**
- The lists and the Target form are not connected: a list cannot be run, and a target cannot be picked from a list into the form except by opening its card (which makes it the "last looked at").
- No start time for a target (ASIAIR's Plan mode has one); the plan has end conditions only.
- Dither is refused unless the box's profile is `other`; the form offers a button to switch profile. Worth checking that a deep-sky box is set to `other` on first run.

## 8. Autofocus triggers and guiding

**(a) ASIAIR.** In Autorun: autofocus at start, every N frames, on a temperature change or after a filter change. Guiding: calibrate on the guide camera, start guiding, watch the RMS graph; dither goes through the guider and waits for it to settle.

**(b) SkyCtl.**
- Autofocus triggers: the plan accepts `autofocus: { every_frames }` (`crates/server/src/nightnodes.rs`, `AutofocusTrigger`), run between frames through the step's filter. The Target form does not offer it.
- Guiding: Monitor workspace, **Guiding** (`ds.guiding`): *Coming soon*, showing where the guide picture, the RMS with the star count and the graph will go. The design is a native multistar guider (no PHD2 bridge), showing marked stars and a count only (decision of 2026-12-17).
- Dither without a guider: the plan nudges the mount with its pad speeds to a seeded place within N arcseconds of the start, then waits the settle time (`night.rs`, `dither_once`); skipped (and logged) when guiding is on, a Go to runs or tracking is off.

**(c) State.** Autofocus every N frames: **partly** (server built, no UI). On temperature or filter change: **coming soon**. Guiding: **coming soon**; the first deep-sky release may ship unguided (decision of 2026-12-17). Unguided dither: **built**.

**(d) Gaps and questions.**
- No guiding is the largest difference from ASIAIR; unguided subs are limited by polar alignment and periodic error.
- The multistar guider design does not say where the guide picture comes from (a second camera, an off-axis guider). There is no guide camera in Devices.
- Once guiding exists, the dither has to go through the guider; the current nudge is skipped while guiding is on.

## 9. Start the run and monitor it

**(a) ASIAIR.** Press *Go* in Autorun or Plan; watch progress, the last frame, the guide graph, temperature; get notified on a phone.

**(b) SkyCtl.** Monitor workspace: **Live view** (main) and **Run state** (`deepsky/capture/RunState.tsx`, right): the run in one sentence (frames done of total, the step and filter, the end time), the plan's end message, the flip timeline, the dither line; *Start* when idle; rescue buttons *Stop motion* (never asks), *Pause run* / *Resume run* (asks when it would cut a long exposure), *Abort* (asks); *Park*, *Skip*, *Refocus* are drawn greyed as not built. Start also lives in the Target form. On a phone the Glance screen shows Run state (Stop motion and Pause) and the Run screen adds the rest. **Journal** (Logs, `deepsky/logs/index.tsx`) lists the box's events. The status bar is the solar screen's.

**(c) State.** Run state, start, pause, resume, abort, progress, phone Glance: **built**. Park, Skip, Refocus in Run state: **coming soon** (Park exists in the Mount panel). **Image history** (`ds.image_history`: last frames with HFR, star count): **coming soon**. **Safety and weather** (`ds.safety`), Notifications (Settings), Alerts: **coming soon**. The top bar's bell says *Coming soon*.

**(d) Gaps and questions.**
- No list of the frames taken with their quality; the person sees the live picture only.
- No notification away from the screen (ASIAIR's app is on the phone in the pocket).
- No temperature, HFR or guiding numbers in the run sentence.

## 10. Meridian flip

**(a) ASIAIR.** Enable auto meridian flip with minutes past the meridian; the app pauses, flips, re-solves, re-centres, restarts guiding and carries on.

**(b) SkyCtl.** Target form, **Meridian flip** switch and minutes past the meridian (0 to 15). During the plan: when the mount is past that point it stops between frames, goes to the target again (the mount turns over), waits the settle time, re-centres with a solve (a failed solve keeps the Go to's aim and never ends the night) and carries on (`night.rs`, `flip_due`, `flip_after_min`, `flip_recentre`, `flip_settle_s`). Run state shows the flip's stages as a timeline, and *not armed* if the mount was already past the point at the start. Greyed with its reason without a mount, without a position, or without a target looked at in the sky.

**(c) State.** Flip in the plan: **built** (simulators). **Meridian flip** panel (`ds.flip`): **coming soon** (the timeline shows in Run state meanwhile).

**(d) Gaps and questions.**
- The flip needs the object id of the last object looked at; a typed name alone is not enough.
- The order of the flip's steps is an open item in `deep-sky/README.md` ("Open", item 2).
- With no guiding, there is nothing to restart; with guiding, recalibration or flipping the calibration (ADR 0037) has to be added.
- The AM3 stops tracking about 19 minutes past the meridian: the 15-minute maximum leaves little margin with long subs. Not measured.

## 11. End of the night, darks and flats

**(a) ASIAIR.** The plan ends at a time; optionally park; the person shoots flats with the panel the next morning, and darks from the dark library.

**(b) SkyCtl.** Target form: end at dawn, when the target sinks below an altitude, or at a clock time; cooler off; then Send home or Park. Darks, flats and flat darks: the solar screen's **darks and flats sheet** (`components/DarksFlats.tsx`), which the deep-sky screen opens only from a status-bar message that points at calibration (`DeepSkyApp.tsx`, `onAction`). Cover and flat panel: Equipment, **Cover**.

**(c) State.** End conditions, cooler off, home or park: **built**. Darks and flats capture: **partly** (built, but no panel opens it in the deep-sky screen; **Calibration library**, `ds.calibration`, is *Coming soon*). Start and end nodes for the cover and light (`start_nodes`, `end_nodes` in `nightnodes.rs`): **partly** (server only). Flat wizard: **coming soon**.

**(d) Gaps and questions.**
- No way in to darks and flats from the deep-sky screen unless a message asks for them.
- The plan's server-side cover and panel steps have no form.

## 12. Review the night

**(a) ASIAIR.** Image management: browse the night's frames, look at one stretched, delete the bad ones, download or copy to a stick.

**(b) SkyCtl.** Review workspace: **Library** (`deepsky/review/index.tsx`): folders, search, the picked file, the file manager for delete, tags, download and re-stack; **Viewer**: the picture of a stack or a saved image, and for a recording its frame size, frame count, duration and brightness, Download; **Storage**: drive, free space, choose, eject, reserve. Logs workspace: **Journal**, **Mount commands**, **Audit log** (Admin), **Diagnostics**.

**(c) State.** Library, Viewer (stack and image), Storage, Journal, Mount commands, Audit, Diagnostics: **built**. A picture of a FITS or SER frame, stretch and star statistics of a stored frame: **coming soon** (the Viewer says so). **Session report**: **coming soon** ("later"). Guide log: **coming soon**. Uploads: **coming soon** ("later"). Live stack: **not in the first release** ("later" in the design).

**(d) Gaps and questions.**
- A night of FITS lights cannot be looked at frame by frame in the box; the person downloads them first.

## Summary

| Step | Item | State |
|---|---|---|
| 1 | Connect devices (camera, mount, focuser, wheel, rotator, cover) | built |
| 1 | Optical setups, focal length, scale | built |
| 1 | Cooler target, filter names, offset, bin in the deep-sky screen | partly |
| 1 | Connect-all, camera extras, ready checks | coming soon |
| 2 | Polar alignment by solves (four positions, knob advice) | partly |
| 3 | Sky search, object card, Go to with confirmation, Tonight | built |
| 3 | Mount panel (pad, tracking, home, park) | built |
| 3 | Plan workspace (planner, target card, timeline) | coming soon |
| 4 | Centre on an object (Go to, solve, sync, repeat) | built |
| 4 | Solve and sync by hand; Last solve | partly |
| 5 | Live view, stretch, histogram, test exposure | built |
| 5 | Autofocus on stars | built |
| 5 | Manual focuser steps and HFR readout in the deep-sky screen | partly |
| 5 | Zoom and star chips on the picture | coming soon |
| 5 | Bahtinov aid | not planned |
| 6 | Framing block and Frame on the map | built |
| 6 | Rotator panel | built |
| 6 | Choose an angle, mosaic, solve and rotate | coming soon |
| 7 | Observation lists | built |
| 7 | Target form: one target, filters, rounds, ends, flip, dither | built |
| 7 | Several targets, start times, tree, dry run | coming soon |
| 8 | Autofocus every N frames | partly |
| 8 | Guiding | coming soon |
| 8 | Dither without a guider | built |
| 9 | Run state with rescue actions, phone Glance | built |
| 9 | Image history, safety, notifications | coming soon |
| 10 | Meridian flip in the plan | built |
| 10 | Meridian flip panel | coming soon |
| 11 | End at dawn, altitude or time; cooler off; home or park | built |
| 11 | Darks and flats from the deep-sky screen; cover steps in the plan | partly |
| 12 | Library, Viewer, Storage, Logs | built |
| 12 | Stored FITS frame view, session report, live stack | coming soon |

Counts over these 32 rows: **built 16, partly 6, coming soon 9, not planned 1.** All of it is on the simulators only.

### The five biggest gaps against an ASIAIR night

1. **No guiding** and no guide camera in Devices; the first release may ship unguided.
2. **No multi-target plan**: the Plan workspace is all placeholders, lists are not runnable, the run is one target, and the target is implicitly "the last object looked at in the sky".
3. **Equipment controls built for the solar screen are not in the deep-sky screen**: cooler target, filter names, manual focuser steps, the HFR readout, darks and flats.
4. **Plate solving by hand is missing** (no Solve, Sync or Last solve panel), Centre on is not part of the run's start, and solving on real stars is unverified (#225).
5. **Nothing is verified on hardware**, and several server features have no form yet (autofocus every N frames, per-step gain, cover and light steps).

## Decisions (owner, 2026-12-20)

The owner went through the ten questions on 2026-12-20. Each answer says what it unblocks.

1. **Equipment and Focus panels: now, reusing the solar controls.** The cooler, filter-wheel names, focuser steps and star-size readout go into the deep-sky Equipment and Focus panels with the same server routes, so a night needs no switch to the solar screen. The solar rules stay (no cooler command unattended).
2. **The target is explicit.** The object card gets a *Use as target* (or *Add to run*) action. Looking at another object never changes the run's target.
3. **An ASIAIR-like Plan from the start.** Observation lists grow into a Plan with exposures, filters and times per target. This needs the plan store, the target list and the path on the map (the pieces P1 and P2 left out).
4. **A run centres on its target at its start, and a single *Solve* and *Sync* are offered** before the Last solve panel exists.
5. **The Target form offers per-step gain and autofocus every N frames, with autofocus off by default.** Autofocus every N frames has not been run on a real focuser: the form says so.
6. **Target start times are in the first release**, not only end conditions. They need the wait rules of `unattended-nights.md` (an idle mount before the start; what a restart does at a start time).
7. **The multistar guider takes its picture from both a second guide camera and the main camera, from the start.** Devices gets a guide camera slot, and the main camera is a guiding source too.
8. **Polar alignment: the approved `PA-*` sheet is built after the first sequencer slices.** The four-Go-to card stays until then.
9. **A star zoom is added now** to Focus assist. Bahtinov analysis is not wanted yet.
10. **The Calibration library panel comes first**, before the sequencer's `flats` and `darks` steps, so the deep-sky screen has its own way into darks and flats.
