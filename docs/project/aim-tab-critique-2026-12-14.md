# Aim tab critique, 2026-12-14

Method: single-context design review (a delegated, read-only run: no detector sub-agents were started) of `web/src/components/AimTab.tsx`, `SyncPanel.tsx`, `MeridianFlip.tsx`, `GotoCard.tsx` and the rail, read against [ui-guidelines.md](ui-guidelines.md), [the critique of 2026-12-12](ui-consistency-critique-2026-12-12.md), [ADR 0021](../adr/0021-use-profiles.md), [0022](../adr/0022-fixed-view-and-overlay-chips.md), [0045](../adr/0045-rotators.md), [0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md) and [0047](../adr/0047-learn-the-mounts-pointing-offset-per-pier-side.md), and the owner's phone screenshot of 2026-12-13. The result is also seen rendered: the release server of this branch on the simulators, the Aim tab at 390 x 844, 320 x 640 and 1180 x 820, in seven states (mount connected, mount not connected, a Go to running, a pointing offset learned, parked, mount at home with no Sun found and an offset learned, Moon profile). The Go to, the offset, the parking and the missing Sun are mocked on the WebSocket (nothing moves; the numbers are invented). The `impeccable detect` scan of the three files returned no findings (it judges markup, not what goes where). Simulators and desktop Chromium emulation only; no real phone, no gloves, no sunlight.

Nothing was changed. This is for the owner to review first. Screenshots are outside the repository (`/Volumes/Extreme Pro/sunrust/.local/aimcrit-shots/`, named `<width>-<state>-top.png` and `-bottom.png`, plus `scroll-sun_white-<n>.png` and `flip-open.png`). The two wireframes of the proposals are HTML files in [aim-tab-critique-assets/](aim-tab-critique-assets/proposal-a-390.html) ([A](aim-tab-critique-assets/proposal-a-390.html), [B](aim-tab-critique-assets/proposal-b-390.html)); no image is committed.

## What the owner said, in one sentence

"After we moved the controls now it is confusing." The review agrees, and finds the cause is not one wrong button but that **the tab kept the order and the paragraphs of the time when it held the controls**, while the controls went to the rail. What is left is pointers to the rail, readouts and settings, and the first screen shows none of the things you act on.

## Measured

| Fact | 390 x 844 | 320 x 640 | 1180 x 820 |
| --- | --- | --- | --- |
| Height of the tab panel | 347 px | 204 px | 674 px |
| Height of the Aim content (connected, Sun found, offset learned, disclosures closed) | 1457 px | 1572 px | 1550 px |
| Screens of scrolling | 4.2 | 7.7 | 2.3 |
| Words in the tab, disclosures closed | 306 | | |
| Words with every disclosure open | 719 (3094 px, 9 screens at 390) | | |
| Where the tracking switch starts (from the top of the panel) | 968 px (2.8 screens down) | | |
| Where the Go to launcher starts | 220 px | | |
| Controls under 44 px | none measured | | |

At 390 x 844 the picture, the rail and the Start strip take 59 percent of the height: the panel is a 347 px window on a 1457 px page. The Home Screen app is taller than the Chromium window (no browser bar), so on the owner's phone it is a little better; the order problem stands.

## Design health score (the Aim tab only)

