# 0051. Software limits for mount positions, per optical setup

- Status: Accepted (built, simulators only: `mountlimits.rs` and the setups' `limits` came with #705; the path model is unproven on a real controller, the hardware checklist has the row "Limits against a real train"; owner's decision 2026-12-22)
- Date: 2026-12-14
- Extends: [0030](0030-confirm-our-own-stops-never-interfere.md) (our stops are confirmed, a mount that is not ours is never fought), [0037](0037-guiding-calibration-keeps-its-pier-side.md) (what is known of the side of the pier), [0021](0021-use-profiles.md) (a control that does not apply is greyed with its reason)

## Context

The reporter of #430 owns a Sky-Watcher Wave 150i (a strain-wave mount) and two optical trains that can hurt it: a Newtonian 150/750 whose tube can hit the mount when it goes below the horizon, and an Askar SQA55 train whose cables catch under the saddle plate in some positions. The request: forbidden positions kept per optical setup, set by moving the mount to the edge with the pad and pressing "Set this as a limit"; applied to the slew pad (it stops at the edge), to Go to (refused with the reason when the target or the path crosses a limit) and to tracking (stops before crossing one); a clear message when a limit stops something; a way to override once, on purpose.

**What exists today.**

- A Go to whose target is below the horizon is refused (`Command::MountGoto`: altitude under -1 degree, except a planet or the Moon with `allow_below_horizon`). Nothing looks at the path: the mount's firmware chooses it and RustFlare does not know it. The flip, Send home, park and the pad have no check at all.
- The pad (`Command::MountSlew`) starts a move at a speed the driver offers and keeps it until the user lets go, for up to an hour. It checks only that nothing else (a Go to, guiding, a park) is running.
- On ZWO, iOptron and OnStep mounts RustFlare relies on the mount's own limits (the AM3 stops tracking by itself about 19 minutes past the meridian; OnStep and iOptron have limit settings). The Sky-Watcher board has none that RustFlare uses.
- Optical setups (`crates/server/src/setups.rs`) hold the telescope, the camera optics, the profile, the flat and the dark. They hold nothing about the mount.

**What the drivers can and cannot do.**

- Every driver reports the pointing as RA and Dec (`Mount::equatorial`), never axis angles and never alt/az. The engine can turn RA/Dec, the site and the Pi's clock into altitude, azimuth and hour angle (as `rustflare_tracking::solar::alt_az` already does), so those three are available for every mount that reports a position. The mechanical frame (the two axis angles and the side of the pier) is not read: the AM3's `:GAST#` flags are identical on both sides (ADR 0037), so the side is inferred from the hour angle and is unknown near the meridian. The Sky-Watcher board counts its axes, but the driver turns the counts into RA/Dec before the engine sees them.
- Slew speeds the drivers offer (`Mount::slew_speeds`, multiples of sidereal; 1x = 0.00418 degrees per second): ZWO 0.25x to 1440x (6.0 degrees per second); iOptron 1x to 512x and the model's top speed (900x to 1440x, the HAE69C 1077x = 4.5 degrees per second); OnStep 1x, 8x, 20x, 48x and the top speed; Sky-Watcher up to 400x on the Wave 150i board (1.7 degrees per second).
- A stop takes time. Measured or reported: about 1.3 s on the Wave 150i (at 800x); 300 to 600 ms for the HAE69C's `:qR#`, `:Q#` 40 to 320 ms, and a stop may not take at all and is resent up to 3 times, 700 ms apart (ADR 0030). A ZWO guide pulse is at most 3 s whatever is asked.
- A mount without absolute encoders (every mount here, after a power cycle) believes it points where it was last told. If it was switched on with the tube somewhere other than home, or never synced, its RA/Dec is wrong by any amount and every limit judged against it is wrong with it.

**What the engine can and cannot guarantee.**

