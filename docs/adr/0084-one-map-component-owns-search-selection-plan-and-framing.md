# 0084. One map component owns search, selection, plan and framing

- Status: Accepted (the owner approved layout A on 2026-12-21: "Your layout A is great, proceed"). Built: slices S1 to S6 are on main, S7 is left as a note.
- Date: 2026-12-21
- Related: [0022](0022-fixed-view-and-overlay-chips.md), [0073](0073-the-deep-sky-ui-is-designed-in-docs-before-it-is-built.md), [0070](0070-go-to-a-coordinate-the-server-is-the-authority.md), [0072](0072-the-sky-pack-and-the-sky-pool.md)
- **Amended 2026-12-23** by the addendum at the end: Targets / Frame / Night
- Design: [map-component.md](../project/deep-sky/map-component.md); amends the statements in [sky-map.md](../project/deep-sky/sky-map.md) and [plan-workspace.md](../project/deep-sky/plan-workspace.md) that the Sky sheet stays on the deep-sky screen until Q7, and that *Add from search* or the toolbar *Search* open it

## Context

On the deep-sky screen the sky is in two places: the big map panel (`ds.framing`, Plan, Frame and Sequence) has no search, and *Add from search*, *Find a target* and the Mount panel's sky row open the Sky sheet, a modal with a second, smaller map, while the big map empties itself underneath. The sheet exists for the solar and planetary screens (phone first, a full-screen sheet over a fixed page); on deep sky it was a stopgap. The object's card, the plan and the framing numbers were three more panels in the right column (`ds.target_card`, `ds.plan_targets`, and `ds.framing_numbers`, not yet built), so one task (find, look, add, frame) crossed four places. The owner asked for the search on the map and for the cards inside the big panel, and chose, from three layouts, a rail inside the panel.

## Decision

1. **The map panel `ds.framing` is one self-contained component** that owns the map, the search with its chips (*Searched before*, *My lists*, *Tonight's best*, *Solar system*) and a **rail with three tabs: Target, Plan, Frame**. The search is on the map; `/` focuses it. *Add to list* moves to the target card's menu.
2. **It lays itself out by its own width**: a docked 344 px rail at a panel width of 880 px or more (the map keeps at least 536 px), otherwise a bottom sheet **inside the panel** (peek, half, full). It never leaves the panel and never resizes the map once laid out; the sheet's height is the map's `covered`.
3. **View profiles** (`views.ts`) say which parts show: Plan has the search and all three tabs; Frame has the search and opens on Frame; Sequence and the later Monitor locator have no rail; a phone is read only (Target and Plan, under More > Plan).
4. **The Sky sheet is removed from the deep-sky screens.** `#sky` and `#sky/<id>` redirect to `#/plan`. It is unchanged on the solar and planetary screens. The toolbar *Search* item and the Mount panel's *Search the sky* row go.
5. **Three panel ids are retired and never reused**: `ds.target_card`, `ds.plan_targets`, `ds.framing_numbers`. Their bodies move into the tabs; a saved layout that names one is repaired by the shell.
6. **Looking never changes anything, and the server decides.** The component sends no move of its own: *Go there now* asks inline and goes through the existing coordinate Go to, where the server resolves the id, applies the Sun guard and refuses what it must (ADR 0070 R1 to R7). Adding to a plan or using a target is an explicit button with *Undo*.

The dimensions (880 and 344 px), the hidden workspace column behind a *Column* button on an iPad in landscape, removing the Mount row, mosaic later, the quick + on results and the read-only phone Target tab were proposed with layout A and **accepted by the owner on 2026-12-21** (all seven); the decision above does not depend on their exact values.

## Alternatives considered

- **B, floating cards that can dock in the map** — the most code (a small window manager) for the most hidden sky, and overlap rules per size.
- **C, one contextual card floating in the map** — less code, but the card always hides sky and the plan and the card are never seen together; it is the runner-up and becomes the phone's sheet anyway.
- **A search in the toolbar, the sheet kept** (the earlier design) — a second map and a second card for the same object.
- **Map only in Plan** with floating cards — not chosen by the owner.

## Consequences

- A panel that absorbs three others is a new pattern (shell.md: "a new pattern needs an ADR first"); this is that ADR. The panels keep their bodies, which are moved, not rewritten, and their tests move with them.
- ADR 0022 holds: the rail never resizes the map; the search, results, peek and sheet lie over it.
- The deep-sky user loses the sheet's solar-first home; the solar sheet and its specs stay. The browser tests that open `#sky` on the deep-sky screen move to the new search; the tour is the solar screen's and is unaffected.
- On an iPad in landscape the workspace column starts hidden so the rail can dock (accepted 2026-12-21).
- Web only; no route and no engine file changes (ADR 0068 window is respected). The work is seven slices, S1 to S7, in [map-component.md](../project/deep-sky/map-component.md), each updating panels.md in the same pull request (ADR 0073).

## Addendum, 2026-12-23: no sky map on a phone

The owner decided that the deep-sky phone is status and rescue only: the map (at 390 px about 230 px tall, its controls on top of each other) is not drawn on a phone and More does not list it. A `#sky` link on a phone lands on the status page with one line saying the map is on a tablet or a laptop. This replaces "a phone reads Target, Plan and the Inspector" above; the plan stays readable under More > Sequence and in Tonight.

## Addendum, 2026-12-23: Plan and Frame split by job; the component loses its rail

The owner: *"I was confused between the plan and the framing screen, they both allow me to add to the plan and present me a big skymap."* The fault was in this decision, not in the build: Plan and Frame were the same component with the same search and rail. He approved three screens ([deep-sky/planning/](../project/deep-sky/planning/README.md)):

1. **The rail reads Targets / Frame / Night** (was Plan / Frame / Sequence). The order and the other items do not change.
2. **Targets** answers *what can I shoot tonight*: the candidates on tonight's time axis (**List**, the default) or the sky map (**Sky**), remembered per device, with one object card. No rail tabs, no workspace column.
3. **Frame** answers *how does my camera sit on it*: one target of the night at a time, a picture of the sky around it with the sensor drawn on it, which can be dragged and turned. No search. The plan keeps the centre's offset next to the sky angle (a new field of the plan's framing, checked by the server).
4. **Night** is the sequencer page and the **only** editor of exposures, goals, starts, waits, Start, End and All night.
5. The whole-sky map is drawn in one place only: Targets, Sky.

This **supersedes** points 1 to 3 above where they say the component has a rail with the tabs Target, Plan and Frame, that it lays out a docked rail or a sheet, and that Sequence or Frame use it; point 5's three panel ids stay retired. The component keeps its map, search, chips, layers, markers and *Go there now* (point 6 is unchanged, [ADR 0070](0070-go-to-a-coordinate-the-server-is-the-authority.md) holds). Old links keep working: `#/plan` opens Targets, `#/sequence` opens Night, `#sky` and `#sky/<id>` open Targets (on a phone the status page, as the addendum above says; the plan is read there under More > Night).
