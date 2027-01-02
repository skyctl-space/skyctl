# Issue review, 2026-12-31: a proposal for the owner

All 67 open issues of `skyctl-space/skyctl` on 2026-12-31 (main at `20769c2b`, 1.0.0-beta7). Nothing on GitHub has been changed: this page is a proposal. Each claim of "done" was checked against the merged pull request or the code on main; where it could not be checked it says **unclear**.

> **The owner's principle:** "Things like different angles on each side of the mount are things that sound like hardware inconveniences that our software should find a way to deal with, but not necessarily track the problem; we should track the solution."

So an issue that only records a quirk of a device is turned into, or folded into, an issue that says what the software will do about it. Hardware-verification issues stay (they are checks on real devices); each says whether it is still needed. Milestone 1.0 issues are gates and are not moved; where one looks off it is flagged.

Actions: **keep**, **reword** (new title and body given), **merge into #N**, **split**, **close**, **decide** (needs the owner's decision). Within each group the decisions come first.

## Decisions and what was done (2026-12-31)

The owner went through this proposal the same day. Applied on GitHub on 2026-12-31, each change with one comment giving its reason:

- **Reworded as solutions** (the original text kept under "Original report"): #1245, #551, #382, #1275, #627, #680, #613, #656, #366, #528. Also reworded after the decisions below: #540, #1276, #1277, #771, #549. #129's title only.
- **Merged** (closed into the survivor, details carried over): #1244 into #1245, #539 into #1276, #1220 into #540, #156 into #106, #647 into #646.
- **Split:** #601 into #1333 (spiral search by hand) and #1334 (guide-camera offset per optical setup), closed; #1300's item 6 into #1335 and the rest of item 10 into #1336. #1300 stays open for the cooler question.
- **Closed:** #368 and #513 as done; the epics #486 and #335; #662 and #671 as won't do. #1246 is closed by the docs pull request that corrects the Sun checklist.
- **Not closed:** #480. On main the fleet's page polls each box and backs off exponentially up to 60 s after failures (`web/src/fleet/store.ts`), but the backoff steps the issue names (1, 2, 5, 15, 30, 60 s), the *Stop retrying* control and the keep-trying switch are not there, so it stays open.

The owner's answers:

