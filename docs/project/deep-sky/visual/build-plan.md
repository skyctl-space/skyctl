# Deep sky, approved visual design (2026-12-22): the build plan

The owner approved the mockups in this folder on 2026-12-22 ([README.md](README.md); rules in [design/deepsky.md](../../design/deepsky.md); the drawing is [ADR 0091](../../../adr/0091-a-user-made-telescope-drawing-is-validated-json-per-optical-setup.md)). The **order** was **Monitor, then the top bar, then Logs, then the Equipment drawing, then Review** (the coordinator's recommendation; whether the owner confirms it is moot, all are merged). Each slice was planned as one pull request; the owner had the work of one screen coalesced into one.

## Status (2026-12-23)

**Every slice is merged into main** (each pull request checked with `gh`), **tested on simulators only; none is in a release or on the owner's Pi** (which runs 0.31.0). The pull requests list their differences from the mockups; the owner has not decided them. It was built on top of [#1053](https://github.com/skyctl-space/skyctl/pull/1053) (merged): the *Follows the run / Focus assist* switch, the test bar, the run chips, the stretch button, and the Run state card retired.

| Slice | Status | Pull request |
|---|---|---|
| F1 Target disc and colour | merged | [#1059](https://github.com/skyctl-space/skyctl/pull/1059) |
| F2 Night strip | merged | [#1078](https://github.com/skyctl-space/skyctl/pull/1078) |
| M1 to M6 Monitor | merged | [#1078](https://github.com/skyctl-space/skyctl/pull/1078) |
| T1 Top bar | merged | [#1076](https://github.com/skyctl-space/skyctl/pull/1076) |
| L1, L2, L3 Logs | merged | [#1082](https://github.com/skyctl-space/skyctl/pull/1082) |
| E1 The drawing and the built-ins | merged | [#1065](https://github.com/skyctl-space/skyctl/pull/1065) |
| E2 Callouts, the box, Before the night | merged | [#1083](https://github.com/skyctl-space/skyctl/pull/1083) |
| E3 Guiding kind in the drawing | merged | [#1075](https://github.com/skyctl-space/skyctl/pull/1075) |
| E4 Make a drawing of my telescope | merged | [#1079](https://github.com/skyctl-space/skyctl/pull/1079) |
| R1, R2 Review, goals and Put back | merged | [#1081](https://github.com/skyctl-space/skyctl/pull/1081) |
| D1 Guiding samples | merged | [#1060](https://github.com/skyctl-space/skyctl/pull/1060) |
| D2 Frame kept or left out | merged | [#1064](https://github.com/skyctl-space/skyctl/pull/1064) |
| D3 Frame pictures | merged | [#1071](https://github.com/skyctl-space/skyctl/pull/1071) |
| D4 Cooler history | merged | [#1062](https://github.com/skyctl-space/skyctl/pull/1062) |
| D5 A sentence per event kind | merged | [#1067](https://github.com/skyctl-space/skyctl/pull/1067) |
| D6 The rig | merged | [#1063](https://github.com/skyctl-space/skyctl/pull/1063) |
| D7 The drawing of a setup | merged | [#1065](https://github.com/skyctl-space/skyctl/pull/1065) |
| D8 A goal per target | merged | [#1070](https://github.com/skyctl-space/skyctl/pull/1070) |

Open: **no screen sets a target's goal hours** (only the API); where it is set is the owner's question.

## Rules for every slice

- **Build what the picture shows.** The picture named for each slice (in `shots/`, or the HTML page at 1180 x 820) is the acceptance. The pull request body has the **built screen beside the mockup** at 1180 x 820, in night and in red, and lists every difference; a difference without the owner's decision means the slice is not done.
- Read DESIGN.md, [design/deepsky.md](../../design/deepsky.md) and the mockup page first. Map the mockups' class names (`approved-ds.css`) onto the shell's tokens; do not copy the mockup CSS.
- Text by key (ADR 0053), no HTML sink (ADR 0070 T2), fixed screen (ADR 0022), the control budget of rule 7, greyed with a reason. Update [panels.md](../panels.md), [design-gap-2026-12-22.md](../../design-gap-2026-12-22.md) (delete the lines the slice closes) and `docs/guide/` in the same pull request.
- **Tests:** a Playwright spec on the deep-sky project for the new element (it exists, it shows the data from a simulated run, the red theme has no G or B in it: `theme-red.spec.ts`), the control count, and the server's unit tests for any new field or route; a new route in `api-routes.json` with `UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi`.
- Sizes: **S** a day or less, **M** a few days, **L** a week or more.

## The server data the screens need

(As planned on 2026-12-22; all of it is now served.) The screens drew things the server did not hand out yet. Each data slice is server only (a field or a route, its unit tests, the openapi file), so it **can run in parallel** with the web slices and with the other data slices. A web slice that needs one waits for it, or draws its empty state until it lands.

| # | What | Today | Add | For | Size |
|---|---|---|---|---|---|
| D1 | **Guiding samples**: the last 10 to 30 minutes of RA and Dec error (arcsec, per guide step) and the star's SNR | the star guider writes its guide log to disk (`engine/star_log.rs`, `tracking/guidelog.rs`) and `status` carries only the rolling RMS (`rms_*`) | `GET /api/guide/samples?since=<seq>` (`read`): a ring buffer of `{t, ra, dec, snr, dither}` kept by the engine; the same numbers the log has | M2, L2 | S |
| D2 | **Frame kept or left out**: a judgement per frame (HFR or star count against the frames before it: "cloud?"), and **Put back** | `/api/run/:id/frames` gives HFR, FWHM, stars, exposure, temperature, time and guide RMS per frame (`imagehistory.rs`), no judgement | `left_out: {reason}` on each record (never deletes or moves a file: raw data is the product), and `POST /api/run/:id/frames/keep` (`session`) to put one back; the judgement is display and selection only | M3, M4, L3, R2 | M |
| D3 | **A small picture of each saved frame** (about 160 px wide, stretched, JPEG) | none for deep-sky frames (only `/api/stack/thumb/*path` for stacks, `/guide.jpg` for the guide camera) | written once beside the frame when it is saved, in the drive's hidden `.thumbs` folder (already hidden by `browse.rs`); `GET /api/run/:id/frames/:n/thumb.jpg` (`read`) | M4, L3, R1 | M |
| D4 | **The cooler's history**: sensor temperature and cooler power since the cooler was switched on (or the last 8 hours) | `status` has the current values only | a ring buffer, one sample a minute, `GET /api/camera/cooler/history` (`read`) | E2 (Inspector), L2 | S |
| D5 | **A sentence per event kind** | `/api/events` gives the journal with event names | a message key per kind in `messages.en.json` (with its parameters) and a chapter (setting up, the night, the morning), a `needs_you` mark; raw names stay for the bug-report switch | L1 | M |
| D6 | **The rig**: the name of the optical setup in use, the camera and mount model, and whether another device has control or is watching | the active setup name (`optical_setup`), the device names in `status`; the roles exist (`access_*`), a count of watching devices is not known to exist | confirm or add `status.access.{controller_elsewhere, watching}` | T1 | S |
| D7 | **The drawing of a setup** | none | ADR 0091: `drawing` field of `OpticalSetup`, `PUT`/`DELETE /api/optics/setups/:name/drawing` (`settings`), the validator with plain-word messages | E1, E4 | M |
| D8 | **A goal per target across nights** (hours per filter) | none | a field of the plan's target and the sum of kept light across that target's earlier runs | R2 | S |

The night itself is already served: `GET /api/sky/night` (twilights, dark window, the Moon) and the plan's model night (`GET /api/plans/:id/check`). Autofocus and flips are events in `/api/events`.

## The slices, in the approved order

### Foundations (before or with the first Monitor slice)

| Slice | What it must look like | Files (main ones) | Data | Size |
|---|---|---|---|---|
| **F1 Target disc and colour** | The numbered disc in its colour wherever a target shows (chip, card, row, strip bar): `00-language` "Target colours", `07-monitor` (chip "1 California Nebula"). Closes gap 2. Palette (owner, 2026-12-22): five colours, orange, cyan, violet, green, yellow, then the cycle repeats ([DESIGN.md](../../../../DESIGN.md#target-colours-deep-sky)). | a shared `TargetDisc` in `web/src/deepsky/`, `deepsky.css`, `plan/markers.ts` | none | S |
| **F2 Night strip, one component** | The strip of the **Tonight** card in `07-monitor` and `08-monitor-focus`: dark-to-dawn gradient, targets as numbered bars in their colours, the flip as a dotted amber mark, a white now line, 18:00 / 00:00 / 06:30, autofocus ticks. Used first in Monitor; Plan's `Tonight.tsx` moves onto it. Closes gap 3 (Monitor). | `plan/Tonight.tsx`, `timeline.css` into a shared component | `/api/sky/night`, the plan run | M |

### 1. Monitor (`07-monitor`, `08-monitor-focus`)

| Slice | What it must look like | Files | Data | Size |
|---|---|---|---|---|
| **M1 Chips as drawn** | `shots/07-monitor.png`: top left the target chip (disc, name) and the filter chip (filter colour, exposure ring, "85 of 120 · 120 s"); top right HFR and stars; at the foot cooler, guiding RMS, flip time, space left (amber when tight). Rest of gap 9. | `LiveView.tsx`, `deepsky.css` | status, run | S |
| **M2 Tonight card** | `07-monitor` right column, first card: the night strip (F2), then *Next* (autofocus, flip) and *Then* (next target with its disc). Replaces nothing (the Run state card is retired by #1053); answers gap 7's question with the approved picture. | `web/src/deepsky/` Monitor panels, `panels.tsx` | run, `/api/sky/night` | S |
| **M3 Guiding card** | `07-monitor` second card: RA solid and Dec dashed over 10 minutes (±2″), a bullseye, **0.62″ RMS** big, "RA · Dec · exposure · star SNR", *Pause guiding* and *Dither now*; badge GUIDING. Closes gap 4 (guiding) and 5. | `deepsky/guiding/index.tsx` | **D1** | M |
| **M4 Sky and focus card** | `07-monitor` third card: HFR line over star-count bars, autofocus as dashed marks, a "cloud?" mark, "Since 19:00 · 2 frames left out (cloud at 20:41 and 21:58)". Closes gap 4 (image history). | `deepsky/history/index.tsx` | `/api/run/:id/frames`, **D2** | M |
| **M5 Filmstrip** | `07-monitor` under the picture: the last frames with their numbers and a quality bar each (amber for a left-out frame); a tap shows it on the picture. | `LiveView.tsx` or a new `Filmstrip.tsx` | **D3**, **D2** | M |
| **M6 Focus assist as drawn** | `shots/08-monitor-focus.png`: chips (filter, exposure, bin, stars, HFR); a picked star enlarged with its profile and "HFR · FWHM · peak"; the focus-score line along the picture's foot; right column **Focuser** (position big, −100 −10 +10 +100, *Autofocus*), **Take frames** (filter, exposure, frames, *Take 10 frames*, a plain button) and **Tonight**. Differences 3 and 6 of #1053 are answered by this picture. | `LiveView.tsx`, `deepsky/focus/` | star measure (exists: `StarSize.tsx`), focuser status | M |

M1 and M2 need only F1 and F2; M3, M4 and M5 need their data slice. The web slices touch the same Monitor files: **run them one after the other** (the decision of 2026-12-19: no parallel web work on one screen). D1, D2 and D3 start at once, in parallel.

### 2. Top bar (`02-topbar`)

| Slice | What it must look like | Files | Data | Size |
|---|---|---|---|---|
| **T1 Rig name and night clock** | `shots/02-topbar.png`, the "Calm" row: the **rig name** (the optical setup in use) with camera · mount under it; in the middle the time, the 16:00 to 07:00 band with dark shaded and a now tick, "Dark 18:52 – 06:31 · Moon 97 %"; help, theme, gear. **Online and In control are gone while normal**; one chip only when they are not ("Watching: the laptop has control · Take control", "1 watching", "Connection lost · trying again"). Two boxes: the rig name opens the switcher, where the box's computer name is the second line. The phone strip at the foot of the page. | `web/src/shell/Shell.tsx`, `shell.css` (`.tb`, `.switcher`) | `/api/sky/night`, **D6** | M |

**No bell** (owner, 2026-12-22): the top bar has no notification bell; the "Needs you" alerts stay in the status bar and the phone's Alerts.

### 3. Logs (`10-logs`)

| Slice | What it must look like | Files | Data | Size |
|---|---|---|---|---|
| **L1 The story** | `shots/10-logs.png` bottom left: one sentence per event with its time and icon, in chapters (SETTING UP, THE NIGHT, THE MORNING), LOOK badges on what needed you; "14 of 312 events · the rest under ⋯"; filter segment All, Needs you, Run, Mount, Guiding, Camera (selected in ember: gap 15). | `deepsky/logs/` | **D5** | M |
| **L2 The timeline** | `10-logs` top: seven lanes (Sky and Moon, Night blocks with what is still planned faded, Camera temperature and exposures, Guiding RMS band, Focus, Mount moves with flip and park planned, Needs you), a now line through all. | `deepsky/logs/Timeline.tsx` (new), F2's time axis | `/api/events`, run, `/api/sky/night`, **D1** (RMS band), **D4** (temperature) | M |
| **L3 One event opened** | `10-logs` right: the event's title and badge, the pictures (the left-out frame beside the one before), what it means and what the box did, *Show in Review*, *Events around it*, and the *Show event names (for a bug report)* switch. | `deepsky/logs/` Inspector | **D3**, **D2** | S |

### 4. Equipment drawing (`03`, `04`, `06`, `11` to `16`)

| Slice | What it must look like | Files | Data | Size |
|---|---|---|---|---|
| **E1 The drawing and the built-ins** | The line drawing of `shots/03-equipment.png` (refractor), `04-equipment-sct.png` (SCT), `11-equipment-sct-oag.png` (SCT with OAG), `12-equipment-newton.png` (Newtonian), and the Maksutov tile of `06-optical-setup.png`: one renderer that draws a `skyctl.drawing` JSON in our line style; the four built-ins as JSON files; the **Drawing** field of the optical setup (four tiles, guessed from name and focal ratio, live preview, Drawing size). Red theme: red lines only. No maker's model is built in. | `web/src/deepsky/devices/drawing/` (new), the optical setup form, `crates/server/src/setups.rs` | **D7** (the field; the route can follow in E4) | L |
| **E2 Callouts, the box, Before the night** | `shots/03-equipment.png`: each device a callout on its part (badge, one line, one meter: cooler ring, wheel ring, rotator dial, frames-that-fit bar), **The box** as a device (SD card or drive, "268 fit · plan 210"), the **Before the night** row (Darks and flats, Polar alignment, Autofocus: picture, button, badge; each opens beside the live view), the **Picture / List** switch (List keeps today's rows), the Inspector for one device picture first (cooler ring, temperature since 16:00, **Matches darks**). Running states: `04-equipment-sct.png`. Closes gap 11 and 18. | `devices/Equipment.tsx`, `deepsky.css` | **D4**, the darks' gain, offset and temperature (exist in the masters), space left (exists) | L |
| **E3 Guiding kind in the drawing** | `11-equipment-sct-oag.png` and `06-optical-setup.png`: the optical setup asks *Guiding: Guide scope / Off-axis guider / None*; with an OAG no guide tube is drawn and the guide camera sticks out of the prism housing; the Guider's Inspector says it guides at the main focal length. | E1's renderer, the setup form | the setup's guiding field (D7) | S |
| **E4 Make a drawing of my telescope** | `13-drawing-prompt.png`, `14-drawing-preview.png`, `15-equipment-redcat.png`, `16-equipment-c11-picture.png`: telescope, accessories and an optional picture link; *Copy the prompt*; paste; *Check* with the problems in plain words and *Copy the problems*; the preview and the parts table; *Save the drawing*; *Reset to the built-in drawing*; the `/2` look and the **Picture / Line** switch. The RedCat JSON is a test fixture, not a built-in. | `devices/drawing/`, `crates/server/src/setups.rs` and the validator | **D7** (route and validator) | M |

E1 and E2 touch different files and can run side by side once E1's renderer interface is fixed (E2 can draw callouts on a placeholder tube). E3 and E4 come after E1.

### 5. Review (`09-review`)

| Slice | What it must look like | Files | Data | Size |
|---|---|---|---|---|
| **R1 What the night made** | `shots/09-review.png`: one page per target: the best frame with "Best: frame 61 · HFR 2.0", the light kept tonight per filter against the plan (hatched), every frame as one bar by stars found (autofocus marks, left-out frames amber), the strip first / best / left out / latest, the right column with tonight's targets and calibration (badges) and **Where the files are** (*Download the night*, *Storage settings*). The **folder browser moves to Settings > Storage**. Closes gap 16. | `deepsky/review/`, `web/src/boxsettings/` (Storage) | `/api/run/:id/frames`, **D3**, **D2** (left out), `/api/files/archive` (exists) | M |
| **R2 Goals and Put back** | `09-review`: "All nights, goal 10 h of Ha" with the bar across nights, and **Put back** on a left-out frame. | `deepsky/review/` | **D8**, **D2** (Put back route) | S |

## What can run in parallel

- **At once:** D1, D2, D3, D4, D6 (server only, separate files) and F1.
- **Then, one after the other on the web side:** F2, M1, M2, M3 (after D1), M4 (after D2), M5 (after D3), M6; T1 (after D6); L1 (after D5), L2, L3; E1 (with D7), then E2 beside E3, then E4; R1, R2 (after D8).
- D5, D7 and D8 start whenever a server agent is free; each is needed only by its screen.

## Slice list (one line each)

F1 S, F2 M · M1 S, M2 S, M3 M, M4 M, M5 M, M6 M · T1 M · L1 M, L2 M, L3 S · E1 L, E2 L, E3 S, E4 M · R1 M, R2 S · data D1 S, D2 M, D3 M, D4 S, D5 M, D6 S, D7 M, D8 S.

## The sequencer screens (2026-12-23)

Approved by the owner on 2026-12-23 ("Approved, build it"): [../sequencer/](../sequencer/index.html), with the settings-to-place map and the owner's answers in its [README](../sequencer/README.md). The engine and server work comes first, in its own pull request; then **one** web pull request builds every screen, together with the three planning screens of [../planning/](../planning/README.md) (Targets / Frame / Night, approved the same day):

| Part | Pages | Size |
|---|---|---|
| Targets (list and sky, object card) and Frame (sensor rectangle, centre offset) | `planning/02` to `05` | L |
| Night's target Inspector: filter rows and one editor box, goal hours, the target's Start choice; order by drag (pages `02` and `03` are superseded: nothing of them lives in a map's rail) | `planning/06`, `04` | M |
| Night document, target Advanced, All night step | `04`, `05`, `06` | M |
| Start (Begin) and End with panel flats, sky flats at the zenith and switching the box off; waits on the night strip | `07` | M |
| Focus offsets in Equipment > Focuser | `08` | M |
| Start the night sheet and Check | `09` | M |
| Running edit and run states, the waiting states | `10`, `11` | M |
| iPad portrait and phone | `12`, `13` | S |
