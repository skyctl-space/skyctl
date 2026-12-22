# The map component: one panel for search, selection, plan and framing

**Status: designed, not built.** The owner approved **layout A** on 2026-12-21 ("Your layout A is great, proceed") after reviewing the mockups. The decision is [ADR 0084](../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md). The review that led to it (the inventory, the three layouts, the flows) was written on 2026-12-21 and is kept locally with its mockups, as the other deep-sky mockups are: `docs/project/deep-sky-map-review-2026-12-21.md` and `docs/project/mockups-deepsky-map-2026-12-21/` (layout A is `08-component-laptop.html`, `09-component-ipad.html` and `10-component-phone.html`; the runner-up C is `11-alt-contextual.html`). They are not committed, like the other `mockups-deepsky-*` folders. This file is what to build; [sky-map.md](sky-map.md) is the map itself.

## What the owner decided (2026-12-21)

* **The search is on the map**; `/` focuses it. No toolbar Search.
* **The Sky sheet is removed from the deep-sky screens.** `#sky` and `#sky/<id>` go to `#/plan` (the search focused, or the object selected). The sheet is unchanged on the solar and planetary screens.
* *Searched before*, *My lists* and *Solar system* become **chips under the search field**; *Add to list* moves to the target card's menu.
* **Layout A:** the map panel `ds.framing` is **one self-contained component** that owns the map, the search with its chips and a **rail with three tabs: Target, Plan, Frame**.

## Defaults proposed with layout A: accepted 2026-12-21

The owner first answered only "layout A is great, proceed". These came with it as proposals, and on 2026-12-21 (evening) he **accepted all seven**:

1. The rail docks at a panel width of **880 px** with the rail **344 px** wide (the map keeps at least 536 px).
2. The Mount panel's **Search the sky** row is removed (Frame's map has the search).
3. On an **iPad in landscape** the workspace's own column (Tonight, Planner, Saved targets, Projects) starts hidden behind a **Column** button, so the rail can dock.
4. **Sequence and the Monitor locator have no rail** (Sequence's side panel already holds the plan).
5. **Mosaic later** (it needs a skyview grid of frames); the Frame tab shows it as *Coming soon*.
6. Keep the quick **+ (Add to plan)** on search results, with the acknowledgement and *Undo* (10 s).
7. The **phone's Target tab is read only, without Add to plan** (the phone shows status, owner 2026-12-17).

## The component

One component (working name `SkyMapPanel`, in `web/src/deepsky/`), drawn by `ds.framing` in every workspace and on every device. It owns:

* the map, its Layers, time bar, zoom and re-centre (`SkyMapView`, unchanged);
* **the search** on the map: a field at the top left, the result list under it, the chips *Searched before*, *My lists*, *Tonight's best* and *Solar system*, one `SkySearch` component shared with the solar sheet;
* **the Target tab**: the selected object's card (today's `ds.target_card` body): tonight's curve, the facts, *Add to plan*, *Use as target*, *Frame*, *Go there now* (asks), and *Add to list* and *Search on AstroBin* in its menu; for a plan target its blocks, angle, *Edit in Sequence* and *Remove from plan*;
* **the Plan tab**: today's `ds.plan_targets` body (the numbered targets, times, blocks, the row menu with Undo, U7's run edits, *Find a target*, which focuses the search). The plan picker stays in the workspace toolbar;
* **the Frame tab**: the planned `ds.framing_numbers` (angle steppers, *Along the object*, nudge pad and step, mosaic later, *Use this framing for target n* with Undo, *Go there now* with an inline confirmation). The frame drag is the twin of its number fields and keeps the *Move frame* lock (decided Q11 of sky-map.md).

The right column then holds no map-specific card. In Plan it keeps Tonight, Target planner, Saved targets and Projects; in Frame, Last solve, Mount and Rotator. Each still writes the workspace's selection and the component shows it (a row selects; the map shows it).

## The width rule

The component lays itself out by **its own width**, never by the device's size class (which is why it is reusable):

