# Deep sky UI: the agreed design

Read this before touching the deep-sky UI (`web/src/deepsky/`, `web/src/shell/`, or a server route that exists only for it). The rule: **build what is drawn here, do not improvise**, and update [panels.md](panels.md) in the same pull request. Decisions are recorded in [ADR 0073](../../adr/0073-the-deep-sky-ui-is-designed-in-docs-before-it-is-built.md).

**The look** (palette, type, badges, chips, the night strip, target colours, the red theme) is [DESIGN.md](../../../DESIGN.md) and [design/deepsky.md](../design/deepsky.md); read them with the mockup of your screen, and list in the pull request how the built screen differs from it.

## Reading order

| File | What it settles |
|---|---|
| [shell.md](shell.md) | The screen: slots, rail, panels, overlays, safety, night use, data, layouts. [v1] and later |
| [sizes.md](sizes.md) | Densities, size classes, target devices |
| [sequencer.md](sequencer.md) | The sequence model, the run rules, every NINA piece and where it lives |
| [planning/](planning/README.md) | The approved screens (2026-12-23) Targets / Frame / Night; supersede the map component's rail |
| [mosaic/](mosaic/README.md) | The approved screens (2026-12-23) of a mosaic in Frame, Night, Monitor, phone and Review; visit order per target, one camera angle |
| [multiscope/](multiscope/README.md) | Several telescopes (2026-12-23): the fleet of independent boxes (built behind a flag until 2026-12-31, now always there and labelled Beta) and the joined scope (two boxes first, not built) |
| [guiding-assistant/](guiding-assistant/README.md) | The approved screens (2026-12-23) of the Guiding Assistant task sheet and of the guide corrections in the guide camera Inspector |
| [sequencer/](sequencer/README.md) | The approved mockups (2026-12-23) of every sequencer setting and of the Plan, with the settings-to-place map |
| [sequencer-matrix.md](sequencer-matrix.md) | What the sequencer does, compared with NINA, ASIAIR and Ekos, with the test of each row |
| [polar-alignment.md](polar-alignment.md) | Three-point polar alignment: the sheet, the method, the engine operation, API, tests (screens approved, not built) |
| [sky-map.md](sky-map.md) | The sky map: one component and one panel (`ds.framing`) in Plan, Frame and Sequence, a view profile per placement, Sequence layout A, the Sky sheet on the same component on the solar screens; its open questions |
| [map-component.md](map-component.md) | The map component (ADR 0084, designed, not built): search on the map, a rail of Target, Plan and Frame tabs docked at 880 px or a sheet inside the panel, view profiles, slices S1 to S7 |
| [persistent-run.md](persistent-run.md) | A run that survives a power cut: what is kept on the box's disk, the recovery prologue, carry on or wait for Resume per step, the night as the window, safety ([ADR 0080](../../adr/0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md), proposed); its tests and simulators in [persistent-run-testing.md](persistent-run-testing.md); the owner's decisions of 2026-12-20 and the one open point |
| [unattended-nights.md](unattended-nights.md) | Unattended nights (decided 2026-12-20): every wait gets a deadline and a fallback, pre-authorised recovery at Start inside hard limits, holds are not pauses |
| [notifications.md](notifications.md) | How a *needs you* reaches the phone: the push services compared, ntfy by default and Pushover as the alternative, the secret, no internet |
| [plan-workspace.md](plan-workspace.md) | The Plan (proposed, not decided): the plan as the sequence document's form, its store on the box, the routes, the Plan workspace and target card, the explicit *Use as target*, start times and their waits, the build plan, questions for the owner |
| [guiding-sources.md](guiding-sources.md) | Guiding from a guide camera (a Devices slot, a second camera in the engine) and from the main camera (between frames); calibration per source and side, the guide log, unattended rules, build slices G1 to G10, questions (proposed, not built) |
| [panels.md](panels.md) | **The list**: every panel, its place, frame, release, status, missing backend |
| [plan.md](plan.md) | Order of work, what can run in parallel, how status stays current |
| [cohesion/README.md](cohesion/README.md) | The cohesion review of every page (2026-12-21, owner-approved) and its mockups: the run bar, the Night document, unbuilt panels not drawn; slices K1 to K9 |
| [visual/README.md](visual/README.md) | The visual design approved 2026-12-22 (top bar, Monitor, Equipment as a drawing of the rig, the telescope drawing of [ADR 0091](../../adr/0091-a-user-made-telescope-drawing-is-validated-json-per-optical-setup.md), Logs, Review); wins where it differs from cohesion; its [build plan](visual/build-plan.md): slices in the order Monitor, top bar, Logs, Equipment, Review, and the server data each needs |

