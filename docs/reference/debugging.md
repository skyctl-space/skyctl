# Debugging and logs

The logs can be read over the HTTP API, so a problem can be investigated remotely while the Sun is still up. The small always-on logs (events and mount commands) live on the **Pi's own disk** (`/var/lib/rustflare/logs/<date>/`, the date is the Pi's local date; the lines inside carry UTC times), so they survive an ejected drive; they are kept to 200 MB and 14 days, oldest days deleted first. The bigger ones (lost frames, session logs, snapshots) go on the capture drive under `logs/<date>/`.

| What | Where | Always on? |
|---|---|---|
| **Events**: tracking lost/found, guiding start/stop/resume, dead reckoning, calibration, exposure changes, lane switches, capture start/end/abort/resume, flips, the Sun model holding or measuring again, mount stops (`mount_stop_confirmed` with its latency, `mount_stop_retry`, `mount_stop_unconfirmed`, `mount_moving_not_ours`: [HAE69C stop behaviour](ioptron-hae69c-stop-behaviour.md)) | `events.jsonl`, `GET /api/debug/events`; the last 2000 also in memory with a position: `GET /api/events?since=<seq>` ([ADR 0054](../adr/0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md)) | yes, on the Pi's disk (20 MB a day, 200 MB and 14 days in total) |
| **Mount commands**: every command sent to the mount and its reply, with the time it took (every mount driver writes here: ZWO and iOptron alike, in the mount's own command language) | `mount.jsonl`, `GET /api/debug/mount` | yes, on the Pi's disk (40 MB a day, within the same total) |
| **Lost-tracking frames**: the full frame the tracker could not use, plus a note (exposure, gain, lane, mask, last Sun position, engine state) | `lost/lost_<time>.png` and `.json` | yes, at most one every 10 s and 100 per run; switch under Settings > Help and records > Session log |
| **Session log**: once a second what the tracker and guider saw and the pulses sent, plus a small picture every few seconds | `session_<time>.jsonl` and `_fNNNNN.png` | opt in (Settings > Help and records > Session log) |
| **Snapshots**: the latest full frame and a note on request | `debug/debug_<time>.png` and `.json` | on request: `POST /api/debug/snapshot` |

Files on the capture drive are listed by `GET /api/debug/logs` and fetched from `/files/<path>`; the ones on the Pi's own disk (events, mount commands) are fetched from `/api/debug/internal/<day>/<file>`. `GET /api/debug/state` shows the engine's internals and `GET /api/debug/mount-query?what=<name>` asks the mount a read-only question by name. Memory: `GET /api/status` has `memory` (the recorder's and the stacker's resident size, the recorder's PSS, free and shared memory, the ring), the events log has `buffer_sized` (what the buffer was sized from at the start of a sequence, and whether it holds two bursts) and `memory` (once a minute while recording), the session log has `mem` on every line, and `memory` in the `frame_gap` event has the kernel's side (dirty pages, pressure). The stacker's cgroup says whether its limits apply: `systemctl show rustflare-stack -p MemoryHigh -p MemoryMax` and `cat /sys/fs/cgroup/system.slice/rustflare-stack.service/memory.events` (`high` and `oom_kill` count; `oom_kill` means the kernel stopped the stacker and the recorder wrote the waiting bursts as video). A ring is shared memory (`Shmem` in `/proc/meminfo`, not in `MemAvailable`) that stays resident while ANY process maps it: if `Shmem` stays high with nothing recording, the stacker still holds a ring (it should let go when a sequence ends: ADR 0035). For a long session on a Pi, `scripts/pi-sampler.py` records memory, drive, threads, temperature, kernel messages and the app's state every few seconds to the SD card.

`rustflare-diag` (installed with the package; [guide](../guide/sending-diagnostics.md)) is the way for someone else to hand us all of this at once: one `.tgz` with `lsusb`, `dmesg`, the app's journal, the event and mount logs, a camera self-test run in a separate process (`rustflare-server --diag-cameras`, each step printed before it starts so a crash inside a vendor library shows where) and what the crash recorder service (on from the package install; `watch-off` stops it) caught. The page Settings, Help and records, Send diagnostics makes and downloads the same file for people with no terminal (`GET /api/diag`, `POST /api/diag/collect`, `GET /api/diag/download`: systemd runs `rustflare-diag` as root in a separate unit, started by the app through a polkit rule that allows exactly those two units) (why the app ended, its last log lines, kernel messages). Coordinates, tokens and serial numbers are removed.

*The page looks fine but nothing moves.* `GET /api/status` has `engine_stalled_s`: not null means the engine thread has not turned for more than 5 s (a device call that does not return, such as a write to a USB serial adapter that vanished), and every other value is that old; the status bar says "The engine has not answered for N s". The log (`journalctl -u rustflare`) has one error line at the first sight and, when the engine turns again, a warning with the length and the event `engine_stalled` in `events.jsonl`. `dmesg` says which adapter went. Serial ports are opened non-blocking with a timeout, so a vanished serial adapter should end in the "stopped answering" notice instead; vendor SDK calls are the remaining way to stall ([ADR 0052](../adr/0052-no-device-call-may-block-the-engine-without-a-deadline.md)).

## Reading them

- *The Sun jumped.* In `events.jsonl` look for `sun_predicted` (the model refused measurements for a while) and `tracking_lost`. In `mount.jsonl` look at the commands just before: if there is none, the mount moved by itself (mechanical, firmware, or the mount's own limit). A `:GU#` reply whose first letter turns lower case (`nNGM…`) means the mount stopped tracking.
- *The mask is in the wrong place in a prominence lane.* The model is only measured on the disc lane; compare `sun_for_mask` in `GET /api/debug/state` with a snapshot.
- *Where the telescope really points.* A plate solve writes a `plate_solve` event: `offset_arcmin` is the mount's reading against the solved centre (equinox of date) and `offset_arcmin_if_mount_is_j2000` the same if the mount reads J2000; whichever is small names the mount's epoch. See [Plate solving](../guide/plate-solving.md).
- *A Go to to the Moon or a planet landed off.* In `events.jsonl` look for `goto_residual`: `residual_arcsec` is how far the mount's own reading was from the target when it stopped (15 arcseconds or more and it was sent again, up to twice). A small residual with the object still off the centre is the mount's pointing model, not the slew: use Sync.
- *Did guiding do what the calibration says?* Each correction writes `guide_correction` (the pulse and the movement of the picture it should give) and a few seconds later `guide_response` (what the tracker saw: `measured_px`, `gain_along`, `angle_off_deg`). Read the response together with its `flicker` = `{lost_found_transitions, dead_reckoning_s}`: the number of times the tracker lost or found the Sun, and the seconds spent dead reckoning, from the start of the picture read before the correction to the end of the one read after it. A response with transitions above zero was measured across a flicker (cloud) and says nothing about the calibration. `overlapped_by_next_correction` is true when the next correction started before the picture had settled: the response then ends at that moment, carries a `why` note and its numbers are weaker.
- *The flip did nothing.* Look for `auto_flip_recorded` or `auto_flip_record_failed` in the events. The status bar shows the same reason.
- A slow mount is not a fault: the iOptron HAE69C takes 300 to 600 ms to answer some commands, and `mount.jsonl` shows the time each one took.
- Mount replies of a few letters are normal: guide and slew commands have no reply, `:GU#` returns the status flags, `:GAST#` returns `date#RA&Dec#flags#`.

## An eclipse post-mortem

An eclipse happens once, so the app collects a trace by itself when one becomes possible (More, Eclipse; on by default). Keep it after the eclipse.

| What | Where |
|---|---|
| **The session log**: a line a second with the camera level, the detected Sun, the tracker, the guider, the pulses, **the eclipse state** (`eclipse`: state, the ephemeris' separation and cover, the measured cover, the warning), **the Moon model** (`occluder`: x, y, radius, predicted) and **the darkness rule** (`dark`), plus a small picture every 5 s | `logs/<day>/session_<time>.jsonl` and `_fNNNNN.png` |
| **Key frames**: the full frame and a note (what the software knew, the whole engine state) at first contact, when the Moon is carried on, when it is measured again and every 90 s, at most 24 | `logs/<day>/eclipse/eclipse_<time>.png` and `.json` |
| **Events**: `eclipse_state` (from, to, numbers, warning), `eclipse_trace_started`, `eclipse_trace_stopped`, `tracker_reseeded`, `sun_predicted`, `tracking_lost`, the guiding events | `events.jsonl` (the Pi's disk), `GET /api/debug/events` |

*The pulses in a session log line.* Each guide command is `{"p": axis 1 rate, "s": axis 2 rate, "capturing": bool, "burst": n}` (rates in multiples of sidereal; a stop is `0, 0`). `capturing` is true when frames were being written to a recording at that moment (a burst in progress, or a continuous sequence) and false between bursts, while the buffer is written out and with no recording; `burst` is the number of the burst of the running recording and is left out when none runs. Older logs have `p` and `s` only. Count the pulses with `capturing: true` to see how much the mount moved during recorded frames; the Track tab shows the same counts, and the setting *Pause corrections while recording* is what moves them into the gaps. The event `guiding_pulse_forced_during_capture` (reason, error, burst) says a held correction was let through anyway.

*Reading it.* Plot `occluder` against `t_ms` to see the Moon model; the key frames show whether the fit followed the real Moon. If `eclipse.warning` is set the clock or the site was probably wrong (the ephemeris and the picture disagreed). A `dark: true` stretch is the darkness rule holding the model still, which is expected in totality. The flush is every 10 lines, so at most ten seconds are lost if the Pi dies.

## Replaying the detector## Replaying the detector

Copy the `logs` folder off the drive and run the detector on the pictures:

```sh
RUSTFLARE_THUMBS=<folder of png files> RUSTFLARE_EXPECTED_R=<radius in px> cargo test -p rustflare-server thumbs_report -- --nocapture
RUSTFLARE_FIXTURES=<logs folder> cargo test -p rustflare-server replay_real -- --nocapture
```

Nothing identifying is logged: no site, device names or file paths. The mount log holds only mount commands, which include the latitude and longitude only when a Go to Sun or a flip sends them to the mount.

The stacker's own log, `stack.jsonl`, is in the same day folders (limits it was given, every job with CPU, throttling, temperature and what the recorder was doing, state changes with reasons). Summarise it with `scripts/analysis/stack_telemetry.py`; see [Stacking](../guide/stacking.md#telemetry-how-it-behaves-next-to-a-recording).

## Simulator-only routes (ADR 0056)

These routes exist for the simulators and the browser tests and are NOT served by a normal run: each answers 404 unless the server is started with `RUSTFLARE_TEST_ROUTES=1` (the Playwright configuration sets it; the package, the systemd unit and `scripts/smoke.sh` do not, and the smoke test checks that they are off). To use one on a development server: `RUSTFLARE_TEST_ROUTES=1 ./target/release/rustflare-server ...`.

| Route | What it does |
|---|---|
| `POST /api/debug/sim-mount-clock` | sets the site and clock the simulated mount holds, to exercise a mismatch |
| `POST /api/debug/sim-camera-drop` | the simulated camera drops as if unplugged |
| `PUT /api/debug/sim-solve-scale` | the scale the simulated plate solve answers |
| `PUT /api/debug/sim-solve-delay` | how long the simulated plate solve takes |
| `POST /api/debug/sim-power` | the power readings the status reports, instead of the machine's own |

Every answer carries `X-Request-Id`, and the events in `events.jsonl` and `GET /api/events` that a request caused carry it as `request_id`: to find what a click did, take the id from the answer (or send your own in `Idempotency-Key`) and look for it in the events.
