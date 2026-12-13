# 0048. Turning recordings over after a meridian flip

- Status: Accepted (simulator tested only; not yet run through a real flip, see the hardware checklist)
- Date: 2026-12-13
- Extends: [0037](0037-guiding-calibration-keeps-its-pier-side.md) (what a flip does to the picture and the calibration)

## Context

After a meridian flip the image is rotated by 180 degrees (an earlier measurement of about 209 degrees was an accidental bump of the camera, so exactly 180 is right), which complicates stacking and time lapses that span the flip (issue #81). The owner asked for an option on the flip, off by default, that rotates every frame recorded after the flip by 180 degrees, so the whole session has one orientation. For a colour (OSC) camera the Bayer pattern turns with the pixels (RGGB becomes BGGR), so the SER and FITS headers of a turned recording must name the turned pattern. An optional matching rotation of the live view was also wanted, and the flip time and the fact of the turn in the sidecar notes.

## Decision

1. **Two options, both off by default**, in the Meridian flip panel and in the settings file under `flip_rotation`: `rotate_recordings` and `rotate_live`, set by `PUT /api/mount/flip-rotation` and carried by `status.flip_rotation` (with `active`, `flip_unix`, `turned_over_from`).
2. **The toggle is the mount's turn-over, not the option.** When a flip assist finishes and the picture says the mount turned over (or it was assumed, past the meridian with the target not in view), the engine toggles its in-memory `flip_rotation` state. The options only gate whether recordings and the live view are actually turned while that state is on. A second turned-over flip puts the raw picture back as it was and clears the state. The state is not saved across restarts: a new session starts unrotated.
3. **Recording rotation happens in the engine, per burst, before the frame sink.** At a burst's start the capture job decides (from the state and the option) whether its frames are turned, and every frame of that burst is turned the same way before it enters the shared ring. The file, its SER/FITS headers and a stack made from memory therefore all see the same turned picture, and switching the option mid-burst cannot turn half a burst. Analysis, tracking and guiding keep sensor coordinates: the turn is a property of the recording, not of the live pipeline.
4. **The turn itself is `Frame::rotate180`** (`rustflare-core`): a lossless reversal of the pixels, each pixel's bytes kept together, done in place as a reversal of the pixel order (one byte-buffer `reverse` for 8-bit data; a reverse plus a per-pixel byte swap for 16-bit), with no allocation and no per-pixel `copy_from_slice`, because it runs on the engine thread for every recorded frame while the option is on. `BayerPattern::rotated180` turns the pattern with the picture (the pattern shifted by the last column and row: RGGB to BGGR and GRBG to GBRG at even sizes). The frame carries the turned pattern, so the SER colour id, the FITS `BAYERPAT` and the ring geometry all follow without the writers knowing about flips. Measured with `bench_rotate180` on an Intel Xeon x86-64 machine (2 cores, not a Raspberry Pi 5): a 3000x2000 Mono16 frame (12 MB) took 12.1 ms with the first per-pixel copy and takes 2.8 ms now (about 362 fps spent turning); Mono8 fell from 12.3 ms to 0.5 ms. On a big sensor the turn can still cost frame rate, so the panel and the guide say so, and a turned burst that drops frames raises a notice (`flip_rotation_dropped_frames`).
5. **The notes say so.** A turned burst's sidecar has `details.flip_rotation` (`rotated180`, `flip_unix`, `flip_utc`, `turned_over_from`); its FITS frames carry a COMMENT card; coronagraph lanes store their disc positions in the recorded (turned) frame. `last_flip.flip_rotation` carries the same state after a flip, and the event `flip_rotation_applied` marks each turned burst.
6. **The live view turns in the browser.** While the state is on and `rotate_live` is set, the web UI rotates the picture and its frame-coordinate overlays (the SVG overlay group rotates with the image, and a tap for anchor tracking is mapped back to sensor coordinates). While a region of interest is being chosen the picture is not turned, so the selection stays in sensor coordinates. The preview thread, the coronagraph mask and `/snapshot.jpg` are untouched.
7. **The stacker turns the calibration with a turned burst.** Calibration masters stay sensor-true and are never altered, but a burst whose sidecar (or, for a burst stacked from memory, the recorder's burst message) says `rotated180` is stacked against a copy of its dark and flat turned 180 degrees (`Calibration::rotated180` in the stacker), so a pre-flip master's hot pixels and dust shadows land on their own pixels in the turned frames; the stack's note says the dark/flat were turned. A synthetic burst with a known hot pixel and dust shadow covers it (`a_turned_burst_is_calibrated_with_a_turned_dark_and_flat`).

## Alternatives considered

- Turning the frames in the writer thread (file only): a stack made from memory would then stack unturned frames against turned files, and the ring geometry would disagree with the file.
- Turning every frame at the top of the engine loop (analysis, tracking and preview included): the flip assist itself, its turned-over calibration and the Sun model all reason in sensor coordinates, so the turn would have to be undone or re-derived in each of them.
- Rotating the preview in the preview thread: the coronagraph mask is applied there in sensor coordinates, and the browser overlays are drawn in sensor coordinates, so both would need the turn as well; turning in the browser keeps image and overlays aligned by construction.
- Persisting the turned state across restarts: a new session would then start turned for no reason (the state is relative to this run's first flip).

## Consequences

- A session that spans one flip stacks and animates in one orientation, at the cost of one pixel reversal per recorded frame (only while the option and the state are on).
- The turn is exactly 180 degrees, which is what a mount turning over does to the picture; nothing here learns an angle.
- Flipping by hand with another app and then using Restore counts (the picture decides); a plain Go to Sun that turns the mount over does not, and neither does a flip while the app was off.
- A pre-flip dark or flat still applies to turned frames, turned with them by the stacker (see point 7), and its note says so.
- Not yet verified on a real flip: there is a row in the hardware checklist.
