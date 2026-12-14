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
