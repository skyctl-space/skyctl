# The UI revamp: decisions and the final plan, 2026-12-18

The owner's decisions on the UI review of 2026-12-18 and the build order that follows from them. The reasons and the cross-cutting rules are in [ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md); the rules a builder follows are in [ui-guidelines.md](ui-guidelines.md). This page is the record: the text of the review's and the audit's decision lists, the flip flow, the final plan and the addendum, copied from the review folder so they are in the repository. The nine mockup pages and their screenshots (about 8 MB, far over 300 KB) are not in the repository; they stay with the owner, and the UI pull requests reproduce what they show from this page and the ADR. The guide texts are in [ui-revamp-guide-drafts-2026-12-18.md](ui-revamp-guide-drafts-2026-12-18.md), to be moved into `docs/guide/` by the pull request that builds each screen.

Where a number below says "decision N" it is the number in the list it appears in. Findings (C1, R1, N2, X1 and so on) are the audit's; their text is not copied here.

## The flip flow (review, second round)


The mockup follows the decided flow; every state has a frame (phone, and desktop for the countdown, centring and needs-you; night and red).

| State | Pill | Strip | Aim tab, first line | Buttons |
| --- | --- | --- | --- | --- |
| Countdown (pill from 15 min) | Flip in 12 min | Recording | You: nothing. Starts on the clock, does not wait for the sky | Abort flip |
| Framing recorded (2 min) | Flip in 2 min | Recording | You: check the cables | Abort flip |
| Meridian: paused, turning over | Flipping | Paused · meridian flip, resumes by itself | You: nothing | Abort flip |
| Whole picture dark (cloud) | Cloud: waiting, 3 of 15 min | Paused | You: nothing. It does not search; it waits | Abort flip |
| Light but no limb | Finding the Sun | Paused | You: nothing | Abort flip |
| Centring on the recorded framing | Centring, 84 px | Paused | You: nothing. Mark and distance on the picture | Abort flip |
| Within 30 px | Flip done, 4 px off (hides after 2 min) | Recording | You: nothing. Burst 9, gap 3 min 40 s | Hide this |
| Not within 30 px | Centring: 84 px off, 48 s | 84 px off, resumes in 48 s | The ask, with the 60 s bar | Resume now, Re-centre |
| 60 s passed | Flip done: 84 px off | Recording | Resumed 84 px (left) off; loud notice in the status bar | Re-centre, Hide this |
| Needs you (cloud 15 min, search ended, not turned over, link lost) | Flip needs you: ... | Paused · the flip needs you | The notice; tracking deadline while still on the first side | I framed it, resume; Search again; Keep waiting; Abort the flip |
| Abort pressed after the turn-over | unchanged | Paused | Stop the flip? The mount stays where it is. | Leave recording paused, End recording, Go back |

Also changed: `aim.html` (the Pointing offset block lists East side, West side and the Flip jump with its age and Clear; a frame without a jump), `shell.html` (the strip's two new states, the vitals' Flip cell during a flip, the two notices), `record.html` (paused for the flip; resumed with the gap named).

Wording, for the owner to review. Pill: "Flip in 12 min", "Flipping", "Finding the Sun", "Cloud: waiting", "Centring", "Flip done", "Flip needs you: Sun not in view" (also: "Sun not found", "not turned over"). Ask: "The Sun is 84 px from its framing (left). Resume now, or Re-centre. Resuming by itself in 60 s." Needs you: "Meridian flip needs you: the Sun is not in view (cloud?). Recording paused, guiding off." and, while the mount is still on the first side, "The mount stops tracking at 11:13 if the flip is not done." Countdown card: "Aims at the recorded position plus the jump" or "No jump known yet: it aims at the recorded position and will search."

Glossary. **Flip jump**: how far the picture moves between the two sides of the mount. After a flip the mount aims at the same place in the sky, but the Sun lands somewhere else in the picture, because no telescope sits perfectly square on its mount. SkyCtl measures that distance at each flip that ends well and adds it to the next flip, so the Sun is in view at once and no search is needed. Clear it after you change how the telescope or camera is mounted. **Recorded framing**: where the Sun's centre was in the picture two minutes before the flip (it may be outside the picture). The flip brings the centre back there, turned over with the picture.

## Decisions from the review

