# Built: every scope's night together, against mockups 12 to 14

What [the first Manage build](../built-fleet-manage-2026-12-23/README.md) left out. Screens from the browser test (`web/e2e/fleet.spec.ts`, three simulator servers: this box, one with Manage, one only watched), at 1180 x 820; Night side by side at 1280 x 800. Only with another scope to show (the flag was removed 2026-12-31); a single box is drawn as before. No new route. Simulators only.

| Mockup | Built |
|---|---|
| [12](../multiscope/shots/12-one-targets-1.png) | ![targets](views-targets.png) ![menu](views-add-menu.png) |
| [13](../multiscope/shots/13-one-night-2.png) | ![nights](views-nights.png) ![inspector](views-nights-inspector.png) |
| [14](../multiscope/shots/14-one-monitor-1.png) | ![monitor](views-monitor.png) |

## Differences (open, for the owner)

*Updated 2026-12-31: the Targets heading and ranking line, the other lanes' own dark hours, the iPad Add row, the hour labels, progress bars and Moon waits of the other night pane, the saved revision, and the Monitor strip's marks and More are built ([built-fleet-2026-12-31](../built-fleet-2026-12-31/README.md)); what is left of each item below is said there.*

* **Targets (12)**: no "for C11" heading and no "ranked from dome-nuc's site and field" line; the other lanes' free time is counted over this page's dark hours; on an iPad the card's *Add* row wraps and *Undo* is on its own line.
* **Add to the other night**: a custom object of yours cannot be added (it is kept on one box; no route copies it); refused by the other box's own sentence while its plan runs.
* **Night side by side (13)**: only the selected scope's pane is edited, the Inspector opening over it. The other pane is read only (no drag, no progress bars, no Moon waits on the strip) with **Change _name_'s night**, which makes it the page's scope. The strip of the other pane has no hour labels. No plan picker or Undo toolbar while side by side; no "saved, revision" text; no *One / Side by side* segmented control (the existing chip in the top bar). Laptop width and up only.
* **Monitor strip (14)**: no marks for flips, warnings or filters on the bars; a watched box shows its run as one bar; no line for a solar box ("parked"). Panes still have no *More*, and *Stop motion* and the run bar are as in the first build.
