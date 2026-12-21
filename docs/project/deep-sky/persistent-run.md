# A run that survives a power cut

The design of how a deep-sky run (a sequence that is running) is kept on the box's own disk, what the box checks when it comes back, and when it carries on by itself. **Nothing here is built.** The decision the owner approves is [ADR 0080](../../adr/0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md); the tests and the simulators that prove it are in [persistent-run-testing.md](persistent-run-testing.md). The owner's decisions of 2026-12-20 are at the end.

Why it matters: NINA does not resume a sequence after a crash or a power cut (its own requests for it are open: an autosave and resume, a save on a UPS alarm). Its saved sequences keep loop counts and per-target exposure counts, and everything else starts from the top. A box in a field on a battery loses power more often than a desktop PC in an observatory. A run that comes back by itself, or that waits for one tap and says exactly what will move, is one of the things that should set SkyCtl apart.

The owner's rule, recorded on 2026-12-17 ([README](README.md) item 5, [sequencer.md](sequencer.md#run-rules-owners-decisions-2026-12-17)), is the frame of everything below and is not changed here:

> After a restart or power cut the run carries on by itself only if nothing has to move; if the mount must move it waits for Resume (no countdown). The interrupted frame is not counted.

## What exists today, and what it does with a night

Read from the code on `main` (2026-12-20); tested on simulators only.

* **ADR 0034's plan file.** `crates/server/src/seqplan.rs` keeps one recording (bursts or lanes) in `sequence.plan` next to the settings file. It is written with `skyctl_access::store::write_durable` (a temp file that is synced, a rename, then the folder synced: `crates/access/src/store.rs`), at each burst start and every 30 s while it records (`engine/plan.rs`, `begin_plan`, `plan_burst_started`, `touch_plan`). After a restart the engine resumes it if it was alive less than 15 minutes ago (a setting, 1 to 240) and was resumed fewer than 6 times in the last hour (`Plan::refusal`), after a 10 s countdown (`step_seq_resume`). A file that cannot be read is **deleted** (`seqplan::load`). Nothing in it moves the mount.
* **The night plan runner.** `crates/server/src/night.rs` runs the steps of a filter plan (several filters, rounds, dawn, altitude and clock ends, the night flip, dither, autofocus, the cover) in the HTTP layer, one engine recording per step. Its header says it plainly: "A plan survives nothing". Its state lives in memory (`Night`).
* **Correction to the brief:** a running recording already uses `write_durable` (through `seqplan::save`); what does not is everything else of a night: the runner's position, its counts, its flip and dither state.
* **FITS frames** are written straight to their final name with no sync (`crates/capture/src/fits.rs`, `write_fits`: `File::create`, `write_all`, `flush`). A power cut during the write leaves a short file with a good name. A SER file is synced when it is closed (`crates/capture/src/ser.rs`).
* **The journal is not a record of the run.** `events.jsonl` is on the capture drive and its writer drops a line when its queue is full ([ADR 0054](../../adr/0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md), "The disk is not an audit log"). The ring in memory is lost with the process.
* **How a restart is told from a reboot** already exists for the cooler: `engine/cooler_restore.rs` writes `cooler_stopped {at, boot}` when the engine shuts down and compares the boot id (`/proc/sys/kernel/random/boot_id`) at the next start (`is_service_restart`).
* **The clock.** `crates/server/src/power.rs` asks `timedatectl` whether the clock is synchronised. A Go to refuses an unsynchronised clock unless the request says `allow_unsynced_clock` (`crates/server/src/gotoapi.rs`). The HAE69C restarts at 2017-01-01 ([ADR 0023](../../adr/0023-mount-site-and-time-sync.md)).

### Two risks in the code as it is