* **Docked rail** when the panel is at least **880 px** wide: the map on the left (at least 536 px), a 344 px rail on the right with the three tabs. A laptop at 1440 with the column open has a panel of about 1000 px.
* **A bottom sheet inside the panel** below 880 px (an iPad in portrait, about 690 px; a phone): the same three tabs, in three heights, **peek** (64 px, one line), **half** and **full** of the panel. It never leaves the panel. `covered` (the part of the map the sheet hides) is its height, so *centre* lands in the part that shows.
* The map is never resized by the rail or the sheet once laid out (ADR 0022); the search, the results, the peek and the chips lie over it, and only the results list scrolls inside itself.
* A selection opens the Target tab; a plan row selects and stays on the Plan tab.

## View profiles (`web/src/sky/views.ts`)

| Profile | Search | Tabs | Opens on | Notes |
|---|---|---|---|---|
| `plan` | yes | Target, Plan, Frame | Target when something is selected, else Plan | the full editing set |
| `frame` | yes | Frame, Target, Plan | Frame | the frame drag waits for the Frame tab's number fields |
| `pick` | no | none (no rail) | | **K6 (2026-12-22):** the picker Sequence opens over the Night from *Add target*, or from *Choose on the map...* in a target's card of the Night and in the Inspector (S7: the same picker, its button then reads *Use this object* and replaces only the OBJECT of that target, keeping its filters, exposures and rules, through `POST /api/plans/{id}/targets` with `mode: replace`, which the box resolves like an add; greyed under the K5a rule): the map and its search (no quick +), a tap or a result only chooses (the bar names it), *Add to the plan* hands the id back and closes, *Cancel* closes; the Night adds it through `useObject(.., 'add')` (the box resolves the id, ADR 0070). The `sequence` profile is retired |
| `locator` (Monitor, later) | no | none | | read only, small: the crosshair, the running and next targets |
| phone (`plan` or `frame`, read only) | yes | Target, Plan, no control that changes anything | Target or Plan | under More > Plan; one sentence: plans and framing are edited on an iPad or a laptop |

## Principles that hold

One map, one search, one selection per workspace. Looking never changes anything: a search, a tap, a hover or a fly changes no plan and moves no mount; *Add to plan* and *Use as target* are explicit, one request each, with *Undo*. *Go there now* asks inline, naming the target and the distance, and **the server decides** (ADR 0070 R1 to R7). New searches wait while a recording runs (ADR 0072; the field says so in a chip). Density B (ADR 0073): 36 px drawn, 44 px to touch on a tablet. Every string is a key; the tour and the browser tests keep their anchors.

## Slices

S1 (the search), S2 (the container with the rail or sheet and the Target tab), S3 (the Plan tab), S4 (the Sky sheet off deep sky) and S5 (the Frame tab, built 2026-12-22: the angle as a draft the map draws, *Along the object*, *Use this framing for target n* with Undo, *Use as target* for an object outside the plan, *Go there now*, and `ds.last_solve` with the only Solve and Sync buttons) are built; the rest are **designed, not built**. S6 (2026-12-22) is built as a **width rule**: a panel may declare `needsWidth(workspace)` (the map panel: 880 in Plan and Frame, 0 in Sequence); where the workspace's column would leave the main area under it, the shell starts the column hidden behind a *Column* toolbar button (`web/src/shell/column.ts` keeps the person's choice for the visit; the slack is measured, not guessed). The phone's read-only profile was already built with S2. **S5 left out, for want of a plan field:** the nudge pad and the frame drag (the plan's `framing` keeps only `angle_deg`: there is no centre offset to write) and the mosaic (S7). Web only, one pull request at a time, serial on `web/src/sky`, `web/src/deepsky` and `web/src/shell`; none touches `crates/server/src/engine*` or adds a route. Each updates [panels.md](panels.md) (ADR 0073), the guide and the i18n keys.

