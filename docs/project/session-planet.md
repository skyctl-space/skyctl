# Checklist: the next planet session

A clear night with a planet (Saturn or Jupiter, Mars when it is up) on the ASI533MC and the C11, or the camera you will use. Most of this is **wanted for 1.0**, not a gate (see the [plan](plan-1.0.md)); it also feeds the planet half of the profile that was verified on Saturn on 2026-12-06 and 07. The older notes for a night session are in [What to test on the next sunny day](next-sunny-day.md#a-clear-night-with-the-asi533mc-on-the-c11).

## Before you start

- [ ] **Session log on** (More > Logs), again after any restart.
- [ ] Profile **Planet**. Site and clock set and synchronised.
- [ ] The camera on one blue USB 3 port, the drive on the other; free space of at least 30 GB.
- [ ] Offset and black level: cap on, 16-bit, the exposure you will use; raise the offset until the sky's black peak clears the left edge of the histogram.
- [ ] A dark and a flat for this camera and train (a flat for the planet train, darks at the planet's exposure and gain).

## 1. Go to the planet and the rate (#89 is closed; this is a quick look)

- [ ] Aim > Go to > the planet. Tracking switches on at the sidereal rate. Over several minutes the planet stays in the frame.
- [ ] Pointing offset (0.23.0): centre the planet and tap the chip *Centre the planet, then tap here*. A planet's centroid counts for less than the Sun's or the Moon's limb. Write down the offset shown on the Aim tab.
- [ ] After a restart of the service the screen still shows the rate the mount holds.

## 2. Tracking and guiding on the planet

- [ ] The planet locator holds a planet of about 25 to 40 px in a region of about 512 x 512.
- [ ] Calibrate, then Hold position. Read the averaged guiding error (the 2026-11-29 Saturn night gave 10 to 12 px; the integral term of 0.19.0 should do better). Write down the dead band in use.

## 3. Focus (EAF, #153)

- [ ] Focus assist on, turn the focuser in small steps through focus and back, waiting two or three bursts at each position; write down the score at each step.
- [ ] If the EAF is connected: let the temperature log run over the session (#153 wants the position against the temperature).

## 4. Recording and stacking colour (#369)

- [ ] A burst of 60 to 90 seconds in a region of about 512 x 512 at 16-bit (the drive writes fast enough on USB 3; keep bursts under the buffer).
- [ ] After each burst, make a stack (or stack from memory): it is **colour**, the colours are plausible (the stack is not white balanced), no checkerboard or zipper pattern, no colour fringes on the limb.
- [ ] The stack's FITS header says it is colour and which Bayer pattern.
- **Passed when:** a real colour burst stacks cleanly. This closes [#369](https://github.com/skyctl-space/skyctl/issues/369) (with a Player One Uranus-C Pro or the ASI533MC).

## 5. Seeing across bursts (#122)

- [ ] Record five to ten bursts of the same planet over some minutes and stack each one separately. Write down which look best and which look worst, and whether the numbers in the manifest (`sharp`, `quilt`, `noise`) agree with your eye. This is the data for choosing bursts by seeing.

## 6. The image scale and the Barlow factor (#125)

- [ ] Aim at a bright star near the celestial equator, tracking off, record 20 seconds at a short exposure. Note the drift and the pixel scale it implies, and compare with the optical setup's value.

## 7. Binning and the frame rate (#227, ASI533MC)

- [ ] Frame rate at each binning for the same region. Write them down; 12.6 fps at every binning was the 2026-12 finding.

## 8. If time allows (not wanted for 1.0)

- [ ] Plate solving at a shorter focal length with the longer Still exposure ([#225](https://github.com/skyctl-space/skyctl/issues/225)); Moon in the same night: use the [Moon checklist](session-moon.md).

## After the session

- [ ] Copy the session log and the stacks' `manifest.json` off the Pi.
- [ ] Run the `session-debrief` skill: it reads them read-only, comments on the issues and updates the [plan](plan-1.0.md).