- The position is read every 1 s while the pad moves an iOptron mount, every 2 s while any mount slews, and every 5 to 10 s (30 s on a slow HAE69C) at rest (`pointing_every_ms`). A non-iOptron mount moved by the pad may be read only every 5 s, because a pad move is not always reported as "slewing". A pad slew at 1440x covers 6 degrees every second, so in a 2 s poll plus a 1 s stop it travels 18 degrees.
- Every reading is one measurement. Nothing here moves a mount on a single measurement (AGENTS.md), but a limit must be able to *stop* on one, because stopping is the safe direction. The rule of this ADR: a stop may act on one reading, a move never does.
- Limits are a second line. They never replace the mount's own limits, the cable management of the setup, or looking at the telescope. The guide says so in the first sentence of its limits section.

## Decision

All of this is OFF by default: a setup has no limits until the user opts in, a new install behaves exactly as before, and a mount with no setup active has none.

### 1. The data model

A `limits` object on an optical setup (`OpticalSetup.limits`, optional; missing means "use the global default", which is itself off):

```json
{
  "enabled": true,
  "min_altitude_deg": 5.0,
  "hour_angle": {
    "east": { "min_deg": -100.0, "max_deg": 100.0 },
    "west": { "min_deg": -100.0, "max_deg": 60.0 }
  },
  "zones": [
    { "name": "cables under the saddle plate", "frame": "ha_dec", "pier": "west",
      "ha_deg": [60.0, 100.0], "dec_deg": [-90.0, -30.0] },
    { "name": "tree", "frame": "altaz", "az_deg": [200.0, 250.0], "alt_deg": [0.0, 35.0] }
  ],
  "margin_deg": 1.0,
  "tracking_into_zone": "warn",
  "warn_minutes": 15
}
```

