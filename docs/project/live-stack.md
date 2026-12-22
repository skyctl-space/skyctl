# The live stack engine (EAA slice S1)

Status: built and tested on synthetic star fields only; **not measured on a Pi** (slice S8). Design and decisions:
`deep-sky-eaa-and-monitor-name-2026-12-21.md` (the owner's design note). Code: `crates/stack/src/live/`, tests
`crates/stack/tests/live.rs`. It is additive: the lucky-imaging stacker (`stack`, `align`, ADR 0041's offline path) is not touched, and
the server calls it since S2 (`crates/server/src/livestack.rs`, below).

## API (`skyctl_stack::live`)

* `LiveConfig::new(width, height, Layout::{Mono | Bayer(Bayer)})`: `sigma_clip` (default 3.5, `None` saves memory), `clip_min_frames`
  (6), `detect_sigma` (5), `max_stars` (150), `min_stars` (8), `min_matches` (6), `match_tolerance_px` (1.5), `allow_scale` (off),
  `min_star_fraction` (0.4), `subtract_sky` (on), `threads` (1 or 2).
* `LiveStack::new(cfg)`, `set_calibration(Calibration { dark, flat })`, `add(Pixels::U16 | F32, exposure_s) -> Result<AddOutcome>`,
  `reset()`, `snapshot(&Display) -> Snapshot { picture, stats }`, `stats()`, `plane(c)` (the linear stack),
  `write_checkpoint(w)`, `LiveStack::resume(r, cfg)`.
* `AddOutcome::Added { transform, matched, rms_px, clipped }` or `Rejected { reason, stars_found, matched }` with `Reason`
  `TooFewStars` (cloud, no stars), `StarLoss` (far fewer stars than the reference), `NoMatch` (no transform that stars agree on). A
  rejected frame leaves the stack untouched and is counted in `Stats`. `Err` is only a caller bug (wrong pixel count).
* `Stats`: frames added and rejected (by reason), total exposure of the added frames, mean and last alignment RMS, the last transform
  (rotation and scale via `Similarity`), pixels clipped, reference star count.

## Maths

1. **Detection** (`stars.rs`): the frame's 2x2 block mean (the luminance of a Bayer mosaic, as in ADR 0041; a 2x binning of a mono
   frame), local background = box blur (radius 12), noise = 1.4826 x MAD of the residual, a star = a residual maximum above
   `detect_sigma` noises, whose four direct neighbours carry at least 35 % of the peak (not a hot pixel) and whose ring at about 3
   pixels is below half the peak plus 2 noises (not a satellite or plane trail). Centroid over 5x5; duplicates within 3.5 pixels
   dropped; the brightest `max_stars` kept.
2. **Alignment** (`matching.rs`): triangles of the 40 brightest stars, descriptor (a/c, b/c) of the sorted sides, matched within
   0.02; the 300 closest proposals each give a similarity (Umeyama) that is scored by stars landing within `match_tolerance_px`; the
   best is refined by three least-squares fits on its inliers. Scale is fixed to 1 unless `allow_scale`. Fewer than `min_matches`
   inliers: `NoMatch`. The first frame is the reference; its coordinates are the stack's.
3. **Accumulation** (`mod.rs`): each plane (a Bayer frame: three bilinear planes, `colour::channel_plane`, no white balance) is
   warped into the reference grid (bilinear) after its sky level is matched to the first frame's, then added with Welford's
   update: `n += 1; d = v - mean; mean += d/n; m2 += d (v - mean)`. With a clip, a pixel with at least `clip_min_frames` samples is
   left out when `(v - mean)^2 > k^2 (m2/(n-1) + floor^2)`. A clipped pixel is a pixel, not a frame. Bilinear resampling smooths
   noise slightly, so the noise gain is at least sqrt(N). A trail in the first few frames cannot be clipped (no variance yet).
   Memory: per plane 6 bytes a pixel (mean f32, count u16), 10 with clipping: a 9 MP colour stack is about 160 MB without and 270 MB
   with the clip. No frame history.
4. **Display** (`stretch.rs`): black and white points are percentiles (default 0.5 and 99.95) of the covered pixels; the median of the
   normalised picture is sent to the target level `strength` (default 0.25) by the midtone transfer function
   `MTF(x, m) = (m-1)x / ((2m-1)x - m)` with `m = xm(1-t) / (xm(1-2t)+t)`. `Natural` uses one set for the three planes (a colour
   cast stays), `Vivid` one per plane (the background is neutral), `Mono` shows the mean. 8 or 16 bits. The stack is never changed.
5. **Checkpoint** (`checkpoint.rs`): version 1, little endian, the layout is in the module's header; floats are written as bits, so
   a resumed stack is bit-identical, and a trailing FNV-1a checksum finds a damaged or cut file. Writing it atomically is the
   caller's job (`.part`, sync, rename).

## Known limits

* The star centroids come from the half-size picture (about 0.1 px of noise in a tight field), and the detector is its own small
  one in `crates/stack`: moving `starfind`/`starhfr` into a shared crate (the plan's "pure move") is left to a later slice.
* Alt-az field rotation near the zenith, the common-area crop and the "start a new stack" rules are the caller's (S2).
* Calibration is applied to the mosaic as `(raw - dark) / flat`; building the masters stays in `master.rs`.
* No weighting of frames by quality yet (every added frame counts once).

## Speed

Mac (Apple silicon, other agents running, so rough), 9 MP (3008 x 3008) RGGB, 400 synthetic stars, a frame added after alignment:
**about 170 ms with 1 thread and 125 ms with 2**; a snapshot (stretch) about 70 ms. `cargo test -p skyctl-stack --release --test
live -- --ignored --nocapture bench`. These are **Mac numbers, not Pi numbers**: the design's 0.3 to 0.6 s per 9 MP frame on two Pi
cores is an estimate to be measured in slice S8 (hardware checklist). The debayer and the detection run on one thread.

## Server side (slice S2, observing now)

`crates/server/src/livestack.rs` and `livestack_api.rs`, routes `/api/live-stack*` (`docs/reference/api.md`), `status.live_stack`. Start sets the
exposure (`exposure_us`) and starts the engine's own Still sequence (`CaptureBursts`, FITS, 100000 frames, until stopped); a worker watches
`status.capture.last_file` and adds each new FITS to a `LiveStack` on a blocking thread, one frame at a time. The stack lives in the **server process**
(not in `skyctl-stack`: the frames are files either way and nothing else would read a picture file contract yet); a different process is a later change
if the Pi measurements ask for it (S8). A frame of another size or layout starts a new stack. After 5 frames in a row that do not align the status says
`reset_suggested`. Not built: the plan-executor run kind (Go to and centring), a new stack on a new target or a flip, the Observer role and `#show`,
Live only, Names in the field. No engine file was changed.