1. DECIDED (owner, 2026-12-18): the strip is 58 px in every state; the "paused because" sentence is behind a tap; the Stop question keeps its "does not send home or power off" line.
2. DECIDED (owner, 2026-12-18): vitals are a fixed strip docked to the picture (not widgets), five cells Guide, Buffer, Drops, Free, Flip; a cell that does not apply is greyed and says why.
3. DECIDED (owner, 2026-12-18): the vitals strip is on the desktop too; the Status widget is removed.
4. DECIDED (owner, 2026-12-18): the pointing offset is an open block on Aim.
5. DECIDED (owner, 2026-12-18): the profile picker is the first row of the Camera tab's Setup group, with the Planet helper button beside it.
6. DECIDED (owner, 2026-12-18): Aggressiveness is in Guiding settings, active on every profile.
7. DECIDED (owner, 2026-12-18): while recording the Record tab leads with "This recording" and shows only what the strip does not say; the plan is below, locked.
8. DECIDED (owner, 2026-12-18): the tracking rate (Solar, Lunar, Star) is a row in the Aim tab's Setup group; the mismatch advice stays on the first screen.
9. DECIDED (owner, 2026-12-18): "Hold position" becomes "Guiding"; the pointing-offset action is "Learn now" (the chip uses the same words); "End recording" becomes "End".
10. DECIDED (owner, 2026-12-18): the status bar's idle text is the session's sentence: no countdowns, no repeat of the strip.
11. DECIDED (owner, 2026-12-18): More drops "What is set"; Auto-Lock is only in Settings > Help; no Settings or About rows.
12. DECIDED (owner, 2026-12-18): the focuser pad is on the Focus tab and the rail's Focus card keeps its pad.
13. DECIDED (owner, 2026-12-18): widgets cut from ten to four (guiding graph, histogram, focus score, mask size): Recording, Status and Still exposure removed; buffer, guiding number and meridian time fold into the vitals; RA/Dec go to Aim.
14. DECIDED (owner, 2026-12-18): the flip pill is fixed at the top of the picture (not draggable), has its own close button, hides 2 min after a finished flip; a needs-you pill stays until answered or closed. [flow PR 1: the stuck pill; redesign: the fixed place]
15. DECIDED (owner, 2026-12-18): during a flip the Aim tab shows the six steps and the "You:" line instead of its usual first screen; a tap on the pill from any other tab opens the Aim tab at the steps (no card over the picture). [redesign]
16. DECIDED (owner, 2026-12-18): Abort flip is on the flip card, one tap from the pill; the wide-screen pill also carries it. [flow PR 1]
17. DECIDED (owner, 2026-12-18): the 60 s ask is in the strip on every tab, with a visible countdown, and in full on Aim. [flow PR 1]
18. DECIDED (owner, 2026-12-18): nothing about a deadline after the turn-over (the "no deadline on this side" line is dropped); the deadline clock is on the did-not-turn-over frame only. [flow PR 2]
19. DECIDED (owner, 2026-12-18): when the mount did not turn over the buttons are "Flip again", "I flipped it, resume", "Keep waiting", "Abort the flip", and the tracking-deadline clock is on that frame only. [flow PR 2]
20. DECIDED (owner, 2026-12-18): the Abort question has the third button "Go back, keep flipping". [flow PR 2]
21. DECIDED (owner, 2026-12-18): the cloud patience (default 15 min) is a row in the Aim tab's flip settings; no search while the whole picture is dark. [flow PR 2]
22. DECIDED (owner, 2026-12-18): the flip jump shows in the Aim tab's Pointing offset block, with East side, West side and Clear; the countdown card says "Aims at the recorded position plus the jump". [flow PR 1 stores and uses it; redesign shows the block]
23. DECIDED (owner, 2026-12-18): resumed after the 60 s at the best framing: a warning in the status bar and a mark on the recording, both until dismissed; the file notes keep recorded and achieved framing. [flow PR 1]
24. DECIDED (owner, 2026-12-18): the six steps are Armed, Framing recorded, Turning over, Finding the Sun, Centring, Done. [flow PR 1]

Decided from the audit (see ui-revamp-decisions-2026-12-18.md)'s list (its own numbers, which differ from this list from 17 on), all DECIDED (owner, 2026-12-18):

