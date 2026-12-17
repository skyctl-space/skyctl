# Panels and screens: the list

Update the row in the same pull request that changes a panel. Status words are defined in [plan.md](plan.md#keeping-status-current). Release: `0.1` (first deep-sky release), `later`, or `not set` (nobody has decided). Frames are named as on the [canvas](README.md#the-canvas). "Hidden" places are brought back from a panel menu. Desktop (1920) differs from laptop only where the panel says so. "Right, strip" starts collapsed.

A registered placeholder says *Coming soon* on screen. **Status below is what is on `main`.**

## Panels

| Panel id | Name | Workspace | Tablet 1180x820 | Laptop 1440x900 | Phone | Frame | Release | Status | Backend: what is missing or already there |
|---|---|---|---|---|---|---|---|---|---|
| `ds.live_view` | Live view | Monitor (Frame, Review hidden) | main | main | Live screen | DN-B-Tiered-Main | 0.1 | on simulators | preview only (#714: long exposures), not yet in a registry; star statistics, chips |
| `ds.run_state` | Run state | Monitor, Sequence | right | right | Glance card 1 | DN-B-Tiered-Main, SQ-Run, SQ-States | 0.1 | on simulators | preview only (#714: stop mount, run sentence); sequencer engine, pause/skip/abort routes, park |
| `ds.guiding` | Guiding | Monitor (Equipment hidden) | right | right | Glance card 3 | GM-Main, GM-Expanded, GM-States, GM-Phone | 0.1; may ship as *Coming soon* | not started | multistar guider with primary replacement, dither, deep-sky guiding status |
| `ds.flip` | Meridian flip | Monitor, Sequence | right | right, strip | Glance card 2 | DN-B-Tiered-Main | 0.1 | not started | flip by coordinates without a disc; step status |
| `ds.image_history` | Image history | Monitor, Review | main, under Live view | right, strip | not shown | DN-B-Tiered-Main, SP-Homes | 0.1 | not started | star detection (HFR), per-frame records |
| `ds.focus` | Focus | Equipment (Monitor on desktop) | right, strip | right, strip | not shown | Shell-Desktop, SP-Homes | 0.1 | not started | autofocus on stars (today's sweep scores surface texture) |
| `ds.safety` | Safety and weather | Equipment (Monitor on desktop) | right, strip | right, strip | not shown | SP-Safety | 0.1 | not started | safety sources, on-unsafe policy |
| `ds.journal` | Journal | Logs (Monitor on desktop) | main | main | More, read only | Shell-Desktop | 0.1 | not started | journal exists (ADR 0054); deep-sky event classes |
| `ds.framing` | Sky map and framing | Frame, Plan | main | main | More, read only | DN-B-Tiered-Frame, WS-Plan | 0.1 | not started | map layers on the sky view, framing draft, survey images |
| `ds.target_planner` | Target planner | Plan | right | right | More, read only | WS-Plan | 0.1 | not started | tonight and visibility routes exist; ranking, month and projects |
| `ds.target_card` | Target card | Plan | right | right | More, read only | WS-Plan | 0.1 | not started | object routes exist; plan store |
| `ds.tonight` | Tonight timeline | Plan, Sequence | right, strip | right | More, read only | WS-Plan, SQ-Form | 0.1 | not started | dusk, dawn, Moon, flip over the night; placed targets |
| `ds.framing_numbers` | Field and mosaic | Frame | right | right | not shown | DN-B-Tiered-Frame | 0.1 | not started | plan store, go-there and framing-check routes |
| `ds.last_solve` | Last solve | Frame | right | right | not shown | DN-B-Tiered-Frame | 0.1 | not started | solve exists; re-centre loop on coordinates |
| `ds.mount` | Mount | Frame (Monitor hidden) | right, strip | right, strip | not shown | DN-B-Tiered-Frame | 0.1 | not started | park, set park position, parked state (#718) |
| `ds.rotator` | Rotator | Frame | right, strip | right, strip | not shown | DN-B-Tiered-Frame | 0.1 | not started | rotator routes exist (ADR 0045); solve and rotate |
| `ds.sequence_tree` | Sequence tree | Sequence | main | main | not shown | SQ-Run, SQ-Edit, SQ-End | 0.1 | not started | sequence document, engine, validation |
| `ds.target_form` | Target form | Sequence (stacked with the tree) | main | main | not shown | SQ-Form | 0.1 | not started | form-to-document generator, estimates |
| `ds.inspector` | Inspector | Sequence | right | right | not shown | SQ-Run, SQ-Edit, SQ-End | 0.1 | not started | sequence document |
| `ds.dry_run` | Dry run | Sequence | right, strip | right | not shown | SQ-Dry | 0.1 | not started | model-night runner, warnings |
| `ds.library` | Library | Review | main | main | More, read only | WS-Review | 0.1 | not started | file routes exist; per-frame records, rejects |
| `ds.viewer` | Viewer | Review | main | main | More, read only | WS-Review | 0.1 | not started | stretch and statistics of a stored frame |
| `ds.session_report` | Session report | Review | main | main | More, read only | WS-Review, SP-Homes | later | not started | report generation |
| `ds.storage` | Storage and transfer | Review, Equipment | right | right | More, read only | WS-Review | not set | not started | storage routes exist; transfer, manifest |
| `ds.ready` | Ready | Equipment (Sequence hidden) | right, strip | right, strip | not shown | SP-Homes (not drawn as a panel) | later | not started | readiness checks |
| `ds.devices` | Devices | Equipment (Monitor hidden) | main | main | More, read only | SP-Safety | 0.1 | not started | device routes exist; one list of them |
| `ds.optics` | Optics | Equipment | right | right | not shown | no frame of its own | 0.1 | not started | optical setups exist; filter offsets |
| `ds.calibration` | Calibration library | Equipment | right | right | not shown | SP-Homes | 0.1 | not started | masters exist; flat modes, missing-darks check |
| `ds.polar` | Polar alignment | Equipment | right, strip; opens a 480 px task sheet | right, strip; task sheet | Status line and Stop motion | PA-Start, PA-Solving, PA-Adjust, PA-Done, PA-Failures, PA-Phone, PA-Far | not set | not started | [design](polar-alignment.md) (screens approved 2026-12-17; after aiming, before focus: [plan](plan.md) stage 3b): three-solve fit, engine operation, timed RA move, routes, simulator polar axis |
| `ds.topology` | Topology and sync group | Equipment (Monitor hidden) | right, strip | right, strip | not shown | Joined-Topology, Joined-Degraded | later | not started | box-to-box link |
| `ds.guide_log` | Guide log | Logs | right | right | More, read only | no frame of its own | not set | not started | per-step guide log for stars |
| `ds.mount_log` | Mount commands | Logs | right | right | not shown | no frame of its own | not set | not started | debug route exists |
| `ds.audit` | Audit log | Logs | right, strip | right, strip | not shown | no frame of its own | later | not started | audit route exists (ADR 0067); admin only |
| `ds.diagnostics` | Diagnostics | Logs | right, strip | right, strip | not shown | no frame of its own | not set | not started | diagnostic routes exist |
| `ds.roof` | Roof or dome | Equipment | main, strip | main, strip | not shown | SP-Safety | later | not started | enclosure drivers |
| `ds.power_box` | Switches and power box | Equipment | main, strip | main, strip | not shown | SP-Safety | later | not started | switch drivers |
| `ds.cover` | Cover and flat panel | Equipment | main, strip | main, strip | not shown | SP-Safety | 0.1 | not started | flat-cover routes exist |
| `ds.camera_extras` | Camera extras | Equipment | main, strip | main, strip | not shown | SP-Safety | later | not started | dew heater, readout mode, USB limit |
| `ds.connect` | Connect equipment | Equipment | main, strip | main, strip | not shown | SP-Safety | later | not started | connect-all |
| `ds.uploads` | Uploads | Review | right, strip | right, strip | not shown | SP-Homes | later | not started | export to outside services |
| `ds.projects` | Projects and scheduler | Plan | right, strip | right, strip | not shown | SP-Homes | later | not started | project store, scheduler |
| `ds.saved_targets` | Saved targets and import | Plan | right, strip | right, strip | not shown | SP-Homes | later | not started | saved lists and import routes exist; target blocks |
| `ds.decision_log` | Decision log | Sequence | right, strip | right, strip | not shown | SQ-Run, SQ-Edit | 0.1 | not started | run events |
| `ds.fleet` | All scopes | Fleet screen | main | main | Scopes screen | Fleet-Desktop, Fleet-Phone, Scope-Switcher | later | not started | box list, glance |
| `ds.alerts` | Alerts | Fleet screen (Monitor hidden) | right | right | Alerts screen | Fleet-Desktop, Remote-Away | later | not started | alert events, acknowledge, channels |

## Screens and settings that are not panels

| Item | Where | Frame | Release | Status |
|---|---|---|---|---|
| Mode choice on first run (and Settings, Box) | setup wizard | `Mode-Choice` | 0.1 | not started (the wizard shows Deep sky greyed) |
| App shipped alone: connect to a box | outside a box | `UI-Alone` | later | not started |
| Settings: Display (gloves) | Settings | density tokens | 0.1 | not started |
| Settings: Layouts (preset, reset) | Settings | `Docking` (behaviour only) | 0.1 | not started |
| Settings: Boxes | Settings | `Scope-Switcher` | later | not started |
| Settings: Notifications | Settings | `SP-Homes` | 0.1 | not started |
| Settings: Safety policy | Settings | `SP-Safety` | 0.1 | not started |
| Settings: Sequencer defaults | Settings | `SQ-End` | 0.1 | not started |
| Remote seat states (stills, lost, while you were away) | the shell | `Remote-Seat`, `Remote-Lost`, `Remote-Away` | not set | not started |
| Workspace toolbars (Plan, Sequence) | the shell | `WS-Plan`, `SQ-Edit` | 0.1 | not started |
| Status bar, top bar, rail, bottom bar | the shell | `DN-B-Tiered-Main`, `Shell-Phone` | 0.1 | not started (the preview has its own) |
