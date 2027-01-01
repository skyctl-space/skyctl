# Error handling in a deep-sky run: one policy

A design review. **The owner answered all ten questions of section 7** (question 1 on 2026-12-20, questions 2 to 10 on 2026-12-21, all as recommended; question 4 and question 9 are shaped by [unattended-nights.md](unattended-nights.md), see the note below). The rows and numbers of section 2 that are not tied to a question are still proposals. Section 7 says, for each answer, what is built on `main` and what is not; most of this design is not built. The findings in section 4 say which files should change.

The owner's decision of 2026-12-20 that this file works out:

> The sequencer should provide **explicit control**, but also **sensible defaults**, so the user does not have to program every step explicitly if they do not want to.

What was read: [README.md](README.md), [sequencer.md](sequencer.md), [panels.md](panels.md), [shell.md](shell.md), [plan.md](plan.md), [sky-map.md](sky-map.md), [polar-alignment.md](polar-alignment.md); the persistent-run design of [pull request #834](https://github.com/skyctl-space/skyctl/pull/834) (`persistent-run.md`, `persistent-run-testing.md`, ADR 0080; not on `main` yet, so they are named here and not linked); ADRs 0030, 0032, 0034, 0040, 0047, 0052, 0054, 0057, 0070, 0072, 0074, 0077, 0079; the code on `main` at `265e3f16`. Two research notes that are local files and not in the repository (the NINA sequencer research of 2026-12-14 and the parity list of 2026-12-17) were read for their requirements; they are called "the research note" below.

Words: a **run**, a **boundary**, an **interruption** and a **move** mean what `persistent-run.md` says. A **failure class** is one kind of thing that goes wrong (a row of section 2). A **policy** is what the run does about one class.

> **Changed by the owner's decisions of 2026-12-20:** [unattended-nights.md](unattended-nights.md) gives every `wait` a deadline and a fallback outcome (a *hold*, not a person's pause), makes the unpark after an unsafe period (question 4) part of a pre-authorisation chosen at Start rather than a default for everyone, and settles question 9 for night waits with an escalation (at once, 10 and 30 minutes, then hourly, through the push service of [notifications.md](notifications.md)); a hold lasts 20 minutes by default, and the mount-fault rule (question 3) has no exception. Where the two differ, unattended-nights.md wins, **except for the two answers of 2026-12-21 that are later than it** (question 4: the unpark after an unsafe period is on by default; question 9: one alert and one more after 10 minutes), which unattended-nights.md now follows.

## 1. Principles

