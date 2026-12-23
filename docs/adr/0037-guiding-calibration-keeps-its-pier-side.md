# 0037. The saved guiding calibration keeps its pier side

- Status: Accepted (simulators and unit tests only)
- Date: 2026-12-09

## Context

The guiding calibration (which way each mount axis moves the picture) was saved by camera, optics and mount (ADR of issue #99) and restored after a restart. A meridian flip turns the picture by 180 degrees and the app turns the calibration in memory, but the file kept the pre-flip one. On 2026-12-09 the Pi restarted 7 minutes after an automatic flip, the pre-flip calibration was restored and guiding restarted with it: every correction pushed the wrong way and the error grew from 74 to 107 px in 50 s until the owner stopped it (issue #304).

## Decision

1. The file (`guiding_calibration` in the config) also holds `side`, `east` or `west`: the sign of the mount's hour angle when it was saved. A flip that turned the mount over saves the turned-over calibration over the file with the new side. The flip record (`last_flip`) gets `finished_unix`.
2. On restore the mount's side is read the same way, with no answer within 3 minutes of the meridian or when the position is unknown. Equal sides: restored as saved. Different sides and a flip that turned the mount over finished after the file was saved: restored turned over (and saved so), and the notice says it. Anything else (a file without a side, an unknown side, different sides with no flip on record): not restored, a warning says why and to calibrate again. Guiding never starts from a calibration of the other side.
3. The divergence watchdog of the guider gets a second rule, a steady growth of the offset over a few corrections within a minute and a half, because judging once per burst made three growing judgements in a row too slow.

## Alternatives considered

- The pier side from the mount's flags: the AM3 `:GU#` flags changed at the flip (`NGM010000211` to `NGM010000291`) but which character means the pier side is not documented, so nothing decides on it. When it is confirmed, `Side` can come from it with the same file format.
- Keeping both sides in the file: a second copy adds nothing, the turned-over one is derived (both directions reversed, except on a mount whose declination guide command follows the pier side: the ZWO AM3, where only the right ascension direction reverses; measured 2026-12-12 and 2026-12-13, see the addendum).
- Turning over whenever the sides differ: a mount left unflipped past the meridian has a positive hour angle on its first side; the flip record is the evidence that it really turned.

## Consequences

An older file (no side) is refused once and the user calibrates again. A manual flip done while the app was off is not known: the side by hour angle then disagrees with the file and, without a flip record, the calibration is refused rather than guessed. The watchdog stops a wrong orientation within about 90 s of corrections.

## Addendum, 2026-12-13: the declination direction on the ZWO AM3

Two real flips of the AM3 show that a half turn of the picture does not reverse both guide directions. Calibrations made before and after the flip of 2026-12-12 (the Sun, the same set-up): the right ascension direction turned by about 154 degrees, the declination direction by about 7. On 2026-12-13, after the automatic flip, the app's turned-over calibration (both reversed) made the declination corrections push the Sun the wrong way: measured against what the calibration predicted, the picture moved +1.20 times along the right ascension pulses and -0.83 times along the declination pulses (six corrections), the guider's gain was negative on every response and its divergence rule stopped it. A calibration the owner made on the new side minutes later agrees: right ascension (-0.39, -0.92) against (+0.61, +0.80) on the first side (reversed, within the noise of a partial limb), declination (-0.81, +0.58) against (-0.83, +0.56) (the same). The AM3's declination guide command changes sense with the pier side, which cancels the half turn of the picture (PHD2 calls the setting "reverse Dec output after meridian flip"). The turn-over of a calibration therefore asks the mount (`Mount::dec_guide_follows_pier`): the ZWO driver says yes (the AM5 is assumed the same, not measured) and only the right ascension direction is reversed; every other mount keeps the rule above until it has been measured. A calibration turned over by the app is still a good first guess, and a fresh calibration on the new side is better.

## Addendum, 2026-12-13: a calibration that did not come back is refused

The same session showed two calibrations made under cloud, with only a partial limb in view, accepted although the target came back 19.5 and 21.3 px from where it started after moves of 31.8 and 33.6 px (61 and 63 percent of the smaller move; the declination rate came out 8.7 and 9.5 px/s against 14.8 in clear light), while a clear one came back within 2.4 px after 32.2 px (7 percent). A calibration whose return residual is more than `CAL_MAX_RESIDUAL_FRACTION` (half) of the smaller of its two moves is now refused: it is not saved, the one in use is kept and the message says to calibrate again in steadier light with more of the Sun's edge in view. Half, not a third, because the sky's own drift leaves a residual that is not the picture's fault (a simulated 0.47 px/s, a rough polar alignment, gives 37 percent over the 30 s of a calibration); the cloud cases sit above 60 percent. A calibration started with only a short arc of the limb in view (a partial fit whose radius came from the optics) says so in a warning at the start; it is not refused. The events `calibration_done` and `calibration_failed` carry `residual_fraction` and `residual_limit`.

## Addendum, 2026-12-23: a saved calibration that may no longer fit

The rig was taken apart and built again with the same camera, telescope and mount names; the day before's calibration came back about 16 degrees off and nothing said it might be. The app cannot see a camera turned by hand. It doubts a restored solar, Moon or planet calibration when the computer was started again since it was made (the Linux boot id), when it was made or last checked 12 hours ago or more, when the camera was away for 10 minutes or more while it stayed in use, or when it was made with a rotator and none is connected. A rotator that turned more than 3 degrees since is not a doubt: the calibration is not used.

A doubted calibration is used (the person asked for no new one) with a warning, and each of the person's own guiding corrections is compared with it: at least four corrections expected to move the picture 2.5 px or more (with the drift measured in the quiet before each taken out), answered by at least half that. 30 degrees off or less: checked, and stamped again. 40 degrees or more (with three of them each that far): guiding stops, the calibration is removed and the person is asked to calibrate. No mount move is added for the check. An error such as the 16 degrees measured is accepted: the guider still converges with it, so the warning is what tells the person to calibrate. A meridian flip's turn-over keeps the stamp. The star guider's calibration (guide camera) has no such doubt yet; its guider has `guide_calibration_invalid`.

