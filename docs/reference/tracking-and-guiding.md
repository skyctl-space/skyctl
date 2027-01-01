# Tracking & guiding

How SkyCtl follows the Sun and corrects drift. Controls: [Track tab](../guide/track.md). Decisions and rationale: [ADR 0008](../adr/0008-solar-tracking-and-guiding.md).

## Tracking modes

| Mode | Use when | How it works | Limits |
|---|---|---|---|
| **Disc edge** (limb) — default | whole or partial disc, some limb in view | fits a circle to the visible limb; the radius is locked (from you, the Optics setting, or the first fit) and only the centre is refined | needs a reasonable arc of limb; a radius guessed from a short arc is imprecise, so set the optical setup |
| **Feature** (anchor) | field entirely on the disc, or following a sunspot/filament/plage | 64×64 block matching within ±20 px, coarse-to-fine | needs structure with some spatial correlation; the reference block is not refreshed |
| **Full disc** (centroid) | whole disc in frame | centroid of the bright region, plus disc radius | the whole disc must be visible, else the centroid is biased |
| **Planet centroid** (`planet`) | the Planet [profile](../guide/profiles.md): a small bright disc on a dark sky | centroid of the brightest small disc (`locate_planet`), searched near where it last was | needs the planet clearly above the sky noise; the disc-edge and full-disc modes are greyed in the UI for this profile |

**Finding the disc.** Sky and disc are separated with an Otsu threshold on a log-intensity histogram, which copes with H-alpha images where bright plage and prominences raise the peak and dark filaments lie inside the disc. If the frame does not show two clearly different populations (e.g. a field wholly on the disc) SkyCtl says there is no limb in view. See [ADR 0013](../adr/0013-partial-disc-first-tracking-and-optics.md).

**Optics (the optical setup).** Focal length (with an optional Barlow/reducer factor, so you do not have to work out the effective focal length yourself) and pixel size give the image scale and, with the Sun's apparent size today (≈ 943–976″), the expected radius in pixels, which makes partial-disc fits much more reliable. A measured radius that disagrees by more than 10 % is flagged (wrong focal length, reducer, binning).

Frames where the measurement jumps by more than half a disc radius are treated as artefacts and ignored. If the target disappears the tracker reports *lost* and keeps trying.

### What magnification does my Barlow or reducer really give?

The factor printed on a Barlow or reducer is only nominal. It holds for one spacing between the lens and the sensor: extra extension between a Barlow and the camera raises the real factor, and a reducer gives its stated factor only at its specified back-focus distance. Your optical train decides, so SkyCtl measures it instead of trusting the label:

- Whenever part of the Sun's limb is in view, it fits the limb and compares the Sun's **measured radius in pixels** with the radius your optical setup predicts. If the data disagree, the data win (the fit residual of both radii is compared), and the Optical setup section (More tab) shows the **effective focal length and the real Barlow/reducer factor** that explain what the camera sees, for example *entered 3.0×, measured 3.35× (≈ 1170 mm)*.
- *Use measured* applies that factor to the optical setup in use, so the image scale, the expected Sun size and the centring aids agree with reality.
- If the measured factor is higher than the label says, the lens-to-sensor spacing is larger than the design spacing; shortening it moves the factor back toward nominal (and the reverse if it is lower).

This needs the telescope's native focal length and the camera's pixel size (reported by the camera) to be entered correctly, and some limb in view. API: `status.optics.measured_radius_px`, `suggested_effective_focal_mm`, `suggested_multiplier`.

## Eclipses and the Moon by day

With the Moon across part of the Sun the lit part's centre is not the Sun's: the disc's own edge is fitted instead, the Moon's disc is drawn on the outline (the Sun's whole disc dashed, the lit edge solid, the Moon's circle dashed amber, dotted when it is carried on without being seen), and in totality the guider and the outline carry on at the drift learned before it (so start guiding at least a minute before the Moon arrives). The daylight Moon in a long lens has its own detector. See [Tracking algorithms](../project/tracking-algorithms.md).

## One model of where the Sun is

Everything that needs the Sun's position uses one model (it is also the model of the Moon or the planet: the [profile](../guide/profiles.md) only chooses which measurer feeds it, and the expected size comes from the Sun's, the Moon's or the planet's apparent radius): the Sun outline, the tracking circle, the coronagraph mask and the guider. It is a smoothed centre and radius with a drift velocity, corrected only by measurements that agree with the prediction:

- a measurement close to the prediction counts in full, one further away counts less, one far away is set aside (shadows, cloud, a flapping fit),
- if the set-aside measurements keep agreeing with each other for a while the Sun really moved (a slew, a re-aim) and the model re-locks there,
- the drift is the least-squares slope of the last 90 s of accepted measurements, and a long-term drift is learned in good conditions (it turns over with a meridian flip),
- with no usable measurement at all it keeps predicting, so the mask survives a cloud, a tree or an eclipse.

