# 0047. Learn the mount's pointing offset per pier side, and search when it is not known

- Status: Accepted by the owner on 2026-12-12. Built in 0.23.0: points 1 to 5 and 7 (learn, keep the jump, apply to Go to and the flip, say so, a Sync clears it) and the Go to prompt chip. Point 6, the search, is built for the meridian flip (the same STOP ends it) and not yet for a plain Go to
- Date: 2026-12-12

## Context

A Go to Sun sends the Sun's true RA and Dec from the ephemeris to the mount as if the mount's own coordinates were true sky coordinates. They are not: the mount's coordinates carry the mount's polar alignment error, and, after a meridian flip, the optical axis not being square to the Dec axis. The app reads the mount's position back every 2 s but keeps the difference nowhere, so:

- the first Go to Sun of the morning lands about a degree off and the owner searches with the hand controller;
- an automatic meridian flip lands the Sun about 1.7 degrees away, four frames at the owner's scale (the frame is 0.46 degrees wide), so the unattended flip loses the Sun (issues #280, #80).

Measured on the real AM3, the Sun, 2026-12-12 (mount coordinates minus the Sun's true position, with the Sun centred; RA times cos dec):

| | RA | Dec |
|---|---|---|
| morning, first side | +0.225 deg | -1.109 deg |
| before the flip, first side, an hour later | +0.211 deg | -1.085 deg |
| after the flip, other side | -0.263 deg | +0.533 deg |
| flip jump (second side minus first) | -0.47 deg | +1.62 deg |

The offset on one side held to about 0.02 degrees over an hour. The saved position before the flip, the Go to target and the elapsed time were all right (the Go to was the saved position to the second, and 181 s moves the Sun under one pixel): the miss is the mount's, not the arithmetic. Split into a part that does not change with the flip (polar alignment, about -0.28 degrees in Dec) and a part that reverses with it (the optical axis against the Dec axis, about 0.8 degrees in Dec and 0.24 in RA). The first part belongs to a set-up (it changes when the tripod moves); the second belongs to the telescope on the mount.

The AM3 reports no pier side (its status flags are identical on both sides in steady state), so the side is the hour angle's sign, as in ADR 0037.

## Decision

1. **Learn.** Whenever the object is centred (tracking on, the mount neither slewing nor pulsing nor flipping, the object's centre within 5 percent of the sensor's short side of its middle, steady for 10 s), keep `offset = mount position - object's true position`, in degrees of RA (times cos dec) and Dec, for the mount and for the pier side it is on (by hour angle, not within 3 minutes of the meridian). It is smoothed over recent values and stored with the time and the number of samples. The object may be the Sun, the Moon or a planet: the error is the mount's, not the body's.
2. **Keep the flip jump.** After a flip, when the object is centred on the new side, keep `jump = offset(new side) - offset(old side)`, the part that belongs to the telescope. It is the second stored value and the one that survives a new set-up.
3. **Apply.** A Go to aims at the ephemeris position plus the offset for the side the mount will take for that target (the hour angle's sign, as the mount does). After a flip, the target is the ephemeris position plus the offset of the new side if one is known; otherwise the position before the flip plus the jump; otherwise as today.
4. **Say so.** The Go to card and the Aim tab say when an offset is in use and how big it is, and the offset can be cleared. An offset older than 12 hours is used and marked, since the polar alignment may have moved; the jump has no age limit.
5. **A Sync clears it.** A Sync changes the mount's own model (issue #157), so the offsets of that mount are dropped and learned again.
6. **Search when no offset is known.** After a Go to or a flip with no usable offset or jump, when the limb has not appeared within 8 s of the mount stopping, look for it: a spiral of short slews around the target in steps of about 0.35 degrees (under one frame), out to 1.8 degrees, waiting 3 s at each step for the tracker to find the limb, stopping at the first step where it does. Any Stop, a mount that stops answering, a limit, a dark picture or the radius being exhausted ends it with a notice that says so; it never runs while a recording is being made by hand, and a flip has already stopped the recording. When found, the app centres the object as it does after a Go to and learns the offset (1).
7. Nothing here moves a mount that the owner did not already ask to move: the Go to and the flip exist; the search is part of them and is stopped by the same STOP.

## Alternatives considered

- **Sync after centring.** The AM3 and iOptron mounts can be told "you are here". It removes the offset of one side in the mount's own model, but not the flip jump, which comes back at every flip, and it changes a model the owner may have set with a hand controller. Offered as it is today; not the answer.
- **Plate solving the star field after the flip.** The Sun has no stars; at night the solver has not yet solved a real sky.
- **A larger search only.** It always works but takes longer and moves the mount more; with a learned offset the first look is right.
- **Ignoring the jump and trusting the owner to recentre.** That is today's behaviour and what 1.0 is meant to remove.

## Consequences

The first Go to of a new set-up still needs the owner to centre the Sun once (or the search to find it), then the offset is known for that side. The first flip of a new telescope on a mount searches; later flips use the jump. Both numbers are the mount's and are stored per mount model and site; a wrongly learned offset (centred on the wrong thing) is cleared by the owner and, if it makes a Go to miss, the search takes over.

To check on real hardware (the 1.0 gate #280): that a day-to-day offset holds for a tripod that did not move, that the jump holds across days, and that the search finds the limb from a 1.7 degree miss and stops where it should. The numbers above are one day's.

## Decided by the owner (2026-12-12)

- The search may move the mount on its own inside the automatic flip (and after a Go to with no usable offset): it is part of the Go to and the flip that were already asked for, and the same STOP ends it.
- The search looks out to 1.8 degrees from the target.
- Centring the Moon or a planet updates the offset too, not only the Sun. A planet's centroid is less precise than the Sun's or the Moon's limb, so it is weighted lower when the offset is smoothed.

## Addendum: an object off the optical axis (2026-12-13)

The offset is `mount position - the object's true position` only when the object is on the optical axis. Pressing **Remember where it is now** with the object further out (up to 0.35 degrees from the optical axis, anywhere in view) now corrects for it: `offset = (mount - truth) + d_sky`, where `d_sky` is the object's position minus the axis on the sky. The guiding calibration says which way the picture is turned: pointing east by `e` moves the object's image by `+primary_dir * k * e` (`k` pixels per degree from the optics' scale), and the object's offset from the axis falls by `e`, so an object at `d_img` pixels from the axis lies at `east = -c1 / k`, `north = -c2 / k` degrees, with `(c1, c2) = img_to_axes * d_img` (`pointing::object_off_axis`; a mount whose positive guide axis is west or south has the opposite sign, `Mount::guide_sky_signs`, only the ZWO driver says). A mirrored picture is covered because the calibration holds both directions. It is tested against an independent model of the camera (rotation, mirror, both sides of the pier). Guards: the calibration must be for the side of the pier the mount is on (measured on it, restored for it, or turned over to it: `cal_side`), the scale must be known, the correction at most 0.35 degrees, and when an offset was learned centred on the same side in the last 12 hours the corrected value must agree with it within 0.1 degrees, or nothing is saved (a wrong sign shows up as a disagreement of about twice the object's distance). Automatic learning keeps its strict centring rule (5 percent); an off-centre value is smoothed in like any other but never becomes the reference. The event `pointing_offset_learned` records `off_centre_px` and `corrected_deg`. Not tried on a real mount: the sign convention rests on the guide commands of the AM3 (`:Mge#` east, `:Mgn#` north) and the safety net above.

**The Dec sign follows the pier on the AM3 (2026-12-13).** Real data showed that the AM3's Dec guide command reverses with the pier side (as PHD2's "reverse Dec output after meridian flip"): `:Mgn#` moves the pointing north on the east side and south on the west side after a flip, while `:Mge#` stays east ([ADR 0037](0037-guiding-calibration-keeps-its-pier-side.md)). The signs used are therefore `(s1, s2 * -1 if the mount's Dec command follows the pier and the side is west)` (`pointing::effective_signs`, `Mount::dec_guide_follows_pier`). Check with the owner's numbers: west calibration measured after the flip, primary (-0.391, -0.921), secondary (-0.813, 0.583), 0.78 arcsec per pixel (k = 4615 px per degree), the Sun at (+379, +726) px from the frame centre. `img_to_axes * d = (-830.5, -66.7)`, so east = +830.5 / 4615 = +0.180 and north = -(-66.7) / 4615 * (-1, west) = -0.0145 degrees. Raw mount minus Sun (-0.209, +0.397) plus (+0.180, -0.0145) gives (-0.029, +0.383), against (-0.03, +0.37) measured with the Sun centred. With the east side's Dec sign the north part would have come out +0.411, the wrong side of the correction. The limit was raised from 0.15 to 0.35 degrees because this real framing is 0.18 degrees off the axis; the 12-hour agreement check stays the safety net.

**Sync uses the same correction (2026-12-14).** *Sync the mount to what is in view* used to refuse an object further than 8 percent of the sensor's short side from the middle, because the mount is told "you point at the object". For a mount that reports its guide signs (`Mount::guide_sky_signs`, ZWO) with a guiding calibration for this side of the pier, a known scale and a correction of at most `OFF_CENTRE_MAX_DEG`, the object may now be anywhere in view: the axis points at `truth - d_sky` (`pointing::apply(truth, -east, -north)`, with `east`, `north` from `off_centre_correction`, the same function and checks as the offset save) and the mount is synced to that position. Other mounts, and a missing or other-side calibration, keep the old refusal. Like a Sync of a centred object it clears the stored offsets (point 5). The reply and the event `mount_sync` carry `off_centre_px` and `corrected_deg`. The 12-hour agreement check of the offset save does not apply (a Sync stores no offset). Tested by pure tests of the geometry on both sides of the pier; the simulator mount cannot report guide signs, so the engine path is not exercised end to end.

## Addendum: the search starts in the dark, within limits (2026-12-15, issue #473)

Point 6 said a dark picture ends the search, and the flip started it only while the picture was *not* judged dark. A Sun out of the frame is a dark picture by the light rule, so on an engine that had run for more than a minute (the light reference had settled) the search never started and the flip gave up after 20 s. **Decided by the owner:** the search starts when the flip has landed and the Sun is not found, dark picture or not, and is bounded by two limits instead.

- It starts 8 s (`FLIP_SEARCH_AFTER_S`) after the mount has settled with the Sun not in view, whatever the darkness judge says.
- It keeps its safety rules: the spiral stays within 1.8 degrees of the aim (`SEARCH_RADIUS_DEG`), a Sun is found only when the tracker holds it for 2 s (`FLIP_SEARCH_CONFIRM_S`; no move on one frame), **STOP** ends it at once and is confirmed as any stop of ours ([ADR 0030](0030-confirm-our-own-stops-never-interfere.md)), and a mount that stops answering ends it.
- It gives up, with a plain result (*the picture stayed dark for 3 minutes during the search for the Sun (cloud?)* or *the search for the Sun took longer than 10 minutes*) and the journal event `flip_search_gave_up` (`why` is `total` or `dark`, with the looks made and the seconds), when EITHER limit is passed: `FLIP_SEARCH_TOTAL_S` = 600 s from the first look (the spiral has about 80 looks, 3 s of waiting and a short slew each, so a full search is about 5 to 10 minutes), or `FLIP_SEARCH_DARK_S` = 180 s of darkness without a break (any lit frame starts the count again). Giving up sends the mount back to where the flip aimed it, once; when it has arrived, tracking is switched on again and the mount holds there (no further motion); the recording is not resumed and the notice says to frame by hand and press **Hold position**.
- A Sun found at any point ends the search through the existing path (the model re-acquires, the flip centres).

Consequence: a dark picture that is only the empty sky beside the Sun counts as dark time too, so a flip that lands more than the field away on a bright day searches for 3 minutes (about 25 looks, the nearest ones) before it gives up on the dark rule, and the whole radius only when the sky near the Sun is judged lit. The limits are named constants in `crates/server/src/engine.rs`. Simulator only: the check on a real mount is issue #280.

