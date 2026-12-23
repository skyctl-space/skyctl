# The sequencer

Our own design, authoritative over NINA (NINA is where the requirements came from). Frames: `SQ-*`, `SP-*`. Nothing here is built.

**The screens for the settings and the plan** are the mockups of [sequencer/](sequencer/index.html), approved by the owner on 2026-12-23.

## On screen: layout A (owner, 2026-12-19)

The Sequence workspace's main area is the **sky map** (`ds.framing`, view `sequence`: the plan's targets in order with their path, the Moon, the meridian, the running target marked). The plan is a **tabbed side panel** on the right: Target form (later the tree, [sky-map.md](sky-map.md) Q10), Inspector, Dry run, Tonight; **Run state** sits under the tabs, never a tab, with Start; *Map only* hides the side panel. The map never moves the mount and never changes the run: a tap on a target selects its row, and no Go to is offered here. Exact docks, widths and the collapse: [sky-map.md](sky-map.md#sequence-layout-a). The `SQ-*` frames still say what each panel holds; where they draw the tree as the main area, this replaces them.

## The document and the run

* **One document**: the *Target form* (targets x filters x counts, dusk to dawn) generates the *tree*; editing either edits the same versioned JSON (`schema_version`, a JSON Schema, a stable id on every node, unknown kinds kept).
* Configuration and run state are separate. Run state is written atomically at every boundary; a frozen copy of the plan and a decision log are kept with it on the box's own disk, never on the capture drive ([persistent-run.md](persistent-run.md#a-what-is-saved)).
* Areas: **Start**, **Targets**, **End** (End is the finally: it also runs after *Skip to End*), plus **global triggers**.
* Containers: `sequential`, `parallel`, `if`, `loop` (`until`, `while`), `target`; later `scheduler`, `template_ref`.
* A **target** holds coordinates and angle, `acquire` (slew, solve, centre, rotate), `constraints`, a `plan` per filter (exposure, gain, offset, bin, wanted), `plan_order`, `triggers`, `until`.
* Instructions: `expose`, `switch_filter`, `cool_camera`, `warm_camera`, `slew`, `slew_center`, `solve_sync`, `rotate`, `park`, `unpark`, `home` ("Send home"), `set_tracking`, `start_guiding`, `stop_guiding`, `dither`, `autofocus`, `move_focuser`, `flats`, `darks`, `wait_until`, `wait_for`, `notify`, `run_script`, `set_switch`, `recover`, `save_checkpoint`, `annotation`. Proposed for parity: `set_camera`, `cover`, `panel_light`, `enclosure`, `enclosure_sync`, `connect`, `set_optics`, `message`, `set_variable`, `power_off`, `reconnect`, `custom`; fields `expose.roi`, `loop.times`, `loop.span_min`, `autofocus.on.exposures`, `disabled`.
* One **constraint vocabulary** for waits, loops and targets: altitude min and max, custom horizon, Moon (separation, illumination, down), Sun altitude, time window, meridian window, safe; later expressions.
* Interrupt per condition: finish the frame, abort it, or abort and retake later. Per step: attempts, retry delay, timeout, cancellation deadline, on error (continue, skip the block, skip to End, abort).
* **Trigger order, fixed**: unsafe, meridian flip, recentre, autofocus, dither. **Flip guard**: nothing starts that would straddle the flip.
* **Validation**: a blocking error refuses Start (there is no "start anyway"); warnings are read and logged. A **dry run** on a model night explains every skip.
* Every decision is an event with a reason in words.

## Run rules (owner's decisions, 2026-12-17)

* After a restart or power cut: carry on by itself **only if nothing has to move**; otherwise wait for *Resume* (no countdown). The interrupted frame is not counted.
  How (what is kept, the recovery prologue, the decision per step, the window, safety, tests): [persistent-run.md](persistent-run.md) and [persistent-run-testing.md](persistent-run-testing.md), [ADR 0080](../../adr/0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md) (proposed; the owner's decisions of 2026-12-20 are in the design, one point is open).
  Owner, 2026-12-20: every wait gets a deadline and a fallback, and at Start a person may choose *Go back to the plan* (pre-authorised recovery inside hard limits, after a 3 minute grace) instead of *Wait for me*, the default; with *Wait for me* this rule stands ([unattended-nights.md](unattended-nights.md)). Pause offers *Pause until a time*.
* All guide stars lost: **keep exposing**, tag frames unguided; no pause, skip or park for this. Unsafe, flip and mount limits still apply. (This replaces "finish the frame, wait, skip" in older text.) That is the default; since 2026-12-21 a person may choose `wait` or `skip_target` after a number of unguided minutes ([error-handling.md](error-handling.md), question 2).
* The end of a night chooses **Park** or **Send home**; a mount with no park of its own uses the position the box keeps ([#718](https://github.com/skyctl-space/skyctl/issues/718)). The commands exist ([ADR 0074](../../adr/0074-park-and-home-are-separate-and-the-box-parks-a-mount-without-a-park.md)); the `park`, `unpark` and `home` instructions use them, and the sequencer itself is not built. A `park` step: stop guiding and end the capture (a park is refused while one runs), send park, wait until `status.mount.park` is `parked`; `unparked` with `status.error` means it failed (on error: notify, and still warm the camera). Then `warm_camera` or cooler off, cover, power off. `unpark` moves nothing and comes before the first slew.
* Editing a running sequence applies **at once, with undo**; no draft or *Apply*. The running step is never changed.
* **Pause** finishes the current frame and keeps guiding.
* The first release may ship unguided; guiding then says *Coming soon*.
* No roof or dome control in the first release.
* A run lives on the box and needs no page (ADR 0057).

Open items (Start's place, flip step order, some releases) are in [README.md](README.md#open-nobody-has-decided-these).

## NINA parity

Every piece has a home. "0.1" is the first deep-sky release; "later" is drawn as *Coming soon*. Releases of pieces that were missing from our design are proposals. "Sequence" means the tree and its pickers (`SP-Palette` unless said).

| NINA piece | Ours | Home | Release |
|---|---|---|---|
| Start, Targets, End areas | `start`, `targets`, `end` | Sequence tree (`SQ-Run`) | 0.1 |
| Sequential, parallel, conditional, loop, DSO containers | `sequential`, `parallel`, `if`, `loop`, `target` | Sequence | 0.1 |
| Smart Exposure | `target.plan[]`, `plan_order`, dither trigger | Target form (`SQ-Form`) | 0.1 |
| Templates (copied) / linked template | library file / `template_ref` | Sequence, Add | 0.1 / later |
| Cool, warm camera | `cool_camera`, `warm_camera` | Sequence; Equipment, Devices | 0.1 |
| Dew heater, readout mode, USB limit, subframe | `set_camera`, `expose.roi` | Sequence; Equipment, Camera extras | later |
| Take exposure(s); light, dark, bias, flat, dark flat | `expose` | Sequence | 0.1 |
| Switch filter with focus offsets; move focuser; run autofocus | `switch_filter`, `move_focuser`, `autofocus` | Sequence; Focus, Optics | 0.1 |
| Move focuser by temperature | `move_focuser` (temperature) | Sequence; Focus | later |
| Start (force calibration), stop guiding, dither | `start_guiding`, `stop_guiding`, `dither` | Sequence; Guiding | 0.1 |
| Slew RA/Dec, park, unpark, find home, tracking rate | `slew`, `park`, `unpark`, `home`, `set_tracking` | Sequence; Mount | 0.1 |
| Set park position | a Mount panel action, not a step | Frame, Mount | 0.1 |
| Slew and center (and rotate), solve and sync | `slew_center`, `acquire.rotate`, `solve_sync` | Sequence; Last solve | 0.1 |
| Slew Alt/Az; solve and rotate; rotate to mechanical angle | `slew`, `rotate` | Sequence; Mount, Rotator | later |
| Open and close cover; panel light and brightness | `cover`, `panel_light` | Sequence; Equipment, Cover | 0.1 |
| Flats trained, auto exposure, auto brightness, trained dark flat | `flats` (mode) | Sequence; Calibration library | 0.1 |
| Twilight sky flats | `flats` (twilight) | same | later |
| Darks and bias library run | `darks` | Sequence; Calibration library | 0.1 |
| Dome and shutter: open, close, park, home, slew, sync, follow | `enclosure`, `enclosure_sync` | Equipment, Roof or dome (`SP-Safety`) | later |
| Wait until safe | `wait_until` safe | Sequence | 0.1 |
| Set switch value | `set_switch` | Equipment, Power box | later |
| Connect and disconnect equipment (and on startup); switch profile | `connect`, `set_optics` | Sequence; Equipment | later |
| Annotation, save sequence, shut down the computer | `annotation`, `save_checkpoint`, `power_off` | Sequence, End | 0.1 |
| Message box; external script | `message` (with timeout), `run_script` | Sequence; status bar | later |
| Load imaging layout | replaced: a layout belongs to a screen; the box must not depend on a page | Settings, Layouts | no step |
| Wait for time, time span, altitude, above horizon, Moon or Sun altitude | `wait_until`, `wait_for` | Sequence | 0.1 |
| Wait until expression; constants and variables; expressions in fields | `wait_until.expr`, `set_variable`, `{"expr"}` | Sequence; inspector | later |
| Device Action, Send Command | replaced: raw driver commands bypass the one owner of the hardware; `run_script` is nearest | none | no step |
| Loop for iterations, until time, for time span, altitude, Moon, Sun altitude, Moon illumination, while safe | `loop.times`, `window`, `loop.span_min`, constraints | Condition picker (`SP-Pickers`) | 0.1 |
| Loop while expression | `expr` | Condition picker | later |
| Interrupt policy per condition | `finish_frame`, `abort_frame`, `abort_frame_retake` | Picker, inspector | 0.1 |
| Meridian flip (programmable); its steps | `meridian_flip` | Global triggers (`SQ-End`); Flip panel | 0.1 |
| Autofocus after exposures, time, filter change, temperature, HFR rise | `autofocus.on` | Trigger picker | 0.1 |
| Dither after exposures, center after drift, restore guiding | `dither.every`, `center_after_drift`, `restore_guiding` | Trigger picker | 0.1 |
| Reconnect equipment (camera on download failure) | `reconnect` | Trigger picker | 0.1 |
| Synchronize dome; custom trigger | `enclosure_sync`, `custom` | Trigger picker | later |
| On unsafe; flip guard and arbitration | `on_unsafe`, `arbitration` | Global triggers | 0.1 |
| Attempts and error behaviours, timeouts, validation, skip step, disable step, progress and reset | per node; `disabled`; `run.state` | Inspector, Run state, tree menu | 0.1 |
| Undo, redo, edit while running; estimated durations and end time | editor; per node | Sequence | later (see open items) |
| Start anyway | replaced: blocking errors refuse | Dry run | none |
| Target library | library file of `target` nodes | Plan, Saved targets | later |
| Target and plan form; dry run; resume after anything | generates the document; fault script; recovery prologue | Sequence; Run state | 0.1 |
| Image history; headless notifications; decision log; schema and agent tools | records; `notify`; `run.events` | Image history; Settings, Notifications; Decision log; API | 0.1 |
| Safety (monitor, weather, star count drop); custom horizon; Moon angle | `on_unsafe.source`, `horizon`, `moon.separation_min_deg` | Safety and weather; Plan | 0.1 |
| Automatic grading; session report; live stack | records; report; a live view mode | Review; Live view | later |
| Multi-night scheduler | `scheduler` | Plan, Projects | later |
| Framing assistant; flat wizard; calibration library with missing-darks check; solve and centre | exports to `target`; `flats`; solver | Frame; Calibration library | 0.1 |
| Three-point polar alignment (and live) | not a node | Equipment, [Polar alignment](polar-alignment.md) (`PA-*`), built after aiming ([plan](plan.md) stage 3b) | not set |
| Sub-exposure helper, exposure calculator | not a node | Inspector | later |
| Focus offset and temperature fit; star tilt and aberration; flexure compensation | fits; analysis; guider option | Focus; Viewer; Guiding | later |
| Session metadata and web history viewer; remote API and touch UI | frame records; the product itself | Review; everywhere | later; 0.1 |
| PHD2 tools | native guider only (no bridge) | Guiding | 0.1 |
| Uploads (Lightbucket, Subframes, DeepSkyLog) | an export | Review, Uploads | later |
| Remote observatory basics; multi-camera synchronised dithering; interop (Alpaca, target imports); sky clarity sensor | switches, barriers, imports, a safety source | Equipment; Topology; Plan; Safety | later |

An agent can call the same API the screen uses; the JSON Schema and route tags are part of the design.

## Decisions of 2026-12-21 (owner, in chat)

* **Save stays greyed.** The plan is saved by itself on the box (autosave), so the toolbar's *Save* is greyed and says "saved on the box, revision N". A **named snapshot** of a plan is built only later, if somebody asks for it.
* **Each step has an "If it fails" policy** (attempts, timeout, what comes next). It is a change of the plan document (a per-step field, schema owned by lane L2 and `plandoc.rs`), described in [error-handling.md](error-handling.md) and shown in the Inspector's *If it fails* ([plan-workspace.md](plan-workspace.md)), which says *Coming soon* until the field exists.
* **Hand runs get a run id.** A run started by hand (*Start N frames*) is given a run id like a plan's run, so its frames appear in Image history.