| # | Slice | panels.md | Tests |
|---|---|---|---|
| S1 | **Extract `SkySearch`** from `SkySheet.tsx` (field, results with curve, chips for recents, lists and solar system); the solar sheet draws it unchanged | none | solar sky specs unchanged |
| S2 | **Container and Target tab:** `SkyMapPanel` (map, the search overlay, the rail or the sheet by width, `covered`), the profiles in `views.ts`, the Target tab (today's card body, moved) | `ds.framing` rewritten; `ds.target_card` retired | type, pick, the Target tab shows it, nothing moves; the width rule at 1440, 1180, 1024, 820 and 390 |
| S3 | **Plan tab:** `PlanTargets` body moved, U7's edits and Undo included; *Find a target* focuses the search; the result's + | `ds.plan_targets` retired | the U2 and U7 plan specs, re-pointed |
| S4 | **Take the Sky sheet off deep sky:** `DeepSkyApp` stops mounting it; `#sky[/id]` goes to `#/plan`; the Target form's *Find a target*; the Mount row, the toolbar *Search* and `deepsky.map_in_sheet` go | `ds.mount`, `ds.target_form` | `#sky/<id>` lands in Plan with the object selected |
| S5 | **Frame tab and the frame drag:** steppers, *Along the object*, nudge, *Use this framing* (Undo), *Go there now* with its confirmation; the drag with the *Move frame* lock; *Frame* on the Target tab | `ds.framing_numbers` retired; `ds.framing` | the drag equals the number fields; a refused Go to shows the server's reason |
| S6 | **iPad column button and the phone's read-only profile** | `ds.framing` phone column; Plan's column rows | tablet and phone viewports |
| S7 | **Mosaic, later:** skyview (a grid of frames) first, then the Frame tab's control | `ds.framing` | skyview goldens; host spec |

## Retired panel ids

`ds.target_card`, `ds.plan_targets` and `ds.framing_numbers` are retired by ADR 0084 (their bodies become the tabs) and **their ids are never reused**. A saved layout that names one is repaired by the shell, as it already does for unknown ids. Until their slice is built they stay registered and keep their rows in [panels.md](panels.md).

## Built (S7, 2026-12-22): the night strip on the Plan tab

The Plan tab starts with the **night strip** (`plan/PlanTargets.tsx`, `data-testid="plan-night-strip"`): the *Night: ...* button (`NightPicker` in `plan/Month.tsx`; it is the former toolbar *Month*, so its pop-over is the calendar of nights, test id `plan-night`), *Tonight* beside it, and the compact timeline (`Tonight` with `compact`: the twilights, the dark, the Moon, every target on ONE lane, the flip marks and the Moon's line; the rows, the list and the night's name are left to the picker and the Plan tab's own list). The toolbar of Plan keeps the plan picker, the *n warnings* button (`DryRunChip`, the one Check pop-over that Sequence also shows: nothing was added) and the run chip; *Tonight*, *Month* and *Projects* left it. *Projects* is the column's own card (`ds.projects`; the column's button opens the column where the width rule hides it). `ds.tonight` stays registered (Sequence draws its body in the Night) and is no longer placed in Plan's column: the strip is its Plan home. A phone sees the night as text and the timeline, and changes nothing.

## Built (2026-12-22): the plan's targets are skyview target markers

The map hands the pinned skyview (beta.8) the plan through `setMarkers` (`web/src/deepsky/plan/markers.ts`, wired in `framing.tsx` and `sky/SkyMap.tsx`): one marker per target, its id the plan target's own id, its place the host id of the object, its label `n Name` cut to 24 characters, its state from the run (`status.plan_run`: the targets before the one in hand are `done`, the one in hand `running`) or else from the plan's check (`skipped`: switched off, or the dry run does not image it), and `selected` for the target whose object is selected. A tap is the `sky-marker` event: it selects that target (the Plan list's row, the selection of the workspace, the Target tab opens), and nothing is edited on the map. The observation list (`observation_list`) is off in the Plan view so a target is not drawn twice; this drops the line between the numbers, which the list drew and the markers do not. The size is the component's (28 px ring, 36 px at the phone's density, a 44 px tap area): the host passes only the theme and the density it already passed. Never run on a real phone GPU.
