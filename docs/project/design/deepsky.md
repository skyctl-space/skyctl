# Deep sky: the design language

**Read [DESIGN.md](../../../DESIGN.md) first** (palette, type, badges, red theme). This page is the deep-sky part: `web/src/deepsky/` and the shell `web/src/shell/`. It writes down the language the owner approved on 2026-12-21 so that it is not lost again: the cohesive mockups ([deep-sky/cohesion/](../deep-sky/cohesion/index.html), page `00-language.html` first; their review is [deep-sky/cohesion/README.md](../deep-sky/cohesion/README.md)), the EAA mockups ([mockups-deepsky-eaa-2026-12-21/](../mockups-deepsky-eaa-2026-12-21/index.html), the owner: "very cohesive, looked great": **the benchmark for the look**), the map component, layout A ([mockups-deepsky-map-2026-12-21/](../mockups-deepsky-map-2026-12-21/index.html), M8 to M10; [ADR 0084](../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md)) and Monitor C and Sequence A of 2026-12-19 ([mockups-deepsky-sequence-monitor-2026-12-19/](../mockups-deepsky-sequence-monitor-2026-12-19/index.html); Sequence A was later redrawn as the night document in cohesion page `05`). The rules of behaviour (verbs, budgets, greyed with a reason) are the "Deep-sky UX rules" of [ui-guidelines.md](../ui-guidelines.md#deep-sky-ux-rules-so-small-decisions-are-not-needed); what each panel does is [deep-sky/panels.md](../deep-sky/panels.md).

**How to use this page.** Each element below names the class or component to use and a picture. "Not built yet" means: the approved drawing exists, the code does not; build it as drawn (the class names in the mockups' `ds.css` are a sketch, not product code: map them onto the shell's tokens). The open list is [design-gap-2026-12-22.md](../design-gap-2026-12-22.md). A screen that differs from its mockup without the owner's decision is not done.

## Who and where

An imager planning and watching a whole night, on an **iPad or a laptop** (the working screens, 1024 to 1440 wide, mouse or touch). The **phone shows status and the rescue set only** (owner, 2026-12-17): Glance, Live, Run (read only), Alerts, More (the workspaces read only), and the run bar's buttons. Nothing is edited on a phone. Long exposures only: **there is no video mode in deep sky** (no Video / Still switch, no fps, no "ms", no solar words; owner, 2026-12-19 and 2026-12-22). Search stays usable during a run: frames are long exposures, not a high-frame-rate stream.

## The screen

```
+--------------------------------------------------------------------------+
| mark | scope chip (box name, mode) | link dot | bell  theme  ?  gear      |  top bar, 44 px: nothing else
+------+-------------------------------------------------------------------+
| rail | toolbar of the workspace (quiet)                                   |
| 72px | main area (picture, map or document) | right column, 372 px:      |
| Plan |  chips over it                        |  at most THREE cards      |
| Frame|                                        |                           |
| Seq. |                                        |                           |
| Mon. |                                        |                           |
| Rev. |                                        |                           |
| Equip|                                        |                           |
| Logs +-------------------------------------------------------------------+
|      | run bar, 48 px: badge, sentence, progress, <=3 buttons, menu, Stop motion
+------+-------------------------------------------------------------------+
| status bar, 30 px: run sentence · guiding · Moon · free space · clock · box · version
+--------------------------------------------------------------------------+
```

Picture: `deep-sky/cohesion/shots/01-monitor.png`. Code: `Shell.tsx`, `Workspace.tsx`, `shell.css` (`.tb`, `.rail`, `.ws-docks`, `.ws-right`, `.ws-foot`, `.sbar`), `deepsky/runbar/RunBar.tsx`.

**Three page archetypes; every workspace is one of them.**
- **Picture page** (Monitor, Review, EAA): the picture is the main area, chips on it, at most three cards on the right. `01-monitor`, `02-eaa`, `10-review`.
- **Map page** (Plan, Frame): the one map component fills the main area with its search and its own rail (tabs Target, Plan, Frame); the workspace column only for what is not about the map, behind **Column**. `03-plan`, `04-frame`, map `08-component-laptop`.
- **Document page** (Sequence, Equipment, Logs): a list or document in the main area, ONE Inspector on the right. `05-sequence`, `08-equipment`, `13-logs`.

Plus the run bar at the foot of all of them, task sheets (480 px, over the right side) for multi-step jobs, and Settings as the modal. Rail order never changes: Plan, Frame, Sequence, Monitor, Review, Equipment, Logs.

## Elements

| Element | The rule | Use | Picture |
|---|---|---|---|
| Top bar | Mark, scope chip (box name over its mode), link dot and word, bell, theme, help, gear. Nothing else: no role chip, no host name as a title. | `.tb`, `.switcher`, `.tb-link` (built); bell: **not built yet** | `00-language`, any page |
| Rail | 72 px, icon over a word, active item raised with an ember bar at its left; a dot (`--warn`) when a workspace needs you. | `.rail`, `.nav-item.on` (built) | `01-monitor` |
| Card | Header 36 px: title, ONE state badge at the right, one `⋯` menu. No collapse chevron on the default layout. A card with nothing to show is not drawn. At most three per column. | `PanelFrame.tsx` (`.pf`, `.pf-head`, `.badge`, `.pf-menu`) (built) | `00-language` "Card" |
| State badge | Uppercase word, pill, coloured border, no fill. Same words everywhere: Running, Done, Locked, Needs you, Waiting, Failed, Connected, In use, To do, N missing. | `.badge`, `.runbar-badge`, `.eq-badge`, `.run-badge` (built; four classes for one thing: merge) | `00-language` "Badges" |
| Row | 44 px: number or icon, name, ONE line of detail, a badge or one action, a menu. Selected: ember border. A warning is an amber line with a triangle under its row, never a pill on every row. | `.eq-row` (built for Equipment), `.tn-targets` (Plan); a shared row: **not built yet** | `08-equipment`, `03-plan` |
| Buttons | One primary per region (while idle: only the run bar's). Greyed = dashed with its reason once, naming a real place; when the fix is one tap the reason IS that button. Nothing "coming soon" is drawn. | shell buttons, `.rescue`, `button.stop` (built) | `00-language` "Buttons" |
| Run bar | The one place for Start the night, Pause, Resume, Skip target, Stop motion; Park, Abort, End the night in its menu. Badge, a two-line sentence (what now, what next), a progress bar, at most three buttons and a menu, **Stop motion last, never greyed**. | `RunBar.tsx` (`.runbar`, `.runbar-badge`, `.runbar-more`) (built; the progress bar and the second line: **not built yet**) | `11-run`, `00-language` "Run bar" |
| Status bar | One line: the run sentence, guiding, Moon, free space, clock, box and version. Never "Ready to record". | `.sbar` (built; deep-sky contents: **not built yet**) | `01-monitor` foot |
| Chips on the picture | What comes and goes is a chip over the picture (ADR 0022): target (with its number), frame and filter, HFR, stars, temperature; EAA counts. Never moves a control. | `.lv-chip`, `.lv-chips` (built) | `01-monitor`, EAA `shots/e1-eaa-view-laptop.png` |
| Picture modes | Two-way switch on the picture: **Follows the run**, **Focus assist**. EAA adds **Stack / Last frame**. No Video, no Still. Idle: a test exposure is ONE bar on the picture ("Test 5 s · Take one · Loop"), not rows of controls under it. | `.lv-tools` `.mode-seg` (built in part); the switch as drawn and the idle bar: **not built yet** | `01-monitor`, mon-C `shots/mon-C-tablet-follows.png` |
| Exposure bar | A pill over the foot of the picture: "Exposing frame 24 · 36 of 60 s", progress, "New picture in 24 s". | `.exp-progress-body` in `LiveView.tsx` (built) | `01-monitor` |
| Target number and colour | Every target has its number AND its colour in every view: map marker, night strip bar, card, row, chip. Disc 22 px, number in dark ink. Colour is never alone (the number carries it in red night). Colours of the sample night: 1 `#e8894f`, 2 `#5fd8ee`, 3 `#b48cff`; **the palette for a 4th target and beyond is not decided: ask the owner**. | **not built yet** (map markers are numbered, `plan/markers.ts`, without colour) | `00-language` "Target colours", `03-plan` |
| Night strip | ONE component: dark to dawn as a gradient, targets as numbered bars in their colours, the flip as a dotted amber mark, now as a white line, Dark / 00:00 / Dawn labels, the Moon as a thin line. Drawn in Plan, Sequence, Monitor's Run card and the phone's Glance and Run. | `plan/Tonight.tsx`, `timeline.css` (`.tn-*`) is built in Plan only, with ember-outlined bars; as drawn and in the other places: **not built yet** | `00-language` "Night strip", `01-monitor` Run card |
| Graph with one big number | A card that watches something has a small graph (84 px, dark plot ground) and ONE 24 px number with its unit and a muted detail line: Guiding "0.62″ RMS · RA 0.48 · Dec 0.39 · 6 stars"; Image history (HFR line, dashed mark at autofocus); the cooler's last hour in the Inspector; Live stack "48 frames 8 min of light". | `.big` in the mockups; built: Image history's line (`history/index.tsx`, `.vcurve`) without the number, Guiding as a list (`.ds-facts`): **not built yet** as drawn | `01-monitor`, `12-guiding`, `08-equipment` |
| Inspector | ONE editor on the right of a document page; simple first, then an **Advanced** fold whose closed line says what is inside ("gain 100 · bin 1 · above 30°"). At most 16 controls before Advanced. | `sequence/Inspector.tsx` (`.seq-advanced`), `devices/Equipment.tsx` (`.eq-inspector`) (built) | `05-sequence`, `08-equipment` |
| Help | An (i) pop-over or the panel's `?`, never paragraphs under each control. | `PanelHelp.tsx`, `registerHelp` (built) | `00-language` "Help" |
| Empty, warning, error | Empty: one sentence and one action. Warning: amber line where it applies and its count in the toolbar (the Check pop-over). Error of an action: under the control. Background trouble: a status-bar message. | partly built; empty states still say "coming soon" in places | `00-language` "Empty, greyed…" |
| Task sheet | Polar alignment, Autofocus, Darks and flats open a 480 px sheet over the right side, beside the live picture: step dots, the one big result, at most two buttons. Polar alignment as approved (bullseye, cross-hair on the picture, edge arrow). | `.eq-sheet`, `.eq-task` (built, K7c) | `09-tasks` |
| Map | Search floats top left on the map (`/` focuses it), chips under it (Tonight's best, Searched before, My lists, Solar system); Layers, zoom on the map; the component's rail with underlined tabs Target, Plan, Frame, docked at 880 px or more, an in-panel sheet below. Looking never changes anything; Go there now asks and the box decides (ADR 0070). | `MapSearch.tsx` (`.ds-search`, `.ds-chip`), `.ds-rail-tabs`, `.ds-sheet` (built; the tabs are drawn as boxed buttons, not underlined) | map `shots/08-component-laptop.png`, `03-plan` |
| Equipment | One list in three groups (Optics, Devices, Tasks), each row a state badge; ONE Inspector for the chosen row. No driver names as button labels. | `devices/Equipment.tsx` (`.eq-list`, `.eq-row`) (built in part) | `08-equipment` |
| Telescope and equipment drawings | Where the owner wants a picture of the optical train (Equipment, the optics row): **technical line drawings**, like a maker's catalogue or a patent drawing: 1 to 1.5 px strokes in `--muted`/`--faint`, true proportions per optical design (refractor, Newtonian, Schmidt-Cassegrain or other reflector), chosen by or tied to the optical setup, callouts as thin leader lines to small labels. **Never childish**: no cartoon tubes, no fills, no rounded toy shapes, no colour beyond state. In red night they are red lines like the rest. | **not built yet; no approved drawing yet** (proposals in progress in `mockups-deepsky-visual-2026-12-22/`, not approved) | none yet |
| Phone | Bottom bar Glance, Live, Run, Alerts, (Scopes when there are several), More; compact run bar on every screen but Glance; Glance holds Stop motion first, then Pause; More lists the workspaces, read only. | `phone/PhoneStatus.tsx`, `.phone-bar`, `.bottombar` (built, K9) | `15-phone` |
| EAA guest page | `#show`: the stacked picture, its name in big type, three fact cards, one picture vs all together, QR to the box's Wi-Fi. Read only. | **not built yet** | EAA `shots/e2-guest-display.png` |

## The run language

The same words in the run bar, cards, rows, status bar, phone and alerts. **States:** Ready, Waiting, Running, Paused, Needs you, Ended; per target Planned, Now, Done, Skipped, Failed. **Actions:** the one-verb table of [ui-guidelines.md](../ui-guidelines.md#the-one-verb-table). **Never:** "Ready to record", "Start N frames", "Coming soon".

## The red night theme on deep sky

Everything in DESIGN.md holds; in addition the map and pictures are tinted red, the target colours collapse to red and the number carries the target, the night strip's gradient becomes the plain ground, and the selected row keeps its outline. Picture: `deep-sky/cohesion/shots/01-monitor-red.png`; mockups: tick "Red night theme" on any page.

## Before a deep-sky UI pull request

1. Read DESIGN.md, this page and the mockup page of the screen you change.
2. Build it as drawn. Where the drawing and a rule disagree, or the drawing is silent, ask the owner; do not improvise a new style.
3. In the pull request body, put a screenshot of the built screen at 1180 x 820 beside the mockup's (from the `shots/` folders, or a capture of the mockup page) and list every difference. A difference without the owner's decision means the screen is not done.
4. Night and red themes, the control count of [rule 7](../ui-guidelines.md#deep-sky-ux-rules-so-small-decisions-are-not-needed), and update [design-gap-2026-12-22.md](../design-gap-2026-12-22.md) for what you closed.
