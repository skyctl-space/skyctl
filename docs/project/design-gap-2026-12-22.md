# Design gap, 2026-12-22

What the approved deep-sky language ([docs/project/design/deepsky.md](design/deepsky.md), mockups in `deep-sky/visual/` (approved 2026-12-22, wins where it differs), `deep-sky/cohesion/`, `mockups-deepsky-eaa-2026-12-21/`, `mockups-deepsky-map-2026-12-21/`, `mockups-deepsky-sequence-monitor-2026-12-19/`) draws and the build does not have today. Measured on `origin/main` 28f72975 (0.31.0 candidate), simulators, Deep sky mode, 1180 x 820, no plan and no devices connected (so running states were judged from the code). Size: **S** a day or less, **M** a few days, **L** a week or more. A pull request that closes an item deletes its line.

## 1. Approved but missing in the build

| # | Element | Approved (picture) | Built today | Size |
|---|---|---|---|---|
| 1 | Body type size | 13 px body, 13.5 px card titles, 12 px detail (`00-language`) | the shell sets 13 px on `.ds`, but buttons, Equipment rows and Inspector text compute to 15.2 px (a solar rule of `styles.css` wins) and the run bar's buttons are 44 px tall: about 17 % larger than drawn, so fewer things fit and the cards look heavier | S |
| 2 | Target number and colour | every target has its number and its colour in the map marker, night strip, card, row and chip (`00-language`, `03-plan`) | the disc and the five colours are built in Plan and Sequence (F1); missing: map markers (the map component takes no colour), the Monitor target chip and the run bar | S |
| 3 | Night strip as one component | gradient dark to dawn, coloured numbered bars, flip mark, now line, Moon line; in Plan, Sequence, Monitor's Run card and the phone (`00-language`, `01-monitor`) | built in Plan only (`.tn-*`), ember-outlined bars, no gradient; absent from Monitor, Sequence and phone | M |
| 4 | Graph with one big number | Guiding: graph + 24 px "0.62″ RMS" + detail + two buttons; Image history: HFR line with autofocus mark; cooler last hour (`12-guiding`, `01-monitor`, `08-equipment`) | Guiding is a facts list with no graph; Image history has the line but no number; no cooler graph | M |
| 5 | Guiding card states | four states, same size, one badge, one sentence, at most two buttons (Locked, Learning, Star lost, Off) (`12-guiding`) | one layout with greyed Start guiding and Calibrate; badge words differ | S |
| 6 | Run bar content | badge, two-line sentence (now, next), progress bar, Pause, Skip target, menu, Stop motion (`11-run`) | badge, one sentence, Start the night, Stop motion; no progress, no second line | S |
| 7 | Monitor's report card | the 2026-12-22 picture answers it: no Run card, a **Tonight** card (V1, slice M2) | the "Run state" card was retired (PR #1053); target, frames and end time are chips on the picture, the rest is behind the run bar's Details | S |
| 8 | Status bar | run sentence · guiding · Moon · free space · clock · box · version (`01-monitor`) | "No camera open" and the version | S |
| 9 | Picture modes, rest | mockup `01-monitor`: the test bar reads "Test 5 s · Take one · Loop · Not saved"; the switch and the target chip on one row | switch, test bar, run chips and the round stretch button are built; no **Loop**, a "Take N frames" field in the bar, the target chip without number disc, colour or common name, chips at the right | S |
| 10 | Top bar | rig name over camera · mount, night clock, a chip only when Online / In control / the mode are not normal, help, theme, gear (`visual/02-topbar`; replaces the scope chip and link of `00-language`). No bell (owner, 2026-12-22) | box name over the mode, Online, In control, no bell (slice T1) | M |
| 11 | Equipment rows | the drawing with callouts, The box, Before the night, Inspector picture first (`visual/03-equipment`, slices E1 to E3); behind Picture / List the rows keep: badge per row (CONNECTED, IN USE, TO DO, 1 MISSING), one detail line, no driver names (`08-equipment`) | "○ Not connected" text instead of a badge; the Inspector's buttons are driver names ("Connect Simulated solar camera [simulator]") and a solar profile picker shows | M |
| 12 | One row component | 44 px row: number/icon, name, one detail line, badge or action, menu (`00-language`) | separate row styles per page (`.eq-row`, `.tn-targets`, `.ds-log-row`); four badge classes (`.badge`, `.runbar-badge`, `.eq-badge`, `.run-badge`) | M |
| 13 | Map rail tabs | underlined tabs Target, Plan, Frame (map M8) | boxed buttons, and a fourth tab (Inspector) | S |
| 14 | Plan toolbar | plan name, night, "▲ 1 warning" (the Check pop-over), Column (`03-plan`) | "No plan yet ▾", "Dry run", Column; "Add from search" (rule 1: "Add to the night") | S |
| 15 | Logs | timeline in seven lanes, the story in sentences, one event opened (`visual/10-logs`, slices L1 to L3; replaces `13-logs`) | filter segment draws its selected item white, not ember; right column is Mount commands, not an Inspector | S |
| 16 | Review | what the night made, per target; the folder browser moves to Settings > Storage (`visual/09-review`, slices R1, R2; replaces `10-review`) | a viewer and a folder library (no frames on the simulator) | M |
| 17 | EAA guest page `#show` | big type, facts, one vs all, QR (EAA E2) | not built | L |
| 18 | Telescope / optics drawing | the drawing on Equipment with callouts, and *Make a drawing of my telescope* (`visual/03`, `06`, `11` to `16`; [ADR 0091](../adr/0091-a-user-made-telescope-drawing-is-validated-json-per-optical-setup.md); slices E2, E3, E4) | built: the renderer, the four built-ins, the Drawing field and preview of the optical setup form, the Guiding question and the off-axis guider's focal length, the server's field, routes and validator | M |
| 19 | Red night on deep sky | target colours collapse to red with the number; the night strip's gradient becomes the ground (`01-monitor-red`) | depends on 2 and 3 | S |