- A17, A18: one ADR in PR 0 amends ADR 0029 with the guidelines' principle and move list (tabs lead with operational controls) and ADR 0032 (what the Record tab and the status bar may say during a recording).
- A20: Search the sky and Unpark stay on Aim; Cooler and Colour go in Camera's Set up group; Advanced (file format) and Stills stay Record rows; the Planet helper button stays by the profile picker; the flip panel's actions and Turn over are the flip card's buttons. Polar alignment does NOT stay on the solar and planetary Aim tab: it belongs to the deep-sky UI only, and leaves Aim in the same PR as (or after) the deep-sky polar panel is wired.
- Deep-sky features that already ship stay where they are today in the solar and planetary UI (Plate solving row, solve-based Sync, Search the sky, Star tracking rate, Rotator and Flat cover rows, Filter wheel, Cooler, Still and long exposure, temperature-matched darks). The one exception is Polar alignment (A20, PR 9b).
- A19: RA/Dec and Alt/Az are a row on Aim. A21: the Record plan is locked during a recording, with its reason. A22: the set-once group is called "Setup" everywhere; the wizard is "Setup wizard". A23: "Stop" only for the recording, "STOP" only for the mount; every other stop names its object. A24: the Next buttons are removed. A26: one server PR renames the "press Hold position" texts to Guiding, with a client shim until then. A27: the daylight theme is checked on main in the final pass, not in every PR (night and red stay per PR).
- A25: the guiding state words are Guiding, Guiding by drift, Off target, Guiding paused, Lost.
- A28: the mockups were fixed first (the after-flip Aim state, the sample data, the desktop rail's Widgets, Track before tracking starts).

## Decisions from the audit


Merged with `review.md`'s list (1 to 16 are its own, reworded only where this audit adds something; from 17 on the two lists have different numbers: review.md's 17 to 24 are the flip decisions). **B** marks a decision that blocks the start of the build; the others block only their own PR.

