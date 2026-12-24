# Deep sky: mosaic (approved 2026-12-23)

The owner approved these screens on 2026-12-23. Mosaic is in the first deep-sky release. Static, self-contained HTML: iPad landscape 1180 x 820 and laptop 1440 x 900, night and strict red; the phone shows status only. Built on the approved pages (`../visual/lib.py`, and the sequencer and planning helpers). Open `index.html`; pictures in `shots/` (`-red` for the red theme). A dashed ember outline (button at the foot of a page) marks what is new. **The site, the night, every number and every time are invented** (the objects are real: Heart and Soul, Rosette). The server side is [server-design.md](server-design.md) and [ADR 0092](../../../adr/0092-a-mosaic-is-one-target-with-panels.md).

## The idea

**A mosaic is a way of framing one target, not a new screen.** Frame already draws the sky around the target with your sensor on it; a mosaic draws **the panels** there instead: their true shape (at Dec +61 degrees the outer ones fan a little), the overlap as a darker tint, the order as a dashed path, P1 to P6 on them. You drag the mosaic, turn it by one knob, tap a panel to leave it out. The Framing card gets *One frame / Mosaic*, Columns, Rows, Overlap and Order, and one sentence that says what it costs. Then **the mosaic is one target everywhere else**, its panels a small grid and a cut bar: Night (one row, the strip cut into panels, an Inspector block *Panels* with *Visit* and *Goal per panel*), Monitor (a "P4 of 6" chip beside the target chip; the grid inside Tonight; *Skip panel* in the run bar), the phone (the same grid, read only), Review (each panel's best frame drawn where it sits, not stitched; light kept per panel; tap a panel for its frames), Logs (the block lane cut like the strip). Exposures are the target's, taken on every panel; Night stays the only editor of exposures, Frame the only editor of framing.

**Flip and rotator:** one camera angle for all panels, so the rotator turns once at the start of the target and never between panels. A frame turned by 180 degrees covers the same sky, so the flip only re-centres the panel it falls in. Re-centre and *Go back to the plan* aim at the current panel too.

## Decisions (owner, 2026-12-23)

1. The screens of pages 01 to 04 are approved.
2. **The visit order is configurable per target**: panel after panel (the default), or a round on each panel.
3. **One camera angle for all panels.** A per-panel angle that keeps them square is not in the first release.

The Guiding Assistant and Dec correction pages of the same proposal are **not approved** and are not part of this folder.

## Pages

| Page | What it shows |
|---|---|
| `01-frame-mosaic` | Frame with a 3 x 2 mosaic on the sky (and red); a panel tapped and left out; laptop: the last solve's angle and the overlap it leaves |
| `02-night-mosaic` | Night: the mosaic as one target row, the strip cut into panels, the Inspector's Panels grid, Visit, Goal per panel |
| `03-run-mosaic` | Monitor at P4 of 6 just after the flip (and red); phone Glance and Run |
| `04-review-mosaic` | Review: the layout of each panel's best frame, light per panel, P4's frames |

## Rules kept

One place per setting (framing in Frame, exposures in Night). One state said once (the run bar keeps Running; the panel is a parameter of its sentence). The word beside the colour (a panel is a number, never a new colour; the five target colours stay for targets; left out is dashed and says so). One primary per region (*Use this framing* is plain). *Go there now* asks. Raw data is the product (Review's layout is a display, never a stitched file). The server decides every aim (ADR 0070).

## Built (2026-12-23)

Pictures of the built screens at 1180 x 820 and on a phone, on the simulators (the sky picture behind Frame needs WebGL, which the test browser lacks, hence its notice): [`../built-mosaic-2026-12-23/`](../built-mosaic-2026-12-23/). Where they differ from the mockups:

* Frame: *Use this framing* and *Go there now* are stacked, as on the built one-frame screen; the angle field has its label above; the chip for a camera at another angle names the two angles, not the overlap left (the box cannot say the overlap of a camera turned against the mosaic). The heading says the panel size only, not the optics.
* Frame: *Last solve* reads as for one frame (not "from P1's centre"); the offset fields are not shown for a mosaic (drag, or the arrow keys on a panel).
* Night: the Inspector keeps the built filter editor, so the Panels block is below it; the goal per panel is in the Panels block, for the chosen filter.
* Monitor: the run bar keeps its built buttons (*Pause run*, *Details*, *More*); no "P4 34" mark in the filmstrip and no "re-centred" chip.
* Phone: the Glance keeps its built cards, with the grid line, *Skip panel* beside *Pause run* and *Abort*; the grid is on Run above the night.
* Review: the folders listed are those of the frames on the drive.
* Logs: the night lane is cut into panels like the strip (taken and planned blocks); built after the other screens (#1140).

## Not checked

A real iPad or Safari; long translations; a list view of panels for a person who prefers numbers; a mosaic larger than 3 x 2 on screen.

## Files

`gen.py` writes the pages (it reads the helpers of `..`), `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs`), `server-design.md` is the data model, API and safety note.