## 2. Where the two products drift (questions for the owner)

The owner's decision of 2026-12-22: one palette, separate UI guidelines. These are the places where the same thing is drawn or named differently today. Each has a recommendation; **the ones marked Q need a choice**.

| # | Same thing | Solar and planetary | Deep sky | Recommendation | Size |
|---|---|---|---|---|---|
| D1 | Base type | 16 px body, 48 px `--tap` (phone first) | drawn 13 px, 32/36 px controls (density B) | Keep both: different devices. Scope the solar 0.95rem control rule so `.ds` keeps its 13 px (gap 1) | S |
| D2 | Stop the mount | **STOP**, filled danger | **Stop motion**, outlined | **Q:** one word for both? Recommend keeping both words (solar STOP is the hold-to-slew pad's word), but one look: both filled in red theme already | S |
| D3 | State marks | `ToneIcon` shapes and tab marks | uppercase `.badge` words | Keep both (a phone tab bar has no room for words); share the colour mapping (already the same tokens) | none |
| D4 | Status bar idle text | "Ready to record" | the run sentence | Keep separate; check `messages.ts` never sends a solar phrase in Deep sky mode (it still does: built Equipment shows a solar profile line) | S |
| D5 | Confirming a move | inline `.confirm` block with red border | Go there now asks in the map card; run actions ask in the run bar menu | **Q:** use one confirmation component on both sides? Recommend yes (`.confirm`), drawn per guide | M |
| D6 | Cards | floating `PictureCard` with a left strip | docked `.pf` cards with a 36 px header | Keep separate (phone vs tablet); do not mix inside one product | none |
| D7 | Header | name, Online, camera; ? Files theme gear Hide controls | scope chip, link dot, bell, theme, ? gear | **Q:** should the solar header get the bell (Alerts) too? Recommend later, after deep sky's bell is built | S |
| D8 | Segmented "selected" | ember fill | ember fill in `.seg`; Logs filter white | Fix Logs to ember (gap 15) | S |
| D9 | Settings modal | shared | shared, but Box row may say "Solar and planetary" in Deep sky mode (cohesion page 14) | Settings reads the box mode for its words | S |
| D10 | Sky map | Sky sheet (`#sky`) | the map component (ADR 0084) | Keep separate (decided 2026-12-21); share the skyview component's colours | none |

## 3. Added by the approved visual design of 2026-12-22

New elements of `deep-sky/visual/` that no earlier mockup drew. Slices and the server data each needs: [deep-sky/visual/build-plan.md](deep-sky/visual/build-plan.md).

| # | Element | Approved (picture) | Built today | Slice | Size |
|---|---|---|---|---|---|
| V1 | Monitor's Tonight card | night strip, *Next*, *Then* (`visual/07-monitor`); answers item 7: no report card, this card | none (the Run state card is retired by PR #1053) | M2 | S |
| V2 | Guiding card as a graph | RA / Dec over 10 min, bullseye, RMS big, *Pause guiding*, *Dither now* (`visual/07-monitor`) | facts list (item 4) | M3, needs data D1 | M |
| V3 | Sky and focus card | HFR line over star bars, autofocus marks, cloud, frames left out (`visual/07-monitor`) | Image history line (item 4) | M4, needs D2 | M |
| V4 | Filmstrip | last frames with quality bars (`visual/07-monitor`) | none | M5, needs D3 | M |
| V5 | Focus assist as drawn | star profile, focus score, Focuser, Take frames, Tonight (`visual/08-monitor-focus`) | a column under the switch (PR #1053, difference 6) | M6 | M |
| V6 | Night clock in the top bar | (`visual/02-topbar`) | none | T1 | in item 10 |
| V7 | The box as a device, Before the night, Matches darks | (`visual/03-equipment`) | Tasks rows; no darks match | E2, needs D4 | in item 11 |
| V8 | Make a drawing of my telescope | prompt, paste, Check, preview, Save, Reset; Picture / Line (`visual/13` to `16`) | none | E4, needs D7 | M |
| V9 | Review goals across nights and Put back | (`visual/09-review`) | none | R2, needs D2, D8 | S |

## 4. Built without a drawing (for the owner to approve or redraw)

From the first real night's findings (2026-12-22), in the shell's existing tokens and classes:

- Camera Inspector and the dark's step: an amber line with a triangle, *Gain and offset were not set under Deep sky*, with the link button *Keep for Deep sky*.
- Darks and flats, taking a dark: a **Dark exposure** list and a line with the gain and offset the dark is taken with.