1. **After a restart, a night step is resumed as a bare recording, from its first frame.** Each step of the night runner is one `CaptureBursts` with no interval and no burst count (`night.rs`, `take`). To the engine that is a "single take" (`Plan::is_single`), and a single take is "taken again as a whole" (`Plan::next_burst`). So a restart within 15 minutes, with the camera back, starts the whole step again: a 30 x 300 s step cut at frame 29 takes 30 more frames (the 29 already written stay, so the step is counted twice). None of the night's rules come with it: the runner is gone, so no dawn end, no altitude end, no flip, no dither, no autofocus, and the steps after it are never started. The engine's resume waits for tracking only for the Sun tracker (`resume_after_drop`, `load_resume`: a real camera and a solar tracking mode), so it does not check that the mount still tracks the target. The switch "Resume an interrupted sequence by itself" is on by default (`engine/boot.rs`, `load_seq_setting`). Read from the code, not reproduced.
2. **A move we started can outlive us.** A dither is a pad move held by a lease ([ADR 0077](../../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md) item 5; `night.rs` sends `MountSlew` with `lease_ms`). The lease is kept by the engine ([ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md) item 2), so it ends with the process: ADR 0077's "the lease stops the axis if the server dies" holds for a lost page, not for a dead server. If the process dies (a crash, an out-of-memory kill, a power cut of the computer alone) during a pad move, the mount may go on moving at the pad's speed. After the restart the engine sees a mount that moves "with nothing of ours active" and, by [ADR 0030](../../adr/0030-confirm-our-own-stops-never-interfere.md), sends nothing. Whether a ZWO or iOptron pad move ends by itself without a stop is not known (the 3 s limit in AGENTS.md is for guide pulses, not for pad moves): a hardware-checklist item.

Both are fixed by the design below. The first gets a small stopgap fix now, before the sequencer exists (decision 10).

> **Changed by the owner's decisions of 2026-12-20 (ADR 0080, Amendment):** [unattended-nights.md](unattended-nights.md) reviews every wait below for the owner's direction "safe, but no night lost to a wait": each wait gets a deadline and a fallback that does not move, and the person may pre-authorise at Start the moves the box may repeat by itself to get back to the plan. Where the two differ, unattended-nights.md wins; with *Wait for me* (the default) this file holds as written.

## Words used here

* **Run**: one start of a sequence document, until it ends, is stopped, or is given up. It has an id (`run_...`).
* **Boundary**: the moment between two steps of a run (a frame accepted, a filter switched, a slew finished, a decision taken).
* **Interruption**: anything that ends the process or the computer without the run being stopped: a power cut, a crash, a service restart, a reboot.
* **Recovery**: what the box does at the next start when a run was interrupted. It begins with the **prologue** (checks, no moves) and ends in one of: *carry on*, *wait for Resume*, *ended*.
* **Move**: a motion of the mount, the rotator or a cover's arm (decision 1). The filter wheel, the focuser and the panel light are not moves here: the box puts them back by itself.

## (a) What is saved

### Where

On the box's own disk, in the state folder next to the settings file (`/var/lib/skyctl` in the package, `Storage::config_file`'s folder), never on the capture drive: the drive may be what failed, may come back late, or may come back read-only. One folder per run:

```
/var/lib/skyctl/runs/
  active                      the id of the run that is not finished (absent: none)
  run_01JF.../
    document.json             the sequence document as it was started, then as edited (each edit is a new revision)
    run.state                 a snapshot of the run (below), replaced whole
    run.journal               the run's own log: one line per thing that happened, appended, never rewritten
```

`active` and `run.state` are written with `write_durable`. A finished run's folder is kept (the Review and the session report read it) and the oldest are removed beyond 30 runs or 50 MB.

### The run journal is the truth, the snapshot is a shortcut