- **Frames, stated and fixed.** Altitude is 0 at the horizon and 90 at the zenith; azimuth is 0 at north and 90 at east; hour angle is in degrees (not hours), negative east of the meridian and positive west, -180 to 180; declination is -90 to 90. A range that crosses the wrap (azimuth 340 to 20) is written with the second number smaller than the first. Altitude, azimuth and hour angle are computed by the engine from the reported RA/Dec, the site and the clock: they are the sky's numbers, not the mount's own axis counts. For a German equatorial mount, the hour angle and the declination, with the side of the pier, stand for the two axis angles (the declination axis reads 180 minus the declination on the other side), which is why a zone in `ha_dec` is a zone in axis angles. A mount that reports its axis angles itself is a possible later addition (question 5).
- **Pier side** is "east", "west" or "any" with the meaning of ADR 0037, inferred from the hour angle the same way. When it cannot be known (near the meridian, at home, after a restart with no flip seen) the strictest of the sides that could be true applies, and the status says "side unknown".
- **Minimum altitude** is a limit in the sky's frame and answers the Newtonian: the tube goes under the horizon. A target's altitude is judged at the time it will be reached.
- **Hour angle range** per side answers a tube that meets a pier leg or a counterweight bar. **Zones** answer the rest (cables, a tree, a wall): a rectangle in `ha_dec` (with a pier side) or in `altaz`. A zone narrower than 2 degrees in either direction is refused by the form: it would be smaller than the sampling and the margin.
- **`margin_deg`** is an extra distance kept from every edge (default 1 degree). The speed-dependent margin of the pad (2c) is added to it.
- **Where limits live.** In the setup, because the train decides the collision (the reporter's point). A global default (`mount_limits_default` in the settings file) applies when a setup has no `limits` of its own, and it is what a mount has when no setup is active. Applying a setup applies its limits with its optics (the same path as `PUT /api/optics`). The profile (Sun, Moon, planet) does not change them, because a profile adapts the screen and refuses nothing (ADR 0021). Switching setups while the mount points inside the new setup's zone moves nothing: it raises the notice `limit.setup_switched_inside`.
- **The API.** `GET /api/mount/limits` returns the limits in force and where they come from; `PUT /api/mount/limits` writes them to the active setup (or to the global default when none is active); the setups routes carry the same object. The Go to and the flip routes accept `ignore_limits: true` for that one move, logged as the event `limit_overridden`. `status.mount_limits` carries `enabled`, `armed`, `source` ("setup:<name>", "default", "off"), `inside` (the limit the mount is in, if any), `nearest` (limit and distance in degrees), `side` ("east", "west", "unknown"), `margin_deg`, `path_verified` and the last stop or refusal. New routes go in `crates/server/data/api-routes.json`: the read is `read`, the write is `control`.
- **Armed.** The path and the pad are judged only while the mount's position can be trusted: after a Sync, a completed Go to (the picture confirmed it, ADR 0047), a Search home or a flip in this session, or after the user ticks "The mount knows where it points" (reset when the mount is disconnected or its clock shows it restarted). Before that, `armed` is false and a chip says "Limits are off until the mount's position is confirmed". The target refusal (2a) is computed from the target alone and needs no arming.

### 2. Enforcement points and what each honestly guarantees

**(a) Targets.** A Go to, a flip, a Send home or a park whose end point is in a forbidden zone is refused up front. Guarantee: strong. The target is computed, not measured, and the check happens before any command reaches the mount. The reason names the limit ("Saturn would be at altitude 3 degrees, below this setup's minimum of 5") and, for a body that moves, is judged at the expected arrival time. The existing below-the-horizon refusal stays and becomes the first case of this rule.

**(b) The path.** RustFlare does not know the path the firmware takes. Most German-mount firmware moves both axes at once in a straight line in axis angles (the RA axis the short way round); some move one axis and then the other. The Wave's, the AM3's and the HAE69C's paths are not documented and not measured. So the check is made on every plausible path, not on one guess.

- The paths: both axes together (a straight line in hour angle and declination), RA first, Dec first. The start is the last position read (not older than 10 s; otherwise the Go to reads it first), the end is the target.
- **Sampling step: 0.25 degrees in the axis that moves most, and never more than a quarter of the smallest zone or of the margin**, at most 2000 samples a path. At each sample the position is converted to altitude, azimuth, hour angle and side and judged against every limit with the margin. Because a zone is at least 2 degrees and the default margin is 1 degree, a straight path cannot step over a zone between two samples; the property test pins this.
- If every plausible path is clear, the Go to is sent as today. If some are not, the engine looks for a **via point**: an allowed point from which all plausible paths on both legs are clear (searched on a coarse grid in hour angle and declination, preferring the least extra travel; at most one via point). A Go to with a via point is sent as two Go to's, the second when the first has arrived and been confirmed (the engine already follows a running Go to as `GotoState`); the status says "leg 1 of 2". If no via point exists the Go to is refused with the reason ("every route from here to Saturn crosses 'cables under the saddle plate': move past it by hand first, or Go anyway").
- Guarantee: **as good as the assumption about the firmware's path, which is a guess.** A firmware that takes a path that is none of the three (a curved path, a flip chosen by the firmware halfway) is not covered. The first real mount of each family is checked by recording the positions read during a Go to and comparing them with the three paths (a hardware-verification item). Until a mount has been checked, `path_verified` is false and the screen says "path not verified for this mount".

**(c) The slew pad.** A pad move has a known direction and speed, so the position at any moment is predicted from the last reading: `position + speed x (time since the reading)`.

- **The stop margin** added to a limit's edge is `speed x (poll interval + stop latency)`. The engine stops the move as soon as the predicted position, one poll ahead, enters the margin. With limits on and armed, the engine reads the position every 1 s while the pad moves, on every driver (iOptron already does; for the others this adds a query a second; if a read takes over 150 ms the interval is not shortened and the margin uses the real interval). The stop latency assumed is 1.5 s (the Wave's 1.3 s with room; the HAE69C's 0.3 to 0.6 s, one retry not counted). The slow case adds a late poll (2 s) and one stop retry (2 s more).

| Speed (x sidereal) | degrees per second | margin, 1 s poll + 1.5 s stop (2.5 s) | margin, slow case (5 s) |
|---|---|---|---|
| 8 | 0.03 | 0.1 | 0.2 |
| 20 | 0.08 | 0.2 | 0.4 |
| 48 | 0.20 | 0.5 | 1.0 |
| 64 | 0.27 | 0.7 | 1.3 |
| 128 | 0.54 | 1.3 | 2.7 |
| 256 | 1.07 | 2.7 | 5.4 |
| 400 (Wave 150i top) | 1.67 | 4.2 | 8.4 |
| 512 | 2.14 | 5.3 | 10.7 |
| 720 (ZWO) | 3.01 | 7.5 | 15.0 |
| 960 (iOptron top) | 4.01 | 10.0 | 20.1 |
| 1077 (HAE69C top) | 4.50 | 11.3 | 22.5 |
| 1440 (AM3 top) | 6.02 | 15.0 | 30.1 |

- **A pad slew is best-effort stopping.** If a stop does not take (the HAE69C case), the mount keeps going and no software on the Pi can prevent it; the confirmation and resends of ADR 0030 are the only recourse. The margin is therefore configurable (`margin_deg`, the fixed extra, default 1); the speed-dependent part is computed and shown in the form ("at 400x the pad stops about 4.2 degrees before the limit"), never hidden.
- **Speeds that cannot stop in time are greyed.** With limits on and armed, a pad speed whose margin exceeds 10 degrees is greyed in the speed picker with its reason written under it ("too fast to stop before a limit: it needs 11 degrees of room"), never hidden (ADR 0021). The only move the engine refuses is one that starts inside the margin and heads toward the limit.
- A move that reaches the margin is stopped by the engine with the same `slew(axis, zero)` and the same confirmation as a release (ADR 0030). The message says which limit and where the mount stopped. A move *away* from a limit is always allowed.
- A late poll is the weak point: if no position has been read for longer than the poll interval plus 1 s while a pad move runs under limits, the engine stops the move ("The position could not be read: stopped to be safe"). Stopping on silence is the safe direction.

**(d) A hand controller, another app or the mount's own sequence moves the mount.** Not ours. RustFlare never fights it (ADR 0030): no stop is sent, nothing is resent. When a position read shows the mount inside a forbidden zone, or inside the margin and moving toward it, a notice says so ("The mount is at hour angle 72 degrees, inside the limit 'cables under the saddle plate' of the setup 'Askar SQA55'. Something else is moving it, so nothing was stopped.") and the event `mount_in_limit_not_ours` is logged at most once a minute. The Stop button and the pad still work and belong to the user.

**(e) Tracking and the guider.**

- Tracking carries the tube 15 degrees an hour (0.25 degrees a minute) in hour angle. Every poll, the engine extrapolates the position over `warn_minutes` (default 15). If it will enter a zone, a notice says when ("The mount will reach the limit 'hour angle 60 degrees west' in about 11 minutes"). That is a message, not a stop.
- `tracking_into_zone` is `"warn"` by default. `"stop"` (the user's explicit choice in the form) switches the mount's tracking off when the position is within the margin of the zone and moving into it, with a notice and the event `tracking_stopped_at_limit`. It never moves the mount, never parks it and never ends a recording (the picture drifts and the recording raises its own notice).
- **The guider's pulses** are at most 0.9 sidereal for 3 s, about 0.011 degrees a pulse: they cannot cross a 1 degree margin in one pulse. The guider does not check limits itself; guiding is not started while the mount is inside a zone, and a running guider is stopped with the notice of (d) when the mount enters one (the pulses are ours, so stopping them is allowed; nothing else is touched). The guider's own gating (ADR 0008) is unchanged.
- The AM3's own stop 19 minutes past the meridian is the mount's limit; the engine's warning comes first only when the user set a limit before it, and says nothing when none is set.

### 3. When the mount is already inside a zone

The mount must be able to leave. A pad move *away* from the limit (the distance to the nearest edge growing) is allowed; a Go to whose target is allowed and whose path leaves the zone and does not enter another or come back is allowed, the check judging only the samples after the first allowed one. A move deeper into the zone is refused. The status shows "inside" until the mount leaves. The app never moves the mount to get it out.

### 4. The user interface

Limits are a property of the train, so they are set in the **optical setup form in More** (where the setup's focal length and flat already live) as a new "Mount limits" group, off by default. The Aim tab shows only a read-only line, **Limits: Askar SQA55, minimum altitude 5, 2 zones** with an Edit link that opens the form, and the status-bar chips for what is happening. Reason: a train is set up once at the kitchen table, not at the pad; the Aim tab is already crowded (ui-guidelines.md); the fixed screen (ADR 0022) forbids a line that moves the controls, so live state is a chip, never a row.

Wireframe of the group at 390 px (the sheet scrolls inside, as the rest of More does):

```text
+--------------------------------------+
| Optical setup: Askar SQA55        v  |
|  ...focal length, camera, flat...    |
|                                      |
| Mount limits                         |
| [ ] Use limits for this setup        |
|  A second line of defence. They do   |
|  not replace the mount's own limits. |
|                                      |
| Minimum altitude        [  5  ] deg  |
|   [ Use the mount's altitude now ]   |
|                                      |
| Hour angle, tube on the west side    |
|   from [-100] to [  60] deg          |
|   [ Use the mount's position now ]   |
| Hour angle, tube on the east side    |
|   from [-100] to [ 100] deg          |
|                                      |
| Forbidden zones                      |
|  1  cables under the saddle plate    |
|     hour angle  60 .. 100 deg        |
|     declination -90 .. -30 deg  [x]  |
|  [ + Add a zone ]                    |
|                                      |
| Extra margin            [  1  ] deg  |
|  The pad also keeps a distance that  |
|  grows with its speed: at 400x it    |
|  stops about 4.2 degrees early.      |
|                                      |
| When tracking reaches a zone         |
|  (o) only warn me, 15 min ahead      |
|  ( ) stop the tracking at the edge   |
|                                      |
| Picture of the limits (HA x Dec)  v  |
+--------------------------------------+
```

- **"Use the mount's position now"** is the reporter's "Set this as a limit": the user moves the mount with the pad to the edge, opens the form, taps the button, and the current hour angle (or altitude, or a corner of a zone) fills the field. It needs a connected, armed mount and says so when it is not; it never moves anything. The value is editable text and is not saved until the form's Save.
- **Refusals.** On the Go to card the button stays enabled (ADR 0021); tapping it shows the reason in the card's existing message line: "Not sent: Saturn would be at altitude 3 degrees, below this setup's minimum of 5. [ Go anyway ]". *Go anyway* sends `ignore_limits: true`; it is shown for a target or path refusal, never for the pad. A path refusal reads "Not sent: every route from here to the Sun crosses 'cables under the saddle plate'. Move past it by hand first, or [ Go anyway ]." A two-leg Go to reads "Going to the Sun in 2 legs to stay clear of 'cables under the saddle plate' (leg 1 of 2)."
- **The pad.** The speed picker greys speeds that cannot stop in time, with the reason under it. When a move is stopped, a status-bar message (live, replaced by the next one, ADR 0032) says "Stopped at the limit 'hour angle 60 degrees west' (the mount stopped 0.4 degrees before it). Move the other way to leave." A move toward an edge from inside the margin does not start and says "Not started" with the same reason.
- **Notice keys:** `limit.refused_target`, `limit.refused_path`, `limit.pad_stopped`, `limit.position_lost` ("The position could not be read: stopped to be safe."), `limit.not_armed` ("Limits are off until the mount's position is confirmed: sync it, or tick 'The mount knows where it points'."), `limit.inside_not_ours` (2d), `limit.tracking_will_reach`, `limit.tracking_stopped`, `limit.setup_switched_inside` ("The mount is inside a limit of the setup you just chose. Nothing was moved.").
- **A picture** is recommended, in the last stage (optional for the first four). One small diagram in the hour angle by declination frame (the mount's own: zones are rectangles there and the minimum altitude is a curve): allowed area light, forbidden area hatched (not coloured alone), the mount's position as a dot with its direction when it moves. It makes a wrong number visible at once (a zone on the wrong side), which a list of numbers does not. An alt/az dome would show a minimum altitude and a tree better but not a saddle-plate zone; one picture is enough. It is drawn from the same limits object the engine judges, never from a second estimate.
- The guided tour gets a step for the group and the glossary a term "mount limit" (`web/src/content/tour.json`, `glossary.json`, then `node web/scripts/gen-guide-docs.mjs`); `docs/guide/aim.md` ("Move by hand") and `docs/guide/more.md` get the limits section, whose first sentence is: "Limits are a second line of defence and do not replace your mount's own limits."

## Failure modes

- **The mount's position is wrong** (no absolute encoders, switched on away from home, a wrong sync). Every judged number is wrong with it. Mitigation: arming, the status says where the position came from, the guide says to check by eye. This is the limit nothing in software removes.
- **A stop does not take** (HAE69C, a Bluetooth command lost). The mount runs past the margin. Mitigation: ADR 0030's confirmation and resends, the margin, the greyed fast speeds. No guarantee.
- **The firmware takes a path other than the three assumed.** The check passes and the mount crosses a zone. Mitigation: `path_verified`, a hardware check per family.
- **A late or failed poll while a pad move runs.** Mitigation: stop on silence (2c), the 1 s forced interval, the margin using the real interval.
- **Wrong side of the pier inferred.** The strictest side applies when it is unknown; a flip seen by the flip logic updates the side.
- **A wrong limit typed or captured from a wrong position stops everything.** Always correctable: the group has an off tick, a pad move away from a limit is always allowed, and the message says which limit stopped what.
- **The clock is wrong** (no time server): altitude and hour angle come from it, so a minute of error is 0.25 degrees in hour angle. The existing clock check applies and the limits notice repeats its warning.
- **A limit overridden once ("Go anyway") is logged** (`limit_overridden`, with the limit and the target) so a session can be reviewed afterwards.

## Tests (when built)

- **A simulated mount with a configurable path and speed**: the simulator (`crates/mount/src/simulator.rs`) gets a mode with a chosen slew path (both axes together, RA first, Dec first), a top speed, a stop latency, a read duration and an option that makes a stop not take. Closed-loop tests: a Go to whose straight path crosses a zone is refused or split into legs on all three paths, and the simulated mount never enters the zone; a Go to after a via point arrives; the pad at each speed in the table stops before the limit with the computed margin; with the stop not taking, the test asserts that the engine resends (ADR 0030) and raises the notice, and does not assert that the mount stopped.
- **Property tests on the path sampler** (random starts, ends, zones of at least 2 degrees, margins of at least 1 degree): any straight path that enters a zone (checked at a step ten times finer) is found by the sampler; no zone is skipped across the hour angle wrap or near the zenith; the sample count never exceeds 2000; a via point returned is clear at the finer check.
- **The pad stop margin test**: for every speed the drivers offer, with the poll and latency of the table and with a late poll (a mock whose read arrives 3 s late), the position when the stop takes effect is outside the edge; and when the position is not read for longer than the rule allows, the move is stopped on silence.
- **Arming**, **inside a zone** (leaving allowed, going deeper refused), **pier side unknown** (the strictest applies), **setup switch** (limits change with the setup, nothing moves, the notice appears), **profile switch** (limits unchanged), **limits off** (the existing Go to, pad and flip tests run unchanged and pass), **not ours** (a mount that moves with nothing of ours active gets nothing sent; the ADR 0030 test still passes), **tracking** (warns at the extrapolated time; stops only when set to stop; never moves).
- Playwright: the group, the refusal on the Go to card, the greyed speeds with their reason, the chips, the tour step.

## Questions for the owner (each with a recommendation)

1. **The pad at a limit: stop at the limit, or refuse to start toward it?** Recommendation: both. Stop a running move at the margin, and refuse to start a move that begins inside the margin heading toward the limit. Only stopping would let a move begin and end at once, confusingly; only refusing would not protect a long move that ends at the limit.
2. **What happens when the mount is already inside a zone?** Recommendation: moves out are always allowed, moves deeper are refused, the app never moves the mount itself, a notice says so (section 3). A limit that traps the mount would be worse than none.
3. **Does tracking into a zone stop the mount?** Recommendation: warn 15 minutes ahead by default; "stop the tracking at the edge" is an option the user chooses, and it only switches tracking off: it never moves or parks the mount and never ends a recording.
4. **Per optical setup, or per mount?** Recommendation: per optical setup (the reporter's case: one mount, two trains, two collisions), with a global default used when no setup is active.
5. **Should the Sky-Watcher (or any) driver report alt/az or axis angles to the engine?** Recommendation: no for the first four stages. The engine computes altitude, azimuth and hour angle from the RA/Dec every driver already reports. Add a `Mount::axis_angles` method (default "unknown") only if a verified mount shows a zone that hour angle and declination cannot express, and then per driver.
6. **Arming.** Recommendation: the path and the pad are judged only after the mount's position is confirmed (sync, completed Go to, search home or the user's tick); the target refusal needs no arming. A limit judged against a position the mount only believes gives false confidence, which is worse than a clear "not armed".
7. **An override.** Recommendation: "Go anyway" for a Go to or flip (one move, logged); no override for the pad (the user lets go, or turns the limits off in the form).
8. **Pad speeds that cannot stop in time.** Recommendation: grey them with their reason under limits (margin over 10 degrees), never hide them, refuse in the API only a move that starts toward the edge inside the margin.

## Staged implementation plan

Each stage is its own pull request, tested on the simulators, and says in the guide what it promises. None is built until the owner has answered the questions above.

1. **PR 1: the model and the target refusal.** `limits` on the setup, the global default, `GET/PUT /api/mount/limits`, `status.mount_limits`, the frame conversions (altitude, azimuth, hour angle, side), the target check in Go to, the flip, Send home and park, `ignore_limits`, the routes file and the OpenAPI. *Promises:* a target inside a zone is never sent (a computed value, in the sky's frame). *Does not promise:* anything about the path, the pad or tracking. Useful alone for the Newtonian's minimum altitude.
2. **PR 2: the path check.** The three plausible paths, the sampler, the via point, two-leg Go to's, `path_verified`, the simulator's path modes. *Promises:* a Go to whose every plausible path is clear is sent; one that could cross a zone is split or refused. *Does not promise:* a path other than the three, or a wrong position.
3. **PR 3: the pad margin, arming, the not-ours notice and tracking warnings.** The 1 s read under limits, the speed-margin stop, the greyed speeds, the stop on silence, arming, the optional tracking stop. *Promises:* best-effort stopping at the margin when the position read and the stop both work. *Does not promise:* a stop the mount drops.
4. **PR 4: the UI.** The group in the optical setup form, "Use the mount's position now", the Aim tab's read-only line, the chips and messages, the tour and glossary, the guide, the picture of the limits. *Promises:* what the earlier stages do, set and read from the screen.

## Alternatives considered

- **Rely only on each mount's own limits** (today): the Sky-Watcher board has none RustFlare uses, and a mount's limits know nothing about the train.
- **Limits per mount only**: the reporter's two trains collide in different places on one mount.
- **Refuse any Go to whose path might cross a zone, with no via point**: simple, but it forbids moves that one detour makes safe and the user would have to move by hand each time.
- **Command the path ourselves** (a chain of small slews through allowed points instead of one Go to): the only way to be sure of the path on a mount whose firmware path is unknown, but every Go to becomes slow and jerky and some mounts do not take a chain of Go to's cleanly. Kept as the later answer for a mount whose path cannot be assumed.
- **Stop the mount from the Pi at a zone edge during any move, whoever started it**: contradicts ADR 0030 (a hand controller or ASIAIR may be driving).
- **Limits in axis angles read from the mount**: the exact frame of the collision, but no driver offers them to the engine today; kept as question 5.

## Consequences

- A user who opts in gets a refusal for a target in a zone and, in later stages, a checked path and a pad that stops early. A user who does not opt in sees no difference.
- The honest limits are stated in the guide and in the status: the position is the mount's belief, the path is the firmware's choice, the stop is a request. A limit that stops 99 times is a good second line; it is not a guarantee about the hundredth.
- More state in the engine (arming, side, last stop) and one more reason for a Go to to be refused; every refusal carries its reason and its override.
- Cost: a path check is a few hundred samples of trigonometry once per Go to; the 1 s read under limits adds one position query a second while the pad moves, which the HAE69C already takes (14 to 30 ms).
