# Architecture

```
 Browser (React) ──REST──► axum handlers ──Command──►  ENGINE THREAD
     ▲  ▲                                                │ owns:
     │  └── WebSocket: Status (watch channel) ◄───────────┤  Camera (own reader thread)
     └───── MJPEG /stream.mjpg ◄── preview thread ◄──────┤  Mount
                          (1-slot, drops frames)         │  Tracker → Guider/Calibrator
                                                         │  Capture job (single / bursts / flats)
                                                         │      └─► frame ring (shared memory) ─┬─► writer thread ─► files
                                                         │                                      └─► stacker (other process, via stack.sock)
                                                         └─  Storage (chosen drive, free space, safety)
```

Crates:

| Crate | Role |
|---|---|
| `skyctl-core` | `Frame`, `Camera`/`CameraDriver`/`Mount` traits, `Vec2`/`Mat2`, `SimSky` |
| `skyctl-camera` | `simulator` (mono, colour, cooled colour; scenes for the Sun, a flat, the Moon and a planet); `playerone` (feature); `asi`, `toupcam`, `qhy` and `svbony` (features, each loads its maker's library at run time; SVBONY is experimental) |
| `skyctl-focuser` | `eaf` (feature `eaf`: ZWO EAF, a HID device, loads `libEAFFocuser` at run time), `gemini` (serial, the Gemini Astro focuser: the MyFocuserPro2 protocol), `simulator` (blurs the simulated camera away from its best position, 4300 steps); see [ADR 0025](../adr/0025-focuser-and-the-focus-tab.md) |
| `skyctl-filterwheel` | filter wheel drivers (ZWO EFW, Player One, QHY CFW3 over USB) behind `FilterWheelDriver` / `FilterWheel`; a simulator |
| `skyctl-cover` | flat cover drivers (a motorised cap, with or without a flat light) behind `FlatCoverDriver` / `FlatCover`; a simulator |
| `skyctl-rotator` | `caa` (feature `caa`: ZWO CAA camera rotator, a HID device, loads `libCAA` at run time), `simulator` (90 degrees a second; an unlisted second one and one that can be unplugged, for the tests) |
| `skyctl-mount` | `zwo` (serial and Bluetooth, feature `ble`), `ioptron` (serial), `onstep` (serial; OnStep controllers such as the ML Astro SAL), `skywatcher` (serial: Sky-Watcher motor controllers), `celestron` (serial, through the hand control; experimental, tracking only), `simulator`; `detect` asks a serial port which of them answers |
| `skyctl-sky` | sky maths for the planetarium: apparent place, alt/az, rise, transit and set, twilight, the dark window, separation; pure, no I/O |
| `skyctl-access` | who may use the box: the password, sessions, tokens, pairing, rate limits, reset and the audit log (ADRs 0064 to 0067); no HTTP, no engine |
| `skyctl-wifi-helper` | the root helper that changes the box's Wi-Fi through NetworkManager, with confirm or revert (ADR 0081) |
| `skyctl-tracking` | `Tracker` (disc, limb, anchor), `Calibrator`, `Guider` — pure, time-injected |
| `skyctl-ring` | the shared frame ring: one producer, any number of consumers, in memory that another process can map (ADR 0019); `ipc` passes its descriptor over a unix socket |
| `skyctl-capture` | `FrameSink` (the frame ring and a writer thread that is one consumer of it: SER/PNG/FITS, FAT32 rollover, wait or drop when full, deferred bursts), `SerWriter`, `write_png`, flats logic — pure, tested |
| `skyctl-stack` | the stacker; `serve` takes bursts from the recorder's ring over `stack.sock`, `watch` stacks finished recordings from disk |
| `skyctl-server` | `engine` (state machine; after each burst it hands the burst to the stacker through `stackbridge` and decides what is written), `api` (axum), `stack_api` and `browse` (stacker settings, the file manager's listing and tar download), `preview` (JPEG thread, auto-stretch), `storage` (drive selection and safety, the internal-disk reserve), `setups` (named optical setups), `sitetime` (the mount's own site and clock against the Pi's), `config` (settings file), `status` |

The engine loop: *apply commands → take the newest frame from the camera thread → (at ~10 Hz) statistics, Sun location, tracker, guider/calibrator → preview (throttled) → capture job (the frame is moved into the RAM buffer) → throttled status publish*.
Anything that needs the hardware goes through the engine, so there is exactly one place where camera, mount and jobs interact.
Rationale and alternatives: [ADR 0004](../adr/0004-engine-actor-and-transport.md), [ADR 0005](../adr/0005-hardware-abstraction.md), [ADR 0012](../adr/0012-burst-capture-and-ram-buffer.md).

## Platforms

Linux (arm64 and amd64) is the platform SkyCtl is made and tested on. Windows is **experimental** and never costs Linux ([ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md)); what works there is in [SkyCtl on Windows](../guide/windows.md). The same server and stacker are cross-built for `x86_64-pc-windows-gnu`; what differs lives in `crates/server/src/platform/` and in `*_windows.rs` files, and what Windows lacks is reported as not available. `desktop/shell/`, a Tauri app with its own workspace, starts the server, shows its page in a window, lives in the tray and installs signed updates when the person says so ([The Windows app](windows-app.md)).

## Where the Sun is, and who may move the mount

- `sunmodel` (server crate): the one estimate of the target's centre, radius and drift (named for the Sun; for the Moon and a planet the same model is fed by their own measurer, see below). Fed by the limb tracker when tracking, by the detector otherwise; read by the overlay, the coronagraph mask and the guider. It gates out measurements that disagree, predicts through dropouts and follows directly while the mount slews.
- `guiding` (tracking crate): `Calibrator` (median positions, re-issues its move every 2.5 s because the mount ends a guide command after 3 s), `Guider` (windowed average, dead band, gentle chained pulses, drift feed-forward, per-burst judgement in lane recordings), `DriftModel` and `DeadReckoning` (keep the framing while the Sun is hidden).
- **Profiles and the target** ([ADR 0021](../adr/0021-use-profiles.md)): `status.profile` (`sun_white`, `sun_ha`, `moon`, `planet`, `other`) is kept by the engine, because the engine needs it. It chooses the measurer that feeds the one model (the disc and limb detector for the Sun and Moon, `locate_planet` for a planet, none for `other`), the expected radius (`status.optics.target_radius_arcsec`), the target of the meridian flip (`status.flip_target`, with its own tracking rate), the FITS `OBJECT` and the clipping rule. `status.target` says what the profile images. The API refuses nothing because of the profile; the UI greys controls with a reason.
- **Optical setups** (`setups.rs`): named trains saved in the settings file, applied through the same code as `PUT /api/optics` and `PUT /api/profile`; `status.optics.setup` says which is in use and whether it was modified.
- **The mount's own site and time** (`sitetime.rs`): the driver reads what the mount holds (`Mount::read_site_time`), the engine compares it with the Pi's every 30 s (`status.mount.site_time`) and can send the Pi's, by request or once after connecting ([ADR 0023](../adr/0023-mount-site-and-time-sync.md)). A mount without a battery (the HAE69C) restarts from 2017-01-01.
- **Mount drivers** report what the UI needs (`slew_speeds`, `can_search_home`, `link`, `site_time`): the UI builds its controls from them, so a new mount needs no UI change.
- **The screen** is fixed-size with overlay chips ([ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md)); the status carries what it needs (`version`, `notices`, `capture`, `after_burst`).
- Lane recordings (`CaptureLanes`): only the reference lane (shortest non-masked exposure) is analysed; long-exposure frames move the Sun model by their frame-to-frame displacement.
- Automatic meridian flip, pause and resume (`ResumeSpec`): the flip pauses a running recording and restarts what is left afterwards.
- Logs (`events.jsonl`, `mount.jsonl` via `skyctl_mount::trace`, lost frames, session log): see [Debugging and logs](../reference/debugging.md).


## Priorities and CPU placement on the Pi

Recording must never wait for anything else. What is set, and why:

| | Setting | Why |
|---|---|---|
| Recorder (`skyctl.service`) | `Nice=-5`, `CPUWeight=500`, `IOWeight=500` (only effective where the kernel has the matching controller and I/O scheduler), `OOMScoreAdjust=-500` | wins every contention for CPU; the last process the kernel kills if memory runs out |
| Log and state-file writes | a dedicated `logwriter` thread at nice 19 (`asynclog.rs`); the engine thread, which handles every camera frame, never touches the SD card for logging | an SD-card stall in the middle of a log line must not stall frames |
| Stacker (`skyctl-stack.service`) | `Nice=19`, `CPUWeight=10`, `CPUQuota=200%`, idle I/O class, `OOMScoreAdjust=500`; **core pinning is a per-machine drop-in** (`10-cpu-pinning.conf`, `CPUAffinity=2 3`, written once by the postinst on a Raspberry Pi with four cores and nowhere else) | on a Pi: cores 2 and 3 only: on the Pi 5 the USB and SD-card interrupts are served by core 0, and the recorder's threads keep 0 and 1 to themselves (they may still run anywhere, the stacker may not touch 0 and 1) |
| Not done | realtime scheduling (`SCHED_FIFO`) of the capture threads; moving interrupts (`/proc/irq/*/smp_affinity`); `isolcpus` | a realtime thread that spins can freeze the whole Pi; the interrupts already sit on core 0 (checked on 2026-11-22: all USB3 and SD-card interrupts on CPU0, `irqbalance` off); reserving cores at boot would need a reboot setting per Pi |

**The guiding side comes first (2026-12-17).** A 300-frame colour burst that flushed to the drive and was stacked made the guiding error rise from 90 to 247 px on the Moon. The answer is on the guiding side, not the stacker's: the **engine thread** (measures each frame, runs the tracker and the guider, sends the pulses) and the **camera thread** (reads the frames from the USB camera) raise themselves to nice -10 (`threadprio.rs`; the camera thread exactly as high as the engine's, so the camera never waits for the guider), above the service's `Nice=-5` that the frame writer, the web server and the rest keep. `LimitNICE=30` in `skyctl.service` lets the unprivileged account do it with no capability; a refusal (or macOS) is logged once, shown in `status.after_burst.guiding_priority` and never fatal. The stacker's settings do not change. If guiding frames are late anyway while a burst is flushed or stacked (a gap over three times the usual one and over a second, `guidecadence.rs`), they are counted (`after_burst.guide_late_frames`, `guide_worst_gap_s`), one event `guide_frames_late_during_stack` is written per spell, and the stacker is asked to yield (`{"t":"yield","percent":60}` over `stack.sock`): each of its work items sleeps that share of its own time (one sleep is at most 250 ms), the request lifts by itself after 10 s without a late frame and when the work ends. `status.after_burst.stacker_yielding` says it is on. The frame writer is not lowered: in a video recording it must keep up with the camera.

`MemoryMax=2G` on the stacker is only enforced where the kernel has the memory cgroup controller: Raspberry Pi OS does not enable it by default (the firmware adds `cgroup_disable=memory`). `sudo skyctl-memcg` (scripts/pi-enable-memory-cgroup.sh) adds `cgroup_enable=memory cgroup_memory=1` to `/boot/firmware/cmdline.txt` (keeping a backup) and a reboot applies it; it is done on the development Pi, verified on 2026-11-22. The limit counts the page cache too, so the stacker drops each recording's cached pages when it has finished with it. The stacker's telemetry (`start` event, `cgroup_controllers`) says whether it is there. Until then `OOMScoreAdjust` is the protection.

To see whether a stall of the camera had a cause, the recorder logs a `frame_gap` event (in `events.jsonl`) whenever the gap between frames is more than 8 times the usual (and over 0.25 s): the gap, the usual interval, how long the engine spent on the previous frame (`prev_frame_work_ms`) and how much of the gap was spent waiting for the camera (`waiting_for_camera_ms`), the capture state, the RAM buffer fill, disk speed, free RAM, the load average, and how many log lines had to be dropped. The stacker's telemetry (`irq_per_core`, per-core busy percentage) shows what ran on which core at the time.
