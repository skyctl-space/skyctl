# The first automatic flip with the Sun larger than the frame: what it showed (2026-12-15)

Setup: ZWO AM3, Sun larger than the frame, tracked by its limb (centre outside the picture, radius about 1232 px = 0.27 degrees), Lunt scope, recording running, auto flip on (record 2 min before the meridian, flip 1 min after the mount's own meridian), build 0.25.0 (local 961e6ef7: main + the guider rework + the pulse-end fix #546).

## Timeline (local time)

| Time | What |
|---|---|
| 11:32:40 | position recorded (2 min before the mount's meridian) |
| 11:31:58 to 11:32:40 | the status message was empty for 40 s: the panel disappeared (#552) |
| 11:36:39 | flip started, after the buffered frames were written; the mount was 2.0 min past its own meridian |
| 11:37:21 | slew finished (42 s), tracking on, tracker dark |
| 11:37:37 | search started: 88 looks, steps of 0.35 degrees, radius 1.8 degrees; each look takes about 11 s |
| 11:40:36 | search gave up after 15 looks: "the picture stayed dark for 3 minutes (cloud?)" (`FLIP_SEARCH_DARK_S` = 180 s); the mount was sent back to the flip's aim |
| 11:41 to 11:42 | the owner found the Sun with the pad (short moves); tracking found at 11:42:26 |
| 11:43 | a new calibration failed (the two axes 60 degrees apart: a limb arc cannot show motion along itself); the flip's turned-over calibration was kept and guiding held at a few px |

## What we learned

1. **The flip aimed without an offset because the learned offset belongs to the other side.** Pointing offsets are stored per pier side. Only `east` exists (one sample, about 51 hours old, 0.48 degrees in RA and -0.96 degrees in Dec, about 1.1 degrees): that is the offset that made the morning's Go to accurate. `flip_target_with_offset` looks for the offset of the NEW side (west): none, so no `flip_pointing_offset` event and the mount was sent to the recorded RA/Dec (issue #280: the AM3 lands about 1.7 degrees off after the flip). Nothing was learned afterwards either (no `pointing_offset_learned`, the prompt had expired), so the next west-side Go to or flip misses again until the owner centres it and says so.
2. **The 3-minute dark limit is a cloud guard that does not fit a search in the dark.** It came with #473/#494 (the flip searches even in the dark, within limits). A dark picture is the normal state of a search until the first sighting, so dark for 180 s cannot tell a cloud from "not found yet". Each look costs about 11 s: 180 s is 15 of the 88 looks, i.e. only the first two rings (0.35 and 0.7 degrees). An error of about 1.1 degrees (the east side's) is in ring 3 (looks 25 to 48): it would have been reached after about 4.5 minutes. The 600 s total limit would have allowed it.
3. **There was a faint signal before the search stopped.** The frame's mean level was 0.0030 (black) for the whole search, with small rises to 0.0037 (17:37:50), 0.0049 (17:38:40), 0.0053 (17:39:30) and 0.0075 (17:40:20 to :30, the last looks): up to 2.5 times the floor, i.e. the first light of the disc or its glow was near the frame at looks 14 and 15, minutes before the owner found the Sun (mean 0.34 to 0.45). Brightness can therefore guide the search, but the mean alone gives no direction.
4. **The search only has to touch the disc.** The disc is 0.54 degrees across and the frame 0.43 by 0.32 degrees. Any look whose frame holds a sliver of limb gives the centre in one step (the radius is known: the tracker's circle fit), so after the first sighting no more looking is needed: slew to the fitted centre.

## Proposals (owner's idea first)

* Search pattern: go out along the four axes first (to the radius, at the step the disc allows), watch the level above the dark floor, and as soon as light shows (the mean above about 1.5 times the floor, or any limb), stop and fit the centre from the limb: one slew to it. A cross covers only errors near an axis (about 0.4 degrees either side), so follow it with a raster/spiral in the quadrant where the level rose most.
* Order the looks by a prior: the last error found on the other side (the east offset, its mirror or its negative: measure which with the first west samples), instead of a plain spiral from the aim.
* The dark limit counts looks, not seconds, and is not applied before the first sighting; cloud is detected only after the Sun was seen and then vanished (level back to the floor while the mount is still).
* After a manual recovery, offer to learn the west-side offset at once ("this is centred": the prompt window is 10 minutes), and tell the owner so in the notice.
* Wording of the notice: "the Sun was not found near the aimed position" (not "cloud?") when the sky is clear.
* The timeline chip and the flip use two different clocks (the Sun's and the mount's: 4 minutes of "starts any moment"): #552.

Data for the issue: #280 (the offset), #552 (the chip). Raw: the session log of 2026-12-15 (frame means), the event journal (`flip_search_started`, `flip_search_gave_up`).
