# Deep sky planning: Targets, Frame, Night (approved 2026-12-23)

**Approved by the owner on 2026-12-23**, with the recommended answer to each of the four questions of section 4: the rail reads Targets / Frame / Night; three screens (A); Targets opens on the list, with Sky one tap away and remembered per device; the plan stores a centre offset in its framing. Recorded in the addendum to [ADR 0084](../../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md). The text below is the proposal as approved.

The owner, 2026-12-23: *"I was confused between the plan and the framing screen, they both allow me to add to the plan and present me a big skymap. The plan doesn't feel intuitive with the panels to the right, like an old school Windows app. In contrast Equipment and Logs are awesome screens that feel natural. Are we following our design?"*

Static mockups, iPad landscape 1180 x 820, built on the approved language (`../visual/lib.py`) and the approved sequencer pages of today (`../sequencer/`, whose helpers `gen.py` reuses). Open `index.html`. Pictures: `shots/` (the proposal), `shots/built-*.png` (main at `origin/main` today, on the simulators, 1180 x 820 and 1440 x 900). Nothing here is product code. Not proposed: any change to Monitor, Review, Equipment, Logs, the run bar or the phone.

## 1. Is it built as designed?

**Mostly yes, and that is the problem: the confusion is in the design, not the build.**

* ADR 0084 and the approved mockups (map `08-component-laptop`, cohesion `03-plan` and `04-frame`) define Plan and Frame as **the same map component with the same search and the same Target / Plan / Frame rail**; Frame only "opens on the Frame tab". Two rail items, one screen, both with *Add to plan* and the big map: exactly what the owner hit. The build follows it.
* Today's sequencer mockups (approved) add a fourth tab, **Inspector**, to that rail (`02-plan-inspector`) and keep the plan's order in the Plan tab (`03-plan-order`), so a target is edited in Plan AND in Sequence. Against the 2026-12-22 rule "the Inspector is the only editor". Design fault; not built yet, so nothing to undo.
* The design's own Sequence decision (K6) opens the map a third time, as a picker over the Night.

Where the **build** departs from or falls short of the design (`shots/built-*`):
* The rail tabs are boxed buttons (design: underlined tabs); the card is titled "Sky map and framing"; at 1440 a **third column** (Projects and scheduler) squeezes the map to about 620 px.
* Frame's tab has a full-width filled **Go to...** while the run bar's *Start the night* is filled too (one-ember rule); *Along the object* and *Use this framing* are greyed when there is no optical setup, but the page then shows no field at all, and there is no drag (S5 left it out: the plan has no centre field).
* In the Plan rail's Inspector: *Show in Plan* (we are in Plan) and *Choose on the map...* (the map is beside it). Sequence's Inspector is still the old block form (Block 1 on, Filter 1, Seconds 1): the approved sequencer Inspector is not built yet.
* Display bugs seen: a black rectangle left over the map after picking a search result (the results pop-over's box); the night strip's end labels overlap ("12:00 AM 01:51 AM" drawn on each other); 12-hour times ("10:40 AM") where the design writes 24 h; a stray "Night times" line and a 1440 "Use this night" greyed without a reason.

## 2. Why Equipment and Logs feel natural and Plan / Frame do not

| Principle | Equipment, Logs | Plan, Frame today |
|---|---|---|
| **A picture of the real thing, with things placed on it** | the rig as it stands, each device on its part; the night as lanes on a clock | a generic map; the plan is a list in a tab beside it |
| **A story in time** | Logs is the night from left to right; Equipment says what each device is doing now | "what fits tonight" is hidden in rows and a separate column card |
| **One job per screen** | "is my rig ready", "what happened" | Plan and Frame do the same three jobs (find, plan, frame) |
| **Select on the left, ONE editor on the right** | one Inspector card for the selected device or event | a 4-tab rail inside a card inside a column: a window in a window, tabs hide each other |
| **Direct manipulation** | tap the part you mean | the frame cannot be moved by hand; angles by steppers only |
| **Nothing appears twice** | each device once | the map in Plan, Frame and Sequence's picker; the target editor in two workspaces |

## 3. The proposal (A, recommended): three screens, one job each

`01-flow` is the board. The whole-sky map is shown in **one** place.

1. **Targets** (`02`, `03`, `04`): *what can I shoot tonight?* Main area: **tonight on one time axis** (your night with its **free time** as a dashed gap, the Moon, the candidates ranked for the Moon, each drawn as its hours above your lowest altitude). **List / Sky** switches the same choice to the map, like Equipment's Picture / List. Right: **one object card** (your sensor's rectangle on a picture of the object, the curve, when it fits, *Add to the night*, *Frame it*). No rail tabs, no Column, no third column.
2. **Frame** (`05`): *how does my camera sit on it?* One target at a time, the night's targets as chips in the toolbar. Main: **the sky around that target** (the colour sky picture, a few degrees wide) with **your sensor drawn on it: drag it, turn it by its knob**; the fields are its twins. Right: Framing (a draft until *Use this framing for 3*), Last solve (the only Solve and Sync), Rotator (absent without one). No search.
3. **Night** (`06`): *what will the box do, in what order?* Today's approved sequencer page, unchanged, under the name Night: the **only** editor of exposures, goals, Start (Begin when dark or at a time), each target's start (as soon as possible, at a time, above N°), the waits, End and All night. *+ Add to the night* opens Targets with a Back chip (instead of the map picker).

