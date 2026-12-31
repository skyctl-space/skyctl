# 0034. A sequence is a plan on the app's own disk and carries on after a drop or a restart

- Status: Accepted (simulators only; not yet run on a real camera or a Pi)
- Date: 2026-12-09

## Context

A camera that drops off USB stops the recording (issue #95); tracking and guiding start again by themselves, the recording does not. A restart of the app (a hot-fix, a crash, a service restart) forgets everything. On 2026-12-09 four drops in one morning, and a hot-fix install during a capture, had to be handled by an external watcher script that started the sequence again after each gap; the new runs started at `b001` again with a smaller `bursts_total`. The old Pause and Resume carried on in files named `...-resumed`, with the counter restarting.

## Decision

- **The plan is a file on the app's own disk**, `sequence.plan` next to the settings file, never on the capture drive (which may be what dropped). It holds what was asked for (the same spec the engine already keeps for the meridian flip: bursts or lanes, name, frames, seconds, interval, number of bursts, format, buffer policy, home when done; the lane folder), the burst counter and total, the time it was started, the time of the last burst and the last time the app was seen alive with it (every 30 s), and the times of the resumes. It is written to a temp file and renamed. It is updated at each burst start and cleared by a Stop of the user, by the normal end of the sequence, by a cancelled resume, by a pause, by a stop for the supply (low battery, under-voltage) and by a stop on its own for an error with the drive. A file that cannot be read, is of another version or fails the guards is ignored with a notice and removed; it never stops the app from starting.
- **The resume is an engine decision.** The engine thread keeps a *pending resume*: after a camera drop it is set when the recording is aborted, after a restart it is read from the file on the first tick. It waits for the camera and a first picture, for tracking to be put back by the path it already has (`resume_after_drop`), for the previous buffer to be written and for the drive (`ensure_ready`: available, above the reserve), then counts down (10 s by default) and starts the next burst of the same plan by the same command a user would send (`CaptureBursts` or `CaptureLanes`). It gives up, with a notice and the plan cleared, when the plan was last seen alive longer ago than the window (default 15 minutes, a setting, 1 to 240), when 6 resumes have already happened in the last hour (they carry over a restart), when tracking did not come back, or after 4 failed tries (back-off 0, 5, 20, 65 s on top of the wait). A user Stop is never resumed and also cancels a pending resume. A switch in More, Sequences, default on, turns all this off.
- **Numbering and names.** The counter continues: after `b044` the next burst is `b045` (the number of the last burst started, cut off or not, plus one) and the total of the plan is not made smaller. The name and the day folder logic are the plan's own: no `-resumed` suffix, the timestamp in the name already tells; a lane recording writes into its folder again. The burst that was cut off is kept as the partial it is. A burst cut off that was the last of the plan leaves nothing to take and is not resumed; a single take (no interval) is taken again as a whole. Each burst note (`.json`, under `details`) of a resumed run carries `resumed_after` (`camera_drop`, `restart` or `pause`) and `gap_s`, and the event `sequence_resumed` says the same.
- **Pause and Resume** use the same rule (same name, the counter carried on, `resumed_after: "pause"`), instead of `-resumed` and a smaller total. A pause is not kept on file: a restart does not resume it. The automatic meridian flip kept its own way at first (`-after-flip`, the remaining count); see the amendment below.
- **The mount.** Nothing in this decision moves the mount. After a camera drop, tracking and guiding start again by the path they already had (issue #95); after a restart, the same existing path (`load_resume`, a real camera only, within 15 minutes, only if they were running) puts the tracker and then guiding back, using the calibration the mount still has. The recording waits for that path, and if it fails (the tracker does not come back), the recording is not started on an unheld Sun. A restart does not send a Go to, a home or a flip. Guiding pulses are the ones the existing path sends once guiding is back.
- **Status.** `status.capture` has `plan`, `resumes` (in the last hour), `last_resume`, `resume_pending` (`in_s` or `waiting_for`, the burst that will start) and `auto_resume` (the setting). The screen shows a chip on the picture ("Resuming in 8 s") and, on the recording bar, the same words with a Cancel.

## Alternatives considered

- Keep the plan in the settings file (`capture.state`, `cfg.json`): one more writer of a file that other features also write, and a plan that changes every burst. A file of its own is cleared by deleting it.
- Put the plan on the capture drive: the drive may be what dropped.
- Resume from the API handler or a helper thread: breaks the rule that one engine thread owns the hardware.
- Name resumed files with a suffix: the owner dislikes it, and the counter restarted.
- Resume unlimited: a camera that keeps dropping should be reported, not retried for ever.

## Consequences

A drop costs the gap and the burst that was cut off; the sequence goes on without anyone. A hot-fix during a capture costs the restart and a countdown. After a restart the app trusts the file only for 15 minutes (a setting) and only when the camera and the drive are back; a sequence from the evening before is never started by a reboot in the morning. Not verified on a real camera, a real drive that comes back late, or the HAE69C. Watch: a drop that is really a power problem will use up the 6 resumes and say so.

## Amendment (2026-12-09, after 0.21.0)

The automatic meridian flip now follows the same rule as a pause: when it pauses a running recording and resumes it after a clean flip, the name and folder do not change (no `-after-flip`), the counter carries on after the burst that was cut off, the total is not shrunk, and each burst after it carries `resumed_after: "flip"` and `gap_s` in its note. Recordings made before this change keep the names they have.

## Amendment (2026-12-20): a night plan's step is never resumed by this path

A deep-sky night plan (`night.rs`) takes each step as one single take (frames, no interval), which this resume takes again from frame 1 after a restart: frames were counted twice, and none of the night's rules (dawn and altitude end, flip, dither, autofocus, the mount still tracking) came with it. As a stopgap, owner-approved on 2026-12-20 as an exception to the ADR 0068 move window, the night plan writes a mark `night.run` next to `sequence.plan` while it runs and removes it when it ends or is stopped. At a start, a mark means the app ended in the middle of a night plan: the recording plan is dropped, nothing is taken again (the cut-off burst is kept as the partial it is), the mark is removed and a notice says to start the night plan again (`notice.night_plan_interrupted_by_restart`). Solar, Moon and planetary recordings are resumed exactly as before. A camera drop in the middle of a night step is not covered here (the plan already fails on a camera that went away). The persistent run of the design (PR #834) replaces this.

## Addendum (2026-12-31): "power off when done" across a restart in a run that starts again by itself (#771)

The owner's decision of 2026-12-31, on top of PR #1342, which kept "power off when done" only while it was armed and waiting and dropped it whenever a recording was running at the restart.

- **Kept** when a recording or sequence was running at the restart, auto-resume is on and the run really starts again by itself (the plan was read and is pending, and the computer can still power itself off). The arm waits for that run. It is an ordinary arm from the moment the run starts: the computer powers off only if the RESUMED run finishes by itself, and a stop or a failure disarms it, as always. The 24 hours stay counted from the original arm time. The notice is `notice.restart_power_off_armed_for_resume`.
- **Dropped**, with a notice that says why, when nothing starts the run again (auto-resume off, a plan refused, a run "until Stop" or a calibration, which are never resumed, the person's Cancel on the pending resume, a give-up) or the computer can no longer power itself off: `notice.restart_power_off_not_kept` (not started again) and `notice.restart_power_off_unavailable`; the event is `power_off_not_kept`.
- **The core rule is unchanged**: a recording that was stopped or failed never powers the computer off. The restart itself is not a stop: the shutdown no longer disarms the arm (`abort_job("shutting down")`), and it is judged by how the resumed run ends. A camera drop in the resumed run is a failure of it and disarms.
- **A night run that a Manage key of another page started or touched** keeps the rule of ADR 0093's addendum of 2026-12-24 and leaves the box on, also after a restart (`power_off_skipped`, `remote_page`): nothing here changes it.
- Tested on the simulators only (`engine/tests/restart_keeps_tests.rs`).