Every fact of the run is one line appended to `run.journal` and synced before the box acts on it. A line is `{"n": 812, "t": "<UTC>", "k": "<kind>", ...}` followed by a short checksum of the line. `n` grows by one. The state of a run is what the lines say, read in order; `run.state` is the same state written at a boundary with the `n` of the last line it includes, so recovery reads the snapshot and then only the lines after it. A run whose snapshot is lost or damaged is rebuilt from `document.json` and the whole journal. This makes the rule easy to test: the state after any prefix of the journal is well defined ([testing](persistent-run-testing.md#property-tests)).

Kinds of lines (the list grows with the sequencer, every kind is in the JSON Schema):

| Kind | Says |
|---|---|
| `run_started` | the document's revision, the box's boot id, the clock's verdict, the optics, the camera (driver and model, never a serial number), the capture drive's id |
| `node_started`, `node_ended` | a node's id, its result (`done`, `skipped` with the reason, `failed` with the error), attempts |
| `frame_accepted` | node, filter, exposure, gain, offset, binning, the file's path relative to the capture folder, its size, the frame's number in its node |
| `frame_not_counted` | the same, and why (`interrupted`, `rejected`, `write_failed`, `orphan`) |
| `motion_intent`, `motion_done` | before and after every move the box makes: kind (`goto`, `pad`, `flip`, `park`, `rotator`, `focuser`, `wheel`), axis, target, the lease's end; a `motion_intent` without its `motion_done` is a move that may still be running |
| `decision` | a trigger or a rule fired (flip, dither, autofocus, end at dawn, skip), with the reason in words (a key and parameters) |
| `trigger_memory` | what a trigger needs to remember across a restart: the frame count since the last dither and autofocus, the temperature and HFR of the last autofocus, the dither walk's place and seed |
| `flip` | `armed`, `started`, `turned_over`, `centred`, `done` or `failed`, with the hour angle at each; the pier side the box believes the mount is on |
| `cooler` | the target the run set and when the sensor reached it |
| `paused`, `resumed`, `stopped_by_user`, `ended` | the run's own state changes, with the actor (the session or device, never an address) |
| `edit` | a revision of the document: its number and what changed (edits apply at once, [sequencer.md](sequencer.md)) |
| `interrupted`, `recovery_check`, `recovery_decision` | what the next start found, checked and decided (below) |
| `suspended` | written by an orderly shutdown (a service stop, a package install, a reboot asked for): the boot id and the time |

### What the snapshot holds

`schema_version`, `run_id`, the document revision, `journal_n`, the state of the run (`running`, `paused`, `waiting_for_resume`, `ended`, `stopped`), and per node: its state, attempts, iterations of a loop, the frames accepted per filter plan line; the cursor (the node being run and, inside a target, the plan line); the trigger memory; the flip state; the cooler target; the last time the box was seen alive with the run; the resumes so far (time, cause, gap, whether a frame was accepted after it).

### When it is written, and what that costs

* A `run.journal` line is appended and synced (`fdatasync`) **before** the box acts on it when it is an intention (`motion_intent`, `node_started`, `stopped_by_user`), and **after** the fact when it is a result (`frame_accepted`, `node_ended`). Order for a frame: the frame's file is written to a temp name on the drive, synced, renamed to its final name; then the `frame_accepted` line is appended and synced. A frame is counted only when its line is on disk.
* `run.state` is replaced at each node boundary, at pause, before every move, and at most every 30 s otherwise (the "seen alive" time). Never more often than once a second.
* **Short frames**: below 10 s of exposure, `frame_accepted` lines are synced in groups (every 10 lines or 10 s, whichever comes first). A power cut then loses at most 10 s of the count; those frames are on the drive and are found by the orphan check below.
* **Cost.** A sync of one small file on a Pi's SD card or a USB disk is a few milliseconds and up to some tens of milliseconds on a slow card (to be measured, [testing](persistent-run-testing.md#what-only-real-hardware-can-show)). At one frame a minute that is nothing; at one a second, grouped, it is one sync in 10 s. The wear on an SD card is a few hundred small writes an hour. The FITS sync costs the drive's time to write the frame now rather than later; it happens on the writer thread, never on the camera's or the engine's.
* **Never half a file.** `write_durable` leaves the old file or the new one. A journal line that was half written (no line end, or a checksum that does not match) can only be the last one: it is dropped and the run is recovered from the line before. A bad line that is not the last means the file is damaged (below).
* **Versioning.** `schema_version` in `document.json` and `run.state`; every line has its kind; unknown kinds and unknown fields are kept, not dropped (the document's rule, [sequencer.md](sequencer.md#the-document-and-the-run)). A newer schema than the box knows is never resumed and never touched (f).

### Frames on the drive that the journal does not know

A power cut between a frame's rename and its journal line leaves a complete file the run did not count; a cut during the write leaves a temp file. At recovery the box lists the node's folder: a temp file is left as it is and logged (never deleted: raw data is the product, and it is not ours to judge); a final-named file with no line is an **orphan**. Decision 3: an orphan is counted when it reads back whole (its size matches its header, its header carries the run id and the node) and is logged `frame_accepted` with `adopted: true`; otherwise it is logged `frame_not_counted` with `orphan` and kept. The frame that was being exposed when the power went is never counted (the owner's rule).

## (b) The recovery prologue

It runs on the engine side at every start, before anything else of the run, whether or not a page is connected ([ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md)). It sends no move. Each check is a `recovery_check` line and a row in Run state.

### 1. What happened

| The last line of the journal | Boot id | Cause | Then |
|---|---|---|---|
| `stopped_by_user` or `ended` | any | not an interruption | nothing: the run is over, `active` is cleared |
| `paused` | any | interrupted while paused | the run stays **paused** (decision 9); no check moves anything |
| `suspended` | same | `service_restart` (a package install, a restart of the service) | prologue |
| `suspended` | different | `reboot` | prologue |
| anything else | same | `crash` (the process died: a panic, an out-of-memory kill) | prologue |
| anything else | different | `power_cut` (or a kernel crash or a watchdog: the box cannot tell them apart) | prologue |

A camera that drops while the process lives is not an interruption: the run's `reconnect` trigger handles it in place ([sequencer.md](sequencer.md), `nightnodes.rs` today). The gap is the time since the last *seen alive* (at most 30 s off) when the clock is trusted, and unknown when it is not.

### 2. Stop what we left moving

If the journal has a `motion_intent` with no `motion_done` and the mount reports it is moving, the move is ours: the box sends the stop of that kind (the same stop a person's Stop motion sends, confirmed as in [ADR 0030](../../adr/0030-confirm-our-own-stops-never-interfere.md)) and logs it. A mount that moves with no open intent of ours is left alone, as today (decision 6). This is the one thing the prologue sends to the mount, and it is a stop.

### 3. The checks

Each check is *passed*, *failed* (with the reason) or *not applicable*. None of them moves anything.

| Check | How | Passed when |
|---|---|---|
| **Clock** | `timedatectl` (as `power.rs`); the time is never before the run's last *seen alive*; the mount's clock where it keeps one (not the HAE69C, which restarts at 2017) | synchronised to a time server, or a real-time clock whose time is after the last *seen alive* and within 12 hours of it and agrees with a mount clock within 60 s where there is one. A computer that restores a saved time at boot (the Pi's `fake-hwclock`) starts *behind* the real time: without a time server its clock is not trusted |
| **Capture drive** | the drive of `run_started` (its id), mounted, writable, above the reserve (`Storage::ensure_ready`) | the same drive is back and writable. Another drive is never used by itself: the run waits |
| **Box disk** | the run folder can be written | a test write and sync succeeds |
| **Camera** | the camera of `run_started` (driver and model) opens and gives a picture | it does; its controls are put back from the plan line (exposure, gain, offset, binning, readout mode), as `reconnect_camera` does today (`nightnodes.rs`) |
| **Cooler** | the run's `cooler` line | not cooling in the run: not applicable. Cooling: see below |
| **Filter wheel** | read its position | readable; the slot the node needs is noted (it is turned by itself, decision 1) |
| **Focuser** | read its position, compare with the last `autofocus` or `move_focuser` line | readable; a difference is noted (a focuser that lost its count after a power cut reads 0 or its home) |
| **Rotator** | read its angle, compare with the node's | within 0.5 degree: passed; else it must move |
| **Mount link** | connected, answers reads | it does |
| **Mount clock and site** | [ADR 0023](../../adr/0023-mount-site-and-time-sync.md)'s verdict | matches. A mount that restarted (the HAE69C at 2017) gets the site and time sent by the existing once-after-connecting rule, which needs a synchronised box clock; sending them moves nothing |
| **Mount tracking** | the tracking flag | on, at the rate of the run |
| **Mount parked or at home** | park state, home flag | neither (a parked or homed mount must move to go back) |
| **Mount on target** | the mount's position against the node's coordinates (with the pointing offset of its side, [ADR 0047](../../adr/0047-learn-the-mounts-pointing-offset-per-pier-side.md)); then one exposure and a plate solve, which moves nothing | within the run's centring tolerance |
| **Pier side** | not readable ([ADR 0037](../../adr/0037-guiding-calibration-keeps-its-pier-side.md)); taken from the `flip` lines **only if** the mount kept tracking all the time (tracking on, on target, and its hour angle what continuous tracking from the last *seen alive* gives) | the side is known this way; otherwise it is unknown and a move is needed |
| **Sky** | with a trusted clock: the Sun's altitude against the plan's dawn limit; the target's altitude against its minimum and the custom horizon; the Moon rules; the meridian: how long until the flip point | the night is not over, the target is up, no flip falls within the next frame and its margin |
| **Guiding** | when the run guides (not in the first release, which may ship unguided): the calibration is for the side the mount is on | as [ADR 0037](../../adr/0037-guiding-calibration-keeps-its-pier-side.md); guiding is started again after the first frame check, which moves the mount only by guide pulses, as during the run |
| **Boot loop** | the resumes so far | fewer than 3 resumes in a row with no frame accepted after them (c) |

**The cooler** (the cooler rule was withdrawn on 2026-12-14: a plan may cool and warm, [ADR 0040](../../adr/0040-switch-the-cooler-off-at-once.md)). A camera that lost power has its cooler off and a warm sensor. If the run cooled, the prologue cools the camera again to the run's target, the way the run's own `cool_camera` step does (with the plan's own ramp when it has one), and waits until the sensor is within 1 degree of it for 60 s before a light frame (darks and flats must match the lights). This happens whether the run then carries on or waits for Resume, so the camera is ready when the person comes (decision 4). It is not the cooler-restore of ADR 0040's addendum, which stays as it is for a camera outside a run (a clean slate after a reboot). A QHY camera follows ADR 0055: nothing is written to its cooler that the run did not ask for. If the night is given up, the cooler is switched off (immediate, ADR 0040), because the run's End would have.

### 4. The decision per interrupted step

"Carry on" means: by itself, after the checks pass, with a short notice and no countdown. "Wait" means: the run is **waiting for Resume**; Run state lists what will move. In every row, a failed check of the clock, the drive, the camera or the boot loop turns *carry on* into *wait* (with that reason), and a sky check that says the night is over or the target is gone turns it into the next node or the end ((c)).

| Interrupted during | Carry on by itself when | Otherwise wait for Resume, because | What Resume does |
|---|---|---|---|
| `expose` (light) | tracking, on target (solve), not parked, no flip due, cooler ready | the mount must go back, centre or flip | `slew_center` to the target, then the next frame |
| `expose` (dark, bias; cover closed) | the camera and the cooler are back | (none: nothing moves) | |
| `flats` with a panel | the panel light is back on at its level (not a move) and the cover is closed | the cover's arm must move (decision 1) | close the cover, then flats |
| `flats` from the twilight sky (later) | never | the sky's light changed during the gap; it needs the mount | start the flats again from the first |
| `switch_filter` | always: the wheel turns by itself (decision 1); the step is done again (it is idempotent) | | |
| `slew`, `slew_center` | never (the mount stopped somewhere on its way) | the mount must move | the whole step again |
| `solve_sync` | the mount tracks and is not parked: the solve moves nothing | the mount stopped tracking | the step again |
| `rotate` | never | the rotator must move | the step again |
| `autofocus` | the mount is on target: the whole autofocus again, the focuser moving by itself (decision 1; its half-done sweep is not used) | the mount must move first | autofocus from its start |
| `move_focuser` | as `autofocus` | as `autofocus` | the move again (to an absolute position, so it is idempotent) |
| `dither` | the move was stopped in step 2 and the mount is still on target within the dither radius | the mount is off target | `slew_center`, then a new dither place |
| meridian flip | never: the side is not known | the mount must move | the flip from its start (Go to by id, settle, centre), as [ADR 0077](../../adr/0077-the-night-flips-ends-and-dithers-by-rules-the-runner-keeps-between-frames.md) |
| `wait_until`, `wait_for` | always: the wait is evaluated again with the time now | | |
| `cool_camera`, `warm_camera` | always (not a move); warming is done again from the sensor's temperature now | | |
| `park`, `unpark`, `home` | never | the mount must move | the step again; for `park` at the end of a night that is over, Run state offers *Park now* |
| `start_guiding` | the mount is on target | as the step it belongs to | the step again |
| `notify`, `annotation`, `save_checkpoint` | always; a `notify` that was sent is not sent twice (its line says so) | | |
| End area (after the targets) | its steps that do not move | the moving ones (park, home, cover) | those steps |

**After a carry-on**, the run is what it was before the cut: its own triggers (dither, autofocus, the flip) run as the user wrote them, unattended, as they did before the power went. They start only after the first frame is accepted, so a run that cannot take a frame does not start moving things.

**The meridian during the gap.** A mount that kept power and kept tracking may have passed the flip point while the box was down. If the journal says the flip was not done, the mount is past its flip point and the side is known from (3), the flip is needed: that is a move, so the run waits. A mount that is close to its limit while the run waits gets its tracking switched off at the flip limit (a stop, not a move; decision 5), so it does not track into the pier while nobody is there.

## (c) The time window

ADR 0034's 15 minutes and 6 resumes an hour are for the Sun, where a recording is minutes long and a person is near. They do not fit a night: a power cut at 2:00 and power back at 2:40 must not lose the rest of the night.

**Decision 2: a run may be recovered while its night lasts.** The night is the run's own: from `run_started` until the first of the plan's ends (dawn at the plan's Sun limit, its end time, the last target's window), computed again with the time now. There is no limit in minutes. What protects against a box that restarts in a loop is the **boot-loop guard**: a resume counts as good only once a frame is accepted after it; after 3 resumes in a row that are not good, the run is given up with a notice that says so (look at the power supply, the camera, the drive).

At recovery, with a trusted clock:

* **The night has ended** (the Sun is above the plan's limit, or its end time passed): the run is `ended` with the reason `interrupted_until_dawn`. The End area's steps that do not move run (cooler off, notify); the moving ones (park, home, cover) are listed in Run state as not done, with *Park now*. Nothing moves by itself in daylight.
* **The target has set, or its window has passed, or the Moon rule now fails**: the node is skipped with the reason (as the run would have done), and the next node whose constraints hold is chosen. Going to it is a move: the run waits for Resume, and Run state says "M31 has set; Resume goes to M33".
* **The target is up but a flip falls within the next frame and its margin**: wait (the flip is a move).
* **Nothing is left**: as *the night has ended*.

Without a trusted clock none of this can be computed: the run waits for Resume, and Resume needs the clock first (decision 8).

A run from an earlier night is never resumed: once its night has ended it is `ended`, whatever happens next.

## (d) What the person sees

Run state (`ds.run_state`) carries the recovery; nothing else is added to the screen. The words below are English examples; each is a key (`run.recovery.*` in the page's catalog, `notice.run_*` in `crates/server/data/messages.en.json`, [ADR 0053](../../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)) with named parameters.

* **Checking** (`run.recovery.checking`): "The box restarted at {time} after a {cause}. Checking before going on." The checks as a list, each passed, failed or waiting, with its words.
* **Carrying on** (`notice.run_carried_on`): one status-bar message: "{target}: carried on after a {cause} of {gap}. Frame {n} of {total} ({filter}). The frame that was being exposed was not counted." No countdown, no chip (the owner's rule).
* **Waiting for Resume** (`run.recovery.waiting`): the headline "Waiting for you: the mount must move." and the list of what Resume will do, in order, in words: "Go to M31 and centre", "Turn the rotator to 92 degrees", "Meridian flip". The buttons: **Resume** (asks first, with the same list), **End the night** (the End area, its moves asked for one by one), and the rescue set as always (Stop motion first, [shell.md](shell.md)). There is no countdown. The cooler's progress shows here when it is still cooling.
* **Waiting for something** (`run.recovery.waiting_for`): "Waiting for the capture drive", "Waiting for the camera", "Waiting for the sensor to reach -10 degrees (now 4)". These go on by themselves when they are met, unless a move is also needed.
* **Given up** (`notice.run_recovery_given_up`): one notice that stays until read: why, and what is kept ("23 frames of M31 are on the drive").
* **A phone** shows the same headline on Glance card 1, and **Resume** with its list (decision 7). A phone that opens after the event sees the journal's "While you were away" ([ADR 0054](../../adr/0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md)) with the interruption, the checks and the decision.
* The Sequence tree marks the node that was interrupted and the frame that was not counted; the Decision log lists every `recovery_*` line in words.

A notification channel (Settings, Notifications, *Coming soon*) would send "The run waits for you" when it exists; nothing here depends on it.

## (e) Events, the journal and the audit

* Every `recovery_check` and `recovery_decision` line of the run journal is also an engine event (`run_interrupted`, `run_recovery_check`, `run_carried_on`, `run_waiting_for_resume`, `run_resumed`, `run_recovery_given_up`, `run_frame_not_counted`, `run_orphan_adopted`, `run_left_motion_stopped`, `run_state_write_failed`), so the journal, `events.jsonl` and `GET /api/events` carry them ([ADR 0054](../../adr/0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md)). The run journal is the record that cannot drop a line; the engine journal is the view of it.
* `run_interrupted` carries `cause`, `gap_s` (or null) and `clock` (`synced`, `rtc`, `untrusted`). No coordinates of the site and no serial numbers (ADR 0054's privacy rule).
* **Resume** and **End the night** are requests with the `moves` tag: the audit log ([ADR 0067](../../adr/0067-the-audit-log.md)) records who sent them, and the run journal's `resumed` line has the request id ([ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md) item 4) and the actor.
* The run journal and the snapshot are readable at `GET /api/run/{id}/journal` (tag `read`) for the Review, an agent and a bug report; the diagnostic bundle includes the active run's folder.

## (f) Interactions

* **The box never depends on a client.** The prologue, the carry-on, the cooling and the wait all happen with no page open. A page that connects later reads the state and the journal. Resume needs a person, never a page: an agent with the right role may call the same route.
* **A user Stop is never resumed.** Stop writes `stopped_by_user` and syncs it before it stops anything. A power cut in the milliseconds between the click and that line leaves a run that the box sees as interrupted; it can then only carry on if nothing has to move, and the person sees it and can stop it again.
* **Pause.** A paused run stays paused after a restart (decision 9). Pause finishes the frame and keeps guiding (the owner's rule); after a restart guiding is not running, and Resume starts it again.
* **Editing while it waits.** Edits apply at once, with undo, as while it runs (owner's decision 11). An edit while waiting changes what Resume will do; Run state's list is recomputed.
* **Mode and profile.** Changing the profile or the mode does not cancel a run that waits (ADR 0021: nothing is refused because of the profile). Starting another recording or run while one waits asks first and then ends the waiting run (`ended`, reason `replaced`), as `step_seq_resume` does today for a new recording.
* **Two boots in a row** (power flickers): each start reads the journal again and adds its `interrupted` line; the gaps add up; the boot-loop guard counts them.
* **A damaged run file.** A bad last journal line is dropped. Anything else (a bad line in the middle, a snapshot and a journal that disagree, a document that does not parse): the run is not resumed, the files are **kept as they are** (unlike `seqplan::load`, which deletes) and `active` is cleared, with a notice that says the frames on the drive are safe. The folder goes in the diagnostic bundle.
* **A newer schema** (the box was downgraded): not resumed, not changed, not cleared; Run state says "This run was started by a newer SkyCtl ({version}); install it again to resume it." A newer box reads every older schema.
* **A full or read-only box disk.** Start is refused when the box disk has less than 50 MB free or cannot be written (a run that cannot be kept is not started; there is no "start anyway", [sequencer.md](sequencer.md)). A write that fails during the run is an **error of the run**, handled by the run's own on-error policy like any other error ([sequencer.md](sequencer.md): continue, skip the block, skip to End, abort), not by a rule of its own (decision 11). A planetary or solar recording **stops**. For deep sky the default value of the policy is to go on exposing (raw data is the product), retry the write at every boundary, and say once: "This run can no longer be resumed after a power cut: the box's disk {reason}." The owner confirmed that default on 2026-12-20; a run may set another outcome in its on-error policy.
* **The capture drive comes back late** (a USB drive that needs a check after a power cut): the run waits for it as long as its night lasts; it goes on by itself when it is back and writable. **Back read-only** (a drive pulled without ejecting, AGENTS.md): waits, with the words of `storage`. **Never back, or another drive**: waits for Resume; Resume asks which drive, because one drive's recordings are never split over two folders.
* **ADR 0034 next to it.** The solar recording plan stays for the solar product. A recording started by a deep-sky run is not also resumed by ADR 0034's path (risk 1 above): the run owns it.
* **The engine.** The run's executor is a new subsystem ([plan.md](plan.md) stage 6). Its persistence follows the same rule as the rest: one owner of the hardware; the executor sends the engine's commands and writes its own journal. Where it lives (beside the engine like `night.rs`, or inside it after the split) is the sequencer's design; this document holds for either.

## (g) Safety

* **Never toward the Sun.** Every move of a recovery (after Resume) is the server's own Go to ([ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md)), with its Sun guard; a recovery never sets `allow_unsynced_clock` and never uses an override ticket. With an untrusted clock no Go to is offered at all, because the Sun guard needs the time. In daylight (the Sun above the plan's limit) Resume of a target is not offered.
* **Nothing moves unsupervised beyond what the sequence allowed.** After an interruption, nothing moves by itself to get the run back. Once a run has carried on, only the moves the user's own plan makes (its triggers) happen, as before the cut.
* **Not automatic, ever, after an interruption:** a Go to, a slew, a centre, a flip, a park, an unpark, a home, switching tracking on, turning the rotator, opening or closing a cover's arm (decision 1), choosing another capture drive, setting the box's clock, taking a frame with an untrusted clock, and resuming a run the person stopped or paused.
* **Automatic, because they stop or move nothing outside the optical train:** stopping a move of ours that was left running; switching tracking off at the flip limit while waiting (decision 5); **since 2026-12-21 the same for every wait and for a run aborted by a policy** ([error-handling.md](error-handling.md#7-questions-for-the-owner), question 6; built for the waits after an interruption (`runcheck.rs`) and for a wait for a start time (`planrun.rs`), not yet for the waits of error policies); the cooler to the run's own target; the camera's controls; the panel light; the filter wheel and the focuser (decision 1); sending the mount the box's site and time under ADR 0023's rule; the plate solve.

## Decisions (owner, 2026-12-20)

The owner answered the eleven questions of the first draft of this design on 2026-12-20. Each is written into the sections above; here with its reason.

1. **"Has to move" means the mount, the rotator and a cover's arm.** They can catch cables or hit the pier. The filter wheel, the focuser and the panel light are put back by the box by itself: they move inside the optical train, and the plan already moved them all night with nobody there.
2. **The window is the run's own night** (its dawn at the plan's limit, its end time, its last target), with no limit in minutes, and the boot-loop guard: 3 resumes in a row with no frame accepted after them, and the run is given up. A long outage then costs only the outage. ADR 0034's 15 minutes and 6 an hour stay for the solar product.
3. **A complete frame the journal never recorded is counted once it reads back whole** (its size matches its header, its header names the run and the node). The window for it is milliseconds per frame (up to 10 lines for grouped short frames), and the file is good.
4. **The camera is cooled again by itself**, also while the run waits for Resume, to the run's own target with the plan's own ramp (the cooler rule was withdrawn on 2026-12-14; a plan may cool and warm). The camera is then ready when the person comes; lights wait for the target.
5. **Tracking is switched off at the flip limit while the run waits for Resume.** It is a stop, never a move, and it keeps a mount that kept its power from tracking into its pier with nobody there. Resume then always needs a Go to.
6. **A move of ours left running when the process died is stopped**, known from the run journal (a `motion_intent` without its `motion_done`). This extends ADR 0030's "ours" across a restart; a move that is not in the journal is still left alone. It costs one small sync before every move.
7. **Resume may be pressed from a phone.** It lists the moves and asks first; a person woken at night has a phone.
8. **A clock that cannot be trusted: the run waits and refuses moves**, and Resume offers *Use this device's time* to an Admin (audited) when the box's time and the device's differ by more than 2 minutes. The Sun guard needs the right time; a person at the device can supply it. Setting the system clock needs a new route and a rule in the package.
9. **A paused run stays paused after a restart.** A pause is a person's decision, like a Stop.
10. **The night-step retake (risk 1) gets a small fix now**, before the sequencer: the night runner's recordings are not resumed by ADR 0034's path. The owner approved it on 2026-12-20 although it touches `crates/server/src/engine*` during the move window of [ADR 0068](../../adr/0068-the-engine-is-split-by-moves-first.md). It is a **stopgap**: the sequencer's run journal and recovery replace it.
11. **A failure of the box's own disk during a run is an error of the run**, handled by its on-error policy like any other (continue, skip the block, skip to End, abort), with no rule of its own. A planetary or solar recording **stops**; the deep-sky default is below.

### Confirmed later the same day

* **The deep-sky default for a box disk that fails** (owner, 2026-12-20): keep exposing (raw data is the product), retry the write at every boundary, and say once that the run can no longer be resumed after a power cut. It can be set per run in the on-error policy. Planetary and solar recordings stop the run.
