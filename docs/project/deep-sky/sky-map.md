# The sky map: where it goes and how each view tunes it

**2026-12-21 (owner, layout A; [ADR 0084](../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md), [map-component.md](map-component.md); designed, not built):** `ds.framing` becomes one self-contained component with the search on the map and a rail of Target, Plan and Frame tabs (docked at a panel width of 880 px, a sheet inside the panel below). Where this file says the toolbar's Search, the Sky sheet on deep sky or a separate target card, the ADR and map-component.md win. Q7 is answered by it (Plan's map search, not the sheet).

Owner's decisions of **2026-12-19**: the big sky map sits in **Plan and Frame** (`ds.framing`, the main area) **and in Sequence** (option A of `mockups-deepsky-sequence-monitor-2026-12-19/`: the map is the main area, the plan in a tabbed side panel, a map-only collapse); and "the map can show wherever it makes sense, and can be optimised for that view if needed". This file turns that into something exact to build. What the owner has not decided is in [Open questions](#open-questions-for-the-owner); the code does not fill those gaps.

The order of the work (one pull request at a time on `web/src/deepsky` and `web/src/shell`): **P1** takes the map out of the Sky sheet into one component with a `view` prop, and registers `ds.framing` in Plan and Frame; **P2** adds the Sequence placement, layout A and the map-only collapse. Any other placement waits for its open question.

## One component, one panel id