**Alternative B** (`07`): Frame folded into Targets as a close-up; five rail items. It costs about the same, leaves no home for framing the night one target after another or for Last solve, and gives Targets two modes. Not recommended.

Compared with others, only where it helps: **NINA** separates the same three jobs (Sky Atlas list, Framing Assistant on a real sky image with a draggable, turnable rectangle, Sequencer), which is the model for A. **Telescopius** ranks "tonight's best" as a list with altitude curves, and frames on a target page. **ASIAIR** keeps its sky atlas apart from its plan list (a target goes from the atlas into the plan), with no free-time view. **Stellarium** is one map for everything, but it plans nothing.

### What changes

From the build: the Plan workspace's map panel (`ds.framing` with rail and sheet), its column (Tonight, planner, saved targets, projects) and the Frame workspace's copy of it become Targets and Frame. The map component keeps its search, chips, layers, markers and *Go there now* (ADR 0070), but loses its rail. `views.ts` profiles: `plan` (no rail), `frame` replaced by the close-up, `pick` retired. Projects and saved targets become chips of the Targets list (*My lists*, and the plan picker's menu); the month view stays in the night picker.

From the approved sequencer mockups: `02-plan-inspector` and `03-plan-order` are **not built**; their content is already on the Night page (`04`, `05`). Every setting of the settings map keeps exactly one place; only the words change: "Plan > Plan tab" becomes **Night (drag or row menu)**, "the rail's Inspector tab" goes, *Add to the night* is on Targets, Sky angle is still the target's Advanced field and Frame writes it (as approved). Start times and waits are unchanged (Night). Nothing is dropped.

Docs: an addendum to ADR 0084 (the component has no rail; Plan and Frame split by job), `design/deepsky.md` (the map page archetype becomes "Targets is a document page with List / Sky; Frame is a picture page"), `panels.md`, the guide and the tour anchors.

### Cost

| Piece | Cost |
|---|---|
| Targets list (lanes on the night axis, free time, Fits the free time chip, object card) | M |
| Targets Sky view (the map without its rail, the same object card) | S |
| Frame page (layout, target chips, picture around the target, drag and knob, draft) | M |
| A centre offset in the plan's framing (server and check), so the drag can be kept | S |
| Night: rename, Add opens Targets, drop the K6 picker; the sequencer work itself is already planned | S |
| Docs, ADR addendum, tests re-pointed, tour, i18n | S |

Web only except the centre offset field; one web agent at a time, after the sequencer pull request (same files).

## 4. Questions (recommendation first)

1. **Rail names: Targets, Frame, Night** (today Plan, Frame, Sequence)? *Recommended*: each name says its job, and "Night" is what the approved pages already call the document. Alternatively keep "Plan" for the night document (rail: Targets, Frame, Plan).
2. **Proposal A (three screens) or B (Frame inside Targets)?** *Recommended: A.*
3. **Targets opens on the List** (tonight on a time axis), with Sky one tap away and remembered per device? *Recommended: yes*, the list answers "what can I shoot tonight" faster than the map.
4. **Add a centre offset to the plan's framing** so the frame can be dragged (today only the angle is kept)? *Recommended: yes* (S, server).

Not checked: a real iPad or Safari, the 1440 laptop layout of the new pages, the red theme beyond `02` and `05`, long translations. Built screens were taken on the simulators with no optical setup (so Frame shows no field rectangle); the deep-sky catalogue, skyview, deep and colour packs were the pinned ones.

## Files

`gen.py` writes the pages (`python3 gen.py`; it reads `../visual/lib.py` and `../sequencer/gen.py`) and `shots.txt`; `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>`).
