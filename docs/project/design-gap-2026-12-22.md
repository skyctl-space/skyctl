# Design gap, 2026-12-22

What the approved deep-sky language ([docs/project/design/deepsky.md](design/deepsky.md), mockups in `deep-sky/visual/` (approved 2026-12-22, wins where it differs), `deep-sky/cohesion/`, `mockups-deepsky-eaa-2026-12-21/`, `mockups-deepsky-map-2026-12-21/`, `mockups-deepsky-sequence-monitor-2026-12-19/`) draws and the build does not have today. Measured on `origin/main` 28f72975 (0.31.0 candidate), simulators, Deep sky mode, 1180 x 820, no plan and no devices connected (so running states were judged from the code). Size: **S** a day or less, **M** a few days, **L** a week or more. A pull request that closes an item deletes its line.

**Re-checked 2026-12-23** against `main` after the Monitor (#1078), top bar, Logs (#1082), Equipment (#1083), Review (#1081) and the two Inspectors (#1089) were merged, on the simulators at 1180 x 820 and from the code. **Closed since the list was made:** the Monitor's Tonight card, guiding graph, Sky and focus card, filmstrip and Focus assist (the former V1 to V5); Review's goals across nights and Put back (V9, what is left is in item 16); the target number and colour on the Monitor chip and the run bar; the run bar's progress bar; the space chip naming the SD card; the Focuser's Ready badge; the Focuser and Guide camera Inspectors; the Settings Box row following the box mode (D9); the red night theme for the night strip and the target discs (19, what is left is item 2).

**Closed on 2026-12-23** (the small items): 13 px button text in the deep-sky shell (1; the run bar's 44 px height is left with the run bar, item 6); the night strip on the phone's Glance (3); the status bar's guiding, Moon, free space, clock and box (8: as `cohesion/01-monitor` draws it; `visual/07-monitor` draws only the sentence and the version); the Equipment list's badges, the tiles' *Start*, greyed during a run, and Connect buttons without driver names (11).

## 1. Approved but missing in the build

| # | Element | Approved (picture) | Built today | Size |
|---|---|---|---|---|
| 2 | Target number and colour on the map | every target has its number and its colour in the map marker (`00-language`, `03-plan`) | numbered in the label; **needs skyview**: its markers (beta.8 and `main`) are coloured by state only, so a marker needs a colour field there, a release and a pin bump before the app can pass one | S |
| 6 | Run bar content | badge, two-line sentence (now, next), progress bar, Pause, Skip target, menu, Stop motion (`11-run`) | progress bar and target disc built; the second line says only when the run ends, not what is next; *Skip target* is in *More*; a *Details* button that is not drawn | S |
| 9 | Monitor, left over | *Pause guiding*; the card titled *Focuser* in Focus assist | no pause route (*Stop guiding*); the card is titled *Focus*; the Live stack keeps its own chips | S |
| 11a | Inspector, left over | the Focuser's *Next: autofocus when ... or at ...* line; *Pause guiding* (`visual/04`, `11`) | not built: the box does not say when the next autofocus is (server data missing) and the guider has no pause; the autofocus curve is only of runs since the box started | S |
| 12 | One row component | 44 px row: number/icon, name, one detail line, badge or action, menu (`00-language`) | separate row styles per page (`.eq-row`, `.tn-targets`, `.ds-log-row`); several badge classes (`.badge`, `.runbar-badge`, `.eq-badge`) | M Done 2026-12-30: one `Badge` component (`web/src/components/Badge.tsx`, owner's decision) for the version, update, warm-up, run bar, Equipment and guiding badges; the plain `.badge` spans share its CSS. |
| 16 | Review, left over | autofocus marks on the plot, a picture stretched in colour where the camera has it, a field to set a goal (`visual/09-review`) | no autofocus marks; the picture is made from the frame as saved; a goal is set only through the API | S |
| 17 | EAA guest page `#show` | big type, facts, one vs all, QR (EAA E2) | not built | L |
| 20 | Targets / Frame / Night and the sequencer as drawn on 2026-12-23 | three screens ([deep-sky/planning/](deep-sky/planning/README.md)) and every sequencer setting in its one place on Night, rows that select with one editor box, focus offsets, Start the night sheet and Check, the run states ([deep-sky/sequencer/](deep-sky/sequencer/README.md), its pages `02` and `03` superseded) | Plan and Frame are one map component with a tabbed rail; Sequence has the old block form | L |

## 2. Where the two products drift (questions for the owner)

The owner's decision of 2026-12-22: one palette, separate UI guidelines. These are the places where the same thing is drawn or named differently today. Each has a recommendation; **the ones marked Q need a choice**.

| # | Same thing | Solar and planetary | Deep sky | Recommendation | Size |
|---|---|---|---|---|---|
| D1 | Base type | 16 px body, 48 px `--tap` (phone first) | 13 px (built), 32/36 px controls (density B) | Keep both: different devices | none |
| D2 | Stop the mount | **STOP**, filled danger | **Stop motion**, outlined | **Q:** one word for both? Recommend keeping both words (solar STOP is the hold-to-slew pad's word), but one look: both filled in red theme already | S |
| D3 | State marks | `ToneIcon` shapes and tab marks | uppercase `.badge` words | Keep both (a phone tab bar has no room for words); share the colour mapping (already the same tokens) | none |
| D4 | Status bar and card words | "Ready to record" | the run sentence | Keep separate. Still solar words in Deep sky mode: the phone's Run state badge says *A recording is running* (the status bar says the run sentence); change it to *run* words | S |
| D5 | Confirming a move | inline `.confirm` block with red border | Go there now asks in the map card; run actions ask in the run bar menu | **Q:** use one confirmation component on both sides? Recommend yes (`.confirm`), drawn per guide | M |
| D6 | Cards | floating `PictureCard` with a left strip | docked `.pf` cards with a 36 px header | Keep separate (phone vs tablet); do not mix inside one product | none |
| D7 | Header | name, Online, camera; ? Files theme gear Hide controls | rig name, night clock, a chip only when not normal, ? theme gear (no bell) | none: the two headers differ on purpose | S |
| D10 | Sky map | Sky sheet (`#sky`) | the map component (ADR 0084) | Keep separate (decided 2026-12-21); share the skyview component's colours | none |

## 3. Built without a drawing (for the owner to approve or redraw)

From the first real night's findings (2026-12-22), in the shell's existing tokens and classes:

- Camera Inspector and the dark's step: an amber line with a triangle, *Gain and offset were not set under Deep sky*, with the link button *Keep for Deep sky*.
- Darks and flats, taking a dark: a **Dark exposure** list and a line with the gain and offset the dark is taken with.
