# A run that survives a power cut: how the tests and the simulators prove it

The test and mocking plan for [persistent-run.md](persistent-run.md) across the backend. **Built so far: the document, the run folder, the journal, the replay, the power-cut disk harness and the retention (S1 and S2; see "What is built" below).** All of it runs without hardware, except the last section. The rules of [development.md](../development.md#flaky-tests-the-rules) hold everywhere: tests wait for conditions, never for times; engine tests that play on the wall clock take `real_time_turn()`; a crash point is a named place in the code, never a sleep.

The tests of pre-authorised recovery and of the deadlines of every wait (crash points CP25 to CP29, a clock the test controls) are in [unattended-nights.md](unattended-nights.md#the-tests), and those of the alerts in [notifications.md](notifications.md#tests) (decided 2026-12-20).

## What already covers a piece

| Piece | Where | What it proves | What it does not |
|---|---|---|---|
| Durable write | `crates/access/src/store.rs`, `write_durable_replaces_the_file_and_leaves_no_temp` | the file is replaced and the temp file is gone | what a power cut between the steps leaves |
| ADR 0034's plan file | `crates/server/src/seqplan.rs` tests (`a_plan_round_trips_and_is_written_atomically`, `a_corrupt_or_foreign_file_is_ignored_with_a_reason_and_removed`, `a_stale_plan_or_one_resumed_too_often_is_refused`, `the_next_burst_continues_the_counter`) | round trip, an empty or damaged file, the 15-minute and 6-an-hour limits, numbering | a night; a frame-level count |
| Restart of the engine on the same folder | `crates/server/src/engine/tests/sequence_resume_tests.rs` (`a_restart_with_a_plan_on_file_carries_on_after_it`, `a_user_stop_is_never_resumed_and_the_switch_and_cancel_work`, `a_stale_corrupt_or_overused_plan_is_ignored_with_a_notice`, `the_seventh_drop_in_an_hour_is_not_resumed`, `a_sequence_is_not_resumed_into_a_camera_that_was_given_up`, `pause_and_resume_keep_the_name_and_the_counter`) | the pattern this plan reuses: drop the engine's handle, spawn a new engine on the same data folder (`spawn_at`), wait for the status | the devices keep nothing across it: every simulator starts fresh |
| A camera that drops during a night | `crates/server/src/night.rs` tests (the reconnect test and `without_the_option_a_camera_drop_fails_the_plan_as_it_did`), `Command::SimCameraDrop`, `POST /api/debug/sim-camera-drop` | the runner brings the camera and its settings (cooler target, wheel, focuser) back | a restart of the process |
| Restart or reboot | `crates/server/src/engine/cooler_restore.rs`, `is_service_restart` (boot id and the stop record) | how a service restart is told from a reboot | a crash (no stop record) inside a run |
| Every frame has a fate | `crates/server/src/engine/scenarios/ledger.rs` (properties A and B) | no frame vanishes between the camera and the recording | across a restart |
| A mount that stops answering | `crates/server/src/engine/scenarios/harness.rs`, `MountSwitches::link_dead` | the engine drops a mount after three failed polls | a mount that comes back with lost tracking or a 2017 clock |
| The mount's clock | `POST /api/debug/sim-mount-clock` (`Command::SimMountClock`) | a mount whose clock or site is off | a reset to 2017 at a power cut |
| A recording resumed after a flip | `scripts/sim/autoflip-resume.sh` | pause and resume of a lane recording around a flip, on the real binary | a killed process |
| What the page shows for a pending resume | `web/e2e/resume.spec.ts` | the switch in More, the chip and Cancel | the deep-sky Run state |

## The crash-point model

Every place in a night where the box can lose power, what is on disk at that moment, and what the recovery must do. Each row becomes a named crash point (below) and at least one test.

| Id | Where | On disk at that moment | Expected after the restart |
|---|---|---|---|
| CP01 | the run is being started, before `run_started` is synced | maybe `document.json`, no journal line | no run (`active` not written, or pointing at a run with no `run_started`: cleared with a notice) |
| CP02 | between two frames, at rest | journal up to the last `frame_accepted` | carry on if nothing has to move; frame numbers continue |
| CP03 | during an exposure | the same | the interrupted frame is not counted; carry on or wait |
| CP04 | during the download of a frame from the camera | the same | as CP03 |
| CP05 | while the FITS is written (before its sync) | a temp file, short | the temp file is kept and logged, not counted |
| CP06 | after the FITS rename, before `frame_accepted` is synced | a complete file with no line | orphan check: counted once after the read-back (decision 3), never twice |
| CP07 | in a group of short frames, before the group's sync | up to 10 lines missing | the orphans are found and counted once |
| CP08 | while `run.state` is written (before the rename) | the old snapshot and a temp file | the old snapshot plus the journal give the same state |
| CP09 | after the rename of `run.state`, before the folder's sync | either snapshot | either gives the same state with the journal |
| CP10 | a journal line half written | a last line with no end or a bad checksum | that line is dropped; the state is the one before it |
| CP11 | during `switch_filter` | `node_started`, the wheel between slots | the switch again, by itself (decision 1) |
| CP12 | during a Go to or a `slew_center` | `motion_intent`, no `motion_done` | wait for Resume; never a Go to by itself |
| CP13 | during a dither (a pad move with its lease) | `motion_intent` of kind `pad` | the move is stopped as ours if the mount still moves; then carry on or wait |
| CP14 | during a plate solve | `node_started` | the solve again (it moves nothing) |
| CP15 | in the middle of an autofocus sweep | `node_started`, focuser positions in `decision` lines | autofocus from its start (or wait) |
| CP16 | in the middle of a meridian flip (each of its stages) | `flip started`, maybe `turned_over` | wait for Resume; the flip from its start |
| CP17 | during cool-down or warm-up | a `cooler` line | cooling again to the target, lights wait for it |
| CP18 | during flats or darks | `node_started`, frames of the calibration | the calibration again from its first frame (a master is made only from one unbroken run) |
| CP19 | during a `wait_until` | `node_started` | the wait is evaluated again with the time now |
| CP20 | while the plan is edited (an `edit` line, `document.json` being replaced) | the old or the new revision | the revision of the last synced `edit` line; never a mix |
| CP21 | during Stop, after the click and before `stopped_by_user` is synced | no stop line | seen as interrupted; carries on only if nothing moves (said in Run state) |
| CP22 | during the park at the end | `motion_intent` of kind `park` | the night is over: nothing moves, *Park now* is offered |
| CP23 | twice in a row within a minute | two `interrupted` lines | the gaps add up; the boot-loop guard counts |
| CP24 | during the recovery itself (in the prologue, while cooling, while waiting) | recovery lines | the next recovery starts from the same journal and reaches the same decision |

## The power-cut fault for the simulators

Today a restart in a test spawns a new engine whose simulators start fresh: the mount at its fixed start position, the camera warm, the wheel at slot 0 (`crates/mount/src/simulator.rs`, `SimMount::new`; `crates/camera/src/simulator.rs`). A real power cut is different: some devices keep their state, some lose it, and the box's disk keeps what was synced.

**A simulated rig that outlives the engine.** A `SimRig` (in `crates/core/src/sim.rs`, beside `SimSky`, which tests already share with the engine through `spawn_with_sky`) holds the state a real device keeps in itself: the mount's position, tracking, park state, clock and any move in progress; the wheel's slot; the focuser's step count; the camera's cooler and sensor temperature; the cover's arm. The simulated drivers read and write it instead of their own fields. A test keeps a clone and passes it to the next engine.

**The power cut** is one call, `SimRig::power_cut(&PowerCut)`, with what each device does, defaulting to what a real one is expected to do (each default is a hardware-checklist item, see the end):

| Device | Default at a power cut | Options |
|---|---|---|
| Mount | keeps its position (a mount with encoders) and loses tracking; a move in progress stops | `keeps_power` (the computer alone lost power: tracking and any move go on), `loses_position` (believes it is at home), `clock_reset` (the HAE69C: back to 2017-01-01 14:00 UTC) |
| Camera | forgets every control; the cooler is off; the sensor warms towards the ambient | `keeps_power` (a camera with its own supply; still re-enumerated on USB) |
| Filter wheel | keeps its slot | `rehomes` (some wheels turn to their first slot at power on) |
| Focuser | keeps its position | `loses_count` (reads 0) |
| Rotator | keeps its angle | |
| Cover | keeps the arm where it was | |
| Capture drive | present | `late(ms)`, `read_only`, `absent`, `another_drive` |
| Box disk | what was synced survives | `truncate_last_write` (the last unsynced write is cut at a chosen byte), `full`, `read_only` |

**Killing the box at a named point.** Two levels, both deterministic:

* **In a Rust test (the engine level).** The crash point stops the run's executor and the engine at that line (the thread unwinds with a marker the test catches, or the test drops the handle once the crash point reports it was reached). The test then calls `power_cut`, applies the disk model below to the data folder, and spawns a new engine on the same folder with the same `SimRig`. This extends what `sequence_resume_tests.rs` does with `spawn_at`.
* **On the real binary (the process level).** The server built with a `sim-faults` Cargo feature reads `SKYCTL_CRASH_AT=<crash point>[:<count>]` (the Nth time it is reached) and calls `std::process::abort()` there: no destructors, no `suspended` line, as a power cut. A script restarts it on the same data folder. The rig's state must outlive the process too: with the feature, the simulators keep it in a small file in the data folder (written synchronously, test builds only). The feature is never on in the package; `scripts/smoke.sh` checks that the release binary ignores `SKYCTL_CRASH_AT`.

**Crash points.** `crash_point!("run.frame.after_rename")` is a macro that compiles to nothing unless `cfg(test)` or the `sim-faults` feature is on. The names are the ids of the table above (`CP06` is `run.frame.after_rename`), listed in one file (`crates/server/src/crashpoints.rs`) so a test that names a point that no longer exists fails to compile. A test never sleeps to reach a point: it arms the point and waits (`until`) for the point's "reached" flag, then for the engine to be gone.

**A power cut by time** ("after N ms") is offered only to the seeded night scenario below; every other test cuts at a named point.

## The disk-level harness for the write rule

Proves that a power cut at any moment of a write leaves a state that recovery reads correctly.

* **A file system that records.** The run's writes go through a small trait (`create`, `write`, `sync`, `rename`, `sync_dir`, `append`, `remove`) with the real implementation over `std::fs` (beside `write_durable`, `crates/access/src/store.rs`) and a test implementation that keeps every operation in a list.
* **The crash states.** For a list of operations, the harness makes every state a power cut could leave: for each prefix of the list, every way that the writes after the last sync of each file can be lost or cut short, and the renames after the last folder sync undone. This is the model the file system gives on Linux's ext4 with its default ordering; it is stricter than the real disk, which is the point.
* **The check.** For each crash state, recovery runs on it and must give: a state equal to the state after some prefix of the journal lines that were synced; never a run counted twice; never a frame lost that had its line synced; no panic; a notice in words when it refuses.
* **Cases:** `write_durable` itself (CP08, CP09); a journal append (CP10); the frame order of file, sync, rename, line (CP05, CP06); a group of short frames (CP07); an edit (CP20); `active` (CP01).
* Lives in `crates/server/src/runstore.rs` (the run's files) with its tests in the same file, and the recording file system in `crates/access/src/store.rs` next to `write_durable` so the settings and the access store can use it too.

## Property tests

Seeded and repeatable (a failing seed is printed and kept as a fixed case). `proptest` as a dev-dependency (MIT or Apache-2.0: the licence check allows it), or the repository's own seeded generator if adding a crate is not wanted.

1. **Every prefix replays.** For a generated run (random documents within the schema, random results per node, random edits), the journal is written; the state after each prefix of it is computed; it never fails and the counts never go down.
2. **Snapshot equals replay.** For every prefix, the snapshot written at that point, plus the lines after it, equals the replay of the whole prefix.
3. **Never double counted, never lost.** With a power cut at a random line and the crash states of the disk harness: the frames counted after recovery are exactly the frames with a synced `frame_accepted` line plus the adopted orphans, each once; every file of the run on the drive is either counted, or logged as not counted with a reason.
4. **The remaining work is the same.** The plan left after recovery equals the plan left in the run that was not interrupted at the same journal line (nodes, plan lines, frames per filter), except for the frame that was being exposed.
5. **Recovery is idempotent.** Recovering, then cutting the power again in the prologue (CP24), then recovering again, reaches the same decision.
6. **The decision table holds.** For every step kind and every combination of check results, the decision is the one of the table in [persistent-run.md](persistent-run.md#4-the-decision-per-interrupted-step), and a decision of *carry on* never includes a move of the mount, the rotator or a cover's arm.
7. **The night.** With a generated site, date and gap, a run whose night has ended is never carried on or resumed toward a target; a target that has set is skipped with its reason.

These live with the run's pure core (the journal, the replay, the decision table: no hardware, no engine), which [plan.md](plan.md) stage 6 says can start early.

## Engine tests and scenarios

In `crates/server/src/engine/tests/` (a new `run_recovery_tests.rs`) and `crates/server/src/engine/scenarios/` (a new `power_cut.rs` with goldens under `crates/server/tests/golden/power_cut*/`). When the executor lives outside `engine/`, its tests go beside it, as `night.rs`'s do. During the move window ([ADR 0068](../../adr/0068-the-engine-is-split-by-moves-first.md)) nothing here touches `engine*` files without the owner's word (the owner gave it for the stopgap of decision 10 only).

* For each crash point of the table: the run, the cut, the recovery, and the expected end state (counts, files, decision, the commands sent to each device). The scenario harness's ledgers (`harness.rs`, `RecMount`) prove the mount was sent nothing but a stop during the prologue.
* `a_power_cut_between_frames_carries_on_and_numbers_continue` (CP02, mount keeps power).
* `a_power_cut_of_the_whole_rig_waits_for_resume_and_resume_goes_to_the_target_and_centres` (CP02, mount loses tracking).
* `a_dither_left_running_is_stopped_as_ours_after_a_crash` (CP13 with `keeps_power`), and its pair: a move with no intent of ours is left alone (ADR 0030).
* `a_night_that_ended_during_the_gap_is_ended_and_nothing_moves` (the sky clock moved past dawn by `SimSky`'s clock offset).
* `a_target_that_set_during_the_gap_is_skipped_and_resume_goes_to_the_next`.
* `the_hae69c_clock_back_at_2017_is_set_before_anything_moves` (with `clock_reset`).
* `an_untrusted_box_clock_waits_and_offers_no_go_to` (a fake clock source that says "not synchronised").
* `the_cooler_is_brought_back_and_lights_wait_for_it` (CP17).
* `three_restarts_without_a_frame_give_up` (the boot-loop guard).
* `a_damaged_or_newer_run_file_is_kept_and_not_resumed`.
* `a_user_stop_is_never_resumed` and `a_paused_run_stays_paused`.
* `a_box_disk_that_fails_is_an_error_of_the_run`: the on-error policy decides (decision 11); a solar or planetary recording stops; the deep-sky default (confirmed by the owner on 2026-12-20) keeps exposing and says the run can no longer be resumed.
* `the_wheel_and_the_focuser_are_put_back_by_themselves_and_the_rotator_waits` (decision 1).
* **The stopgap fix of risk 1** (decision 10 of the design, approved by the owner on 2026-12-20 despite the move window; the sequencer replaces it): `a_night_step_is_not_resumed_by_the_solar_plan_path`.

## Browser tests

In `web/e2e/` as `run-recovery.deepsky.spec.ts`, on the shared server, against a run folder that a test route puts in place: `POST /api/debug/sim-run-recovery` (only with `SKYCTL_TEST_ROUTES=1`, as the other simulator routes, [ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md) item 7) loads a synthetic run folder, applies a `PowerCut` to the simulators and runs the prologue as at boot, without stopping the HTTP server. `resetSimulators` clears it.

* Run state shows *Checking*, then *Carrying on* with the status-bar message (no countdown, no chip).
* *Waiting for Resume* lists the moves in words; Resume asks first with the same list; after it, the mount goes and the run carries on.
* *Waiting for the capture drive* turns into *Carrying on* by itself when the drive comes back.
* *End the night* asks for each move of the End area.
* The phone (Glance card 1) shows the headline and Resume (decision 7).
* Map-only in Sequence: the foot bar shows the recovery headline and its buttons.
* Every text is a key (the i18n check fails otherwise).

## A night of power cuts on the real binary

`scripts/sim/power-cut-night.sh`, listed in `scripts/sim/README.md`. It builds nothing; it needs the binary built with `--features sim-faults`.

* A model night on the simulators: three targets, three filters, 1 s frames, a dither every 3 frames, an autofocus every 20, a flip, the end by a chosen time a few minutes away, then park.
* A seed chooses N crash points (and the `PowerCut` options of each: mount keeps power or not, clock reset or not, drive late or not). For each, the script arms `SKYCTL_CRASH_AT`, waits for the process to end, restarts it on the same data folder, and presses Resume through the API when the status says the run waits (as a person would).
* At the end it checks: every frame file on the drive is counted once or logged as not counted; the counts per target and filter equal the plan (or the plan minus what the night's end cut); no Go to was sent while the status said *waiting*; End ran; the run journal parses. It prints the seed so a failure can be run again.
* Not a pull-request check (it is long): it runs on main and in the nightly run, as the other slow lanes ([development.md](../development.md#flaky-tests-the-rules)).

## Definition of done for the sequencer's pull requests

Persistence is built into the sequencer from its first commit, not added after. Each pull request of [plan.md](plan.md) stage 6 meets the rows that apply to it; a reviewer checks them.

| Pull request | It is not done until |
|---|---|
| S1. The document, its schema and validation (**done**, `rundoc.rs`) | `schema_version`; a stable id on every node; unknown kinds and fields kept through a load and a save; a test that a newer schema is refused without being changed |
| S2. The run journal and the replay (pure, no hardware) (**done**, `runstore.rs`, `runfs.rs`, `simdisk.rs`: see below) | the journal format with checksums; replay of any prefix; the snapshot; the disk harness on every write (CP01, CP08 to CP10, CP20 done; CP05 to CP07 are the frame order of S3); property tests 1 to 3 |
| S3. The executor, one target, `expose` and `switch_filter` | every action is a journal line written before (intents) or after (results) it happens; the crash points of its steps exist; a restart test for each; the frame order (temp file, sync, rename, line); the solar plan path leaves its recordings alone |
| S4. The recovery prologue | the cause table; the checks; the decision table for every step kind built so far; *carry on* never moves the mount (tested on the scenario ledgers); property tests 4 to 6; the boot-loop guard; Run state's recovery states with their keys |
| S5. Slew, centre, solve, park, flip, dither | `motion_intent` and `motion_done` around every move; the stop of a move left running; the flip's lines; their crash points (CP12, CP13, CP16, CP22) |
| S6. Triggers (dither, autofocus, flip, reconnect) | trigger memory in the journal; a restart keeps it (an "autofocus after 1 degree" keeps its reference) |
| S7. The night's limits | the night re-evaluated at recovery (dawn, a set target, the meridian), property test 7 |
| S8. The editor (edits while running, undo) | every edit is a journal line; CP20 |
| Every one | `docs/project/deep-sky/panels.md` updated in the same pull request; any new crash point in `crashpoints.rs` with a test; the hardware-checklist rows that it adds |

## What is built (PR S1)

* **S1, done.** `crates/server/src/rundoc.rs`: the document (`schema_version` 1, areas, a stable `id` on every node, `ensure_ids`, a JSON Schema from the types), unknown node kinds and unknown fields kept through a load and a save (tested on a document with a kind from the future), a newer schema refused by `parse` and the file never rewritten, `validate` (a node with no id, a duplicate id and an unknown kind block Start; the document still loads and saves).
* **S2, the pure core, done:** `crates/server/src/runstore.rs`: the run folder (`<state dir>/runs/<run>/` with `active`, `document.json`, `run.state`, `run.journal`), the journal format (`{json}#{crc32}` per line, `n` counting up, a half-written last line dropped at every byte, a bad line elsewhere or a gap is damage and the file is left alone), `Sync::Now` and `Sync::Later` for the groups of short frames, the replay (`RunState`, a frame file counted once), the snapshot plus the lines after it equal the replay, and `load_active` (a newer or damaged document or journal refuses the run, never panics, never writes). Property tests 1 and 2, and 3 for the process-level cut (the seeds are fixed; a failure names its seed).
* **Crash points** in `crates/server/src/crashpoints.rs` (`crash_point!` compiles to nothing in the package; the `sim-faults` feature adds `SKYCTL_CRASH_AT=<name>[:<count>]`, which aborts the process): `run.start.before_run_started` (CP01), `run.active.before_rename` and `.after_rename` (CP01), `run.document.before_rename` and `.after_rename` (CP20), `run.state.before_rename` and `.after_rename` (CP08, CP09), `run.journal.mid_line`, `.before_sync` and `.after_sync` (CP10). One test cuts the whole script at every point at every visit and checks: the run loads, no accepted frame is lost, none counted twice, the snapshot and the replay agree, numbering continues.
* **S2, the rest, done (the power-cut disk, the retention, the smoke check).**
  * `crates/server/src/runfs.rs`: the trait `RunFs` (`read`, `exists`, `list`, `create_dir_all`, `write_new`, `append`, `truncate`, `sync_file`, `sync_dir`, `rename`, `remove_file`, `remove_dir_all`) with `RealFs` over `std::fs`. `RunStore` and `Journal` do every file operation through it (`RunStore::with_fs`, `Journal::open_on`); the sync that used to be hidden inside a call is now a step of its own, so a test can tell what a power cut keeps. The existing crash points are unchanged.
  * `crates/server/src/simdisk.rs` (tests only): `SimFs`, an in-memory disk that records every operation. `crash(k, choice)` builds the disk a POWER cut after operation `k` leaves: data written since the file's last `sync_file` is lost, kept or cut at a byte of its last append; a created file, a rename, a removal or a new folder that no `sync_dir` of its folder followed survives only as the first `m` of that folder's unsynced ones (so a rename can be undone, and a file with every line synced can be gone because its name was not); with `holes` (an extra) unsynced appends may leave zeros. Levels (every `m`, lost, kept, torn at 1/8, 4/8, 7/8) are replayed after EVERY operation of the script; a seeded random choice (400 seeds, any byte, any subset of the unsynced names) adds more; a double cut (a run cut, recovered, carried on, cut again at every operation) too.
  * What it checks at each cut: the run loads (never refused, except under `holes`, where a refusal must leave every file as it was) or there is no run only when nothing was acknowledged; every frame whose append had returned is counted; no frame is counted twice; the snapshot equals the replay; an `edit` line is never ahead of its document revision; the next start continues the numbering and counts a new frame once; nothing panics. A mutation check (removing the two folder syncs) fails six of the tests.
  * **Found and fixed by it:** the run folder's name, the `runs` folder's name and `run.journal`'s name were never synced, so a run whose every line was synced could vanish. `RunStore::start` now syncs the `runs` folder and its parent after creating the run folder, and `Journal::open` syncs the run folder when it creates the file.
  * **What it cannot show:** a real SD card or SSD that says a sync is done before it is; the order a real write-back chooses (it models a prefix of the unsynced operations per file and per folder, and holes as an extra); exFAT or FAT (the box's disk is ext4); a second process; anything about the capture drive. Those are the hardware checklist's rows ("The box's disk keeps what it synced").
  * **Retention:** `RunStore::prune(max_runs, max_bytes)` with `KEEP_RUNS` = 30 and `KEEP_BYTES` = 50 MiB (the plan's "30 runs or 50 MB", read as 50 MiB). It removes the oldest runs while there are more runs than `max_runs` OR their files together are larger than `max_bytes`. Never removed: the active run; a run that is not over (its journal does not say `stopped` or `ended`, because a resume may be pending); a run whose journal cannot be read or is damaged, or whose document is of a newer schema or damaged (a person looks at it, or a newer build wrote it). The protected ones still count in the totals, so the limits may stay exceeded. Order: the time of the `run_started` line, then the run id, so the same folder always gives the same removals. Not called by anything yet: S3 calls it after a run ends (and never while a run is being started).
  * **The smoke check:** `scripts/smoke.sh` starts its server with `SKYCTL_CRASH_AT=fits.part_written:1` and, at the end, fails unless the server is still running and has saved a FITS (the smoke's flats save a master). A build with the `sim-faults` feature aborts at that first save, so the check is not vacuous (tried: it dies). The CI job `smoke` runs the script on the release binary, and the install jobs run it on the installed binary.
* **S3 and the unmatched `.part` (open question of the FITS PR, a recommendation, not built).** `sweep_fits` (main.rs, at start) removes a `.part` that does not read back whole and leaves a `.part` that does read back whole in place, only logged, when no journal line names it. Recommendation for S3's recovery: for each run folder file a journal line says nothing about, in order: (1) a final-name FITS that reads back whole and has no `frame_accepted` line is an orphan, counted once after the read-back (decision 3) and written as `frame_accepted` with `adopted: true`; (2) a `.part` that reads back whole (`fits_expected_len` equals its length) and whose final name does not exist is renamed by recovery to `<name>.recovered.fits` in the same folder (a name no plan produces, never overwriting) and then treated as case (1), so it is counted once and the original numbering is untouched; (3) a `.part` that does not read back whole is left as it is, logged with a `frame_not_counted` line (reason `short`) and never counted; (4) a name already in `frame_files` is never counted again, whatever else is on the drive. The `recovered` name keeps the person able to see which frames the box rescued. Nothing of this moves a device. S3 builds it with the executor's frame order.
* **S3, built (owner-approved exception to the ADR 0068 move window; new modules, three small hooks in `night.rs` and `main.rs`, no `engine*` file touched).** `crates/server/src/runrec.rs` and `nightrun.rs`.
  * **The frame order.** The frame file is whole and synced first (`durable::write_atomic`: `.part`, sync, rename, folder sync, crash points CP05 to CP07), the journal line after: `run.frame.before_line` (whole on the drive, no line) and `run.frame.after_line`. One function, `reconcile`, turns a step's folder into lines, at the end of a step (`RunLog::node_ended`) and at a start (`recover`): a final-name FITS that reads back whole and has no line is counted once (`adopted: true` at a recovery); a whole `.part` with no final name is renamed `<name>.recovered.fits` (`run.recover.before_rename` / `.after_rename`) and counted once, with `recovered_from`; a short file or `.part` is left as it is and logged `frame_not_counted` once (`short`); a whole `.part` next to its final name is logged `duplicate_of_final`; a name already counted is never counted again.
  * **The night runner writes the journal as it works** (`night.rs` calls `nightrun::begin`, `node_started`, `seen`, `node_ended`, `finish`): `run_started` (the plan is kept whole in the document's `night_plan`, one `expose` node `stepN` per step), `node_started`, `step_folder` (written as soon as the recording's folder is known, so a cut mid-step can find its frames), the frames, `node_ended`, the snapshot, and at the end `ended` or `stopped_by_user`, `active` cleared and `RunStore::prune`. A new plan ends a run left active (`ended`, reason `replaced_by_a_new_run`) before it starts; starting never prunes. Without a run folder set (tests, a box with no disk) nothing is written, and a journal that cannot be written is logged once and goes quiet: the night is never stopped by it.
  * **The start of the box** (`main.rs` calls `runrec::recover_at_start` after the sweep of cut saves; sends nothing to a device): reads the active run (a run that cannot be read is left exactly as it is), counts what the drive holds that no line names, writes `interrupted` (cause from the boot ids: `power_cut`, `crash`, `service_restart`, `reboot`), then the decision. `decide` is pure: over (stopped, ended: `active` cleared and pruned) / **paused stays paused** / **3 resumes in a row with no frame accepted: given up** (`ended`, reason `boot_loop`) / **doubtful clock: wait** / **the night and a 15 minute guard passed: `ended`, `interrupted_until_dawn`** / the mount or the rotator has to move: **wait** / otherwise carry on. The night is `night_ends_unix` (the plan's end time) or 16 hours from the start. The clock is trusted when it is not behind the run's last line and a time server set it, or the gap is at most 12 hours.
  * **What S3 does not do (left for the next slice):** no executor, so a run that "could carry on" still writes `recovery_wait` (reason `no_executor`) and nothing is resumed; no device check, so the mount and the rotator are always taken as having to move (reason `devices_not_checked`): the checks, the stop of a move left running, the cooler, the `Resume` action and Run state are S4 and later; no Wait-for-me / Go-back-to-the-plan choice (unattended-nights.md); no route and no web. The `night.run` stopgap of #835 stays as it is (the engine still drops the cut-off step and says so).
  * **Tests** (`runrec.rs`, `night.rs`): the folder rules; the decision table in order; the clock, the cause and the resume count; a step's frames counted once and again idempotently; a recovery counted once however often it runs; paused, over, late and boot-loop runs; a damaged journal untouched; a cut at each of the five new crash points and the existing journal and snapshot points, in the run and in the recovery, each followed by two restarts (no frame lost, none twice, the short file untouched, the snapshot equals the replay); the power-cut disk (`SimFs`) after every operation of a night with every fate of the unsynced; and a real night plan on the simulators that journals two steps and counts its five frames once.
* **S4, built in part (owner-approved third exception to the ADR 0068 move window; a new module `crates/server/src/runcheck.rs`, small hooks in `main.rs`, `night.rs`, `nightrun.rs`, `status.rs`, `runrec.rs`; no `engine*` file touched).** The recovery prologue's device part.
  * **When.** `recover` (S3) still decides at start without the devices and writes `recovery_wait` (`devices_not_checked`); it now also returns what the prologue needs (`Recovered::pending`). `main.rs` spawns `runcheck::prologue` on it. It waits up to 180 s for the devices the run had (`run_started` now carries `had_mount`, `had_rotator` and `flip_after_min`), READS them, and writes `recovery_check` lines and a new `recovery_wait` with the real reasons (`mount_must_move`, `rotator_must_move`, `mount_not_connected`, `rotator_not_connected`, `clock_doubtful`, or `no_executor` when nothing has to move). A restart in the middle of it runs `recover` again and reaches the same decision (property test 5; crash points `run.prologue.after_action` and `.after_checks`, and the journal's own, each followed by a restart).
  * **Has to move** = the mount (parked, at home, not tracking, moving, past the plan's flip limit, not connected) and the rotator (moving, not at the angle of the run, not connected). The cover's arm is not part of a run yet. `assess` is pure; property test 6 runs it over every combination (about 3000) and checks that a decision to carry on has no move, no stop of the mount and no tracking-off.
  * **What it does by itself** (through the engine's own commands, all sent by `EngineRig`): the mount's stop (or the rotator's halt) for a move of ours left running (a `motion_intent` in the journal with no `motion_done` while the device moves; one with no intent is never touched, ADR 0030; nothing writes intents until S5, so today this branch is reached only by a journal that has them); tracking off while the run waits and the mount is past the plan's flip limit (only for a plan with `flip_after_min`); the cooler on at the target of the run's own `cooler` line, also while the run waits, and ready after 60 s within 1 degree (nothing writes a `cooler` line yet, so a night plan never cools after a restart: the cooler is the person's, and a run that did not cool gets no cooler command). The prologue keeps looking every 30 s while the run waits and stops when the run is no longer the active, waiting one.
  * **Run state.** `status.run_recovery` (`phase` `checking`, `waiting_for_resume`, `waiting_for`, `no_executor`; `checks`, `will_move`, `waiting_for`, the cooler's progress; a headline with its key `run.recovery.*`). Events: `run_recovery_started`, `run_recovery_check`, `run_recovery_action`, `run_left_motion_stopped`.
  * **Not built (remains):** the executor and so every carry-on; the Resume action and its route (the S4 row does not list one); the Wait-for-me / Go-back-to-the-plan start choice; the plate-solve "on target" check, the pier-side check, the wheel, focuser, drive, camera and box-disk checks; the cooler's ramp and a `cooler` journal line written by a plan; the web (Run state's recovery states, Glance card 1, the Resume list, the status-bar notice, the keys in the page's catalog, the Decision log); property test 4 (needs the executor).
* **S5, built in part (the same exception; `night.rs`, `nightrun.rs`, `runrec.rs`, `runcheck.rs`, `crashpoints.rs`; no `engine*` file touched).** The night runner now writes what it does to the mount, so that the S4 prologue has something to read.
  * **`motion_intent` before, `motion_done` after, every move the night runner makes**: each dither nudge (kind `pad`), the meridian flip (`flip`, with a `flip_stage` line for each stage the page already shows), the autofocus (`focuser`), and the Home or Park at the end of the plan (`home`, `park`). The intent is synced before the command is sent, so a cut leaves an intent with no done. `cooler_off` is written when the plan's `cooler_off` switches the cooler off. The plan has no cooler target of its own, so no `cooler` line is written: the cooler stays the person's control, and a night plan still never cools after a restart.
  * **The stop of a move left running** is S4's, and now reachable: an open `pad` or `flip` intent while the mount moves is stopped as ours. A `park` or `home` left running is NOT stopped (the night is over, a park finishes by itself); the mount is still reported as having to be dealt with.
  * **Crash points** `run.motion.after_intent`, `run.motion.before_done` (CP12, CP13, CP22) and `run.flip.after_stage` (CP16), tested in `nightrun.rs` (not in `ALL`): each followed by two restarts, the run loads, the intent is still open, the decision is to wait, and a restart adds or closes no move. A night with a dither and a park on the simulators writes the intent and the done of each, in order, with nothing left open.
  * **Not built (remains of S5, needs the executor):** the executor itself and so every carry-on; the Resume action and route; the Wait-for-me / Go-back-to-the-plan choice; a slew and a centre at a target's start (the night plan has none: it starts where the mount is); a motion line for the flip's own Go to when the flip is started by the executor. A run that has to move stays waiting.

## What only real hardware can show

For `docs/project/hardware-checklist.md` (a section "A run after a power cut"), each with the device and what to write down:

* **The box's disk keeps what it synced.** Pull the power of a Pi with its SD card (and with a USB SSD as the system disk) during a run, ten times: the run journal parses and holds the last synced line. Some SD cards say a write is done before it is. Measure the time of one sync (typical and worst) on the owner's card.
* **The capture drive after a power cut.** exFAT and ext4 drives: does Linux mount it again by itself, read-only, or only after a check; how long until it is writable; is the last FITS short.
* **The clock.** A Pi 4 (no clock), a Pi 5 without and with the clock battery, a mini PC: what time the box has after a power cut with no internet, and how long a time server takes over the owner's phone hotspot.
* **Each mount after its power comes back** (ZWO AM3, HAE69C, CEM70, OnStep, Sky-Watcher): does it keep its position; tracking on or off; parked or not; its clock (the HAE69C at 2017 is known); does it believe it is at home.
* **A pad move when the computer dies.** On each mount: start a pad move at the slowest speed, pull the Pi's power: does the mount stop by itself, and after how long. This says how much decision 6 of the design matters.
* **A computer that dies while the mount keeps power**: does the mount track on (and stop at its limit: the AM3 about 19 minutes past the meridian).
* **The camera after a power cut**: the cooler's state and how long it takes to reach its target again (the owner's cooled camera); whether a camera with its own supply keeps its cooler on.
* **The filter wheel**: keeps its slot, or turns to its first at power on (a ZWO EFW is reported to turn at power on: to check).
* **The focuser**: keeps its count (the EAF is powered from the camera's hub, so it loses power with the camera).
* **The time from power back to *Checking* and to the first frame**, written down for the manual.