1. DECIDED (owner, 2026-12-18): the strip is 58 px in every state; the "paused because" sentence is behind a tap; the Stop question keeps its "does not send home or power off" line.
2. **B** DECIDED (owner, 2026-12-18): vitals are a fixed strip docked to the picture (not widgets, C4); five cells Guide, Buffer, Drops, Free, Flip; each cell greyed with its reason where it does not apply (R4).
3. DECIDED (owner, 2026-12-18): the vitals strip is on the desktop too; the Status widget is removed.
4. DECIDED (owner, 2026-12-18): the pointing offset is an open block on Aim.
5. DECIDED (owner, 2026-12-18): the profile picker is the first row of the Camera tab's Setup group, with the Planet helper button beside it.
6. DECIDED (owner, 2026-12-18): Aggressiveness is in Guiding settings, active on every profile.
7. **B** DECIDED (owner, 2026-12-18): the Record tab leads with *This recording* while recording and shows only what the strip does not say (D1); the plan is locked.
8. DECIDED (owner, 2026-12-18): the tracking rate (Solar, Lunar, Star) is a row in the Aim tab's Setup group; the mismatch advice stays on the first screen.
9. **B** DECIDED (owner, 2026-12-18): *Hold position* becomes *Guiding*; the pointing-offset action is *Learn now* (the chip uses the same words, N1); *End recording* becomes *End*.
10. DECIDED (owner, 2026-12-18): the status bar's idle text is the session's sentence: no countdowns, no repeat of the strip.
11. DECIDED (owner, 2026-12-18): More drops "What is set"; Auto-Lock is only in Settings > Help; no Settings or About rows.
12. DECIDED (owner, 2026-12-18): the focuser pad is on the Focus tab and the rail's Focus card keeps its pad.
13. DECIDED (owner, 2026-12-18): widgets cut from ten to four (guiding graph, histogram, focus score, mask size): Recording, Status and Still exposure removed; buffer, guiding number and meridian time fold into the vitals; RA/Dec go to Aim.
14. DECIDED (owner, 2026-12-18): the flip pill is fixed at the top of the picture, own close button, hides 2 min after a finished flip, a needs-you pill stays until answered or closed; it appears 15 min before, as today (C7).
15. DECIDED (owner, 2026-12-18): during a flip the Aim tab shows the six steps; a tap on the pill from another tab opens the Aim tab at the steps, no card over the picture (M4).
16. Replaced by the decided flip flow (review.md decisions 14 to 24): *Abort flip*, not *Skip this flip*.
17. **B** DECIDED (owner, 2026-12-18): an ADR in PR 0 amends 0029 and the guidelines' principle and move list: tabs lead with operational controls (R1).
18. **B** DECIDED (owner, 2026-12-18): the same ADR pass amends 0032: what the Record tab and the status bar may say during a recording (R2).
19. DECIDED (owner, 2026-12-18): RA/Dec and Alt/Az are a row on Aim; the Mount position widget goes (C6).
20. **B** DECIDED (owner, 2026-12-18): *Search the sky* and Unpark stay on Aim; Cooler and Colour go in Camera's Set up group; Advanced (file format) and Stills stay Record rows; the Planet helper button stays by the profile picker; the flip panel's actions and Turn over become the flip card's buttons. **Polar alignment does not stay on the solar and planetary Aim tab**: it belongs only to the deep-sky UI (`web/src/deepsky/panels.tsx` registers a `polar` panel that is still a placeholder; the build reuses `components/PolarAlign.tsx` there). Order: Polar align leaves the Aim tab in the same PR as, or after, the deep-sky `polar` panel is wired, so nobody is left without it (users of the Other profile have it on the Aim tab today).
21. DECIDED (owner, 2026-12-18): the plan is locked during a recording, with its reason (today's sentence stays, N8).
22. DECIDED (owner, 2026-12-18): the set-once group is called "Setup" on every tab and on More; the first-run wizard is the "Setup wizard" (N5).
23. DECIDED (owner, 2026-12-18): *Stop* only for the recording, **STOP** only for the mount; every other stop names its object (N3).
24. DECIDED (owner, 2026-12-18): the Next buttons are removed from Camera, Aim and Track (X13).
25. **B** DECIDED (owner, 2026-12-18): the guiding state words are Guiding, Guiding by drift, Off target, Guiding paused, Lost (N2).
26. DECIDED (owner, 2026-12-18): one server PR renames the "press Hold position" texts to Guiding, with a client shim until then (N2).
27. DECIDED (owner, 2026-12-18): the daylight theme is checked on main in the final pass, not in every PR; night and red stay per PR (G1).
28. DECIDED (owner, 2026-12-18): fix the mockups first. Done 2026-12-18: the after-flip Aim state (C1, C2), the sample data (C3), the desktop rail's Widgets (G4), Track before tracking starts (S1), the decided names and state words, the vitals strip.

Blocking the start: 2, 7, 9, 17, 18, 20, 25 and 28 were all decided on 2026-12-18. Nothing blocks PR 0.

## Build order: the final plan (2026-12-18)

Six pull requests instead of twelve: areas whose files do not conflict are built together. All the decisions above are taken; nothing blocks PR 0.

**The owner's rule for every PR.** It is run through `scripts/local-ci.sh` (all CI checks locally and in parallel, Colima for the browser shards) and pushed only when that is green; CI is then a confirmation, not the place to find failures. A failing browser test is reproduced and fixed locally, not by re-running CI.

**Rules that hold in every PR.** No literal text (`check-i18n.mjs`; en, es and fr together, catalogs append only). Tour anchors keep working (`tour.spec.ts`); after `tour.json` or `glossary.json` change, `node web/scripts/gen-guide-docs.mjs`. Screenshots at 320, 360, 390, 412 and 1280 in night and red; the daylight theme is checked once on main in the final pass (decision 27). The deep-sky shell is checked wherever a shared component changes (`check-deepsky-panels.mjs`). A deep-sky feature that already ships stays where it is today.

| PR | What | Files | Tests to update | Tour, glossary, guide | Depends on |
| --- | --- | --- | --- | --- | --- |
| **0 Docs** | The ADR that amends 0029 (tabs lead with operational controls; the guidelines' principle and move list) and 0032 (what the Record tab and the status bar may say during a recording); `ui-guidelines.md` (screen anatomy: vitals strip, fixed flip pill, 58 px strip, four widgets, "Setup" group, Stop/STOP rule); `AGENTS.md` (the About line: Settings > Help); the shell contract B.8 (both shells share the run sentence); the guide drafts moved to their pages as drafts; these mockups | `docs/adr/`, `docs/project/ui-guidelines.md`, `docs/project/ui-shell-contract-2026-12-14.md`, `AGENTS.md`, `docs/project/ui-review-2026-12-18/` | Docs CI only | `guide-drafts.md` is the source for the later PRs | none |
| **A Shell** | The strip at 58 px in every state (paused reason behind a tap, client keys for the reason, the Stop question's line, End); the vitals strip, fixed, on phone and desktop, greyed cells with their reason; the widget cut to four (Recording, Status, Still exposure removed; Buffer, guiding number and meridian fold into the vitals; the Mount position widget goes when PR B's Aim row exists: if A merges first it stays one PR longer); the status bar's session sentence, no countdowns; the paused tab mark | `StatusStrip.tsx` (`RecBar`, `StopAsk`), `Hud.tsx`, `LiveView.tsx`, `hudPlace.ts`, the Widgets card, `StatusBar.tsx`, `messages.ts`, `App.tsx` (`tone`, tab marks), `styles.css` (own block) | `fixed-view`, `narrow-phone`, `round3.spec.ts` (sizes, "Ready" 6 places, 460-487 the rail list and the Widgets card), `ui.spec.ts:404,455,503`, `overlay-clear.spec.ts`, `reset.ts`; saved HUD layouts: unknown ids dropped (G6); deep-sky `RunState` and `StatusBar` checked | Tour: USB speed and Where is it pointing? re-anchored (the Status and Mount position widgets go). `screen.md` (Overlays, The status bar, The Start strip), `record.md` (The recording bar) | 0 |
| **B Tabs** | Camera (readout line with fps and sensor temperature; Setup group with the profile picker first and the Planet helper beside it, Cooler, Colour). Aim (offset block open, Learn now and the chip's words, East and West rows; the Where it points row; rate into Setup with the mismatch advice on the first screen; keeps Search the sky, Sync, Unpark). Track (Guiding block first, the five state words, Aggressiveness inside Guiding settings on every profile, before-tracking screen unchanged in content). Record (This recording first, only what the strip does not say; plan locked with today's sentence; keeps Advanced and Stills). Focus (pad on the tab, the rail card keeps its pad, inline confirm for "set as 0", temperature by the position). More (rows only; no What is set, no Settings or About rows). "Setup" as the group name; Stop names its object; the Next buttons removed | `CameraTab.tsx`, `Profile.tsx`, `AimTab.tsx`, `StatusStrip.tsx` (chip text only), `TrackTab.tsx`, `Aggressiveness.tsx`, `GuideSettings.tsx`, `RecordTab.tsx`, `PowerOffControl.tsx`, `FocusTab.tsx`, `FocuserPanel.tsx`, `MoreTab.tsx`, `ReadyCard.tsx` (retired), `Hud.tsx` (state-word keys, the Mount position id), `setup.title` (Setup wizard); deep-sky `mount/index.tsx` checked (variant prop for `MountHeader`, `PointingOffset`) | `aim-tab.spec.ts`, `picture-controls.spec.ts:82-92`, `ui.spec.ts:518,541,663-674,1931,1982`, `round3.spec.ts:207,232,365-368,572-581`, `aggressiveness.spec.ts`, `guide-pause.spec.ts`, `darks-flats.spec.ts:216` (sentence kept), `cards.spec.ts`, focuser specs, `i18n-es.spec.ts:49`, `settings.spec.ts:224` | Tour: `hold` renamed, `more-ready` removed, `.profile-pick` (the row must be a `<details>` so the tour opens it), `[aria-label='Tracking target']`, `pointing`, `sky-open` kept. Glossary: `guiding`, `aggressiveness`, `pointing-offset`. Guide: `camera.md`, `profiles.md`, `aim.md` (not the flip section), `track.md`, `record.md`, `more.md`, `getting-started.md:46,52`, `settings.md:91`; `hardware-checklist.md` button names | 0; after A where both touch `Hud.tsx` and `StatusStrip.tsx` (A first, B rebases) |
| **C Meridian flip UI** | The pill fixed at the top with its own close button (hides 2 min after done; a tap opens the Aim tab at the steps); the six steps and the "You:" line on the Aim tab; Abort flip; the 60 s ask in the strip; needs-you with its four buttons and the deadline clock when the mount did not turn over; the recording mark after a resume off the framing; the flip jump in the Pointing offset block; flip settings with the cloud patience | `FlipTimeline.tsx`, `flipTimeline.ts`, `MeridianFlip.tsx`, the flip part of `AimTab.tsx`, `StatusStrip.tsx` (ask and needs-you states), `messages.ts` (`flip.*`), `api.ts` types | `flip-timeline.spec.ts` (30 uses of `flip-card` and `flip-strip`, 404, 425), `aim-tab.spec.ts:143-145`, `ui.spec.ts:437`; new specs for the ask, needs-you and Abort on the simulators | Tour: `flip` step rewritten. Glossary: `meridian-flip` (no "must be recalibrated"), `flip-rotation`, new `flip-jump`. Guide: `aim.md` "Meridian flip", `features.md`, `troubleshooting.md:72-76` | B; the flip server PR (pause and resume, recorded framing, ask, needs-you, Abort, stored jump: its routes in `api-routes.json`, `openapi.json`, `api.md`) |
| **D Server texts** | "press Hold position" becomes Guiding in the server's English and keys; then the client shim is removed | `crates/server/data/messages.en.json`, `engine/flip.rs`, `engine/cmd_mount.rs`, `eclipse_tests.rs:1259`, `web/src/i18n` `srv.*` | `cargo test --workspace`, `flip-timeline.spec.ts:404,425` | `troubleshooting.md` where it quotes the server | B (the shim exists from B on) |
| **E Deep-sky polar panel** | Wire the deep-sky `polar` panel with `components/PolarAlign.tsx`; in this same PR, or a later one and never earlier, remove Polar align from the solar and planetary Aim tab (users of the Other profile have it there today) | `web/src/deepsky/panels.tsx`, the deep-sky polar panel, `AimTab.tsx:415,426` | `check-deepsky-panels.mjs`; a spec that the panel opens in the deep-sky shell and that Aim no longer has it | `aim.md` "Polar alignment from plate solves" moves to the deep-sky guide | none (independent of A to D) |

Order: 0, then A and E side by side, then B, then C (with the flip server PR) and D. A alone fixes the owner's first complaint (the room the tab loses while recording or paused).

## Addendum 2026-12-18: features that may be deep-sky only, on the solar and planetary screens

DECIDED (owner, 2026-12-18): a deep-sky feature that already ships stays where it is today in the solar and planetary UI. Every row below STAYS WHERE IT IS; the mockups draw each in today's place. The one exception is Polar alignment (X1, decision 20): it leaves the Aim tab in PR 9b, with the deep-sky `polar` panel.

| Feature | Where the mockups or the app show it on the solar and planetary UI | Note |
| --- | --- | --- |
| Plate solving (set-up row) | `more.html`, "Set once: Optical setup, Stacking, Plate solving" | The Plate solve rail button is already hidden on the Sun profiles (ADR 0021 addendum); the More row is drawn for every profile |
| Sync from a plate solve | Aim, next to *Sync to what is in view* (N1) | Sync to the Sun or Moon in view is solar; the solve-based Sync needs stars |
| *Search the sky* (catalogue of objects) | `aim.html` row (decided to stay, decision 20) | Moon and planets are solar-system targets; the object catalogue is deep-sky material |
| Star tracking rate | Aim, Set up, Tracking rate "Solar, Lunar, Star" | Star is the planet and Other profiles' rate; no Sun user needs it |
| Rotator, flat cover | `camera.html` Set up rows "Rotator · none", "Flat cover · none" | Devices of a deep-sky train; the rotator's rail button is already absent without one (ADR 0045) |
| Filter wheel | `camera.html` Set up row | Used for planets (colour filters) and deep sky; rare on a solar setup |
| Cooler | `camera.html` Set up row (decided to stay, decision 20) | Matters for long exposures; the owner's ASI533MC has one |
| Still mode with long exposures, *Single frame* | The strip's Video / Still switch, Record row | Long exposures are deep-sky practice; the prominence pair is solar |
| Darks at a sensor temperature, the Dark link | Camera "Flats and darks" | Temperature-matched darks are a deep-sky habit; flats are solar too |
