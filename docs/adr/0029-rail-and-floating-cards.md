# 29. A rail beside the picture and cards that float on a stage

Amended by [ADR 0078](0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md) (2026-12-18): the tabs lead with the operational controls of their step, and a fixed vitals strip lies on the picture; the rail, the cards and the rest of this decision stand.

Date: 2026-12-04. Status: accepted for trial (simulator and browser tests pass; not yet tried by the owner on a phone or with a real mount or focuser). Replaces the placement parts of [ADR 0028](0028-controls-on-the-picture.md); the proposal is [proposal-side-rail.md](../project/proposal-side-rail.md).

## Context

With chips, widgets, warnings and cards on it, the picture was crowded, and a card sat on the target while you slewed to it. The owner asked for a rail at the left, outside the picture, always there, and for cards that are not limited to the picture box.

## Decision

1. **A rail at the left of the picture, on every tab**, 72 px wide: Slew, Solve (Moon, Planet and Other profiles), Go to, Focus, Zoom in and out, Stretch, Prominence, Overlays, Region, Display, Widgets (there is no Tools menu). Words under the icons when the picture's slot is at least 440 px high, icons alone below that. An icon that does not apply stays, greyed (`aria-disabled`), and says why when touched: Go to without a mount, Focus without a focuser (ZWO EAF), Slew when parked. When the rail is taller than its room it scrolls, with an arrow at the edge.
2. **Panels are cards on a stage.** The stage is the picture's slot beside the rail, larger than the picture whenever the frame's shape leaves room; the tab panel, the tab bar, the Start strip and the status line are outside it and never covered. A card is dragged by its header, kept inside the stage (and pulled back when the window changes), remembers its place, collapses to its header (which keeps STOP) and closes with Close, Escape or its rail icon.
3. **A compact form** below 360 px of stage height (a phone in portrait): the explanations go, the buttons stay 44 px.
4. One card at a time, as in 0028.
5. The Slew, Plate solve and Go to chips are gone from the picture; the Go to icon shows the distance left as a badge.
6. **Every overlay is on the stage**: the widgets (status, histogram, mount position, guiding, long exposure progress and the others) and the Widgets list, which is a card now. One **Overlay opacity** (25 to 100 %, default 80 %) applies to the widgets and to every card; it is set in the Widgets card.
7. **Hide controls frees the whole screen** above the status line for the cards and widgets (the stage is then the full window).

## Alternatives considered

- Docking panels in the tab panel's place: hides the tab's controls while a pad is open; the owner chose floating cards.
- A taller stage on a phone by shrinking the tab panel: the compact form is enough.

## Consequences

- The picture loses 72 px of width on a phone; a 4:3 or square frame keeps its size because the picture is height-limited there.
- Anything new that is a panel on the picture is a card (`PictureCard`) with a rail icon; the browser tests check dragging, bounds, the panel staying on top and the rail's scroll arrow.
