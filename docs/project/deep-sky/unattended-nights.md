# Unattended nights: safe, and no night lost to a wait

A review, **decided by the owner on 2026-12-20** (every answer as recommended; see *Decisions* at the end). Nothing here is built. It reviews every place where a deep-sky run waits for a person, in [persistent-run.md](persistent-run.md), [persistent-run-testing.md](persistent-run-testing.md), [ADR 0080](../../adr/0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md), [error-handling.md](error-handling.md) and the run rules of [sequencer.md](sequencer.md#run-rules-owners-decisions-2026-12-17), and says what the box may do by itself instead. The decisions are summed up in ADR 0080's *Amendment* (the ADR stays Proposed until the owner merges it); how alerts reach the phone is in [notifications.md](notifications.md).

The owner's direction of 2026-12-20:

> The goal should be to be safe, but also not to lose a night waiting for a reply.

## What changes, in one paragraph

The design before this review is safe and patient: after a power cut, or after a fault, the run **waits for Resume, with no countdown and no deadline**. The owner is often away at night, and in a field the box's internet is often the owner's own phone, so a "needs you" message may never arrive and the night is lost to a silent wait. This review keeps every safety rule and adds three things: **(1) every wait has a deadline and a fallback**, and the fallbacks the box takes by default never move the mount; **(2) the owner may pre-authorise, at Start, the moves the box may repeat by itself to get back to the plan** (the plan's own targets only, through the server's Go to with all its guards, after the pointing is proven by a plate solve, a few times a night at most); **(3) a wait the box chose (an error policy's `wait`) is a hold with a deadline, not a person's pause.** With nothing pre-authorised the box behaves as decided on 2026-12-17 and 2026-12-20, except that it no longer waits silently: it keeps imaging whatever it can without a move, and ends the night safely at its end.

## Principles

1. **Safety rules do not bend.** The Sun guard, the horizon and the mount limits ([ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md), `crates/server/src/mountlimits.rs`), ADR 0030 (nothing is sent to a mount that moves by something else), a person's Stop and Pause, the cooler only to the plan's target, raw data never deleted: none of them is changed by a deadline or by a pre-authorisation.
2. **No wait without a deadline.** Every wait point below has a deadline and a fallback. The last deadline of all is the night's end, where the End area runs ([error-handling.md](error-handling.md#3-the-default-end-of-a-night)).
3. **Fallbacks are ordered from "most of the night" to "end safely"**: keep exposing the current target where it is; go to the next target that needs no move the box is not allowed; keep the camera ready (cooled) and the mount stopped; end the night safely. Ending is the last choice, not the first.
4. **A move the person did not allow is never a fallback.** With nothing pre-authorised, no fallback moves the mount, the rotator or a cover's arm. Stops (tracking off, a stop of our own move) are always allowed: a stop is not a move.
5. **A pre-authorised move is the plan's own, proven first, and counted.** The box checks the hard limits every time, proves where the mount points before it moves it, and does it a limited number of times a night.
6. **A person's decision outranks the box's.** A person's Stop and Pause stay; a hold that the box chose is not a pause and ends at its deadline.
7. **The box tells, and escalates, but never depends on being heard.** Messages go out at once and again on a schedule; the fallback happens whether or not anyone read them ([ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md)).

## Every wait point, reviewed

Columns: the wait as today's design has it; what the box may do **by itself** (always, nothing pre-authorised); what it may do **when pre-authorised**; what **stays a person's decision** and why; the **deadline and fallback**; the **message** (severity of [error-handling.md](error-handling.md#2-the-catalogue-of-failure-classes)). "PA" is pre-authorisation (next section). Times are proposals.

| # | Wait point today | By itself, always | When pre-authorised | Stays human, and why | Deadline and fallback | Message |
|---|---|---|---|---|---|---|
| W1 | After a restart or power cut the mount must move: wait for Resume, no countdown (README item 5; persistent-run (b) 4) | the prologue's checks; cool the camera; stop our own move left running; tracking off at the flip limit; put back the wheel and the focuser. If the mount kept tracking and a solve shows the target in the field: carry on (already the rule) | the recovery chain below: prove the pointing, Go to the plan's current target (or the next one whose constraints hold), centre, carry on. After a grace of 3 minutes (decision 2) | a mount whose reported position the solve contradicts, or that reports home or parked unexpectedly (it may have lost its position: a Go to computed from a wrong position can swing into the pier); a clock that cannot be trusted | **PA**: after the grace, the chain; if the chain fails, as without PA. **No PA**: no deadline for the move itself; the camera stays ready; at the night's end the End area runs without its moving steps | *needs you* at once: "Power came back at 02:41. M42 needs a Go to: waiting for you" or, with PA, "... going back to M42 at 02:44 unless you say Wait" |
| W2 | Resume lists the moves and asks first (decision 7) | unchanged for a person | the same list is the content of the PA's journal line and of the message | the person's own Resume still asks | none (a person is there) | the list |
| W3 | A clock that cannot be trusted: wait and refuse moves (decision 8) | keep exposing the current target **if** tracking holds and a solve confirms it (no time is needed to keep looking where it looks); frames tagged `clock_untrusted` with the box's time since boot, so the right times can be written into the run journal once the clock is known (never into the raw files); dawn noticed by the sky's brightness (3 frames whose background rises past a limit) | **nothing more**: a Go to needs the right time for the Sun guard and the horizon | setting the clock: an Admin's *Use this device's time* (decision 8), a time server, or a clock the box can trust | none for moves; the run carries on looking where it looks, and ends at the brightness dawn, without moving steps | *needs you*, one alert and one more after 10 minutes |
| W4 | Tracking off at the flip limit while the run waits (decision 5) | the same: it is a stop | if the pointing was proven after the interruption (W1's chain passed, or the mount never lost power and the solve agrees), the plan's own flip as [ADR 0077](../../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md) does it in a normal run | a flip with the side of the pier unknown ([ADR 0037](../../adr/0037-guiding-calibration-keeps-its-pier-side.md)) | **PA**: flip, then go on. **No PA**: tracking off at the limit; then W5 | "Tracking stopped at the flip limit: the run waits" |
| W5 | Nothing can be imaged without a move (tracking off, target set, flip not allowed) | nothing moves; the camera stays cooled; **darks** for the plan's exposures and gains are taken **only if a cover is already closed** (the cover's arm is a move, decision 1) | the next target of the plan whose constraints hold (W1's chain) | the same as W1 | **No PA**: at the night's end, End without moving steps; *Park now* offered. **PA**: the chain at once | *needs you*, one alert and one more after 10 minutes |
| W6 | A paused run stays paused after a restart (decision 9) | unchanged for a person's Pause | none | a person's Pause is a decision | Pause offers *Pause until* (decision 7): a time, or "until I resume"; a timed pause resumes by itself as the same person's decision. The run's night still ends | "Paused by you at 23:05" |
| W7 | An error policy's `wait` outcome (error-handling principle 4) | it is a **hold**, not a pause: the run's own decision, with its class | as the class allows (table below) | depends on the class | every hold has a deadline (default 20 minutes, per class); then the class's **fallback outcome** (`skip_target` or `continue`, never `abort`) | *needs you* |
| W8 | The mount-fault rule: a mount that did not do what it was told gets only stops until a person has looked (error-handling question 3) | stops; tracking off; cool camera; non-moving End steps at the night's end | nothing: no exception, even when pre-authorised (decision 9) | a mount that disobeyed is the real hazard: a second automatic move after a disobedient one could hit the pier | the night's end (End without moving steps) | *needs you*, one alert and one more after 10 minutes |
| W9 | `tracking_off` that the run did not cause: wait (error-handling) | the frame is given up; nothing moves | "switch tracking on and centre again, once" (error-handling's explicit choice) becomes part of PA | something outside switched it off (a hand controller, a person, the mount's limit) | **PA**: after the grace, once. **No PA**: W5 | *needs you* |
| W10 | `mount_moving_not_ours`: wait (ADR 0030) | nothing is sent, ever | nothing | someone or something else drives the mount | the night's end | *needs you* |
| W11 | After an unsafe period, unpark and go back? (error-handling question 4) | the park was the run's own; nothing moves while unsafe | **on by default** (owner, 2026-12-21; a person can switch it off): unpark and the chain of W1 once it has been safe for the debounce time (the run parked it itself, so the position is known) | a safety source that keeps flapping: after 3 unsafe periods in an hour, stay parked | **PA**: as said. **No PA**: stay parked; End at the night's end (the mount is already parked) | "Safe again: going back to M42" |
| W12 | `drive_read_only`, `drive_gone`: wait for the same drive (error-handling) | wait, while the night lasts | **opt-in**: after 10 minutes, record to the box's own disk in a folder of its own for this night (decision 8: a switch, off by default) | one drive's recordings are never split over two folders; the box's disk may be small or be the system's card | the night's end | *needs you* |
| W13 | `camera_stalled`: wait (error-handling) | wait; nothing else can be done from inside | none (a restart of the engine is error-handling question 10) | a person must unplug it | the night's end | *needs you*, one alert and one more after 10 minutes |
| W14 | The End area's moving steps after an interruption that lasted until daylight: listed, *Park now* offered (persistent-run (c)) | tracking off (a stop) | park, if the mount never lost power (its position is the one it tracked) and the park is the plan's own; never with a mount whose position is unproven, because no solve is possible in daylight | a park from an unproven position | the End without moving steps; the mount stays where it stopped | "The night ended while the power was off. The mount was NOT parked" |
| W15 | `goto_refused` and limits: never tried again, `skip_target` | unchanged (a refusal is a decision, error-handling principle 7) | unchanged | the server's refusal | none | warning |

The other waits of error-handling.md (`camera_dropped`, `cooler_not_at_target`, `solve_failed`, `centre_failed`, `autofocus_failed`, `wheel_failed`, `guide_*`) already end in `continue`, `skip_block` or `skip_target` with attempts and delays: they never wait silently and need no change.

## Pre-authorisation

### The model

At Start (and as a saved default in Settings, Sequencer defaults), the person chooses what the box may do by itself **if the night is interrupted while nobody answers**:

| Choice | What the box may do by itself | Default |
|---|---|---|
| **Wait for me** | nothing that moves the mount, the rotator or a cover's arm. Every deadline falls back to imaging without a move, then the safe end | **yes**: this is the safe default, and today's rule |
| **Go back to the plan** | the recovery chain below, for the plan's own targets, inside the hard limits, at most N times a night | no |

Under *Go back to the plan*, three switches, all on when it is chosen: *Flip when due* (W4), *Unpark after an unsafe period* (W11), *Switch tracking back on once* (W9). **Exception, decided by the owner on 2026-12-21:** *Unpark after an unsafe period* is on **by default for every run**, also under *Wait for me*, because the park was the run's own and the position is known; the person can switch it off (here, in Settings, Sequencer defaults, or in the Start sheet). Everything else under *Go back to the plan* stays opt-in. No safety source exists yet, so nothing of this is built. And one off by default: *Use the box's own disk if the capture drive is gone* (W12).

It is chosen **for this run**: the Start sheet shows it every time, with the saved default selected, so the choice is seen on the night it applies. The run journal records it with who started the run (`preauth` line, the actor). It cannot be raised while the run goes; it can be lowered at any time (to *Wait for me*), and that applies at once.

### The hard limits

Checked by the box before **each** automatic move; a failed check means no move, and the run takes the fallback with the reason in words. The person cannot loosen the fixed ones.

| Limit | Value (decision 3) | Fixed? |
|---|---|---|
| Targets | only the run's own targets and their coordinates, from the frozen document; never a coordinate typed during the night | fixed |
| How it moves | the server's own Go to by id ([ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md)): the Sun guard, the horizon, the optical setup's forbidden positions, the mount's limits. No override, no ticket, never `allow_unsynced_clock` | fixed |
| The clock | trusted: a time server, or a real-time clock that kept the time through the power cut (a Pi 5 with its clock battery, decision 5) and agrees with the last *seen alive*, persistent-run (b) 3 | fixed |
| Distance from the Sun | the server's guard, and at least 30 degrees for an automatic move | the margin may be raised, never lowered below the server's |
| Altitude | the target's own minimum, and at least 20 degrees for an automatic move | may be raised |
| Slew distance | at most 120 degrees from the proven position | may be lowered |
| The mount, before the move | the link answers; not moving; its reported position agrees with a plate solve of where it points (within 1 degree); not at home or parked unless the run parked it itself (W11) | fixed |
| The mount, after the move | tracking on at the plan's rate; a solve within the plan's centring tolerance after the centring rounds | fixed (the tolerance is the plan's) |
| Count | at most 3 automatic recoveries a night (each chain is one) | may be lowered |
| Grace | the box announces the move and waits a short time first, so a person who is there can say *Wait* on any screen (decision 2) | 3 minutes by default; 0 to 30 |
| Boot loop | the guard of 3 resumes with no frame accepted still applies | fixed |

### The chain after a power cut at 2 a.m., checked step by step

The rig lost power at 02:00 and it came back at 02:40. The mount may have lost tracking and its clock; the sky has turned by ten degrees.

1. **02:40:30, the box is up.** The prologue (persistent-run (b)): cause `power_cut`; no move of ours to stop; the camera opens and starts cooling to the run's target; the wheel and the focuser are put back.
2. **The clock.** If the box has no time server and no clock it can trust, the chain stops here: W3. *This is the most likely place for a field night to fail*: a Pi without a clock battery and without internet starts behind the real time. The fix is hardware: the manual recommends the Pi 5's clock battery for unattended nights, and the box trusts that clock after a power cut (decision 5).
3. **The mount.** The link answers; ADR 0023 sends the site and time when the mount lost them (the HAE69C at 2017), which moves nothing. Tracking is off (it lost power).
4. **Where does it really point?** One exposure where it is, and a plate solve near the mount's reported position, then a blind solve if that fails. Nothing has moved yet.
   * The solve agrees with the mount within 1 degree: the position is **proven**.
   * The solve disagrees, or the mount says it is at home or parked though the journal says it was imaging: the mount's belief is wrong. **No automatic move.** A sync to the solve would be a guess at the side of the pier ([ADR 0037](../../adr/0037-guiding-calibration-keeps-its-pier-side.md)): W1 *stays human* (decision 4).
   * The solve fails (cloud, dew, trees): retried at 1, 2, 5 and then every 10 minutes, at the doubled exposure as in [error-handling.md](error-handling.md) (`solve_failed`). Nothing moves until it passes. At the night's end, End without moving steps.
5. **The grace.** "Going back to M42 at 02:44 unless you say Wait" is sent (W1).
6. **The Go to.** The server's Go to by id, all its guards, the hard limits above. A refusal skips the target (W15) and the next one is tried by the same chain.
7. **Centre.** The plan's centring rounds; a solve that fails here follows `solve_failed` (it goes on at the Go to's aim, tagged `pointing_unverified`, as ADR 0077 does after a flip): the pointing was proven at step 4, so the Go to's aim is trusted as much as in a normal run.
8. **Go on.** Guiding (when built), then the next frame. The interrupted frame is not counted. The count of automatic recoveries goes up by one.

Expected cost: the outage, plus the boot (about a minute, to measure), the cooler (minutes), two solves and a Go to (a few minutes): the rest of the night is kept.

## Holds are not pauses

| | A person's Pause | A hold the box chose (`wait` of a policy) |
|---|---|---|
| Who | a person (the route, with its actor) | the run, with the failure class |
| After a restart | stays paused (decision 9) | stays held, with the time left of its deadline |
| Deadline | none, or the time of *Pause until* (decision 7) | per class (default 20 minutes, decision 10) |
| At the deadline | nothing | the class's fallback outcome |
| In the journal | `paused` with the actor | `waiting` with the class, the deadline and the fallback |
| On screen | "Paused by you" | "Waiting for you until 02:30, then M33" |

## Messages that reach the owner

* **The honest limit.** In a field the box's internet is often the owner's phone hotspot; when the owner walks away with the phone, no message leaves the box. This is why the fallbacks must work with nobody told. The status bar, the Glance card and the journal's *While you were away* ([ADR 0054](../../adr/0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md)) show everything when someone looks.
* **Channels.** One push service chosen in Settings, Notifications (decision 11; *Coming soon* in [panels.md](panels.md)). The options, the default (ntfy) and the alternative (Pushover), where the secret is kept and what happens with no internet: [notifications.md](notifications.md).
* **Repeats** of a *needs you* that nobody reads (error-handling question 9, **decided by the owner on 2026-12-21**, which replaces the schedule of 2026-12-20): the message stays until read; **one alert at once and one more after 10 minutes**; and a deadline's fallback is still announced once when it is taken ("Nobody answered: going on with M33"). A message that is read stops the repeat. The earlier schedule (30 minutes, then every hour) is no longer the default; whether it stays as a setting is not decided. Not built: there is no push service in the code.

## The data model

In the sequence document (frozen at Start, [error-handling.md](error-handling.md#5-the-data-model)'s `resolved_defaults`):

```json
"unattended": {
  "recovery": "wait_for_me",
  "flip_when_due": true,
  "unpark_after_unsafe": true,
  "tracking_on_once": true,
  "box_disk_if_drive_gone": false,
  "grace_s": 180,
  "max_auto_recoveries": 3,
  "max_slew_deg": 120,
  "sun_margin_deg": 30,
  "min_alt_deg": 20,
  "hold_deadline_s": 1200
}
```

* `recovery` is `wait_for_me` or `go_back_to_plan`. The switches are read only with `go_back_to_plan`. Values outside the hard limits are refused by validation (a blocking error before Start).
* `hold_deadline_s` is the default deadline of a `wait`; a class's `on_error` may carry its own `deadline_s` and `fallback` (one of `continue`, `skip_block`, `skip_target`, `skip_to_end`).
* The box's saved default is a settings value of the same shape (Settings, Sequencer defaults).

New lines of the run journal ([persistent-run.md](persistent-run.md#the-run-journal-is-the-truth-the-snapshot-is-a-shortcut)):

| Kind | Says |
|---|---|
| `preauth` | the `unattended` values in force, who set them, and when they were lowered |
| `auto_recovery` | `started`, `pointing_proven` (the solve and the mount's position), `refused` (which limit, in words), `moved`, `centred`, `done`, `failed`; the count so far |
| `hold` | the class, the deadline (UTC), the fallback; `hold_ended` with `answered` or `deadline` |
| `escalation` | a message sent, its channel, its repeat number |
| `clock_fix` | when the clock became trusted: the offset to apply to the frames tagged `clock_untrusted` |

## On screen

* **Start sheet** (Run state's Start): one control, *If the night is interrupted and nobody answers*, with **Wait for me** and **Go back to the plan**, and a *Details* line listing the limits in words ("only this plan's targets; at least 30 degrees from the Sun; at most 3 times tonight; after a 3 minute warning"). The saved default is preselected. Keys under `run.unattended.*`.
* **Dry run** (`ds.dry_run`): a section "If the power is cut at 02:00" that walks the chain on the model night: what would be checked, where it would go, which targets would be skipped and why, and the same for *Wait for me* ("the night would end at 05:40 with 0 more frames").
* **Run state** (`ds.run_state`): a line "Unattended recovery: on, 3 left tonight" or "Waits for you"; during a hold, the deadline and the fallback; during the grace, *Wait* (a person's answer that turns this recovery into a wait for Resume).
* **Phone** (Glance card 1): the same line, *Wait* and *Resume*.

## Review of the owner's decisions of 2026-12-20

| Decision | Conflict with the new goal? | Adjustment (decided 2026-12-20) |
|---|---|---|
| 1. "Has to move" is the mount, the rotator and a cover's arm | no: it says what needs authority | keep. Pre-authorisation is how the person gives that authority in advance |
| 2. The window is the run's own night, with the boot-loop guard | no | keep |
| 3. An unrecorded complete frame counts | no | keep |
| 4. Re-cool by itself, also while waiting | no: it is what makes a late recovery quick | keep |
| 5. Tracking off at the flip limit while waiting | yes, it ends imaging that could have gone on | keep as the fallback; with *Flip when due* pre-authorised and a proven pointing, flip instead (W4) |
| 6. Stop our own move left running | no | keep |
| 7. Resume from a phone | no, but a phone may not be reachable | keep; add the grace's *Wait* on the phone |
| 8. Doubtful clock: wait and refuse moves | partly: the whole night may be lost to a clock | keep the refusal of moves (the Sun guard needs the time); add W3's imaging without a move and the dawn by sky brightness (decision 6); the manual recommends the clock battery (decision 5) |
| 9. A paused run stays paused | no, for a person's pause | keep; a box's hold is not a pause (table above); offer *Pause until* (decision 7) |
| 10. Stopgap for the night-step retake | no | keep |
| 11. A failing box disk is an error of the run | no | keep; the deep-sky default (keep exposing, say once) was confirmed the same day |
| README item 5: "if the mount must move it waits for Resume (no countdown)" | yes | keep it as the default (*Wait for me*). Only a person's pre-authorisation replaces it, and then with a grace that is announced rather than a countdown on a screen |
| error-handling question 3 (mount-fault rule) | yes, it can lose a night | keep it fixed, with no exception (decision 9) |
| error-handling question 4 (unpark after unsafe by default) | it would be an automatic move with nothing pre-authorised | this review made it part of the pre-authorisation (W11); **the owner then answered on 2026-12-21: yes, by default**, a switch that is on unless turned off (W11 and the model above) |

## The tests

The notification tests are in [notifications.md](notifications.md#tests).

Extends [persistent-run-testing.md](persistent-run-testing.md) (the `SimRig`, `PowerCut`, crash points) and [error-handling.md](error-handling.md#6-the-test-plan) (`SimFaults`). Every deadline is read from a **clock the test controls** (the run's clock is injected; a deadline is a time on it), so a test that checks a 20-minute deadline moves the clock and waits for the condition, never sleeps.

* **Crash points of the chain**: CP25 after the pointing is proven and before the Go to; CP26 during the automatic Go to; CP27 during the centring rounds; CP28 during the grace; CP29 while a hold's deadline runs. After each: the count of automatic recoveries is not handed back, the chain starts again from step 4, and no Go to is sent before a new proof.
* **Faults for the chain**: a mount that comes back believing it is at home (`PowerCut` option `loses_position`): no move, W1 stays human; a solve that disagrees by 3 degrees: no move; solves that fail N times then pass (cloud): the retry schedule, then the move; the server refusing the Go to (Sun, horizon): the next target; a slew longer than the limit: refused with its reason; the fourth recovery of a night: refused.
* **Deadlines**: each W row with a deadline, with the clock moved past it: the fallback taken, the journal's `hold_ended deadline`, the alert lines at 0 and 10 minutes.
* **The default stays safe**: property test: for any generated run with `recovery: wait_for_me` and any sequence of faults and power cuts, the mount, the rotator and a cover's arm receive no command but stops after an interruption or a hold.
* **Pre-authorised moves stay inside the limits**: property test: for any generated run with `go_back_to_plan`, every automatic Go to is by id to a target of the frozen document, after a `pointing_proven` line, with a trusted clock, at most `max_auto_recoveries` times.
* **A night of power cuts** (`scripts/sim/power-cut-night.sh`) runs twice per seed, once per choice. Expected: with *Wait for me* and the mount losing power, the frames after the first cut are those a person's Resume would allow (the script presses nothing); with *Go back to the plan*, at least 90 percent of the frames the plan could take after each power came back (the time of the chain is the loss). The script prints both numbers, so "how much of the night is saved" is measured, not claimed.
* **Browser**: the Start sheet's control and its default; the Dry run's "If the power is cut" section; the grace's *Wait* on a phone; a hold's deadline in Run state.

### Hardware-checklist rows

* Each mount after a power cut **while pointing at a target**: does it report the position it had, a home position, or nothing; does a solve agree. This decides how often step 4 of the chain can pass (a ZWO AM5 and AM3, the HAE69C, CEM70, OnStep).
* The time from power back to the first frame on the owner's rig: boot, the cooler to its target, the solves, the Go to.
* A Pi 5 with its clock battery: the time it has after an hour without power and without internet.
* A blind solve at the focal length in use, on a real sky, and how long it takes on the Pi.
* A message from the box to a phone that is away, over each channel that is built.

## Decisions (owner, 2026-12-20)

The owner answered the eleven questions of this review on 2026-12-20, each as recommended. They are written into the sections above; here with their reasons.

1. **Both choices at Start, every time; *Wait for me* is the default** (and the owner's saved default). The choice is seen on the night it applies; the safe behaviour needs no setting.
2. **The grace before an automatic recovery is 3 minutes**, announced, with *Wait* on every screen (the phone included). A person who is there can stop it; a person who is away loses only 3 minutes.
3. **The hard limits**: at most 3 automatic recoveries a night, a slew of at most 120 degrees, at least 30 degrees from the Sun, at least 20 degrees of altitude, and the pointing proven by a solve within 1 degree of the mount's own position. Each is checked before every automatic move.
4. **A mount whose position the solve contradicts is never moved automatically**, whatever was pre-authorised. A sync to the solve would guess the side of the pier, and a Go to from a wrong position can swing into the pier.
5. **The Pi 5's clock battery is recommended in the manual for unattended nights, and that clock is trusted after a power cut when it is present** (and agrees with the last *seen alive*). Without it, a box with no internet cannot be trusted with a move.
6. **When the clock cannot be trusted, dawn is noticed from the sky getting brighter** (3 frames whose background rises past a limit), so the night ends safely without the time.
7. **Pause offers *Pause until a time*.** It is still the person's own Pause; it resumes by itself at the time they chose, so a forgotten pause cannot cost a whole night.
8. **Recording to the box's own disk when the capture drive is gone is a pre-authorised switch, off by default** (a folder of its own for that night, never mixed with the drive's folder, stopping at the box disk's reserve).
9. **The mount-fault rule has no exception**: a mount that did not do what it was told gets only stops until a person has looked, and never parks by itself.
10. **A hold lasts 20 minutes by default**, then the error's fallback outcome takes over.
11. **Alerts go through one push service chosen in Settings, Notifications.** The research is in [notifications.md](notifications.md): ntfy by default (confirmed), Pushover as the alternative.

### Confirmed later the same day

* **ntfy is the default push service**, Pushover the alternative ([notifications.md](notifications.md)).
* **The deep-sky default for a box disk that fails**: keep exposing, retry, and say once that the run can no longer be resumed; settable per run; planetary and solar stop ([persistent-run.md](persistent-run.md#confirmed-later-the-same-day)).

## What could not be verified

* Nothing here was run. Every statement about the code is from reading `main` at `c1ffc580`.
* What a mount reports after a power cut while pointing at a target, and whether a Pi's clock battery keeps the time, are not known for any device here: they are the hardware rows above.
* The 90 percent of the night-of-power-cuts test is a target to measure on the simulators, not a measured number.
* The notification services were researched from their public documentation only, not tried ([notifications.md](notifications.md)).
