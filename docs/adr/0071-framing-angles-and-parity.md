# 0071. Framing angles and parity

- Status: Proposed (a convention, written before any framing code; it changes no code)
- Date: 2026-12-16
- Related: [0045](0045-rotators.md) (the sky angle and the mechanical angle), [0070](0070-go-to-a-coordinate-the-server-is-the-authority.md), `crates/server/src/platesolve.rs` (`rotation_deg`)

## Context

The sky's Frame panel draws the rectangle of the camera on the map and lets the person turn it ("Camera angle"). The same angle exists in three other
places with three habits: the rotator reports a mechanical angle and keeps a sky offset (0045), a plate solve says "up is -179.93 degrees E of N"
(`solve-field`'s own words, read as `Solution.rotation_deg`), and a chart can show the sky as the eye sees it or as a diagonal shows it. A framing
panel that mixes them draws a rectangle that is turned the wrong way, and the error is silent: a rectangle that is 90 degrees off looks plausible.
The number the person types, the one the rotator is asked to reach and the one a solve measured must be the same number.

## Decision

1. **Position angle.** The angle of a camera is the **position angle of the top edge of its picture**: the direction of "up" in the picture, measured on
   the sky **from celestial north, through east**, in degrees. 0 is north up; 90 is east up. Positive is toward east. The server stores and sends
   the angle in `[0, 360)`, wrapped (a solve's -179.93 is 180.07); the page may show `-180 to 180` for a stepper, never a second convention.
2. **The same number everywhere.** The solve's `rotation_deg` is this angle and is used as it is, wrapped. The rotator's *sky angle* of 0045 is this
   angle (the mechanical angle plus its offset, in the direction the person chose); the framing panel starts from the rotator's sky angle when there is
   one, else from the last solve's, else asks. No place converts to "clockwise", "counter-clockwise" or a mount-relative angle; the words "counted from
   north towards east" are the only wording of the hint, one key.
3. **Parity** is whether the picture is a **mirror image** of the sky as seen from the ground, **normal** (no mirror) or **mirrored** (one reflection:
   a refractor or SCT with a star diagonal, an off-axis guider). It is a property of the optical setup (a setting of the setup, `normal` by default),
   and a solve measures it (its determinant); the framing panel uses the setup's, and says "mirrored" when it is. It never changes the angle's
   definition: the top edge's position angle is the same number in both.
4. **What is drawn.** On the chart the sky is drawn as the eye sees it: north up, **east on the left**. A normal picture at angle *A* is drawn as a
   rectangle whose top edge points *A* degrees from north toward east, which on that chart is **counter-clockwise** by *A*; its north arrow points
   *A* degrees clockwise from its own top, its east arrow 90 degrees counter-clockwise of north. A **mirrored** picture draws the same rectangle (the
   frame is the same area of sky) with the east arrow on the **other side** (90 degrees clockwise of north): parity changes the compass of the picture
   and which way the picture's own image would be read, never the area it covers.
5. **Field of view is the setup's, rotated, not parity-dependent.** The rectangle's width and height are the sensor's long and short sides at the
   setup's scale; the angle turns it; a 90 degree angle swaps what is left-right on the sky.
6. **Rounding and range.** The angle is a number with one decimal at most on the wire and on screen; the stepper moves by 1; a typed value outside
   `[-360, 360]` or not finite is refused with a message that names the value, the server wraps anything accepted.
7. **The label's words** (keys, one sentence each, ADR 0053): "Where the top of the picture points, counted from north towards east." and, with a source,
   "It started at {angle}°, the angle the last plate solve measured: the camera is there now."

## Alternatives considered

- **Clockwise from north** (the compass habit). Rejected: a plate solve and the rotator work in position angle (east of north), and a chart with east on
  the left makes "clockwise" ambiguous the moment the chart is flipped.
- **Angle relative to the mount** (field rotation, the rotator's mechanical zero). Rejected: it changes with the pier side and the hour angle; the person
  wants the sky's, and 0045 already keeps the offset per rotator.
- **Parity inside the angle** (a negative angle for a mirrored picture). Rejected: one number, one meaning; a mirrored solve is the same area of sky.
- **Two numbers in the panel** (rotator angle and framing angle). Rejected by the usability review: one control, one number, and "Match the camera".

## Consequences

- Easier: a solve, the rotator and the frame can be compared with `==` after wrapping; a test can pin the drawing with a known solve (a fixture with
  `up is -179.93 degrees E of N` draws the rectangle upside down, north arrow down).
- Harder: a setup needs a parity setting before a refractor with a diagonal is framed correctly; until then the panel says "normal" and a mirrored
  setup's compass is the mirror of the truth (stated in the guide).
- To watch: `solve-field`'s own sign convention against a real solve (checked on a fixture here, not on the sky); the first framing pull request pins
  the drawing with a test of each quadrant and both parities.
