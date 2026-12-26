# The deep-sky shell

**[v1]** is built for the first real panels. **[later]** is specified so nothing built now has to be undone, and is not built until needed. Unmarked text is a rule. Code: `web/src/shell/` (names no panel, imports nothing from `web/src/deepsky/`), panels in `web/src/deepsky/`. It may later move to `web/packages/{api,kit,shell}` with `apps/{solar,deepsky}` and `packages/skymap` (**[later]**; everything is MIT since ADR 0086, so the split is only about code structure).

## Six rules

1. **One shell, named slots.** A panel draws only its body: no title bar, no `position: fixed`, `100vh`, numeric `z-index`, or native `alert`/`confirm`/`prompt`.
2. **The page never scrolls and nothing moves under a finger.** Only a panel body, a list in it, the rail and a sheet scroll. What comes and goes is a chip on the picture or a status-bar message.
3. **A panel is a registration**, the only way in. It reads only what it declared, sends only the actions it declared, and reaches the box only through the client.
4. **Grey with a written reason**, once per panel frame; hide only a rare device, the other mode, or second-scope chrome. State is never colour alone (a word and a shape). Nothing needs hover; every drag has a number field, a menu twin and a tap twin. Every string is a key (ADR 0053).
5. **Safety is declared, derived from the route's tag, and decided by the box.**
6. **Everything that persists has one owner**: *box*, *device* (layouts, theme, language, box list) or *session*. No direct `localStorage`.

## The screen

```
rail layout (tablet, laptop, desktop, phone landscape)      phone portrait
+--------------------------------------------+              +-------------+
| top bar                                    |              | top bar     |
+------+-------------------------------------+              | one screen  |
| rail | workspace: toolbar, main | right    |              | status bar  |
+------+-------------------------------------+              | bottom bar  |
| status bar                                 |              +-------------+
+--------------------------------------------+   overlay root above everything
```

| Slot | Holds | Never |
|---|---|---|
| Top bar **[v1]** | mark, rig name over camera · mount, night clock, a chip only when not normal (link lost, N watching), help, theme, Settings gear (2026-12-22, `visual/02-topbar`; no bell; the box switcher waits for a second box) | a panel's controls, a tab bar. Rig, chip and gear never go into an overflow |
| Rail **[v1]** | Plan, Frame, Sequence, Monitor, Review, Equipment, Logs: icon and one word, fixed order, badge dot | tools, toggles, the fleet |
| Bottom bar (phone portrait) | Glance, Live, Run, Alerts, More (Scopes only with more than one scope, K9) (More: Plan, Frame, Review read-only, Equipment, Logs) | more than six |
| Workspace | a toolbar (Plan: Tonight, Month, Projects, with no Search since ADR 0084, the search is on the map; Sequence: Start, Save, Undo, Redo), then the docked panels | anything outside a panel frame |
| Status bar **[v1]** | the **run sentence** when nothing needs action (never collapses), else the worst message; acknowledgement line; free space, write rate, box clock with zone when it differs, box name and version | a control that moves hardware, a routine countdown, a second line |

With one known scope there is no fleet chrome. Safe-area insets go to the top bar, rail and status or bottom bar. A skip link goes to the main area; each panel is a labelled region.

## Routes, docking, layouts

