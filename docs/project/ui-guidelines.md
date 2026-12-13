# UI guidelines for agents and contributors

This page describes the web UI as it is on 2026-12-12 (`web/src`, v0.22.x), so that a change to it keeps the rules that are already there. It was written from the code and from [ADR 0021](../adr/0021-use-profiles.md), [0022](../adr/0022-fixed-view-and-overlay-chips.md), [0029](../adr/0029-rail-and-floating-cards.md), [0045](../adr/0045-rotators.md) and [0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md), [the screen page of the manual](../guide/screen.md), [the side rail proposal](proposal-side-rail.md), [the picture controls proposal](proposal-picture-controls.md) and [the first UI review](ui-review.md).

Two kinds of statement appear here and they are kept apart:

- **Rules** are in the sections up to [the checklist](#before-a-ui-pull-request). They are what the code and the ADRs say today. Where today's UI breaks its own rule, the section says so and points at [the consistency critique](ui-consistency-critique-2026-12-12.md).
- **A proposal** is in [the last section](#proposal-more-on-the-rails-fewer-in-the-tabs). It is the owner's idea, not a decision. Do not build it, and do not write code as if it were the rule, until the owner decides.

## Who it is for, and where

One person at a telescope in bright daylight, mostly on an iPhone held in one hand and added to the Home Screen, sometimes a tablet or a laptop, over Wi-Fi to a Raspberry Pi or a mini PC. The screen is an **Operate** surface: finding the Sun, framing it, recording it. Familiar controls and legibility beat expression. The phone is the design size; the desktop gets the same layout with more room.

## Screen anatomy

```
+---------------------------------------------------------+
| header: mark, name, Online, camera name | ? Files theme Hide controls
+------+--------------------------------------------------+
| rail |  picture stage                                   |
| (L)  |   chips (top left), HUD widgets (drag anywhere), |
|      |   floating cards (portal, whole page)            |
+------+--------------------------------------------------+
| Start strip: Video/Still, Start (or recording bar), Snap |
+---------------------------------------------------------+
| tab panel: the controls of the selected tab (scrolls)    |
+---------------------------------------------------------+
| tabs: Camera  Focus  Aim  Track  Record  More            |
| status bar: one line, message, v0.22.x, Change, Dismiss  |
+---------------------------------------------------------+
```

On a wide screen the picture and the rail are on the left and the tab panel and tab bar on the right; in phone landscape the tab bar goes to the right edge. The page never scrolls. Only the tab panel, a card's own content and a sheet scroll.

| Part | Code | What it holds, and what it does not |
| --- | --- | --- |
| Header | `App.tsx` (`.top`) | Name, connection state, camera name; **Guides** (`?`), **Files**, theme, **Hide controls**. No settings. Icon-only at 370 px or less (the words stay for screen readers and tests). |
| Picture stage | `LiveView.tsx`, `Stage.tsx` | The live picture, its overlays (crosshair, rings, Sun outline), zoom and pan. Nothing here changes size when something appears. |
| Rail | `Rail.tsx` | Left of the picture, on every tab: one icon and one word per picture tool or panel. Buttons that act at once (Zoom, Stretch, Prominence, Overlays, Region) and buttons that open a card (Slew, Solve, Go to, Focus, Rotator, Filters, Cover, Display, Widgets). It scrolls with an arrow when too tall. |
| Chips | `StatusStrip.tsx` (`chipsFor`, `notesFor`) | On the picture, top left: warnings that matter (clipping, no Sun, mount parked, calibrating, eclipse) each as a chip that jumps to the fix; everything else folded into one notes chip that is as serious as its worst note; the Set up chip. Each has a 44 px discard cross; a discarded chip returns when its condition ends and happens again. Chips take no height. |
| HUD widgets | `Hud.tsx` (`HUD_ITEMS`) | Readouts floating on the stage: Status, Histogram, Recording, RAM buffer, Guiding error, Focus score, Prominence mask size, Mount position, Meridian flip, Still exposure. Drag anywhere; tap to shrink to one line; switched on and off in the Widgets card; one opacity slider for all widgets and cards. |
| Floating cards | `PictureCard.tsx`, `pictureCard.ts` | A panel opened from the rail: Slew, Solve, Go to, Focus, Rotator, Filter wheel, Flat cover, Display, Widgets. One open at a time. Title and Close in a 40 px strip at the card's left edge, which is also the drag handle (arrow keys move it, double tap puts it back). In front of the stage and the panels, behind dialogs and the tour; never over the header, tab bar or status bar. Remembers its place per card. |
| Start strip | `StatusStrip.tsx`, `LongExposure.tsx` | Under the picture on every tab while the camera is open: the **Video / Still** switch, **Start** (says what it records and how much, and what is kept), **Snap**. While recording, the **recording bar** takes its place on every tab: the ring is Stop (it asks first, then falls back to running after 8 s), Pause beside it. |
| Tab panel | `*Tab.tsx` | The controls of the selected tab. See [what goes where](#what-goes-where). |
| Tab bar | `App.tsx` (`TABS`) | Camera, Focus, Aim, Track, Record, More, in the order of a session. A mark on a tab says ready, needs attention, problem or recording, with its reason as the tooltip and for screen readers. |
| Status bar | `StatusBar.tsx`, `messages.ts` | One reserved line at the bottom, always there: the worst message first, a chevron to read all of them, **Dismiss** (per message, remembered until the condition changes), the software version at the right. Where warnings and advice about the setup live: no tab carries a paragraph of them. Colour: red data may be lost, amber do something, blue-green good to know. |
| Hide controls | `App.tsx` (`full`) | Hides header, panel, tabs and Start strip; the status bar and, while recording, a red **Recording · Stop** stay. **Show controls** brings everything back. |
| Dialogs | `Modal.tsx` | A real modal: focus trap, inert page, Escape. A full-screen sheet on a phone, a centred panel on a wide screen. Used for Files, Optical setups, Flats and darks, and the Record tab's sheets. |
| Guides | `Tour.tsx`, `Term.tsx` | The tour dims the screen and lights one control at a time; a word with an **i** opens a one-sentence meaning. |

## What goes where

Ask four questions about the thing you are adding, in this order.

1. **Is it a state the person must be told about, whether or not they are looking?** It is a message, a chip or a mark, never a paragraph in a tab.
   - Something about the picture they are looking at (clipping, no Sun, parked, calibrating): a **chip** on the picture (`chipsFor`).
   - A fact that is good to know, with no action: a line in the **notes chip** (`notesFor`).
   - Advice or a warning about the equipment or the plan (the drive is slow, no stacker, USB trouble): a **status-bar message** (`messages.ts`), with a stable id, a short text that says what to do, and a longer form behind the tap.
   - Where a step stands: its **tab mark**.
2. **Is it a control the person uses while looking at the picture, many times in a session?** It goes on the **rail**: acts at once if it is a toggle (Stretch), opens a **floating card** if it needs room (Slew, Focus, Display). The card shows the control and the readout it needs, and nothing that is set once.
3. **Is it a setting set once, or a step of preparation?** It goes in a **tab**, as a `Section` or a collapsed `Disclosure` with a one-line summary, in the tab where its step happens (Camera: the camera and what it sees; Focus: focus assist and the focuser; Aim: the mount; Track: what to follow and guiding; Record: the plan; More: everything set once and left alone). A plan with several decisions is a list of rows that each open a sheet (the Record tab).
4. **May the device be absent?** Its rail button is **absent**, not greyed, while it is not connected ([ADR 0045](../adr/0045-rotators.md)), and its connection (find, connect, disconnect, name) is a section in a tab. A control that exists for everyone but does not apply now is **greyed with its reason** (next section).

A control that appears in a tab and in a card is a smell: one of them is the control and the other must be a readout that links to it. Today the focuser has the same step, move and stop buttons in the Focus tab and in its rail card; fix that when you touch it (see the critique, P1-1).

### Greyed or absent

- **Greyed, with its reason written visibly** ([ADR 0021](../adr/0021-use-profiles.md), [0022](../adr/0022-fixed-view-and-overlay-chips.md)): any control that does not apply to the profile (`sun_white`, `sun_ha`, `moon`, `planet`, `other`), to the state of a device (parked, recording, no mount) or to a missing prerequisite. The reason is a line under the control (`gate-why hint-text`, role `note`) that the control points to with `aria-describedby`; `Segmented` does this for you once per group; `Why` (`Profile.tsx`) does it for profile reasons. A `title` alone is not a reason: a phone has no hover. The API refuses nothing because of the profile.
- **Absent, not greyed**: the rail button of a device most setups lack (rotator, filter wheel, flat cover), while it is not connected. The connection stays in its tab.
- **Today's exceptions to this rule**, so you do not copy them blindly: the Solve rail button is hidden for the Sun profiles (`Rail.tsx`, `hidden: !solveApplies(status)`), which is a profile rule applied as an absence; the Camera tab shows the three device sections even when no device is connected ("none"); the Focus tab shows the focuser section as "none connected" and the rail's Focus button is greyed, not absent. The owner has not decided which of these stays ([critique, P2-1](ui-consistency-critique-2026-12-12.md)).

### Hardware that moves

- A control that moves a **mount** asks first, in place, with the inline confirmation (`.confirm`, role `alertdialog`, red border): a sentence that says what will move and what to check ("Make sure the telescope and cables are clear"), a Cancel button, and the danger button named for the action. Copy `SendHome` in `AimTab.tsx`. Go to, Send home, Search home, Sync, Sync and go to, and the meridian flip all do this. The hold-to-move slew pad is the exception that proves the rule: it moves only while the finger is down, always stops on release, on losing focus and on leaving the page, and has STOP.
- Anything that moves while it could spoil a recording (rotator, focuser, filter wheel, flat cover) is **greyed while a recording runs** with the reason ("it would spoil the frames being taken. Stop the recording first"); a rotator or focuser may always be halted. These moves have no confirmation: they cannot hurt the mount. Say so in the card if you add a similar device.
- A recording's Stop asks first for a sequence or a series of bursts (`StopAsk`) and falls back to "running" after 8 s; a missed answer is never a Stop.
- A confirmation that is also a native `window.confirm` is a bug (the Home Screen app draws it differently); use `.confirm`.
- Switching a cooler off is immediate, and nothing in the UI switches a cooler on or changes its target by itself ([ADR 0040](../adr/0040-switch-the-cooler-off-at-once.md)).

## Patterns, with the component to copy

| Need | Use | Copy from |
| --- | --- | --- |
| A titled block in a tab | `Section` (hairline, no nested cards) | `ui.tsx` |
| A collapsed block with a summary | `Disclosure` (native `<details>`); pass `tour` if a guide step points at it | `CameraTab.tsx`, `MoreTab.tsx` (`item`) |
| A label above a control, with a hint | `Field` | `ui.tsx` |
| On or off | `Switch` (a checkbox with `role="switch"`, label and hint, `describedBy` for the reason) | `ui.tsx` |
| One of a few choices, shown at once | `Segmented` (radiogroup; an option can carry `off: reason`) | `TrackTab.tsx`, `FocusCard.tsx` |
| A slider with a typed value | `RangeField`, or the camera `Slider` for a device control | `ui.tsx`, `CameraTab.tsx` |
| An error from an action the person started | `useAction()` and `ErrorLine` under the control (role `alert`) | `ui.tsx` |
| An error from something done in the background | `reportError(e, 'What')`, which shows in the status bar | `api.ts` |
| An empty state | `Empty` with a button that does the next step | `TrackTab.tsx` ("Open the camera first") |
| A step that needs something first | the `needs` block: bold what is missing, one sentence, the button that fixes it | `AimTab.tsx` (`GoToSun`) |
| A guarded action | the inline `.confirm` described above | `AimTab.tsx` (`SendHome`) |
| A set of decisions that open one by one | rows that open a `Modal` sheet with a Done button | `RecordTab.tsx` (`Row`, `Sheet`) |
| A panel next to the picture | `PictureCard` with an id, title, label, test id, `home`, `onClose` | `FilterWheelCard.tsx` (simplest), `RotatorCard.tsx` |
| A state mark that does not rely on colour | `ToneIcon` (check, triangle, diamond, ring, dot) | `ui.tsx` |
| The meaning of a word | `Term` with an entry in `glossary.json` | `CameraTab.tsx` (`TERMS`) |

Rules that cut across these:

- **Sections are separated by space and a hairline, not nested in cards.** A card on the picture is the only boxed thing.
- **State lines say what to do.** A reason that only says "off" is half a reason. "Connect the mount first (Aim tab)" is a reason; "Not available" is not.
- **Colour is never the only signal.** Use `ToneIcon` or a word.
- **A recording locks the plan**: the Record tab's fields are disabled with a visible line ("Locked while recording. These settings apply to the next recording.").
- **Everything that comes and goes sits on the picture as a chip**, never in a line that moves the controls ([ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md)).

## Sizes, scrolling and phones

- **The page never scrolls.** `html`, `body` and `#root` fill the viewport and `.app` is a grid of that height; the tab panel scrolls inside itself; a card scrolls inside itself; a sheet scrolls inside itself. Never add `overflow: visible` content that can grow the page.
- **The picture's height does not depend on what is shown** on that tab (a share of the screen set per tab); a chip, a card or the Start strip never changes it.
- **Tap targets are at least 44 px** (`--tap` is 48 px; `button.small` is 44). The known exceptions are listed in the critique (P2-9); do not add to them. A control that is only an icon has an `aria-label`. The header's icon buttons are 40 px at 370 px or less, a deliberate choice of #334, and keep their names for screen readers.
- **Text is at least 12 px** and reads against its background in the night and the daylight theme (round 3 found no text under 12 px; `contrast.spec.ts` checks contrast in both themes).
- **Narrow portrait phones** ([#334](https://github.com/ddompe/rustflare/pull/334), `narrow-phone.spec.ts`): up to 440 px the Start label reads `Start · 100 frames` (it wraps rather than being cut at 320 px); up to 400 px the rail is 52 px wide (`--rail-w`); up to 370 px the header buttons are 40 px icons and the Set up chip's label is two short lines; the `.strip` grid track is `minmax(0, 1fr)` so a long Start row can never widen the page. Landscape phones keep the tab bar on the right.
- **Record tab on a phone** ([#283](https://github.com/ddompe/rustflare/issues/283)): the status bar must not cut its message to nothing (Change, Dismiss and the version share the width), the inline "Stop recording?" must not wrap to three lines, and the Set up chip must not sit on a readout. The chip over the Mount position widget is still open.
- **A card on a small phone** is as tall as the room between the header and the tab bar and scrolls inside; it opens below the Start strip when the picture is too short; it never goes off screen.
- **Look at it at 320, 360, 390 and 412 px wide and at 1280.** At 390 x 844 the picture is 195 to 293 px high, and only 5 of the 13 rail buttons fit without scrolling the rail: a new rail button is not free.
- **Daylight theme** (`data-theme="day"`) must work for everything you add: use the CSS variables (`--fg`, `--muted`, `--bad`, `--warn`, `--ok`, `--control-line`), not colours.

## Copy

- **Plain text that says what to do.** "Connect the mount first (Aim tab)", not "Mount unavailable". Name the control, the tab or the rail button the person should use. Short sentences; no jargon without a glossary entry; no apology. Real limits are said honestly ("not yet tried on a real mount") but briefly.
- **Never the word "beta".** A driver or feature that has been tried on one unit says exactly that ("tried on one Gemini unit, firmware 338").
- **One word for one thing, everywhere.** Before naming something, search `web/src` for the word and for its neighbours. Today's duplicates are listed in the critique (Stop and Halt, Close and Disconnect, Filters and Filter wheel, Cover and Flat cover, calibration for the guider and for flats). Do not add a new variant.
- **Names are strings that tests and the manual read.** The Playwright tests find controls by role and name; `web/src/content/tour.json` points at controls by selector; `docs/guide/` quotes the words. Renaming a string means changing all three: `grep -rn "the old words" web/src web/e2e docs/guide`.
- **Names are local, metadata is UTC** ([ADR 0031](../adr/0031-name-files-in-local-time.md)): a file or folder name shows the Pi's local date and time; times inside files are UTC. Show a UTC time only when it is the thing the person asked for.
- **Dates and sizes** use the helpers in `saved.ts`, `ui.tsx` (`endsText`) and `Storage.tsx` (`gb`); do not format them again.
- **English only.** The strings are in the components; there is no translation layer, so keep a string whole (never build a sentence from fragments that another language would reorder).

## The guided tour, the glossary and the manual

- The tour is data: `web/src/content/tour.json` has levels, each with steps `{ id, title, text, target, tab }`. `target` is a CSS selector, usually `[data-tour='name']` on the control (the attribute is in the component, for example `Disclosure tour="..."`, `data-tour="connect"`). A step names the `tab` to open first.
- **A control a first-time person needs gets a step or a glossary term.** A renamed or removed control keeps its `data-tour` anchor, or the step is updated: `web/e2e/tour.spec.ts` fails when a step points at nothing or at a section that is not open.
- `glossary.json` holds the jargon: `{ id, term, short }`; use `<Term id="...">` or `[[id]]` in step text; a term with no entry fails the same test.
- The manual's **walkthrough and glossary pages are generated**: run `node web/scripts/gen-guide-docs.mjs` after editing either JSON file (CI runs it with `--check`).
- Behaviour a person sees changes `docs/guide/` (the page of that tab, and `screen.md` for the rail, the cards and the chips). The manual's screenshots in `docs/img/manual/` are older than the UI and are not regenerated by every change.

## How to add things

### A new device (a thing that may be absent)

1. The trait, driver and engine code come first (see `docs/project/architecture.md`); the UI renders whatever the driver reports.
2. **Connection**: a panel in the tab of its step (Camera: filter wheel, rotator and flat cover; Focus: the focuser), shaped like `FilterWheelPanel.tsx`: a `Disclosure` with a summary ("none" or its state), find, Rescan, connect, name, disconnect, the `stuck` recovery. It never moves anything.
3. **Control**: a `PictureCard` shaped like `FilterWheelCard.tsx`, mounted in `LiveView.tsx` with the other cards, and a rail item in `Rail.tsx` that is `hidden` while the device is absent and carries a badge while it moves. Add its id to `CardId` in `pictureCard.ts`.
4. Grey its moves while a recording runs, with the reason. Keep a Stop or Halt that always works.
5. Remember per-device settings by its serial number, not by port (rotator, wheel).
6. A tour step and a glossary term for the new control; the `data-tour` anchors on the panel and the rail item; a page in `docs/guide/` (`camera.md` for the Camera tab devices); the rail list in `screen.md`.
7. A Playwright spec on the simulator (`rotator.spec.ts` and `filters.spec.ts` are the models), at the phone and the desktop viewport, covering: absent with no device, present after connecting, greyed while recording.

### A new card

Wrap the content in `PictureCard` (it gives the strip, Close, drag, Escape, the remembered place and the phone limits; write none of that again). Give it an id in `CardId`, a rail item with `testId` `<id>-open`, and a `home` (`left` or `right`). Keep the content short enough for a 320 px phone: the card is about 17 rem wide plus a 40 px strip and scrolls inside itself. Put a Stop in the content, not in the `extra` slot (it is no longer drawn). One card is open at a time; opening another closes the first; a card that something starts (the Go to card opens when a Go to starts) must not hide a Stop the person needs.

### A new rail item

Decide first whether it **acts at once** (a toggle with `aria-pressed`, like Stretch) or **opens a card**. Give it one icon, one word of at most nine letters, an `aria-label` that is the full name, and a reason string when it can be greyed (a tap on a greyed item shows `Label is off: reason`). Check the rail at 390 x 844 and at 1280 x 800: the rail is already taller than the room on both, so say in the pull request what moved out of sight.

### A new setting

Put it where its step happens, collapsed, with a one-line summary in the `Disclosure` title row; or, if it is set once and left alone, in More. Use `Switch`, `Segmented`, `Field` or `RangeField`. If it does not apply to a profile, add the feature to `profile.ts` (`why`) so it is greyed with a reason on every screen that shows it. If the server saves it, use `useSetting` (kept on the Pi); if it is only for this browser, use `localStorage` and say so in the hint. Add the route to `crates/server/data/api-routes.json` and regenerate the OpenAPI file, as AGENTS.md says.

### A new message, chip or mark

A message goes in `messages.ts` with a stable id and a signature; a chip in `chipsFor` (warns about the picture) or `notesFor` (good to know); a tab mark in the `tone()` function of `App.tsx`. Do not add a fourth way to say the same thing: look first whether the status bar already says it.

## Before a UI pull request

1. `cd web && npm ci && npm run build` (type-check and production build).
2. `cargo build --release -p rustflare-server`, then `PLAYWRIGHT_BROWSERS_PATH=<dir> npx playwright test` from `web/`. Run at least the specs near your change: `ui.spec.ts`, `round2.spec.ts`, `round3.spec.ts` (sizes and clipping at several viewports), `narrow-phone.spec.ts` (320 and 360 px), `cards.spec.ts`, `picture-controls.spec.ts`, `tour.spec.ts`, `contrast.spec.ts`, and the spec of the device or tab you touched. Each runs on a phone and a desktop viewport.
3. **Look at it** (`web/e2e/record-tab-shots.mjs` shows how to drive the simulators and mock WebSocket states): at 320, 360, 390 and 412 px wide and at 1280, on the tab you changed, with every device connected and with none, in both themes. Check the page does not scroll, nothing is cut, no control is under 44 px, no chip sits on a readout, and the rail still shows what it showed.
4. Strings: `grep` for any string you renamed in `web/src`, `web/e2e` and `docs/guide`; update the tour (`tour.json`, `glossary.json`) and run `node web/scripts/gen-guide-docs.mjs`.
5. Docs: `docs/guide/` for what a person sees, `docs/reference/api.md` for the API, an ADR for a cross-cutting decision, and this page if you changed a pattern.
6. Say in the pull request what you could not test. "Simulators and desktop Chromium emulation only; no real phone" is a normal and welcome statement.

## Known gaps in today's UI

The consistency critique of 2026-12-12 lists them with file and line. The short version, so you do not copy the wrong example: devices have three homes (focuser in its tab and a card, the others a connection in the Camera tab and a card); the rail does not fit on a phone; the Go to card is a progress readout and the Go to control is in the Aim tab; the same facts (tracking, flats and darks, optical setup, site and clock, drive) are shown in several places with different words; the Set up chip sits on the Mount position widget; there are ten classes for a line of state text; four mechanisms for "why greyed". Do not make them worse; fix them in the small steps the critique lists when you pass them.

## Proposal: more on the rails, fewer in the tabs

Status: **a proposal from the owner, 2026-12-12, not decided.** It is described here so that the decision can be made with the facts, and so that nobody builds half of it.

### The idea

The left rail already opens Slew, Solve, Go to, Focus, Rotator, Filter wheel, Flat cover, Display and Widgets as floating cards. The idea is that more of what lives in the tabs becomes a rail item with a card, so that the tabs hold only what is set once.

### What would move

| Today, in a tab | Would become |
| --- | --- |
| Camera: exposure, gain, long exposure, cooler, histogram | A Camera or Exposure card (while looking at the picture) |
| Camera: filter wheel, rotator, flat cover connection | Stays in a tab (a Devices or Setup section), connection only; the control is already a card |
| Focus: focus assist, focuser | A Focus card (the focuser card grows to hold the assist, autofocus and the saved position); the Focus tab goes |
| Aim: Go to Sun, sync, tracking rate and switch, Send home, Offset | A Mount card (Go to, tracking, Send home); the Aim tab keeps connection, Mount time and place, meridian flip settings |
| Track: target, calibrate, hold position | A Track card; the tab keeps Guiding settings |
| Record: the plan | Stays a tab (Plan), or the Start strip opens it as a card |
| More | Stays |

The tab bar would shrink from six to about three (Setup, Plan, More), each holding set-once settings.

### What it would fix in the critique

- **P1-1, a device has no predictable home:** one rule would exist: connection is set once (a tab), control is a card (the rail), absent while the device is absent.
- **P1-3, Go to in two places:** the Go to control and its progress would be one card.
- **P1-4, facts in several places:** tab marks, which are a second model of state, would become badges on rail items (the rail already carries badges for Go to, focuser, rotator and solve), computed where the card is.
- **P2-1, greyed versus absent:** the rail would own the rule.
- The tab panel could be shorter, so the picture could be taller.

### What it would cost

- **Phones are short.** At 390 x 844 the picture is 195 to 293 px and the rail shows 5 of 13 items. Every item added makes the rail longer; the rail's capacity (groups, a second column, a secondary row, fewer items) has to be decided first.
- **Cards cover the picture**, and a card is about 336 px wide at its widest, nearly the whole width of a 390 px phone. Exposure, gain and focus are used while looking at the picture and the histogram; a card for them hides what they are for, unless the person drags it, and only one card can be open at a time.
- **Long forms do not fit a card.** Aim has nine sections, Track a four-step checklist, Record a plan with sheets. A card scrolls inside itself; a long scrolling card over a short picture is the case [ADR 0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md) worked to avoid.
- **The tabs teach the order of a session** (Camera, Aim, Track, Record; the "Next:" buttons; the Set up strip; the tour). A rail of icons has no order. Something would have to say what comes next.
- **Tests, tour and manual change.** `web/e2e` finds controls by tab (`getByRole('tab')`), `tour.json` has 66 steps with a `tab` field and selectors inside tab panels, `docs/guide/` has a page for each tab, and `round2`, `round3` and `narrow-phone` check the tab layout. [ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md) says "controls of the selected tab"; a new ADR would supersede parts of it and of [0029](../adr/0029-rail-and-floating-cards.md).
- **A real phone has not yet judged the cards** ([ADR 0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md) says: simulators and a browser only). Moving more into them before that is a risk.

### A staged way, each stage a pull request the owner can stop after

0. **Decide the rule and the rail's capacity, and do the quick wins** from the critique (one Stop, one confirmation style, the repeated switches named once, tap sizes, the Set up chip). No move yet.
1. **Devices only.** Make the focuser match the other three: its tab section becomes connection and settings only, its card holds the moves, its rail button is absent while no focuser is connected. Rename so the rail label, the card title and the tab section are one name. Measure the rail at 390 x 844 again.
2. **The Go to card becomes a control.** Move the Go to Sun control, its confirmation and the target list into the card; the Aim tab keeps a one-line pointer or nothing. Plate solve's Sync and go to reads the same component.
3. **One more panel, the one the owner uses most while looking** (probably the tracking and hold controls). Look at it on the real phone before going on.
4. **Only if 1 to 3 work on the phone:** exposure and gain, and the tab bar. For these, consider a card that is short (a single slider row) rather than a form.

At every stage: update `tour.json` (the `tab` and `target` of every step that moved), `docs/guide/`, the specs, run `node web/scripts/gen-guide-docs.mjs`, and take the 320, 360, 390, 412 and 1280 screenshots. The owner decides at the end of each stage whether to go on.

### Alternatives to weigh

- Keep the tabs and make only the device rule consistent (stage 1) and the Go to card honest (rename it, stage 2 in small form). This fixes the critique's two sharpest findings at the least cost.
- A hybrid: cards for what is used while looking (Mount, Track), a tab for what is prepared (Camera, Plan), keeping the six-step order as a "Next" path.
- Docking a card in place of the tab panel (the idea [ADR 0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md) rejected): it keeps the picture and the rail still but takes the panel's place.