1. **The flip search (#1244, #1245):** merge into #1245, reworded. The search expects a Dec jump of up to about 2 degrees and centres quickly once it sees the Sun; the measured 0.6 to 2.1 degrees are the rationale.
2. **AM3 guiding:** merge #539 into #1276 and #1220 into #540. Real-length pulses over USB only; 0.4 s capped pulses over Bluetooth.
3. **#1246:** keep the model's corrections during a dark spell; the Sun checklist is corrected (and its line about the session log after a restart: the code keeps a log that was on, `engine/after_restart.rs`).
4. **#1277:** both. Learn the offset by itself, and keep the prompt until it is answered.
5. **#771:** option B, keep everything across a restart: the anchor, binning and region, Still mode, the session log (already kept), and "power off when done".
6. **#486 and #335:** close both.
7. **#549:** refusals depend on the state only (ADR 0021); fix the code to match.
8. **#662, #671, #678:** close #662 (the ADR 0052 addendum is marked not accepted) and #671 as won't do; #678 stays open and blocked until the speed field's format is documented.
9. **#129:** reword the title as the check that remains; it stays a 1.0 gate with its labels.

Not in this review: the two open pull requests (#1260 Wi-Fi rfkill, #1261 Alejandro's Claude connector) and the issues of the Imager, Nightbase and SkyCtl OS repositories.

---

## 1. Flip and mount

**#662 Motion-intent record: what a restart does to a bounded move (ADR 0052 addendum)**
- What it is: after a crash during a Go to or a flip, should the next start watch the move and stop it at its expected end plus 30 s? The ADR 0052 addendum (#672) is still *Proposed*.
- **Decide:** accept the addendum (watch, then stop a bounded move of ours after a restart, with a window) or reject it (report only, as today, which keeps ADR 0030's "never interfere" whole).

**#678 Sky-Watcher: a settable top speed for Go to (safety), as the pad already has**
- What it is: a safety cap on Go to speed. It shipped in 0.29.0 and ran a mount away; the hot fix #775 sends speed field 0 again, and the setting is greyed. It is blocked until the format of the `:Xn04` speed field is confirmed. The contributor's measurements are on the issue: about 4.3 degrees of coast after a Stop at full speed, about 0.3 degrees at 500x.
- **Decide:** keep it blocked until a documented source confirms the field, then cap it at 500x or below; or close it as won't do and say so to the contributor.

**#1244 Flip: the AM3's jump between sides varies 0.6 to 2.1 degrees in Dec (daily set-up); the search should expect that spread**
- What it is: a hardware fact (the mount is set up again each morning) plus the owner's decision of 2026-12-27: keep the averaged jump as the aim, and size the search to the spread.
- **Merge into #1245.** #1245 survives. Carry over the four-flip table, the owner's comment of 2026-12-27 and the three ideas (aim from a recent far-side offset; order the looks Dec first; size the search from the spread). Drop the `hardware-verification` label: the next real flip is the check.

**#1245 Flip search: 12 more looks (2.4 min) from the first sighting of the Sun to centring it** (survivor)
- What it is: the flip search, which is in the code (`crates/server/src/flipsearch.rs`), walks a round pattern. After a partial sighting it adds four looks (`refine`) and reorders the rest (`reorder_toward`), and on 2026-12-27 it still took 12 more looks.
- **Reword as a solution:**
  - Title: *Flip search: shape the search from the jumps seen, and go straight to the Sun once part of it is seen.*
  - Body: Order and size the looks from the spread of the learned jumps (Dec spread about 1.5 degrees on the AM3 so far: Dec first, out to the spread). Once a look sees part of the disc or a limb, step toward it from the brightness or the limb instead of finishing the pattern. Add each look's position and what it saw to the flip's record in the session log. Goal: under one minute from the first sighting to centred.

**#156 Verify Sync on the real HAE69C: :CM# after a Go to and a hand-centred object**
- What it is: the HAE69C Sync check. One Sync after a Go to passed on 2026-12-23. Still open: a Sync on a hand-centred object, the refusals, and a later Go to that lands closer.
- **Merge into #106.** Both are HAE69C checks for the same night. Carry over the three remaining steps.

**#106 HAE69C: verify the meridian flip, park and pier side on the real mount** (survivor)
- What it is: real-mount checks. Still needed: the flip with the mount's own meridian treatment, park, pier side, the pad directions against the sky, plus #156's remaining steps.
- **Keep.** Still needed, and not a gate (owner, 2026-12-12).

**#649 Hardware checklist: the mount stop, pad lease and sync read-back (ten steps)**
- What it is: ten real-mount steps from the mount seam review. Steps 1 and 3 were partly done on 2026-12-23; steps 2 and 4 to 10 have no evidence.
- **Keep.** Still needed. The STOP during a fast Go to on the HAE69C (step 1) is the one that matters most.

**#367 Sky-Watcher: the checks still open (guide pulses, Sync, Go to the Moon, a loaded mount, the classic board)**
- What it is: contributor checks. Some are now done:
  - Sync works (2026-12-14).
  - The 800x cause is explained: the board runs to its own fast rate above about 700x on RA and 600x on Dec (2026-12-27).
  - The Home block is fixed (#1238).
- **Keep, and update the body** to the checks left: guide pulses (needs a guide camera night), a Go to the Moon, a loaded mount, a classic board. Still needed.

**#368 Keep the tracking rate across a restart for the mounts that cannot read it (Sky-Watcher, OnStep)** (`wanted-for-1.0`)
- What it is: the two parts are both done.
  - Part 1, the app's own record for Sky-Watcher: #387, then #626; confirmed on a real Wave on 2026-12-14.
  - Part 2, OnStep reads its rate from the `:GU#` flags: #1228. A user confirmed the flags on a real SAL-33, and it shipped in 1.0.0-beta1.
- **Close: done by #387, #626 and #1228.** Flag: this removes one item from the wanted-for-1.0 list. That is not a gate move.

**#551 A refused MountSlew blocks MountSync for an hour; MountSync refusals depend on the hour; CaptureFlatDarks is never refused by state**
- What it is: three refusal-matrix findings. Item 1 is fixed on main: in `engine/cmd_mount.rs` the pad window now opens only once the press is accepted.
- **Reword as a solution:**
  - Title: *A Sync refused after the mount tracked across the meridian says so before the user tries; the refusal tables say the flat-darks precondition comes first.*
  - Body: Items 2 and 3 of the original. Show the "tracked across the meridian since the Go to" reason in the status, so the refusal is never a surprise, and record in the refusal tables that `CaptureFlatDarks` checks for a flat first.

**#646 Mount: name the remaining 'is the mount moving' expressions and test the motion facts** (survivor)
- What it is: test and naming debt from the 2026-12-16 mount review.
- **Keep.** Carry #647 into it.

**#647 Tests that would pass if the mount code were wrong: eight mutations CI would not catch**
- What it is: the same review, the same files and the same kind of work as #646.
- **Merge into #646.** Carry over the eight mutations as a checklist under a heading "Mutations to prove caught".

**#711 Mount limits: an editor in More > Optical setups**
- What it is: the UI for the per-setup forbidden positions (ADR 0051). It is not built.
- **Keep.**

## 2. Guiding

**#540 Guiding: the capped-pulse guider cannot keep up with drift or walk back a large offset** (survivor)
- What it is: the large-offset case is solved for flips (#1020). On 2026-12-29 over USB the routine guider held, at a median of 18 px. Most of 12-27's growth looks like the stuck Bluetooth pulses. The 0.4 s cap still bites about half the time.
- **Decide:** with the AM3 on USB (no stuck pulses in 4.1 h), should the routine guider use longer, real-length pulses (the #1220 work) in the band between the dead band and the fast threshold, or is the guider good enough as it is? If yes:
  - Title: *Guider: walk a mid-size error back within a minute: longer pulses where the link is reliable, a cap that grows with the error.*
  - Body: #1220's setting, measured on a real session, and the closed-loop tests already named in #540.

**#1220 Guider: real-length ZWO guide pulses behind a setting (PR 22c)**
- What it is: a means to solve #540. It needs a measured session.
- **Merge into #540** (as part of the decision above). Carry over the links to the closed #663 and #664.

**#671 PR 22 follow-up: GuideUnit::on_input returns a GuideOutput**
- What it is: a refactor that may move event order in the guiding goldens. The plan rates it high risk and asks the owner whether it is wanted before stage 2.
- **Decide:** wanted (a guider that runs without an engine, and a second guider) or close as won't do for 1.x.

**#539 ZWO AM3: a guide pulse can keep moving the mount for about 13 s after the stop series**
- What it is: a hardware quirk.
  - The software answer (confirm each pulse end and resend the stops) is built and verified on a real AM3: stuck moves end within 2.3 s, against 13 s before.
  - The 2026-12-29 USB session showed 0 stuck pulses in about 1000, against 3 to 6 % over Bluetooth.
  - What is left is a recommendation, and that is #1276.
- **Merge into #1276.** #1276 survives. Carry over the per-day table (Bluetooth against USB) and two open questions as "keep watching": what `ended_by: null` means, and whether a rare USB stuck pulse exists below about 0.7 per hour. The hardware check is done; the remaining question is answered by watching more USB hours.

**#1276 Recommend USB for the ZWO AM3 when guiding (docs and a hint in the app)** (survivor)
- What it is: the solution the owner already decided (2026-12-29). It is not built: no key for such a hint exists in `en.json`.
- **Keep.** This is the model of the principle: the quirk (#539) becomes this solution.

**#541 Guiding: show the steady Dec drift and advise on polar alignment**
- What it is: a readout plus one line of advice. The deep-sky Guiding Assistant already measures Dec drift (`deepsky.ga.dec_drift`); the solar Guiding card does not show it.
- **Keep.** It is a solution issue already. It is not one solution with #1246 (see there). Note in the body that the Guiding Assistant's drift measure can be reused.

**#773 Planet guiding: its own aggressiveness range and dead band; Saturn's error grew to 55-80 px** (`wanted-for-1.0`)
- What it is: a solution issue. Not done: `skyctl_tracking::aggressiveness` has only the `Standard` and `Moon` baselines. It also carries #774's notes.
- **Keep.**

**#129 Guiding on the Moon: a bad calibration (axes 128 degrees apart) was accepted; anchor tracker itself is steady** (milestone 1.0, gate)
- What it is: the 1.0 gate, a clean Moon session. Its title describes a fault that is fixed: the calibration guard refuses axes outside 65 to 115 degrees.
- **Keep (a gate, not moved).** Flag: the title no longer says what the gate is. Suggested title only: *Moon session: calibrate on the anchor and guide cleanly for a few minutes (1.0 gate).*

**#382 Verify the flat darks flow and the guide option to pause corrections while recording**
- What it is: the flat-darks half is verified on hardware (owner, 2026-12-29). The guide option was never tried.
- **Reword:**
  - Title: *Verify on a real session: "Pause corrections while recording" sends no pulse during a burst.*
  - Body: The remaining half. Turn it on, record a burst with guiding on, and check that no pulse carries `capturing` and that the counters agree. Still needed.

## 3. Tracking

**#1246 Dead reckoning sends guide pulses while the picture is dark; the Sun checklist says none should go out** (label `decision`)
- What it is: the behaviour against the checklist's wording. On 2026-12-29 the pulses from the model kept the Sun in the frame through a 19-minute cloud. It is not one solution with #541: both read the learned drift, but #541 is a readout and this is a rule.
- **Decide:**
  - (a) keep the corrections from the model and fix the line in `docs/project/session-sun.md` (recommended by the evidence), or
  - (b) send nothing while dark.
- Then close.

**#1277 The Centre-the-Sun prompt is easy to miss: no pointing offset was learned all day**
- What it is: the daily set-up makes the first Go to miss by about half a degree, and the prompt to learn the offset was not tapped.
- **Decide:**
  - (A) learn the offset by itself from the first steady tracking after a Go to on the Sun, through the model, never from one measurement (the principle: the software deals with the daily set-up); or
  - (B) a prompt that stays until answered; or
  - (C) both.
- Proposed title under (A): *Learn the pointing offset by itself after the first steady tracking of the day.*

**#771 A restart forgets the tracker anchor, binning/ROI, Still mode, session log and power-off armed**
- What it is: the session log is now kept (`docs/guide/updating.md`). Still forgotten: the anchor, binning and region, Still mode, power-off armed. Its note "engine frozen" is out of date: the move window closed on 2026-12-16.
- **Decide** which of the four to keep across a restart. Suggested: binning and region, and Still mode, yes; the anchor through the resume window; power-off armed stays forgotten.
- Side finding: `docs/project/session-sun.md` line 28 still says the session log "switches off at every restart", which contradicts `updating.md`.

**#1275 Refocus: don't sweep under cloud; the score rises in the dark** (`hardware-verification`)
- What it is: refocus already waits before it starts while tracking is lost (`refocus_held`, #1248). The gap is cloud arriving during the sweep, and a score that rises in the dark.
- **Reword as a solution:**
  - Title: *Refocus: abandon a sweep when the light changes, and judge the score only at the baseline's level.*
  - Body: Abort a running sweep (back to the old position, retry later) when tracking is lost or the frame level leaves a band around the baseline's. Normalise or gate the score on the level. Keep the label: it needs a cloudy day.

## 4. Moon and planets

**#772 Moon outline on a partial Moon lies about 4 arcmin outside the real limb** (`wanted-for-1.0`, `hardware-verification`)
- What it is: the outline is drawn from the optics radius at the modelled position. Whether it is fixed is **unclear**: #745 holds the fitted radius to the optics, and the limb detector drops an unmeasured outline after 10 s, but no merged PR names #772.
- **Keep.** On the pair with #627: not merged, because the fix here is small and wanted for 1.0 (draw the measured limb, or label the outline "expected"). #627 is the larger, phase-aware solution and must not be pulled into a wanted-for-1.0 item.

**#627 Planet tracker centres the lit part of a crescent, not the disc (Venus, Mercury, thin Moon)**
- What it is: the tracker centres the blob's centroid. Its centre is off by 0.42 to 0.65 of the radius on a crescent.
- **Reword as a solution:**
  - Title: *Phase-aware disc: centre and outline a crescent from the ephemeris phase (Venus, Mercury, the Moon).*
  - Body: Use the known phase and bright-limb angle to place the full disc's centre for the tracker and the outline. This also gives #772's outline a true position on a crescent Moon. Test on synthetic crescents.

**#680 Planetary capture: recommended settings, then an optional seeing step**
- What it is: the first version is merged (#785, the planet helper card). The seeing step is left.
- **Reword:**
  - Title: *Planet helper: an optional seeing step (the longest exposure that loses no detail).*
  - Body: Compare the sharpness at a few exposures of equal brightness, with the sky's noise floor subtracted and sigma 3 (the contributor's lesson and script on the issue), and keep the longest exposure that loses nothing.

**#623 Sync to a named lunar feature (a crater) when the limb is not in view**
- What it is: a follow-up of #218. Not started.
- **Keep** (low priority).

**#601 Finding a target at a long focal length: a spiral search, and plate solving through the guide scope with a measured offset**
- What it is: two features in one issue. The contributor showed both work by script: the spiral found Saturn in 9 s, and a 31.5 arcmin guide offset put Jupiter in the field first time.
- **Split into two issues:**
  1. *Find a target by hand at a long focal length: a spiral search around the current position, a short full-resolution frame at each spot, stop on the first blob (also defocused).*
  2. *Store the offset between a guide camera and the main camera per optical setup, so a guide-scope solve places the target in the main camera.*
- Close #601 with links to both.

## 5. Deep sky

**#486 Epic: Deep sky (phase 5)**
- What it is: an epic from 2026-12-14. The work is tracked on the board and in `plan-1.0.md`.
- **Decide** (with #335): keep epics open, or close them and let the board and the plan be the record.

**#1139 Deep sky release 1: the first plan run on real hardware** (`hardware-verification`)
- **Keep.** Still needed: no plan run on a real sky yet.

**#225 Verify plate solving on a real star field** (`hardware-verification`)
- **Keep.** Still needed (it is #1139's first item). Never solved on a real sky.

**#560 The plate-solve index plan skips series 4204 between its smaller and wider bands**
- What it is: still a bug on main. In `solverdata.rs` `plan()`, a band is wanted only when `lo <= field`, and the wide bands only from 4205, so 4204 (8 to 11 arcmin) is never taken for a field of about 7 arcmin.
- **Keep.**

**#613 Plate solve: a misleading failure message after a good Sync, tracking off after reconnect, and a dense cluster field that did not solve**
- What it is: items 1 and 2 are built (#625). Item 3 is left.
- **Reword:**
  - Title: *Star detection: solve a dense cluster field (compare `starfind` with the alternatives).*
  - Body: Item 3. Count the stars found, the centroid error and the time on a Pi 5, on the contributor's frame if he shares it and on the M42 frames of #249.

**#656 Sky security: medium and low findings (checklist)**
- What it is: a checklist with nothing ticked, although some items look done:
  - F5: #1221.
  - F11: #828.
  - F12: test `a_goto_name_is_cleaned_and_capped`, #1221.
  - F19: test `the_debug_snapshot_holds_no_list_or_object`.
  - F20 in part: `no_export_format_contains_the_site`.
  - F22 in part: five `.damaged-*` files at most.
- **Reword:** tick the items done, after a check of each against its fix (F13, F15 and F18 are **unclear**). Keep the issue for what is left.

**#480 The web client moves to per-box connections**
- What it is: the fleet work built a client with one `BoxClient` per box (#1126, #1128, #1152, behind `SKYCTL_FLEET`).
- **Close: probably done by #1128 and #1126.** Check first that the capped reconnect backoff and *Stop retrying* the issue names exist. If they do not, reword the issue to only that.

**#478 Support bundle refactor: six pull requests**
- What it is: D-1 (#493) and D-2 (#589) are merged. D-3 to D-5 (the routes, the page with the issue link and the mail draft, the journal ring) are not found: **unclear**. Windows has its own zip (#1179).
- **Keep, and update the body** with what is done.

## 6. Camera and cooler

**#1300 QHY miniCam8M in 1.0.0-beta5: bench test, no sky**
- What it is: a user's bench report.
  - Fixed in beta7: items 1, 2, 4, 5, 7, 8 and 9, plus parts of 10 (#1303, #1305, #1307 to #1311).
  - Item 3 (warm-up) is built: #1312, #1313, #1318.
  - Left: item 6 (first-frame timeout after a QHY reopen; no cause found); the rest of item 10 (a line when darks and flats are applied to the live view; a hint to take flat-darks; a hint when a new camera is filed under the active setup; docs for a mono QHY's PNG); the open question to the reporter about the cooler after the camera is closed.
- **Split:**
  1. *QHY: the first stream after a reopen times out ("timeout waiting for frame").*
  2. *Calibration hints: say when a master is applied to the live view, suggest flat-darks, and say when a new camera is filed under the active setup.*
- Keep #1300 open only until the reporter answers the cooler question, then close it with links.

**#1204 ZWO EAF not listed on Linux: its HID interface is left with no driver**
- What it is: a user's report. The suspected cause is another program's INDI service (a guess from reading its files, not proven). #1208 now says when the interface is unreachable.
- **Keep.** Waiting for the reporter's test with the other service stopped.

**#227 ASI533MC Pro: the frame rate stays about 12.6 fps at every binning** (`wanted-for-1.0`)
- What it is: an open question about a device: preview cap, sensor or driver. Under the principle, the solution is that "the binning hint says the truth for this camera".
- **Keep.** Flag: no new measurement since 2026-12-17.

**#90 Stacker is about a third slower while the camera streams: find out why** (`wanted-for-1.0`)
- **Keep.** Flag: the controlled idle-against-streaming test has still not been run (plan, 2026-12-27).

**#366 Verify the ToupTek camera and EFW** (`hardware-verification`)
- What it is: the camera side is verified with the bundled SDK (2026-12-15). The owner kept it open for the EFW only (2026-12-15). A ToupTek cooler was added on 2026-12-30 and has never run on a real camera.
- **Reword:**
  - Title: *Verify the ToupTek EFW (restart during a turn, slot names after a restart, 7 and 8 slots) and a cooled ToupTek camera.*
  - Body: The EFW items left, plus the cooler row of the hardware checklist (switch, target, power, what it does after `Toupcam_Close`). Still needed.

**#365 Verify the Gemini flip-flat** (`hardware-verification`)
- What it is: unplugging, refusals and flats are verified. Left: the brightness slider through a camera frame, pulling the 12 V supply, unplugging during a move, a revision 2 unit.
- **Keep.** Still needed (partly). The #1300 reporter also has one.

**#379 Verify the dark and flat survive a camera reopen with the drive unmounted** (`hardware-verification`)
- **Keep.** Still needed, no evidence yet.

**#381 Verify the Files download of 300 or more selected items saves a real tar** (`hardware-verification`)
- **Keep.** Still needed: only 72 items were tried.

**#528 Storage figure, SD-card banner and a region that was not applied**
- What it is: items 1 to 3 are done by #532 (which carried the closed #519 and #520). The status now measures over 5 s, `devices.rs` knows an SD card, and the key `regionpanel.not_applied_yet` exists. A contributor added a fourth item: the buffer card read 0 while frames were held, and its capacity disagreed with the burst notice.
- **Reword:**
  - Title: *Buffer: show the frames held in memory during a recording and while stacking from memory, with the same capacity as the burst notice.*
  - Body: The contributor's comment of 2026-12-16. Whether the Buffer cell of the vitals strip (ADR 0078) already fixes it is **unclear**: check first.

**#513 Files: delete a whole day folder, and stop listing empty ones**
- What it is: built by #781. Its exFAT check is a row of the hardware checklist ("Delete a day folder (issue #513)").
- **Close: done by #781.** The hardware check lives in `docs/project/hardware-checklist.md`.

**#543 Drive trouble: the exFAT check names fsck.vfat, and a UAS write-abort storm is not recognised**
- What it is: still true on main. `storage.rs` names `fsck.vfat` for every file system, and the UAS aborts are not matched.
- **Keep.**

**#544 A lane without a gain leaves the camera as it is: say so in the guide and on the Record tab**
- What it is: the decision is made; no hint is found in `en.json` or `docs/guide/record.md`.
- **Keep.**

## 7. Box, OS and Nightbase (all milestone 1.0 gates)

- **#1287 SkyCtl OS on the CM4: Wi-Fi end to end:** **keep** (gate). Still needed. Flag: it names "#1260 (open)", which is a pull request, not an issue.
- **#1288 Power and Computer on the CM4:** **keep** (gate). Still needed.
- **#1289 SkyCtl OS: eject and record to the SD card and USB drives that Nightbase mounts:** **keep** (gate). Still needed.
- **#1290 SkyCtl OS on the CM4: install an update, go back, pin, the automatic way back:** **keep** (gate). Still needed. Flag: it waits for "the remaining slices of ADR 0098", while beta6's notes say install, go back and pin are in. Whether every slice is merged is **unclear**; if they are, the issue can say "ready to run".

## 8. UI

**#477 Spanglish part 2: the remaining English literals in the interface**
- What it is: 143 literals at the last count (2026-12-14). Today's count is **unclear**.
- **Keep.**

(#711, #541, #544 and #1277 are UI work listed under their areas.)

## 9. Docs, tests and CI

**#549 The API answers differently under some profiles (StartFlip, MountSync, CaptureProminence): decide and record it** (label `decision`)
- **Decide:** for each command, either the refusal is about the state and the profile only changes the reason text (ADR 0021 as written), or the profile rule stays and ADR 0021 gets an addendum. Then edit `PROFILE_DEPENDENT_TODAY` and close.

**#335 Translate the app into French and Spanish (epic)**
- What it is: stages 1 to 3 are done. #339, #452, #453 and #477 carry the rest.
- **Decide** with #486 (keep epics or close them).

**#599 Engine scenario goldens lose events under load**
- What it is: #618 fixed the waits. The clock seam (#640) has merged since the diagnosis. Whether the 2 s wall-clock loss still flakes is **unclear**: the plan says it has not been re-run under load.
- **Keep.** Run the four tests 20 times side by side under load. Close if the run is clean, or narrow the issue to what still fails.

**#555 Quarantined browser tests: fix them together at the end of the day**
- What it is: one test is still tagged `@quarantine` (the Box page name test). #1232 (2026-12-27) fixed a "Box page stale draft", which matches the suspected cause.
- **Keep.** Try taking that test out of quarantine. Close when the list is empty.

**#550 A message's key depends on which engine raised it first (process-wide table)**
- What it is: still true on main: `msg::lookup` reads a process-wide table of up to 256 entries that clears itself.
- **Keep.**

**#545 Guide: storage for long sessions**
- What it is: docs. No such section was found in `docs/guide/`.
- **Keep.**

**#110 README and manual screenshots from a real session**
- **Keep.** Not a gate.

**#452 Review the Spanish translation** and **#453 Review the French translation**
- **Keep.** Help wanted.

**#339 Translation stage 4: translate the manuals**
- **Keep** (1.1).

## 10. Other

**#141 Epic: eclipse support**
- **Keep.** The owner's rule is that it closes after the eclipse of 2027-02-06. Its body links issues at the repository's old address; the links still redirect.

---

## The pairs asked about

| Pair | One solution? | Proposal |
|---|---|---|
| #1244 + #1245 (flip search) | **Yes.** #1244 is the quirk (the daily set-up spreads the Dec jump); #1245 is what the search does about it. | Merge #1244 into #1245, reword #1245 as the solution. |
| #1246 + #541 (Dec drift, guiding while dark) | **No.** Both use the learned drift, but #1246 is a rule (pulses during a dark spell) and #541 is a readout. | #1246: a decision, then close. #541: keep. |
| #772 + #627 (crescent outline and centring) | **Partly.** A phase-aware disc solves both, but #772 has a small fix wanted for 1.0. | Keep both. Reword #627 as the phase-aware solution and link it from #772. |
| #1275 to #1277 and #1244 to #1246 (the 2026-12-27 and 12-29 Sun debriefs) | Each is a separate solution. #1276 also absorbs #539. | #1244 into #1245; #1246 and #1277 are decisions; #1275 reworded; #1276 kept. |

## Counts

| Action | Count | Issues |
|---|---|---|
| Keep | 37 | #106 #110 #129 #141 #225 #227 #339 #365 #367 #379 #381 #452 #453 #477 #478 #541 #543 #544 #545 #550 #555 #560 #599 #623 #646 #649 #711 #772 #773 #90 #1139 #1204 #1276 #1287 #1288 #1289 #1290 |
| Reword as a solution | 10 | #1245 #551 #382 #1275 #627 #680 #613 #656 #366 #528 |
| Merge | 5 | #1244 into #1245; #156 into #106; #647 into #646; #1220 into #540; #539 into #1276 |
| Split | 2 | #601, #1300 |
| Close | 3 | #368 (done), #513 (done), #480 (probably done, check first) |
| Needs the owner's decision | 10 | #662 #678 #540 #671 #1246 #1277 #771 #486 #335 #549 |
| **Total** | **67** | |

Of the 37 kept, 13 are hardware checks still needed: #106 #129 #225 #365 #367 #379 #381 #649 #1139 #1287 #1288 #1289 #1290. The five 1.0 gates are all kept and none is moved. Three flags on them: #129's title, #1287's link to a pull request, and #1290's dependency.

## The decisions that clear the most issues

1. **The flip search (#1244, #1245).** Merge #1244 into #1245 and reword #1245 as "shape the search from the jumps seen and go straight to the Sun once part of it is seen"?
   - (A) Yes, as proposed.
   - (B) Merge, but keep #1244's hardware label for the next real flip.
   - (C) Keep both as they are.
2. **Guiding on the AM3 (#539, #1276, #1220, #540).** Clears four issues into two.
   - (A) Merge #539 into #1276 and #1220 into #540, and try real-length pulses over USB only.
   - (B) Merge both, but keep the 0.4 s capped pulses everywhere.
   - (C) Leave all four as they are.
3. **Guide pulses during a dark spell (#1246).**
   - (A) Keep the corrections from the model and fix the Sun checklist's wording.
   - (B) Send nothing while the picture is dark.
4. **The missed Centre-the-Sun prompt (#1277).**
   - (A) Learn the pointing offset by itself after the first steady tracking of the day.
   - (B) A prompt that stays until answered.
   - (C) Both.
5. **What a restart keeps (#771).**
   - (A) Binning and region, and Still mode; the anchor through the resume window; power-off armed forgotten.
   - (B) All of them.
   - (C) Leave it documented as today and close.
6. **The epics (#486, #335).**
   - (A) Close both; the board and `plan-1.0.md` are the record.
   - (B) Keep them open as umbrellas.
   - (C) Close #335 only (its stages are done).
7. **Profile-dependent API answers (#549).**
   - (A) The refusals are about the state; the profile only changes the reason text.
   - (B) A profile rule, recorded in an ADR 0021 addendum.
   - (C) Decide per command.
8. **Stage-1 leftovers (#662, #671) and the Go to speed (#678).**
   - (A) Close #662 and #671 as won't do for 1.x, and keep #678 blocked until the speed field's format is documented.
   - (B) Keep all three open as they are.
   - (C) Accept the ADR 0052 addendum (#662) and keep the others open.
