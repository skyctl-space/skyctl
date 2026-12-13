# 0049. The guider raises its own pulse speed when its pulses saturate

- Status: Accepted (simulators and unit tests only; not yet run on a real mount)
- Date: 2026-12-13

## Context

After the meridian flip of 2026-12-13 the Sun drifted about 1 px/s along declination (a polar alignment error). A correction was one pulse of at most 1.5 s (`max_pulse`) at 0.2 times sidereal, about 2.5 px, every nine seconds or so, against 9 px of drift between corrections. The error grew from 9 to 38 px and the divergence rule stopped guiding, which was right to do but was the wrong outcome: the mount was moving the way the calibration said, the pulses were just too small. The owner then raised the guide speed to 0.5 by hand and the guider held.

## Decision

The guider counts, per axis, the judgements in a row in which the pulse it needed was longer than `max_pulse` allows and the error along that axis is on the same side of the target as at the previous capped judgement (a drift the pulses cannot keep up with leaves the error on one side, while a calibration that under-estimates the axis rate, like the declination rate of 8.7 px/s against 14.8 in the cloud-made calibrations of 2026-12-13, saturates too but overshoots so the error flips side, and a faster pulse would overshoot more; a flip restarts the count at one). After two (`BOOST_AFTER`) it raises that axis's speed to what the capped pulse needed, by at least a factor 1.5 (`BOOST_STEP`). The ceiling is `fast_speed` (the speed the user has already allowed for large errors, 0.8 by default), never above the mount's guide-rate limit of 0.9 and never below the user's own speed. After three judgements in a row in which the pulses would still fit at the previous step with room to spare (under 80 percent of `max_pulse`), the speed goes back one step; it does not hunt. A judgement inside the dead band counts as a judgement that needed no cap, so the speed falls back when the drift stops. The calibration scales linearly with the speed (rate times speed), so no new calibration is needed. Judgements made for a large error (above `fast_above_px`, already at the fast speed) neither count nor change anything. Every change is a `guide_boost` event (axis, `from_speed`, `to_speed`, the offset, the user's speed). `GuideParams::self_boost` (on by default, not in the settings page) turns it off.

The divergence rules are untouched and count the same judgements as before: the raise looks only at how long the pulse had to be, never at the sign or the size of the error, so a calibration with a wrong sign grows the error exactly as fast as before (more pulse, more of the wrong way) and is stopped after the same three growing judgements. A closed-loop test (a reversed declination axis and a drift that makes the pulses saturate) checks that it is stopped within one correction of what it was without the raise.

## Alternatives considered

- Raising the user's `speed` setting for good: hides the user's choice, and a faster speed is worse for the seeing-sized errors it was lowered for.
- A longer `max_pulse`: a pulse longer than the interval to the next judgement leaves the averaging window full of motion; speed raises the rate without that.
- Raising on the first capped judgement: one capped judgement is often a passing excursion.

## Consequences

A steady drift that was beyond the loop is now held, in the simulator at about 10 px against about 20 without the raise (a steady offset of a few pixels more than the dead band remains: the loop is still proportional). A raised speed costs a little more image motion per pulse. The Saturn-session test of the planet tuning measures the Sun's loop without the raise (`self_boost: false`) so that its scenario still shows the steady offset it was written for. Not yet run on a real mount.