The detector under it is brightness-independent: dim frames are brightened after removing the sensor's black level, the limb is the edge between the black sky and anything brighter (shadows included), and the limb points are filtered by RANSAC so a shadow edge cannot pull the circle. Light that drops a hundredfold in seconds (palm-tree shadows, measured on 2026-11-22) still gives the same circle.

## Calibration

**Yes: the mount's axes have to be mapped to the image once.** Which way "RA+" moves the image depends on how the camera is rotated on the scope, so SkyCtl measures it instead of assuming. With solar tracking on, it looks at the Sun for 1.5 s, guides the primary axis at 0.5× sidereal for 4 s, waits 1.5 s, and measures how the position moved; then the same for the secondary axis. Start and end positions are **medians** of the last second or so, so one bad frame cannot spoil it. The two unit vectors give the image→axes matrix and the two rates (image pixels per second at 1× sidereal). It fails with a message if the image moves less than 5 px, or if the axes come out nearly parallel. The result is shown in the Tracking panel.

**The mount ends a guide command by itself after 3 seconds** (the AM3 takes `:Mge3000#`-style timed pulses). The calibrator therefore re-issues its move every 2.5 s; before 2026-11-22 it held one command for 4 s and under-read the rates by a quarter.

**When to recalibrate.** Redo it after rotating the camera or diagonal, after a **meridian flip** (the directions turn over: the real mount's image rotated by about 209 degrees). In alt-az mode see below. Disconnecting the mount discards it.

**Timed pulses (`Mount::pulse_guide`, stage 1 PR 22b).** A required driver method that sends a guide pulse the mount ends by itself (signed milliseconds per axis, one guide rate): ZWO `:Mg<dir><ms>#` in chunks of at most 3000 ms, iOptron and OnStep what `guide_for` sends (OnStep refuses over 2500 ms, iOptron over 99,999 ms), the simulator moves the image exactly, Sky-Watcher answers `Unsupported` (its board has not been measured). A driver never falls back to an open-ended move. Nothing calls it yet: the solar guider keeps `guide` and `guide_for`. See [the ZWO protocol note](../project/zwo-ble-protocol.md) section 8b.

**ZWO AM3 notes.** The AM3 has a single guide rate (0.1–0.9× sidereal), so both axes guide at the same speed; calibration uses 0.5×. Measured on the real mount: about 15–19 px/s per 1× on the primary axis and 8–14 on the secondary at 0.78″/px.

### Alt-az mounts

A mount that says it is in alt-az mode (`status.mount.alt_az`: a ZWO AM3/AM5 or OnStep set up that way) is handled as follows. An equatorial mount is handled exactly as before.

- **Calibration.** The two directions stay put in the picture all night (the camera is fixed to the tube and there is no pier side), so a calibration is saved with no side, comes back after the meridian as it was and is never turned over. It is not used on an equatorial mount, and an equatorial calibration (or one an older version saved) is not used in alt-az mode: calibrate again.
- **Azimuth gain.** An azimuth turn moves the sky by cos(altitude) of itself. The calibration keeps the altitude it was made at (`altaz.altitude_deg`, needs the site) and the guider scales the azimuth rate by cos(altitude now) / cos(altitude then).
- **Zenith.** Above 80 degrees of altitude no calibration is started and guiding sends nothing (a status-bar message says so); it goes on below 79.5 degrees. The guider events are `guiding_zenith_pause` and `guiding_zenith_resume`.
- **The meridian.** The altitude axis turns round there, where the gears' play shows as a short stall or jump. The calibrator clears the play before it measures the altitude axis (on the Moon it always did), and the report gives it (`backlash_px`). There is no backlash compensation in the solar guider.
- **No meridian flip** (automatic or by hand), **no pointing offset** (it is kept per side of the pier), and the path of a Go to is not judged against the setup's limits (the target still is).
- **No long exposures.** The field turns while they run, so star guiding, the Guiding Assistant and deep-sky runs are refused. Short planetary and solar videos are fine; the field turns by some 16 degrees an hour on the meridian at 45 degrees of altitude (latitude 40), which a time-lapse or a mosaic would show.

A Celestron (`celestron` driver) reports alt-az from its hand control's tracking mode and takes guide pulses only if its motors do ([Hardware](hardware.md#celestron-mounts)).

Tested on the simulator only (`SKYCTL_SIM_MOUNT_ALTAZ=1`, `scripts/sim/altaz-planet.sh`).

## Guiding

The guider corrects the mount's drift, not the seeing: it averages the position over a window (10 s), ignores offsets inside a dead band (3 px) and sends gentle pulses (0.2× sidereal; 0.8× while the offset is over 20 px), one axis at a time, then waits for a fresh average. Pulses are chained commands of at most 2.5 s each, because the mount stops a longer one by itself.

- **It only sees trusted positions.** Measurements the Sun model rejects never reach it.
- **Drift feed-forward.** While guiding works, the guider learns the mount's *unguided* drift (position minus the motion its own pulses caused, over the last few minutes). Corrections then aim where the Sun will be half-way to the next judgement, so a steady drift does not leave a steady offset.
- **Dead reckoning.** If the Sun cannot be seen (cloud, trees, an eclipse) and the drift is known, the guider keeps running on the last good position moved on by that drift and by its own pulses. It gives up and pauses after 45 minutes (a total solar eclipse hides the Sun for up to 7.5, and the tracker hands over below a quarter of the light, about 12 minutes before and after), or when its corrections have moved the picture by more than twice the target's radius (at least 300 px), or when the mount stops tracking. The outline on the picture follows the same estimate while the target is hidden. How all of this works and why: [Tracking algorithms](../project/tracking-algorithms.md).
- **Lane recordings.** Only the shortest non-masked lane (the disc lane) is measured, in short bursts with long gaps. The guider averages each burst and judges once when it ends; the pulse then runs during the long-exposure lane. A large offset (over 40 px) must be seen in two bursts before it is acted on, because the scope has been seen sliding hundreds of pixels and coming back on its own. The long-exposure frames move the Sun model between bursts by their frame-to-frame displacement, so the outline and the mask stay on the image.
- **Tuning** is under *Guiding settings* in the Track tab.

## Status

Tested against simulators, including closed loops with drift, a shadowed disc, a Sun hidden for minutes and lane recordings. On a real sky (2026-11-22, white-light and H-alpha) the old version let tracker outliers into the guider (median error 37 px, spikes to 1470 px in shadows); this version has been through one session. After the polar alignment was corrected the measured unguided drift fell from about 1.5 px/s to 0.14 px/s. Field rotation and backlash have not been studied.

## Real-length pulses, the planet range and the Dec drift (issues #540, #773, #541; simulators only)

**Real-length pulses over USB** (*Guiding settings > Real-length pulses*, off by default, `PUT /api/guiding/real-pulses`). The 0.4 s cap on every guide pulse was found over Bluetooth (stuck pulses come with that link); over USB there were none in about a thousand. With the setting on and the mount on a USB link, a pulse is as long as the calibrated rate asks, up to 2.5 s near the target and 5 s beyond three dead bands (`REAL_PULSE_CAP`, `REAL_PULSE_CAP_FAR`), sent as commands of at most 2.5 s re-issued back to back (`MAX_PULSE_CHUNK`: the AM3 ends a command by itself after 3 s). Everything else is as before: the judgement, the dead band, the gain and the 55 percent cap per cycle, the settle, the back-off, the confirmation of every pulse end. Over Bluetooth, or with no known link, the short pulses stay whatever the switch says. In the closed-loop simulator (`real_length_pulses_keep_up_with_a_drift_the_capped_pulse_cannot`) a drift of 2 to 4 px/s leaves a median error of 10 to 18 px with real-length pulses against 16 to 32 px capped, and at 4 px/s the capped guider stops on a divergence. Not yet measured on a real USB mount: the hardware checklist says what to compare with 2026-12-29 (median 18.1 px, p90 32.1).

**The Planet profile has its own range.** The planet profile's limits (`GuideParams::planet`) bring what was saved for the Moon (25 s window, 25 px dead band, gain 0.3, fast above 80 px) back to at most 10 s, 4 px, a gain of at least 0.55 and fast above 25 px, and the Aggressiveness slider on a planet (`Baseline::Planet`) runs from those numbers to the Sun's firm end. On the Saturn session's numbers (90 px/s at 1x, a drift of 1 px/s, the Moon's saved settings) the simulator reproduces the 55 to 80 px (mean 74 px) and the planet range holds about 11 px (about 5 px with real-length pulses).

**The Dec drift.** While guiding, the Hold card says *Drifting N px/min in Dec* from the learned drift (`status.guiding.dec_drift_px_min`); a drift over 3 px a minute (2 arcseconds a minute where the scale is known) in the same direction for five minutes adds one status-bar line, *Steady drift in Dec: a better polar alignment will reduce it* (`polar_advice`; a reading under 70 percent of the threshold or a change of sign ends it). Not shown on the Moon profile, which moves in declination by itself, and never at the start of a session.
