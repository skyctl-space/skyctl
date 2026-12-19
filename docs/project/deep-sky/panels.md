# Panels and screens: the list

Update the row in the same pull request that changes a panel. Status words are defined in [plan.md](plan.md#keeping-status-current). Release: `0.1` (first deep-sky release), `later`, or `not set` (nobody has decided). Frames are named as on the [canvas](README.md#the-canvas). "Hidden" places are brought back from a panel menu. Desktop (1920) differs from laptop only where the panel says so. "Right, strip" starts collapsed.

A registered placeholder says *Coming soon* on screen. **Status below is what is on `main`.**

## Panels

| Panel id | Name | Workspace | Tablet 1180x820 | Laptop 1440x900 | Phone | Frame | Release | Status | Backend: what is missing or already there |
|---|---|---|---|---|---|---|---|---|---|
| `ds.live_view` | Live view | Monitor (Frame, Review hidden) | main | main | Live screen | DN-B-Tiered-Main | 0.1 | on simulators | **one view that follows the sequence** (decided 2026-12-19: no Video or Still here, the camera's mode is set in the Sequence's Target form; it shows the frame being exposed or the last finished one, with a progress bar to the next frame from the run state; the phone shows the picture only), test exposure (greyed with its reason unless the camera is in Still), exposure presets to 600 s, screen stretch (off, auto, faint; display only), histogram of the raw frame; **Focus assist** (decided 2026-12-19, option C of the Monitor mockups): a switch that puts the half-flux radius and the star count of the last finished frame on the picture, with a short trend of the HFR of the last 20 pictures (`GET /api/focus/star-size` every 4 s, no extra exposure; greyed with its reason off the Other profile or without a camera), and **Run a focus loop**, the existing autofocus on stars (`POST /api/night/autofocus`, asks first, greyed with its reason while a sequence exposes, with no focuser or outside Still; on when the sequence is paused or idle). Missing: star boxes (the server sends one HFR for the picture, not the stars' places; open question for the owner: add the places to `/api/focus/star-size`, a server change), the trend with the autofocus marks and the next-autofocus time, chips, live stack |
| `ds.run_state` | Run state | Monitor, Sequence | right | right | Glance card 1 | DN-B-Tiered-Main, SQ-Run, SQ-States | 0.1 | on simulators | start, pause, resume and abort of the Target form's run, progress and end time, Stop motion. Missing: sequencer engine, skip and refocus, park |
| `ds.guiding` | Guiding | Monitor (Equipment hidden) | right | right | Glance card 3 | GM-Main, GM-Expanded, GM-States, GM-Phone | 0.1; may ship as *Coming soon* | coming soon | multistar guider with primary replacement, dither, deep-sky guiding status |
| `ds.flip` | Meridian flip | Monitor, Sequence | right | right, strip | Glance card 2 | DN-B-Tiered-Main | 0.1 | coming soon | flip by coordinates without a disc; step status |
| `ds.image_history` | Image history | Monitor, Review | main, under Live view | right, strip | not shown | DN-B-Tiered-Main, SP-Homes | 0.1 | coming soon | star detection (HFR), per-frame records |
| `ds.focus` | Focus | Equipment (Monitor on desktop) | right, strip | right, strip | not shown | Shell-Desktop, SP-Homes | 0.1 | on simulators | **Autofocus on stars**: a sweep of the focuser, the half-flux radius of the stars at each position (table and curve), a parabola through the lowest points, and the focuser put on the minimum from below (`/api/night/autofocus`, `starhfr.rs`, `starfocus.rs`; the arithmetic is tested on synthetic star fields, the loop on a fake box, the wiring on the simulators, which have no stars). Not built: V-curve history across runs, triggers (every N frames, on a temperature change, after a filter change), focus offsets by filter, HFR of the live picture |
| `ds.safety` | Safety and weather | Equipment (Monitor on desktop) | right, strip | right, strip | not shown | SP-Safety | 0.1 | coming soon | safety sources, on-unsafe policy |
| `ds.journal` | Journal | Logs (Monitor on desktop) | main | main | More, read only | Shell-Desktop | 0.1 | on simulators | the last 200 events of this run with their details, filter by severity; not built: deep-sky event classes, filter by kind and scope |
| `ds.framing` | Sky map and framing | Frame, Plan | main | main | More, read only | DN-B-Tiered-Frame, WS-Plan | 0.1 | coming soon | map layers on the sky view, framing draft, survey images |
| `ds.target_planner` | Target planner | Plan | right | right | More, read only | WS-Plan | 0.1 | coming soon | tonight and visibility routes exist; ranking, month and projects |
| `ds.target_card` | Target card | Plan | right | right | More, read only | WS-Plan | 0.1 | coming soon | object routes exist; plan store |
| `ds.tonight` | Tonight timeline | Plan, Sequence | right, strip | right | More, read only | WS-Plan, SQ-Form | 0.1 | coming soon | dusk, dawn, Moon, flip over the night; placed targets |
| `ds.framing_numbers` | Field and mosaic | Frame | right | right | not shown | DN-B-Tiered-Frame | 0.1 | coming soon | plan store, go-there and framing-check routes |
| `ds.last_solve` | Last solve | Frame | right | right | not shown | DN-B-Tiered-Frame | 0.1 | coming soon | solve exists; re-centre loop on coordinates |
| `ds.mount` | Mount | Frame (Monitor hidden) | right, strip | right, strip | not shown | DN-B-Tiered-Frame | 0.1 | on simulators | connect, position, tracking (asks first), Stop motion, hold-to-move pad, sync (Sun, Moon, planets), pointing offset, Send and Search home, Go to through the sky, Park, Unpark and Set park position (ADR 0074; not run on a real mount); not built: pier side; the connect form and the sync list are the solar screen's own |
| `ds.rotator` | Rotator | Frame | right, strip | right, strip | not shown | DN-B-Tiered-Frame | 0.1 | on simulators | connect, dial, steps and sky angle (each turn asks first), Halt, direction, set sky angle (ADR 0045); not built: solve and rotate |
| `ds.sequence_tree` | Sequence tree | Sequence | main | main | not shown | SQ-Run, SQ-Edit, SQ-End | 0.1 | coming soon | sequence document, engine, validation |
| `ds.target_form` | Target form | Sequence (stacked with the tree) | main | main | not shown | SQ-Form | 0.1 | on simulators | one target by hand: name, exposure, gain, frames, filter, FITS per frame or SER (today's sequence route); **Add a filter** makes a plan of several filters in turn, each with its frames and seconds, repeated for a number of rounds (`/api/night/plan`, simulators only); **Centre on <object>** (the last object looked at in the sky, asks first) runs Go to, solve, sync and Go to again until the picture is within 2 arcminutes (`/api/night/recentre`, simulators only, plate solve unverified on stars). Help: a glossary term with a small i beside Add a filter (Filter plan), the end-by-itself switches, Centre on and the focus panel (the guided tour is the solar screen's; the glossary words are `filter-plan`, `night-ends`, `recentre`, `hfr`), and the browser spec `plan-help.deepsky.spec.ts`. Missing: several targets, dusk to dawn, writing the tree, estimates of disk space |
| `ds.inspector` | Inspector | Sequence | right | right | not shown | SQ-Run, SQ-Edit, SQ-End | 0.1 | coming soon | sequence document |
| `ds.dry_run` | Dry run | Sequence | right, strip | right | not shown | SQ-Dry | 0.1 | coming soon | model-night runner, warnings |
| `ds.library` | Library | Review | main | main | More, read only | WS-Review | 0.1 | on simulators | folders, search and the picked file; delete, tags, download and re-stack through the file manager (read only on a phone); not built: per-frame records, rejects |
| `ds.viewer` | Viewer | Review | main | main | More, read only | WS-Review | 0.1 | on simulators | the picture of a stack or image, frame size, count, duration and brightness of a recording, download; not built: stretch, histogram and star statistics of a stored frame, a picture of a SER or FITS frame |
| `ds.session_report` | Session report | Review | main | main | More, read only | WS-Review, SP-Homes | later | coming soon | report generation |
| `ds.storage` | Storage and transfer | Review, Equipment | right | right | More, read only | WS-Review | not set | on simulators | drive, free space, choose, eject, reserve and direct writing (the solar screen's settings; a line on a phone); not built: transfer, manifest |
| `ds.ready` | Ready | Equipment (Sequence hidden) | right, strip | right, strip | not shown | SP-Homes (not drawn as a panel) | later | coming soon | readiness checks |
| `ds.devices` | Devices | Equipment (Monitor hidden) | main | main | More, read only | SP-Safety | 0.1 | on simulators | one list: camera, mount, focuser, filter wheel, rotator, flat cover, each connected and disconnected (read only on a phone); not built: connect-all, the camera's settings (the connect form of the mount is the solar screen's) |
| `ds.optics` | Optics | Equipment | right | right | not shown | no frame of its own | 0.1 | on simulators | saved optical setups, apply and manage, focal length, pixel size and scale (the solar screen's setup dialog); not built: focus offsets by filter |
| `ds.calibration` | Calibration library | Equipment | right | right | not shown | SP-Homes | 0.1 | coming soon | masters exist; flat modes, missing-darks check |
| `ds.polar` | Polar alignment | Equipment | right, strip; opens a 480 px task sheet | right, strip; task sheet | Status line and Stop motion | PA-Start, PA-Solving, PA-Adjust, PA-Done, PA-Failures, PA-Phone, PA-Far | not set | on simulators | [design](polar-alignment.md) (screens approved 2026-12-17; after aiming, before focus: [plan](plan.md) stage 3b): three-solve fit, engine operation, timed RA move, routes, simulator polar axis |
| `ds.topology` | Topology and sync group | Equipment (Monitor hidden) | right, strip | right, strip | not shown | Joined-Topology, Joined-Degraded | later | coming soon | box-to-box link |
| `ds.guide_log` | Guide log | Logs | right | right | More, read only | no frame of its own | not set | coming soon | per-step guide log for stars |
| `ds.mount_log` | Mount commands | Logs | right | right | not shown | no frame of its own | not set | on simulators | the last 100 commands and replies without status polls (a mount that traces its commands; the simulated mount writes none) |
| `ds.audit` | Audit log | Logs | right, strip | right, strip | not shown | no frame of its own | later | on simulators | the security log, newest 50, for an Admin (the solar screen's block, opened by hand) |
| `ds.diagnostics` | Diagnostics | Logs | right, strip | right, strip | not shown | no frame of its own | not set | on simulators | make and download the diagnostic file (asks first); where the computer cannot make one it says why |
| `ds.roof` | Roof or dome | Equipment | main, strip | main, strip | not shown | SP-Safety | later | coming soon | enclosure drivers |
| `ds.power_box` | Switches and power box | Equipment | main, strip | main, strip | not shown | SP-Safety | later | coming soon | switch drivers |
| `ds.cover` | Cover and flat panel | Equipment | main, strip | main, strip | not shown | SP-Safety | 0.1 | on simulators | connect, open and close the cap (asks first), flat light and brightness; greyed while recording; not built: flat wizard |
| `ds.camera_extras` | Camera extras | Equipment | main, strip | main, strip | not shown | SP-Safety | later | coming soon | dew heater, readout mode, USB limit |
| `ds.connect` | Connect equipment | Equipment | main, strip | main, strip | not shown | SP-Safety | later | coming soon | connect-all |
| `ds.uploads` | Uploads | Review | right, strip | right, strip | not shown | SP-Homes | later | coming soon | export to outside services |
| `ds.projects` | Projects and scheduler | Plan | right, strip | right, strip | not shown | SP-Homes | later | coming soon | project store, scheduler |
| `ds.saved_targets` | Saved targets and import | Plan | right, strip | right, strip | not shown | SP-Homes | later | coming soon | saved lists and import routes exist; target blocks |
| `ds.decision_log` | Decision log | Sequence | right, strip | right, strip | not shown | SQ-Run, SQ-Edit | 0.1 | coming soon | run events |
| `ds.fleet` | All scopes | Fleet screen | main | main | Scopes screen | Fleet-Desktop, Fleet-Phone, Scope-Switcher | later | coming soon | box list, glance |
| `ds.alerts` | Alerts | Fleet screen (Monitor hidden) | right | right | Alerts screen | Fleet-Desktop, Remote-Away | later | coming soon | alert events, acknowledge, channels |

## Screens and settings that are not panels

| Item | Where | Frame | Release | Status |
|---|---|---|---|---|
| Mode choice on first run (and Settings, Box) | setup wizard | `Mode-Choice` | 0.1 | on simulators (offered with `SKYCTL_DEEPSKY=1`) |
| App shipped alone: connect to a box | outside a box | `UI-Alone` | later | not started |
| Settings: Display (gloves) | Settings | density tokens | 0.1 | on simulators |
| Settings: Layouts (preset, reset) | Settings | `Docking` (behaviour only) | 0.1 | on simulators (no own or renamed presets) |
| Settings: Boxes | Settings | `Scope-Switcher` | later | coming soon |
| Settings: Notifications | Settings | `SP-Homes` | 0.1 | coming soon |
| Settings: Safety policy | Settings | `SP-Safety` | 0.1 | coming soon |
| Settings: Sequencer defaults | Settings | `SQ-End` | 0.1 | coming soon |
| Remote seat states (stills, lost, while you were away) | the shell | `Remote-Seat`, `Remote-Lost`, `Remote-Away` | not set | not started |
| Workspace toolbars (Plan, Sequence) | the shell | `WS-Plan`, `SQ-Edit` | 0.1 | coming soon |
| Status bar, top bar, rail, bottom bar | the shell | `DN-B-Tiered-Main`, `Shell-Phone` | 0.1 | on simulators (no run sentence, latency or drag docking) |

## Hook: the Aggressiveness setting for the deep-sky Guiding panel (2026-12-17)

`ds.guiding` is still *Coming soon*, so it has no control for this yet. The solar and planetary Track tab has one slider, **Aggressiveness** (gentle to firm), over the guider's window, dead band, gain and fast threshold: `PUT /api/guiding/aggressiveness` with `{"level": 0..100}`, one mapping in `crates/tracking/src/aggressiveness.rs` ([track guide](../../guide/track.md#aggressiveness)). The multistar guider will have its own numbers (its aggression, its minimum move, its star-selection noise); when it exists, give it a `Baseline` in that file and the same route, and put the same slider (component `web/src/components/Aggressiveness.tsx`) in the panel, greyed with its reason where the algorithm has no such numbers. Ask the owner before drawing it into the panel's mockups.
