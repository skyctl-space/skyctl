# Checklist: the next Moon session

One real session on the Moon closes the 1.0 gates [#129](https://github.com/skyctl-space/skyctl/issues/129) (guiding on the Moon), [#216](https://github.com/skyctl-space/skyctl/issues/216) (the tracking rate after a reconnect) and [#217](https://github.com/skyctl-space/skyctl/issues/217) (a false *picture went dark* on the Moon). See the [plan](plan-1.0.md). The Moon logs of 2026-12-03 were not kept; this time **keep them**.

The Moon by day or night works. Use the telescope and camera you want to keep using (the 2026-12-03 session was a C11 at 2800 mm with the ASI533MC, which fills much of the frame); write the setup down.

## Before you start

- [ ] **Session log on** (More > Logs), and again after any restart.
- [ ] Profile **Moon**. Site and clock set and synchronised.
- [ ] A region of interest is fine; write down the frame size and the focal length, since the Moon fills the field at long focal lengths.
- [ ] Free space on the drive and the stacker on.

## 1. Go to the Moon at the lunar rate (#216, part of #89's family)

- [ ] Aim > Go to > the Moon. When it arrives the app switches tracking on at the lunar rate.
- [ ] Check the rate on screen says **Lunar**, and over several minutes the Moon stays in the frame without help.
- [ ] Restart the service (or reconnect the mount) with the mount tracking at the lunar rate. The screen shows **Lunar**, not Solar (the AM3 and iOptron mounts are read back; Sky-Watcher and OnStep keep the last rate the app knew).
- **Passed when:** the rate shown is the rate the mount holds, before and after the restart.
- [ ] Pointing offset (0.23.0): after the Go to, centre the Moon and tap *Centre the Moon, then tap here* (or leave it centred 5 seconds). Write down whether the offset shown on the Aim tab is near the Sun's of the same day (the error is the mount's, not the body's).

## 2. The outline and the radius (#107's Moon half)

- [ ] The Moon outline drawn on the picture against the real disc: whole disc in view, then a limb at the edge of the frame, then a phased Moon (the detector can take a phased Moon for a smaller disc).
- [ ] Write down what the outline radius says against the real disc, and whether it says *Moon edge not in view* when it should.
- **Passed when:** the outline follows the real limb within a few pixels where a limb is in view, and says so honestly where it is not.

## 3. The dark-picture test on the Moon (#217)

The 0.22.1 thresholds: the Moon needs a tenth of the light to count as dark and a sixth to count as lit again.

- [ ] Moon filling the frame at the long focal length, tracking running: no false `tracking_lost` for a few minutes.
- [ ] Then a real shadow: cover the front for 20 to 30 seconds, or wait for a cloud. Tracking must go lost, and must come back when the light returns.
- **Passed when:** no false lost with the Moon in view and a real cover still counts as dark.

## 4. Calibrate and guide on the anchor (#129)

- [ ] Calibrate with the anchor tracker (not the limb fit). Look at the result: the two axes should be near 90 degrees apart (the app refuses a calibration outside about 65 to 115 degrees) and the rates near what the scale predicts (54 px/s at 0.28 arcsec per pixel on 2026-11-29).
- [ ] Guide for at least five minutes. Read the guiding error in the status and the session log.
- **Passed when:** the axes are near 90 degrees, the error settles (the 2026-11-29 trouble was 15 to 110 px swings and pulses that moved the target four times what the calibration predicted), and no pulse goes the wrong way.
- If it ping-pongs: keep the session log and write down the dead band, gain and fast-pulse settings in use.

## 5. Colour and a recording

- [ ] The colour histogram and white balance (Manual and Auto) with real Moon light.
- [ ] A short recording, and a stack of it: the stack is colour or mono as the camera is, with no patchwork.

## After the session

- [ ] Copy the session log, `mount.jsonl` and `events.jsonl` off the Pi (the 2026-12-03 ones were lost).
- [ ] Run the `session-debrief` skill: it reads them read-only, comments on #129, #216 and #217, and updates the [plan](plan-1.0.md).

## Result: the Moon night of 2026-12-17

Setup: ASI533MC Pro on a SkyMax Maksutov 1500 mm with a 2.75x multiplier (4125 mm, field 9.4 arcmin, 0.19 arcsec/px), ZWO AM5-class mount on USB, a local build of 0.29.0 plus #745, #746 and #747. Windy, partly cloudy, jumpy seeing. Evidence is on the issues (#129, #216, #217, #107, #218, #612, #225, #601, #474, #540). The full list and the fix proposals: [the worklist](moon-night-worklist-2026-12-17.md).

| Item | Result | Numbers |
| --- | --- | --- |
| Session log on, profile Moon, site and clock | done | |
| 1. Go to the Moon at the lunar rate (#216) | **passed** | 16 s from the pole, arrived tracking, rate read back Lunar after a restart; camera, optics, profile and calibration restored |
| 1. Moon stays in frame without help | not run | the five-minute unguided test was replaced by a Saturn drift of about 1 px/s |
| 1. Pointing offset | **failed to help** | after a sync a Go to Moon landed about 24 arcmin off; with the offset learned on the Moon a Go to Saturn landed 30.4 arcmin off (rough polar alignment) |
| Moon sync (#218) | passed | 21.1 arcmin to 0.07 arcmin, after the guide calibration existed |
| 2. Outline against the limb (#107) | **failed** (partial Moon) | the outline is the optics radius (4955 px) at the model position, about 1200 to 1400 sensor px (about 4 arcmin) outside the real limb; the limb tracker had fitted 6607 px (optics 4950) before #745; "Moon edge not in view" not checked |
| 3. No false dark on the Moon (#217) | not checked | the notes do not say how long the Moon was tracked without a false lost |
| 3. A real shadow counts as dark (#217) | **passed** | tracking_lost 03:45:03 UTC, found again 03:45:39 UTC (38 s of dead reckoning), guiding went on, error 87 px after |
| 4. Calibrate on the anchor (#129) | partly | three refusals in wind (axes 40 degrees apart, residual 20 percent), then axes 75.4 degrees (rates 81 and 42 px/s); a second field gave 90.0 degrees, 83.5 and 86.3 px/s |
| 4. Guide at least five minutes (#129) | **not settled** | 50 to 124 px (mean 104) before recording, 66 to 69 px at rest, 17 -> 131 -> 100 px over 3 min with defaults; learned drift about 1.9 px/s |
| Aggressiveness (#746) | firm better | level 100: mean 63 px, max 83; level 35: mean 106, max 150 (bursts of 150 frames every 130 s); levels 70, 15, 0 not tried |
| Guider priority (#747) | works | 300-frame recording while guiding: 95 px while recording, 97 px mean and 108 px worst while writing (before: 247 px), 0 late frames |
| 5. Recording and stack | passed | 300 frames at 19.9 fps, 0 dropped; flush about 110 s; 30 of 300 frames kept, stack 136 s (0.257 s/frame); no patchwork, craters sharp; seeing: 103 of 300 frames good, jitter 1.8 px |
| 5. Colour histogram and white balance | not done | the stack is not white balanced by design (ADR 0041): plane medians R 2231, G 2985, B 3490 |
| Plate solve (#225) | **failed** | Uranus (video mode, then a 10 s still at gain 450) and M45 (10 s still): no solve, no star count reported |
| Guiding on Saturn (planet profile, Moon calibration) | **failed** | error 5 to 59 px in 90 s, then 55 to 80 px |
| Restart | found a gap | SIGTERM is not handled, so a restart skips the shutdown; the exposure fell from 12.8 to 7.8 ms twice with no restart |

Next Moon night (the owner): without the multiplier (1500 mm, field about 26 arcmin), the levels 70, 15 and 0, the Maksutov flat and dark, manual white balance.