| # | Heuristic | Score | Key issue |
| --- | --- | --- | --- |
| 1 | Visibility of system status | 2 | Tracking is shown five times (switch, tag, hint, device card, HUD) and not on the first screen; the line "STOP cancels" names a button that is not in the tab |
| 2 | Match with the real world | 2 | "Centre" and "No Sun found" ask for what the app no longer needs on a ZWO mount; "pointing offset" has no glossary entry |
| 3 | User control and freedom | 3 | STOP is on the card; confirmations are consistent |
| 4 | Consistency and standards | 2 | Two kinds of heading (a large title, a small-caps title), two kinds of disclosure (with and without a summary), launchers that explain themselves with paragraphs, an inline text button |
| 5 | Error prevention | 3 | Greyed controls with reasons exist; the reason sits far from the control it explains |
| 6 | Recognition rather than recall | 2 | A launcher whose card is open still says "Open Go to"; the card the launcher opens holds the target list the tab does not show |
| 7 | Flexibility and efficiency | 2 | Frequent actions (tracking, Go to, frame) are not first; the rare ones (clock, flip settings) are 1.5 screens above the tracking switch |
| 8 | Aesthetic and minimalist design | 2 | 306 words and four paragraphs on screen one and two; a card with an empty third of its height |
| 9 | Error recovery | 3 | Errors are inline; a failed learn says why in words |
| 10 | Help and documentation | 3 | The tour anchors exist; the tab itself explains too much and the glossary too little |
| **Total** | | **24/40** | **Fair to Good: the pieces are right, the arrangement is the problem** |

## Findings

P0 here means: on the first screen a person cannot see what state the mount is in or what to do next. P1 is real confusion or a wrong instruction. P2 is an annoyance with a workaround. P3 is polish. The previous critique's items are referred to, not repeated (its P1-3 and its quick win 8 asked for the slew-pad paragraph to go; this critique says what to put there).

### P0

