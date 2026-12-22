# Deep sky: cohesion review of every page, one design language, the Sequence page (2026-12-21)

Design and review (owner-approved 2026-12-21; the slices K1 to K9 of section 8 are built one by one). The mockups sit beside this file (`index.html` is the page map); the screenshots of the built screens are not kept in the repository.

* **Mockups:** `index.html` in this folder (page map, 17 pages, red-night toggle, one sample night through all of them; `gen.py` and `gen_chrome.py` rebuild them, `ds.css` is the shared language).
* **Built today (not kept in the repository):** `built/` (about 170 screenshots: every workspace, every right-panel tab, Plan's toolbar views, every Settings section, at 1280 x 800, 1024 x 768, 768 x 1024 and 390 x 844; `counts-*.json` hold the control and word counts per screen and per panel).
* **Reconciled with the earlier detailed designs** (owner's request after the first read): sections 10 (polar alignment), 11 (the sequencer's features, gaps and mockups) and 12 (what this design overrides that the owner had decided). Polar alignment is now drawn as approved, not redrawn.
* **Supersedes** `docs/project/sequence-ui-design-2026-12-21.md` (the stopped Sequence agent's partial hand-over): its critique and direction are folded into section 4 (Sequence) below; that file can be deleted.

How the screenshots were made: `origin/main` at **a411f6cc**, web built in a scratch worktree, the newest local release server binary, `SKYCTL_DEEPSKY=1`, simulators, the real sky pack and skyview 0.1.0-beta.5, box mode Deep sky, a three-target plan made through the API. **Since then** the map lane merged S2 (#910: the map's rail docked at a panel width of 880 px or more, else an in-panel sheet with peek, half, full; Target tab; `ds.target_card` retired) and pushed S3 (#937: the Plan tab in the rail, `ds.plan_targets` retired, locks and Undo from `status.plan_run`, a *Resume* in the Plan tab for a run waiting to resume). The Plan screenshots therefore show the old Target card and Plan panels; this review treats S2 and S3 as built. Limits: the simulated camera is the solar one (a disc in the live view), nothing was running (no run, guiding or recovery state could be reached without a real night), so those states are judged from code, specs and mockups.

## 1. The answer in short

**Why the built screens do not look like the approved mockups.** Each slice was built to its spec, but the specs mapped mockup parts onto *existing* parts: the 2026-12-19 mockup's clean *Plan* tab (three target cards, one row per filter, one Start button) was mapped to the one-target **hand-run form**, which then grew with every slice (U1, U3, L8d) to **69 controls and 729 words**; the mockups' few cards were mapped to the **panel registry**, so every registered panel, built or not, is drawn as a titled frame with a collapse chevron and a menu (Equipment: 14 panels, 7 of them "Coming soon"); and the mockups' run controls were mapped to **Run state**, which holds the full rescue set with four "Coming soon" buttons, in two workspaces. Nothing was wrong with any one slice; nobody owned the page.

**Two paths for the owner:**

1. **Recommended: converge in 9 slices** (section 8): first remove what should not be on screen (placeholders, solar words, duplicates: small, safe, immediate relief on the Pi), then the run bar, then Sequence rebuilt as the night document, then Equipment and the rest. Each slice leaves every page working. The map lane continues S4 to S6 with the small changes of section 7.
2. **Alternative: freeze and rebuild page by page** behind a flag (a second shell beside the first until each page is redone). Cleaner diffs, but weeks with two UIs, and the Pi keeps today's screens until the end. Not recommended.

**The five biggest cohesion problems** (all pages, section 3):

1. **Placeholders take the screen**: 17 panels drawn as "Coming soon" (cards, strips and buttons), and 4 of the 6 rescue buttons say "Coming soon".
2. **Run controls are scattered and duplicated**: Run state (10 controls, including the hand run "Start 0 frames") in Monitor *and* Sequence, the hand-run form, the map-only foot bar, and now *Resume* in the Plan tab (S3); none look alike.
3. **Every panel looks the same and nothing looks like a page**: identical titled frames stacked as an accordion of strips; a right column holds 5 to 9 of them. The approved mockups (EAA, Monitor C, Sequence A) show 2 to 3 cards with a state badge.
4. **Solar leftovers on the deep-sky screen**: "Ready to record", Video/Still, the profile card, "Long exposures need the camera in Still", exposure "2 ms", Settings' Box row says "Solar and planetary" while the box is in Deep sky.
5. **Explanations instead of design**: inline paragraphs under controls (Target form 729 words, Storage card 340 words, Guiding "Coming soon" with three dashed boxes describing itself), warnings in four places, a red "2 warnings" pill on every plan row.

## 2. What the approved mockups said (the benchmark)

| Source | What it fixed |
|---|---|
| `mockups-deepsky-eaa-2026-12-21/` E1 to E6 (the owner: "very cohesive, looked great") | the look: top bar with only scope, link, bell, theme, help, gear; 72 px rail; **cards with title + uppercase state badge + one menu**; chips over the picture; one primary per card; a quiet status bar with one run sentence |
| `mockups-deepsky-sequence-monitor-2026-12-19/` seq-A, mon-C (decided 2026-12-19) | Sequence: target cards with **one row per filter and a progress bar**, one *Start sequence*; Monitor: the picture with a two-way switch (*Follows the sequence*, *Focus assist*), chips, cards with badges |
| `mockups-deepsky-map-2026-12-21/` 08 to 10 (layout A, ADR 0084) | one map component: search on the map, a rail with Target, Plan, Frame; the workspace column holds only what is not about the map |
| `mockups-skyview-2026-12-16/`, `mockups-planetary-helper-2026-12-18/` | map chips, layers, the object card; the planetary helper's one-number result cards (the task sheets here reuse that) |
| docs: `deep-sky/shell.md`, `panels.md`, `sky-map.md`, `map-component.md`, `eaa.md`, `plan-workspace.md`, `sequencer.md`, `persistent-run.md`, `notifications.md`, `polar-alignment.md`, `guiding-sources.md`, `ui-guidelines.md`, ADR 0022, 0073, 0084; the 2026-12-14/17 top-level, panel map, density and NINA parity docs | the rules (fixed screen, grey with a reason, chips, density B 36/44, one selection per workspace, the rescue set), all kept; where a rule produced clutter, section 3 says so |

## 3. Cross-page cohesion problems

Severity: **S1** breaks the owner's trust or the approved design; **S2** visible inconsistency on most pages; **S3** polish.

| # | Problem (built) | Where | Sev | Fix (design statement) |
|---|---|---|---|---|
| C1 | Unbuilt panels drawn: "Coming soon" cards, strips and buttons (17 panels; Equipment 7 of 14, Frame 2 of 4, Review 3 of 6; Park, Skip, Refocus buttons) | all | S1 | **A screen shows only what works.** An unbuilt panel is not placed in any default layout (it stays in `#kit` and panels.md); no button says "Coming soon". |
| C2 | Run controls in 5 places, different each time (Run state in Monitor and Sequence, hand run, map-only foot bar, Resume in Plan's tab) | Monitor, Sequence, Plan | S1 | **One run bar** (48 px) at the foot of every workspace: state badge, one sentence, at most three buttons and a menu, Stop motion last and never greyed. Run state becomes a report card (Monitor only), no buttons. |
| C3 | Every panel is a titled frame with a collapse chevron and a menu; right columns are accordions of 5 to 9 strips | all | S1 | **A column holds at most three cards**; a card is header (title, state badge, menu) + body; no chevrons in a default layout; a strip only for something with a live one-line summary. |
| C4 | Solar words and concepts: "Ready to record", Video/Still, the profile card, "choose Still", "2 ms", Box row "Solar and planetary" | status bar, Monitor, Sequence, Settings | S1 | **Deep-sky vocabulary only** (the run language, `00-language.html`); a run sets the camera; the mode sets the profile once. |
| C5 | Paragraphs under controls; warnings in 4 places (Target form issues, Dry run tab, Inspector *Why*, Plan pills) | Sequence, Plan, Review, Guiding | S1 | **Help is an (i) pop-over or the guide**, never a paragraph under a control. **A warning sits on its step** (amber line + fix) and its count is ONE toolbar button (the Check pop-over), the same in Plan and Sequence. |
| C6 | Three maps that behave differently: Plan (search, chips), Frame (search, another part of the sky, nothing selected), Sequence (no search, the plan path not in view); on the Pi "Add from search" opened the Sky sheet's map | Plan, Frame, Sequence | S1 | **One map component, two pages** (Plan, Frame), opening on the workspace's selected target. Sequence has no map; it uses the component's search, and *Choose on the map* opens the same component (section 7). |
| C7 | Page shapes invented per workspace | all | S2 | **Three archetypes**: picture page (Monitor, Review), map page (Plan, Frame), document page (Sequence, Equipment, Logs). |
| C8 | Buttons: driver names as labels ("Connect Simulated focuser [simulator]"), several primaries per column | Equipment, Run state, Review | S2 | One primary per region; greyed = dashed + one reason; labels are verbs, the device name is in the row. |
| C9 | State as loose text; badges only in some places; red pills for warnings | Plan rows, Devices, Guiding | S2 | **Every stateful card and row has one badge** (Running, Done, Waiting, Locked, Needs you, Connected, To do); warnings amber with a triangle; red only for failed. |
| C10 | Toolbars mixed: Plan's *Dry run (6)*, *Tonight* (panel toggle), *Month* (slow pop-over), *Projects* (panel); Sequence's always-greyed *Save* | Plan, Sequence | S2 | Toolbar = the document's identity and edits: plan picker, night picker (Month is its calendar), *Save* greyed with "saved on the box, revision N" (owner, 2026-12-21), Undo, Redo, the warnings button, *Column*. |
| C11 | A target's number and colour differ per view | Plan, Sequence, Monitor | S2 | A target always shows **its number in its colour** (map, strip, card, row, chip). |
| C12 | Phone *More* lists 17 panel titles with duplicates ("Sky map and framing" twice) | phone | S2 | *More* lists the **workspaces**, each read only, plus Settings. |
| C13 | iPad portrait: Sequence toolbar overlaps ("Save Saved on the box…Undo Redo"); the Target form is one row high above Run state | iPad portrait | S2 | Toolbars shorten below 820 px; the document takes the height; the Inspector is an in-panel sheet. |
| C14 | Storage card (340 words) in Review and Equipment | Review, Equipment | S3 | Storage is box-level (ADR 0056): Settings > Storage; a quiet "1.62 TB free" link where needed. |
| C15 | Settings has *Alerts* and a deep-sky *Notifications* row, and *Scopes* with no fleet | Settings | S3 | One *Alerts*; *Scopes* when the fleet exists. |
| C16 | Red night with `data-theme=red`: the map stays in colour (`built/laptop-plan-red.png`) | map, picture | S2 | Strict red holds for the map and the picture (ui-guidelines' picture rule); check skyview's colours under the red theme. |

## 4. Page by page

Control counts: visible interactive elements measured with Playwright (`built/counts-*.json`); mockup counts by hand.

### Shell (top bar, rail, status bar)
* **Mockup:** E1 top bar; rail 72 px icon + word; status bar = the run sentence.
* **Built:** top bar and rail match (good). Status bar "Ready to record" (solar) when idle.
* **Fix:** status sentence from the run language; add the run bar (K2). **Sev S2.**

### Monitor
* **Mockup:** mon-C (decided), E1 for EAA. **Built** (`built/laptop-monitor.png`): Live view + two rows of controls under the picture (exposure "2 ms", Test exposure, Off/Auto/Faint, Histogram, Focus assist, (i), Run a focus loop, two help lines), Run state (10 controls, 4 "Coming soon"), Guiding "Coming soon" with three dashed description boxes, Meridian flip and Image history as empty strips. **34 controls.**
* **Gaps:** mon-C's mode switch missing; C1, C2, C4.
* **Now** (`01-monitor.html`, **13 controls**): picture with *Follows the run / Focus assist*, chips (target, frame, HFR, stars, sensor), progress chip; idle: ONE test bar on the picture (seconds, *Take one*, *Loop*, "Not saved"). Right: Run (report + night strip; the flip is a line), Guiding (badge, graph, RMS, two buttons), Image history (HFR line). Stretch and histogram behind one round button on the picture. **Sev S1.**

### EAA (planned)
* `02-eaa.html` shows E1 and the guest page with the shared run bar (a live stack is a run). Only changes: the Run card loses its buttons (the run bar has them); *Live stack…* sits on the map's Target tab beside *Go there now*.

### Plan
* **Mockup:** map 08 (layout A). **Built** (pre-S2 screenshots): map + 7 right panels, toolbar Plan picker, Night, *Dry run 6*, *Tonight*, *Month* ("Reading the month…"), *Projects*. **59 controls.** Every row had a red "2 warnings" pill; an API-made plan had targets with no blocks while Run state offered "Start 0 frames". With S2 and S3 the card and the list are in the map's rail: good, and as designed.
* **Still open:** C5, C9, C10, C11; *Resume* in the Plan tab (C2).
* **Now** (`03-plan.html`, **21 controls**): the component fills the workspace; the column starts hidden behind *Column* wherever the rail would otherwise become a sheet (at 1280 the 372 px column leaves the map panel at 828 px, under the 880 px dock); the night strip tops the Plan tab; Month is the night picker's calendar; Projects, Target planner, Saved targets in the Column. iPad portrait: the in-panel sheet. **Sev S2** (converging).

### Frame
* **Built** (`built/laptop-frame.png`): the map on another part of the sky, nothing selected; *Field and mosaic* and *Last solve* "Coming soon"; Mount and Rotator strips ("Not connected"). **37 controls.**
* **Now** (`04-frame.html`, **24 controls**): the Frame tab (target, angle steppers, *Along the object*, nudge, *Use this framing for 2*, *Go there now*); a 300 px column: Last solve (badge Centred, *Solve now*, *Sync*), Mount (tracking badge, hold pad). No Rotator card without a rotator. **Sev S2.**

### Sequence (owned here since the coordinator's change of scope)

**What the owner sees:** `built/laptop-sequence-tab-target-form.png`, `built/laptop-sequence-targetform-all.png` (the form scrolled through: nine screens of a 120 px window), `built/ipadp-sequence.png`. Map main (no search, the plan path not in view); right: tabs *Target form, Sequence tree, Inspector, Dry run, Tonight timeline*; under them Run state (10 controls) takes 400 px; Meridian flip and Decision log strips; toolbar *Save* (always greyed), *Undo*, *Redo*, a long sentence. **Target form: 69 controls and 729 words** (two blocks): target chooser, files name, *Find a target*, *Use name*, *Centre on*, *Solve*, *Sync to this solve*, the tracking card, the profile card, Video/Still, per block on/filter/seconds/frames/gain/remove, add block, rounds, start rule and time, three end switches and time, altitude switch and degrees, centre at start, autofocus at start and every N, dither and three numbers, FITS/SER, Plan settings (Sun limits, end time, cooler off, park, flip minutes), total, issues, *Start N frames*.

**Why it happened:** on 2026-12-19 the map in Sequence was chosen for framing while building; ADR 0084 then moved framing, search and the card into the map component of Plan and Frame, so the Sequence map lost its job. The mockup's *Plan* tab (cards, filter rows, one Start) was mapped onto the hand-run form, which every later slice extended.

**Other apps, briefly:**
* **ASIAIR Plan:** a target list, each target a small table (exposure, bin, count, filter) with start and end times, and a 24 h bar. Very few fields; no whole-night start and end steps.
* **NINA:** the Simple Sequencer (targets + exposure table) is where most people start; the Advanced Sequencer (Start, Targets, End containers, triggers and conditions, templates) is powerful but dense. Our Target form copied the density without the tree's structure.
* **Ekos Scheduler:** the job list says *when* (constraints, start and end); a reusable sequence file says *what* (filters as a template).
* **SGP:** targets with an event grid; autofocus, dither and flip are equipment options, not sequence fields.
* **Shared lesson:** the exposure table and start/end up front; rarely changed settings elsewhere; filter templates; a night timeline.

**Architecture (direction A, recommended: `05-sequence.html`, `06-sequence-flows.html`):**
* **Sequence = build and run the night. Plan = choose the targets (map). Frame = aim.** No map in Sequence.
* **The night is THE document** (main area; today's `ds.sequence_tree` made editable, titled *Night*): the night strip; **Start** (cool, unpark, wait for dark); the **targets as cards**, one row per filter with progress (the 2026-12-19 look); **End** (warm, park); **All night** (flip, autofocus, dither, if it fails). *+ Add target* is a dashed row in the document.
* **One Inspector** (today's `ds.inspector`) for the chosen card, row or step. Simple by default: tonight's curve, *Show in Plan*, a **preset** (LRGB, L only, SHO, Ha + OIII, Colour camera, Custom), the exposure table, Start and End. The rest in **one Advanced fold** whose closed line lists what is inside (gain, offset, bin, limits, centre at start, autofocus, order and rounds, dither, files, sky angle, if it fails). **16 visible controls** with the fold closed.
* **Presets** fill the table client-side, matched to the wheel's filter names; an unmatched one is greyed with its reason ("the filter wheel has no OIII"). No schema change; user presets later.
* **Warnings on their step** (the dry run's `node_id`): an amber line with its fixes on the card, a mark on the strip, the count on the toolbar's *1 warning* (the Check pop-over, shared with Plan). No Dry run tab.
* **Run controls in one place:** the run bar (Ready: *Start the night* + warnings; Running: Pause, Skip target, menu, Stop motion). Editing a running night applies at once with Undo (2026-12-17), said once in the Inspector.
* **One path to add a target:** *+ Add target* opens the map component's **search** (S1's `SkySearch`) as a pop-over; a pick adds it (Undo) and the Inspector asks for a preset. *Choose on the map…* opens **the same map component** over the main area with a `pick` profile (Target tab only, primary *Add to this night*). Plan's quick *+* is the same action.
* **Devices:** laptop Night + 400 px Inspector; iPad landscape Night + 340 px; iPad portrait Night full width, the Inspector an in-panel sheet (the map component's width rule reused); phone: the Run screen, read only (strip, cards, progress; Pause and Stop motion in the compact run bar).
* **Toolbar:** plan picker, *Save* greyed with "saved on the box, revision N" (the owner's decision of 2026-12-21, kept), Undo, Redo, *1 warning*.
* **The detailed sequencer design is kept** (`16-sequence-detail.html`, section 11): *All night* holds the triggers in their fixed order and the default *If it fails*; *End* holds the End area and *If it becomes unsafe*; a *Targets / Every step* switch on the Night shows the same document as the tree (SQ-Run, SQ-Edit) with *+ Add a step…* (SP-Palette) and per-step *If it fails*, *Enabled*, templates; the run bar's *Start the night* opens the Start sheet (warnings read, *Wait for me / Go back to the plan*); the Check pop-over is the dry run (SQ-Dry); the SQ-States are run-bar states.
* **Naming:** "direction A" in this review is NOT the owner's "Sequence layout A" of 2026-12-19 (map main). That layout is redrawn in the new language in `07-sequence-alternatives.html` for a fair comparison (question 1).

**Panels:**

| Panel | Fate |
|---|---|
| `ds.target_form` | **retired** (id never reused). Per-target fields: Inspector; plan fields: the Start, End and All night steps; Solve, Sync, Centre on: Frame; Find a target: Plan; tracking and profile cards: Equipment check lines; Video/Still: dropped; the hand run: Q3 |
| `ds.sequence_tree` | **kept, main area, titled Night**, editable |
| `ds.inspector` | **kept**: presets, the Advanced fold, warnings first |
| `ds.dry_run` | **retired as a tab**; its body is the Check pop-over (toolbar button, also in Plan) |
| `ds.tonight` | **not a Sequence tab**; its strip is drawn inside Night (one component) and on top of the map's Plan tab |
| `ds.run_state` | **becomes the run bar** (all workspaces) + the report card *Run* in Monitor |
| `ds.framing` | **removed from Sequence**; the `sequence` profile retired, a `pick` profile added (section 7) |
| `ds.decision_log` | to Logs (a filter of the Journal) |
| `ds.flip` | out of Sequence (a strip mark and an All night line); a line of Monitor's Run card |

**Directions not recommended** (`07-sequence-alternatives.html`): **B** target table (ASIAIR/SGP: targets left, table right, the tree behind *Steps view*): familiar, but Start/End become second-class and it is a second view of the same document; **C** timeline first (big Gantt, Inspector edits): shows time well, hides filters and progress, every drag needs number twins.

**Sev S1.**

### Equipment
* **Built** (`built/laptop-equipment.png`): a grid of 7 device cards with driver-named buttons and "Rescan" links, 13 more panels (Ready, Polar alignment, Optics, Calibration library, Focus, Safety, Storage, Topology, Roof, Switches, Cover, Camera extras, Connect equipment), most collapsed, 7 "Coming soon". **63 controls.** The owner: "controls in odd places".
* **Now** (`08-equipment.html`, **13 controls**): one list (Optics, Devices, Tasks), one Inspector for the chosen row (camera: cooler, temperature line, Advanced; mount: position, park; focuser: position, Focus; wheel: names; optics: setups). Tasks (polar alignment, autofocus, darks and flats) open a task sheet. Not on screen until built: Roof, Switches, Safety, Topology, Ready, Connect equipment. **Sev S1.**

### Polar alignment, focus, calibration (task sheets)
* **Built:** Polar alignment a collapsed strip in Equipment (since #911 with the bullseye, who turns and the live loop); Focus a strip in Equipment plus *Run a focus loop* and Focus assist under Monitor's picture; Calibration library a 150-word card.
* **Now** (`09-tasks.html`, redrawn after the reconciliation of section 10): polar alignment is **the approved design, not a new one**: the canvas frames PA-Start, PA-Solving, PA-Adjust, PA-Far, PA-Done, PA-Phone with their text, the **bullseye** as the primary display and the **cross-hair on the picture** (ring on a bright star, *put this star here*, the edge arrow when the target is outside) as the secondary one, in the 480 px task sheet beside the live view in Equipment that `polar-alignment.md` already specifies. Only the frame around it follows the language. Autofocus uses the same sheet (V-curve, *Keep 12 400*). **Sev S2.**

### Guiding
* **Built:** "Coming soon" with three dashed boxes. **Now** (`12-guiding.html`): four states of one card (Locked, Learning, Star lost, Off); settings in Equipment's guide camera Inspector (source *Guide camera / Main camera*, exposure, stars, aggressiveness, calibration; Advanced: dither and settle). **Sev S2.**

### Review
* **Built:** Library (search, Up, Manage files, "Nothing here yet"), Viewer "Choose a file", Session report "Coming soon", Storage (340 words), Image history and Uploads strips. **36 controls.**
* **Now** (`10-review.html`, **14 controls**): picture page: Viewer main with chips, Library right (nights > targets > files, target colours); toolbar seg *Recordings / Image history* (a frame table + HFR line); a drive line linking Settings > Storage. **Sev S2.**

### Logs
* **Built:** five panels (Journal, Guide log "Coming soon", Mount commands, Audit, Diagnostics). **Now** (`13-logs.html`): one Journal with a filter seg (All, Warnings, Run, Mount, Guiding, Security), an Inspector for the event, *Make a diagnostic file…* in the toolbar. **Sev S3.**

### Run state and recovery
* **Built:** Run state (Start the plan, the hand run, the rescue grid); the recovery words (L2-6) and, with S3, *Resume* in the Plan tab.
* **Now** (`11-run.html`): the run bar in Ready, Waiting, Running, Paused, Needs you, Ended, and the recovery **sheet** that opens upward from the bar ("What happened / What carries on", *Carry on the night*, *End the night: park*, *Keep it held*; "nothing moves until you choose"). **Sev S1** (where a night is saved or lost).

### Tonight, Month, Projects
* **Built:** Tonight a panel (and a Sequence tab), Month a toolbar pop-over, Projects a panel. **Now:** Tonight = the night strip (one component: Plan tab, Sequence, Monitor, phone); Month = the night picker's calendar; Projects = a Column card. **Sev S2.**

### Settings (Alerts, Wi-Fi, Remote access, Sky)
* **Built:** the modal is good (ADR 0056); small faults C4 (Box row), C15. **Now:** `14-settings.html`, the four sections in the shared parts. **Sev S3.**

### Phone
* **Built** (`built/phone-*.png`): Glance (Run state, Meridian flip "Coming soon", Guiding "Coming soon" with dashed boxes), Live (black), Run (rescue grid, 4 "Coming soon"), More (17 panel titles, duplicates). **Now** (`15-phone.html`): Glance (Run card with strip, Stop motion first, Pause; Guiding; last frame), Live (picture, chips), Run (the night, read only), Alerts, More (workspaces). **Sev S2.**

## 5. One design language

Drawn in `00-language.html`, coded in `ds.css`; every value comes from `web/src/styles.css` (`:root` night tokens, the red theme block) and `web/src/shell/shell.css` (`.ds` density: `--ctl` 32 fine, 36 touch with 44 hit; `--tb-h`, `--sb-h`, `--rail-w`, `--right-def` 372).

* **Tokens:** `--bg #0E0C0B`, `--surface #181513`, `--raised #242020`, `--line #473f3b`, `--line-soft #2b2624`, `--fg`, `--muted #cdc5c0`, `--faint #a39a95`, `--accent #F2652A`, `--ok`, `--warn`, `--bad`, `--info`, `--control-line #6b7380`; red night: strict red (G = B = 0), picture and map included. New: three **target colours** (`--c1..c3`, always with the number).
* **Components:** card (36 px header: title, state badge, one menu; no chevron), row (44 px: number or icon, name, one detail line, badge or action), target card (filter rows with progress), night strip, chip, overlay bar on picture or map, buttons (one primary per region; plain; ghost; Stop motion; greyed = dashed + reason), seg, switch, field, table, Inspector with one Advanced fold, task sheet, in-panel sheet, pop-over, run bar, status bar.
* **Patterns:** three page archetypes; one run bar; one Inspector per document page; warnings on their step + one count; help behind (i); empty = one sentence + one action; nothing "Coming soon" on screen; a column holds at most three cards; one run language (Ready, Waiting, Running, Paused, Needs you, Ended; Start the night, Pause, Resume, Skip target, Park, Abort, End the night now, Stop motion).
* **Count budget** (a review item for every UI pull request): a workspace on a laptop shows **about 25 controls at most** without opening anything; an Inspector at most 16 before its Advanced fold.
* **Help, phone, red night:** help is the (i) pop-over, the guide and the tour; the phone shows status and rescue only (owner, 2026-12-17); every page works in strict red (C16).

## 6. Not reviewed

Fleet (Scopes), the joined scope, Uploads, Session report, Safety, Roof, Switches: not built, not drawn. Calibration's flat wizard is drawn only as "Darks and flats" in the task list.

## 7. Changes to the map component plan (for the map lane)

The component is used unchanged everywhere it appears (overlay search, rail or in-panel sheet by the panel's own width, the map never resized, no floating map-only mode). Five changes, with reasons:

1. **Retire the `sequence` view profile; add a `pick` profile.** Sequence has no map (the owner: "why do we have a map in the sequence page?"). *+ Add target* uses the component's **search** (`SkySearch`) as a pop-over; *Choose on the map…* opens the same component over Sequence's main area with `pick`: search yes, Target tab only, primary *Add to this night*, *Cancel* returns. The map-only control and Sequence's foot bar (sky-map.md Q4) go, replaced by the run bar. S4 edits `ds.target_form`; with this plan the form is retired in K5, so S4 should only drop its *Find a target* if it still exists then.
2. **The workspace column starts hidden behind *Column* whenever the rail would otherwise not dock** (map panel under 880 px with the column open), not only on iPad landscape (accepted default 3). At 1280 x 800 the Plan column (372 px) leaves the map panel at 828 px, so the rail becomes a sheet on the most common laptop. Frame keeps a 300 px column (Last solve, Mount), leaving about 900 px. Affects S6: a width rule, not a device rule.
3. **The Plan tab gets the night strip on top**, and Plan's toolbar loses *Tonight*, *Month* (the night picker's calendar) and *Projects* (to the Column); *Dry run (n)* becomes *n warnings* (the shared Check pop-over). Affects S3's follow-up and the toolbar slot.
4. **Resume belongs to the run bar** (its *Needs you* state and the recovery sheet), not to the Plan tab: S3 (#937) puts *Resume* (asks first, lists what will move) in the Plan tab. Keep S3 as it is (it works and is tested); when K2 lands, the Plan tab keeps the recovery words and the carried-on line, and the *Resume* button moves to the run bar with the same confirmation. Also the detail the map lane noted: with nothing selected the sheet drops to its peek and hides the Target tab's empty text; with the night strip on the Plan tab and the Plan tab opening when nothing is selected, the peek should show the Plan tab's first line instead.
5. **Target colours**: map markers, path and frame use the target's colour and number (`--c1..`), shared with the strip, cards and chips. May need a skyview marker-colour option (a skyview issue if the component cannot colour markers per target).

Unchanged: ADR 0084's layout A, the 880/344 rule, the tabs, `covered`, the phone read-only profile, Mosaic later, the quick + with Undo.

## 8. Slice plan

Ordered; each leaves every page working; web only unless said; serial on `web/src/deepsky` and `web/src/shell`; the map lane's S4 to S6 interleave as noted.

| # | Slice | Panels / ids | Specs that change |
|---|---|---|---|
| **K1** | **Nothing unbuilt on screen; deep-sky words.** Unbuilt panels out of the default layouts (kept in `#kit`; panels.md "not placed until built"); rescue buttons that do nothing are not drawn; idle status sentence from the run language; Settings Box row shows the box's mode; Notifications merged into Alerts; Scopes hidden until the fleet | defaults for `ds.roof`, `ds.power_box`, `ds.connect`, `ds.ready`, `ds.safety`, `ds.topology`, `ds.uploads`, `ds.session_report`, `ds.guide_log`, `ds.framing_numbers`, `ds.last_solve`, `ds.decision_log`, `ds.guiding` (until built), `ds.flip` strip | `deepsky.spec.ts` (every panel in its place → every *placed* panel), `deepsky-panels-*.spec.ts`, `polish-*.deepsky.spec.ts`; tour anchors |
| **K2** | **The run bar** (a shell slot under the workspace, every workspace, compact on a phone); Run state becomes the *Run* report card in Monitor; the map-only foot bar and Run state's button grid go; *Resume* moves here (change 4); the hand run per Q3 | `ds.run_state` (bar + card), shell slot | `night.deepsky`, `plan-start`, `run-recovery`, `sequence-map` (foot bar), shell layout tests |
| **K3** | **Card chrome**: badge in the frame header, no chevron in default layouts, a column of at most three, strips only with a live summary; the (i) pop-over replaces inline help lines (keys kept, moved) | shell `PanelFrame`, every panel's summary | `polish-clipping`, i18n check |
| **K4** | **Sequence: Night in the main area** (the tree, editable, titled Night), the Inspector on the right; the map, Tonight tab, Dry run tab, Flip and Decision log strips leave Sequence; toolbar keeps the greyed *Save* ("saved on the box, revision N"); the *Targets / Every step* switch, the Start sheet and the Check pop-over of `16-sequence-detail.html` | `ds.sequence_tree` → main; `ds.inspector`; `sequence` profile retired; `ds.dry_run` → Check pop-over | `sequence-tree`, `sequence-inspector`, `sequence-map` (deleted), `dry-run`, `tonight` |
| **K5** | **Inspector: presets, the exposure table, Start/End, the Advanced fold, warnings first**; Start, End and All night steps editable; the Target form retired | `ds.target_form` retired (row moves to "Retired") | `target-form.deepsky.spec.ts` → `inspector-*`, `plan-run-edit`, `sequence-history` |
| **K6** | **+ Add target** with the component's search, *Choose on the map…* (`pick`), a preset on add | map component `pick` profile (map lane, after S4) | new `sequence-add.deepsky.spec.ts` |
| **K7** | **Equipment: list + Inspector + tasks**; Storage leaves Review and Equipment (a link to Settings); the task sheet with Polar alignment first, then Autofocus, then Darks and flats | `ds.devices` (list), `ds.optics`, `ds.camera_extras`, `ds.focus`, `ds.calibration`, `ds.polar`, `ds.cover` as Inspector bodies or tasks; `ds.storage` off the workspaces | `deepsky-panels-devices`, `-equipment`, `-calibration`, `-focus`, `-mount` | **Built 2026-12-22 (first slice):** the list and the one Inspector (tasks open in the Inspector); left: the 480 px task sheet, PA cross-hair and PA-Done, the camera's Advanced fold, task badges, Storage leaving Review (K8's page). |
| **K8** | **Monitor and Review as picture pages**: the mode switch, test bar and chips on the picture; Image history card; Review's Viewer main, Library right, *Image history* view | `ds.live_view`, `ds.image_history`, `ds.library`, `ds.viewer` | `deepsky-panels-review`, `night.deepsky`, focus specs |
| **K9** | **Phone and Logs**: More lists workspaces; Glance as drawn; Logs one Journal with filters + Inspector | `ds.journal`, `ds.mount_log`, `ds.audit`, `ds.diagnostics` | `deepsky.spec.ts` phone part, `deepsky-panels-logs` |

Map lane in parallel: S4, S5 (Frame tab), S6 (as a width rule, change 2), plus changes 3 to 5 as follow-ups. Order: K1 and K2 first (the shell, not the map); K4 after S4 (both touch Sequence and the Target form); K6 after S4. Every K-slice updates panels.md, the guide (`docs/guide/deep-sky.md`), the i18n keys (en, es, fr) and the tour anchors; none touches `crates/server/src/engine*` or adds a route.

## 9. Open questions for the owner (recommended default first)

1. **Sequence direction A** (the night document + one Inspector, no map; B and C drawn for comparison)? **This overrides the owner's decision of 2026-12-19 (Sequence layout A: map main, plan in a tabbed side panel, *Map only*) and sky-map.md Q3, Q4, Q10, Q12**: see section 12, O1. Both are drawn in `07-sequence-alternatives.html`. *Recommended: direction A of this review; keeping layout A of 12-19 is a valid answer, and then only K4 changes (the Night document becomes tab 1 of the side panel).*
2. **No map in Sequence** (same override as 1, O1): the Inspector shows the target's curve and *Show in Plan*; *Choose on the map…* opens the same map component as a picker. *Recommended: yes.*
3. **The hand run** (*Start N frames*, given a run id in #931): keep it as Monitor's test bar *Save N frames* (Image history lists them), not in Sequence? *Recommended: yes* (a one-target night covers the rest). Alternative: retire it.
4. **One run bar** at the foot of every workspace (replacing Run state's buttons, the map-only foot bar, Plan's Start and the Plan tab's Resume)? *Recommended: yes.*
5. **Unbuilt panels not drawn at all** (no "Coming soon" on screen; they stay in `#kit` and panels.md)? *Recommended: yes* (amends shell.md's registry pattern and panels.md's "coming soon" state).
6. **Built-in exposure presets** (LRGB, L only, SHO, Ha + OIII, Colour camera, Custom), user presets later? *Recommended: yes.*
7. **Equipment as one list + Inspector**, with polar alignment, autofocus and darks and flats as task sheets beside the live picture? *Recommended: yes.*
8. **Order**: K1 and K2 now (quick relief on the Pi), then K4 to K6 (Sequence), then K7 to K9; the map lane continues with the changes of section 7? *Recommended: yes.*

Added after the reconciliation with the earlier designs (sections 10 to 12), only for real conflicts:

9. **The Target form's grid (SQ-Form)**: retire it in favour of target cards + Inspector presets, or keep it as a third view of the Night? *Recommended: retire* (O2).
10. **Solve and Sync**: in Frame's Last solve card only, or also in the target's Inspector? *Recommended: Frame only*; the night has *Centre at start* (O4).


## 10. Reconciliation: polar alignment (designed, built, here)

Sources: `docs/project/deep-sky/polar-alignment.md` (screens approved 2026-12-17), the canvas frames PA-Start, PA-Solving, PA-Adjust, PA-Far, PA-Done, PA-Failures, PA-Phone ([canvas](https://claude.ai/artifact/5LWxh2ZTXasRSdvwARJuMH)), `polar-alignment-proposal-2026-12-17.md`, panels.md row `ds.polar`; built: #894 (pure pieces), #899 (server: `/api/polar/check`, the bullseye in the answers), #911 (screen: `PolarAlign.tsx`, `PolarBullseye.tsx`, `deepsky/polar.tsx`), routes `/api/polar/plan|measure|adjust|check`. "Here" is `09-tasks.html` after this reconciliation (the first version drew its own "4.2′ off" sheet without the bullseye: withdrawn).

| Element | Designed | Built (origin/main, simulators only) | Here | Verdict |
|---|---|---|---|---|
| Where it opens | 480 px task sheet beside the live view, from Equipment's Polar alignment panel | inside the `ds.polar` panel body (an Equipment strip); no sheet | task sheet beside the live view in Equipment | **kept as designed**; built is a gap (K7) |
| Opened from | the Polar alignment panel | the panel | a *Tasks* row of Equipment's list | **changed**: Equipment becomes list + Inspector (Q7); same sheet |
| Pre-checks (PA-Start) | six check lines (stars, solver, site and clock, mount equatorial and not parked, nothing else moving, focus warning) | one greyed reason at a time (mount, camera, solver, Still mode, press Expose, site, the check's refusal) | the six lines as drawn | **kept**; built partial |
| Saved per optical setup, Restore settings | settings + last 20 results per setup; Restore loads settings only | no | PA-Start and PA-Done lines | **kept**; missing in build |
| Start position, turn W/E, step, exposure | near the pole; west/east; 30° (60° total); 2 s bin 2 | position plan from `/api/polar/plan`; no direction or exposure choice in the panel (from reading) | as PA-Start | **kept**; built partial |
| Who turns | the box (timed RA-axis move only, up to 60°, about 1°/s, confirm, Stop motion) or by hand | the box = a **confirmed Go to** to each planned position (checked by `/api/polar/check`); by hand = three positions, nothing moves | as designed ("RA axis only, up to 60°") | **kept as designed**; the built Go to is an interim: the engine operation (timed RA move, `/api/polar/start|continue|return|updates|saved|finish`, the simulator's polar axis) is **not built**, blocked by the ADR 0068 move window |
| Solving (PA-Solving) | three points, tries 1 to 3, longer exposure on a failed try, near the last point then blind, the sheet can close (status bar keeps it) | *Solve and keep n* per point, "Solving" | as PA-Solving | **kept**; built partial |
| Fit and geometry | Gauss-Newton screw solve; residual check; `|v·north| ≥ 0.3` else *Return to start* | maths and residual built (#894, #899); not shown | "Fit: 3 points, 60° of turn, check 0.4′" line | **kept** |
| **Bullseye** (primary) | pole at the centre, axis as a dot, x = az·cos(lat), y = alt; four auto-scaling rings 10° to 30″ with hysteresis; dashed good-enough circle (2′); shapes not hue; too high/low, W/E | **built** (#894 scales, #911 `PolarBullseye`) | drawn as PA-Adjust and PA-Far | **kept, built** |
| Altitude and azimuth numbers | big numbers with arrows and the screw named ("Too low: raise it · altitude screw") | a list: raise/lower axis n′, move east/west n′, total | as PA-Adjust | **kept**; built shows text without arrows (small gap) |
| **Cross-hair on the picture** (secondary) | ring on a bright star, its target spot (*put this star here*), the edge arrow "target is outside: 3° 40′ this way", a chip when paused | **not built** | drawn on the live view in PA-Adjust and PA-Far | **kept as designed; missing in build** |
| Live loop | every 4 to 8 s; trailed picture skipped; a jump over 30′ waits for a second solve; dimmed after 30 s; *Pause updates*; stop after 15 min | **built** (#911) | "✓ 3 s ago", *Pause updates*, *Measure again* | **kept, built** |
| Far off (PA-Far) | rings 5°, "move the tripod if a screw reaches its end", good-enough too small to draw | rings scale (built); hint not | as PA-Far | **kept** |
| Done (PA-Done) | last live value, previous and new, *Repeat…* (three new solves back along the arc), *Save to setup*, Restore cannot turn the screws back, then *Solve and sync* and a new guiding calibration, tracking restored, *Send home…*, *Finish* | *Start over* only | as PA-Done (without *Send home…*, which is the mount's, in its Inspector) | **kept**; *Send home…* moved to the mount Inspector (the sheet's footer keeps one primary); missing in build |
| Failures (PA-Failures) | cannot start (greyed with reasons), no solve after 3 tries, cloud while adjusting, a limit in the way, meridian rule, stopped by Stop motion, mount did not stop or link lost, turning by hand | cannot-start reasons; the check's refusal (limits, meridian, Sun) as the reason; stale value | **not redrawn**: the canvas frame PA-Failures is the reference, content unchanged | **kept as designed (by reference)** |
| Stop motion in the sheet | footer, always | the shell's Stop motion (not in the panel) | footer of every step | **kept** |
| Run bar while the sheet runs | (not designed) | n/a | hidden while the sheet owns the mount; the status bar says "Polar alignment in progress" | **added** (frame only): one Stop motion in reach, and a run cannot run during alignment |
| Phone (PA-Phone) | one status line, the numbers, "Controls are on the tablet", Stop motion | no | as PA-Phone | **kept**; missing in build |
| Solar profiles | greyed: "Polar alignment needs stars" | deep-sky mode only (moved out of the solar screen) | deep-sky only | **kept** |
| Open questions of polar-alignment.md (true vs refracted pole, good-enough threshold, manual mode in the first build, #430 limits) | open | partly decided in code (refraction built, 2′ default) | unchanged | **not decided here** |

**What K7 must do for polar alignment:** move the built body into the task sheet, add the cross-hair overlay, PA-Start's checklist and choices, PA-Done (Repeat, previous and new, save and restore per setup), PA-Phone; the timed RA move waits for the ADR 0068 window. Nothing in the approved screens is redesigned.

## 11. Reconciliation: the sequencer's features, gaps and mockups

Sources (abbreviations used in the table): **NP** `deep-sky-nina-parity-2026-12-17.md` (141 items: 97 designed, 41 given a home, 3 replaced); **UG** `deep-sky-unguided-gaps-2026-12-17.md`; **PM** `deep-sky-panel-map-2026-12-17.md`; **SQ** `deep-sky/sequencer.md`; **PW** `deep-sky/plan-workspace.md`; **UN** `deep-sky/unattended-nights.md`; **PR** `deep-sky/persistent-run.md`; **EH** `deep-sky/error-handling.md`; **C** the canvas frames SQ-Form, SQ-Run, SQ-Edit, SQ-Dry, SQ-End, SQ-States, SP-Palette, SP-Pickers, Workflows; **M19** `mockups-deepsky-sequence-monitor-2026-12-19/` (seq-A, mon-C); **WT** the walkthrough decisions of 2026-12-20; **DF** `darks-flats-guided-proposal-2026-12-15.md`; lanes L2, L3, L8. "Here" names the page of this set (`05`, `06`, `07`, `11`, `16`, …), the panel and the control.

| Feature, gap or decision | Source | Built | Here (page, panel, control) | Verdict |
|---|---|---|---|---|
| One document: the form generates the tree; editing either edits the same versioned JSON | SQ, C SQ-Form | PL1/PL2 #862 (plan document, compiler) | the Night panel: *Targets* view (cards) and *Every step* view (the tree) of the same document (`05`, `16` frame 3) | kept |
| Areas Start, Targets, End (End is the finally) + global triggers | SQ, C SQ-Run | runner (L2-4 #919 End after an error) | Night: Start, targets, End, All night rows; Inspector for each (`05`, `16` frames 1, 2) | kept |
| Containers sequential, parallel, if, loop, target | SQ, NP | in the document | *Every step* view (`16` frame 3: "In parallel", "If the Moon is down") | kept |
| Target form grid (targets × filters × counts, night settings) | C SQ-Form, SQ | built as the hand-run form `ds.target_form` (69 controls) | the grid is replaced by the target cards (one row per filter) + the Inspector's preset and table; night settings go to Start, End, All night | **changed** (owner's complaint about the form). **O2** |
| Per-step gain; autofocus every N frames (off by default) | WT 5 | in the built form | Gain column of the Inspector's exposure table; *Autofocus at start and every N frames* in the Advanced fold (`05`, `06` frame 4) | kept (place changed) |
| Presets (LRGB, L only, SHO, Ha + OIII, Colour) | this review | no | Inspector (`05`, `06` frame 2) | added (Q6) |
| Target start times (not before, at a time, end rule) | WT 6, PW (e) | PL3 #868 | Inspector *Start* / *End*; card header times; night strip (`05`) | kept |
| *Use as target* explicit, on the object card | WT 2, map-component.md | S2 #910 | Plan, map rail Target tab, *Use as target* (`03` frame 2) | kept |
| Centre at start; single *Solve* and *Sync* buttons | WT 4 | in the built Target form | *Centre at start* in the Advanced fold; *Solve now*, *Sync the mount* in Frame's Last solve card (`04`) | **moved** (the buttons act on the mount, not on the night). **O4** |
| Constraints: altitude min/max, horizon, Moon, Sun, time, meridian, safe | SQ, C SP-Pickers | partly (altitude, Sun) | Inspector Advanced (*Lowest*, *Moon at least*); conditions in *Every step* and *+ Add a trigger…* | kept |
| Interrupt a frame when a condition ends: finish, abort, retake later | SQ, C SP-Pickers | no | All night, Advanced fold line (`16` frame 1) | kept |
| Triggers in fixed order: unsafe, flip, recentre, autofocus, dither; flip guard | SQ, C SQ-End | flip limit (L2-3 #918) | All night Inspector, five numbered rows + the flip-guard line (`16` frame 1) | kept |
| *If it fails* per step: attempts, retry delay, timeout, cancel deadline, then (continue, skip block, skip to End, abort) | SQ, EH, decision 2026-12-21 | `on_error.then` on a target and in the defaults (L2-7 #930) | default in All night; per target in its Advanced fold; per step in *Every step*'s Inspector (`16` frames 1, 3) | kept |
| Disable a step (`disabled`) | NP (missing → 0.1) | no | *Enabled* switch in the step Inspector (`16` frame 3) | kept |
| Templates (save as, link) | C SQ-Edit, NP | no | *Save as template…* in the step Inspector (`16` frame 3); linked templates later | kept (later) |
| Step palette (every kind; dashed = later) | C SP-Palette | no | *+ Add a step…* pop-over, first-release kinds only (`16` frame 2) | **changed**: later kinds are not listed on screen (Q5); they stay in the design |
| Trigger and condition pickers | C SP-Pickers | no | *+ Add a trigger…* (All night) and conditions in *Every step* | kept (pop-over not drawn; content as SP-Pickers) |
| End area: stop guiding, Park or Send home, warm, notify; a mount without a park uses the box's position | SQ, C SQ-End, ADR 0074 | park/home commands | End Inspector (`16` frame 2) | kept |
| On unsafe: park, wait (deadline), unpark and recover; no roof control | C SQ-End, UN | no safety source yet | End Inspector, *If it becomes unsafe* (`16` frame 2) | kept |
| *Unpark after an unsafe period* on by default (2026-12-21) | UN | no | Start sheet switch, End Inspector line (`16` frames 2, 4) | kept |
| Validation: a blocking error refuses Start; no *start anyway* | SQ, C SQ-States | PL3 | run bar *Cannot start* with *Go to the step* (`16` frame 6) | kept |
| Dry run on a model night, every skip explained; "If the power is cut at 02:00" | C SQ-Dry, UN | PL3 #868 (`ds.dry_run` tab) | the toolbar's warning count opens **Check** (`16` frame 5); warnings also on their step | **changed**: a pop-over, not a tab. Part of **O1** |
| Warnings read and logged before Start; "Start moves the telescope: check the cables" | C SQ-Dry | partly | Start sheet (`16` frame 4) | kept |
| Where Start lives (README open item 1: Dry run panel or Run state) | C SQ-Dry, README | Run state | the run bar's *Start the night* + the Start sheet | proposes an answer to an **open** item (Q4) |
| *Wait for me* / *Go back to the plan*, chosen per run at Start, lowered any time | UN, PR | no | Start sheet (`16` frame 4); *Details* lists the limits | kept |
| Resume after a restart only if nothing has to move; otherwise *Resume…* explains; half frame not counted | SQ, PR, C SQ-States | L2-6 #926 words; S3 #937 *Resume* in the Plan tab | run bar *Needs you* + recovery sheet (`11`, `16` frame 6) | kept; the button's place **moves** (section 7, change 4; Q4) |
| Pause finishes the frame and keeps guiding; *Pause until a time* | SQ, UN W6 | Pause (run) | run bar *Paused until 00:30* (`16` frame 6, `11`) | kept |
| All guide stars lost: keep exposing, tag unguided | SQ (2026-12-17) | runner | run bar *Unguided* (`16` frame 6); Guiding card *Star lost* (`12`) | kept |
| Unsafe while running | C SQ-States | no | run bar *Unsafe* (`16` frame 6) | kept |
| A mount fault / camera stalled 120 s leaves the run waiting for a person | EH, L2-2 #905, L2-5 #925 | built | run bar *Needs you* (`11`) | kept |
| Tracking off at the flip limit for an errored or waiting run | L2-3 #918 | built | not a control (server rule); said in the *Needs you* sentence | kept |
| Edit while running applies at once with Undo; running step locked | SQ, C SQ-Edit | L8d-3 #921 Undo/Redo; L2-1 #897 locks | toolbar Undo/Redo; "this step is locked" in the Inspector (`16` frame 3) | kept |
| *Save* greyed, "saved on the box, revision N"; named snapshots later | decision 2026-12-21 | built | toolbar of Sequence and Plan (`03`, `05`) | kept (the first version had replaced it: corrected) |
| Run state: per-filter counts, guiding, next, *Stop motion*, *Pause*, *Park…*, *Abort…*, *Skip this step*, *Refocus* | C SQ-Run, SQ | `ds.run_state` | run bar (Pause, Skip target, menu: Refocus, Park, Abort, End the night now; Stop motion) + Monitor's Run card | **changed**: a bar, not a panel under the tabs. **O3** (Q4) |
| Decision log with reasons | C SQ-Run, NP | `ds.decision_log` strip | Logs, *Run* filter of the Journal; the last reason in Monitor's Run card | **moved** (Q5 area; part of O3) |
| Meridian flip panel | PM | `ds.flip` strip | a mark on the night strip, a line of the Run card, an All night row | **moved** |
| Tonight timeline | L8a-1 #907, PW | `ds.tonight` (also a Sequence tab) | the night strip at the top of the Night and of the map's Plan tab | **changed** (one component). Part of **O1** |
| Month (choose the plan's night) | L8a-2 #924 | toolbar pop-over | the night picker's calendar (`03` frame 4) | kept (place) |
| Projects (targets over coming nights) | L8a-3 #927 | panel | Plan's *Column*, Projects card (`03` frame 3) | kept |
| Hand run (*Start N frames*) gets a run id | decision 2026-12-21, L2-8 #931 | built | Monitor test bar *Save N frames* (Q3); Image history lists them | **moved** (Q3) |
| Image history (a record per frame of a run) | L8c step 2 #906, NP | built | Monitor card (HFR line) and Review's *Image history* view (`01`, `10`) | kept |
| Autofocus with curve view (hyperbola fit, outliers) | NP, L8c #896 | maths only | task sheet (`09`); All night trigger; *Autofocus* step | kept |
| Alerts / notifications (needs you stays until read, one repeat after 10 min) | NP, #901, #928, README | built | Settings > Alerts (`14`), phone Alerts (`15`), *Notify* step | kept |
| Darks and flats as a guided line (Flat, Flat dark, Dark; Take new, Choose, Skip) | DF | partly (capture routes, library) | Equipment task *Darks and flats*; *Darks and bias*, *Flats* steps in the palette; "No master dark" note in Check | kept (by reference; not redrawn) |
| Calibration library with the missing-darks check | NP 111, 112 | `ds.calibration` | Equipment Inspector; Check's note (`16` frame 5) | kept |
| Sub-exposure helper; target library; interop imports | NP (later) | no | not drawn | later, unchanged |
| Expressions, scheduler block, dome, switches, roof, custom scripts | NP, C SP-Palette (dashed) | no | not on screen until built (Q5) | later, unchanged |
| UG gaps: #515 Still-mode start, `OBJECT` and folder name, FITS cards, re-centre loop, star autofocus, flip by coordinates, end at dawn/altitude, dither between subs | UG | mostly fixed by L2/L8 lanes and the plan runner | not UI items; End *Ends at dawn*, All night rows, Centre at start show their results | n/a (engine) |
| Sequence layout A: map main, plan in a tabbed side panel, *Map only*; the map shows the whole plan and never moves (Q3); map-only foot bar with Stop motion and Pause (Q4); tree as tab 1 (Q10); resizable right column (Q12) | M19 seq-A, sky-map.md, owner 2026-12-19/20 | P2, sequence profile, S-slices | **not used**: no map in Sequence; layout A redrawn for comparison in `07` | **override. O1** (Q1, Q2) |
| *Use this framing for target n* / *Rotate to match* on the Sequence map | M19 seq-A | moved to Frame (sky-map Q6) | Frame tab (`04`) | kept (already decided Q6) |
| Monitor C: one view following the sequence, Focus-assist overlay, focus loop as a button, no Video | M19 mon-C, owner 2026-12-19 | partly | `01`: *Follows the run* / *Focus assist*, *Loop* in the test bar, no Video | kept |

**Changes against the earlier mockups, with the reason** (each links the earlier frame):
* [seq-A-laptop](mockups-deepsky-sequence-monitor-2026-12-19/seq-A-laptop.html): map main → Night document main; tabs Plan/Inspector/Dry run → Inspector beside the Night + Check pop-over; *Start sequence* → the run bar. Reason: the owner's "why do we have a map in the sequence page?" and the map's jobs moved to Plan and Frame (ADR 0084). **O1.**
* Canvas SQ-Form: the targets × filters grid → target cards with filter rows + Inspector presets. Reason: the built form became 69 controls; cards show progress too. **O2.**
* Canvas SQ-Run, SQ-Edit, SQ-End: the Run state panel → run bar; the Decision log → Logs. Content unchanged. **O3.**
* Canvas SQ-Dry: the Dry run panel → Check pop-over (content unchanged, plus the power-cut walk). Part of O1.
* Canvas SP-Palette: dashed "Coming soon" kinds not listed. Q5.
* The built Target form's *Solve*, *Sync to this solve*, *Centre on* → Frame. **O4.**
* README's superseded list already says the tree as the main area (SQ-*, WS-Sequence) was replaced by layout A; this design brings the document back to the main area (as cards by default, the tree one switch away). Part of O1.

## 12. Overrides that need the owner (not decided here)

Each is something the owner decided or approved that this design changes. The recommended answer is first; "keep" is always a valid answer and the slices change as noted.

* **O1. Sequence layout A of 2026-12-19** (map main, plan in a tabbed side panel, *Map only*; sky-map.md Q3, Q4, Q10, Q12; the dry run and Tonight as tabs). This design removes the map from Sequence and puts the Night document in the main area. = **Q1 and Q2.** If kept: the Night document (cards, *Every step*) becomes tab 1 of the side panel, the Inspector tab 2, Check stays a pop-over; K4 shrinks to that; section 7 change 1 is withdrawn.
* **O2. The Target form as the generator view** (canvas SQ-Form, sequencer.md "the Target form generates the tree"). This design keeps the one document and the generation, but replaces the grid with target cards + Inspector presets and retires `ds.target_form`. Question (new, **Q9**): *retire the grid view (recommended), or keep it as a third view of the Night ("Grid", targets × filters)?*
* **O3. Run state as a panel under the tabs, with Start** (sequencer.md layout A; SQ-Run's Run state and Decision log). This design: the run bar + Monitor's Run card; the Decision log in Logs. = **Q4** (which also answers README open item 1, "where Start lives").
* **O4. Walkthrough decision 4: single *Solve* and *Sync* buttons** (built in the Target form). This design keeps the decision but places them in Frame's Last solve card; the night keeps *Centre at start*. Question (new, **Q10**): *Solve and Sync in Frame only (recommended), or also in the target's Inspector?*
* **O5. The hand run in Sequence** (decision 2026-12-21: it gets a run id). Kept as a feature; moved to Monitor's test bar. = **Q3.**
* **Not overrides (checked):** Monitor C (kept as decided); *Save* greyed (kept, corrected in this version); per-step gain and autofocus every N (kept, Inspector); start times, explicit *Use as target*, both guide sources (kept); polar alignment screens (kept as approved, section 10); *Unpark after an unsafe period* on by default, *Wait for me* default (kept).

