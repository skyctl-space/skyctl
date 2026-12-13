# Checklist: the next Sun session

For a clear day with the Sun, the Pi, the AM3 and the Apollo-M MINI. It serves the 1.0 gates in the [plan](plan-1.0.md). Tick what you did and write what you saw next to it; the `session-debrief` skill reads the logs afterwards and fills in the numbers. An item that passes goes to the issue as a comment; an item that fails becomes a bug with the log.

## Before you start

- [ ] The status bar shows the version you mean to test (a local build says `(local <commit>)`).
- [ ] **Session log on** (More > Logs). It switches off at every restart; switch it on again. Without it a flip or a dark spell cannot be reconstructed.
- [ ] Free space on the capture drive: at least 30 GB (it was at 87 percent full on 2026-12-12). Delete test recordings you do not need.
- [ ] Camera on one blue USB 3 port, the drive on the other. No *USB trouble* in the status bar.
- [ ] The clock is synchronised and the site is set (Aim tab > Mount time and place says *matches*).
- [ ] `vcgencmd get_throttled` says `0x0` after ten minutes of live view.

## 1. The first Go to Sun of the morning (#280)

Since 0.23.0 the app learns the mount's offset from the true Sun (per pier side, [ADR 0047](../adr/0047-learn-the-mounts-pointing-offset-per-pier-side.md)) and adds it to the next Go to. The first Go to of a new set-up still lands about a degree off.

- [ ] Go to Sun. Note where the Sun is in the picture when the mount stops (in the frame, out of it, which side). After a few seconds the chip *Centre the Sun, then tap here* appears.
- [ ] Centre it by hand and tap the chip (or leave it centred for 5 seconds with the mount tracking: it learns by itself). The Aim tab then shows the offset in use and its size. The debrief computes the difference from the Sun's true position; on 2026-12-12 it was +0.225 degrees in RA (times cos dec) and -1.109 degrees in Dec.
- [ ] Later in the session, or on another day with the tripod untouched: Go to Sun again. Note where the Sun lands this time.
- **Passed when:** the learned offset is within about 0.05 degrees of the previous day's if the tripod did not move, and the second Go to lands the Sun in the frame. Write down whether the tripod moved.
- [ ] Press *Clear* on the offset and check the Go to goes back to the plain ephemeris position. A Sync (if you use one) also clears it.

## 2. A dark spell (#96)

The case to catch: light returning dimly after the picture was dark for more than 20 seconds. The model must not accept a position outside the frame.

- [ ] Guiding on and holding. Cover the front of the telescope for 30 to 60 seconds (a cloth over the scope, not the finder), then uncover it slowly, or wait for a thick cloud to pass.
- [ ] Look at the Sun circle on the picture while the light comes back, and at the status bar.
- **Passed when:** tracking says lost within a few seconds of the dark, the circle never jumps outside the frame on the way back, no guide pulse goes out while the picture is dark, and the Sun is found again where it was.
- If the circle jumps: keep the session log; it is the evidence for #96.

## 3. The meridian flip (#280)

- [ ] Aim > Meridian flip > Flip automatically, armed 10 to 15 minutes before the meridian, with a recording running.
- [ ] Before the flip, centre the Sun and note it (the debrief reads the position the app saved).
- [ ] After the flip: where did the Sun land? Centre it by hand and leave it for a minute so the debrief can read the mount's position.
- [ ] After the flip the chip *Centre the Sun, then tap here* appears: centre the Sun by hand and tap it, so the new side's offset is learned.
- **Passed when:** the flip happens about a minute after the mount's meridian, the calibration is turned over, the Sun is in the frame, and the recording carries on. With the learned offset (or, on a first flip, the saved jump) the Sun should land well inside 1.7 degrees; write down the actual miss in degrees and in frames (the frame is 0.46 degrees wide).
- On a first flip of a new set-up there is no offset for the new side: the Sun may land about 1.7 degrees away. The flip then *looks for it* (overlay: *searching, step N of M*) and goes on when it finds it. Write down which case it was, the step number where it was found, and whether the recording resumed. Press STOP once during a search to check it ends at once (a separate flip).

## 4. Stopping between bursts (#377 fix, if the release has it)

- [ ] With the stacker on and a sequence waiting between bursts, press Stop.
- **Passed when:** within a minute the stacker starts on the recordings that are waiting (More > Stacking shows it working), and it does not stay on *paused: the next burst is too close*.

## 5. Along the way, if there is time (not gates)

- [ ] **The stacker's speed while the camera streams ([#90](https://github.com/ddompe/rustflare/issues/90)).** The same burst stacked twice, once with the camera idle and once while it streams (a sequence running, the stacker working between bursts): compare the seconds per frame and the cores used in the stacker's log (`stack.jsonl`, the `job` lines: `wall_s`, `frames`, `cpu_cores_used`, `core_busy_pct`, and `during.recorder_states`). The issue says about a third slower while streaming; write down the two numbers, the cores each ran on and the temperature and clock (`freq_mhz`). Today's logs cannot answer it: only one job ran while streaming and the others were different burst sizes.
- [ ] A restart of the service in the middle of a sequence: it carries on by itself at the next burst number (ADR 0034).
- [ ] The stacker survives four or five pause and resume cycles of one recording ([#380](https://github.com/ddompe/rustflare/issues/380)).
- [ ] After the flats: *Take flat darks*, and a new stack has `FLATDARK = T` ([#382](https://github.com/ddompe/rustflare/issues/382)).
- [ ] Eject the drive with the camera open, then put it back ([#379](https://github.com/ddompe/rustflare/issues/379)).
- [ ] In Files, select 300 or more items and download them ([#381](https://github.com/ddompe/rustflare/issues/381)).

## 6. The end of the session (#155), last

Do this last: it powers the Pi off.

- [ ] `pkcheck` for the account the service runs as says the power-off is authorised (`/etc/polkit-1/rules.d/50-rustflare-poweroff.rules` exists).
- [ ] A short recording with *Power off the Pi when the recording finishes by itself* armed, the mount connected: the mount goes home, the stacking finishes, the 60 second countdown shows, then the Pi powers off. Cancelling in the countdown works (try that first, once).
- [ ] The line under the picture says what happens at the end.
- **Passed when:** the Pi powers off after the countdown and not after a Stop, and the mount is at home. (The cooler step cannot be tried on this camera.)

## After the session

- [ ] Copy what you want to keep off the Pi (the session log, `mount.jsonl`, `events.jsonl`).
- [ ] Run the `session-debrief` skill: it reads the logs read-only, fills the numbers, comments on the issues and updates the [plan](plan-1.0.md).
