# 0078. Tabs lead with operational controls; what the Record tab and the status bar say during a recording

- Status: Accepted (the owner's decisions of 2026-12-18; nothing of it is built yet: the pull requests A to E of the plan build it)
- Date: 2026-12-18
- Amends: [0029](0029-rail-and-floating-cards.md) (the principle: where a picture-time control lives), [0032](0032-messages-in-the-status-bar-live-state-on-the-bar.md) (what the Record tab and the status bar may say during a recording)
- Related: [0021](0021-use-profiles.md) (greyed, with its reason), [0022](0022-fixed-view-and-overlay-chips.md) (the fixed screen), [0045](0045-rotators.md) (absent, not greyed), [0056](0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) (Settings and More), [0073](0073-the-deep-sky-ui-is-designed-in-docs-before-it-is-built.md) (the deep-sky UI)
- Record: [ui-revamp-decisions-2026-12-18.md](../project/ui-revamp-decisions-2026-12-18.md) holds the owner's decision lists, the flip flow and the build order; the rules for builders are in [ui-guidelines.md](../project/ui-guidelines.md)

## Context

A review of the whole UI on 2026-12-18 (phone 390 x 844 and desktop 1280 x 800, on the simulators) measured that a tab loses its room while a recording runs or is paused, that the same fact (the guiding error, the buffer, the free space, the flip time) is shown in two or three places, that a meridian flip is spread over four, and that the picture's widgets hide what a person at the telescope needs on a phone. The owner approved a revamp. An audit of the mockups against the app found that two written rules would be reversed by it, and that an agent told to read the guidelines first would build against the mockups:

- ADR 0029 and the guidelines' principle say that controls used while looking at the picture live on the rail and open as cards, and that the tabs hold what is set once or read in passing. The revamp makes each tab lead with its operational controls.
- ADR 0032 says the Record tab is setup only and that its progress card was removed because it repeated the recording bar. The revamp brings a *This recording* block back, with only what the bar does not say.

Both are decided here, so the written rule and the screen agree before any screen changes.

## Decision

### 1. Tabs lead with operational controls (amends 0029)

A tab opens with what you do or watch during the session in that tab's step (the Aim tab: the pointing offset and where it points; the Track tab: the guiding state and Stop guiding; the Record tab, while recording: this recording), then the plan or the settings. What is set once goes in a closed row with a one-line summary, in a group called **Setup** on every tab and on More. The rail and its cards keep what is used while looking at the picture and needs room; a control is in a tab or in a card, with a readout in the other that points to it. The rail's Focus card keeps its pad, and the Focus tab has the pad as well (decided: the same component, shown in both). The first-run wizard is the **Setup wizard**.

### 2. A fixed vitals strip, and four widgets

Five cells lie along the bottom edge of the picture on every tab, on a phone and on a desktop: **Guide** (the error, averaged, in pixels), **Buffer**, **Drops**, **Free** (space on the capture drive) and **Flip** (minutes to the flip, the step while it flips). It is a strip, not a widget: it cannot be dragged or switched off by a saved layout, and it takes no height from the picture. Each cell is a 44 px button with a mark, a word and a number, so it reads in the red theme and in sunlight; a cell that is not well changes its mark (triangle, diamond), its border and its word; a tap opens the tab that fixes it (Guide: Track; Buffer, Drops, Free: Record; Flip: Aim). A cell that does not apply stays in place, greyed with its reason (Guide with no mount, Flip with no site, with an alt-az mount or with the flip off), as ADR 0021 requires.

The widgets (ten) are cut to four, each shown only with its mode: the guiding graph, the histogram, the focus score and the mask size. Recording, Status and Still exposure are removed. The buffer, the guiding number and the meridian time fold into the vitals; fps and the sensor temperature go to a readout line on the Camera tab; RA/Dec and Alt/Az become a row on the Aim tab and the Mount position widget goes with it. A saved layout that names a removed widget drops the name. The flip pill (section 6) is not a widget.

### 3. The strip under the picture is 58 px in every state (amends 0032, point 1)

The Start strip and the recording bar have one height in every state (idle, recording, Stop asked, paused by you, paused for the flip, saving), so the controls below never move. Two lines, each cut with an ellipsis and never wrapped: a bold state with the count, and one short line. The sentence that says why a recording is paused is behind a tap on the text. The Stop question keeps its line that a stop does not send the mount home or power the Pi off. The buttons of a paused recording are **Resume** and **End**.

### 4. The Record tab and the status bar during a recording (amends 0032, points 1 and 3)

0032 said "the Record tab is setup only". It now says: while a recording runs the Record tab **leads with *This recording***, and shows **only what the strip and the vitals do not say**: the drive's write speed against what the camera makes, the drops by burst, the free space and how many more bursts it holds, the file being written, and the two or three switches for what happens when the recording ends by itself (send the mount home, power off the Pi, and on a cooled camera switch the cooler off), which can still be changed. It does not repeat the bar's counts or the vitals' numbers; a fact is in one place. The plan ("Plan for the next recording") follows and is **locked, with its reason written under it** ("Locked while recording. These settings apply to the next recording."): the sentence of today stays. Advanced (the file format, never losing frames) and the Single frame rows stay Record rows.

The status bar's idle text is **the session's one sentence** (*Ready to record*, *Recording*, *Paused by you*): no countdowns, no repeat of the strip or the vitals. A warning replaces it, as one short sentence that ends with what to do, with the long form behind a tap (0032 point 3 stays). A countdown belongs to the pill and the vitals.

### 5. Names, one word for one thing

- The guiding action is **Guiding** (it was *Hold position*): **Start guiding**, **Stop guiding**. Its states are **Guiding**, **Guiding by drift** (the target is hidden, so guiding carries on from the measured drift), **Off target**, **Guiding paused** and **Lost**. The server's English that says "press Hold position" is renamed in one server pull request; the client carries a shim until then.
- The pointing-offset action is **Learn now**, and the chip on the picture uses the same words. It is not *Sync*: Sync to what is in view corrects the mount's model; Learn now changes only what SkyCtl adds to a Go to and a flip. **Forget** clears the offset for a side.
- **End** (accessible name *End recording*) finishes a paused recording. **Stop** is only the recording's; **STOP** is only the mount's; every other stop names its object (Stop guiding, Stop the flip).
- The group of set-once rows is **Setup** on every tab and on More; the first-run wizard is **Setup wizard**.
- The Next buttons on Camera, Aim and Track are removed. More drops "What is set", and has no Settings or About rows (Auto-Lock is in Settings > Help).
- The profile picker is the first row of the Camera tab's Setup group, with the Planet helper button beside it. The tracking rate (Solar, Lunar, Star) is a row in the Aim tab's Setup group, with the mismatch advice on the first screen. Aggressiveness is in Guiding settings, on every profile.

### 6. The meridian flip UI

The flow, with every state, is in the decisions record. The rules:

1. The flip **pill** is fixed at the top of the picture (a 44 px button, not draggable, not a widget). It appears 15 minutes before the flip. It has **its own close button**. It hides 2 minutes after a finished flip; a pill in the *needs you* state stays until it is answered or closed. A tap on it from any tab opens the **Aim tab at the steps**: no card over the picture.
2. The six steps are **Armed, Framing recorded, Turning over, Finding the Sun, Centring, Done**. During a flip the Aim tab shows them with a "You:" line (what the person has to do, usually *nothing*) instead of its usual first screen.
3. After a flip that ends within 30 px of the recorded framing nothing is asked; the offset and the guiding calibration for the new side are already learned. Past 30 px the strip asks, on every tab, with a **60 s countdown** (*Resume now* or *Re-centre*; it resumes by itself), and in full on the Aim tab. A recording resumed off its framing gets a warning in the status bar and a mark on the recording, both until dismissed; the file's notes keep the recorded and the achieved framing.
4. **Needs you** (cloud for the whole patience time, the search ended, the mount did not turn over, the link lost): the recording stays paused, the pill says so, and the buttons are *Search again*, *I framed it, resume*, *Keep waiting* and *Abort the flip* (when the mount did not turn over: *Flip again*, *I flipped it, resume*, *Keep waiting*, *Abort the flip*, with the clock to the mount's tracking limit on that frame only; nothing is said about a deadline after a turn-over).
5. **Abort flip** is on the flip card, one tap from the pill (and on the wide-screen pill). After the turn-over it asks *Stop the flip? The mount stays where it is.* with **Leave recording paused**, **End** and **Go back, keep flipping**.
6. The cloud patience (default 15 minutes) is a row in the Aim tab's flip settings: while the whole picture is dark the flip waits and does not search. The flip jump (how far the picture moves between the two sides) is kept and used by the next flip; it shows in the Aim tab's Pointing offset block with East side, West side, its age and **Clear**.
7. The flip panel's actions (Flip and re-centre, Record position, Restore after a manual flip) and Turn over become buttons of the flip card; **Skip this flip** is not added.
8. The strip's two states for the flip (paused for the flip, resuming in N s) keep the 58 px.

### 7. Where features go, and what stays

- **A feature that already ships stays where it is today** on the solar and planetary screens, including the deep-sky ones (Search the sky, Unpark, Sync from a plate solve, the Star tracking rate, the Plate solving row, the Rotator, Flat cover and Filter wheel rows, the Cooler, Still with long exposures, darks at a temperature). Cooler and Colour go in the Camera tab's Setup group; they are not removed.
- **Polar alignment leaves the solar and planetary Aim tab** and belongs to the deep-sky UI only (the `polar` panel of `web/src/deepsky/panels.tsx`, reusing `components/PolarAlign.tsx`). It leaves in the same pull request as, or after, that panel is wired; never before, because a user of the Other profile has it on the Aim tab today. This is the one exception to the line above.

### 8. How it is built

Six pull requests: 0 (this ADR, the guidelines, AGENTS.md and the records), A (the shell: strip, vitals, widgets, status bar), B (the tabs), C (the flip UI, with its server pull request), D (the server's texts) and E (the deep-sky polar panel). Every pull request is run through the local CI first and pushed when green. Night and red are checked at 320, 360, 390, 412 and 1280 px in each pull request; the daylight theme once, on main, in the final pass. The strings go through keys in en, es and fr, and the tour anchors keep working.

## Alternatives considered

- **Keep 0029's principle and build the revamp as an exception.** An agent reads the guidelines first and would build against the mockups, or revert them. The rule has to say what the screen does.
- **Vitals as widgets.** They can be dragged away or switched off by a saved layout, and on a phone the widgets are the first thing hidden; the fixed strip is the point.
- **Keep the Record tab setup only (0032).** It leaves the tab empty of what a person needs while recording and sends them to a widget that is off on a phone.
- **A card over the picture for the flip steps.** It hides the picture at the moment the person is watching it; the steps are on the Aim tab.
- **A *Skip this flip* button.** It leaves a mount that stops tracking at its own limit with nobody told; *Abort flip* asks what to do with the recording.

## Consequences

- Easier: one place for each fact; the strip never changes height; a flip has one flow and one set of words; the guidelines agree with the screen.
- Harder: about 25 browser-test places, five tour steps, the guide and the glossary change with the areas (the list is in the decisions record); the saved widget layouts lose ids; the server's English changes in one pull request, with a client shim in between.
- Watch: the deep-sky shell where a shared component changes (`check-deepsky-panels.mjs`); the red theme (a mark, a border and a word carry every state, never a colour); the 44 px taps on a 320 px phone.
- Not tried: nothing of this has run on a real phone, in sunlight, or on a real flip. Say so in each pull request.
