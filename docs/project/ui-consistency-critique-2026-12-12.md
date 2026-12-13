# Web UI consistency critique, 2026-12-12

Method: design review of `web/src` read from the code, plus rendered pages on the simulators at 320x556, 360x740, 390x844, 412x915 and 1280x800 (all six tabs, every rail card, a device-less state, and 667x375 landscape), plus a script that lists every control under 44 px on each tab. The impeccable `detect` scan of `web/src` returned no findings (it judges markup, not consistency); a URL scan timed out because the page keeps a WebSocket open. This run was single-context (no sub-agents were started), so there is no separate detector-blind second opinion.

Scope: consistency across the whole UI (the owner's request of 2026-12-12). Nothing was changed. The yardstick is the design principle in [ui-guidelines.md](ui-guidelines.md#the-principle): controls used while looking at the picture live on the rail as floating cards, tabs hold what is set once or read in passing, a state you must be told about is a chip or a status-bar message, a device that may be absent has its rail item absent. The owner reviews this first.

Screenshots are outside the repository (`/Volumes/Extreme Pro/sunrust/.local/uicrit-shots/`, 80 files, named `<width>-tab-<tab>.png`, `<width>-card-<card>.png`, `<width>-bare-<tab>.png`). The server was a simulator server with a data folder that did not exist, so "Drive not available" in the status bar and on the Start button is an artefact of the test setup, not a finding.

## Score

Previous rounds: 27 (first), 29, 30 (round 3, 2026-11-27, v0.8.1). The owner remembers the last as 27; the last file in `.impeccable/critique/` says 30/40. This round is **29/40 (Good, low end)**: the earlier defects are mostly fixed, and the UI has since grown four rail cards, three more devices, plate solving, rotators and a second tab pattern, which cost it on consistency and on recognition.

| # | Heuristic | Score | Key issue |
|---|-----------|-------|-----------|
| 1 | Visibility of system status | 3 | Tab marks are computed apart from the content they summarise (`App.tsx:93`); the Set up chip sits on the Mount position widget |
| 2 | Match with the real world | 3 | Plain language mostly; "calibration" means two things, "Go to" a control and a readout |
| 3 | User control and freedom | 3 | Cards close, Escape works, Hide controls works; the rail hides most of its own tools on a phone |
| 4 | Consistency and standards | 2 | Devices live in three different patterns; one control built three ways; ten state-line classes; four ways to say "why greyed" |
| 5 | Error prevention | 3 | Confirmations for hardware moves are good and mostly one pattern; one native `window.confirm`, one Disconnect that does not ask |
| 6 | Recognition rather than recall | 2 | At 390x844, 8 of 13 rail items are below the fold; the same fact is on up to five screens under different names |
| 7 | Flexibility and efficiency | 3 | Rail, cards, arrow keys, remembered card positions; no way to reach Display or Widgets without scrolling the rail |
| 8 | Aesthetic and minimalist design | 3 | Calm and legible; paragraphs of explanation inside panels (Aim, Camera) |
| 9 | Error recovery | 3 | Errors are inline and say what failed; they do not always say what to do, and style differs by where they appear |
| 10 | Help and documentation | 4 | The tour, glossary, "why greyed" lines and the manual are strong; the manual still names a Tools sheet that is gone |
| **Total** | | **29/40** | **Good** |

## What improved since round 3

- Landscape 667x375: Hide controls is no longer covered by the tab bar (the bar moves to the right edge; checked with a hit test).
- Tap targets: round 3 counted 705 controls under 44 px, then 6. Now at 390 px there are 6 per tab (rail scroll arrow 22 px high, the Video and Still switch 35 and 47 by 41, Change and Dismiss in the status bar 39 high, Got it 32), and at 320 and 360 px four header icons at 40 px (a deliberate choice in #334).
- `alert()` for "Use my location" is gone (no `alert(` call remains in `web/src`).
- "Optical setup" and the profile wording are steadier; the word "beta" appears nowhere in `web/src`.
- Narrow phones (#334): 320 px has no horizontal overflow on any tab, title and logo are whole, Start and Snap are on screen.

Not improved: the tab marks still contradict content in principle (computed in `App.tsx:93` from its own rules); the Set up chip still covers other readouts (#283 defect 3); label wording still differs between screens; the picture still changes height from tab to tab (293, 229, 293, 246, 195, 195 px on Camera, Focus, Aim, Track, Record, More at 390x844).

## What is working

- One container for every rail card (`PictureCard.tsx`), with the strip, drag, remembered place and phone limits written once (ADR 0046). A new card costs about 30 lines and inherits all of it.
- One "why greyed" idea, already in code: `Segmented` (`ui.tsx:88`) says it once per group and wires `aria-describedby`; `gate-why` lines sit under the control that is off. The idea is right; the problem is that it was not used everywhere.
- Hardware moves ask first, in the place where the button was, with a red-bordered block and a Cancel beside the danger button (`.confirm`, 12 uses). The recording Stop asks, then falls back to "running" after 8 s (`StatusStrip.tsx:243`).
- The device-absent rule for rotator, wheel and cover keeps the rail short for most people.

## Findings

Severity follows the skill: P0 blocks a task, P1 causes real confusion, P2 is an annoyance with a workaround, P3 is polish. There is no P0.

### P1

**P1-1. A device has no predictable home: three patterns for the same kind of thing.**
Camera: connection and controls in the Camera tab. Mount: connection, Go to, sync, clock, flip, tracking in the Aim tab, plus Slew and Go to on the rail. Focuser: its tab (Focus), plus a rail card that repeats the step, move and stop controls of the tab (`FocusCard.tsx:24-35` against `FocuserPanel.tsx:84-95`, two copies of one control), and its rail button is greyed when absent (`Rail.tsx:44`). Rotator, filter wheel, flat cover: connection in a Camera-tab disclosure that is always shown with "none" (`CameraTab.tsx:203-215`), control in a rail card whose button is absent (`Rail.tsx:46-48`). So: absent in one place, present and empty in another; "Focus" means the tab (assist plus focuser) and the rail card (focuser only, titled "Focuser").
Why it matters: a person who has a filter wheel looks for it in the tab, finds a connect form, then finds the real control on the rail; a person without one sees "Filter wheel none" on the Camera tab and nothing on the rail. The rule is in ADR 0045 for the rotator only.
Fix: apply the principle to all five: connection (set once) is a tab section, the control is a rail card, the rail item is absent while the device is. The focuser is the one that breaks it (two copies of the moves, a greyed rail button); the others follow it. See item 2 of the last section of the guidelines page.

**P1-2. The rail does not fit its own contents on a phone.**
At 390x844, 5 of 13 items are visible (Slew, Go to, Focus, Rotator, Filters); Zoom in, Zoom out, Stretch, Prominence, Overlays, Region, Display and Widgets are behind a scroll arrow 22 px tall (`Rail.tsx:~89`, measured `rail-more` 52x22). At 412 px: 6 of 13. At 1280x800: 10 of 13, so Region, Display and Widgets are below the fold even on a desktop. With a flat cover connected it is one more.
Why it matters: the tools the picture needs most (zoom, stretch) are the ones pushed away by device buttons most people do not own, and the rail is the place the owner wants to move more things to.
Fix: split the rail into two groups with their own rule (always-there picture tools first, then panels, then absent-by-default devices last), or let the picture tools sit in a row above the picture on a phone. Any plan to add rail items must first decide this. Needs a decision.

**P1-3. The Go to card is a readout that looks like a control, and the Go to control is in a tab.**
Rail "Go to" opens a card that says "No Go to is running. Start one on the Aim tab" when idle (`GotoCard.tsx:60`); the control (target list, "Go to Sun", the confirmation) is in `AimTab.tsx:325` (`GoToSun`). The Aim tab also carries an "Open the slew pad" button and a paragraph that explains the rail (`AimTab.tsx:416-419`): a tab pointing to a rail item that does what the tab could do. Plate solve's Sync and go to (`SolveOverlay.tsx:84-96`) is a third Go to with its own copy of the confirmation. So the owner's observation is right, with one correction: the card is not a second Go to control; it is a progress readout named like one.
Fix, small: name the card for what it shows ("Go to progress", rail label "Going to" or the distance badge only), and drop the "Open the slew pad" button and paragraph in favour of one line. Fix, large: move the Go to control into the card, which is what the principle asks (item 1 of the last section of the guidelines page).

**P1-4. The same fact is shown in several places, each worded and computed separately.**

| Fact | Where it is shown |
| --- | --- |
| Mount tracking on or off | Aim tab switch (`AimTab.tsx:425`), Aim tab tags (`MountState`), Track tab step "Mount solar tracking" as a button (`TrackTab.tsx:~123`), the Aim tab mark (`App.tsx:93`), Mount line of the HUD widget, Ready card |
| Flat and dark applied | Camera tab "Flats and darks" row (`CameraTab.tsx:273`), HUD "Flat" and "Dark" links (`Hud.tsx:250`), Ready card "Calibration" |
| Optical setup | Camera tab "In use:" line (`CameraTab.tsx:~250`), More "Optical setup" row, Ready card, the focuser panel ("Optical setup X: in focus at") |
| Site and clock | More "Site and clock", Aim "Mount time and place", the notes chip, Ready card, the Aim "Set your site first" block, the Go to "Set your site first" block |
| Drive and free space | Record "Saving to" row, More "Storage", status bar, HUD "Storage", Start strip line, Ready card |
| Focuser position | Focus tab, rail card, the tab section's summary line |
The values come from one status object, so numbers do not drift; the words, the verbs and the controls do. The sharpest case: tracking is a Switch in Aim ("Solar tracking") and a primary button in Track ("Turn on solar tracking"), for the same command.
Fix: for each fact choose one place that can change it and make the others read-only text that links there (the chip and notes pattern already does this). Quick for the wording; needs a decision for which place owns it.

**P1-5. The Set up chip covers other readouts.**
At 390x844 the "Set up 2 of 5" pill sits on the Mount position widget on Focus, Aim, Track, Record and More (measured by overlap test; `390-tab-aim.png`, `320-tab-aim.png`), hiding "RA 15h 48m 00s". It is the third defect of #283 and is still there. At 667x375 the same.
Fix: make the chip a row of the picture's own top strip, or hide the widget's title while the chip is shown. Quick once the owner picks which loses.

### P2

**P2-1. Greyed versus absent: three rules in practice.**
ADR 0021 says a control that does not apply to the profile is greyed with its reason, never hidden. `Rail.tsx:42` hides Solve when the profile is a Sun one (`hidden: !solveApplies(status)`), which is a profile rule. AGENTS.md names the rotator as the one exception; the rail now has four absent-by-default buttons (Solve, Rotator, Filters, Cover). Elsewhere: Slew, Go to and Focus are greyed with a reason; the Focus tab shows the focuser section as "none connected"; the Camera tab shows three "none" disclosures. Decide: a rule for devices (absent when not connected) and a rule for profiles (greyed), written once; Solve then becomes greyed or the ADR gets a second exception.

**P2-2. Four mechanisms for "why this is greyed".**
The rail shows a 5 second note after a tap (`Rail.tsx`, `setNote`) and a tooltip; `Segmented` shows one permanent line per group (`ui.tsx:88`); many buttons use a `gate-why` paragraph (`FocusCard.tsx:41`, `FilterWheelCard.tsx`, `SlewPad.tsx`); profile reasons use `Why` (`Profile.tsx`); a few use only `title` (`AimTab.tsx:~362`, the Go to Sun button when the Sun is below the horizon, and the Start button). The same reason is written with different words: "Connect the mount first (Aim tab)." (`Rail.tsx:41,43`, `RecordTab`), "Connect the mount first." (`SolveOverlay`), "No focuser (ZWO EAF) is connected: Focus tab." (`Rail.tsx:44`) against "No focuser is connected (Focus tab)." (`FocusCard.tsx:17`); the recording lock is one sentence copied into five files with a different noun.
Fix: one helper that returns the reason text for a (device or condition) pair, shown the same way, plus a rule that a greyed control points to its line with `aria-describedby`. Quick: put the strings in one module (`vocab.ts` already holds shared names; `messages.ts` is for status-bar messages only).

**P2-3. One control built several ways.**
- Segmented: `Segmented` (`ui.tsx:88`, radiogroup) is used on Track and in cards; the tracking rate in Aim is hand-built `.seg` buttons with `aria-pressed` (`AimTab.tsx:428`), with no reason line; the Video/Still switch and the Start mode switch are two more. 
- Switch: `Switch` is used nearly everywhere; Plate solve uses a bare checkbox (`SolveOverlay.tsx:67`, class `switch-line`); the camera slider renders a `Switch` for 0/1 controls.
- Connect flows: five forms. Camera: select plus Rescan plus "Open camera". Mount: driver select, connection select, a radio list, "Find my mount", "Connect mount". Focuser, rotator, wheel, cover: select plus Rescan plus "Connect X". Verbs: Open, Connect, Find, Scan. Opposites: "Close camera", "Disconnect mount", "Disconnect the focuser", "Disconnect" (rotator, wheel, cover).
- Detail containers: `Disclosure` (Camera, Focus, Aim, Track, More; one open at a time only on More), row-opens-a-sheet (Record, `RecordTab.tsx:197`, `210`), `Modal` (Optical setups, Calibration, Files), rail card, popover sheet (notes, widgets menu). The Record tab and the More tab hold the same kind of set-once content in two patterns.
Fix: one `DevicePicker` (select, Rescan, Connect) and one pair of verbs (Connect and Disconnect, except the camera which can keep "Open" and "Close" only if it is the documented exception); replace the hand-built segmented and checkbox with the shared components. Quick, except the Record versus More pattern, which needs a decision.

**P2-4. Confirmations: one pattern, four exceptions.**
Twelve inline `.confirm` blocks share the look and a Cancel beside a red button. Exceptions: `window.confirm` for "Call the present position zero" (`FocuserPanel.tsx:127`), which is a native dialog that looks different on the iPhone Home Screen app; "Disconnect mount" never asks, although "Close camera" asks when a recording, calibration or guiding runs (`CameraTab.tsx:279`); the keep-going button is named four ways ("Keep recording", "Keep the camera open", "Keep", "Keep the current profile") where the others say "Cancel"; moves of the rotator ("Go to angle"), the focuser ("Go") and the wheel have no confirmation, while moves of the mount all do. That last difference is reasonable (they cannot hurt a mount) but is written nowhere.
Fix: replace `window.confirm` with `.confirm`; make "Disconnect mount" ask while tracking or guiding; write the rule (what asks, what does not) in the guidelines; choose "Cancel" or a "Keep ..." wording and use it everywhere. Quick.

**P2-5. Stop has four names and two places.**
Slew pad "STOP" (`SlewPad.tsx`), Go to card "STOP", focuser "Stop" (card and tab), rotator "Halt" (twice in the card, `RotatorCard.tsx:59,81`), recording ring "Stop", autofocus "Stop autofocus", calibration "Stop calibration". The cards also keep a `halt` button in the `extra` slot that ADR 0046 says is no longer drawn (`FocusCard.tsx:20`, `RotatorCard.tsx:59`, `GotoCard.tsx:56`): dead code that suggests a Stop is in two places.
Fix: "Stop" everywhere (upper case only for the pad's big button, if the owner wants that), and delete the dead `extra` use. Quick.

**P2-6. Two meanings for "calibration", two for "Go to".**
"Calibrating" is the guiding calibration (chip, Track tab); "Calibration" in the Ready card and "Flats and darks" is the camera's (`CalibrationModal`, event `rf:calibration`). "Go to" is a control (Aim), a card (rail), and in Plate solve "Sync and go to". Fix: "Guiding calibration" and "Flats and darks" in all strings; see P1-3 for Go to. Needs the tests and the guide updated.

**P2-7. Ten classes for "a line of text about state".**
`.hint-text` (defined twice with .88 and .85 rem, `styles.css:123,374`), `.gate-why`, `.err`, `.warn`, `.warn-line`, `.warn-text`, `.needs`, `.locked-line`, `.solve-fail`, `.ready-note`. `.err` is colour only; the chips and tab marks use `ToneIcon` (a shape and a colour). Fix: three states (note, warning, problem) with the icon from `ToneIcon`, and the others become aliases. Quick for the two duplicate rules and the icon on `.err`; the rest is a medium pass.

**P2-8. Rail and Display card repeat three switches under different names.**
Rail "Stretch" and the Display card "Auto-stretch"; rail "Overlays" and "Show overlays"; rail "Prominence" and "Prominence view (software coronagraph)" (`Rail.tsx:51-53`, `DisplayCard.tsx:20-24`). Same setting, so no drift, three names. Fix: one name each. Quick (strings, tests, tour, guide).

**P2-9. Tap sizes still below 44 px.**
Measured: the Video and Still switch 35 to 56 by 41 (`LongExposure.tsx`, `ModeSwitch`), the status bar's Change and Dismiss 39 high, "Got it" in the Ready card 32 high (`styles.css:1411`), the HUD's Flat and Dark links 31 by 17 (`Hud.tsx:250`), the rail scroll arrows 22 high, the file manager's `.fm-tog` and `.fm-tname` 36 (`styles.css:604`). The CSS shows why: the same selector is set in several places (`.pad > *` four times, `.chip` 40, 36, 44; `button` min-height twice; `.quick button` 40 then 44), so the winning value depends on order. Fix: raise those controls to 44 and put the minimum in one token.

**P2-10. The tab marks are a second model of state.**
`App.tsx:93-120` decides Camera, Aim, Track and Record marks with its own rules (Aim is "ok" when a mount is connected, tracking and the clock matches), separate from the chips (`StatusStrip.tsx:29`), the HUD and the Ready card. This was round 3's P2 and is unchanged. Fix: one `sessionState(status)` that the marks, chips and Ready card read.

### P3

- Dead and stale: `CardId` still lists `'tools'` (`pictureCard.ts:7`); the `PictureCard` comment says a chip opens a closed card; `docs/guide/screen.md` line 39 says Stretch "is in the Tools sheet"; `CameraTab.tsx` writes the same hidden "What are you imaging?" heading twice.
- Landscape 667x375: the tab bar shows icons only; labels are present for screen readers. Reasonable, but it is the one place the labels the tests use are not visible.
- The picture is a different height on each tab (see above), by design (ADR 0022), but a tab change makes the picture jump; Focus 229 and Record and More 195 px are small.
- The Mount position widget wraps to three lines at 1280 ("15h", "48m", "00s"; `1280-tab-camera.png`).
- Copy: most is plain and says what to do. Long exceptions: the driver notes in `AimTab.tsx:~85-90` (each is one paragraph of 40 to 70 words with "not yet tried on a real mount"), the Focuser's autofocus paragraph, the Plate solve intro. Keep the honesty, cut to two sentences and put the rest behind a "More about this driver" line. No use of "beta" anywhere.
- Header buttons are icon-only at 370 px or less; the word is kept for screen readers. Fine; mention in the guide.
- Chip wording: "Hide the sun chip" (the key, `StatusStrip.tsx:~170`) reads oddly for the Moon profile.

## Quick consistency wins (no decision needed; each is small, with tests and guide strings updated)

1. Replace `window.confirm` in `FocuserPanel.tsx:127` with `.confirm`; make "Disconnect mount" ask while tracking or guiding.
2. One word for stop: "Stop" (drop "Halt"); delete the dead `extra` Stop buttons in the three cards.
3. One name each for the rail's three repeated switches and for the filter wheel and flat cover (rail label equals card title equals tab section).
4. Raise the nine controls in P2-9 to 44 px; move the minimum to one token; delete the duplicate `.hint-text` rule.
5. Strings: move the "why greyed" sentences (`Connect the mount first`, `No focuser ...`, the recording lock) into `vocab.ts`, one wording each.
6. Replace the hand-built tracking-rate buttons and the Plate solve checkbox with `Segmented` and `Switch`.
7. Fix the Set up chip over the Mount position widget (#283).
8. Name the Go to card for what it is; replace the "Open the slew pad" button and paragraph in the Aim tab with one line.
9. "Guiding calibration" and "Flats and darks" in all strings.
10. Remove the stale `'tools'` card id and the Tools sheet sentence in `docs/guide/screen.md`.

## Needs a decision

1. **Greyed or absent, once.** The principle says a device is absent when not connected; ADR 0021 says profile-driven controls are greyed with a reason. Solve is hidden by profile today: grey it, or amend ADR 0021 and AGENTS.md.
2. **Which place owns each repeated fact** (tracking, calibration, optical setup, site and clock, storage) and which copies become links.
3. **The rail's capacity** (P1-2): groups, a second row, or fewer items. Every move toward the rail depends on it.
4. **Record rows and sheets, or More disclosures,** for set-once content: one pattern.
5. **The tab-held picture-time controls**, item by item, in the order suggested in the last section of [ui-guidelines.md](ui-guidelines.md#where-the-app-does-not-follow-its-own-principle-yet): Go to and Sync (Aim), the focuser's copy (Focus), Track's buttons, and last exposure and gain.

## What was not checked

- Nothing on a real phone, in sunlight, or on the Home Screen app: simulators and desktop Chromium emulation only.
- Screen reader behaviour beyond reading the roles and labels in the code.
- Contrast and text size below 12 px (round 3 measured them; not re-measured).
- Calibration failure text and the flip, sync and solve confirmations in a running state (read from code, not rendered).
- A URL-mode detector scan (it timed out on the open WebSocket).
- Behaviour with a flat cover connected (the simulated cover did not open in this run, so the rail was seen with five of six device buttons).
