# Spike C (P4.S1): the camera off the engine thread. Findings from the code, 2026-12-15

Status: analysis only. No prototype was built and nothing was measured; the five pass criteria of the plan (ledgers, event skeletons, mount traces and the two eclipse runs identical, frames per second within 3 percent, a STOP in under 50 ms during a 10 s exposure) still need the throwaway branch. This note says where its boundary is, what makes it harder than the plan's section 3.3 says, and what the branch should do first. Read with the [stage 1 plan](stage-1-refactor-plan-2026-12-14.md), section 3.3.

## Where the camera's thread boundary is today

- The camera is `Engine.camera: Option<Box<dyn Camera>>` (`Camera: Send`, so it can move to another thread as it is). The engine thread is the only caller.
- The one blocking call is `capture(wait)` at the end of the loop in `Engine::run`. `wait` is `capture_wait()`: 1 s, or 250 ms to 1 s while a pad lease runs. The loop is: housekeeping and about 28 `poll_*`/`step_*` calls, drain the queue with `try_recv`, `step_pad_lease`, then `capture(wait)`, then `on_frame`.
- Consequence for the STOP criterion: a command that arrives during a capture waits for the capture slice to end, up to 1 s (up to 250 ms with a pad lease), not for the exposure. So "STOP in under 50 ms during a 10 s exposure" is a **new** property that only a camera thread gives, not a no-regression check. The baseline to measure on main is the slice, 250 ms to 1 s.
- The loop has three early `continue` branches that wait on the request queue instead of the camera: no camera (100 ms), manual exposure (100 ms), `sim_silent` (50 ms). They are the places where `Input::Frame` and `Input::Request` have to share one queue.
- The receiver is a `std::sync::mpsc::Receiver<Request>`, polled with `try_recv` and `recv_timeout` in four places; `Handle.tx` is `mpsc::Sender<Request>`. After PR 7+8 `Request` and `Handle` are in `engine/command.rs`, which is where the `Input` enum would go.

## Camera call sites (about 40 references to `self.camera`)

Group them by what the camera thread must offer:

1. **In the frame turn, ordered with the frames** (must land between two captures): `set_control(CTRL_EXPOSURE_US)` for a lane change (`set_exposure`), `set_control("gain")` in `step_capture` and when a lane recording ends, `temperature_c()` in `on_frame_inner`, `bayer()` stamped on every frame in `run`, `halt_stream()` after a manual exposure. With the plan's rendezvous (the camera thread waits for `go`) these are safe: the camera is parked while the engine runs them.
2. **In a command arm, with a result the arm needs at once**: `set_control`, `set_cooler` + `cooler()` + `temperature_c()`, `set_roi` (after `roi_limits()`, `fit_roi`), `set_binning` then `binning_modes()` and `bayer()`, `set_read_mode` then `controls()` and `choices_of(cam)` and more. These are read-after-write sequences on `&mut dyn Camera`; `CameraPort::with(|cam| ..) -> Result<R, CameraStalled>` fits them, but each arm's body changes shape (the closure returns a tuple), so these are not moves.
3. **Open and close**: `open_camera` (`d.open(id)`, then the read mode, the saved controls, `controls()`, `pixel_size_um()`, `bayer()`) and `close_camera` (drops the box). Both must run on the camera thread so a vendor SDK sees one thread per handle. `camera_failed`, `camera_given_up` and the `empty_opens` / `frame_since_open` counters stay on the engine and are driven by a `CameraEvent`.
4. **The simulator's eclipse hooks** (`set_control("sim_eclipse*")` from the engine every second while a rehearsal or simulation runs). Same as group 2.
5. **`housekeeping()`** once per engine turn (the QHY cooler's keep-alive, ADR 0055). It has to move into the camera thread's wait slices.

## What blocks it, in order of how much it costs

1. **The sky is shared state.** The simulated camera reads `SimSky::offset()` at the start of `capture`, and the simulated mount moves it. Today a capture begins after the engine's turn, so every mount command taken in that turn is in the picture. With a rendezvous the capture begins at `go` and the engine drains its queue in parallel, so a `slew` or a pulse taken in that turn may or may not be in the frame that is being rendered. Mount traces will stay identical (they record commands), but the position the tracker measures in a scenario can differ from run to run; the goldens mask numbers, the eclipse runs and the closed-loop guiding scenarios do not mask their consequences. The cleanest answer is to let `go` carry the turn's end, and to start the simulated render only after the engine has finished its drain (a second token), at the cost of the overlap the thread was meant to give. This is the first thing the branch should measure.
2. **The inbox change reaches every test.** `Handle.tx` becomes `Sender<Input>`; the harness (`scenarios/harness.rs`), `api_shapes.rs`, `refusals.rs`, `rotator_tests.rs` and the unit tests that build a `Handle` or call `dispatch` directly all go through `Request`. An `Input::Request(Request)` wrapper hides most of it, but `until(...)` loops that depend on how often the engine turns (`real_time_turn`, `test_slack`) must be re-checked: the engine now turns on frames, requests and timeouts, not once per capture.
3. **The frame ledger's hooks run in `step_capture`, `step_flats`, `step_darks_inner`, `step_prominence` (engine thread)**, but `scenarios::camera_hook` wraps the camera and records `what the camera was told`; that recorder will be called from the camera thread and needs a lock or a channel, and the order of its lines relative to the engine's events becomes a race unless every call is made while the camera is parked (group 1) or through `with`.
4. **Hang semantics.** Today a hung `capture` stops the engine's heartbeat (ADR 0052's stall report). With a camera thread the engine lives, but `close_camera` and `open_camera` must wait for the hung call (a vendor library cannot be interrupted), so a hung camera makes the Camera tab's close and re-open hang on the camera thread, and the reconnect logic (`camera_failed`, `auto_connect_tick`) needs a "camera thread is busy" state and a new status field (`camera.stalled_s`, additive).
5. **`Error::Timeout` handling** (`frame_wait` against twice the exposure plus 10 s) and the pad lease's `capture_wait` both depend on the capture slice; they become the engine's `recv_timeout(next_deadline)` and the camera thread's own slice. The Player One rule (a wait must not end in the middle of a transfer, slice at least 250 ms) stays in the camera thread.
6. **Ordering change the plan already accepts**: a `SetControl` from the page is applied after the capture that is running, before the engine processes that frame. Check that no golden or ledger line depends on the old order (`last_exposure_change`).

None of these is a blocker for the idea. Items 1 and 3 decide whether the answer is "yes, with a rendezvous" or "the per-frame burst logic must move first" (the plan's variant a).

## Effort

- The throwaway branch: the plan's three days stands. Do it after PR 7+8 has merged and cut it from that main: `Request` and `Handle` are then in `command.rs` and the `run` loop is still in `engine.rs` (it moves in a later PR), so the spike's diff is small and it is thrown away anyway. A branch cut now would conflict with the moves only in files that are discarded.
- For the real work (PRs 26, 27a, 27b, behind `SKYCTL_CAMERA_THREAD`, off): the plan's 3.0 to 3.5 weeks look right for the code; add about three days for the test side of item 2 and the hang states of item 4.

## What the branch should do first (order)

1. Measure on main, before any change: the STOP latency behind a 10 s exposure and a 1 s slice, and frames per second of the simulator at its highest rate, so the 3 percent has a baseline.
2. Put `capture` alone on a thread with the `go` token (groups 1 and 5 only, group 2 through a stub `with`), run the five ledger scenarios and the mount traces, and look for item 1 in `scenarios_sun_session` and the two eclipse runs.
3. Only then write `CameraPort::with` and the open/close on the thread.