**P0-1. The first screen holds a readout and two pointers; no mount state, no action.**
Evidence: `390-f-home-nosun-offset-top.png` (and the owner's screenshot). Top to bottom: the `Offset` card (150 px: "No Sun found / Too dark? Try more exposure."), "Open the slew pad" with a three-line paragraph (107 px), "Open Go to" with its paragraph. Section list measured by position: readout 12 px, slew launcher 105, Go to launcher 220 (402 px tall with the offset block), Sync 642, Mount time 870, Meridian flip 919, **tracking 968**, Send home 1232, device card 1292.
Why it hurts: at the telescope a person needs three answers in this order: is the mount connected and tracking, where does it point, and what do I press to get the object in the picture. The tab answers none of them before the second screen; the tracking switch, the one thing that makes the Sun drift out of view when it is off, is below the two set-once sections. In the dark, with a glove, a person scrolls a 347 px window and reads paragraphs to find a switch.
Proposal: the order is **state, action, adjust, settings**. State: the mount's name, link, tracking, rate and "At home / Parked / Slewing" in one block. Action: Go to the object. Adjust: the pointing offset as one row. Settings: Sync, time and place, the flip, home. The wireframes below do this; Proposal A does it in place.

**P0-2. The tab tells you to centre, and shows a failure when you have not.**
Evidence: the `Offset` readout ("33 px off centre", "Move the image → 33 px", "Calibrate to see which button to press"), `AimTab.tsx` `Offset`; the Sync section ("Centre the object in the picture"), `SyncPanel.tsx`; "Remember where it is now" ("centred for a few seconds ... on other mounts centre the object first"). `1180-d-offset-top.png`.
Why it hurts: the owner's principle after the flip work is that **the person frames the object as they like** and, on a ZWO mount with a guiding calibration on this side, the app corrects for the distance from the centre (ADR 0047, addendum of 2026-12-13). The first thing the Aim tab shows is a pixel distance from the centre in large type with an instruction to move the image, as if framing off-centre were a fault. During a slew it says "Move the image →" while the mount is moving. "Calibrate to see which button to press" sends a person to another tab for a hint they did not ask for. This is the old Centering panel from before the pad was a card; it now contradicts the app.
Proposal, in wording: show the readout only as a neutral fact, in one line, when the Sun is found: "Sun: 33 px from the middle of the picture." (no bold, no verb, no "off"), and say nothing about moving. When it is not found and the camera is open: "No Sun in the picture yet." in the muted tone, with the reason only if the tracker gave one ("Too dark: try a longer exposure" when the picture is dark; nothing otherwise: a mount at home is not "too dark", it has not slewed yet). The card, its fixed three-row height and its empty space go. The pad-letter hint ("Press E and N") is a slew-pad matter: move it into the Slew card, which the person is looking at when they need it. See P1-3 for what Sync may honestly say.

### P1

**P1-1. The two launcher buttons and their paragraphs are the wrong pattern.**
Evidence: `pad-moved` (107 px) and `goto-launch`, `AimTab.tsx`; `390-c-goto-top.png`.
Why: a wide button whose job is to open something that is one tap away in the rail (the Slew and Go to icons are on screen, left of the picture) costs 80 px, and the paragraph that justifies it costs 90 more and is read once. Two paragraphs say the same thing twice ("The Slew icon in the rail at the left of the picture opens it on every tab"). A paragraph under every button is the pattern the guidelines already warn about ("no tab carries a paragraph of them"). The launcher also lies by omission: while the card is open the button still says "Open Go to" and does nothing visible. And the Go to launcher while a Go to runs says "STOP cancels." with no STOP in the tab (the STOP is in the card, and in the slew pad).
Proposal: **Delete the slew pad block** (it is the one the guidelines list as trivial, item 6). **Turn the Go to launcher into the action itself**: the target, its altitude and one primary button, "Go to the Sun…" (the confirmation and the progress stay in the card, where the picture can be watched, as decided). While a Go to runs, the row becomes "Going to the Sun · 12.4° left" with a STOP button of 44 px, red, in the row: the one place where a state line must carry its control. The one sentence about the rail is the tour's job (steps `goto` and the slew step) and the `?` button.

**P1-2. The pointing offset is a mount fact written as a paragraph, with a button that wraps.**
Evidence: `PointingNote`, `390-f-home-nosun-offset-top.png`: a 4-line paragraph, then "Forget it" wrapped inline beside the word "side." so the 44 px button sits on a text line (a baseline mismatch, the text above it broken into three lines and the button pushed below), then a second button "Remember where it is now" with an 85-word paragraph (`1180-d-offset-top.png`).
Why: a person who has not learned the offset sees only the "Remember" button and a long explanation; a person who has sees a sentence they must parse to find three numbers and an age. It is read in passing (a mount fact, per the guidelines), and used rarely: the app learns by itself after centring, and there is already a chip on the picture, "Frame the Sun, then tap here" (`StatusStrip.tsx`, `pointing`), which learns it with one tap. So the button in the tab is the second way to do what the chip does, with the long explanation of when it works.
Where it should live: **the Aim tab, as one row that opens its details**, under the Go to action (it concerns the next Go to), not in the Go to launcher and not in the card (the card is for the slew in progress). The row when closed: "Pointing offset: +0.48° across, −0.96° up · east side · 8 h ago", the same as today's words in a row and not a paragraph, and "not learned yet" when there is none. Opened: one sentence, "Go to and the flip add this so the object lands in the picture.", then two buttons side by side at 44 px, "Remember where it is now" and "Forget it", then the one sentence about framing ("Frame it as you like first; on a ZWO mount with a guiding calibration for this side the app corrects for the distance from the centre, on other mounts centre it first.") The "old" case reads "old: frame it again and tap Remember" in the row, with a warning tone and a mark. Add `pointing offset` to `glossary.json`.

**P1-3. Sync still says centre, and for Sync that is true today: decide which.**
Evidence: `SyncPanel.tsx`: the gate refuses when the object is further than 8 percent of the sensor's short side from the middle ("... from the middle of the sensor: centre it first"), and the confirmation says "Do it only with the Sun centred". The addendum to ADR 0047 corrects the pointing offset for an object off the axis; the Sync does not.
Why it matters: the owner's principle ("frame as you like") is true for Go to, the flip and Remember, and false for Sync. A person who has just been told that any framing works will be refused by Sync with "centre it first" and will not know why this one differs.
Proposal, two options. (a) Keep Sync strict and say why in one clause: "Sync needs the object on the middle of the picture (unlike Go to, which corrects for framing)." and move the section into the settings group where its rarity belongs. (b) Apply the same off-axis correction to Sync (the arithmetic exists for the offset) and say "frame it as you like" everywhere. (b) is the better end state and is a product and test decision, not a UI one; (a) is the wording fix that can ship now. Either way the heading should name the action ("Sync the mount to the Sun"), not the mechanism ("... to what is in view"), and the paragraph under it shrinks to one sentence.

**P1-4. The tracking switch is third from last, and the same fact is shown five times.**
Evidence: `scroll-sun_white-3.png`: "Solar tracking" switch with the hint "Simulated mount. Off: the target will drift out of view.", the rate buttons, "Tracking is off. Choosing a rate sets it for later and does not switch tracking on." (a paragraph that states what the controls already show), a tag "Stopped", and the device card's "tracking off"; the HUD "Mount stopped" and the Track tab step are the other copies (see [the earlier critique, P1-4](ui-consistency-critique-2026-12-12.md)). The Moon profile adds a `needs` block "Tracking is Solar. Switch to Lunar (Moon)?" (`390-g-moon-bottom.png`) that is the most actionable thing on the tab in that profile and is on screen three.
Proposal: tracking owns one place, the **Mount header** at the top of the tab: the name, the link, the state tags (read-only, see P2-3), the tracking switch and the rate. The two hints under it go; the profile advice goes directly under the switch it is about. The other copies read from it: the Track tab's step and the HUD link here. The Aim tab mark (a warning triangle when tracking is off) is right: the header is where that mark leads.

**P1-5. The Meridian flip disclosure is the largest thing on the tab and says nothing when closed.**
Evidence: `MeridianFlip.tsx` (106 lines): four paragraphs of 40 to 90 words, three switches whose hints run to 60 words, two sliders, three buttons; `flip-open.png` shows "Flip automatically" greyed with "Set your site first (More, Site)." and the cause repeated in the line above it. Its title row has no summary, while "Mount time and place" has one; the picture has its own flip timeline (ADR 0046's neighbour, `FlipTimeline.tsx`) that says when a flip is close.
Proposal: a one-line summary in the title ("auto off · the Sun crosses in 38 min"), the actions that matter in the moment first (Record position, Flip and re-centre, Restore after a manual flip), the automatic flip and the turning options in a second disclosure inside ("Automatic flip and turning"), and the 90-word paragraph about what the buttons do replaced by one sentence each under the button that needs it. The "Set your site first" text appears four times on the tab (Sync, clock, flip hint, flip switch): see P1-6.

**P1-6. "Set your site first" and the clock are asked about in four places; the first-session flow has no order.**
Evidence: `scroll-sun_white-2.png` and `flip-open.png`: Sync "Set your site first (More, Site).", Flip "Set your site (More, Site) to see how long ...", the flip switch hint, the Go to card's own `needs` block with the "Use my location" button, and the Mount time and place `needs` block. The Set up chip says "2 of 5" and the Aim mark is a triangle, but the tab does not say what is first.
Why: a first-time person on a cold morning meets the Aim tab in the order Camera, Focus, Aim, and the real order of this tab is: connect, give the mount the site and time, go to the Sun, frame it. The site is a once-only setting that blocks the Go to and the Sync and the flip, and four widgets ask for it separately, one of them (Go to) with a one-tap fix and the others with a pointer to another tab.
Proposal: one `needs` block, at the top of the tab, under the Mount header, shown only while there is no site: "Set your site first. Go to, Sync and the flip need it. [Use my location] [Type it in More]"; the four local messages become one line each, "Needs your site", greyed with that reason (ADR 0021 pattern), without repeating the button. The status-bar message is the other candidate (a setting the setup needs); the chip "Set up 2 of 5" already covers it, so the tab block is the fix at the point of need.

**P1-7. When the mount is not connected, the primary button is below the fold.**
Evidence: `390-b-notconnected-top.png`: title, a lead sentence, three fields (Mount, Connection, USB mount), "Find my mount", and the "Connect mount" button off the bottom of the 347 px window; the driver notes (40 to 70 words each) follow for non-ZWO drivers.
Why: this is the first thing a person does on the tab and they do it every session, with the same mount. The app already remembers the driver and the device (`useSetting('mount.driver')`, `mount.device`) and scans on load.
Proposal: when a mount was used before and its port is found, the first control is one button, "Connect ZWO AM3 (USB cable)" (the name it reported, not the driver id), and the form is behind a "Change mount" disclosure with its summary ("ZWO · USB cable"). When there is none, keep today's form and put the primary button right under the fields that decide it. The driver notes go behind "About this driver".

### P2

**P2-1. The card that opens over the picture hides the Sun it is about, and the tab still shows a stale readout.** `390-c-goto-top.png`: the Go to card covers about two thirds of the 3.5 inch picture, including the Sun, while the tab below still says "32 px off centre, Move the image →" about a Sun that is not where it will be. The card is the right place for the progress ([ADR 0046](../adr/0046-cards-float-over-the-page-with-a-left-handle.md)); in the tab, while `status.goto` runs, the readout should say "Slewing" and nothing else. On a phone the card could open at the lower half or as a bar over the picture's bottom edge: a card question, not an Aim one, left for the card review.

**P2-2. Greyed states: the reason is far from the control, and the launchers are never greyed.** Parked (`390-e-parked-top.png`): a yellow line at the top ("Parked on the mount: motion is disabled.") is right; "Open the slew pad" and "Open Go to" stay fully enabled and open cards whose controls are disabled (the rail's Slew is greyed with a dashed border). The Sync button's reason is a line under the whole block ("Set your site first (More, Site)."); the Send home reason is under the button. With the Go to as the primary action (P1-1) the parked state greys it, with the reason on the line under it, as ADR 0021 asks.

**P2-3. The state tags look like buttons.** "Stopped", "At home", "Parked" are rounded outlined pills (`MountState`) of the same shape and size as the Set up chip and the notes chip on the picture, which are tappable. They are read-only. Make them text with a `ToneIcon`, as the earlier critique asked for state lines (P2-7), or fold them into the Mount header as plain words: "At home · tracking off".

**P2-4. The mount's identity is at the bottom.** The device card ("Simulated mount, tracking off, Datasheet") at 1292 px is the mount's name and its datasheet; it is the header of the tab by nature. It repeats "tracking off". Move it to the top as the Mount header (P1-4) and drop the second state line.

**P2-5. Send home and Search home sit full width under the tracking section.** They are movements. Send home asks for a confirmation and moves the mount to its zero; its natural place is the Slew card (a pad with STOP). Search home rewrites the mount's zero and belongs in the settings group with its warning. Left in the tab they cost two 44 px rows on every visit for a thing that is done once a night. Proposal: a "Home" disclosure with the two, with the summary "Send home, Search home". The slew-card move is a separate decision.

**P2-6. Two headings, two disclosures.** "Connect the mount" is a large title (`Section title`); "Sync the mount to what is in view" is a small-caps `h3`; "Mount time and place" and "Meridian flip" are disclosures, the first with a summary that wraps to two lines at 390 px ("time matches · place not reported"). One heading style per level, and a summary of at most one line on every disclosure.

**P2-7. "Open Go to" does not know its card is open, and does not toggle.** `picture-controls.spec.ts` pins the name (`Open Go to`, 15 uses in `web/e2e`). Whatever is decided, the control that replaces it keeps its accessible name or the tests are updated in the same pull request.

### P3

- "No Sun found" on the Moon profile reads "No Moon found" through `noun()`; the reason text ("Too dark? Try more exposure.") is the same for both and wrong for a planet (a planet is small, not dark).
- "Remember where it is now" does not say what it remembers; "Remember the offset" or "Keep this framing" says it; "Forget it" says nothing: "Forget the offset".
- The tab ends with "Disconnect mount" as an underlined link at 44 px beside "Next: Track →": acceptable; a person must not hit it by mistake while tracking. The earlier critique's quick win 1 (ask first while tracking) covers it.
- `Framing a region of interest` is a disclosure that appears and disappears with the Sun's position; it is a hint ("go to Track and press Hold position"), a chip-sized message at most.
- Tab order of the tour: steps `connect`, `clock`, `goto`, `sync`, `flip` follow the current order. Any reordering updates `tour.json` and the generated walkthrough (`node web/scripts/gen-guide-docs.mjs`).

## Which place owns each repeated fact

| Fact | One owner | The others |
| --- | --- | --- |
| Mount tracking and rate | The Mount header at the top of the Aim tab | Track tab step and the HUD read it; the tab's second hint and the device card's "tracking off" go |
| Pointing offset | The Pointing offset row in the Aim tab | The chip "Frame the Sun, then tap here" stays the prompt and does the same learn; the Go to card keeps its own line only while it uses the offset |
| Site and time | One `needs` block under the Mount header while there is no site | The Sync, flip and Go to controls are greyed with one short reason; Mount time and place stays as a disclosure |
| Go to in progress | The Go to card (distance, STOP) | The tab shows "Going to ... 12.4° left" and a STOP, nothing else |
| Where the Sun is in the picture | The picture (outline, rings, chips) | The tab's one-line readout, neutral |
| Home and park | The Home disclosure | The parked warning stays at the top, as today |

## Proposal A: minimal changes in place

Keeps every anchor of the tour (`connect`, `clock`, `goto`, `sync`, `flip`) and the Go to card as it is. Changes, in one pull request each if the owner wants to stop after any:

1. Delete the "Open the slew pad" block and its paragraph (P1-1).
2. Replace the `Offset` card with a one-line neutral readout; delete the "Move the image" and "Press E and N" lines or move them to the Slew card (P0-2).
3. The Go to launcher: one primary button "Go to the Sun…" with the target in a select beside it or above it, no paragraph; while a Go to runs, one row with the distance and a STOP (P1-1).
4. The pointing offset becomes a one-row disclosure under it, with the two buttons side by side (P1-2).
5. Move the tracking switch, the rate and the state words into a block at the top, with the profile advice under the switch (P1-4, P2-3, P2-4).
6. Sync into a disclosure with a summary, the wording of P1-3 (a), the heading naming the action.
7. The flip title gets its summary; a second disclosure holds the automatic flip and turning (P1-5).
8. One site `needs` block (P1-6); one remembered-mount button when disconnected (P1-7).

Wireframe at 390 px, mount at home, no Sun yet (the first screen is the 347 px above the dashed line):

```
+------------------------------------+
| ZWO AM3 · USB       [Stopped][Home]|   state, one line
| Tracking                       Off |   the switch, 44 px
| [ Solar ][ Lunar ][ Star ]         |
|------------------------------------|  347 px: the window ends here
| GO TO                              |
| [ Sun · 38° up            v ]      |
| [      Go to the Sun...       ]    |   primary, opens the card
| Sun: not found in the picture yet. |
| Pointing offset                  > |
|   +0.48° across, -0.96° up · east  |
|   · 8 h ago                        |
| Sync the mount                   > |
| Mount time and place      matches >|
| Meridian flip   auto off · 38 min >|
| Home                             > |
| Disconnect mount     [Next: Track] |
+------------------------------------+
```

The offset row opened, and the running state:

```
 Pointing offset                    v
 Go to and the flip add this so the
 object lands in the picture.
 [Remember where it is now][Forget it]
 Frame the Sun as you like first. On a
 ZWO mount with a guiding calibration
 for this side any framing works; on
 other mounts centre it first.

 Going to the Sun · 12.4° left [STOP]
 Sun: 33 px from the middle.
```

The HTML version is [proposal-a-390.html](aim-tab-critique-assets/proposal-a-390.html). Cost: the tests that name "Open the slew pad", "Open Go to", "Remember where it is now" and "Forget it" (`picture-controls.spec.ts`, `ui.spec.ts`, `round2.spec.ts`, `round3.spec.ts`), the Aim page of `docs/guide/`, the glossary entry, the tour order, and the generated walkthrough. The Go to card keeps its own target list unless step 3 puts the select in the tab; if it does, the card keeps the select only for the rail's opening.

## Proposal B: restructure

One Mount header, one Go to and frame area, the offset as a row, and everything set once or rare under one disclosure. It moves the target select out of the card into the tab (the card opens when you tap Go to, with the confirmation and then the progress), and puts Sync, time and place, home, the datasheet and Disconnect under "Mount settings".

```
+------------------------------------+
| ZWO AM3 · USB       [At home]  (o) |   header card: name, state, settings
| Tracking      [Off]       [Lunar v]|   the switch and the rate
| +--------------------------------+ |
| | Tracking is Solar, the profile | |   the profile's advice, here
| | is Moon. [Switch to Lunar]     | |
| +--------------------------------+ |
|------------------------------------|  347 px
| GO TO AND FRAME                    |
| [ Moon · 52° up  v ]  [ Go to... ] |
| Frame it with the slew pad.  [Slew]|   one pointer, a real control
| Pointing offset +0.48°, -0.96°   > |
| Meridian flip   auto off · 38 min >|
| Mount settings                   > |
|   time and place, sync, home,      |
|   datasheet, disconnect            |
|                  [Next: Track ->]  |
+------------------------------------+
```

Not connected: one button, the rest behind a disclosure:

```
 Connect the mount
 [ Connect ZWO AM3 (USB cable) ]
 Change mount                     >
   driver, cable or Bluetooth, find my mount
```

The HTML version is [proposal-b-390.html](aim-tab-critique-assets/proposal-b-390.html). Cost: larger. The Go to card's contract changes (the select is in the tab), the tour's order and anchors change (`clock`, `sync` move inside a disclosure that the tour must open), the guide's Aim page is rewritten, and the Sync and home buttons change place, which every spec that finds them by tab must follow. It also ends the Aim tab's "settings" feel: everything the person touches in a session is in the first 347 px.

## Recommendation

**Proposal A, with the Mount header of B (step 5) as its first step.** It fixes the owner's complaint at the first screen (P0-1, P0-2, P1-1, P1-2, P1-4) without moving the Go to card's contract, keeps the tour anchors and most test names (the buttons it removes are three), and each step can be stopped after. Proposal B is the right end state for the Mount settings disclosure and the one-button connect (P1-7, which A already takes), but it asks the owner to decide at once where the target select lives, which the Go to card review (P2-1) should settle first. Do B's disclosure for "Mount settings" only after a real phone has judged A.

## Decisions for the owner

1. Delete the slew pad block outright, or keep a one-line pointer? (Recommended: delete.)
2. Sync: keep "centre" with its reason (P1-3 a) now, or extend the off-axis correction to Sync (b)?
3. Where does Remember where it is now live: only in the opened offset row (the chip stays the prompt), or also in the Slew card?
4. Is the Mount header (name, state, tracking, rate) the owner of tracking for the whole app, so the Track step and the HUD read it?
5. One remembered mount, one-tap Connect, the form behind "Change mount"?
6. Should Send home move to the Slew card, as a movement?

## What was not checked

- A real phone, the Home Screen app, gloves, daylight, a real ZWO mount: the numbers are the simulator's, the Go to and the offset are mocked, so the Go to card's real timings and the learned values were not seen.
- The two proposals are wireframes in HTML at 390 px, not built; their heights are estimates from the measured section heights (about 90 px for a row, 44 px for a button).
- The Planets profile and the landscape phone were not rendered.
- 320 px: the findings hold (7.7 screens); the wireframes were drawn for 390 px only.