* `#/<workspace>`, `#fleet` (the screen above the workspaces), `#settings[/section]` (ADR 0056), `#kit[/...]` (gallery for tests).
* Regions: `main` (always, at least 480 x 320), `right` (300 to 560 px), `float` (one at a time on a tablet) **[v1]**; `left`, `bottom`, windows **[later]**. A region holds **stacks** (tabs). The map never undocks to a window.
* **The right region's width** is a device layout setting per size class and orientation: a drag on its edge with *Narrower*, *Wider* (24 px a step) and *Reset width* in its menu; a workspace may narrow the range so its main panel keeps a share of the width (Sequence: the map at least 60 percent; [sky-map.md](sky-map.md), its Q12).
* **Map only** (Sequence, 2026-12-19, layout A): a 44 px control at the top of the right region's edge, and in its menu, hides the right region; the main area takes the width. It is remembered with the layout and never changes by itself. A panel that cannot be hidden and has rescue actions (Run state) stays as a 48 px bar at the foot of the workspace with its headline and those buttons (proposal, [sky-map.md](sky-map.md) Q4).
* **Card chrome (K3):** the summary is the card's one state **badge** (a pill; a shape when the panel gives it a tone, never colour alone), `SummaryBadge` in `shell/PanelFrame.tsx`. A chevron is drawn only on a panel that starts as a strip or that the person has folded; an open card has none and the menu's *Collapse* folds it. A default column holds at most three cards and a strip needs a live summary (a panel that would start as a strip without one is not placed; *Show <panel>* in a card's menu brings it); a help line under a control is the card's small **i**.
* The frame draws title, summary and one 44 px menu button (stack, collapse, float, hide, move), with a menu twin for every drag. A collapsed panel is a strip that keeps its headline; a panel that needs a decision shows itself as a strip.
* Live view cannot be hidden in Monitor (the Run state card was retired from Monitor and Sequence on 2026-12-22: the run bar carries the run).
* Layouts are a **device** setting, keyed by size class (tablet also by orientation), never pixels. A saved layout that does not match the registry is repaired (unknown ids dropped, new panels added once, sizes clamped, unknown version reset). *Reset workspace* and *Reset all* always work. Migrations, user presets beyond reset, *publish to this box* **[later]**.

## The panel registry [v1]

Required: `id` (`ds.name`, stable for ever), `title`, `icon`, `workspaces` (with a default dock per size class), `minRole`, `data`, `actions`, `phone` (a Glance card, a screen, or a sentence why not), `state` (ready, empty with a next step, grey with a reason, busy with step, progress and Cancel), `render`. The frame passes the panel its context, including the **workspace it is drawn in** (`PanelCtx.workspace`), so one panel placed in several workspaces can tune itself (the sky map's view profiles, [sky-map.md](sky-map.md)) without the shell naming it. Optional: `minSize`, `canHide`, `canUndock`, `summary`; **[later]** selection, `glanceCard`, map `layers`, `lifecycle`, `requires`, versioning. The frame also shows *error* (the panel stopped, Reload) and *stale*.

**Not built, not registered** (2026-12-26, after the owner's decision of 2026-12-21 that nothing unbuilt is drawn): a panel is registered only when it has behaviour, so `render` is always real. The designed ones that wait are rows of [panels.md](panels.md) with status *not started*. No screen has a "Coming soon" frame, strip or button. A saved layout that names a panel which is not registered loads, and the name is ignored.

Patterns, so no panel invents its own:

* **Selection across panels** is a shell store per workspace (target, sequence row, frame, mosaic tile, device). Panels never import each other. Opening another workspace with something selected (*Open in Plan*, *Frame this target*) is a shell call that sets that workspace's selection. Who writes and reads each selection of the sky map: [sky-map.md](sky-map.md#selection-across-panels).
* **A long operation**: what runs, which step, a bar, Cancel (never asks). Never a spinner alone.
* **A draft**: labelled, with Undo, Redo, Apply, Discard; applying to something running asks first. The map edits only a draft. Editing a running sequence does **not** use a draft: it applies at once, with Undo (2026-12-17).
* **A multi-step flow on a tablet** (polar alignment, flat wizard) is a 480 px task sheet beside the live view **[later]**.
* **New component**: from the kit; a new *pattern* (of confirming, listing, showing state) needs an ADR first.

## Actions and safety [v1]

Each action names a route in `crates/server/data/api-routes.json` with that route's tag. `read`, `debug` observe; `session`, `settings` operate, no confirmation by default; `moves` asks **in place** (a held move uses a lease and stops on release); `destructive` asks and names what is lost; a panel never lists a `test` route. An action may ask for more, never less. It also asks when it **spoils the exposure in progress** or deliberately spends bandwidth. The confirmation replaces its button row at the same height, names the action and the scope, keeps the danger button away from the finger that opened it, arms after 500 ms and times out after 8 s. No destructive action has a keyboard shortcut. Nothing on the map moves the mount by a drag.

| Action | Asks | Effect |
|---|---|---|
| **Stop motion** | never, never greyed | halts every axis; the run waits for you |
| **Pause run** | no | finishes the current frame, keeps tracking, cooler and guiding; Undo 10 s |
| Skip (names its object) | no, Undo | |
| Refocus | yes | |
| **Park** | yes, says the run pauses | the park position, not home |
| **Abort** | yes | stops the run without the End block; the mount keeps tracking |
| End the night now | yes | runs the End block |

The first six are the **rescue set**; on the phone's Glance card Stop motion (first) and Pause run.

**Framing words**: *Plan* (targets), *Sequence* (what runs), *Project* (a target over nights), *Tile* (a mosaic rectangle), *Draft*. **Add to plan** is primary and never moves; **Go there now** is a plain button that always asks, naming target and distance, and is greyed while a sequence runs. "Frame" is never a command. The map's numbers panel has: optics picker with field and scale, RA and Dec field, angle with steppers, nudge pad, snap to solve or object, mosaic with numbered tiles, draft with undo and a *Move frame* lock, a words line about tonight, the two commands. After the first solve of a target a **framing check** compares what the camera sees with the draft; without a rotator a manual rotation helper gives the angle and direction.

## Messages, overlays, keyboard

* Three ways to tell something: a **chip on the picture**, a **status-bar message** (stable id, what to do, Dismiss), an **acknowledgement line** in the status bar (4 s; 10 s with Undo). No toasts. An error of a started action is under its control; a background error is a status message.
* Overlays: inline confirm, popover, bottom sheet, full-screen sheet, dialog, floating card, tour. One dialog or full sheet at a time, never a dialog from a dialog; focus moves in and returns; Escape closes the top one.
* Keys: `1` to `7` workspaces, `Shift+P` pause, `.` status message, `?` help, `F6` next region. Command palette **[later]**, navigation only.

## Night use

No white flash the app does not own (no native select, date or file picker; dark background before scripts; reports and help open inside the app). The red theme is **strict red** (G = B = 0) for the whole app; see [ui-guidelines.md](../ui-guidelines.md), including its rule for the live picture. A dim control below the device's brightness **[later]**.

## Data and staleness

One box connection per scope; panels read status slices, journal, resources and the box's clock through hooks, never `fetch` or `WebSocket`. A value is **live, or dimmed with its age, or masked**. Silent for 5 s: dimmed with "last updated". Lost: controls greyed with "Connection lost: the box carries on without you". Countdowns use the box's clock and stop counting when the link is lost. The focused box retries at 1, 2, 5, 15, 30 then every 60 s with *Stop retrying*; a page that becomes visible counts as a new load.

## Fleet, remote, alerts

* The box list lives in the browser, per page origin **[later]**. Other boxes show a glance (state sentence first, then age) and reconnect by hand. A card says which UI (solar, deep sky, joined) it opens. Mixed content (an HTTPS page, an HTTP box) is explained, not attempted.
* Remote seat: stills by default, *Live* a deliberate switch, who is in control shown, box time with its zone.
* **The box sends alerts** (webhook or push first, email next, web push later); the page only shows them. What plain HTTP cannot do (sound without a tap, wake lock, web push) is said in the UI.
* A **joined scope** (several boxes, one master owning mount and sequence, each box recording to its own drive) is design only **[later]**.

## Enforcement

`#kit` renders every registered panel with fixtures; a test keeps the registry and [panels.md](panels.md) in step. Still to build **[later]**: the full harness (sizes, themes, states, tap sizes, no scroll, no undeclared reads), lint rules for raw network, storage and dialogs, and screenshot baselines. Until then these are review items.
