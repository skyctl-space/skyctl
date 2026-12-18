# The camera thread: spike C, and the field test (2026-12-16, results 2026-12-17)

Status: **on by default** since 2026-12-17 (the owner's decision, to test it in use and fix forward; `SKYCTL_CAMERA_THREAD=0` switches it off; [ADR 0068 addendum](../adr/0068-the-engine-is-split-by-moves-first.md)). The field test passed on the Apollo-M Mini and the ASI533MC Pro (section 6). **Not field tested: QHY cameras.** Sections 2 to 5 are the record of how it was tried while it was off by default. Plan: [stage-1-refactor-plan-2026-12-14.md](stage-1-refactor-plan-2026-12-14.md) sections 3.3, 5 (Track E: spike C, PRs 26, 27a, 27b) and 8.

**Which path is running:** the app's log says `camera path: a thread of its own` or `camera path: the engine thread` at start and at each camera open (`journalctl -u skyctl -b | grep "camera path"`); every line of the session log has `camera_thread` (true or false); the diagnostics file has the journal and repeats the newest `camera path` line in `summary.txt`.

**CI:** the unit job runs the tests with the default (thread on) only; the second run with `SKYCTL_CAMERA_THREAD=0` was removed on 2026-12-17 (the owner's decision to drop the off path). The refusal matrix (`refusals_*`) still runs on the engine thread (section 2). The browser tests and the smoke test run the default only.

## 1. What it is

Three small pull requests, stacked (each is based on the one before):

| PR | What | Behaviour with the thread off (`=0`) |
|---|---|---|
| 26, the inbox | The engine's loop is `polls, drain the commands, wait_input, turn`. One `Input` (`Request`, `Frame`, `Tick`, `Closed`; `engine/inbox.rs`) replaces the three spelled-out waits of `run`. The camera is still read on the engine thread (`CameraPort::poll_frame`). | The same polls per turn and the same waits (100 ms with no camera, 100 ms in manual exposure with nothing running, 50 ms for the silent simulator, `capture_wait()` otherwise). |
| 27a, the thread | `CameraPort`'s second implementation (`engine/camera_thread.rs`), the default (`SKYCTL_CAMERA_THREAD=0` chooses the first). One thread per opened camera: it opens the camera, captures, runs `housekeeping()`, runs the engine's calls between two captures and closes it. One channel carries commands and frames. | Nothing: no thread, no extra channel sender, the same calls on the same thread. The opening of a camera is the same code run through a closure (`init_camera`). |
| 27b, the stall | `status.camera.stalled_s` (additive, absent unless stalled and never present without the switch), the events `camera_stalled` / `camera_unstalled`, the notice `notice.camera_stalled`, the hang tests. | No change to the status JSON (the key is skipped when absent). |

**The hand-off is a strict rendezvous, not a queue.** The camera thread takes ONE frame per `go` token, posts it into the engine's inbox and does nothing until
the next `go`. The engine sends the `go` at the place where it called `capture(wait)` before (after the polls, after any control change of that turn), so the camera is never a
frame ahead; no frame is dropped or reordered by the hand-off, and a control change lands between the same two captures. What the SDK's own buffer drops while the engine is
busy is what it dropped before. The thread waits for a frame in slices of at least 250 ms (the Player One rule: a wait is never cut shorter; a wait under 500 ms is one slice) and runs the
driver's `housekeeping()` (the QHY cooler's once-a-second call) and any call from the engine between slices.

What the engine reads without asking (region of interest, binning, read modes, Bayer pattern, the sensor size) comes from a snapshot the camera thread takes after opening and after every call that
can change it (`set_control`, `set_roi`, `set_binning`, `set_read_mode`, `set_cooler`). Other calls (controls, temperature, cooler) run on the thread with a deadline of 3 s; a camera that has
not turned for 3 s is *stalled*: calls fail at once ("the camera is not answering") instead of waiting. Opening waits up to 60 s, closing up to 5 s (not at all for a stalled camera: the stuck thread is left behind and closes the camera if it ever returns).

**What it gives:** the engine no longer sleeps inside `capture()`. A command is served at once, a hung vendor library stalls the camera and not the mount's STOP, the pad lease or the status heartbeat
([ADR 0052](../adr/0052-no-device-call-may-block-the-engine-without-a-deadline.md) made local, for one device). **What it does not give:** more frames per second, or a camera that keeps recording while the engine is slow.

**One ordering changes, and was accepted in the plan:** a `SetControl` from the page that arrives while a capture is in progress is applied *before* the engine has processed that frame, where it used to be applied after.
The camera sees the same thing (the change lands between the same two captures); only the engine's `last_exposure_change` is one frame earlier. Lane and wheel changes come from the frame turn itself and are not affected.

## 2. Spike C: the question, and what the simulators say

Question: *can the camera leave the engine thread without changing one recorded frame?*

Done on the simulators (the field test is the other half):

| Check | Result |
|---|---|
| The frames of the simulated camera (flat scene: a function of the frame number alone) read on the engine thread and through the camera thread: same sequence numbers, same order, same count, same bytes | identical (`engine::tests::camera_thread_tests::the_frames_are_the_same_in_both_modes`) |
| The camera never captures without a `go` (a call that runs on the camera thread between captures sees exactly as many captures as frames delivered) | holds (`the_camera_never_captures_without_a_go`) |
| A setting changed through the port is in the next frame and in the snapshot; no frame lost or repeated by the change | holds (`a_setting_lands_between_the_same_two_captures_and_the_snapshot_follows`) |
| The frame ledger of three bursts and of a lane recording (two cycles, three lanes, one masked): every frame reaches the job in order with a fate; the counts fixed by rule are the same in both modes, and the bursts equal the existing golden `ledger-bursts/frames.txt` | identical (`scenarios::camera_thread`) |
| The whole `skyctl-server` suite, every golden (event skeletons, mount traces, camera traces, status shapes, file trees, frame ledgers), run with `SKYCTL_CAMERA_THREAD=1` | see the pull request: CI runs it as a second step of the unit job; **no golden was re-recorded** |
| A camera that hangs in `capture`: the engine heartbeat stays young, `MountStop` is answered, a camera call fails at once, `stalled_s` rises, the stall is told once, and when the camera returns the stall clears and pictures go on | holds (`a_hung_camera_stalls_the_camera_and_not_the_engine`) |
| A camera stuck longer than a camera may stay silent (twice the exposure and ten seconds) | is failed like one that stopped answering, without waiting for the stuck thread (`a_camera_stuck_for_good_is_failed_like_one_that_stopped_answering`) |

**Tests that keep the camera on the engine thread:** the refusal matrix (`refusals_*`, 14 tests). Its goldens hold the answers of one ordering. The Sync row
depends on how far the simulated sky (15 px a second) has drifted when it is asked, which depends on how long the earlier rows took, so with the thread it answers `ok`, "the Sun is N px from the middle" or "tracked
across the meridian" by timing; and a command sent right after the first picture finds `last_frame` saved on one thread and not yet on the other (`no frame received yet`, the tests that already retry
on that message are unaffected). This is the accepted ordering change of section 1 seen from the tests, not a recorded-frame difference. The matrix starts its engines with the thread off, whatever
the environment says, with its goldens untouched; **with the thread on, nothing checks the whole refusal matrix.**
`eclipse_tests::a_sync_on_the_middle_of_the_picture...` had the same assumption (the picture's size is known only from the first frame): it now waits for the first picture, in both modes.
Found by running the suite once with the switch on (the others of that run that failed, `flip_search_*`, `calibration_return_*`, passed alone: load, issue #599).

Not measured on a simulator (no meaning without a real USB camera and the real SDKs): frames per second within 3 percent, CPU, the effect of the extra thread hop at 100+ fps, vendor SDK thread
affinity. Those are the field test.

## 3. The field test (owner present, one supervised day)

Rules: a local build (`scripts/pi-deploy.sh user@host`, never while a recording runs); the session log on again after the restart; no mount command unsupervised; QHY and cooled cameras as the notes say (never run QHY's `install.sh`).
Run every step **twice, switch off first (the baseline, `=0`), then on**, on the same Pi, the same camera, the same drive and ports, the same hour of the day.

### 3.1 Switching it off and on

It is on unless switched off. For the baseline, or to go back:

```sh
sudo systemctl edit skyctl
#   [Service]
#   Environment=SKYCTL_CAMERA_THREAD=0
sudo systemctl restart skyctl
# check:   journalctl -u skyctl -b | grep "camera path"      (the engine thread, or a thread of its own)
# the thread:   ps -L -p $(pidof skyctl-server) -o tid,comm | grep -c camera      (one line while a camera is open and the thread is on)
```

On again: delete the `Environment=` line (`sudo systemctl edit skyctl`, or `sudo systemctl revert skyctl`) and restart. The switch is read once at start. Nothing is stored on the
drive or in the settings file because of it, so there is nothing to clean up.

### 3.2 What to run, per camera

For each of **Player One (Uranus-C Pro)**, **ASI533MC** (with its filter wheel and the EAF on its hub if present), **QHY** (if one is available; its keep-alive is the most sensitive to the housekeeping change), and the simulator on the Pi as a control:

1. Open the camera, live view 2 minutes. Note fps, `status.perf`.
2. A **burst recording** (bursts of 1000 frames, 3 bursts, SER, drive on the other USB 3 controller than the camera) at the camera's usual settings, and one at the **highest frame rate** the camera gives (small ROI).
3. A **lane recording** (three lanes, one masked, 2 cycles), tracking and guiding on if a Sun session is available. Compare the lane folders' frame counts.
4. A **long exposure** (a 10 s and a 30 s exposure, manual exposure mode too): press a mount pad direction and STOP during the exposure; time the STOP (`mount_stop_confirmed` events).
5. Change exposure and gain from the page during live view and during a lane recording.
6. Change binning, the ROI and (QHY) the read mode with the camera open; open and close the camera 10 times in a row.
7. Cooled cameras (ASI533MC, QHY): switch the cooler on to a mild target, watch the temperature for 10 minutes with the switch on (QHY: the cooler must still be kept alive; the cooler reading must not freeze).
8. **Unplug the camera's USB cable during live view, and again during a recording**, wait 60 s, plug it back. (Never touch the mount or the cooler cable for this test.)
9. A 30-minute Sun session with tracking, guiding, lanes and bursts (the normal one), compared with the last session.

### 3.3 The numbers to collect (switch off, then on)

| Number | Where | Compare |
|---|---|---|
| fps in live view, and in a recording | `status.camera.fps` (every 5 s for a minute) | within 3 percent |
| frames of each burst and of each lane folder | the files; `capture.done`, `after_burst` | identical counts (N frames asked, N frames kept) |
| dropped frames | `capture.dropped`, event `frames_dropped` | no more than the baseline |
| frame gaps | events `frame_gap` (`GET /api/debug/events`; `gap_s`, `usual_s`) | same count and size |
| the engine's cost per frame | `status.perf` (`frame_ms`, `job_ms`, `publish_ms`) | within 10 percent |
| CPU | `top -H -p $(pidof skyctl-server)` for the `engine`, `camera` and writer threads, during the recording | total within 5 points; note the `camera` thread's share |
| latency of a STOP during a 10 s exposure | `mount_stop_confirmed` events and the pad: press, release | with the switch on: under 100 ms to the engine's reply (the plan's criterion); off: up to the capture slice |
| latency of a control change during a 10 s exposure | time from the click to `camera.controls[].value` changing | with the switch on, a call may wait for the end of the running slice (at most 250 to 500 ms); report the figure |
| `engine_stalled_s`, `engine_stalled` events | status, events | none, in either mode |
| the cooler reading and target after 10 minutes (cooled cameras) | `camera.cooler` | tracks the baseline; QHY: not frozen |
| the unplugged camera | `camera.stalled_s`, the events `camera_stalled`, `camera_unstalled`, `usb_trouble`, the notice, the status bar | see 3.4 |
| the log | `journalctl -u skyctl -b` | no `camera thread` errors, no panic |

Also record the build (`status.version`, shown `(local <commit>)`), the camera, the SDK version, the ports (`lsusb -t`) and the drive.

### 3.4 Pass and fail

**Pass, all of:**

1. Frame counts of every burst and lane folder equal the baseline's expectation (N asked, N kept) with the switch on; no recorded frame out of order (the SER/FITS timestamps are increasing); the lane folders' counts equal those of the baseline run.
2. fps within 3 percent of the baseline on every camera; dropped frames and `frame_gap` count not above the baseline's; `status.perf.frame_ms` within 10 percent.
3. No `engine_stalled` event in any run; the heartbeat (`engine_stalled_s`) stays null.
4. A STOP during a 10 s exposure is confirmed as fast as, or faster than, the baseline, and the engine's reply is under 100 ms.
5. Open, close and re-open 10 times: every time ends with a picture; no leftover `camera` thread (`ps -L`: one per open camera).
6. Changing exposure, gain, binning, ROI and read mode with the camera open works and the next frame has the new size; a lane recording with exposure changes keeps its skip counts (the ledger numbers of the baseline).
7. QHY (if present): the cooler keeps its target for 10 minutes (the keep-alive survives).
8. **Unplugging the camera:** within about 5 s of the last frame `camera.stalled_s` appears (only if the library hangs; many SDKs return an error instead, and then the existing "camera stopped answering" notice and the reconnect appear exactly as without the switch: both are a pass), the status bar says it, the mount's STOP and the pad keep answering, the page stays alive; after about 10 s with no frame (2 x exposure + 10 s) the camera is closed like any camera that stopped answering, the recording stops with the usual notice, and when the cable is back the camera reopens by itself (auto reconnect) and pictures resume; no restart of the service is needed.

**Fail (any one):** a lost, repeated or reordered recorded frame; a lane skip count different from the baseline; fps more than 3 percent lower; an `engine_stalled` event; a camera that does not reopen after the unplug without a restart; the cooler of a QHY camera drifting off its target; a crash, a panic or a `camera` thread left behind after close.

A fail is not a disaster: switch it off (3.1) and report the numbers; with `=0` the behaviour is exactly the one that ran before.

### 3.5 What stays untested until then

QHY: never run on a real camera at all (ADR 0055); the camera thread changes the thread on which `OSXInitQHYCCDFirmware`, `InitQHYCCD` and the keep-alive run, which a fake library cannot judge.
Thread affinity of any vendor SDK handle (opened on the camera thread, used only there) is believed harmless and is exactly what step 6 checks. The Player One 250 ms rule is kept by the slicing but only the real camera can say.

## 4. Risks and rollback

| Risk | Likelihood / impact | What limits it |
|---|---|---|
| A recorded frame is lost or reordered | medium / high | the rendezvous (never a frame ahead), the frame ledger tests in both modes, the byte-for-byte frame test, the switch (`SKYCTL_CAMERA_THREAD=0`), this field test |
| The frame rate is lower on the Pi (an extra hop per frame) | medium / medium | measured in 3.3; the switch |
| A control change lands one frame earlier in the engine (`last_exposure_change`) | certain / low | accepted in the plan; lane and wheel changes unaffected |
| `call()` blocks the engine for up to a capture slice (250 to 500 ms) | certain / low | only camera calls, never a mount call; the snapshot answers the hot reads; a stalled camera fails calls at once |
| A vendor library has thread affinity | low / high | open and close on the same thread as every call; step 6; QHY the main unknown |
| A stuck thread is left behind after a stalled close | low / low | the camera closes if the thread ever returns; the next open starts a new thread; the status says `stalled_s` meanwhile |
| A slow open (firmware upload) hits the 60 s limit | low / low | the thread drops the camera if nobody wants it; the engine is blocked up to 60 s while opening, as it was unboundedly before |
| A hung engine still stops the camera | by design | no `go`, no capture (the third liveness rule of the plan) |

**Rollback:** the switch (3.1) is the rollback. If the code itself must go: the three pull requests are `git revert`s of three squash commits, 27b then 27a then 26; 27b and 27a touch no
golden and no API shape (the one additive key is skipped when absent). Nothing is written to a drive or to the settings file because of the switch.

## 5. After the field test

(Written before the decision of 2026-12-17 to turn it on by default; the condition of plan decision R4 was not met.)

If it passes: the owner says so, the three pull requests are merged in order (26 is behaviour-neutral on its own and can go first), and the switch stays off by default for one minor release (plan decision R4), on by default only after a Sun session with bursts and lanes and the switch on, **never in the release that removes the legacy names (0.27)**. If it fails: the numbers go in an issue, the switch stays off, the review's variants a and b (the per-frame burst logic inside the camera actor, or a settings generation on every frame) are the fallback (stage 2).

## 6. Results of the field test (2026-12-17)

Apollo-M Mini on a Raspberry Pi 5, with `SKYCTL_CAMERA_THREAD=1`:

| What | Result |
|---|---|
| Frame rate | the same as with the switch off |
| STOP during a 10 s exposure | confirmed in 0.2 to 0.3 s, against 1.2 s with the switch off. This is the time to confirmation; the engine's reply time of section 3.4 (under 100 ms) is not reported separately |
| Camera cable unplugged in live view | recovered |
| Camera cable unplugged during a recording | recovered |

**Not tested:** lane recording, cooled cameras, QHY cameras. The rest of sections 3.2 and 3.3 has no reported result either. The owner turned it on by default the same day, without the Sun session with bursts and lanes of section 5, to test it in use and fix forward. Lane recording and cooled cameras were tested later that day (below); QHY cameras are still not field tested.

On 2026-12-17 the ZWO ASI533MC Pro, a cooled camera, passed with the thread on: cooling, bursts, a two-lane recording with 0 dropped frames, cooler changes during a 10 s exposure, STOP, 5 reopens, and the cooler switched off and the power off at the end of a recording.
