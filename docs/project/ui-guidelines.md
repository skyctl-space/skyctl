# UI guidelines for agents and contributors

This page describes the web UI as it is on 2026-12-12 (`web/src`, v0.22.x), so that a change to it keeps the rules that are already there. It was written from the code and from [ADR 0021](../adr/0021-use-profiles.md), [0022](../adr/0022-fixed-view-and-overlay-chips.md), [0029](../adr/0029-rail-and-floating-cards.md), [0045](../adr/0045-rotators.md) and [0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md), [the screen page of the manual](../guide/screen.md), [the side rail proposal](proposal-side-rail.md), [the picture controls proposal](proposal-picture-controls.md) and [the first UI review](ui-review.md).

**The UI was revamped (the owner's decisions of 2026-12-18, [ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md), the list and the build order in [ui-revamp-decisions-2026-12-18.md](ui-revamp-decisions-2026-12-18.md)).** Where this page says "revamp" it states the rule the new screens follow; the pull requests A to E (A: shell, B: tabs, C: flip UI, D: server texts, E: deep-sky polar panel) are merged, so a row that still describes the older screen is out of date: fix the row. A change to the UI follows the revamp rules, not the old ones, where they differ.

**This page is the solar and planetary screen (`web/src/App.tsx`, `components/`).** The deep-sky screen (`web/src/deepsky/`, in the shell `web/src/shell/`, behind `SKYCTL_DEEPSKY=1`) has its own design documents: read [deep-sky/README.md](deep-sky/README.md) and [panels.md](deep-sky/panels.md) first ([ADR 0073](../adr/0073-the-deep-sky-ui-is-designed-in-docs-before-it-is-built.md), [0084](../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md)). The rules on copy, i18n, 44 px taps and no HTML sinks apply to both.

**The look of both products is in [DESIGN.md](../../DESIGN.md)** (palette, type, state badges, red theme), with one guide each: [design/solar.md](design/solar.md) (this screen, phone first) and [design/deepsky.md](design/deepsky.md) (iPad and laptop first, the phone for status and rescue only). **Any change under `web/src/deepsky` (or the shell it runs in) reads DESIGN.md, design/deepsky.md and the matching approved mockup first, and the pull request body shows the built screen beside the mockup (1180 x 820) with the differences listed. A screen that differs from its mockup without the owner's decision is not done.** The approved but unbuilt parts are in [design-gap-2026-12-22.md](design-gap-2026-12-22.md).

The page states the design principle of the UI ([below](#the-principle)), the rules that follow from it, and, in [the last section](#where-the-app-does-not-follow-its-own-principle-yet), the places where today's UI does not follow it yet. Those places are listed for the owner to decide item by item; do not move them on your own, and do not copy them as examples.

## Who it is for, and where

One person at a telescope in bright daylight, mostly on an iPhone held in one hand and added to the Home Screen, sometimes a tablet or a laptop, over Wi-Fi to a Raspberry Pi or a mini PC. The screen is an **Operate** surface: finding the Sun, framing it, recording it. Familiar controls and legibility beat expression. The phone is the design size; the desktop gets the same layout with more room.

## Screen anatomy

```
+---------------------------------------------------------+
| header: mark, name, Online, camera name | ? Files theme gear Hide controls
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

On a wide screen the picture and the rail are on the left and the tab panel and tab bar on the right; in phone landscape (at most 520 px tall) the picture has the whole height above a foot row: rail, picture with the vitals over its foot, and a 296 px column with the tab icons on top, the panel and, at its foot, the Start strip, the recording bar or (while the mount moves) STOP; the header's buttons and the status line share the foot row and there is no wordmark ([ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md), addendum 2026-12-29). The page never scrolls. Only the tab panel, a card's own content and a sheet scroll.

| Part | Code | What it holds, and what it does not |
| --- | --- | --- |
| Header | `App.tsx` (`.top`) | Name, connection state, camera name; **Guides** (`?`), **Files**, theme, the **gear** (Settings), **Hide controls**, in that order; Hide controls stays last. The gear is an icon at every width with the accessible name `Settings` (`data-tour="settings-gear"`), and carries at most one dot, with one meaning: security needs attention (nothing sets it yet). Up to 480 px (portrait) the buttons are 40 px icons (the words stay for screen readers and tests); at 340 px or less the wordmark's text goes too (the `h1` stays); nothing else is ever hidden. The language switch is not here: it is Settings > Language ([0056](../adr/0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md); it superseded the old "No settings" rule). |
| Settings | `web/src/boxsettings/` (`SettingsShell.tsx`, `registry.ts`, `route.ts`, `sections.tsx`) | The box-level items, in three groups: Box, Security, Wi-Fi, Remote access, Alerts, Secure address, Language (per phone); Site and clock, Sky, Storage, Power and computer (absent where the machine has nothing to show), Advanced; Help and records. A full-screen sheet of two levels on a phone, an 880 x 600 dialog with the list at the left on a wide screen, at the route `#settings[/section]` (Back closes it). Sections are registered by name (`registerSection`): the shell names none, so a new section is a registration, not an edit of the shell. **The gear opens during a recording**; a control that would disturb it is greyed with its reason (`gate-why`), the list shows a padlock, a red Recording bar with Stop is pinned on top. A deep link calls `openSettings(id)`. In front of the cards, behind the tour; the live view never pauses; a link does not leave Hide controls. Not here: anything about the imaging session (that is More). |
| Picture stage | `LiveView.tsx`, `Stage.tsx` | The live picture, its overlays (crosshair, rings, Sun outline), zoom and pan. Nothing here changes size when something appears. |
| Rail | `Rail.tsx` | Left of the picture, on every tab: one icon and one word per picture tool or panel. Buttons that act at once (Zoom, Stretch, Prominence, Overlays, Region) and buttons that open a card (Slew, Solve, Go to, Focus, Rotator, Filters, Cover, Display, Widgets). It scrolls with an arrow when too tall. | **On a phone in portrait (max-width 699 px) the rarely used items (flagged `rare` in `Rail.tsx`: Solve, Rotator, Filters, Cover, Prominence, Overlays, Region, Display, Widgets) sit under one Tools button that opens a 3-column grid of the same buttons; a new rail item is `rare` unless it is used at once and often. The guided tour opens the Tools menu by itself for a step that points at one of them, and the browser tests use `tool(page, locator)` from `e2e/reset.ts` to do the same.**
| Chips | `StatusStrip.tsx` (`chipsFor`, `notesFor`) | On the picture, top left: warnings that matter (clipping, no Sun, mount parked, calibrating, eclipse) each as a chip that jumps to the fix; everything else folded into one notes chip that is as serious as its worst note; the "Set up N of 5" chip is gone (owner's decision 2026-12-14: too opinionated; nothing replaced it on the screen, first-run setup only hints). Each has a 44 px discard cross; a discarded chip returns when its condition ends and happens again. Chips take no height. |
| Meridian flip timeline | `FlipTimeline.tsx`, `flipTimeline.ts` | A 44 px pill over the top of the picture (a button: six dots, the step in words, the time, a chevron) while an automatic flip is armed and close, while a flip runs and briefly after; absent, not greyed, otherwise. A tap opens the list in a `PictureCard` (`id` `flip`, six milestones, the search map while searching, STOP, Hide this timeline). **Revamp (C):** the pill is fixed at the top of the picture (not draggable, not a widget), has its own close button, appears 15 min before, hides 2 min after a finished flip, and a needs-you pill stays until answered or closed; a tap opens the Aim tab at the six steps (Armed, Framing recorded, Turning over, Finding the Sun, Centring, Done) and its "You:" line, no card over the picture; Abort flip is on the flip card; the 60 s ask is in the strip on every tab. The meaning is in `flipTimeline.ts` (pure, tested in `flip-timeline.spec.ts`); the chips step down below it on a wide screen. |
| Vitals strip | revamp (A): `Hud.tsx`, `LiveView.tsx` | **Five fixed cells along the bottom edge of the picture on every tab, phone and desktop: Guide, Buffer, Drops, Free, Flip.** Not widgets: not draggable, not switched off by a saved layout, no height taken from the picture. Each is a 44 px button with a mark, a word and a number (a not-well cell changes mark, border and word, never colour alone); a tap opens the tab that fixes it (Guide: Track; Buffer, Drops, Free: Record; Flip: Aim); a cell that does not apply stays, greyed with its reason (a dash). The numbers are in `status` already. |
| HUD widgets | `Hud.tsx` (`HUD_ITEMS`) | Readouts floating on the stage: **four only, each shown with its mode: guiding graph, histogram, focus score, mask size** (Recording, Status and Still exposure go; buffer, guiding number and meridian time fold into the vitals; fps and sensor temperature go to the Camera tab's readout line; RA/Dec and Alt/Az to a row on Aim). Drag anywhere; tap to shrink to one line; switched on and off in the Widgets card; one opacity slider for all widgets and cards. |
| Floating cards | `PictureCard.tsx`, `pictureCard.ts` | A panel opened from the rail: Slew, Solve, Go to, Focus, Rotator, Filter wheel, Flat cover, Display, Widgets. One open at a time. Title and Close in a 40 px strip at the card's left edge, which is also the drag handle (arrow keys move it, double tap puts it back). In front of the stage and the panels, behind dialogs and the tour; never over the header, tab bar or status bar. Remembers its place per card. |
| Start strip | `StatusStrip.tsx`, `LongExposure.tsx` | Under the picture on every tab while the camera is open: the **Video / Still** switch, **Start** (says what it records and how much, and what is kept), **Snap**. While recording, the **recording bar** takes its place on every tab: the ring is Stop (it asks first, then falls back to running after 8 s), Pause beside it. **Revamp (A): 58 px in every state** (idle, recording, Stop asked, paused by you, paused for the flip, saving): two lines cut with an ellipsis, never wrapped; the sentence that says why it is paused is behind a tap; the paused buttons are **Resume** and **End** (accessible name *End recording*). |
| Tab panel | `*Tab.tsx` | The controls of the selected tab. See [what goes where](#what-goes-where). |
| Tab bar | `App.tsx` (`TABS`) | Camera, Focus, Aim, Track, Record, More, in the order of a session. A mark on a tab says ready, needs attention, problem or recording, with its reason as the tooltip and for screen readers. |
| Status bar | `StatusBar.tsx`, `messages.ts` | One reserved line at the bottom, always there. **Revamp (A): when nothing needs you it says the session in one sentence (*Ready to record*, *Recording*, *Paused by you*): no countdowns, nothing the strip or the vitals say.** The worst message first, a chevron to read all of them, **Dismiss** (per message, remembered until the condition changes), the software version at the right. Where warnings and advice about the setup live: no tab carries a paragraph of them. Colour: red data may be lost, amber do something, blue-green good to know. |
| Hide controls | `App.tsx` (`full`) | Hides header (and so the gear), panel, tabs and Start strip; the status bar and, while recording, a red **Recording · Stop** stay. **Show controls** brings everything back. |
| Dialogs | `Modal.tsx` | A real modal: focus trap, inert page, Escape. A full-screen sheet on a phone, a centred panel on a wide screen. Used for Files, Optical setups, Flats and darks, and the Record tab's sheets. |
| Sky sheet | `web/src/sky/` (`SkySheet.tsx`, `route.ts`, `skyApi.ts`, `SkyEntry.tsx`) | The sky as a full-screen layer at `#sky[/<id>]`, a lazy chunk (nothing of it is requested before it opens). Three rows that never change height: the head (Camera, search, `?`), the body, the app's status bar (kept visible). **The map** (`SkyMap.tsx`, the pinned `<sky-view>`) fills the body and never changes size; the panel (`.sky-panel`: Tonight, lists, the card, Layers) lies over it as a bottom sheet (a column beside it on a phone held sideways), its handle cycles peek, half and full, and the wrapper offsets the centre by what the panel, the recording bar and the Stop strip cover. A tap on the map is a suggestion that ends in the same `#sky/<id>` selection and card as a search pick; the map never sends a move. While the Stop strip shows the panel ends 12 px above it. Layers (top left) are `role="switch"` from the component's own `layerDefs`, kept on the phone per profile; in the red theme the map is the component's strict red. Opened from one quiet row (`SkyEntry`) at the foot of the Go to card and under the Aim tab's Go to; no tab, no rail button. **A running move's Stop bar is a pattern:** while the mount moves, a 64 px strip lies over the foot of the body (never in the layout, so nothing shifts) with the progress and a STOP of at least 120 x 64 px and 12 px clear of any other control; it is the Go to card's progress and Stop shown where the card is hidden, built like the recording bar (`danger stop`, the one filled control in the red theme), and the words stay in the status bar. A recording's bar (`RecBar`) is pinned at the top of the sheet. Where Go to cannot work it is greyed with its reason in words under it (`aria-disabled` and `aria-describedby`), never hidden. |
| Guides | `Tour.tsx`, `Term.tsx` | The tour dims the screen and lights one control at a time; a word with an **i** opens a one-sentence meaning. |

## The principle

**Controls you use while looking at the picture live on the left rail and open as floating cards. Each tab leads with the operational controls of its step (what you do or watch during the session there); what you set once is below them, in a closed row of the group called Setup. The numbers you watch are the vitals strip on the picture, said once. A state you must be told about is a chip or a status-bar message. A device that may be absent has its rail item absent, not greyed.** ([ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md) amends 0029's "the tabs hold what you set once or read in passing".)

The decisions behind it:

- [ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md): the screen is fixed (the page never scrolls, the picture keeps its size) and what comes and goes is a chip on the picture, not a line that moves the controls.
- [ADR 0029](../adr/0029-rail-and-floating-cards.md): a rail at the left, always there, one icon and one word per picture tool or panel; panels open as floating cards, so the picture and the rail never change place.
- [ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md): tabs lead with operational controls; the vitals strip; the 58 px strip; what the Record tab and the status bar say during a recording; the names; the flip UI.
- [ADR 0045](../adr/0045-rotators.md): a device most setups lack gets a rail button only while it is connected (absent, not greyed); its connection is in a tab.
- [ADR 0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md): one container for every card (`PictureCard`), with the title, Close and the drag handle in a strip at its left edge, over the whole page and never over the header, tab bar or status bar.

Components to copy from: `Rail.tsx` (the items, reasons and badges), `PictureCard.tsx` (the container), `FilterWheelCard.tsx` (the simplest card), `RotatorCard.tsx` (a richer one), `FilterWheelPanel.tsx` (the matching connection section in a tab), `StatusStrip.tsx` (`chipsFor`, `notesFor`), `messages.ts` (status-bar messages).

"Read in passing" means a state or a readout you glance at, not a control you press while watching the picture: a summary line, a mark on a tab, a value in a set-once section.

## What goes where

Ask four questions about the thing you are adding, in this order.

1. **Is it a state the person must be told about, whether or not they are looking?** It is a message, a chip or a mark, never a paragraph in a tab.
   - Something about the picture they are looking at (clipping, no Sun, parked, calibrating): a **chip** on the picture (`chipsFor`).
   - A fact that is good to know, with no action: a line in the **notes chip** (`notesFor`).
   - Advice or a warning about the equipment or the plan (the drive is slow, no stacker, USB trouble): a **status-bar message** (`messages.ts`), with a stable id, a short text that says what to do, and a longer form behind the tap.
   - Where a step stands: its **tab mark**.
   - A number the person watches while recording or guiding (the guiding error, the buffer, drops, free space, time to the flip): a cell of the **vitals strip**, never a widget, never repeated in a tab or the status bar's idle text.
2. **Is it a control the person uses while looking at the picture, many times in a session?** It goes on the **rail**: acts at once if it is a toggle (Stretch), opens a **floating card** if it needs room (Slew, Focus, Display). The card shows the control and the readout it needs, and nothing that is set once.
3. **Is it what the person does or watches during the session in that tab's step, or a setting set once, or something read in passing?** The first goes at the **top of the tab**, open (Aim: the pointing offset and where it points; Track: the guiding state and Stop guiding; Record while recording: *This recording*). A setting set once or read in passing goes in a **tab**, as a `Section` or a collapsed `Disclosure` with a one-line summary, in the group called **Setup** (never "Set up" or "Set once"; the first-run wizard is the **Setup wizard**), in the tab where its step happens (Camera: the camera and what it sees; Focus: focus assist and the focuser; Aim: the mount; Track: what to follow and guiding; Record: the plan; More: what an imaging session sets once and leaves alone: optical setup, stacking, plate solving, eclipse, sequences; Settings, the gear: what belongs to the box: site and clock, storage, power, language, advanced, help). A plan with several decisions is a list of rows that each open a sheet (the Record tab).
4. **May the device be absent?** Its rail button is **absent**, not greyed, while it is not connected ([ADR 0045](../adr/0045-rotators.md)), and its connection (find, connect, disconnect, name) is a section in a tab. A control that exists for everyone but does not apply now is **greyed with its reason** (next section).

A control that appears in a tab and in a card breaks the principle: the control is in the card and the tab holds a readout that points to it. **Decided exception (2026-12-12 list item 2, revamp):** the focuser's pad is on the Focus tab and the rail's Focus card keeps its pad: one component, shown in both. A fact is said in one place: a tab does not repeat what the strip or the vitals say.

### Greyed or absent

- **Greyed, with its reason written visibly** ([ADR 0021](../adr/0021-use-profiles.md), [0022](../adr/0022-fixed-view-and-overlay-chips.md)): any control that does not apply to the profile (`sun_white`, `sun_ha`, `moon`, `planet`, `other`), to the state of a device (parked, recording, no mount) or to a missing prerequisite. The reason is a line under the control (`gate-why hint-text`, role `note`) that the control points to with `aria-describedby`; `Segmented` does this for you once per group; `Why` (`Profile.tsx`) does it for profile reasons. A `title` alone is not a reason: a phone has no hover. The API refuses nothing because of the profile.
- **Absent, not greyed**: the rail button of a device most setups lack (rotator, filter wheel, flat cover), while it is not connected. The connection stays in its tab.
- **Today's exceptions to this rule**, so you do not copy them blindly: the Solve rail button is hidden for the Sun profiles (`Rail.tsx`, `hidden: !solveApplies(status)`), which is a profile rule applied as an absence and is **decided**: the owner accepted it on 2026-12-12 and ADR 0021 now says so (a Sun user never has stars; no other control gets this exception); the Camera tab shows the three device sections even when no device is connected ("none"); the Focus tab shows the focuser section as "none connected" and the rail's Focus button is greyed, not absent. The owner has not decided which of these stays ([critique, P2-1](ui-consistency-critique-2026-12-12.md)).

### Hardware that moves

- A control that moves a **mount** asks first, in place, with the inline confirmation (`.confirm`, role `alertdialog`, red border): a sentence that says what will move and what to check ("Make sure the telescope and cables are clear"), a Cancel button, and the danger button named for the action. Copy `SendHome` in `AimTab.tsx`. Go to, Send home, Search home, Sync, Sync and go to, and the meridian flip all do this. The hold-to-move slew pad is the exception that proves the rule: it moves only while the finger is down, always stops on release, on losing focus and on leaving the page, and has STOP.
- Anything that moves while it could spoil a recording (rotator, focuser, filter wheel, flat cover) is **greyed while a recording runs** with the reason ("it would spoil the frames being taken. Stop the recording first"); a rotator or focuser may always be halted. These moves have no confirmation: they cannot hurt the mount. Say so in the card if you add a similar device.
- A recording's Stop asks first for a sequence or a series of bursts (`StopAsk`) and falls back to "running" after 8 s; a missed answer is never a Stop.
- A confirmation that is also a native `window.confirm` is a bug (the Home Screen app draws it differently); use `.confirm`.
- Switching a cooler off is immediate ([ADR 0040](../adr/0040-switch-the-cooler-off-at-once.md); its standing rule that the app never switches a cooler on by itself is withdrawn, 2026-12-14).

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
- **A recording locks the plan**: the Record tab's fields are disabled with a visible line ("Locked while recording. These settings apply to the next recording."). While recording, the Record tab leads with *This recording* and shows only what the strip and the vitals do not say (the drive's write speed, drops by burst, free space and bursts left, the file, and the switches for when it ends); the plan follows, locked.
- **The strip under the picture is 58 px in every state**, so the controls below never move.
- **Everything that comes and goes sits on the picture as a chip**, never in a line that moves the controls ([ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md)).

**Deep sky: a row or a card selects, the Inspector edits** (owner, 2026-12-22). In the Night, the Plan list and the Target card nothing is a field or an editing button; every change of a block or a target (exposure, frames, gain, filter, start, on or off, order, remove) is a control of the Inspector (`web/src/deepsky/sequence/Inspector.tsx`; in Plan it is the rail's Inspector tab). **The ? button explains the panel in use**: a panel that is built registers its help (`help.panel.<id>`, `registerHelp` in `web/src/shell/helpTopics.ts`), and `check-deepsky-panels.mjs` fails without it. Help is for what the panel is; the reason a control is greyed stays written under that control.

## Sizes, scrolling and phones

- **The page never scrolls.** `html`, `body` and `#root` fill the viewport and `.app` is a grid of that height; the tab panel scrolls inside itself; a card scrolls inside itself; a sheet scrolls inside itself. Never add `overflow: visible` content that can grow the page.
- **Nothing may make the document taller or wider than the window, or scroll it** ([#459](https://github.com/skyctl-space/skyctl/issues/459)): `html`, `body` and `.app` clip their overflow, and a scroll call (`scrollIntoView`, `focus()`) must not move the document (use `showInScroller` or `{ preventScroll: true }`). `fixed-view.spec.ts` checks it on every tab, in three languages; `overflow.ts` lists what sticks out.
- **The picture's height does not depend on what is shown** on that tab, **and it is one size and place on every tab** (ADR 0022 point 2, addendum 2026-12-29: on a portrait phone, and on a tablet held upright below 900 px wide, `--pic-h` is `min(36dvh, 75vw)` for Camera, Focus, Aim, Track, Record and More; a tab that needs more room scrolls its own panel). A chip, a card or the Start strip never changes it.
- **Tap targets are at least 44 px** (`--tap` is 48 px; `button.small` is 44). The known exceptions are listed in the critique (P2-9); do not add to them. A control that is only an icon has an `aria-label`. The header's icon buttons are 40 px at 480 px or less (portrait), a deliberate choice of #334 extended for the gear (ADR 0056), and keep their names for screen readers.
- **Text is at least 12 px** and reads against its background in the night, the daylight and the red theme (round 3 found no text under 12 px; `contrast.spec.ts` checks contrast in the first two, `check-theme-contrast.mjs` in the red one).
- **Narrow portrait phones** ([#334](https://github.com/skyctl-space/skyctl/pull/334), `narrow-phone.spec.ts`): up to 440 px the Start label reads `Start · 100 frames` (it wraps rather than being cut at 320 px); up to 400 px the rail is 52 px wide (`--rail-w`); up to 480 px the header buttons are 40 px icons (five of them: `?`, Files, theme, gear, Hide controls), at 340 px or less the wordmark's text goes; the `.strip` grid track is `minmax(0, 1fr)` so a long Start row can never widen the page. Landscape phones keep the tab bar on the right.
- **Record tab on a phone** ([#283](https://github.com/skyctl-space/skyctl/issues/283)): the status bar must not cut its message to nothing (Change, Dismiss and the version share the width), the inline "Stop recording?" must not wrap to three lines, and the Set up chip must not sit on a readout. The chip over the Mount position widget is still open.
- **A card on a small phone** is as tall as the room between the header and the tab bar and scrolls inside; it opens below the Start strip when the picture is too short; it never goes off screen.
- **Look at it at 320, 360, 390 and 412 px wide and at 1280.** At 390 x 844 the picture is the same on every tab (330 x 248, in a 293 px slot with the vitals strip), and only 5 of the 13 rail buttons fit without scrolling the rail: a new rail button is not free.
- **Three themes** (`data-theme` is `night`, the default, `day` or `red`; the header button cycles day, night, red) must work for everything you add: use the CSS variables (`--fg`, `--muted`, `--bad`, `--warn`, `--ok`, `--control-line`), not colours.
- **The red theme** (`data-theme="red"`, to keep dark-adapted eyes) is ONE red ink on near-black: the palette is in `styles.css` (`:root[data-theme='red']`), its contrast ratios are checked by `web/scripts/check-theme-contrast.mjs` (CI) and the red is STRICT (owner's decision of 2026-12-16): green = blue = 0 in every colour, two ink levels (text `#ff0000`, dim `#e00000`), so there is **no orange, green, blue, grey or white anywhere in the chrome**. Pure red tops out near 5.2:1, so the text floor is 4.0:1 and rank comes from size, weight, position and outline: a primary or selected control is an OUTLINE (2 px, bold), a danger is a double line, a greyed control is dashed, state dots have shapes, and **STOP is the only filled control** (bars that show a quantity excepted). State (ok, warn, bad, info) is the same ink: carry it with the word, the shape (`ToneIcon`), the weight and the border style (solid, dashed, dotted), never with hue. Never write a colour in a component or a rule: use the tokens, and when a fixed colour is unavoidable add its red override next to the rest of the red block at the end of `styles.css`. The live picture is the camera's image and keeps its Display settings (the overlays drawn over it are red); `theme-color` follows the theme (`src/theme.ts`). `theme-red.spec.ts` walks the main screens, Settings and a dialog and fails on any computed colour (colour, background, border, shadow, gradient, fill, stroke, ::before and ::after) with green or blue in it, and on any filled block that is not STOP.

## Copy

- **Plain text that says what to do.** "Connect the mount first (Aim tab)", not "Mount unavailable". Name the control, the tab or the rail button the person should use. Short sentences; no jargon without a glossary entry; no apology. Real limits are said honestly ("not yet tried on a real mount") but briefly.
- **Never the word "beta".** A driver or feature that has been tried on one unit says exactly that ("tried on one Gemini unit, firmware 338").
- **The revamp's names** ([ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md)): **Guiding** (not Hold position) with the states Guiding, Guiding by drift, Off target, Guiding paused, Lost; **Learn now** (the pointing offset, and its chip); **Forget**; **End** (accessible name *End recording*); **Setup** and **Setup wizard**; **Stop** only for the recording and **STOP** only for the mount, every other stop names its object (Stop guiding, Stop the flip); **Abort flip**.
- **One word for one thing, everywhere.** Before naming something, search `web/src` for the word and for its neighbours. Today's duplicates are listed in the critique (Stop and Halt, Close and Disconnect, Filters and Filter wheel, Cover and Flat cover, calibration for the guider and for flats). Do not add a new variant.
- **Names are strings that tests and the manual read.** The Playwright tests find controls by role and name; `web/src/content/tour.json` points at controls by selector; `docs/guide/` quotes the words. Renaming a string means changing all three: `grep -rn "the old words" web/src web/e2e docs/guide`.
- **Names are local, metadata is UTC** ([ADR 0031](../adr/0031-name-files-in-local-time.md)): a file or folder name shows the Pi's local date and time; times inside files are UTC. Show a UTC time only when it is the thing the person asked for.
- **Dates and sizes** use the helpers in `saved.ts`, `ui.tsx` (`endsText`) and `Storage.tsx` (`gb`); do not format them again.
- **A time of day follows the browser's 12 or 24 hour setting**, on every screen: format it with `formatTime` (or `serverTime` for a time the server already wrote out) from `web/src/timeofday.ts`, never with `toLocaleTimeString` or a hand-made HH:MM; `node web/scripts/check-time-format.mjs` (CI) fails otherwise.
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

Put it where its step happens, collapsed, with a one-line summary in the `Disclosure` title row; or, if it is set once and left alone, in More (about the session) or in a section of Settings (about the box: register it with `registerSection`, wrap the component, give it a summary line and say with `safeDuringRecording` whether it works while recording). Use `Switch`, `Segmented`, `Field` or `RangeField`. If it does not apply to a profile, add the feature to `profile.ts` (`why`) so it is greyed with a reason on every screen that shows it. If the server saves it, use `useSetting` (kept on the Pi); if it is only for this browser, use `localStorage` and say so in the hint. Add the route to `crates/server/data/api-routes.json` and regenerate the OpenAPI file, as AGENTS.md says.

### A new message, chip or mark

A message goes in `messages.ts` with a stable id and a signature; a chip in `chipsFor` (warns about the picture) or `notesFor` (good to know); a tab mark in the `tone()` function of `App.tsx`. Do not add a fourth way to say the same thing: look first whether the status bar already says it.

## Deep-sky UX rules (so small decisions are not needed)

Eight rules for the deep-sky screens, from the second cohesion review of 2026-12-22 (it listed the small choices that no longer agreed). The owner adopted them on 2026-12-22. Before you name a button, a state or a reason, read them; a pull request that breaks one says why.

1. **One verb table.** The run's verbs are *Start the night, Pause, Resume, Skip target, End the night, Abort, Park, Stop motion*. A confirmation repeats the button's verb ("Abort the night?" has **Abort**). Any other start names its object ("Take 10 frames", "Start guiding"). A new verb is added to the table below in the same pull request, or it is not used. Example: Monitor had two orange primaries ("Start the night" and "Save 10 frames"); the second is a plain "Take 10 frames".
2. **One task, one name.** A task (Autofocus, Polar alignment, Darks and flats, Plate solve) has the same name on its row, its button, its sheet, its help and its messages. Grep before naming. Example: "Autofocus" (Equipment row) was also "Run a focus loop" (Monitor), "Autofocus on stars" (confirmation) and "HFR and autofocus on stars" (card); it is "Autofocus" everywhere.
3. **State is said once.** The run bar says what the box is doing now; the status bar says only what needs you; cards show numbers and history, never the run sentence; all progress reads one selector of `status.plan_run`, no view counts on its own. Example: "Nothing is running." was said four times on Sequence; it stays on the run bar.
4. **Greyed = dashed + a reason + the way out.** Every disabled control has its reason written under it, and the reason names a real place (a rail destination, an Equipment row or a Settings section, never "tab"). When the fix is one tap, the reason **is** that button. When the screen can fix it itself, it does (deep sky keeps the camera in single exposures; nobody is asked). Dashed means greyed and nothing else. Example: Pause was greyed for a whole plan run with no reason; it says why and what to press.
5. **One primary per state, one route per job.** While idle the only filled button on a workspace is the run bar's primary. There is one way to add a target ("Add to the night", the same everywhere) and one editor (the Inspector). A second route to the same job needs the owner's yes. Example: five routes added a target (search "+", "Add to plan", "Use as target", "Add from search", "Add target").
6. **Only what works tonight, in deep-sky words.** Nothing "coming soon" or "later" on screen. No Sun, Video/Still, "ms" or tab names in deep sky. A default (block, filter, profile, rate) is taken from the connected equipment, never from the solar product. Example: every new target defaulted to "L 20 x 120 s", whatever the camera and the filters were.
7. **Budgets are checks.** At 1180x820: at most 25 controls per workspace, 3 cards per column and 16 Inspector controls before Advanced; the first card's content is visible without scrolling. The Playwright count prints the numbers in every UI pull request, and one over budget says why. Example: a workspace that grows a 26th control drops one or says why.
8. **Phone = the run bar's rescue set, in the same order, and status.** The same buttons, names and order as the iPad run bar, and no card the current run does not use. Example: Abort is direct on the phone and in More on the iPad; both are the run bar's Abort, in the same place of the order.

### The one-verb table

| Action | The one word | Not |
|---|---|---|
| Begin the plan run | **Start the night** | Start the plan, Run |
| Hold the run | **Pause** / **Resume** | Hold, Continue |
| Leave the current target | **Skip target** | Next, Skip |
| End the run, keeping the data | **End the night** | Finish, Stop the plan |
| End the run now | **Abort** | Cancel the run, Kill |
| Put the mount away | **Park** | Stow |
| Stop mount or focuser motion | **Stop motion** | Halt, Stop slew |
| Focus on stars | **Autofocus** | Run a focus loop, Autofocus on stars, Focus loop |
| Align the polar axis | **Polar alignment** | Polar align, Polar check |
| Calibration frames | **Darks and flats** | Calibration run |
| Find the pointing | **Plate solve** | Solve, Astrometry |
| Add a target to the plan | **Add to the night** | Add to plan, Use as target, Add from search, Add target |
| Change a target | **Edit** (opens the Inspector) | Edit in Sequence |
| A few test frames | **Take N frames** | Save N frames, Test exposure |

### Control budget (25 per workspace)

Counted by the Playwright run at 1180x820 (an iPad in landscape) on a workspace with the plan loaded and nothing running: the buttons, inputs, switches and links a person can reach, not counting the rail, the header and the run bar. The numbers go in the pull request body. The counting needs a browser, so it is not in `web/scripts/check-ui-rules.mjs`, which has to run in a few seconds.

### The checks

`npm run check-ui-rules` (in `web`; `web/scripts/check-ui-rules.mjs`) reads the deep-sky texts of `en.json` and lists where rules 1, 2, 4 and 6 are broken (a verb of the table spelled another way, a second name for a task, "tab" in a reason, "coming soon"). It only **warns**: it exits 0 unless `--strict` is given, and it is not in CI yet. The list as it stands is in [ui-rules-violations.md](ui-rules-violations.md) (`--write` rewrites it). When the list is short, the check goes into CI as a failing one.

## Before a UI pull request

1. `cd web && npm ci && npm run build` (type-check and production build).
2. `cargo build --release -p skyctl-server`, then `PLAYWRIGHT_BROWSERS_PATH=<dir> npx playwright test` from `web/`. Run at least the specs near your change: `ui.spec.ts`, `round2.spec.ts`, `round3.spec.ts` (sizes and clipping at several viewports), `narrow-phone.spec.ts` (320 and 360 px), `cards.spec.ts`, `picture-controls.spec.ts`, `tour.spec.ts`, `contrast.spec.ts`, and the spec of the device or tab you touched. Each runs on a phone and a desktop viewport.
3. **Look at it** (`web/e2e/record-tab-shots.mjs` shows how to drive the simulators and mock WebSocket states): at 320, 360, 390 and 412 px wide and at 1280, on the tab you changed, with every device connected and with none, in both themes. Check the page does not scroll, nothing is cut, no control is under 44 px, no chip sits on a readout, and the rail still shows what it showed.
4. Strings: every text goes through a key, whole sentences with named parameters, never pieces glued together (French and Spanish put the words in another order): [translating.md](translating.md), then `node web/scripts/check-i18n.mjs` and `node web/scripts/i18n-extract.mjs --audit` (what is still a literal). `grep` for any string you renamed in `web/src`, `web/e2e` and `docs/guide`; update the tour (`tour.json`, `glossary.json`) and run `node web/scripts/gen-guide-docs.mjs`. Look at the screen with the pseudo-locale (`localStorage.setItem('rf-lang', 'qps')`: every text about 40 % longer): it must still fit.
5. Nothing may make the document taller than the window: `fixed-view.spec.ts` checks it (a control taller than its row sticks out and does).
6. The revamp's rules ([ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md)): a number the person watches is in the vitals, said once; the strip is 58 px in every state; the names above; nothing that ships today is dropped or moved without the owner's decision (a deep-sky feature already shipping stays where it is); the daylight theme is checked once on main in the final pass, night and red in every pull request; run `scripts/local-ci.sh` where it exists and push when it is green.
7. Docs: `docs/guide/` for what a person sees, `docs/reference/api.md` for the API, an ADR for a cross-cutting decision, and this page if you changed a pattern.
8. Say in the pull request what you could not test. "Simulators and desktop Chromium emulation only; no real phone" is a normal and welcome statement.

## Where the app does not follow its own principle yet

**Superseded in part by the revamp ([ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md)).** The owner decided on 2026-12-18 that the tabs lead with their operational controls and that no control is moved to a new card because of this list: rows 1 and 4 below (Aim's Go to, Sync, Send home; Track's Start tracking, Calibrate, Guiding) **stay in their tabs** and the tabs put them first; row 2 keeps the pad in both places; row 3 is as it was; row 5 stays in Camera. The order of steps after the table is withdrawn for rows 1, 4 and 5. A deep-sky feature that already ships stays where it is on the solar and planetary screens, and the only feature that leaves the solar and planetary Aim tab is **Polar alignment**, which belongs to the deep-sky UI and goes when its `polar` panel is wired (same pull request or later, never earlier). The rows are kept as the record of what the 2026-12-12 critique measured.

Measured on the simulators on 2026-12-12 (see [the critique](ui-consistency-critique-2026-12-12.md)): at 390 x 844 the picture is 195 to 293 px high and 5 of the 13 rail buttons fit without scrolling the rail (10 of 13 at 1280 x 800), so every item moved to the rail has a price. The list is for the owner to decide item by item. A pull request that moves one of them updates, each time: `web/e2e` (tests find controls by tab), `web/src/content/tour.json` (`tab` and `target` of the steps), the page of `docs/guide/` for that tab and `screen.md`, `node web/scripts/gen-guide-docs.mjs`, and the screenshots at 320, 360, 390, 412 and 1280 px. Those costs are not repeated below.

| # | Where | What a picture-time control does in a tab | Cost of moving it to the rail and a card |
| --- | --- | --- | --- |
| 1 | Aim tab, `AimTab.tsx` (`GoToSun`, `SyncPanel`, `SendHome`, tracking switch and rate) | **Go to** the Sun, Moon or a planet, its confirmation, **Sync**, **Send home**, the tracking switch and rate. The rail's Go to card (`GotoCard.tsx`) shows only the progress and says "Start one on the Aim tab"; Plate solve's Sync and go to is a third copy of the confirmation. | Medium. The card needs the target list, the `needs` block (set your site first) and the confirmation in 336 px; on a 390 px phone the card is nearly full width and covers the picture while you slew. Keep Connect, Mount time and place and Meridian flip settings (set once) in the tab. Merge the three confirmations into one component first. |
| 2 | Focus tab, `FocuserPanel.tsx` | **Step, move, Stop, Go to position, autofocus** are in the tab; the rail card (`FocusCard.tsx`) has a second copy of step, move and Stop. | Small. The card is already there: delete the tab's copy of step, move and Stop and keep autofocus, the saved position and settings as a short section, or move autofocus into the card. The Focus rail button is greyed when absent; the rule says absent. |
| 3 | Focus tab, `FocusAssist.tsx` | The **focus assist switch** and its score (the score is also a HUD widget on the picture). | Small. A switch in the Focus card; the score stays the widget. |
| 4 | Track tab, `TrackTab.tsx` | **Start tracking, Calibrate, Start guiding, Stop guiding**: pressed while watching the Sun in the picture; the tab mark and the Guiding widget show the result. | Large. A four-step checklist with several messages (`needs`, failed calibration, off target, pulse counts) does not fit a card on a short phone. A compact card (state and one primary button) with the full checklist kept in the tab is the likely shape. Touches `tour.json` steps `calibrate` and `hold`. |
| 5 | Camera tab, `CameraTab.tsx` | **Exposure, gain and the histogram** are used while looking at the picture more than anything else. | Not recommended as a card: a card hides the picture and the histogram they are judged against, unless dragged, and only one card is open at a time. If moved, a one-row card (a slider and the fine buttons) is the only shape that works. Decide last, after a real phone has judged the cards. |
| 6 | Aim tab, "Open the slew pad" button and paragraph (`AimTab.tsx`) | Done on 2026-12-14 ([the Aim tab critique](aim-tab-critique-2026-12-14.md), proposal A): the button and its paragraph are gone; the Aim tab's Go to row is the one primary action and opens the Go to card. | None left. |
| 7 | Camera tab, filter wheel, rotator and flat cover sections | Connection only (set once): correct for a tab. They show "none" when absent while their rail items are absent: consistent with the rule. | None, apart from one name each (rail label, card title, tab section). |

Suggested order, each step a pull request the owner can stop after:

0. The quick wins of the critique (one Stop, one confirmation style, the repeated switches named once, tap sizes, the Set up chip over the Mount position widget) and the decision on the rail's capacity: no move yet.
1. Items 6 and 2, then 3: they are small, the cards already exist, and they remove the only control that exists twice.
2. Item 1: Go to, Sync and Send home into a Go to card, which also ends the three copies of the confirmation. Judge it on a real phone before going on (ADR 0046 says the cards have been tried on simulators and a browser only).
3. Item 4, as a compact card.
4. Item 5 only if the earlier steps work on the phone.

Other places the code does not follow the rules above (greyed or absent, one pattern for a thing, 44 px taps, one word for one thing) are listed with file and line in the critique, with ten quick wins.