* **One component**, `SkyMapView` (`web/src/sky/`), is the map and its tools row (Layers, the time bar, the width label, zoom, Frame, re-centre). It is today's `SkyMap.tsx` plus the tools now drawn inline in `SkySheet.tsx`. It knows nothing of panels, stores or routes: it takes props and calls back.
* **One table of view profiles**, `web/src/sky/views.ts`: pure (no DOM), unit-tested like `mapLogic.ts`. The component reads its behaviour from `VIEWS[view]`; nothing else branches on the view.
* **One panel id, `ds.framing`**, registered in Plan, Frame and Sequence. Why one id and not three: it is the same thing in each (the sky, the targets, the camera's field), layouts are already kept per workspace, the registry already places one panel in several workspaces (`ds.run_state`, `ds.tonight`), and one row in [panels.md](panels.md) keeps the registry test simple. What differs per workspace is the profile, which the panel picks from the workspace it is drawn in. That needs **one generic shell addition: `PanelCtx.workspace`** (the shell still names no panel). The title stays *Sky map and framing*; `canHide: false` in every placement.
* **A placement with another role gets its own id**: the small Monitor locator, if the owner wants it, is `ds.sky_locator` (hideable, read-only, a right-column size), not a fourth profile of `ds.framing`. See [Q1](#open-questions-for-the-owner).
* **At most one `<sky-view>` is mounted at a time** (one WebGL context): only one workspace is shown, and on the solar screens the Sky sheet has the map (the deep-sky screen has no sheet, ADR 0084). The pack's files stay in the browser's cache, so the second start is quick.

```
SkyMapView props (P1)
  view        'sheet' | 'plan' | 'frame' | 'sequence'     ('locator' only if Q1 is yes)
  status, theme
  selectedId  string | null           what the host has selected (the sheet: the #sky route; a panel: the workspace's selection)
  onSelect    (id: string | null)     a tap's suggestion; the profile says whether it is passed on
  list?       { ids, path, next }     the plan's or the sequence's targets, drawn with skyview's setList (layer observation_list)
  covered     Covered                 what the host lays over the map (the sheet's panel, a floating stack), so "centre" lands in the part that shows
  layerStore  { get, set }            where the person's layer changes are kept (see Layers below)
```

## Placements

| Placement | Map? | Why |
|---|---|---|
| **Plan** | **yes**, `ds.framing`, main | owner, 2026-12-19; where targets are found and weighed for tonight |
| **Frame** | **yes**, `ds.framing`, main | owner, 2026-12-19; where the field is placed on a target |
| **Sequence** | **yes**, `ds.framing`, main (layout A) | owner, 2026-12-19; the night's plan on the sky: order, path, Moon, meridian |
| **Sky sheet** (modal, solar screens) | **yes**, view `sheet` | exists; the same component after P1 |
| Monitor | **open** ([Q1](#open-questions-for-the-owner)) | a small locator (where the scope points, the next target, the meridian and the horizon) could help in the night, but Monitor's right column is full (Run state, Guiding, Flip, Image history) and the live picture comes first |
| Review | **open** ([Q2](#open-questions-for-the-owner)) | the night's track needs the pointing of every frame, which is not recorded (`ds.image_history` has no per-frame records) |
| Equipment | **no** | the mount's pointing is already the crosshair on the Frame map, where the Mount panel lives; polar alignment has its own sheet and bullseye (`PA-*`) |
| Tonight (`ds.tonight`) | **no**, as a map | Tonight is a timeline; it drives the map's time instead ([Q8](#open-questions-for-the-owner)), and it is a tab beside the map in Sequence |
| Phone | **read only** | More, Plan or More, Frame show the `plan` or `frame` profile with no action but select, zoom and Layers; there is no Sequence on a phone and no Glance card for the map (one sentence on the phone's More: the map's actions need an iPad or a laptop) |

## View profiles

Layers are skyview's ids ([layers](https://github.com/skyctl-space/skyview/blob/main/docs/layers.md)); "defaults" means skyview's own defaults, and a profile lists only what it changes. Every profile turns `horizon_fill` (Ground) on, an app-level default over skyview's own (which stays off, a contract); a person who turns it off keeps it off. "Go to" always means the server's check and confirmation of ADR 0070 (`GotoFoot`): the map never moves the mount, by a tap, a drag or a list.

| | `sheet` (solar Sky sheet) | `plan` | `frame` | `sequence` |
|---|---|---|---|---|
| Layers on by default | skyview's defaults (as today) | defaults; `observation_list` with the path (the plan's targets) | defaults, then `fov_compass` on, `constellation_lines` and `constellation_names` off | defaults, then `deep_sky_objects`, `deep_sky_labels`, `constellation_lines`, `star_labels` off; `observation_list` with the path and the running target as *next*; `planets` (the Moon) and `meridian` on |
| Framing rectangle draggable | no | no | **yes, when the *Move frame* lock is off**, and only once `ds.framing_numbers` exists (its number fields are the drag's twin; before that, no drag) | no |
| Time bar | yes (the sky strip, #1387) | yes (the sky strip) | yes (the sky strip) | the night strip ([Q5](#open-questions-for-the-owner)); P2 ships the plain time bar |
| Frame button | yes | yes | yes, pressed at the start (the field on the selected target) | no: the field is on the selected row's target, at its saved angle |
| Zoom and centre at the start | as today: the selected object, else the horizon to the south at 90 degrees | the selected target; else the horizon to the south at 90 degrees | the selected target at three times the field's larger side; else the mount; else as Plan | the whole plan (every target in view, 20 to 120 degrees wide); a row picked in the side panel centres its target without zooming unless it is out of view; never follows by itself ([Q3](#open-questions-for-the-owner)) |
| A tap | selects the object (the card opens) | selects the object in Plan's selection (the target card shows it) | selects the object in Frame's selection; the draft does not move | on a plan target: selects its row; elsewhere: a chip with the name and *Open in Plan* ([Q6](#open-questions-for-the-owner)); never adds, never changes the run's target |
| Go to | the card's foot, as today | the target card's *Go there now* (asks, names target and distance) | the numbers panel's *Go there now* (asks; a coordinate Go to, decided by the server) | **none**: the sequence moves the mount (`slew_center`) |
| Minimum size | the whole screen (phone first) | tablet landscape and laptop 560 x 420; tablet portrait the full width over the column (the shell's rule); phone the screen | as Plan | tablet landscape 60 percent of the workspace's width (at 1180: 665) x 420; laptop 60 percent (at 1440: 821) x 420; tablet portrait the full width |
| While recording or running (ADR 0022: nothing moves or resizes) | as today: the recording bar, new searches wait (ADR 0072) | the map is unchanged; a chip says new searches wait ([Q9](#open-questions-for-the-owner)); *Go there now* greyed with its reason | as Plan; the draft of a target the running sequence is imaging is locked, with its reason in a chip | the running target is marked *next*, its progress is a chip; nothing else changes |

Rules for every profile:

* **Layers are kept per view**, a *device* setting (shell rule 6): `sky.layers.<view>` in the shell's device store, only what differs from the profile's defaults (as `layerChanges` does now). The Sky sheet keeps its key per solar profile. A layer changed in Plan does not change Frame.
* **A tap is a suggestion.** Only a profile turns it into a selection (`suggestion()` in `mapLogic.ts` stays the gate). An empty-sky tap selects nothing.
* **Sequence targets that are only coordinates** have no catalogue id: P2 gives each one a `user:`-style id for `setList` (skyview's user objects), or the list shows only the targets with ids and says how many it left out. A tap is matched to the nearest plan target from the tap's sky point within the 44 px hit size (the targets' layer is off in this profile, so skyview's own hit test does not find them).
* The map's chips follow ADR 0022: they sit on the picture, never push a control.

## Docks per size class

Sizes from [sizes.md](sizes.md); the workspace is the width right of the rail (1180 - 72 = **1108** on an iPad landscape, 1440 - 72 = **1368** on the laptop). "Right" is the shell's right region.

| Workspace | Tablet landscape 1180 x 820 | Tablet portrait | Laptop 1440 x 900 | Phone |
|---|---|---|---|---|
| Plan | map main; right: Target planner, Target card, Tonight (strip), Projects and Saved targets (strips) | map on top (at least 60 percent of the height), the column under it (the shell's rule) | as tablet landscape, Tonight open | More, Plan: the map read only |
| Frame | map main; right: Field and mosaic, Last solve, Mount and Rotator (strips) | as Plan | as tablet landscape | More, Frame: the map read only |
| Sequence (layout A) | map main; right: **the tabbed stack** (Target form, Inspector, Dry run, Tonight), then Run state, then Flip (strip) | map on top, the tabbed stack and Run state under it | as tablet landscape, plus Decision log (strip) | not shown (no Sequence on a phone) |

## Sequence: layout A

* **The right region**: one tabbed stack (`stack: 'ds.target_form'`) whose tabs are, in order, **Target form** (the mockup's *Plan* tab), **Inspector**, **Dry run**, **Tonight**; under it **Run state**, never a tab, so Start, Pause and Stop motion are always in sight (the README's open item 1 is not settled by this; the shell already puts Start in Run state); then **Flip** as a strip. **Decision log** is a strip on a laptop and hidden on a tablet (brought back from a panel menu). `ds.sequence_tree` is in the same stack but hidden while it is *Coming soon*; [Q10](#open-questions-for-the-owner) says what happens when it is built. The shown tab is remembered per workspace (the shell's `tabs`).
* **Width of the right region**: tablet landscape **300 to 420 px, 384 by default** (the touch column), so the map keeps at least 670 px (1108 less the paddings, the gap and 420), over **60 percent** of 1108 (665); laptop **300 to 520 px, 372 by default** (1368 less the two 6 px paddings and the 6 px gap leaves 1350; 60 percent of 1368 is 821, so the column takes at most 529); desktop the shell's 300 to 560. The width is changed by a drag on the region's edge with its twins in the region's menu (*Narrower*, *Wider*, 24 px a step, and *Reset width*); it is a device layout setting, kept per size class and orientation, and clamped when the screen changes. This is a shell feature for every workspace; only Sequence's range is tighter ([Q12](#open-questions-for-the-owner); without it, the column is the fixed 384 and 372 px of today, which already keep the 60 percent).
* **Map-only collapse** ([Q4](#open-questions-for-the-owner) for Run state): a 44 px button on the left edge of the right region, at the top, level with the tab row (*Map only*; when collapsed, the same place on the map's right edge says *Show plan*), and *Map only* in the region's menu. It hides the right region and the map takes the whole width. Run state does not disappear: it becomes a **48 px bar across the foot of the workspace** with its headline and the rescue buttons Stop motion and Pause run ([Q4](#open-questions-for-the-owner)). The collapse is remembered per workspace and size class with the layout; it never collapses or opens by itself (not when a run starts or ends), and the tab, the width and the map's view are kept across it. In tablet portrait it hides the column under the map.
* **The map's time bar** sits at the foot of the map, inside it; in map-only it sits above Run state's bar.

## The Sky sheet shares the component

* `SkySheet.tsx` keeps what is the sheet's own: the head and search, the object card, the recents, the Stop strip, the panel heights (`peek`, `half`, `full`) and the `covered` measure. It draws `<SkyMapView view="sheet" ...>` for the map and its tools; the props replace the state it holds today (`mapApi`, layer choice, time offset, width bus, framed).
* Its behaviour, its test ids (`sky-map`, `sky-tools`, `sky-frame`, `sky-time`, ...) and its tour anchors (`sky-layers`, `sky-time`, `sky-panel`) do not change; the solar screens' specs and `tour.spec.ts` pass unchanged. A panel instance uses the same test ids inside its panel region.
* **Superseded 2026-12-21 ([ADR 0084](../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md), designed, not built):** the Sky sheet is removed from the deep-sky screen (`#sky` goes to `#/plan`); the Target form's *Find a target* focuses the map's search in Plan; the Mount panel's sky row is removed. Until slice S4 is built the sheet still opens from them on `main`.
* `ds.target_card` is built (U2) and is **retired by ADR 0084 (designed, not built: its body becomes the Target tab, slice S2)**: Plan's card is its own panel in the right column (the sheet's object card with the altitude curve and the target's place in the plan), and the plan's targets are numbered on the map with the path. On a phone, which has no column, the card stays on the map, read only.

## Selection across panels

As [shell.md](shell.md): **a shell store per workspace**; panels never import each other.

| Workspace | What is selected | Who writes | Who reads |
|---|---|---|---|
| Plan | `target` (an object id) | the map's tap, a search result on the map, the planner's rows | the map (ring and centre), the target card |
| Frame | `target`, and later `tile` | the map's tap, the numbers panel (snap to object) | the map, the numbers panel, Last solve |
| Sequence | `row` (a target node's id) | the side panel's rows, the map's tap on a plan target | the map (centre, field), the Inspector |

Going from one workspace to another with a selection (*Open in Plan* on the Sequence map) is a shell call that sets the other workspace's selection and shows it; the panel does not know which panel reads it. The Sky sheet's selection stays its route (`#sky/<id>`), handed to the component as `selectedId`.

## What P1 and P2 build, and test

* **P1**: `SkyMapView` and `views.ts` (`sheet`, `plan`, `frame`); the sheet on it; `PanelCtx.workspace`; `ds.framing`'s body in Plan and Frame; the per-view layer store; Plan's target card body as above. Tests: `views.ts` by unit; the solar sky specs unchanged; a deep-sky spec that Plan and Frame show the map with their profile (the Frame button pressed in Frame, not in Plan) and that a tap selects without moving anything.
* **P2**: the `sequence` profile; layout A (the tabbed stack, Run state under it, the width range, the map-only collapse and Run state's foot bar). Tests: on 1180 x 820 the map is at least 60 percent of the workspace's width at the default and at the widest column; the collapse hides the column, keeps Run state's Stop motion and comes back with the same tab.
* Both: i18n by key, [panels.md](panels.md) rows, `docs/guide` for what a person sees, the tour anchors for a control that moves.

## Open questions for the owner

Each is a yes or no, or a choice; the recommendation is first.

1. **Monitor locator**: a small read-only map (`ds.sky_locator`: the mount's crosshair and field, the running and next targets, the meridian and the horizon; no tap, no Go to), hidden by default on a tablet and a strip on a laptop, built after P2? *Recommended: yes, after P2.* Or no.
2. **Review, the night's track** (where the scope pointed, frame by frame): *recommended: later, not in the first release* (it needs per-frame pointing records). Or in the first release.
3. **Where the Sequence map looks**: the whole plan, and it never moves by itself (a row picked centres its target)? *Recommended: yes.* Or it follows the running target, and stops following when the person pans.
4. **Map-only in Sequence**: Run state becomes a 48 px bar at the foot with its headline, Stop motion and Pause run (a new shell rule: the strip of a panel with rescue actions keeps those buttons)? *Recommended: yes.* Or Run state stays in a narrow right column and only the tabbed stack hides.
5. (Built 2026-12-31, #1387: the map's time bar is the sky strip, `web/src/sky/SkyStrip.tsx`, on the night's axis with the night's targets along its foot.) **Sequence's time bar**: the night strip of the mockup (dusk to dawn, the plan's targets as blocks, now) in place of the three-day slider, once `ds.tonight` has its data? *Recommended: yes*; P2 ships the plain slider meanwhile.
6. **Framing actions in Sequence**: mockup A draws *Use this framing for target 2* and *Rotate to match* on the Sequence map. *Recommended: move them to Frame*; the Sequence map shows the framing read only and offers *Frame this target* (opens Frame with it selected). Or keep them on the Sequence map.
7. **Deep sky's ways into the sky**: once Plan's map and card work, the Target form's *Find target* and the Mount panel's sky row open **Plan** (search focused, the object selected) instead of the Sky sheet? *Recommended: yes*; the sheet stays on the solar screens.
8. **Tonight drives the map's time**: moving the cursor of `ds.tonight` moves the map's time in the same workspace (the map's time, never the mount's)? *Recommended: yes.*
9. **Searching during a sequence** (ADR 0072: while a recording runs the sky answers from its cache only, so a deep-sky night is one long recording and new searches wait until dawn): *recommended: amend ADR 0072 so that the sky answers at a low priority while a deep-sky (Still) sequence records*, after measuring it on a Pi. Or keep the rule (plan before the run starts).
10. **When `ds.sequence_tree` is built**: it replaces the Target form as the first tab of Sequence's side panel (the form opens from the tree's *+ Target*)? *Recommended: yes.* Or both stay as tabs.
11. **The *Move frame* lock in Frame**: on by default with a touch pointer (a drag pans the map), off with a mouse? *Recommended: yes.* Or on everywhere.
12. **Right column widths**: tablet landscape 300 to 420 px (map at least 60 percent), laptop 300 to 520, set by a drag with *Narrower* and *Wider* twins, for every workspace? *Recommended: yes.* Or a fixed width per size class (no resizing).
