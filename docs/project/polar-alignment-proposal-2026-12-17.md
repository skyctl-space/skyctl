# Polar alignment from plate solves: proposal and first implementation (2026-12-17)

Why: on the moon night of 2026-12-17 the mount was only roughly aligned, and the pointing error changed across the sky (a Go to Saturn landed 30 arcminutes off after a one-point offset learned on the Moon). A one-point offset cannot fix a polar error; the cure is to align the axis. The app already solves pictures, so it can measure the error.

## The method

The camera is fixed to the mount. When the mount turns about its right-ascension axis, the direction the camera looks at moves on a small circle about that axis. The declination axis is never touched.

1. **Measure.** Solve the picture at three positions of the RA axis (the mount's own position, then 20, 40 and 60 degrees of RA toward the east, a Go to to the same declination each time, a still exposure and a solve at each). The three solved centres, converted to the horizon frame at the time of each picture (with refraction added to the altitude: the camera looks along the apparent direction), are three points of the circle. The axis is the normal of the plane through them (a least-squares plane when there are more).
2. **Compare with the pole** (the visible pole, raised by its own refraction): the error is two numbers, how many arcminutes to raise or lower the axis and how many to move it east or west, plus the total.
3. **Adjust, with live feedback.** The person turns the altitude and azimuth knobs. The mount keeps tracking. Each new solve (one picture) is compared with where the picture would point had the knobs not been touched (the last point turned about the old axis at the sidereal rate). The difference is a small rotation of the whole mount about the vertical (azimuth knob) and about the east-west line (altitude knob): two unknowns, two coordinates, solved by Newton's method. The new axis, and the error left, follow. Repeat until the error is small (a few arcminutes).

A constant error in the clock or in the time of the picture is harmless to first order: it turns the whole sky about the pole, and the axis is near the pole. The scatter between pictures matters (1 second is 15 arcseconds).

## What it needs

- **A field that solves.** The three solves must work, and with few stars they do not: a field under 6 arcminutes is refused, under 10 arcminutes the plan warns (4125 mm on an ASI533 is 9.4 arcminutes: take the multiplier off, about 26 arcminutes at 1500 mm). The solve itself says how many stars it found and how many it needs (`solve.few_stars*`). The optics must be known (the scale).
- **A site and a clock** (the horizon frame needs them) and a mount that reports its position and takes a Go to.
- **Rotation about the axis: 20 degrees between pictures, 60 in all.** The accuracy of one measurement is a few arcminutes (a solve good to 0.5 arcminute over a 40 degree arc gives an axis good to about 3): measure again after the adjustment to confirm it. Less than 15 degrees of turn is refused (the circle cannot be told from a line); more turn gives a better axis. The picture must be more than 10 degrees from the pole (the circle is tiny there) and the declination at most 70 degrees; the plan keeps all three points at least 25 degrees high.
- **Safe moves.** The plan is moves in RA only, toward the east, away from the meridian, none more than 5 degrees past it (the AM3 and AM5 stop tracking shortly past it and a flip is not a move to ask for here), none farther than 100 degrees east. The Go to between positions is the existing Go to to a coordinate (ADR 0070): the server is the authority, the Sun guard applies (at night it does not bite, but it still applies), and each move is confirmed by the person in the inline confirmation. **The routine never moves the mount by itself**: the routes below only compute.
- **Tracking on during the adjustment** (or off: the answer says which was assumed).
- **Not near the zenith or the east-west line** while adjusting: there the two knobs cannot be told apart; the answer then says so instead of guessing.

## What is built

- `crates/server/src/polar.rs`: pure functions (the horizon frame, Bennett refraction, the plane fit by Jacobi eigen-decomposition, the error, the live adjustment, the plan) with unit tests on synthetic geometry (an axis with a known error, pictures generated from it, noise of half an arcminute, a southern site, the signs of the knobs, every refusal).
- Routes (all arithmetic, no side effect, tag `read`): `GET /api/polar/plan` (from the status: the mount's position, the field of the optics, the site), `POST /api/polar/measure` (three or more solved points), `POST /api/polar/adjust` (the measurement's axis and last point, a new solved point).
- The panel: a section of the Aim tab, **Polar alignment**, with the three steps (Expose and Solve, Go to the next position with the inline confirmation, the readout of what to turn). Strings by key; greyed with their reason when there is no mount, no site, no solver or the field is too small.

## What is not decided or not done

- The panel reads each solve from `status.solve` (`at_unix` minus `seconds` is when the picture was handed to the solver: the picture is a few seconds older). A frame time in the status would be better (engine change, not in this lane).
- Refraction uses Bennett's formula at standard pressure and temperature (about an arcminute at 41 degrees of latitude); no weather input.
- A drift method for the final arc-minutes (as PHD2 does) is not built.

## Tested only on simulators

The maths against synthetic geometry and the routes against the status of the simulators. Nothing was run on a real mount or a real sky: see the entry in [hardware-checklist.md](hardware-checklist.md) (check the signs of the knobs on a real mount first with a deliberate 0.5 degree error, and that the error read after the adjustment agrees with a drift measurement).
