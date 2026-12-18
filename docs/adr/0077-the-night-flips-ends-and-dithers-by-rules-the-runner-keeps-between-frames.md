# 0077. The night's meridian flip, its end and its dither are rules the plan runner keeps between frames

- Status: Proposed
- Date: 2026-12-18

## Context

The meridian flip of the solar product records the Sun's disc before the meridian (`snapshot_pre` needs a detected disc) and puts it back where it was afterwards. A night target has no disc, so that flip cannot run for it, and a mount that is not turned over stops tracking about 19 minutes past its meridian (the AM3) or reaches its limit. A night also ended only by a frame count, a duration or a number of bursts, so a mount left tracking followed the sky into daylight, and nothing moved the mount between frames to spread hot pixels and noise (a dither). All of this must hold for a mount that has no guider on a night target.

The plan runner (`crates/server/src/night.rs`) already sits in the HTTP layer beside the engine and sends the engine's own commands, one recording at a time ([ADR 0068](0068-the-engine-is-split-by-moves-first.md) keeps the engine thread to the hardware). It is where these rules fit.

## Decision

1. **The flip of a night target is the server's own Go to again.** Armed by `flip_after_min` (0 to 15) and an `object_id`. When the mount's own hour angle puts it that many minutes past its meridian, the runner stops the recording between frames (a frame in progress is given up, the frames written are kept), sends the **same Go to by id** that a person would (`gotoapi::goto`, so the Sun guard, the ticket and the limits of [ADR 0070](0070-go-to-a-coordinate-the-server-is-the-authority.md) hold, and the engine applies the pointing offset of the side the mount ends on, [ADR 0047](0047-learn-the-mounts-pointing-offset-per-pier-side.md)), waits `flip_settle_s` (default 10), checks that the mount tracks, centres by the re-centre loop (`recentre.rs`; a solve that fails never stops the night: the Go to's aim is kept and the stage says so) and carries on with the frames that are left. Every stage is written to `status.filter_plan.flip.stages` (`pausing`, `going`, `settling`, `centring`, `not_centred`, `resuming`) for the timeline.
2. **A flip is armed only when the mount is before the flip point when the plan starts.** Past it, which side of the pier the mount is on cannot be told (the same sky position reads the same either way, [ADR 0037](0037-guiding-calibration-keeps-its-pier-side.md)) and a flip could turn it back; `flip.phase` is `not_armed` and the page says so. One flip per plan.
3. **Never interfere with a mount that moves on its own** ([ADR 0030](0030-confirm-our-own-stops-never-interfere.md)): the runner waits (up to 60 s) for a slewing mount to be still before the flip and skips a dither nudge while it moves. It sends no stop of its own to a mount it did not move.
4. **The night's end has four causes, all optional, all unchanged by default:** dawn (the Sun's altitude), a minimum altitude, a chosen clock time (`end_at_unix`, within 48 hours), and the frames. At an end by itself (not after Stop or a failure) the runner switches the cooler off when `cooler_off` is set, then sends the mount Home or Park as `then` says. A reading that is missing never ends a night. Powering the Pi off stays the engine's own rule for a recording that finishes by itself (More > Power, issue #155): a plan that ends early at dawn, low or by the clock does not trigger it.
5. **Dither is a seeded walk of small pad moves between groups of frames, off by default.** `dither { every_frames, arcsec (1 to 60), settle_s, seed }`: after each group (never after the last frame) the mount is nudged, with the pad's move and its lease, to a new place inside a disc of that radius around where the plan began (a step is the difference between places, so the mount never wanders; the same seed gives the same places), at the mount's slowest pad speed of at least 2 times sidereal, axis by axis, and the runner waits the settle time. A nudge is never made during a frame, and is skipped, with the reason in `status.filter_plan.dither`, while guiding is on, a Go to runs, the mount moves or tracking is off. It is refused at the start on the Sun, Moon and planet profiles ([ADR 0021](0021-use-profiles.md): greyed with its reason in the screen). After a flip the walk starts again from the new place.
6. A group of frames is one recording (one folder, [ADR 0031](0031-name-files-in-local-time.md) names): with a dither of every N frames a step makes a folder per N frames.

## Alternatives considered

- **Do it in the engine** (as the Sun's flip): the engine is frozen for features until its split is done, the rules need the server's Go to (the catalogue and the ticket live in the HTTP layer), and the runner already waits for the engine's state one step at a time.
- **Guide pulses for the dither** (`pulse_guide`): there is no command for them outside the guider, and the pad's move with a lease is the path every manual move already takes (the lease stops the axis if the server dies).
- **Flip when the Sun-style snapshot works**: it needs a disc; a night target has none.
- **Flip a mount that is already past the point**: the side of the pier cannot be told; a wrong flip turns the mount back into its limit.

## Consequences

A flip costs the frame in progress and a few minutes. The dither's size is the pad's: the slowest speed the mount offers at 2 times sidereal or more moves 30 arcseconds a second, and a move is never shorter than a quarter of a second, so a very small dither on a fast-only mount is rounder than asked. Whether a pad move at a speed near sidereal adds to or replaces the tracking differs between mounts and is on the hardware checklist (section 20). The sequencer of the deep-sky design ([docs/project/deep-sky/sequencer.md](../project/deep-sky/sequencer.md)) will own these rules as triggers later; this record is what the runner keeps until then.