## What is agreed

Owner's decisions of **2026-12-17**:

1. **Density B** ("tiered"): drawn 36 px, hit 44 px on touch ([sizes.md](sizes.md)).
2. **iPad and laptop** are the targets. The **phone shows status and the rescue actions only**. The solar UI stays phone first.
3. **Multistar guiding** shows only the marked stars and a count: no star list, no per-star numbers or controls, no multistar switch. The guider picks and replaces stars itself; detail goes to the log.
4. **Park and Send home are separate actions.** A mount with no park of its own gets a park position **kept by the box**, moved to by a safe path ([#718](https://github.com/skyctl-space/skyctl/issues/718), [#430](https://github.com/skyctl-space/skyctl/issues/430)).
5. **After a restart or power cut** the run carries on by itself only if nothing has to move; if the mount must move it **waits for Resume** (no countdown).
6. **All guide stars lost**: by default keep exposing, tag the frames *unguided*; no pause, skip or park for that reason (a person may choose `wait` or `skip_target` after a number of unguided minutes, 2026-12-21). Unsafe, flip and limit rules are unchanged.
7. The **focused box reconnects by itself** with backoff, with *Stop retrying*.
8. **Our own sequencer design is authoritative** (NINA is a source of requirements). Every NINA piece has a place; later ones are drawn as *Coming soon*.
9. **`SKYCTL_DEEPSKY` no longer exists** (2026-12-31: Deep sky is on for everyone, labelled Beta, and the first switch is asked once). The mode is built in its final form and **chosen on first run**.
10. A tablet (landscape) shows **five open panels**, as `DN-B-Tiered-Main` draws (this replaces the cap of four).
11. **Editing a running sequence applies at once, with undo**, as NINA does: no draft and no *Apply*. The running step is never changed.
12. **Pause finishes the current frame and keeps guiding.**
13. The first deep-sky release **may ship unguided**; the guiding panels then say *Coming soon*.
14. The **polar alignment screens** (`PA-*`) are approved, including the bullseye as the primary error display, *Repeat* and saving per optical setup ([polar-alignment.md](polar-alignment.md)). Its open questions are not decided.
15. **Polar alignment comes right after aiming** (stage 3 of [plan.md](plan.md)), before focus. This orders the work; it does not say which release it is in.

Owner's decisions of **2026-12-19**:

16. **The sky map is in Plan, Frame and Sequence**: `ds.framing` is the main area of all three; Sequence uses layout A of the 2026-12-19 mockups (the map main, the plan in a tabbed side panel, a map-only collapse); the map may show wherever it makes sense, tuned per view ([sky-map.md](sky-map.md)). The Monitor uses option C of the same mockups (one view that follows the sequence, Focus assist).

Owner's decisions of **2026-12-20** (a run after a power cut, [persistent-run.md](persistent-run.md#decisions-owner-2026-12-20)):

17. **"Has to move" is the mount, the rotator and a cover's arm**; the wheel, the focuser and the panel light are put back by themselves, and the camera is cooled again by itself, also while waiting for Resume.
18. **The window is the run's own night**, with a guard of 3 resumes in a row with no frame accepted. A frame complete on the drive but missing from the journal is counted once it reads back whole.
19. **While waiting**, tracking is switched off at the flip limit, and a move of ours left running is stopped (known from the run journal). **Resume works from a phone.** A doubtful clock: wait and refuse moves, with an Admin *Use this device's time*. A paused run stays paused after a restart.
20. **A failing box disk is an error of the run** (its on-error policy); a planetary or solar recording stops, a deep-sky run keeps exposing and says once that it can no longer be resumed (the default, settable per run). The night-step retake gets a **stopgap fix now** in `engine*`, approved despite the move window.

Owner's decisions of **2026-12-20** (unattended nights, [unattended-nights.md](unattended-nights.md#decisions-owner-2026-12-20)):

21. **At Start, *Wait for me* (default) or *Go back to the plan***: with the second, after a 3 minute grace with *Wait* on every screen, the box proves the pointing by a solve, goes to the plan's own target by the server's Go to and carries on; at most 3 times a night, 120 degrees of slew, 30 degrees from the Sun, 20 degrees up, solve within 1 degree. A mount whose position the solve contradicts is never moved automatically; the mount-fault rule has no exception.
22. **Every wait has a deadline**: a hold lasts 20 minutes, then the error's fallback. Pause offers *Pause until a time*. Recording to the box's own disk when the drive is gone is a pre-authorised switch, off by default.
Owner's decisions of **2026-12-21** ([error-handling.md](error-handling.md#7-questions-for-the-owner), all as recommended; the file says what is built and what is not):

24. **Error handling**: the default for lost guide stars stays *keep exposing*, and a person may choose `wait` or `skip_target` after a number of unguided minutes; the mount-fault rule is fixed (only stops until a person has looked); after an unsafe period the run unparks, goes back and carries on by itself **by default** (a switch the person can turn off; no safety source exists yet); a plan silent about its end ends with **tracking off, no move** (the Target form offers *Park* first); every wait, and a run aborted by a policy, switches tracking off at the flip limit; an error that ends the night runs the End area **except after a mount fault**; no presets in the first release; a *needs you* stays until read, one alert and one more after 10 minutes; no engine restart for a stuck camera in the first release (the run goes to `wait`).

23. **The clock**: the manual recommends the Pi 5's clock battery and the box trusts it after a power cut; without a trusted clock, dawn is noticed from the sky's brightness. **Alerts** go through one push service in Settings, Notifications, **ntfy** by default and Pushover as the alternative ([notifications.md](notifications.md)).

Agreed on 2026-12-14: one shell; seven workspaces on a left rail (Plan, Frame, Sequence, Monitor, Review, Equipment, Logs) with the fleet above them; layouts are kept on the device; the first release is one box (no roof or dome control, no scheduler, no live stack, no joined heads); native guiding only (no PHD2 bridge); the deep-sky UI and the planetarium are MIT like the rest (decided AGPL-3.0 on 2026-12-14; the owner made it MIT on 2026-12-22, ADR 0086).

Other tracked decisions win over anything here that disagrees: the red theme is **strict red** (2026-12-16, [ui-guidelines.md](../ui-guidelines.md)), remote access is Tailscale only and roles are Admin and Device (ADRs [0064](../../adr/0064-sessions-and-an-argon2id-password-replace-http-basic.md), [0065](../../adr/0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md), [0069](../../adr/0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md)), Go to by coordinates is decided by the server ([0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md)), framing angles are as in [0071](../../adr/0071-framing-angles-and-parity.md).

## The canvas

<https://claude.ai/artifact/5LWxh2ZTXasRSdvwARJuMH> (private; the owner can share it). All data in the frames is example data. Where a frame and these files disagree, the files win.

| Subject | Authoritative frames | Superseded (do not build from these) |
|---|---|---|
| Density and the Monitor / Frame layout on a tablet | `DN-B-Tiered-Main`, `DN-B-Tiered-Frame` | `Main`, `WS-Monitor`, `WS-Frame` (32 px, small text); `S0-*-44`; `DN-A-*`, `DN-C-*` (not chosen) |
| Gloves density | `S0-Main-56`, `S0-Frame-56`, `S0-Monitor-56`, `S0-OneScope-56`, `S0-Glance-56` (sizes) | |
| Guiding | `GM-Main`, `GM-Expanded`, `GM-States`, `GM-Phone` | the guiding panel in every other frame |
| Sequencer | `SQ-Form`, `SQ-Run`, `SQ-Edit`, `SQ-Dry`, `SQ-End`, `SQ-States`, `SP-Palette`, `SP-Pickers` (their content); the **layout** of Sequence is `seq-A-tablet` and `seq-A-laptop` in `docs/project/mockups-deepsky-sequence-monitor-2026-12-19/` | the tree as the main area in `SQ-*` (now the side panel, [sky-map.md](sky-map.md)); `WS-Sequence`, `Shell-Laptop` (their tree; "close roof"); the draft and *Apply to the running sequence* in `SQ-Edit` |
| Equipment extras and other homes | `SP-Safety`, `SP-Homes` | |
| Plan, Review (layout and content; sizes per density B) | `WS-Plan`, `WS-Review` | their header strip, rail and button sizes |
| Laptop and desktop arrangement | `Shell-Laptop`, `Shell-Desktop` (which panels, where) | their sizes, "Recalibrate", roof rows, the `Scopes` rail item |
| Phone | `Shell-Phone` (content of Glance), `S0-Glance-44` (sizes) | a Glance without *Stop motion* |
| Docking | [shell.md](shell.md) (regions and stacks) | `Docking` (12-column grid) |
| Fleet and joined scopes (later) | `Scope-Switcher`, `Fleet-Desktop`, `Fleet-Phone`, `Joined-Topology`, `Joined-Degraded` | |
| Remote seat | `Remote-Seat`, `Remote-Lost`, `Remote-Away` | tunnel names other than Tailscale |
| First contact | `Mode-Choice`, `UI-Alone` | |
| Red theme | the strict red rule above | `Red-Tablet`, `Red-Phone` (colours) |
| Polar alignment (approved 2026-12-17; not built) | `PA-Start`, `PA-Solving`, `PA-Adjust`, `PA-Done`, `PA-Failures`, `PA-Phone`, `PA-Far` | the polar alignment card in `SP-Homes` |
| Flows | `Workflows` | |

## Open: nobody has decided these

Do not decide them in code review. Ask the owner; record the answer here.

1. **Where Start lives.** `SQ-Dry` draws it in the Dry run panel; the usability review puts it in Run state, which cannot be hidden. The shell being built follows the latter.
2. **Order of the meridian flip's steps.**
3. **Releases that our documents disagree on**: conditional blocks, dry run, the tree editor with undo and templates, estimates. The parity table draws them in the first release except where marked.
4. Proposals in the shell contract never confirmed by the owner: six rescue actions, gloves as a density, one-ink state in the red theme, *seen* and *acknowledged* as two states (the 10-minute repeat is now decided: a *needs you* stays until read, one alert and one more after 10 minutes, 2026-12-21), `Shift+P` to pause, layouts keyed by tablet orientation, take-over with a 5 s *Keep control*. They are written in [shell.md](shell.md) as the working rule.
5. How the fleet's *observer* seat and soft lock fit the two roles of ADR 0065 (observers are deferred there).
6. Polar alignment: the questions at the end of [polar-alignment.md](polar-alignment.md#open-questions).
7. The sky map: the questions at the end of [sky-map.md](sky-map.md#open-questions-for-the-owner) (a Monitor locator, the Review track, Run state in map-only, searching during a sequence, and others).

## How the design changes

A change to anything under this folder is the **owner's decision**. Write it with its date in *What is agreed* (or remove it from *Open*), change the file it affects, and say which frame is now stale. An agent or contributor who finds a gap or a contradiction adds it to *Open* and asks; it does not fill it. Status changes in `panels.md` need no decision.