1. **Every failure has a class, and every class has a default.** A person who sets nothing gets the behaviour of section 2. No class is left to "whatever the code does".
2. **Explicit control at four scopes, nearest wins.** A policy can be set on a **step**, on a **block** (any container, a filter line of a target included), on a **target**, and on the **run** (the document's `defaults`). Under them sit the **box's defaults** (Settings, Sequencer defaults) and under those SkyCtl's own. A step with no setting takes its block's, and so on down. Triggers resolve the same way as steps.
3. **Defaults are visible, in words, and can be changed.** The Inspector shows the policy that applies to the selected step and **where it comes from** ("Solve fails: try 3 times, then go on at the Go to's aim. From: SkyCtl's default"). The Dry run lists the resolved policy of the whole run. Settings, Sequencer defaults shows every class of section 2 with its sentence.
4. **The outcomes are a short fixed list.** After the attempts are used up a policy ends in exactly one of:

   | Outcome | In words | Uses the mount |
   |---|---|---|
   | `continue` | go on with the next step; what was affected is tagged | no |
   | `skip_block` | leave the nearest block (a filter line, a loop, a flats block) | no |
   | `skip_target` | leave this target; the next one whose constraints hold starts | the next target's Go to |
   | `wait` | stop exposing, keep the cooler and tracking as they are, tell the person, wait for **Resume** | no |
   | `skip_to_end` | end the night safely: the End area runs (section 3) | park or home |
   | `abort` | stop the run without the End area | no |

   `wait` and `skip_target` are **new** next to the four of [sequencer.md](sequencer.md) (finding F1, F2).
5. **Never silent.** Every failure, every attempt and every outcome is a line of the run journal and an event with its class, the node, the attempt, the policy that was applied, the scope it came from and a reason in words (one key with parameters, [ADR 0053](../../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)). A frame taken while something was wrong carries a **tag** in its record (`unguided`, `focus_suspect`, `pointing_unverified`, `mount_unknown`, `cooler_off_target`, and `tracking_gap`, `guide_snr_low`); the `SKYFLAGS` card and the journal's `flags` are in [frame-tags.md](../../reference/frame-tags.md) (**built 2027-01-01**, simulators only). Raw data is the product: a doubtful frame is kept and tagged, never dropped.
6. **Never act on one measurement.** A class that is read from a sensor (cloud, star count, unsafe, tracking off) needs the reading to hold for its debounce time, or over 3 frames, before the policy runs. This is the project's rule for the Sun, applied to the night.
7. **A refusal is not a failure.** A Go to that the server refuses (the Sun guard, a mount limit, the horizon, a parked mount) is a decision, not an error: it is never tried again, and it ends in `skip_target` with the server's reason.
8. **The box never depends on a client** ([ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md)). Every policy runs with no page open. No outcome waits for a page; `wait` waits for a person, on any device.
9. **Every step has a deadline** ([ADR 0052](../../adr/0052-no-device-call-may-block-the-engine-without-a-deadline.md)). A step with no timeout of its own gets the default of its kind. A step that does not return within 120 s of being cancelled is marked abandoned, and the run goes to `wait` (the device may still be busy inside its driver).

### What can never be changed by a policy

These hold at every scope. The editor does not offer the choice; validation refuses a document that asks for it.

| Fixed rule | Source |
|---|---|
| The Sun guard covers every move of a run. A document cannot hold an override or a ticket | [ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md) R2, R3 |
| The optical setup's forbidden positions and the mount's own limits. A policy never pushes past one and never tries a refused Go to again | `crates/server/src/mountlimits.rs`, ADR 0070 |
| After an interruption nothing moves by itself to get the run back (the mount, the rotator, a cover's arm) | README item 5; ADR 0080 in #834 |
| A user Stop is never resumed and never retried. A paused run stays paused | [ADR 0034](../../adr/0034-persistent-sequences.md); #834 decision 9 |
| A mount that moves with nothing of ours active gets nothing sent | [ADR 0030](../../adr/0030-confirm-our-own-stops-never-interfere.md) |
| **Decided (owner, 2026-12-21, question 3):** a mount that did not do what it was told (a stop that is not confirmed, a Go to that timed out, a flip that did not turn over, a position that cannot be trusted) gets **only stops** until a person has looked: no park, no second flip, no second Go to. The run goes to `wait`; the End area's moving steps are listed as not done, with *Park now* | new, question 3 |
| The rotator never moves during an exposure (Halt excepted) | [ADR 0045](../../adr/0045-rotators.md) |
| A frame is never exposed through a filter the wheel has not confirmed | `crates/server/src/night.rs` header ("the wheel is read back before the first frame") |
| The cooler's target is only what the plan says. A policy never raises or lowers it by itself | owner, 2026-12-14 (ADR 0040 withdrawn) |
| Frames are never deleted by a policy. A calibration's frames go only after its master reads back | [ADR 0033](../../adr/0033-keep-only-the-master-of-flats-and-darks.md) |
| One drive's frames are never split over two folders, and another drive is never chosen by itself | AGENTS.md; #834 |
| Blocking validation errors refuse Start. There is no "start anyway" | [sequencer.md](sequencer.md) |
| Stop motion is always there and is never greyed | [shell.md](shell.md) |

### Are presets (Careful, Normal, Persistent) worth it?

**Decided (owner, 2026-12-21, question 8): no presets in the first release.** One set of defaults (section 2), each row editable, and a *Back to SkyCtl's defaults* button. Reasons: three presets multiply every class by three in the tests and in the manual; the differences that matter are few (a preset would change about six rows); "Persistent" would be confused with the persistent run. If field use shows people changing the same rows, a preset is then a saved copy of the page. Question 8.

## 2. The catalogue of failure classes

Columns: how it is **noticed**; the **default** (attempts, delay, then the outcome); what may be **changed**; what the **message** says. Numbers that exist in the code today are cited; every other number is a proposal. Severity: *note* (journal and Decision log only), *warning* (a status-bar message), *needs you* (a message that stays until read, the phone's Glance card, and an alert when Settings, Notifications exists).

Where it is changed, for every row: the step's or block's **On error** control in the Inspector (`ds.inspector`), the run's defaults in the Sequence toolbar, and the box's defaults in Settings, Sequencer defaults. Classes marked *fixed* show their sentence there with no control.

### Camera and frames

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `camera_dropped` | the engine closes the camera (`nightnodes::camera_gone`); event `usb_trouble` | bring it back by itself: wait up to 90 s, at most 3 drops in a row (today's numbers, `nightnodes.rs`, `recover`), and at most 6 an hour (ADR 0034's number). Settings are put back (cooler target, exposure, wheel, focuser). The frame in progress is not counted. Then `skip_to_end` | attempts 1 to 5, the wait, the outcome | "The camera dropped: waiting for it (try 2 of 3)" (warning); "The camera did not come back: ending the night" (needs you) |
| `download_failed` | no frame within the exposure plus 60 s (`EXPOSE_SLACK`, `recentre.rs`, `starfocus.rs`) | take the frame again, 3 attempts, no delay; then as `camera_dropped` | attempts, outcome | "Frame 14 did not arrive: taken again" (note) |
| `camera_stalled` | the camera thread has not answered (`notice.camera_stalled`, `engine/inbox.rs`) | wait 120 s; then `wait`. A vendor call cannot be cut short (ADR 0052's exceptions), so nothing else is safe to try | the 120 s; outcome `skip_to_end` | "The camera is stuck inside its driver. Unplug it and plug it in again" (needs you) |
| `frame_write_failed` | the writer reports an error (`capture.stopped_early`, "writing failed") | the frame is not counted; then the drive's class below | follows the drive's class | as the drive's class |

### Drives and the box's disk

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `drive_full` | free space under one frame plus the reserve, checked before each frame (`Storage::ensure_ready`, `storage::guard`) | no frame is started that cannot be written; `skip_to_end` | the outcome may be `wait`; never `continue` (*fixed*: there is nowhere to write) | "The capture drive is full: ending the night. 212 frames are safe" (needs you) |
| `drive_read_only`, `drive_gone` | a write fails, or the drive is not mounted (`usb_trouble` kind `drive`) | stop exposing; wait for the **same** drive while the night lasts (the rule of #834 after a power cut); go on by itself when it is back and writable; the End area runs at the night's end | a time limit, then `skip_to_end` | "The capture drive is gone: waiting for it. Nothing is being exposed" (needs you) |
| `box_disk_failed` | a write or sync of the run's files fails | `continue` (keep exposing), retry the write at every boundary, say once (owner, 2026-12-20; planetary and solar recordings stop) | any outcome (#834 decision 11) | "This run can no longer be resumed after a power cut: the box's disk is full" (needs you, once) |

### Pointing

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `goto_refused` | the server's Go to says no (Sun, limit, horizon, parked, clock) | *fixed:* never tried again; `skip_target` | only `wait` or `skip_to_end` in place of `skip_target` | "M31 skipped: it is 12 degrees from the Sun" (warning) |
| `goto_failed` | the Go to did not end in time (300 s in `engine/goto.rs`) or its stop is not confirmed (ADR 0030) | our stop is sent; then `wait` (*fixed*, the mount-fault rule above) | nothing | "The mount did not reach M31. It was stopped. Waiting for you" (needs you) |
| `solve_failed` | the solver's error, or 150 s (`SOLVE_LIMIT`, `recentre.rs`) | 3 attempts, 60 s apart, the second and third at double the exposure (as [polar-alignment.md](polar-alignment.md) does); then `continue` at the Go to's aim, frames tagged `pointing_unverified` (as the night flip does today, ADR 0077 item 1) | attempts, delay, outcome (`skip_target` for a mosaic) | "Could not solve after 3 tries (no stars): going on at the Go to's aim" (warning) |
| `centre_failed` | solved, but not within the tolerance after the rounds (2 arcminutes, 4 rounds: `recentre.rs`) | `continue`, frames tagged with the offset; when the offset is over a quarter of the field's short side, `skip_target` | tolerance, rounds, the limit, outcome | "M31 is 3.1 arcminutes off after 4 rounds: going on" (warning) |
| `rotate_failed` | the rotator did not reach the angle, or stopped answering (`notice.the_rotator_stopped_answering_it_is`) | 2 attempts; then `continue` at the angle it has, frames carry the real angle | attempts, outcome | "The rotator stopped at 88 degrees (asked: 92): going on" (warning) |

### Focus and filters

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `autofocus_failed` | the sweep ends without a minimum (`starfocus.rs`; `Focused::Failed`) | the focuser goes back where it was (today's code); 2 attempts, 60 s apart; then `continue`, frames tagged `focus_suspect` until the next good autofocus (**built 2027-01-01, simulators only:** `nightnodes::autofocus`; the wait ends at a Stop or a person's pause) | attempts, delay, outcome | "Autofocus did not finish (too few stars): the night goes on at the focus it had" (warning; today's `night.autofocus_failed`) |
| `focuser_limit` | the sweep reaches the end of travel | no second attempt (it would do the same); `continue`, `focus_suspect` | outcome | "The focuser reached its end at 0: focus by hand" (needs you) |
| `focuser_lost` | it stops answering; the engine reconnects it by itself (`notice.the_focuser_stopped_answering_it_is`) | `continue`; autofocus triggers are skipped with the reason while it is away | outcome | "The focuser stopped answering: autofocus is skipped until it is back" (warning) |
| `wheel_failed` | the slot is not confirmed within 60 s (`nightnodes::select_filter`), or the wheel stops answering | 3 attempts, 10 s apart; then `skip_block` (that filter's line); lines for the filter that is confirmed in the beam go on; if the slot cannot be read at all, `skip_to_end` | attempts, outcome. *Fixed:* never expose through an unconfirmed filter | "The filter wheel did not reach OIII: that filter is skipped" (warning) |

### Guiding and the sky

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `guide_stars_lost` | the guider has no star | **keep exposing**, frames tagged `unguided`; no pause, skip or park (owner, 2026-12-17) | after a number of unguided minutes a person may choose `wait` or `skip_target`; the default stays (owner, 2026-12-21, question 2) | "Guiding lost its stars: frames are tagged unguided" (warning, once) |
| `guide_calibration_failed` | the calibration does not finish | 2 attempts; then `continue` unguided, tagged | attempts, outcome | "Guiding could not calibrate: going on unguided" (warning) |
| `guiding_diverged` | the guider's own back-off: 15 s without pulses, and it stops at 3 divergences in 10 minutes (`crates/tracking/src/guiding.rs`, `BACKOFF_*`) | `continue` unguided, tagged; guiding is tried again at the next target and after a flip | outcome | "Guiding stopped after 3 divergences: going on unguided" (warning) |
| `dither_failed` | the settle time runs out, or the nudge is refused (mount busy, not tracking: `night.rs`, `dither_once`) | the dither is skipped with its reason, never an error (today's code) | a settle limit; outcome | "Dither skipped: the mount is not tracking" (note) |
| `sky_degraded` (cloud, star count, HFR, drift) | per-frame star numbers over 3 frames (not built: `ds.image_history` is *Coming soon*) | **keep exposing**; frames carry their star count; triggers that need stars are skipped with the reason | outcome (`wait` with a time limit, `skip_target`) | "Few stars for 3 frames (cloud?): frames are kept and marked" (warning) |
| `unsafe` | a safety source says unsafe for its debounce time (60 s), **or stops answering** (proposal: a silent safety source counts as unsafe) | the frame is given up and retaken later; stop guiding; park (a move of the run's own plan); the cooler stays; wait up to 120 minutes, then `skip_to_end`. When it is safe again the run unparks, goes back and carries on by itself, by default (owner, 2026-12-21, question 4; a person can switch it off, [unattended-nights.md](unattended-nights.md)) | every part (the `on_unsafe` trigger of [sequencer.md](sequencer.md)) | "Unsafe (rain sensor): parked and waiting" (needs you) |

No safety source exists in the code today, and the first release has no roof. Until one exists `unsafe` is never raised and the box cannot notice rain. The answer to question 4 therefore decides a design, not code.

### The mount

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `flip_failed` | a stage of the flip fails: the Go to, no tracking after it, not turned over | *fixed:* `wait`, tracking off at the flip limit, with the answers of [ADR 0079](../../adr/0079-the-unattended-flip-aims-with-a-learned-jump-waits-for-the-target-and-resumes-the-recording.md) (*Flip again*, *I framed it: resume*, *End the night*) | nothing | "The meridian flip did not finish (the mount did not turn over). Waiting for you" (needs you) |
| the solve after a flip | as `solve_failed` | as `solve_failed` (ADR 0077: "a solve that fails never stops the night") | as `solve_failed` | "Meridian flip: not centred; going on at the aim of the Go to" (today's `night.flip_not_centred`) |
| `mount_limit` | the mount stops at its own limit (the AM3 about 19 minutes past the meridian, AGENTS.md) | *fixed:* never pushed. The flip guard should prevent it; when it happens, `skip_target` | `wait` or `skip_to_end` | "The mount stopped at its limit: M31 is left" (warning) |
| `tracking_off` | the mount reports tracking off for 6 s (`mount_stopped_tracking`, `engine/mount.rs`) | at the limit: `mount_limit`. Otherwise the frame is given up and retaken later, then `wait`: somebody or something switched it off, and the box does not switch it on by itself | ~~an explicit "switch tracking on and centre again, once"~~ **Decided 2027-01-01 (owner): tracking off stays "stop the run"; that answer is not built and not planned.** | "The mount stopped tracking by itself. Waiting for you" (needs you) |
| `mount_link_lost` | 3 failed reads (`mount_link_lost`, `engine/mount.rs`) | keep exposing (the mount very likely still tracks), frames tagged `mount_unknown`; moves (dither, centre) are skipped; a flip that comes due stops the exposing and the run waits. When the link is back: go on, unless the mount restarted (`position_untrusted`): then `wait` | outcome (`wait` at once) | "The mount's link is lost: still exposing, the flip is in 41 minutes" (needs you) |
| `mount_moving_not_ours` | it moves with nothing of ours active (ADR 0030) | *fixed:* nothing is sent; the frame is given up; `wait` | nothing | "Something else is moving the mount. Waiting for you" (needs you) |
| `park_failed` | `unparked` with `status.error` after a park (ADR 0074) | the rest of End still runs ([sequencer.md](sequencer.md)); tracking off | nothing | "The mount was NOT parked: tracking is off" (needs you) |

### Cooler, cover, power, clock

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| `cooler_not_at_target` | not within 1 degree of the target after the step's time (20 minutes), or the power at its maximum for 10 minutes | `continue` at the temperature reached; frames tagged `cooler_off_target` (their own temperature is in each file) | wait longer; `skip_to_end`. *Fixed:* the box does not change the target | "The sensor is at -6 (asked: -10): darks may not match" (warning) |
| `cooler_failed` | the cooler is off though the run switched it on | switch it on again once (the run's own target); then as above | attempts, outcome | "The cooler switched off: frames are warm" (needs you) |
| `cover_failed` | the cap is stuck or did not reach its end in 120 s (`CAP_LIMIT`, `nightnodes.rs`) | opening at Start: `skip_to_end` (nothing can be imaged). Flats: `skip_block`. Closing at End: the rest of End runs | outcome | "The cover did NOT close" (needs you) |
| `supply_weak` | the engine's battery and under-voltage rules (`engine/power.rs`) | a battery at its stop level: `skip_to_end` at once, while there is power to park. Under-voltage: said once, the run goes on | the level (Settings, Power) | "The battery is nearly empty: ending the night" (needs you) |
| `clock_untrusted` | `timedatectl` (`power.rs`) | Start is refused (blocking). After a restart: the run waits and offers no move (#834 decision 8). During a run a clock that loses its time server is no failure | *fixed* | "The box's time cannot be trusted: nothing will move" (needs you) |
| `interrupted` (power cut, crash, restart) | the journal's last line and the boot id (#834) | as #834: carry on by itself only if nothing has to move, else wait for Resume | one switch, box level: *Always wait for me after a restart*. Never the other way | the texts of `persistent-run.md` (d) |
| `engine_stalled` | the heartbeat is older than 5 s (ADR 0052) | nothing can be done from inside; the HTTP side says it, and the alert must not need the engine thread | nothing | "The engine has not answered for 40 s" (needs you) |

### Limits that are not errors, and people

| Class | Noticed | Default | May be changed | Message (severity) |
|---|---|---|---|---|
| a target's constraint (altitude, horizon, Moon, window) | the constraint, checked between frames and by a watchdog | the constraint's interrupt (default *finish the frame*), then the next target. A reading that is missing never ends a target (ADR 0077 item 4) | the interrupt per condition | "M31 is below 30 degrees: going to M33" (note) |
| dawn, the plan's end time | the Sun's altitude, the clock | the End area runs | the limits | "Dawn: the night is done. 212 frames" (note) |
| `step_timeout` | a step runs past its time | the step fails as the class of what it was doing | the time | as that class |
| `document_mismatch` | at run time a step names what is not there (a filter the wheel lacks, an object that no longer resolves, a device that is gone) | `skip_block` with the reason; a missing device is that device's class. Before Start the same thing is a blocking error | outcome | "Step 7 skipped: the wheel has no filter named SII" (warning) |
| `notify_failed` | the channel does not answer | never fails the run; tried 3 times in the background | nothing | a line in the journal (note) |
| a person: Stop motion, Pause, Abort, End the night now | the route | *fixed:* [shell.md](shell.md)'s table. Stop motion: the run waits. Abort: no End, never resumed. No policy applies | nothing | the acknowledgement line |
| a page or the network goes away | nothing to notice | *fixed:* nothing happens (ADR 0057); a held move ends with its lease | nothing | none |

## 3. The default end of a night

When a policy ends in `skip_to_end`, when dawn comes, or when a person presses *End the night now*, the End area runs. A sequence made by the Target form gets this End unless the person changes it; a document with an End of its own runs its own.

| # | Step | Needs the mount | If it fails |
|---|---|---|---|
| 1 | Stop exposing. On an error the frame in progress is given up and not counted; at dawn it is finished | no | go on |
| 2 | Stop guiding | no (no pulses are sent after it) | go on |
| 3 | Park, or Send home, as the plan says. **Default when the plan says nothing: tracking off**, no move (decided 2026-12-21, question 5; the Target form offers *Park* as its first choice) | **yes** | `park_failed`: tracking off if the link answers; go on |
| 4 | Close the cover, where there is one | no (the cover's arm) | `cover_failed`; go on |
| 5 | The cooler, as the plan says: `warm_camera`, cooler off, or left on. The default leaves it as the plan's switch says | no | go on |
| 6 | Notify: why the night ended, what was taken, and **what was not done** ("the mount was NOT parked") | no | `notify_failed` |
| 7 | Power off, only when the plan asks for it | no | go on |

Rules:

* **Each End step's own policy is `continue`.** A failed step never stops the steps after it ([sequencer.md](sequencer.md): "on error: notify, and still warm the camera").
* **An error that ends the night runs the End area** (decided 2026-12-21, question 7), park, cover and cooler included, **except after a mount fault**:
* **When the night ended because the mount is not to be trusted** (the mount-fault rule of section 1, decided 2026-12-21 as question 3, a lost link), step 3 is not run: it is listed as not done, with *Park now*. Tracking off is still sent when the link answers, because it is a stop.
* **`wait` and `abort` are not left tracking for ever.** While a run waits, or after an automatic `abort`, tracking is switched off at the flip limit: the same stop the owner approved for a run that waits after a power cut (#834 decision 5), extended to every wait and to a run aborted by a policy (decided 2026-12-21, question 6).
* **A run that waits still ends with its night.** At dawn the End area runs, with the rule above for step 3.
* Steps 1, 2 and 4 to 7 work with no mount at all.

## 4. Consistency findings

Where today's documents and code disagree or leave it open. "Fix" names the file to change once the owner has answered.

| # | What disagrees | Where | Recommended resolution |
|---|---|---|---|
| F1 | The four outcomes have no "wait for the person", yet a waiting run is used everywhere (Stop motion: "the run waits for you"; waiting for Resume) | [sequencer.md](sequencer.md) line "Per step"; [shell.md](shell.md) actions table; #834 | add `wait` as an outcome (the owner's answers of 2026-12-21 use it: questions 2, 3, 6, 10) |
| F2 | "Skip the block" does not say what a block is, and there is no "skip the target" | [sequencer.md](sequencer.md) | a block is the nearest container; add `skip_target` |
| F3 | `abort` is "stops the run without the End block; the mount keeps tracking". As an automatic outcome at night that leaves a mount tracking toward its pier with nobody there | [shell.md](shell.md) actions table | no default uses `abort`; an automatic one switches tracking off at the flip limit (decided, question 6) |
| F4 | Today nothing is done for the mount or the cooler after a failure ("Never after Stop or a failure"); the design says End is the finally | `crates/server/src/night.rs` (`PlanRequest.then`, `cooler_off`, `end_nodes`; `after`); ADR 0077 item 4; [sequencer.md](sequencer.md) | the sequencer follows the design: an error that ends the night runs End, except after a mount fault (decided 2026-12-21, question 7). The form's runner stays as it is until it is built |
| F5 | The research note's document sets `on_error` to one attempt and `continue` for everything (NINA's default), asks for acknowledged warnings, and has a recovery that unparks and slews by itself | the research note (local); [sequencer.md](sequencer.md) ("warnings are read and logged"); README item 5 | the per-class defaults of section 2 replace the one default; the owner's rules win over the note |
| F6 | "All guide stars lost: no pause, skip or park" is a fixed rule; "explicit control" says a person may choose | [sequencer.md](sequencer.md) Run rules; README item 6 | decided 2026-12-21 (question 2): the default stays; a person may choose `wait` or `skip_target` after a number of unguided minutes; [sequencer.md](sequencer.md) and README item 6 should say "by default" |
| F7 | Two sets of resume limits: 15 minutes, 6 an hour, a 10 s countdown (solar) and the night, 3 resumes without a frame, no countdown (deep sky). Nothing says which holds for a planet taken at night on a deep-sky box | [ADR 0034](../../adr/0034-persistent-sequences.md); ADR 0080 in #834 | the owner of the recording decides: a recording started by a run follows the run; any other follows ADR 0034 |
| F8 | After a restart a night step is taken again from its first frame, so frames are counted twice. The stopgap is approved (#834 decision 10) but is not on `main` at `265e3f16`: only the reconnect path cancels the engine's resume | `crates/server/src/seqplan.rs` (`is_single`, `next_burst`); `crates/server/src/night.rs` (`take`); `nightnodes.rs` (`recover`) | build the stopgap; read from the code, not reproduced |
| F9 | "A plan survives nothing" contradicts the goal of a run that survives a power cut, and the comment cites ADR 0032 where it means ADR 0034 | `crates/server/src/night.rs` lines 8 and 9; `crates/server/src/seqplan.rs` line 2 | correct the comments with the stopgap; the run journal replaces the behaviour |
| F10 | New sky searches wait while a recording runs, and a night is one long recording | [ADR 0072](../../adr/0072-the-sky-pack-and-the-sky-pool.md); [sky-map.md](sky-map.md) question 9, still listed as open on `main` | a search that waits is not a failure and gets no policy. Record the owner's answer there; measure the load on a Pi before amending the ADR |
| F11 | Bringing the camera back is opt-in (left out: the plan fails), and one fault has three sets of numbers: 3 in a row and 90 s; 10 minutes "back too late"; 6 an hour and 4 tries with back-off | `night.rs` (`reconnect_camera`); `nightnodes.rs` (`recover`); `engine/plan.rs` (`step_resume_after_drop`); `seqplan.rs`; ADR 0034 | on by default in a run, with the one row of section 2 |
| F12 | A Go to is given up after 300 s by the engine and after 20 minutes by the centring loop | `crates/server/src/engine/goto.rs`; `crates/server/src/recentre.rs` (`GOTO_LIMIT`) | one number, the engine's, as the step's default timeout |
| F13 | A night flip that fails ends the plan as failed and asks nothing; the solar flip pauses and asks ("the flip needs you") | `night.rs` (`night_flip` and its caller); [ADR 0077](../../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md); [ADR 0079](../../adr/0079-the-unattended-flip-aims-with-a-learned-jump-waits-for-the-target-and-resumes-the-recording.md) | the deep-sky flip waits with ADR 0079's answers (`flip_failed`) **Built 2027-01-01 (simulators only; owner's decision 4):** where the mount reports its pose (`Mount::pier_pose`: Sky-Watcher, the simulator) the flip no longer tries at `flip_after_min` and stops the run when the Go to keeps the side: it waits, with the frames going on, until the driver's own preview of the Go to says it would turn the mount over (`night::flip_geometry_watch`, at most 45 minutes past the meridian, and not past what a Go to's limits allow); a mount without a pose flips at `flip_after_min` as before ([ADR 0077](../../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md), addendum). |
| F14 | A mount that stops tracking during a night step is noticed by the engine but not by the runner: it goes on taking trailed frames. It checks tracking only after a flip and before a dither | `night.rs` (`take`, `night_flip`, `dither_once`); `engine/mount.rs` | the class `tracking_off`. Read from the code, not reproduced  **Built 2027-01-01 (simulators only):** `take_inner` sees the mount not tracking for 8 s while a frame runs (after the engine's own 6 s; only when it tracked when the step began and is not slewing), stops the recording, records `tracking_lost` in the run journal and ends the run as a mount fault (only stops, no second move; the run waits). Frames finished in the 14 seconds before may be trailed and are kept. **Decided by the owner, 2027-01-01: tracking off stays "stop the run"** (the *switch tracking on and centre again, once* answer is not built and not planned). **Built 2027-01-01 (simulators only):** a loss that comes back within the 8 seconds tags the frame exposed through it `tracking_gap` (from 2 seconds off: a guide pulse makes the flag read false for a moment), see [frame-tags.md](../../reference/frame-tags.md). |
| F15 | A failed autofocus is only a message; the result is not used, and the frames after it are not marked | `night.rs` (the autofocus trigger ignores `Focused::Failed`); `nightnodes.rs` (`autofocus`) | the class `autofocus_failed` with the `focus_suspect` tag. **Built 2027-01-01 (simulators only):** a failed sweep (too few stars, a measure or move error, a flat or one-sided curve) puts the focuser back where the run began, a picture with no stars is looked at twice and then left out of the curve instead of failing the sweep, and a result that measures worse than where the run began is not kept; **and** a failed sweep is tried once more 60 s later (`nightnodes::autofocus`, `AUTOFOCUS_RETRY_S`; a Stop or a person's pause ends the wait), and when that fails too every frame after it carries `focus_suspect` (`SKYFLAGS`, and a `tag` line in the run journal) until a sweep works or the run ends. Not built: the tag is not rebuilt from the journal after a restart that carries a run on (a carried-on run starts with no tags; the next autofocus, or its failure, sets it again). **Built 2027-01-01 (second pull request, simulators only):** the star sweep learns its own width per optical setup (`focuscurve::sweep_span_for`: the arms reach three times the radius of the minimum at the ends, `span = 2 sqrt(8) h0 / k`; kept in the setup as `star_focus_span`, halfway to the old value each time, shown as `status.focuser.ranges.star_span`; a plan's sweep takes it and borrows twice the Refocus range only until it exists), and "no worse" has a noise margin of `sqrt(2) * rms` of the sweep's own fit (`focuscurve::no_worse_margin`: one standard deviation of the difference of two pictures that scatter as the sweep's points do). |
| F16 | A night plan may carry `allow_unsynced_clock` for the whole night; the recovery design never sets it, and ADR 0070 R3 keeps overrides out of anything stored | `night.rs` (`PlanRequest.allow_unsynced_clock`); `crates/server/src/gotoapi.rs` | the sequence document has no such field; the clock is settled before Start |
| F17 | How long a "needs you" message stays, and whether it repeats, rests on a proposal the owner never confirmed (*seen* and *acknowledged*, 10-minute repeats) | README, Open, item 4 | decided 2026-12-21 (question 9): a *needs you* stays until read; one alert and one more after 10 minutes if nobody has read it; README, Open, item 4 is answered |
| F18 | "No watchdog restarts the engine" stands, and an addendum says "if a restart is ever allowed (deep-sky mode)". With a run that survives a restart, a restart could free a camera stuck in its driver | [ADR 0052](../../adr/0052-no-device-call-may-block-the-engine-without-a-deadline.md), *Not done on purpose* and the first addendum | decided 2026-12-21 (question 10): no restart in the first release; a camera stuck inside its driver sends the run to `wait`; ADR 0052 stands and its addendum stays unused |
| F19 | "A reading that is missing never ends a night" is right for the Sun's altitude; for a safety source the usual rule is the opposite | ADR 0077 item 4; [sequencer.md](sequencer.md) (`on_unsafe`) | say both: a missing sky reading ends nothing; a silent safety source is unsafe after its debounce |
| F20 | The words for ending differ: Stop, Abort, End the night now, End the night, a "user Stop" | [shell.md](shell.md); #834; [ADR 0078](../../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md) | one table in [sequencer.md](sequencer.md): **Abort** writes `stopped_by_user` (no End); **End the night now** runs End and writes `ended` |
| F21 | Sequencer defaults, Safety policy and Notifications are all *Coming soon* in the first release, so a default could not be seen | [panels.md](panels.md), *Screens and settings that are not panels* | the first release shows Sequencer defaults at least read-only, and the Inspector line of principle 3 |
| F22 | Triggers have an `on_error` in the research note; [sequencer.md](sequencer.md) gives the policy "per step" only. In NINA a failed trigger is logged and the run always goes on | [sequencer.md](sequencer.md); the research note | triggers resolve like steps (principle 2), with the class defaults |
| F23 | #834 says a camera drop is handled by "the run's `reconnect` trigger". With defaults, it must also be handled when the person added no trigger | `persistent-run.md` (b) 1 | the class default does it; the trigger is the explicit form of the same policy |

## 5. The data model

### In the sequence document

`on_error` may sit on any node and any trigger, and in `defaults`. Every field is optional.

```json
"on_error": {
  "attempts": 3,
  "retry_delay_s": 60,
  "timeout_s": 600,
  "cancel_deadline_s": 120,
  "then": "continue",
  "classes": {
    "solve_failed": { "attempts": 2, "then": "skip_target" },
    "autofocus_failed": { "then": "wait" }
  }
}
```

* `then` is one of `continue`, `skip_block`, `skip_target`, `wait`, `skip_to_end`, `abort`. `classes` is keyed by the class ids of section 2 (a closed list in the JSON Schema; an unknown key is kept and ignored, as unknown kinds are).
* The fields outside `classes` are the node's policy for **any** class.
* **Resolution**, per field, for a failure of class C at node N: look at N, then each container above it, then the document's `defaults`, then the box's defaults, then SkyCtl's own (section 2). At each place the entry `classes[C]` is read before the general fields. The first place that has the field gives it. So a block that says only `then: skip_block` keeps the attempts of the class default.
* **Fixed rules are applied after the resolution** and cannot be resolved away: a fixed class ignores what the document says, and validation says so before Start (a warning: "On error for *goto failed* cannot be changed").
* The interrupt per condition (`finish_frame`, `abort_frame`, `abort_frame_retake`) stays where [sequencer.md](sequencer.md) has it, on the condition. It answers "what happens to the frame"; `on_error` answers "what happens next".
* **Fields that the answers of 2026-12-21 add** (names are proposals): `classes.guide_stars_lost` takes `then` (`continue`, the default, `wait` or `skip_target`) and `after_unguided_min`; the `end` of a document that says nothing about the mount resolves to `then: "none"` with `tracking_off: true`; `unattended.unpark_after_unsafe` is true unless switched off ([unattended-nights.md](unattended-nights.md)); `alerts.repeat_after_min` is 10 and `alerts.repeats` is 1. There is no field for presets and none for an engine restart.
* **The box's defaults** are a settings value with the same shape as `defaults.on_error` (Settings, Sequencer defaults; a section registered as [ADR 0056](../../adr/0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) says).

### At Start and in the Dry run

* At Start the box's defaults and SkyCtl's defaults are **copied into the run's frozen document** as `resolved_defaults`, with SkyCtl's version. A run then behaves the same after a settings change, an update or a move to another box. An edit of the running document applies at once, as every edit does (README item 11); it changes the policy for failures from then on, never for an attempt in progress.
* The Dry run shows a table: every class that can occur in this document (a document with no rotator has no `rotate_failed`), its resolved policy in words, and the scope it came from. Its fault script (parity table, "resume after anything") injects a class at a step and shows the path the run would take.
* Validation warns when a policy cannot be carried out: `skip_to_end` with an End that is empty, `wait` in a run whose box has no notification channel ("nobody will be told").

### With the persistent run (#834)

New kinds of line in `run.journal`:

| Kind | Says |
|---|---|
| `failure` | node, class, attempt number, the error in words, the tags that now apply |
| `policy` | node, class, the resolved policy, the scope each field came from, the outcome chosen |
| `retry_scheduled` | node, attempt, the time it is due (UTC) |
| `waiting` | the class and what Resume will do; `resumed` ends it |
| `tag` | a tag switched on or off (`focus_suspect` from frame 41) |

* **Attempt counters are state.** They are rebuilt from the `failure` lines, and the snapshot holds them per node (it already holds "attempts").
* **An attempt cut by an interruption is not a failure.** Like the frame that was being exposed, it is not counted. The boot-loop guard of #834 (3 resumes with no frame) is what stops a fault that kills the box each time.
* **A restart during a retry delay**: the delay is judged again with the time now, as a `wait_until` is. With a clock that is not trusted the run waits.
* **A restart while the run waits for a person**: it still waits, for the same reason, as a paused run stays paused. The prologue's checks run; they can add reasons, never remove this one.
* **A restart during `skip_to_end`**: the End area row of #834's table holds: its steps that do not move run, the moving ones are listed with *Park now*.
* **Tags survive a restart** (they are lines), so a frame after a carry-on is still `focus_suspect` if no autofocus has passed since.
* The counters "6 camera drops an hour" and "3 in a row" are kept the same way, so a restart does not hand a failing camera a fresh allowance.

## 6. The test plan

All of it on the simulators, except the last list. It extends the fault design of `persistent-run-testing.md` (#834): the `SimRig` that outlives the engine, `PowerCut`, the named crash points and the recording file system.

### Fault injection: one switch per class

A `SimFaults` value beside `SimRig`, set by a test or by one route (`PUT /api/debug/sim-fault`, tag `test`, only with `SKYCTL_TEST_ROUTES=1`), cleared by `resetSimulators`. Each fault takes "the Nth time" or "until cleared", never a time.

| Class | The fault | Exists today |
|---|---|---|
| `camera_dropped` | the camera goes away, comes back after N opens or never | `POST /api/debug/sim-camera-drop` |
| `download_failed`, `camera_stalled` | the Nth exposure returns nothing; a call that does not return | no |
| drive classes | the simulated drive is full, read-only, absent, back after N checks | `PowerCut`'s drive options in #834; no fault in a live run |
| `box_disk_failed` | the recording file system fails the Nth write or sync | #834's file-system trait |
| `solve_failed`, `centre_failed` | the next N solves fail; a solve that lands off by a set angle | `sim-solve-delay`, `sim-solve-scale`; `fail_solves` is designed for polar alignment only |
| `goto_refused`, `goto_failed`, `mount_limit`, `tracking_off`, `mount_link_lost`, `mount_moving_not_ours` | the simulated mount refuses, never finishes a slew, stops tracking, stops answering, moves by itself | `MountSwitches::link_dead` in the scenario harness; the rest no |
| `flip_failed` | the mount does not turn over; no tracking after the Go to | the flip scenarios for the Sun; not for a night target |
| `autofocus_failed`, `focuser_limit`, `focuser_lost` | a flat star field; a focuser with a short travel; one that stops answering | no (the simulators have no stars: [panels.md](panels.md), `ds.focus`) |
| `wheel_failed`, `rotate_failed`, `cover_failed` | the device does not reach its place, or stops answering | the cover's stuck state exists (`CapState::Stuck`); the rest no |
| cooler classes | a sensor that stops 4 degrees short; a cooler that switches off | no |
| `unsafe` | a simulated safety source: unsafe, safe, silent | no source exists |
| `supply_weak` | battery and under-voltage readings | `POST /api/debug/sim-power` |
| `clock_untrusted` | a clock source that says "not synchronised" | designed in #834 |

### Tests

* **One engine scenario per row of section 2**: the fault, the default policy, the journal lines (`failure`, `policy`), the outcome, the commands each device received. The scenario ledgers prove that a class whose default uses no mount sent the mount nothing, and that a mount-fault class sent only stops.
* **One scenario per outcome from an override**, on one class (`solve_failed` with each of the six outcomes).
* **The End area**: each step failing in turn, the others still run; End with no mount; End after a mount fault leaves step 3 undone.
* **With the persistent run**: a power cut (a crash point) during a retry delay, during an attempt, while waiting, and during `skip_to_end`; the counters and tags after it.
* **Property tests** (pure, with the run's core):
  1. Resolution is total: every class at every node of a generated document resolves to exactly one policy.
  2. Nearest wins, field by field: adding a setting at a scope changes only the nodes under it.
  3. Fixed rules cannot be resolved away, whatever the document says.
  4. A document with no `on_error` anywhere resolves to section 2 exactly (a golden table, so a changed default is a visible diff).
  5. Attempts never exceed the resolved count, across any number of power cuts.
  6. No sequence of failures reaches a state with no outcome: the run always ends, waits or goes on.
  7. From any failure in any state, a path of defaults never sends the mount a move after a mount-fault class.
* **Browser tests** (`web/e2e/`, `error-policy.deepsky.spec.ts`): the Inspector shows the resolved policy and its source; changing it at a block changes the steps under it; a fixed class has no control and says why; Settings, Sequencer defaults lists every class; the Dry run's table; a "needs you" message stays until read and shows on the phone's Glance card; every text is a key.
* **A check script**: every class id in the schema has a default, a message key and a row in this file (as `check-deepsky-panels.mjs` does for panels).

### Only real hardware can show (rows for `docs/project/hardware-checklist.md`)

* A camera unplugged during a 300 s frame: the time until it is back, and that the cooler target is put back.
* A drive pulled during a night: what the run sees (read-only, gone), and the time until it is writable again.
* A wheel held by hand: does it report the wrong slot or none.
* Tracking switched off on the hand controller during a frame: the 6 s notice, on each mount.
* Each mount at its limit: does it stop tracking, stop answering, or report an error.
* A cooled camera on a warm night: does the power sit at its maximum, and for how long before the target is reached.
* The battery rule with a real battery: is there time to park after the stop level.

## 7. Questions for the owner

**All ten are answered** (question 1 on 2026-12-20; questions 2 to 10 on 2026-12-21, each as recommended). Each entry keeps the question, the cost that was stated, the answer, and a note of what `main` does today (read at `3b321715`, not run): "built" is only what is in the code; every other part of the answer is a decision for work still to do.

1. **Answered (owner, 2026-12-20): keep exposing, retry, say once; settable per run; planetary and solar stop.** The box's own disk fails during a deep-sky run. What is the default? *Cost: until the disk is back, a power cut loses the run's place (the frames are safe).* **Built/not built:** see #834 and its slices; not re-checked here.
2. **May a person change what happens when all guide stars are lost?** **Answered (owner, 2026-12-21): the default stays, keep exposing, no pause, skip or park; a person may choose `wait` or `skip_target` after a number of unguided minutes.** *Cost: one more control, and a way to lose frames by choice.* **Built/not built:** the default is what the runner does today (frames are not tagged `unguided` yet: no such tag was found in `night.rs`, `nightnodes.rs` or `planrun.rs`). The choice and its number of minutes are not built; the Inspector control and the tag are to do. **Built since (2026-12-21):** the plan's `on_error.then` (`skip_to_end`, `skip_target`, `wait`) on a target and in `defaults`, for a target that fails to start or to image (not yet per class, attempts or timeout); see api.md, "If it fails".
3. **The mount-fault rule: a mount that did not do what it was told gets only stops until a person has looked** (no park, no second flip, no second Go to). **Answered (owner, 2026-12-21): yes, fixed**, with no exception, also when a night is pre-authorised ([unattended-nights.md](unattended-nights.md) W8). *Cost: after such a fault the telescope stays where it stopped, uncovered, until somebody comes.* **Built/not built:** ADR 0030 (our own stops are confirmed, nothing is sent to a mount that moves with nothing of ours active) is built. **Built (plan runs, simulators only):** a mount fault that ends a run from a plan (a Go to that timed out, a flip that did not turn over (checked since 2027-01-01 where the driver reads the pose of the telescope: `Mount::pier_pose`, Sky-Watcher only; elsewhere the run says `flip_turn_unverified` and carries on), a mount that stopped tracking during a frame, an unconfirmed stop, a position that cannot be trusted) makes the End send only stops, and then the run WAITS: its journal gets `recovery_wait` (`why` `mount_fault` and the fault, `end_not_done` the End's moving steps that were not done), the run stays active, `status.plan_run.state` is `waiting` with `waiting_for` `resume`, `status.run_recovery` says why (`run.recovery.mount_fault`, `will_move` `mount_must_move` and `end_park_not_done` / `end_home_not_done`), and Resume (`POST /api/run/{id}/resume`) needs `confirm: true`, also after a restart (a `mount_fault` line with no `resumed` after it makes the recovery wait, never carry on). Not built: *Park now* (a web control), the form's runner (item 4 of lane L2), and the wait's own deadline (the run waits until a person comes or the night's guard passes at a restart).
4. **After an unsafe period ends, does the run unpark, go back and carry on by itself?** **Answered (owner, 2026-12-21): yes, by default.** It is the switch *Unpark after an unsafe period* of [unattended-nights.md](unattended-nights.md), **on unless the person turns it off**, not a choice that has to be made at Start (the review of 2026-12-20 had made it part of *Go back to the plan*; the later answer wins). The limits stay: the park was the run's own, the journal has no gap, the pointing is proven first, and after 3 unsafe periods in an hour the mount stays parked (W11). *Cost: a mount that moves at night with nobody there, by the run's own plan.* **Built/not built:** this decides a design, not code. No safety source exists, so `unsafe` is never raised, and no unpark-and-go-back chain exists.
5. **A plan that says nothing about the mount at its end: what does the default End do?** **Answered (owner, 2026-12-21): tracking off, no move; the Target form offers *Park* as its first choice.** *Cost: none to the frames.* **Built/not built:** built on the server. `night::after` and `PlanEnd` treat a missing `then` as `tracking_off`: tracking is switched off when the mount tracks (nothing is sent to a mount that does not), and nothing moves; a new plan from the server has `tracking_off` too. `none` stays as an explicit choice that leaves the mount as it is, and a saved plan keeps the End it says. Not built (web): the Target form's *Park* as its first choice; until it sends `park` itself, a plan made in the form has tracking off at its end.
6. **A run that waits, or was aborted by a policy: tracking off at the flip limit?** **Answered (owner, 2026-12-21): yes**, extending #834 decision 5 from a wait after a power cut to every wait. *Cost: Resume then always needs a Go to.* **Built/not built:** built for the waits that exist: `runcheck.rs` (S4) switches tracking off at the flip limit while a run waits after an interruption, and `planrun.rs` (S6) does the same for a wait for a start time. Built for the outcomes that exist today (`trackguard.rs`, simulators only): a plan run that an error ended by itself (`failed`: a Go to that timed out, a flip that did not turn over, a camera that did not come back, an unconfirmed stop, a position that cannot be trusted) and a run that waits after a mount fault are watched while the mount still tracks, and tracking is switched off at the plan's flip limit (a `tracking_off_at_flip_limit` line in the waiting run's journal); a new run, a night plan or a Resume ends the watch. Not built: the waits of the policy classes that do not exist yet (`wait` from an error as a policy outcome), and an automatic `abort`; they get the same guard when they exist.
7. **When an error ends the night, does the End area run (park, cover, cooler)?** **Answered (owner, 2026-12-21): yes, except after a mount fault** (question 3). *Cost: the mount parks by itself after a fault of something else (a camera, a drive).* **Built/not built:** built for a run from a plan (`planrun.rs`, `night::end_area`): an error that ends the run runs the End area (cover, cooler, park or home), never after a Stop by the person. After a mount fault (a Go to that timed out, a flip that did not turn over: `night::raise_mount_fault`) park and home are not sent, tracking off is, the End's `end_decision` and `end_skipped` lines say what was done and skipped, and the run's message (`run.end_mount_fault`) says the mount was not parked and a person must look. Other mount faults now raise the marker from the status (`mountwatch.rs`, simulators only): an unconfirmed stop (`notice.the_mount_still_reports_moving_after`) and a position that cannot be trusted (`notice.the_mount_came_back_but_it_may`) stop the run and make it an error that waits (see question 3); a link that stays down for 10 s raises the marker only (the run goes on, as the `mount_link_lost` row says) so that an End that comes later sends only stops. The server sees only what the engine puts in the status; a stop the engine gave up without a notice is not seen. Built (simulators only): the night runner of the form (`POST /api/night/plan`, `night::run`) runs its End after an error too, by the same function (`night::end_area`) and with the same mount-fault exclusion; the phase says `failed` after the End has run, and a Stop by the person runs no End; the form's runner does not wait for Resume after a mount fault (only a plan run is a run that can be taken up again). Not built: *Park now* is a web control.
8. **Presets (Careful, Normal, Persistent)?** **Answered (owner, 2026-12-21): not in the first release.** One set of defaults, each row editable, and *Back to SkyCtl's defaults*. **Built/not built:** nothing to build.
9. **A "needs you" message: how long, and does it repeat?** **Answered (owner, 2026-12-21): it stays until read; one alert, and one more after 10 minutes if nobody has read it.** *Cost: a second alert at night.* This replaces the schedule of the review of 2026-12-20 (at once, 10 minutes, 30 minutes, then hourly) as the **default**; [unattended-nights.md](unattended-nights.md) and [notifications.md](notifications.md) now say so. A message that is read stops the repeat, as does an end of its cause. Whether the longer schedule stays as a setting is not decided. **Built/not built:** not built. There is no push service, no alert and no repeat in the code (`notifications.md` is a design); the message that stays until read is the status bar's today.
10. **May the box restart its own engine when a camera is stuck inside its driver during an unattended run?** **Answered (owner, 2026-12-21): not in the first release; the run goes to `wait`.** ADR 0052 stands. *Cost: a stuck driver costs the rest of the night.* **Built/not built:** no watchdog restart exists (as ADR 0052 says). The `camera_stalled` notice exists (`engine/inbox.rs`). Built for plan runs (`stallwatch.rs`, simulators only): after 120 s of `status.camera.stalled_s` the run goes to `wait`: nothing is moved and no End runs, the journal gets `recovery_wait` with `camera_stalled`, `status.run_recovery` says so (`run.recovery.camera_stalled`), Resume needs no confirmation, and tracking goes off at the flip limit. A stop that a driver stuck in a vendor call cannot honour is only taken when the engine's own call returns (the engine fails a camera stalled for twice its exposure plus ten seconds); only a real stuck camera can show how soon the run reaches the wait.

11. **When a plan run finds the mount not tracking (somebody or something switched it off), what does the computer do?** **Answered (owner, 2027-01-01): stop the run, as now.** The run ends as a mount fault and waits for a person; nothing switches tracking on again and nothing centres again by itself. *Cost: a night can be lost to a mount that a person switched off by mistake; the frames before it are kept.* **Built:** `night.rs` (`TrackingLost`, F14), `mountwatch.rs`. The alternative, "switch tracking on and centre once", is not built.

## What could not be verified

* Nothing here was run: every statement about the code was read from `main` at `265e3f16`, not reproduced. Findings F8 and F14 in particular are from reading.
* No safety source, no per-frame star numbers and no sequencer exist, so the rows `unsafe`, `sky_degraded` and every policy are design only.
* `engine/power.rs` was read only as far as its rules' description; the battery row follows its comments.
* Whether the temperature of each frame is written to its file was not checked.
* The research notes are local files; where this file follows them it says so, and the tracked design wins where they differ.
* Every number not cited to a file is a proposal to be tuned in the field.

## Owner's decision of 2026-12-21: a per-step "If it fails"

The plan gets a per-step **If it fails** policy (the owner accepted it in chat on 2026-12-21). It is the "step" scope of the four scopes in section 1: a plan schema change owned by lane L2 (`crates/server/src/plandoc.rs`), and the Inspector's *If it fails* ([plan-workspace.md](plan-workspace.md)) stays *Coming soon* until the field is in the plan document.
