# Deep sky: the sequencer settings and the plan, mockups of 2026-12-23 (proposed)

**Approved by the owner on 2026-12-23** ("Approved, build it"), with the answers under "The owner's answers" below. The owner asked: *"mockups on how the sequencer configs for all the functions and the plan work with the new UI guidelines, don't want rework later."* This folder places **every sequencer capability and setting**, built and to be built at that date (from the sequencer audit, matrix and settings notes of 2026-12-23), in the approved deep-sky language, so that the sequencer pull request builds the screens once. The "Today" column of the table is the state at that date.

Static, self-contained HTML, iPad landscape 1180 x 820 (plus one iPad portrait 820 x 1180 and two phones 390 x 844), dark and strict red themes (button at the foot of each page, or `#red`). A dashed ember outline marks what is to be built (button "Mark what is to be built"; in the red theme it looks like a greyed control, so turn it off there). Open `index.html`. Screenshots: `shots/` (`*-red.png` for two pages). Nothing here is product code.

**Base, nothing invented.** The CSS, icons, badges, night strip, chips, run bar and Inspector fold are the approved ones (`../visual/lib.py` and its `approved-ds.css`, which is the 2026-12-21 cohesion `ds.css`); `gen.py` imports them. The Sequence layout is the approved direction A (cohesion pages 05, 06, 16); the run bar, Start the night, Check and the resume sheet follow cohesion pages 11 and 16. New here are only layouts of existing parts (a selectable block row, the block's editor box, one line per All night rule, a menu). Rules checked: one verb table, one task one name, state said once, greyed = dashed + reason + way out, one primary per state, deep-sky words only (no video, no "ms", no "coming soon"), the budgets (below), phone = status and the rescue set.

**Data.** Tonight's rig as in the approved visual mockups: Askar V80 + 0.8x reducer, ASI2600MM Pro, AM5, EFW 7 (L R G B Ha SII OIII), CAA, EAF, **ASI462MM** guide camera on a 32/120 guide scope (the owner confirmed the 462), SD card. Targets: 1 California Nebula (Ha 120 x 120 s, goal 10 h, 1 h 30 kept on 2026-12-22), 2 Rosette Nebula (SII and OIII 45 x 180 s, goal 6 h each), full Moon (99 %). Times after 17:14 on 2026-12-22 are fictitious; the Moon-distance wait on Rosette, the flips at 22:41 and 01:12 and the power cut at 02:20 are made up to show the states. No site, serial number or address appears.

## Superseded in part, the same day

The owner then approved three planning screens, **Targets / Frame / Night** ([../planning/](../planning/README.md); [ADR 0084, addendum](../../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md)). **Pages `02-plan-inspector` and `03-plan-order` are not built**: there is no Plan tab and no Inspector in a map's rail. A target is edited and the order changed only on **Night** (pages `04` and `05`, the name replaces *Sequence* on every page); a target is added with *Add to the night* on Targets; the Frame screen writes the target's sky angle and centre offset. Every other page and every setting stands.

## The pages

| Page | What it is for | What changes from the build | Cost |
|---|---|---|---|
| `01-settings-map` | **Every setting in exactly one place**, by level (simple, Advanced, set once) and with what is built today. A beginner's night in 4 taps. | (a map, no screen) | - |
| `02-plan-inspector` | Change a target from the map: filters, exposures, **goal across nights**, start, end. The same Inspector as Sequence, in the Plan rail's Inspector tab. | The block table (every field of every block at once) becomes **rows that select + one editor box** for the selected filter: Seconds, Frames, Gain, **Goal (h)** with "kept so far, tonight adds". The held goal fold is replaced by the field in that box. Preset becomes a select. Rounds and order go to Advanced; dither and autofocus every N go to All night; **Files (FITS/SER) is removed** (SER is video). California 11 controls, Rosette 12, LRGB 14; fits 344 x 600 with no scroll. | M |
| `03-plan-order` | Add a target (the one route, **Add to the night**) and order the targets. | Drag handle on a row (its menu twins are built); Undo in the status bar after an add; *Add to the night* is a plain button (rule 5: while idle the only filled button is the run bar's). | S |
| `04-sequence-night` | The night as one document: strip, Start, targets with a row per filter, End, **All night**. | All night becomes a **step line** like Start and End, with its own Inspector (built: a 2-field fold). Step lines are solid, not dashed (dashed means greyed). Each filter row shows its goal. | M |
| `05-target-advanced` | The target's Advanced fold: lowest, Moon at least, **Moon at most lit** (new), centre, sky angle (CAA), autofocus at the start, filters in turn and rounds, **offset and bin** of the selected filter, **If it fails** (then, tries, wait between), note. 14 controls. | Offset and bin get fields (stored today, not applied); tries and wait between are new; dither, autofocus every N and Files leave. | S |
| `06-all-night` | The rules for every target, in one place: **guiding** (new), dither, **autofocus every N min / N frames / at a filter change / at a temperature change of N °C** (new except every N frames), **re-centre every 30 min beyond 1′** (new), **clouds: hold and alert** (new), flip, if a step fails. Advanced: dither distance and settle, flip centre and settle, hold test frame interval, tries, **guide stars lost after N min**. 14 controls before Advanced. | Built: the flip as its own step, autofocus every N written into each target, dither per target. All move here. | M (UI S; the behaviour is the sequencer PR) |
| `07-start-end` | Start (begin when dark or at a time; cool, open the cover) and End (sun or time, Then: Park / Send home / Tracking off / Nothing, cooler off, close the cover; Advanced: flats with the panel, sky flats at the zenith, switch the box off), and the night strip with its waits. | Begin at a time, cover switches and End's Advanced are new; without a cover or panel they are greyed with "No cover in this rig. Equipment". Unpark is **not** a plan setting (asked at Start). | S |
| `08-focus-offsets` | **Focus offsets per filter** set once per rig in Equipment > Focuser: use them (switch), learn them from each autofocus (switch), "same focus as L" groups for parfocal filters, Forget per filter and Forget all. | New. The plan only says when to autofocus (All night); a known offset replaces an autofocus at a filter change. | M |
| `09-start-the-night` | The Start the night sheet (what happens, what moves, room on the drive, warnings, **Unpark** only when the mount is parked, Wait for me / Go back to the plan) and the **Check** (dry run with every predicted autofocus, re-centre and flip, what is skipped and why, the power-cut walk). | Sheet: the unpark line is new; its title and button use the verb *Start the night* (built: "Start the plan ...?", *Start the plan*). Check: the new rules appear in the model night; one Check from both toolbars. | S (sheet), M (Check) |
| `10-running-edit` | Change the night while it runs. On the running filter Seconds and Gain are greyed with their reason, Frames and the goal stay editable. Run bar: Pause, **Skip target**, More (End the night, Park, Abort), Stop motion. | Per-field locks with reasons (built: the whole running step); Skip target as a run bar button as deepsky.md draws it (built: in More). | S |
| `11-run-states` | Every run state in the one run bar: **Pause until a time** (new), Paused until, Waiting for the Moon, **Holding for clouds** (Waiting, new), re-centring, Unguided, Needs you after a power cut, and the **Resume** sheet (what happened, what Resume does in order, what moves). | Pause until and the hold are new; the resume sheet lists the new steps (guiding, autofocus on temperature). Finding: the built Pause asks "Pause now? The frame being exposed is lost." while sequencer.md (owner, 2026-12-17) says Pause finishes the frame; drawn as sequencer.md says. | S, resume sheet M |
| `12-ipad-portrait` | Sequence held upright: the Night full width, the Inspector as a sheet inside the panel. | Same content as the column. | S |
| `13-phone` | Status and rescue only: Glance while holding for clouds (Stop motion first, then Pause, Skip target, More), Run read only, Pause with *Pause until*. | Pause until on the phone; nothing of the sequencer is edited there. | S |

## Budgets (counted by `shots.mjs` in Chromium at 1180 x 820)

Inspector controls before Advanced (limit 16): Plan target 11 and 13, Sequence target 12, target with Advanced open 11 before the fold, All night 14, Start 6, End 7, Focuser 9 plus its row menus, running target 11. Nothing scrolls before its Advanced line except the open Advanced folds (they scroll inside the Inspector, which is allowed). Workspace controls (limit 25, counting Night rows and step lines): 15 to 24 with folds closed; 33 and 34 only with an Advanced fold open. The 344 px Plan rail holds the whole simple target view with no scroll.

## How a simple plan stays simple

* **Level 1, seen without opening anything:** a target's preset, its filters (seconds, frames, gain, goal), start and end; the Start, End and All night steps, each said as one sentence on the Night; *Start the night*.
* **Level 2, one Advanced fold per Inspector**, its closed line saying what is inside.
* **Set once:** the rig in Equipment (focus offsets, autofocus method, guiding, wheel, rotator, mount), the box in Settings (site, solver index files, alerts, storage).
* **Questions of the moment** are asked at Start (unpark, Wait for me) or on the run bar (Pause until) and are not stored in the plan.
* Every default is said in words: cool to -10 °C, wait for dark, centre at each start, guide when a guide camera is in the rig, autofocus every 60 min and at 1 °C, re-centre every 30 min beyond 1′, hold for clouds, flip 5 min after the meridian, park and cooler off at the end. A beginner's night is 4 taps (`01-settings-map`).

## Every setting and its one place

<!-- table -->
| Setting | The one place | Level | Today |
|---|---|---|---|
| **Every night (the simple view)** | | | |
| Targets of the night, their order | Night (drag or the row menu); add with Add to the night on Targets | simple | built |
| Filters of a target (preset) | Inspector > target > Preset | simple | built (buttons; becomes a select) |
| Seconds, Frames, Gain per filter | Inspector > target > the selected filter's box | simple | built (table) |
| Goal across nights (h) per filter | Inspector > target > the selected filter's box | simple | held branch (fold): move |
| Start of a target: as soon as possible, at a time, or when above N° | Inspector > target | simple | to build |
| End of a target (when done, next start, time, altitude) | Inspector > target | simple | built |
| Plan picker, night picker | Targets and Night toolbars | simple | built |
| **Sometimes (Advanced of the target)** | | | |
| Lowest altitude | Inspector > target > Advanced | Advanced | built |
| Moon at least (°) | Inspector > target > Advanced | Advanced | built; enforced while running: to build |
| Moon at most lit (%) | Inspector > target > Advanced | Advanced | to build |
| Centre on the target after the Go to | Inspector > target > Advanced | Advanced | built |
| Sky angle (rotator) | Inspector > target > Advanced | Advanced | built (Frame writes this same field) |
| Autofocus at the start of this target | Inspector > target > Advanced | Advanced | built |
| Filters in turn or one after another; Rounds | Inspector > target > Advanced | Advanced | built (simple view today: move) |
| Offset, Bin of a filter | Inspector > target > Advanced (of the selected filter) | Advanced | stored, not applied: to build |
| If it fails: Then, Tries, Wait between (target) | Inspector > target > Advanced | Advanced | Then built; tries: to build |
| Note | Inspector > target > Advanced | Advanced | built |
| **The whole night (Start, End, All night steps)** | | | |
| Begin of the night: when dark, or at a time | Inspector > Start | simple | to build |
| Cool the camera to | Inspector > Start | simple | built |
| Dark means: the Sun N° below (with Begin: when dark) | Inspector > Start | simple | built |
| Open the cover | Inspector > Start | simple | server only: to wire |
| Ends when the Sun is / at a time | Inspector > End | simple | built |
| Then: Park, Send home, Tracking off, Nothing | Inspector > End | simple | built |
| Switch the cooler off | Inspector > End | simple | built |
| Close the cover | Inspector > End | simple | server only: to wire |
| Flats with the panel | Inspector > End > Advanced | Advanced | to build |
| Sky flats (the mount goes to the zenith) | Inspector > End > Advanced | Advanced | to build |
| Switch the box off after the park | Inspector > End > Advanced | Advanced | to build |
| Guide during the run | Inspector > All night | simple | to build |
| Dither every N frames | Inspector > All night | simple | built per target: move |
| Dither distance, settle | Inspector > All night > Advanced | Advanced | built per target: move |
| Dither pattern (Walk, Random, Spiral), RA only | Inspector > All night > Advanced | Advanced | built (PHD2 parity 6.2, mockup M3) |
| Autofocus every N min / N frames / on filter change / on temperature °C | Inspector > All night | simple | every N frames built; the rest to build |
| Re-centre every N min beyond N′ | Inspector > All night | simple | to build (30 min, 1′) |
| Clouds: hold and alert | Inspector > All night | simple | to build (said only today) |
| Test frame while holding, every | Inspector > All night > Advanced | Advanced | to build |
| Flip: minutes after the meridian | Inspector > All night | simple | built (own step: move) |
| Centre again after the flip; settle after the flip | Inspector > All night > Advanced | Advanced | built |
| If a step fails (plan default): Then | Inspector > All night | simple | built |
| Tries, wait between (plan default) | Inspector > All night > Advanced | Advanced | to build |
| Guide stars lost: after N min, keep exposing / wait / skip target | Inspector > All night > Advanced | Advanced | to build |
| **At the moment of the run** | | | |
| Unpark before the first Go to (only when parked) | Start the night sheet | simple | to build |
| If interrupted: Wait for me / Go back to the plan | Start the night sheet | simple | built |
| Warnings read | Start the night sheet; Check from the toolbar | simple | built |
| Pause, Pause until a time, Resume | Run bar (and phone Glance) | simple | Pause built; until: to build |
| Skip target, End the night, Park, Abort, Stop motion | Run bar, its More | simple | built |
| Resume after a power cut | Run bar > Resume… sheet | simple | built in parts |
| Edit while running (with Undo) | the same Inspector | simple | built |
| **Once per rig (Equipment)** | | | |
| Focus offsets per filter: use, learn, same-focus groups, forget | Equipment > Focuser | set once | to build |
| Autofocus method: points, step, exposure, filter, backlash | Equipment > Focuser > Advanced | set once | built in parts |
| Guide camera, guide with which camera, calibration | Equipment > Guide camera | set once | built |
| Filter names per slot | Equipment > Filter wheel | set once | built |
| Rotator sky angle offset (per serial) | Equipment > Rotator | set once | built |
| Meridian limits of the mount, park position | Equipment > Mount | set once | built |
| Darks and flats library, Polar alignment | Equipment > Before the night | set once | built |
| **Once per box (Settings, the gear)** | | | |
| Site and clock (twilight, altitudes) | Settings > Site and clock | set once | built |
| Plate solve index files | Settings > Sky | set once | built |
| Alerts to the phone (hold, needs you, night done) | Settings > Alerts | set once | built |
| Capture drive | Settings > Storage | set once | built |
| Camera reconnect after a drop | none: always on in a plan run | - | to build (no setting) |
<!-- /table -->

## The owner's answers (2026-12-23)

1. **Rules for the whole night are set only under All night** (dither, the autofocus triggers, the guide-stars-lost policy). A target keeps only *Autofocus at the start*. The server may keep per-target fields for the API.
2. **Focus offsets are switched on per rig**, in Equipment > Focuser.
3. **New plans start with guiding, re-centre (30 min, 1′) and cloud hold on** when the rig can do them. Existing plans are unchanged.
4. **A target's filters are rows you tap, with one editor box** (the goal-hours field lives in that box).
5. **End options, all off by default:** flats with the panel, **sky flats (the mount goes to the zenith)**, and switching the box off after the park.

6. **Start times** (added the same day): the plan has a start of its own (*Begin*: when dark, or at a time, so the box can be left on), and each target's *Start* is one choice: as soon as possible, at a time, or when above N°. The same choice gives the waits between targets. The night strip draws a wait as a gap with its reason, and the run bar says *Waiting* and for what (pages `07` and `11`).

## Files

`gen.py` writes the pages and the table above (`python3 gen.py`; it imports `../visual/lib.py`, or the folder named by `SKYCTL_VISUAL`). `shots.mjs` renders `shots/` and prints the control counts: `PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>`.

Not checked: a real iPad or Safari (Chromium only), the day theme, long translations. In the red theme the run bar's *Start the night* is drawn filled because the approved base CSS does so; the product draws it outlined (DESIGN.md: STOP is the only filled control). The design skill's interview step was skipped (this ran as a sub-agent from a brief).
