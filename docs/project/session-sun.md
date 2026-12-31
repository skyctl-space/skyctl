# Checklist: the next Sun session

For a clear day with the Sun, the Pi, the AM3 and the Apollo-M MINI. It serves the 1.0 gates in the [plan](plan-1.0.md). Tick what you did and write what you saw next to it; the `session-debrief` skill reads the logs afterwards and fills in the numbers. An item that passes goes to the issue as a comment; an item that fails becomes a bug with the log.

## What the last session showed (2026-12-27)

1.0.0-beta2; H-alpha, Apollo-M MINI, Lunt with a 3x Barlow, ZWO EAF, AM3 over Bluetooth; a two-lane recording (disc 7.1 ms, prominence 56.9 ms masked) of 900 bursts of 250 frames, stack-only after each burst, 08:58 to 14:45 local; 0 dropped frames; session log on; the mount went home at the end. Read from the Pi's logs by the debrief.

- Before you start: passed. Version shown, session log on, 199 GB free, no USB trouble, `get_throttled` 0x0, the mount's clock 1.4 s from the Pi's and its place within 0.0001 degrees.
- 1, the first Go to: **failed**, but the rig had been set up again. The Go to used the offset saved on the east side on an earlier day (+0.024 RA, +0.099 Dec, marked old) and the Sun landed out of the frame. The owner found it with the pad in about a minute. The offset learned at 08:52 was +0.487 degrees RA (times cos dec) and +0.554 Dec, about 0.46 degrees from the saved one on each axis. The second Go to and *Clear* were not done.
- 2, dark spells (natural, cloud from 13:45): 20 losses and 18 finds, 8 spells dead reckoned, none gave up. 160 guide corrections were sent on dead-reckoned positions while the picture was dark. That is how dead reckoning works (it feeds the guider the learned drift), but the *Passed when* line above then said no pulse goes out while the picture is dark (corrected on 2026-12-31, #1246).
- 3, the flip: **passed**. It started 1.0 minute past the mount's meridian (the mount reads the Sun 4.5 minutes of RA later than the ephemeris because of its pointing offset and the morning's guiding, not its clock). It took 312 s in all, against 178 s on 2026-12-24. The jump used (n=3: -0.46 RA, +1.72 Dec) was 1.1 degrees off in Dec, so the search found the Sun at look 16 (first seen at look 4, then 12 more looks to centre it). One nudge, a new calibration (residual 6.3 px), framed 16.8 px from the target (tolerance 30) and 22.2 px after re-centring. The west offset was learned by itself (+0.240, +1.372), the jump was re-learned as -0.61, +0.61 (n reset to 1), Focus after the flip moved 20393 to 20398, and the recording resumed after 6 min 48 s.
- 4, Stop between bursts: not done.
- 5: three pause and resume cycles of one recording (the flip and two by hand), and every burst was stacked (#380). Every stack has the flat dark applied (`FLATDARK = T`, #382). The stacker-while-streaming comparison (#90) was not done.
- 6, end of session: the mount went home when the recording ended. The power-off was not armed.
- 7a Sync and 7 polar alignment: not done. With guiding on, the mount's reported position moved about +0.13 degrees per hour in RA on the east side and +0.08 on the west (that is the drift the guider took out).

## What the session before showed (2026-12-13)

- The first Go to of the morning landed off; the app learned the first-side offset (+0.483 degrees RA times cos dec, -0.958 Dec). Guiding held 6 to 12 px for 30 minutes through light cloud once the calibration was right.
- The automatic flip ran 1 minute after the meridian; the picture was black under cloud, so it ended after 20 s with the Sun not in view and the owner re-framed by hand. The app's turned-over calibration was wrong for the AM3's declination axis (fixed in 0.24.0) and no offset could be learned after the flip (fixed in 0.24.0).
- The end-of-session test ran its home half: the mount went home, the Pi stayed on.
- Details and numbers: the *What we measured* section of the [plan](plan-1.0.md).

## Before you start

- [ ] The status bar shows the version you mean to test (a local build says `(local <commit>)`).
- [ ] **Session log on** (More > Logs). A log that was on stays on across a restart (a new file is started); ejecting the drive, a failed write or the size limit switch it off, so check it is on. Without it a flip or a dark spell cannot be reconstructed.
- [ ] Free space on the capture drive: at least 30 GB (it was at 87 percent full on 2026-12-12). Delete test recordings you do not need.
- [ ] Camera on one blue USB 3 port, the drive on the other. No *USB trouble* in the status bar.
- [ ] The clock is synchronised and the site is set (Aim tab > Mount time and place says *matches*).
- [ ] `vcgencmd get_throttled` says `0x0` after ten minutes of live view.

## 1. The first Go to Sun of the morning (#280)

Since 0.23.0 the app learns the mount's offset from the true Sun (per pier side, [ADR 0047](../adr/0047-learn-the-mounts-pointing-offset-per-pier-side.md)) and adds it to the next Go to. The first Go to of a new set-up still lands about a degree off.

- [ ] Go to Sun. Note where the Sun is in the picture when the mount stops (in the frame, out of it, which side). After a few seconds the chip *Centre the Sun, then tap here* appears.
- [ ] Let the Go to end and leave the Sun in view with the mount tracking, or centre it by hand (the chip *Sun framed? Learn now* stays on screen, with no cross, until it is answered). The app learns by itself after 5 seconds centred or 10 seconds still and in view (up to 8 percent off the middle, with a guiding calibration), says so in a green notice, and the chip goes (#1277). Write down whether it learned by itself, after how long, and whether you had to tap. The Aim tab then shows the offset in use and its size. The debrief computes the difference from the Sun's true position; on 2026-12-12 it was +0.225 degrees in RA (times cos dec) and -1.109 degrees in Dec.
- [ ] Later in the session, or on another day with the tripod untouched: Go to Sun again. Note where the Sun lands this time.
- **Passed when:** the learned offset is within about 0.05 degrees of the previous day's if the tripod did not move, and the second Go to lands the Sun in the frame. Write down whether the tripod moved.
- [ ] Press *Clear* on the offset and check the Go to goes back to the plain ephemeris position. A Sync (if you use one) also clears it.

## 2. A dark spell (optional: #96 was closed on 2026-12-13 after 161 natural dark spells)

The case to catch: light returning dimly after the picture was dark for more than 20 seconds. The model must not accept a position outside the frame.

- [ ] Guiding on and holding. Cover the front of the telescope for 30 to 60 seconds (a cloth over the scope, not the finder), then uncover it slowly, or wait for a thick cloud to pass.
- [ ] Look at the Sun circle on the picture while the light comes back, and at the status bar.
- **Passed when:** tracking says lost within a few seconds of the dark, the circle never jumps outside the frame on the way back, and the Sun is found again where it was. Guide corrections may go on while the picture is dark: dead reckoning sends them from the learned drift, not from the dark frames, which kept the Sun in the frame through a 19-minute cloud on 2026-12-29 (owner's decision of 2026-12-31, #1246).
- If the circle jumps: keep the session log; it is the evidence for #96.

## 3. The meridian flip (#280)

- [ ] Aim > Meridian flip > Flip automatically, armed 10 to 15 minutes before the meridian, with a recording running.
- [ ] Before the flip, centre the Sun and note it (the debrief reads the position the app saved).
- [ ] After the flip: where did the Sun land? Centre it by hand and leave it for a minute so the debrief can read the mount's position.
- [ ] After the flip the chip *Centre the Sun, then tap here* appears: centre the Sun by hand and tap it, so the new side's offset is learned.
- [ ] (0.24.0) The strip over the picture shows the six steps and the current one; open the list; if the Sun is not in view the list shows the search map and *Step N of M*. Press STOP once during a search (a separate flip) and check it ends at once.
- [ ] (0.24.0) After the flip put the object back as it was framed before it (the picture is turned half a turn, so the framing is the mirrored one), press Hold position. In `events.jsonl` the first `guide_response` events should have `gain_along` near 1 and `angle_off_deg` within 45 degrees on both axes; a negative gain on the declination pulses would mean the turned-over calibration's Dec sign is wrong for this mount (it was on 2026-12-13, before the fix).
- [ ] (0.24.0) More than 3 minutes past the meridian the app has learned the new side's offset by itself (the Aim tab shows it, side west); if the object was framed off-centre, press *Remember where it is now* (the off-centre save, once #409 is in) and write down the correction it reports.
- **Passed when:** the flip happens about a minute after the mount's meridian, the calibration is turned over, the Sun is in the frame, and the recording carries on. With the learned offset (or, on a first flip, the saved jump) the Sun should land well inside 1.7 degrees; write down the actual miss in degrees and in frames (the frame is 0.46 degrees wide).
- On a first flip of a new set-up there is no offset for the new side: the Sun may land about 1.7 degrees away. The flip then *looks for it* (overlay: *searching, step N of M*) and goes on when it finds it. Write down which case it was, the step number where it was found, and whether the recording resumed. Press STOP once during a search to check it ends at once (a separate flip).

## 4. Stopping between bursts (#377 fix, if the release has it)

- [ ] With the stacker on and a sequence waiting between bursts, press Stop.
- **Passed when:** within a minute the stacker starts on the recordings that are waiting (More > Stacking shows it working), and it does not stay on *paused: the next burst is too close*.

## 5. Along the way, if there is time (not gates)

- [ ] **The stacker's speed while the camera streams ([#90](https://github.com/skyctl-space/skyctl/issues/90)).** The same burst stacked twice, once with the camera idle and once while it streams (a sequence running, the stacker working between bursts): compare the seconds per frame and the cores used in the stacker's log (`stack.jsonl`, the `job` lines: `wall_s`, `frames`, `cpu_cores_used`, `core_busy_pct`, and `during.recorder_states`). The issue says about a third slower while streaming; write down the two numbers, the cores each ran on and the temperature and clock (`freq_mhz`). Today's logs cannot answer it: only one job ran while streaming and the others were different burst sizes.
- [ ] A restart of the service in the middle of a sequence: it carries on by itself at the next burst number (ADR 0034).
- [ ] A restart of the service keeps what you had set: tracking (also on an anchor: it comes back at the held place within 15 minutes), the camera's binning and region, Still mode, the session log and "Power off when done" if it was armed (a notice says so; across a recording the restart cut it is kept only when that recording starts again by itself, and the computer then powers off only if the resumed recording finishes; stopped, failed or not resumed, it stays on and a notice says why). Check after an update that each is as you left it. Tested on the simulators only; a real session is not done yet.
- [ ] The stacker survives four or five pause and resume cycles of one recording ([#380](https://github.com/skyctl-space/skyctl/issues/380)).
- [ ] After the flats: *Take flat darks*, and a new stack has `FLATDARK = T` ([#382](https://github.com/skyctl-space/skyctl/issues/382)).
- [ ] Eject the drive with the camera open, then put it back ([#379](https://github.com/skyctl-space/skyctl/issues/379)).
- [ ] In Files, select 300 or more items and download them ([#381](https://github.com/skyctl-space/skyctl/issues/381)).

## 6. The end of the session (#155), last

Half done on 2026-12-13 (a 3-burst recording with *send the mount home when finished*: the mount went home, the stacker finished, the Pi stayed on). Still to do: the countdown and the power-off itself.

Do this last: it powers the Pi off.

- [ ] `pkcheck` for the account the service runs as says the power-off is authorised (`/etc/polkit-1/rules.d/50-skyctl-poweroff.rules` exists).
- [ ] A short recording with *Power off the Pi when the recording finishes by itself* armed, the mount connected: the mount goes home, the stacking finishes, the 60 second countdown shows, then the Pi powers off. Cancelling in the countdown works (try that first, once).
- [ ] The line under the picture says what happens at the end.
- **Passed when:** the Pi powers off after the countdown and not after a Stop, and the mount is at home. (The cooler step cannot be tried on this camera.)

## 7a. Sync from an object framed off-centre (first use, 0.25 and later)

Sync now accepts an object anywhere in view on a ZWO mount with a guiding calibration for this side of the pier (it corrects for the object's distance from the centre, with the same sign derivation as the offset save, which has one real-data confirmation so far). A wrong sign would move the mount's own pointing model by up to 0.35 degrees until the next Sync, and the offset save's 'agrees with a centred value' net does not apply to Sync.

- [ ] With the Sun centred, Go to it and note where it lands. Frame it about 0.15 degrees off the middle (a few hundred pixels), Sync, then Go to the Sun again: it should land where the first one did, within about 0.05 degrees. Write down the numbers (`mount_sync` event: `off_centre_px`, `corrected_deg`). If it lands further off than before, the Dec or RA sign is wrong for this mount: Sync again with the Sun centred to restore the model and report it.

## 7. Polar alignment and the declination drift (optional, 10 minutes)

After the 2026-12-13 flip the Sun drifted about 1 px/s along the declination axis near the meridian, more than a guide pulse corrects at speed 0.2 (the guide speed on the owner's Pi is 0.5 now). The morning offset (Dec -0.96 degrees) also suggests a polar error of about a degree.

- [ ] With guiding off and tracking on, frame the Sun and read its position every minute for 5 minutes (the `track` field of the session log); write down px/s along each axis and the hour angle. Repeat at a different hour angle.
- [ ] If the drift is above about 0.3 px/s, re-align the polar axis and measure again.

## After the session

- [ ] Copy what you want to keep off the Pi (the session log, `mount.jsonl`, `events.jsonl`).
- [ ] Run the `session-debrief` skill: it reads the logs read-only, fills the numbers, comments on the issues and updates the [plan](plan-1.0.md).
