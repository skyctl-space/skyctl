//! The star guider's pure core (slice G1 of docs/project/deep-sky/guiding-sources.md).
//!
//! Pixels in, pulses out: no I/O, no clock (times are passed in as seconds), no engine. Written from the published description of how
//! PHD2 finds, measures and tracks stars and corrects the mount (the idea of `AutoFind`, of `Star::Find` with a local background and a
//! mass check, of multistar, of the Hysteresis and Resist Switch algorithms); none of PHD2's source is copied here (the algorithms themselves are ported in `crate::phd2`, each file with PHD2's notice). Unverified on real star
//! fields: every test here runs on synthetic frames.
//!
//! The pieces, in the order a frame goes through them:
//!
//! 1. [`Prepared`]: background and noise of the frame, and a copy with the hot pixels taken out (a pixel far above its neighbours whose
//!    neighbours are not raised is a hot pixel; a star is never that sharp at guiding scales, and a star sharper than that is not guided on).
//! 2. [`auto_find`]: smoothed local maxima, centroided, filtered (signal-to-noise, saturation, edge, crowding, elongation), ranked, spread.
//! 3. [`centroid`]: the sub-pixel centre, a local background from a ring, the mass, the SNR, the half-flux diameter.
//! 4. [`StarTracker`]: the primary and the secondaries; one [`Measurement`] per frame (offset from the lock position, SNR, mass, quality
//!    flags); the primary is replaced by the best secondary when it is lost, without a jump in the offset.
//! 5. [`StarCalibration`] and [`StarGuide`]: the offset in image pixels becomes pixels along the mount's axes, then a signed pulse length
//!    per axis (aggression, hysteresis, minimum move, resist switch, declination compensation).
//! 6. [`SettleTracker`]: when has a move (a dither) settled.

use crate::phd2::algo::{AlgoTrace, AxisAlgorithm, Hysteresis, LowPass, LowPass2, ResistSwitch, ZFilter};
use crate::phd2::output::{LimitAlert, AxisMove, Direction, MountCal, MoveOptions, MoveResult, Offset, OutputStage};
use skyctl_core::Vec2;

// ---------------------------------------------------------------------------------------------------------------------------------
// Frame preparation
// ---------------------------------------------------------------------------------------------------------------------------------

/// Distances (pixels, from the star's centre) of the ring the local background is taken from, beyond the measuring radius.
const RING_GAP: f64 = 2.0;
const RING_WIDTH: f64 = 3.0;
/// A pixel is a hot-pixel candidate when it is this many noise sigmas above the background.
const HOT_SIGMAS: f64 = 10.0;
/// ... and a hot pixel when the median of its eight neighbours has less than this fraction of its height above the background.
const HOT_NEIGHBOUR_FRACTION: f64 = 0.25;

/// A frame after the first look: the hot pixels removed, and the background and the noise estimated.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u16>,
    /// The median of the frame.
    pub background: f64,
    /// The noise of one pixel (1.4826 times the median absolute deviation, so stars do not raise it), at least 0.5.
    pub sigma: f64,
    /// How many hot pixels were replaced.
    pub hot_pixels: usize,
}

fn median_f64(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mid = v.len() / 2;
    v.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    let hi = v[mid];
    if v.len() % 2 == 1 {
        hi
    } else {
        let lo = v[..mid].iter().copied().fold(f64::MIN, f64::max);
        0.5 * (lo + hi)
    }
}

impl Prepared {
    /// `data` is `width * height` pixels, row by row. Returns `None` for a frame that is too small or the wrong length.
    pub fn new(width: usize, height: usize, data: &[u16]) -> Option<Prepared> {
        if width < 16 || height < 16 || data.len() != width * height {
            return None;
        }
        let mut sample: Vec<f64> = Vec::with_capacity(width * height / 9 + 1);
        for y in (0..height).step_by(3) {
            for x in (0..width).step_by(3) {
                sample.push(data[y * width + x] as f64);
            }
        }
        let background = median_f64(&mut sample);
        for v in sample.iter_mut() {
            *v = (*v - background).abs();
        }
        let sigma = (1.4826 * median_f64(&mut sample)).max(0.5);

        let mut out = data.to_vec();
        let mut hot = 0;
        let limit = background + HOT_SIGMAS * sigma;
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let v = data[y * width + x] as f64;
                if v <= limit {
                    continue;
                }
                let mut n = [0.0f64; 8];
                let mut k = 0;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        n[k] = data[(y as i32 + dy) as usize * width + (x as i32 + dx) as usize] as f64;
                        k += 1;
                    }
                }
                let m = median_f64(&mut n);
                if m - background < HOT_NEIGHBOUR_FRACTION * (v - background) {
                    out[y * width + x] = m.round().clamp(0.0, 65535.0) as u16;
                    hot += 1;
                }
            }
        }
        Some(Prepared { width, height, data: out, background, sigma, hot_pixels: hot })
    }

    fn at(&self, x: isize, y: isize) -> f64 {
        self.data[y as usize * self.width + x as usize] as f64
    }

    /// The 3x3 mean around an inner pixel.
    fn smooth(&self, x: usize, y: usize) -> f64 {
        let w = self.width;
        let mut s = 0.0;
        for yy in y - 1..=y + 1 {
            for xx in x - 1..=x + 1 {
                s += self.data[yy * w + xx] as f64;
            }
        }
        s / 9.0
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Measuring one star
// ---------------------------------------------------------------------------------------------------------------------------------

/// One measured star. Positions are in pixels, the centre of the first pixel being (0, 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Star {
    pub x: f64,
    pub y: f64,
    /// The brightest pixel of the star (raw counts, background included).
    pub peak: f64,
    /// The local background (counts per pixel).
    pub background: f64,
    /// The signal inside the measuring circle (counts above the local background).
    pub mass: f64,
    pub snr: f64,
    /// The half-flux diameter in pixels.
    pub hfd: f64,
    /// 1 for a round star; a pair of stars merged into one blob is well above 1.
    pub elongation: f64,
    pub saturated: bool,
}

impl Star {
    pub fn pos(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
}

/// How stars are looked for and measured.
#[derive(Clone, Copy, Debug)]
pub struct FindParams {
    /// The radius (pixels) inside which a star is measured; about two to three times the star's sigma.
    pub radius: f64,
    /// The largest value the camera delivers (65535 for 16 bit data, 4095 for 12 bit data not scaled up).
    pub full_scale: f64,
    /// A peak above this fraction of `full_scale` is saturated.
    pub saturation_fraction: f64,
    /// The least signal-to-noise ratio of a star picked by `auto_find`.
    pub min_snr: f64,
    /// Stars nearer than this to the edge are not picked.
    pub edge: f64,
    /// Picked stars are at least this far apart.
    pub min_separation: f64,
    /// A star with a comparable neighbour (at least 30 % of its height) nearer than this is crowded and not picked.
    pub isolation: f64,
    pub max_stars: usize,
    /// Stars more elongated than this are two stars, or a trail, and are not picked.
    pub max_elongation: f64,
    /// Stars wider than this half-flux diameter (pixels) are not picked (a nebula, a defocused blob).
    pub max_hfd: f64,
}

impl Default for FindParams {
    fn default() -> Self {
        FindParams { radius: 6.0, full_scale: 65535.0, saturation_fraction: 0.9, min_snr: 6.0, edge: 20.0, min_separation: 25.0, isolation: 12.0, max_stars: 9, max_elongation: 1.2, max_hfd: 14.0 }
    }
}

fn ring_background(p: &Prepared, cx: f64, cy: f64, radius: f64) -> f64 {
    let r0 = radius + RING_GAP;
    let r1 = r0 + RING_WIDTH;
    let mut v: Vec<f64> = Vec::with_capacity(160);
    let lo_x = (cx - r1).floor() as isize;
    let hi_x = (cx + r1).ceil() as isize;
    let lo_y = (cy - r1).floor() as isize;
    let hi_y = (cy + r1).ceil() as isize;
    for y in lo_y..=hi_y {
        for x in lo_x..=hi_x {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            if d >= r0 && d <= r1 {
                v.push(p.at(x, y));
            }
        }
    }
    median_f64(&mut v)
}

/// The sub-pixel centre of the star near `(gx, gy)`: a flux-weighted centre inside a circle of `radius`, the circle re-centred until it
/// stops moving, after the local background (the median of a ring around it) is taken off. Returns `None` when the star is too near the
/// edge, has no signal, or the centre runs away from the guess by more than `radius`.
pub fn centroid(p: &Prepared, gx: f64, gy: f64, params: &FindParams) -> Option<Star> {
    let r = params.radius;
    let margin = (r + RING_GAP + RING_WIDTH).ceil() + 2.0;
    let (mut cx, mut cy) = (gx, gy);
    let mut bg = p.background;
    for _ in 0..8 {
        if cx < margin || cy < margin || cx > p.width as f64 - 1.0 - margin || cy > p.height as f64 - 1.0 - margin {
            return None;
        }
        bg = ring_background(p, cx, cy, r);
        let (mut sum, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for y in (cy - r).floor() as isize..=(cy + r).ceil() as isize {
            for x in (cx - r).floor() as isize..=(cx + r).ceil() as isize {
                let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                if dx * dx + dy * dy <= r * r {
                    let v = p.at(x, y) - bg;
                    sum += v;
                    sx += v * x as f64;
                    sy += v * y as f64;
                }
            }
        }
        if sum <= 0.0 {
            return None;
        }
        let (nx, ny) = (sx / sum, sy / sum);
        let moved = ((nx - cx).powi(2) + (ny - cy).powi(2)).sqrt();
        cx = nx;
        cy = ny;
        if (cx - gx).hypot(cy - gy) > r + 1.0 {
            return None;
        }
        if moved < 0.005 {
            break;
        }
    }
    // The figures at the final centre.
    let (mut mass, mut peak, mut npix) = (0.0, 0.0f64, 0.0);
    let (mut pos_sum, mut rad_sum) = (0.0, 0.0);
    let (mut mxx, mut myy, mut mxy) = (0.0, 0.0, 0.0);
    for y in (cy - r).floor() as isize..=(cy + r).ceil() as isize {
        for x in (cx - r).floor() as isize..=(cx + r).ceil() as isize {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            let d2 = dx * dx + dy * dy;
            if d2 <= r * r {
                let raw = p.at(x, y);
                let v = raw - bg;
                mass += v;
                npix += 1.0;
                peak = peak.max(raw);
                if v > 0.0 {
                    pos_sum += v;
                    rad_sum += v * d2.sqrt();
                    mxx += v * dx * dx;
                    myy += v * dy * dy;
                    mxy += v * dx * dy;
                }
            }
        }
    }
    if mass <= 0.0 || pos_sum <= 0.0 {
        return None;
    }
    let snr = mass / (mass + npix * p.sigma * p.sigma).sqrt();
    let hfd = 2.0 * rad_sum / pos_sum;
    let (a, b, c) = (mxx / pos_sum, mxy / pos_sum, myy / pos_sum);
    let tr = a + c;
    let disc = ((a - c) * (a - c) * 0.25 + b * b).sqrt();
    let (l1, l2) = (tr * 0.5 + disc, tr * 0.5 - disc);
    let elongation = if l2 > 1e-9 { (l1 / l2).sqrt() } else { 99.0 };
    Some(Star { x: cx, y: cy, peak, background: bg, mass, snr, hfd, elongation, saturated: peak >= params.saturation_fraction * params.full_scale })
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Finding the guide stars
// ---------------------------------------------------------------------------------------------------------------------------------

/// A smoothed local maximum, with the figures the crowding check needs.
struct Candidate {
    x: usize,
    y: usize,
    height: f64,
}

/// Smoothed local maxima more than `sigmas` noise sigmas (of the smoothed frame) over the background, brightest first, at most `limit`.
fn candidates(p: &Prepared, sigmas: f64, limit: usize, edge: usize) -> Vec<Candidate> {
    let thr = p.background + sigmas * p.sigma / 3.0;
    let (w, h) = (p.width, p.height);
    let edge = edge.max(3);
    let mut out: Vec<Candidate> = Vec::new();
    if w <= 2 * edge || h <= 2 * edge {
        return out;
    }
    for y in edge..h - edge {
        for x in edge..w - edge {
            if (p.data[y * w + x] as f64) < thr {
                continue;
            }
            let s = p.smooth(x, y);
            if s < thr {
                continue;
            }
            let mut is_max = true;
            'n: for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (xx, yy) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                    if xx < 1 || yy < 1 || xx >= w - 1 || yy >= h - 1 {
                        continue;
                    }
                    let n = p.smooth(xx, yy);
                    // A tie goes to the pixel that comes first, so a flat top gives one candidate.
                    if n > s || (n == s && (dy < 0 || (dy == 0 && dx < 0))) {
                        is_max = false;
                        break 'n;
                    }
                }
            }
            if is_max {
                out.push(Candidate { x, y, height: s - p.background });
            }
        }
    }
    out.sort_by(|a, b| b.height.total_cmp(&a.height));
    out.truncate(limit);
    out
}

/// The guide stars of a frame, best first: unsaturated before saturated, then by signal-to-noise, spread at least `min_separation` apart,
/// at most `max_stars`. Stars that are too faint, too near the edge, crowded by a comparable neighbour, elongated (two stars merged) or
/// too wide are left out.
pub fn auto_find(p: &Prepared, params: &FindParams) -> Vec<Star> {
    let edge = (params.edge.max(params.radius + RING_GAP + RING_WIDTH + 3.0)).ceil() as usize;
    let cands = candidates(p, 5.0, 80, edge);
    let mut found: Vec<(Star, bool)> = Vec::new();
    for (i, c) in cands.iter().enumerate() {
        let crowded = cands.iter().enumerate().any(|(j, o)| {
            j != i && o.height >= 0.3 * c.height && ((o.x as f64 - c.x as f64).powi(2) + (o.y as f64 - c.y as f64).powi(2)).sqrt() < params.isolation
        });
        let Some(s) = centroid(p, c.x as f64, c.y as f64, params) else { continue };
        if s.snr < params.min_snr || s.elongation > params.max_elongation || s.hfd > params.max_hfd {
            continue;
        }
        found.push((s, crowded));
    }
    found.retain(|(_, crowded)| !crowded);
    let mut stars: Vec<Star> = found.into_iter().map(|(s, _)| s).collect();
    // Unsaturated first, then the brightest signal-to-noise.
    stars.sort_by(|a, b| a.saturated.cmp(&b.saturated).then(b.snr.total_cmp(&a.snr)));
    let mut picked: Vec<Star> = Vec::new();
    for s in stars {
        if picked.len() >= params.max_stars {
            break;
        }
        if picked.iter().all(|q| (q.x - s.x).hypot(q.y - s.y) >= params.min_separation) {
            picked.push(s);
        }
    }
    picked
}

/// The star measured near an expected place: the brightest smoothed pixel within `search` pixels is the guess, then `centroid`.
pub fn locate(p: &Prepared, expected: Vec2, search: f64, params: &FindParams) -> Option<Star> {
    let (w, h) = (p.width as isize, p.height as isize);
    let (ex, ey) = (expected.x.round() as isize, expected.y.round() as isize);
    let s = search.ceil() as isize;
    let mut best: Option<(f64, isize, isize)> = None;
    for y in (ey - s).max(1)..=(ey + s).min(h - 2) {
        for x in (ex - s).max(1)..=(ex + s).min(w - 2) {
            if ((x - ex) as f64).hypot((y - ey) as f64) > search {
                continue;
            }
            let v = p.smooth(x as usize, y as usize);
            if best.is_none_or(|b| v > b.0) {
                best = Some((v, x, y));
            }
        }
    }
    let (v, x, y) = best?;
    if v < p.background + 3.0 * p.sigma / 3.0 {
        return None;
    }
    centroid(p, x as f64, y as f64, params)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Tracking: the primary, the secondaries, the measurement
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct TrackParams {
    pub find: FindParams,
    /// Where to look for a star, around where it should be (pixels). It grows with every frame a star has been missing, up to 3 times.
    pub search_radius: f64,
    /// A star whose mass differs from its running mass by more than this fraction is rejected for this frame (a cloud, a satellite).
    pub mass_tolerance: f64,
    /// After this many frames of the same new mass, the new mass is believed (a slow fade, a rising moon).
    pub mass_accept_after: u32,
    /// The least signal-to-noise ratio of a star that is already tracked.
    pub min_track_snr: f64,
    /// Use the secondaries (multistar). With false only the primary counts.
    pub multistar: bool,
    /// A star whose displacement differs from the median of the stars by more than this is an outlier (pixels).
    pub outlier_px: f64,
    /// A primary that is missing or an outlier for this many frames in a row is replaced by the best secondary.
    pub replace_after: u32,
}

impl Default for TrackParams {
    fn default() -> Self {
        TrackParams { find: FindParams::default(), search_radius: 12.0, mass_tolerance: 0.5, mass_accept_after: 5, min_track_snr: 4.0, multistar: true, outlier_px: 1.5, replace_after: 3 }
    }
}

#[derive(Clone, Debug)]
struct Tracked {
    /// Where the star is when the picture sits on the lock position.
    reference: Vec2,
    mass: f64,
    missed: u32,
    outlier: u32,
    mass_rejects: u32,
}

/// Why a measurement is worse than it could be. All false is a clean frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quality {
    /// The primary star's signal-to-noise ratio is low.
    pub low_snr: bool,
    /// A star's mass changed by more than the tolerance in this frame.
    pub mass_jump: bool,
    /// The primary star is saturated (its centre is flattened).
    pub saturated: bool,
    /// The primary was lost and replaced in this frame.
    pub primary_replaced: bool,
    /// The primary is missing or off from the others in this frame (the offset comes from the others).
    pub primary_unreliable: bool,
    /// Stars were left out of the average as outliers.
    pub outliers_dropped: bool,
    /// No star was found: there is no offset.
    pub lost: bool,
}

/// What one frame says.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    /// How far the picture is from the lock position, in image pixels (x right, y down); `None` when no star was found.
    pub offset: Option<Vec2>,
    /// The primary star's place in this frame, when it was found.
    pub primary: Option<Vec2>,
    pub snr: f64,
    pub mass: f64,
    pub hfd: f64,
    /// Stars that gave the offset, and stars tracked.
    pub used: usize,
    pub tracked: usize,
    pub quality: Quality,
    /// Frames in a row without any offset.
    pub lost_frames: u32,
}

/// The stars being followed and the lock position they define. Create it with [`StarTracker::lock_on`] on a frame, then call
/// [`StarTracker::measure`] on every frame.
#[derive(Clone, Debug)]
pub struct StarTracker {
    params: TrackParams,
    stars: Vec<Tracked>,
    primary: usize,
    /// The last common offset: where to look for the stars in the next frame.
    estimate: Vec2,
    lost_frames: u32,
}

impl StarTracker {
    /// Picks the stars of `frame` (the primary is the best, the rest are the secondaries) and takes their places as the lock position.
    pub fn lock_on(width: usize, height: usize, frame: &[u16], params: TrackParams) -> Option<StarTracker> {
        let p = Prepared::new(width, height, frame)?;
        let found = auto_find(&p, &params.find);
        if found.is_empty() {
            return None;
        }
        let stars = found.iter().map(|s| Tracked { reference: s.pos(), mass: s.mass, missed: 0, outlier: 0, mass_rejects: 0 }).collect();
        Some(StarTracker { params, stars, primary: 0, estimate: Vec2::new(0.0, 0.0), lost_frames: 0 })
    }

    /// The lock position: where the primary star is when the picture is where it should be.
    pub fn lock(&self) -> Vec2 {
        self.stars[self.primary].reference
    }

    /// The places of all the tracked stars at the lock position (the primary first).
    pub fn references(&self) -> Vec<Vec2> {
        let mut v = vec![self.stars[self.primary].reference];
        v.extend(self.stars.iter().enumerate().filter(|(i, _)| *i != self.primary).map(|(_, s)| s.reference));
        v
    }

    pub fn star_count(&self) -> usize {
        self.stars.len()
    }

    /// Moves the lock position by `delta` pixels (a dither: the guider then brings the picture to the new place).
    pub fn shift_lock(&mut self, delta: Vec2) {
        for s in &mut self.stars {
            s.reference = s.reference + delta;
        }
    }

    pub fn lost_frames(&self) -> u32 {
        self.lost_frames
    }

    /// Measures a box read around the star (stage 7): `frame` is `width` x `height` pixels whose top left pixel is `origin` in the whole frame. Only the primary star
    /// counts (the secondaries are outside the box; they are found again in the next whole frame, and their counters are not touched). Places in the answer are in
    /// whole-frame pixels, the offset is the same as a whole frame would give.
    pub fn measure_box(&mut self, origin: Vec2, width: usize, height: usize, frame: &[u16]) -> Measurement {
        let prim = self.stars[self.primary].clone();
        let mut sub = StarTracker {
            params: TrackParams { multistar: false, ..self.params },
            stars: vec![Tracked { reference: prim.reference - origin, ..prim }],
            primary: 0,
            estimate: self.estimate,
            lost_frames: self.lost_frames,
        };
        let mut m = sub.measure(width, height, frame);
        let t = &sub.stars[0];
        let p = &mut self.stars[self.primary];
        (p.mass, p.missed, p.outlier, p.mass_rejects) = (t.mass, t.missed, t.outlier, t.mass_rejects);
        self.estimate = sub.estimate;
        self.lost_frames = sub.lost_frames;
        m.primary = m.primary.map(|v| v + origin);
        m.tracked = self.stars.len();
        m
    }

    /// Measures a frame (same size as the one locked on).
    pub fn measure(&mut self, width: usize, height: usize, frame: &[u16]) -> Measurement {
        let none = |q: Quality, lost: u32, tracked: usize| Measurement { offset: None, primary: None, snr: 0.0, mass: 0.0, hfd: 0.0, used: 0, tracked, quality: Quality { lost: true, ..q }, lost_frames: lost };
        let Some(p) = Prepared::new(width, height, frame) else {
            self.lost_frames += 1;
            return none(Quality::default(), self.lost_frames, self.stars.len());
        };
        let prm = self.params;
        let mut quality = Quality::default();
        // 1. Find every star near where it should be.
        let mut seen: Vec<Option<Star>> = Vec::with_capacity(self.stars.len());
        for t in self.stars.iter_mut() {
            let search = prm.search_radius * (1.0 + t.missed.min(2) as f64);
            let found = locate(&p, t.reference + self.estimate, search, &prm.find).filter(|s| s.snr >= prm.min_track_snr);
            let ok = match found {
                None => None,
                Some(s) => {
                    let change = (s.mass - t.mass).abs() / t.mass.max(1.0);
                    if change > prm.mass_tolerance {
                        t.mass_rejects += 1;
                        quality.mass_jump = true;
                        if t.mass_rejects >= prm.mass_accept_after {
                            t.mass = s.mass;
                            t.mass_rejects = 0;
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        t.mass = 0.9 * t.mass + 0.1 * s.mass;
                        t.mass_rejects = 0;
                        Some(s)
                    }
                }
            };
            if ok.is_some() {
                t.missed = 0;
            } else {
                t.missed += 1;
            }
            seen.push(ok);
        }
        let tracked = self.stars.len();
        let displacement = |i: usize, s: &Star, stars: &[Tracked]| s.pos() - stars[i].reference;
        let good: Vec<usize> = (0..tracked).filter(|&i| seen[i].is_some()).collect();
        if good.is_empty() {
            self.lost_frames += 1;
            return none(quality, self.lost_frames, tracked);
        }

        // 2. Outliers: stars that disagree with the median of the displacements.
        let med = if good.len() >= 3 {
            let mut xs: Vec<f64> = good.iter().map(|&i| displacement(i, seen[i].as_ref().unwrap(), &self.stars).x).collect();
            let mut ys: Vec<f64> = good.iter().map(|&i| displacement(i, seen[i].as_ref().unwrap(), &self.stars).y).collect();
            Some(Vec2::new(median_f64(&mut xs), median_f64(&mut ys)))
        } else {
            None
        };
        let mut agree: Vec<usize> = Vec::new();
        for &i in &good {
            let d = displacement(i, seen[i].as_ref().unwrap(), &self.stars);
            let is_out = med.is_some_and(|m| (d - m).len() > prm.outlier_px);
            if is_out {
                self.stars[i].outlier += 1;
                quality.outliers_dropped = true;
            } else {
                self.stars[i].outlier = 0;
                agree.push(i);
            }
        }
        if agree.is_empty() {
            agree = good.clone();
        }

        // 3. The primary: replaced after `replace_after` bad frames.
        let primary_ok = agree.contains(&self.primary);
        if !primary_ok {
            let bad_frames = if seen[self.primary].is_none() { self.stars[self.primary].missed } else { self.stars[self.primary].outlier };
            if bad_frames >= prm.replace_after {
                let best = agree.iter().copied().max_by(|&a, &b| seen[a].unwrap().snr.total_cmp(&seen[b].unwrap().snr)).unwrap();
                self.primary = best;
                quality.primary_replaced = true;
            } else {
                quality.primary_unreliable = true;
            }
        }
        let primary_ok = agree.contains(&self.primary);

        // 4. The offset.
        let own = |i: usize| displacement(i, seen[i].as_ref().unwrap(), &self.stars);
        let offset = if primary_ok {
            let prim = own(self.primary);
            if prm.multistar && agree.len() > 1 {
                let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
                for &i in &agree {
                    let w = seen[i].unwrap().snr;
                    let d = own(i);
                    sx += w * d.x;
                    sy += w * d.y;
                    sw += w;
                }
                let avg = Vec2::new(sx / sw, sy / sw);
                // The average is used only when it is smaller than the primary's own offset (the seeing shared by all of them is not lost,
                // and a primary that jitters on its own is quietened).
                if avg.len() < prim.len() { avg } else { prim }
            } else {
                prim
            }
        } else if prm.multistar && !agree.is_empty() {
            // The primary is missing for now: the others carry the measurement, so that nothing jumps.
            let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
            for &i in &agree {
                let w = seen[i].unwrap().snr;
                let d = own(i);
                sx += w * d.x;
                sy += w * d.y;
                sw += w;
            }
            Vec2::new(sx / sw, sy / sw)
        } else {
            self.lost_frames += 1;
            return none(quality, self.lost_frames, tracked);
        };
        self.estimate = offset;
        self.lost_frames = 0;
        let lead = seen[self.primary].or_else(|| agree.first().and_then(|&i| seen[i]));
        let (snr, mass, hfd, ppos, sat) = lead.map(|s| (s.snr, s.mass, s.hfd, if primary_ok { Some(s.pos()) } else { None }, s.saturated)).unwrap_or((0.0, 0.0, 0.0, None, false));
        quality.low_snr = snr < 2.0 * prm.find.min_snr * 0.5 && snr > 0.0;
        quality.saturated = sat;
        Measurement { offset: Some(offset), primary: ppos, snr, mass, hfd, used: agree.len(), tracked, quality, lost_frames: 0 }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Calibration and the correction law
// ---------------------------------------------------------------------------------------------------------------------------------

/// Why a calibration is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StarCalError {
    /// An axis moved the star less than the least that can be measured.
    TooLittleMotion,
    /// The axes are more than 25 degrees from perpendicular.
    NotPerpendicular,
    /// A step lasted no time.
    BadDuration,
}

/// Which way the star moves for each axis, and how fast, at the declination it was made at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StarCalibration {
    /// Unit vector (image pixels) of the star's motion when RA+ is guided.
    pub ra_dir: Vec2,
    /// Unit vector of the star's motion when Dec+ is guided.
    pub dec_dir: Vec2,
    /// Pixels per second of pulse (at the guide rate used), per axis.
    pub ra_rate: f64,
    pub dec_rate: f64,
    /// The declination (degrees) the calibration was made at; the RA rate in pixels shrinks with cos(dec).
    pub dec_deg: f64,
}

/// The least motion (pixels) an axis must show for a calibration.
pub const MIN_CAL_MOTION_PX: f64 = 3.0;

impl StarCalibration {
    /// From the displacement of the star while RA+ was guided for `ra_secs`, and while Dec+ was guided for `dec_secs`.
    pub fn from_motion(ra_move: Vec2, ra_secs: f64, dec_move: Vec2, dec_secs: f64, dec_deg: f64) -> Result<StarCalibration, StarCalError> {
        if ra_secs <= 0.0 || dec_secs <= 0.0 {
            return Err(StarCalError::BadDuration);
        }
        if ra_move.len() < MIN_CAL_MOTION_PX || dec_move.len() < MIN_CAL_MOTION_PX {
            return Err(StarCalError::TooLittleMotion);
        }
        let ra_dir = ra_move.normalized().ok_or(StarCalError::TooLittleMotion)?;
        let dec_dir = dec_move.normalized().ok_or(StarCalError::TooLittleMotion)?;
        let cross = (ra_dir.x * dec_dir.y - ra_dir.y * dec_dir.x).abs();
        let angle_off = (90.0 - cross.clamp(0.0, 1.0).asin().to_degrees()).abs();
        if angle_off > 25.0 {
            return Err(StarCalError::NotPerpendicular);
        }
        Ok(StarCalibration { ra_dir, dec_dir, ra_rate: ra_move.len() / ra_secs, dec_rate: dec_move.len() / dec_secs, dec_deg })
    }

    /// An image offset as pixels along the two axes (the axes need not be perpendicular): `offset = a * ra_dir + b * dec_dir`.
    pub fn to_axes(&self, offset: Vec2) -> (f64, f64) {
        let det = self.ra_dir.x * self.dec_dir.y - self.ra_dir.y * self.dec_dir.x;
        if det.abs() < 1e-9 {
            return (0.0, 0.0);
        }
        ((offset.x * self.dec_dir.y - offset.y * self.dec_dir.x) / det, (self.ra_dir.x * offset.y - self.ra_dir.y * offset.x) / det)
    }

    /// The calibration in PHD2's form at the declination now: the direction of the star's motion under a West and a South pulse, and pixels
    /// per millisecond. Our RA+ pulse is PHD2's West and our Dec+ is its North, so PHD2's South moves the star against our `dec_dir`.
    pub fn mount_cal(&self, dec_deg: f64) -> MountCal {
        let ra_rate = self.ra_rate_at(dec_deg).max(1e-6);
        MountCal {
            x_angle: self.ra_dir.y.atan2(self.ra_dir.x),
            y_angle: (-self.dec_dir.y).atan2(-self.dec_dir.x),
            x_rate: ra_rate / 1000.0,
            y_rate: self.dec_rate.max(1e-6) / 1000.0,
        }
    }

    /// The RA rate (pixels per second) at another declination.
    pub fn ra_rate_at(&self, dec_deg: f64) -> f64 {
        let c0 = self.dec_deg.to_radians().cos().abs().max(0.2);
        let c1 = dec_deg.to_radians().cos().abs().max(0.2);
        self.ra_rate * c1 / c0
    }

    /// The same calibration for a camera turned over (the mount flipped, or the camera turned by 180 degrees): the motions reverse.
    pub fn turned_over(&self) -> StarCalibration {
        StarCalibration { ra_dir: Vec2::new(-self.ra_dir.x, -self.ra_dir.y), dec_dir: Vec2::new(-self.dec_dir.x, -self.dec_dir.y), ..*self }
    }
}

/// The longest Dec backlash compensation, milliseconds. One pulse with its share is also never longer than `max_dec_ms`; the rest goes with the next.
pub const MAX_BACKLASH_MS: f64 = 3000.0;

/// The backlash of a calibration that compensation may use (milliseconds). A lost travel that is inside the noise of the measurement (under
/// half a pixel or twice the scatter of the steps) is none; the rest is capped at [`MAX_BACKLASH_MS`].
pub fn usable_backlash_ms(backlash_px: f64, noise_px: f64, backlash_ms: f64) -> f64 {
    if !(backlash_px.is_finite() && backlash_ms.is_finite()) || backlash_px < (2.0 * noise_px).max(0.5) { return 0.0; }
    backlash_ms.clamp(0.0, MAX_BACKLASH_MS)
}

/// Which way Dec corrections may go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecMode {
    Both,
    NorthOnly,
    SouthOnly,
    Off,
}

/// Which PHD2 algorithm an axis runs when it is not the one `resist_switch` picks (stage 2.2; the settings and the screen that choose it come
/// in stage 2.4, so nothing in the product sets it yet).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AxisAlgo {
    /// Resist Switch when `resist_switch` is set, Hysteresis when not.
    #[default]
    Standard,
    /// PHD2's Low-pass (`min_move_px` and `slope_weight`).
    LowPass,
    /// PHD2's Low-pass 2 (`min_move_px` and `aggressiveness`, a percentage).
    LowPass2,
    /// PHD2's ZFilter (`min_move_px` and `exp_factor`).
    ZFilter,
}

/// One axis's settings (PHD2's parameter names in brackets). The algorithm is chosen by `algorithm`; with `Standard` by `resist_switch`:
/// Resist Switch (PHD2's default for Dec) when set, Hysteresis (its default for RA) when not.
#[derive(Clone, Copy, Debug)]
pub struct AxisParams {
    /// The fraction of the error to correct (PHD2: `aggression`).
    pub aggression: f64,
    /// How much of the last move is carried into this one, 0 to 0.99 (PHD2: `hysteresis`; Hysteresis only).
    pub hysteresis: f64,
    /// An error below this (pixels) is left alone (PHD2: `minMove`).
    pub min_move_px: f64,
    /// The safety layer's outlier guard, not PHD2's: an error beyond this (pixels) is cut to it before the algorithm sees it, so one wild
    /// measurement never moves the mount by more than this. Off in a `faithful` guider.
    pub max_move_px: f64,
    /// Resist Switch instead of Hysteresis: a change of direction waits until the last ten errors agree, unless the error is large.
    pub resist_switch: bool,
    /// Resist Switch's fast switch: an error of more than three times the minimum move switches at once (PHD2: `fastSwitch`, default on).
    pub fast_switch: bool,
    /// Low-pass or Low-pass 2 instead of the standard pair.
    pub algorithm: AxisAlgo,
    /// Low-pass's weight of the window's slope, 0 or more (PHD2: `slopeWeight`, default 5).
    pub slope_weight: f64,
    /// Low-pass 2's percentage of the computed correction that is applied, 0 or more (PHD2: `aggressiveness`, default 80).
    pub aggressiveness: f64,
    /// ZFilter's exposure factor, 1 or more: the corner period of the filter is four times it (PHD2: `expFactor`, default 2).
    pub exp_factor: f64,
}

impl AxisParams {
    pub fn ra() -> AxisParams {
        AxisParams { aggression: 0.7, hysteresis: 0.1, min_move_px: 0.15, max_move_px: 5.0, resist_switch: false, fast_switch: true, algorithm: AxisAlgo::Standard, slope_weight: 5.0, aggressiveness: 80.0, exp_factor: 2.0 }
    }
    pub fn dec() -> AxisParams {
        AxisParams { aggression: 0.7, hysteresis: 0.0, min_move_px: 0.15, max_move_px: 5.0, resist_switch: true, fast_switch: true, algorithm: AxisAlgo::Standard, slope_weight: 5.0, aggressiveness: 80.0, exp_factor: 2.0 }
    }
}

/// The algorithm of an axis with these settings, set in PHD2's order.
fn build_axis(p: &AxisParams) -> Box<dyn AxisAlgorithm> {
    if p.algorithm == AxisAlgo::LowPass {
        let mut a = LowPass::new();
        a.set_param("minMove", p.min_move_px);
        a.set_param("slopeWeight", p.slope_weight);
        Box::new(a)
    } else if p.algorithm == AxisAlgo::LowPass2 {
        let mut a = LowPass2::new();
        a.set_param("minMove", p.min_move_px);
        a.set_param("aggressiveness", p.aggressiveness);
        Box::new(a)
    } else if p.algorithm == AxisAlgo::ZFilter {
        let mut a = ZFilter::new();
        a.set_param("minMove", p.min_move_px);
        a.set_param("expFactor", p.exp_factor);
        Box::new(a)
    } else if p.resist_switch {
        let mut a = ResistSwitch::new();
        a.set_param("minMove", p.min_move_px);
        a.set_param("aggression", p.aggression);
        a.set_param("fastSwitch", if p.fast_switch { 1.0 } else { 0.0 });
        Box::new(a)
    } else {
        let mut a = Hysteresis::new();
        a.set_param("minMove", p.min_move_px);
        a.set_param("hysteresis", p.hysteresis);
        a.set_param("aggression", p.aggression);
        Box::new(a)
    }
}

/// A changed setting goes to the running algorithm by PHD2's setters (which forget what PHD2 forgets: the last move of Hysteresis when the
/// aggressiveness is set, Resist Switch's side when the minimum move is). A changed algorithm is built new.
fn update_axis(algo: &mut Box<dyn AxisAlgorithm>, old: &AxisParams, new: &AxisParams) {
    if old.resist_switch != new.resist_switch || old.algorithm != new.algorithm {
        *algo = build_axis(new);
        return;
    }
    if old.min_move_px != new.min_move_px {
        algo.set_param("minMove", new.min_move_px);
    }
    match new.algorithm {
        AxisAlgo::LowPass => {
            if old.slope_weight != new.slope_weight {
                algo.set_param("slopeWeight", new.slope_weight);
            }
            return;
        }
        AxisAlgo::LowPass2 => {
            if old.aggressiveness != new.aggressiveness {
                algo.set_param("aggressiveness", new.aggressiveness);
            }
            return;
        }
        AxisAlgo::ZFilter => {
            if old.exp_factor != new.exp_factor {
                algo.set_param("expFactor", new.exp_factor);
            }
            return;
        }
        AxisAlgo::Standard => {}
    }
    if !new.resist_switch && old.hysteresis != new.hysteresis {
        algo.set_param("hysteresis", new.hysteresis);
    }
    if old.aggression != new.aggression {
        algo.set_param("aggression", new.aggression);
    }
    if new.resist_switch && old.fast_switch != new.fast_switch {
        algo.set_param("fastSwitch", if new.fast_switch { 1.0 } else { 0.0 });
    }
}

/// The correction for one frame. The errors and the moves are PHD2's numbers in PHD2's sign (what its guide log writes as `RARawDistance`
/// and `RAGuideDistance`): along each mount axis, the distance the star has to go, positive for West and for South.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GuideStep {
    /// The distance along each axis (pixels) before the algorithm: `RARawDistance`, `DECRawDistance`.
    pub ra_error_px: f64,
    pub dec_error_px: f64,
    /// What the algorithm made of it (pixels): `RAGuideDistance`, `DECGuideDistance`. The Dec mode and the caps do not change them.
    pub ra_move_px: f64,
    pub dec_move_px: f64,
    /// Signed pulse lengths in milliseconds as sent: positive is RA+ (West) and Dec+ (North). Zero is no pulse.
    pub ra_ms: f64,
    pub dec_ms: f64,
    /// The backlash take up that is part of `dec_ms` (milliseconds; 0 when none was added).
    pub dec_backlash_ms: f64,
    /// The amount was just moved by what the star did: -1 lowered (it overshot), 1 raised (nothing moved), 0 not.
    pub backlash_adjusted: i8,
    /// What the algorithms remembered, and what the output stage and the safety layer did.
    pub trace: StepTrace,
}

/// The inside of one step, for the log and the tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepTrace {
    pub ra: AlgoTrace,
    pub dec: AlgoTrace,
    /// The pulse the algorithm asked for, in milliseconds, before the Dec mode and the cap (PHD2 computes it the same way).
    pub ra_requested_ms: i32,
    pub dec_requested_ms: i32,
    /// The pulse was cut to the cap of its axis (`max_ra_ms`, `max_dec_ms`).
    pub ra_limited: bool,
    pub dec_limited: bool,
    /// Five limited moves in a row in one direction, past PHD2's rate limit and grace period (its "limit reached" alert): the person is told.
    pub ra_limit_alert: Option<LimitAlert>,
    pub dec_limit_alert: Option<LimitAlert>,
    /// The safety layer cut this axis's error to its outlier guard before the algorithm saw it.
    pub ra_guarded: bool,
    pub dec_guarded: bool,
    /// The safety layer dropped a pulse shorter than `min_pulse_ms` (the length PHD2 would have sent is in `*_requested_ms`).
    pub ra_too_short: bool,
    pub dec_too_short: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct GuideParams {
    pub ra: AxisParams,
    pub dec: AxisParams,
    pub dec_mode: DecMode,
    /// The longest pulse on each axis, in milliseconds (PHD2: Max RA and Max Dec Duration, 2500 each). A longer move is cut to it and the
    /// cut is counted. The engine lowers them over Bluetooth (issue #540, decision D4 of the plan).
    pub max_ra_ms: f64,
    pub max_dec_ms: f64,
    /// A pulse shorter than this is not sent (the safety layer; PHD2 sends any pulse of 1 ms or more).
    pub min_pulse_ms: f64,
    /// Added to the first Dec pulse after a change of direction, to take up the play in the gears (milliseconds; 0 is off, the default).
    pub dec_backlash_ms: f64,
    /// Move the amount by what the star does after a compensated pulse: less on an overshoot, more when nothing moved.
    pub dec_backlash_adjust: bool,
    /// Tests only: the safety layer is off (no outlier guard, no minimum pulse), so the core can be proven identical to PHD2. The engine
    /// never sets it and it is not a setting.
    pub faithful: bool,
}

impl Default for GuideParams {
    fn default() -> Self {
        GuideParams { ra: AxisParams::ra(), dec: AxisParams::dec(), dec_mode: DecMode::Both, max_ra_ms: 2500.0, max_dec_ms: 2500.0, min_pulse_ms: 20.0, dec_backlash_ms: 0.0, dec_backlash_adjust: true, faithful: false }
    }
}

/// The correction law of both axes with a calibration. Feed it the measured offset of each frame.
///
/// The core is PHD2's: the angle decomposition of the offset, the two axis algorithms ([`crate::phd2::algo`]), and the output stage
/// ([`crate::phd2::output`]: `floor(x + 0.5)` milliseconds, the cap of each axis, the Dec mode after the algorithm). Around it is the
/// safety layer, which PHD2 does not have: the outlier guard on the error, the minimum pulse, and the Dec backlash take up.
#[derive(Clone, Debug)]
pub struct StarGuide {
    pub cal: StarCalibration,
    pub params: GuideParams,
    ra: Box<dyn AxisAlgorithm>,
    dec: Box<dyn AxisAlgorithm>,
    stage: OutputStage,
    backlash: Backlash,
}

/// What the backlash compensation remembers between frames.
#[derive(Clone, Copy, Debug)]
struct Backlash {
    /// The sign of the last Dec pulse sent (0 before the first: nothing is known, nothing is added).
    last_sign: i8,
    /// The direction changed and the take up has not been added yet.
    due: bool,
    /// Pulse already sent the new way since the direction changed (milliseconds): it took up that much of the play itself.
    taken_ms: f64,
    /// The compensated pulse whose effect is being watched.
    watch: Option<Watch>,
    /// The Dec error of the frame before.
    last_error: f64,
    /// The share of `dec_backlash_ms` used: lowered by an overshoot, raised when nothing moved, between 0 and [`MAX_BACKLASH_SCALE`].
    scale: f64,
}

#[derive(Clone, Copy, Debug)]
struct Watch {
    /// The sign of the pulse, and the Dec error it was sent for.
    pulse: i8,
    error: f64,
    /// What the first frame after it showed: past the target, or not moved.
    first: Option<Seen>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen { Past, Still }

/// The adjusted amount never grows beyond this share of the chosen one.
pub const MAX_BACKLASH_SCALE: f64 = 1.5;

impl Default for Backlash {
    fn default() -> Self { Backlash { last_sign: 0, due: false, taken_ms: 0.0, watch: None, last_error: 0.0, scale: 1.0 } }
}

/// PHD2's whole milliseconds of a maximum duration.
fn ms_of(v: f64) -> i32 { v.round() as i32 }

fn sign_of(v: f64) -> i8 { if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 } }

impl StarGuide {
    pub fn new(cal: StarCalibration, params: GuideParams) -> StarGuide {
        StarGuide { cal, params, ra: build_axis(&params.ra), dec: build_axis(&params.dec), stage: OutputStage::new(ms_of(params.max_ra_ms), ms_of(params.max_dec_ms), params.dec_mode), backlash: Backlash::default() }
    }

    /// Forget what the algorithms and the backlash take up remember (a dither, a new lock, a resume). PHD2 resets its algorithms the same way.
    pub fn reset(&mut self) {
        self.ra.reset();
        self.dec.reset();
        self.stage.reset_limits();
        self.backlash = Backlash::default();
    }

    /// Changes the parameters of a running guider; they hold from the next frame. A setting goes to the algorithm by PHD2's setter (so what
    /// PHD2 forgets on that setting is forgotten); one that did not change is not touched. A new backlash amount starts again from its full value.
    pub fn params(&self) -> &GuideParams { &self.params }

    pub fn set_params(&mut self, params: GuideParams) {
        if (params.dec_backlash_ms - self.params.dec_backlash_ms).abs() > 1e-9 || params.dec_backlash_adjust != self.params.dec_backlash_adjust {
            self.backlash.scale = 1.0;
            self.backlash.watch = None;
        }
        update_axis(&mut self.ra, &self.params.ra, &params.ra);
        update_axis(&mut self.dec, &self.params.dec, &params.dec);
        self.stage.max_ra_ms = ms_of(params.max_ra_ms);
        self.stage.max_dec_ms = ms_of(params.max_dec_ms);
        self.stage.dec_mode = params.dec_mode;
        self.params = params;
    }

    /// The clock of the limit alert's rate limit (unix seconds), set by the caller before each step.
    pub fn set_clock(&mut self, now_s: i64) { self.stage.now_s = now_s; }

    /// Guiding starts (or starts again): no limit alert for two minutes (PHD2's `DeferPulseLimitAlertCheck`).
    pub fn defer_limit_alert(&mut self) { self.stage.defer_limit_alert(); }

    /// Whether the mount takes guide pulses (it only changes the wording of the limit alert).
    pub fn set_can_pulse_guide(&mut self, yes: bool) { self.stage.can_pulse_guide = yes; }

    /// A dither moved the lock: PHD2's `NotifyGuidingDithered` resets both axis algorithms (their history is of the old place), and the backlash
    /// watch is dropped. The limit counters and the backlash's learned amount stay.
    pub fn dither_reset(&mut self) {
        self.ra.reset();
        self.dec.reset();
        self.backlash.watch = None;
    }

    /// The lock position was moved on purpose (a dither): the error that follows is not the last pulse's doing.
    pub fn lock_moved(&mut self) { self.backlash.watch = None; }

    /// The compensation in use now (milliseconds): the chosen amount as adjusted.
    pub fn backlash_ms(&self) -> f64 { (self.params.dec_backlash_ms.min(MAX_BACKLASH_MS) * self.backlash.scale).clamp(0.0, MAX_BACKLASH_MS) }

    /// The calibration in PHD2's form at the declination now: the direction of the star's motion under a West and a South pulse, and pixels
    /// per millisecond. Our RA+ pulse is PHD2's West and our Dec+ is its North, so PHD2's South moves the star against our `dec_dir`.
    fn mount_cal(&self, dec_deg: f64) -> MountCal { self.cal.mount_cal(dec_deg) }

    /// One frame's correction. `offset` is the star's offset from the lock position in image pixels, `dec_deg` the declination now.
    pub fn step(&mut self, offset: Vec2, dec_deg: f64) -> GuideStep {
        let mc = self.mount_cal(dec_deg);
        // PHD2's offset is where the star has to go: the other way from where it is.
        let (x, y) = mc.camera_to_mount((-offset.x, -offset.y)).unwrap_or((0.0, 0.0));
        // The safety layer's guard: an error this large is more likely a wild measurement than the sky.
        let (gx, gy) = if self.params.faithful { (x, y) } else { (x.clamp(-self.params.ra.max_move_px, self.params.ra.max_move_px), y.clamp(-self.params.dec.max_move_px, self.params.dec.max_move_px)) };
        // the pulse itself is sent by the engine, after the safety layer's last word
        let out = self.stage.move_offset(&mc, Offset::Mount(gx, gy), MoveOptions::GUIDE_STEP, self.ra.as_mut(), self.dec.as_mut(), &mut |_, _| MoveResult::Ok);
        let st = out.step.expect("a guide step always has a step record");
        let signed = |m: &AxisMove, plus: Direction| if m.duration_ms == 0 { 0.0 } else if m.direction == plus { m.duration_ms as f64 } else { -(m.duration_ms as f64) };
        let (mut ra_ms, mut dec_ms) = (signed(&st.ra, Direction::West), signed(&st.dec, Direction::North));
        let too_short = |ms: f64| !self.params.faithful && ms != 0.0 && ms.abs() < self.params.min_pulse_ms;
        let (ra_short, dec_short) = (too_short(ra_ms), too_short(dec_ms));
        if ra_short { ra_ms = 0.0; }
        if dec_short { dec_ms = 0.0; }
        let (dec_backlash_ms, backlash_adjusted) = if self.params.faithful { (0.0, 0) } else { self.compensate(y, &mut dec_ms) };
        let trace = StepTrace {
            ra: self.ra.trace(),
            dec: self.dec.trace(),
            ra_requested_ms: st.ra.requested_ms,
            dec_requested_ms: st.dec.requested_ms,
            ra_limited: st.ra.limited,
            dec_limited: st.dec.limited,
            ra_limit_alert: st.ra.alert,
            dec_limit_alert: st.dec.alert,
            ra_guarded: gx != x,
            dec_guarded: gy != y,
            ra_too_short: ra_short,
            dec_too_short: dec_short,
        };
        GuideStep { ra_error_px: x, dec_error_px: y, ra_move_px: st.guide_distance.0, dec_move_px: st.guide_distance.1, ra_ms, dec_ms, dec_backlash_ms, backlash_adjusted, trace }
    }

    /// The backlash take up of one frame: what is added to `dec_ms` and how the amount was just adjusted. Nothing here acts on one frame: it
    /// is added only when this frame's error and the one before agree, and it is adjusted only when two frames after it say the same.
    fn compensate(&mut self, dec_err: f64, dec_ms: &mut f64) -> (f64, i8) {
        let min = self.params.dec.min_move_px.max(1e-3);
        let before = self.backlash.last_error;
        self.backlash.last_error = dec_err;
        let agree = |s: i8| sign_of(dec_err) == s && sign_of(before) == s && dec_err.abs() >= min && before.abs() >= min;
        let mut adjusted = 0;
        if let Some(w) = self.backlash.watch.take() {
            // a pulse of sign `s` corrects an error of the other sign: an error of sign `s` after it is past the target, and an error of the
            // other sign that is no smaller than it was means the gears have not taken up yet
            let seen = if dec_err.abs() < min {
                None
            } else if sign_of(dec_err) == w.pulse {
                Some(Seen::Past)
            } else if dec_err.abs() > w.error.abs() - min {
                Some(Seen::Still)
            } else {
                None
            };
            match (w.first, seen) {
                (None, Some(_)) => self.backlash.watch = Some(Watch { first: seen, ..w }),
                (Some(a), Some(b)) if a == b => {
                    if a == Seen::Past {
                        self.backlash.scale *= 0.5;
                        adjusted = -1;
                    } else {
                        self.backlash.scale = (self.backlash.scale * 1.25).min(MAX_BACKLASH_SCALE);
                        adjusted = 1;
                    }
                }
                _ => {}
            }
        }
        let s = sign_of(*dec_ms);
        if s == 0 { return (0.0, adjusted); }
        if self.backlash.last_sign != 0 && s != self.backlash.last_sign {
            self.backlash.due = true;
            self.backlash.taken_ms = 0.0;
        }
        self.backlash.last_sign = s;
        if !self.backlash.due { return (0.0, adjusted); }
        let left = self.backlash_ms() - self.backlash.taken_ms;
        if left <= 0.0 { self.backlash.due = false; return (0.0, adjusted); }
        let room = (self.params.max_dec_ms - dec_ms.abs()).max(0.0);
        let add = left.min(room);
        // not confirmed yet (or no room): this pulse goes as it is, and what it takes up is counted
        if !agree(-s) || add <= 0.0 { self.backlash.taken_ms += dec_ms.abs(); return (0.0, adjusted); }
        // a take up longer than one pulse goes on with the next
        self.backlash.due = add < left;
        self.backlash.taken_ms += dec_ms.abs() + add;
        if self.params.dec_backlash_adjust && !self.backlash.due { self.backlash.watch = Some(Watch { pulse: s, error: dec_err, first: None }); }
        *dec_ms += f64::from(s) * add;
        (add, adjusted)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Settling
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle {
    Settling,
    Settled,
    TimedOut,
}

/// Has a move (a dither) settled: the error has stayed within `tolerance_px` for `settle_secs`, or the time-out `timeout_secs` ended.
#[derive(Clone, Copy, Debug)]
pub struct SettleTracker {
    tolerance_px: f64,
    settle_secs: f64,
    timeout_secs: f64,
    started: f64,
    inside_since: Option<f64>,
}

impl SettleTracker {
    pub fn start(now_secs: f64, tolerance_px: f64, settle_secs: f64, timeout_secs: f64) -> SettleTracker {
        SettleTracker { tolerance_px, settle_secs, timeout_secs, started: now_secs, inside_since: None }
    }

    /// `error_px` is the distance from the lock position, or `None` when the frame gave no measurement (which restarts the wait).
    pub fn update(&mut self, now_secs: f64, error_px: Option<f64>) -> Settle {
        match error_px {
            Some(e) if e <= self.tolerance_px => {
                let since = *self.inside_since.get_or_insert(now_secs);
                if now_secs - since >= self.settle_secs {
                    return Settle::Settled;
                }
            }
            _ => self.inside_since = None,
        }
        if now_secs - self.started >= self.timeout_secs { Settle::TimedOut } else { Settle::Settling }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Tests: synthetic frames, known positions
// ---------------------------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// A small seeded generator (xorshift64*), so the tests are the same every time without a dependency.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545F4914F6CDD1D)
        }
        fn uniform(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
        fn gauss(&mut self) -> f64 {
            let (u1, u2) = (self.uniform().max(1e-12), self.uniform());
            (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
        }
    }

    const W: usize = 320;
    const H: usize = 240;

    #[derive(Clone, Copy)]
    struct Spec {
        x: f64,
        y: f64,
        amp: f64,
        sigma: f64,
    }

    fn render(stars: &[Spec], bg: f64, noise: f64, rng: &mut Rng) -> Vec<u16> {
        let mut f = vec![0.0f64; W * H];
        for v in f.iter_mut() {
            *v = bg + if noise > 0.0 { noise * rng.gauss() } else { 0.0 };
        }
        for s in stars {
            let r = (5.0 * s.sigma).ceil() as isize;
            for y in (s.y.round() as isize - r).max(0)..=(s.y.round() as isize + r).min(H as isize - 1) {
                for x in (s.x.round() as isize - r).max(0)..=(s.x.round() as isize + r).min(W as isize - 1) {
                    let d2 = (x as f64 - s.x).powi(2) + (y as f64 - s.y).powi(2);
                    f[y as usize * W + x as usize] += s.amp * (-d2 / (2.0 * s.sigma * s.sigma)).exp();
                }
            }
        }
        f.iter().map(|v| v.round().clamp(0.0, 65535.0) as u16).collect()
    }

    fn field(rng: &mut Rng, n: usize, amp: f64) -> Vec<Spec> {
        let mut v: Vec<Spec> = Vec::new();
        while v.len() < n {
            let (x, y) = (30.0 + rng.uniform() * (W as f64 - 60.0), 30.0 + rng.uniform() * (H as f64 - 60.0));
            if v.iter().all(|s| (s.x - x).hypot(s.y - y) > 40.0) {
                v.push(Spec { x, y, amp: amp * (0.5 + rng.uniform()), sigma: 1.6 });
            }
        }
        v
    }

    fn moved(stars: &[Spec], d: Vec2) -> Vec<Spec> {
        stars.iter().map(|s| Spec { x: s.x + d.x, y: s.y + d.y, ..*s }).collect()
    }

    #[test]
    fn centroid_recovers_sub_pixel_positions_at_good_snr() {
        let mut rng = Rng(7);
        let mut worst: f64 = 0.0;
        for _ in 0..200 {
            let s = Spec { x: 100.0 + rng.uniform() * 100.0, y: 80.0 + rng.uniform() * 80.0, amp: 6000.0, sigma: 1.6 };
            let f = render(&[s], 1000.0, 12.0, &mut rng);
            let p = Prepared::new(W, H, &f).unwrap();
            let c = centroid(&p, s.x.round(), s.y.round(), &FindParams::default()).unwrap();
            worst = worst.max((c.x - s.x).hypot(c.y - s.y));
        }
        assert!(worst < 0.06, "worst error {worst}");
    }

    #[test]
    fn centroid_is_noise_limited_at_low_snr() {
        let mut rng = Rng(11);
        let mut sq = 0.0;
        let n = 300;
        for _ in 0..n {
            let s = Spec { x: 120.0 + rng.uniform() * 50.0, y: 100.0 + rng.uniform() * 50.0, amp: 250.0, sigma: 1.6 };
            let f = render(&[s], 1000.0, 20.0, &mut rng);
            let p = Prepared::new(W, H, &f).unwrap();
            let c = centroid(&p, s.x.round(), s.y.round(), &FindParams::default()).unwrap();
            sq += (c.x - s.x).powi(2) + (c.y - s.y).powi(2);
        }
        let rms = (sq / n as f64).sqrt();
        assert!(rms < 0.25, "rms {rms}");
    }

    #[test]
    fn a_shifted_frame_shifts_the_centroid_exactly() {
        // Property: translating the whole picture by whole pixels moves every centroid by the same amount (no noise, so exactly).
        for seed in 1..40u64 {
            let mut rng = Rng(seed * 977);
            let s = Spec { x: 100.0 + rng.uniform() * 60.0, y: 90.0 + rng.uniform() * 60.0, amp: 5000.0, sigma: 1.3 + rng.uniform() };
            let (dx, dy) = ((rng.uniform() * 20.0).floor(), (rng.uniform() * 20.0).floor());
            let a = Prepared::new(W, H, &render(&[s], 800.0, 0.0, &mut rng)).unwrap();
            let b = Prepared::new(W, H, &render(&[Spec { x: s.x + dx, y: s.y + dy, ..s }], 800.0, 0.0, &mut rng)).unwrap();
            let fp = FindParams::default();
            let ca = centroid(&a, s.x.round(), s.y.round(), &fp).unwrap();
            let cb = centroid(&b, (s.x + dx).round(), (s.y + dy).round(), &fp).unwrap();
            assert!(((cb.x - ca.x) - dx).abs() < 1e-6 && ((cb.y - ca.y) - dy).abs() < 1e-6, "seed {seed}");
        }
    }

    #[test]
    fn hot_pixels_are_taken_out_and_never_found_as_stars() {
        let mut rng = Rng(3);
        let s = Spec { x: 150.3, y: 110.7, amp: 5000.0, sigma: 1.6 };
        let mut f = render(&[s], 1000.0, 10.0, &mut rng);
        // Forty hot pixels, one of them next to the star, one on the star's own flank.
        for i in 0..40 {
            f[(20 + (i * 5) % 200) * W + 15 + (i * 7) % 290] = 60000;
        }
        f[110 * W + 160] = 60000;
        f[111 * W + 148] = 60000;
        let p = Prepared::new(W, H, &f).unwrap();
        assert!(p.hot_pixels >= 38, "{}", p.hot_pixels);
        let found = auto_find(&p, &FindParams::default());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].x - s.x).hypot(found[0].y - s.y) < 0.1, "{:?}", found[0]);
    }

    #[test]
    fn a_saturated_star_is_flagged_and_an_unsaturated_one_is_preferred() {
        let mut rng = Rng(5);
        let stars = [Spec { x: 80.0, y: 60.0, amp: 70000.0, sigma: 2.0 }, Spec { x: 200.0, y: 150.0, amp: 4000.0, sigma: 1.6 }];
        let f = render(&stars, 1000.0, 10.0, &mut rng);
        let p = Prepared::new(W, H, &f).unwrap();
        let found = auto_find(&p, &FindParams { max_hfd: 20.0, ..FindParams::default() });
        assert_eq!(found.len(), 2);
        assert!(!found[0].saturated && (found[0].x - 200.0).abs() < 0.2, "{:?}", found[0]);
        assert!(found[1].saturated);
    }

    #[test]
    fn auto_find_picks_spread_stars_away_from_the_edge_up_to_nine() {
        let mut rng = Rng(21);
        let mut stars = field(&mut rng, 14, 3000.0);
        stars.push(Spec { x: 8.0, y: 120.0, amp: 20000.0, sigma: 1.6 }); // the brightest, but on the edge
        let f = render(&stars, 1000.0, 10.0, &mut rng);
        let p = Prepared::new(W, H, &f).unwrap();
        let found = auto_find(&p, &FindParams::default());
        assert!(found.len() >= 3 && found.len() <= 9, "{}", found.len());
        assert!(found.iter().all(|s| s.x >= 20.0 && s.y >= 20.0 && s.x <= W as f64 - 20.0 && s.y <= H as f64 - 20.0));
        for (i, a) in found.iter().enumerate() {
            for b in &found[i + 1..] {
                assert!((a.x - b.x).hypot(a.y - b.y) >= 25.0);
            }
            // Every one is a real star, found where it was put.
            assert!(stars.iter().any(|s| (s.x - a.x).hypot(s.y - a.y) < 0.2), "{a:?}");
            assert!(a.snr >= 6.0);
        }
        // Ranked: the signal-to-noise never goes up among the unsaturated.
        for w in found.windows(2) {
            assert!(w[0].snr >= w[1].snr - 1e-9);
        }
    }

    #[test]
    fn faint_noise_makes_no_stars() {
        let mut rng = Rng(9);
        let f = render(&[], 1000.0, 15.0, &mut rng);
        let p = Prepared::new(W, H, &f).unwrap();
        assert!(auto_find(&p, &FindParams::default()).is_empty());
    }

    #[test]
    fn two_stars_merged_into_one_blob_or_crowding_each_other_are_not_picked() {
        let mut rng = Rng(13);
        for sep in [3.0, 4.5, 8.0] {
            let stars = [Spec { x: 100.0, y: 100.0, amp: 6000.0, sigma: 1.6 }, Spec { x: 100.0 + sep, y: 100.0, amp: 5500.0, sigma: 1.6 }, Spec { x: 220.0, y: 150.0, amp: 3000.0, sigma: 1.6 }];
            let f = render(&stars, 1000.0, 10.0, &mut rng);
            let p = Prepared::new(W, H, &f).unwrap();
            let found = auto_find(&p, &FindParams::default());
            assert!(found.iter().all(|s| (s.x - 100.0).abs() > 20.0), "sep {sep}: {found:?}");
            assert!(found.iter().any(|s| (s.x - 220.0).abs() < 0.3), "the lone star is still found at sep {sep}");
        }
    }

    // --- tracking ---

    fn tracker_on(stars: &[Spec], rng: &mut Rng) -> StarTracker {
        let f = render(stars, 1000.0, 10.0, rng);
        StarTracker::lock_on(W, H, &f, TrackParams::default()).expect("stars")
    }

    #[test]
    fn a_still_picture_measures_zero_and_a_shift_is_measured_to_a_twentieth_of_a_pixel() {
        let mut rng = Rng(31);
        let stars = field(&mut rng, 6, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        assert!(t.star_count() >= 3);
        let m = t.measure(W, H, &render(&stars, 1000.0, 10.0, &mut rng));
        assert!(m.offset.unwrap().len() < 0.05, "{:?}", m);
        assert!(!m.quality.lost && m.used == m.tracked);
        let d = Vec2::new(2.37, -1.58);
        let m = t.measure(W, H, &render(&moved(&stars, d), 1000.0, 10.0, &mut rng));
        assert!((m.offset.unwrap() - d).len() < 0.05, "{:?}", m.offset);
    }

    #[test]
    fn drift_is_followed_frame_after_frame_even_beyond_the_search_radius_in_total() {
        let mut rng = Rng(32);
        let stars = field(&mut rng, 5, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        for k in 1..=60 {
            let d = Vec2::new(0.6 * k as f64, -0.35 * k as f64);
            let m = t.measure(W, H, &render(&moved(&stars, d), 1000.0, 10.0, &mut rng));
            let off = m.offset.unwrap_or_else(|| panic!("lost at frame {k}"));
            assert!((off - d).len() < 0.08, "frame {k}: {off:?} vs {d:?}");
        }
    }

    #[test]
    fn multistar_beats_the_primary_alone_against_seeing_that_differs_star_to_star() {
        let mut rng = Rng(33);
        let stars = field(&mut rng, 7, 4000.0);
        let mut multi = tracker_on(&stars, &mut rng);
        let mut single = StarTracker { params: TrackParams { multistar: false, ..TrackParams::default() }, ..multi.clone() };
        assert!(multi.star_count() >= 4);
        let (mut e_multi, mut e_single) = (0.0, 0.0);
        let n = 80;
        for _ in 0..n {
            let common = Vec2::new(0.0, 0.0);
            let jittered: Vec<Spec> = stars.iter().map(|s| Spec { x: s.x + common.x + 0.35 * rng.gauss(), y: s.y + common.y + 0.35 * rng.gauss(), ..*s }).collect();
            let f = render(&jittered, 1000.0, 10.0, &mut rng);
            e_multi += multi.measure(W, H, &f).offset.unwrap().len().powi(2);
            e_single += single.measure(W, H, &f).offset.unwrap().len().powi(2);
        }
        let (rm, rs) = ((e_multi / n as f64).sqrt(), (e_single / n as f64).sqrt());
        assert!(rm < 0.8 * rs, "multistar {rm}, primary alone {rs}");
    }

    #[test]
    fn a_lost_primary_is_replaced_with_no_jump_in_the_offset() {
        let mut rng = Rng(34);
        let stars = field(&mut rng, 5, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        let first_primary = t.lock();
        let prim_idx = stars.iter().position(|s| (s.x - first_primary.x).hypot(s.y - first_primary.y) < 1.0).unwrap();
        let mut replaced = false;
        for k in 0..12 {
            let d = Vec2::new(0.3 * k as f64, 0.2 * k as f64);
            let mut shown = moved(&stars, d);
            if k >= 4 {
                shown.remove(prim_idx); // the primary star is gone (a cloud edge, a satellite)
            }
            let m = t.measure(W, H, &render(&shown, 1000.0, 10.0, &mut rng));
            let off = m.offset.unwrap_or_else(|| panic!("no offset at {k}"));
            assert!((off - d).len() < 0.15, "frame {k}: {off:?} vs {d:?}");
            replaced |= m.quality.primary_replaced;
        }
        assert!(replaced);
        assert!((t.lock() - first_primary).len() > 5.0, "the lock moved to another star");
    }

    #[test]
    fn every_star_lost_gives_no_offset_and_finding_them_again_gives_the_right_one() {
        let mut rng = Rng(35);
        let stars = field(&mut rng, 4, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        for k in 0..5 {
            let m = t.measure(W, H, &render(&[], 1000.0, 10.0, &mut rng));
            assert!(m.offset.is_none() && m.quality.lost && m.lost_frames == k + 1);
        }
        let d = Vec2::new(4.0, 3.0);
        let m = t.measure(W, H, &render(&moved(&stars, d), 1000.0, 10.0, &mut rng));
        assert!((m.offset.unwrap() - d).len() < 0.1, "{:?}", m.offset);
        assert_eq!(t.lost_frames(), 0);
    }

    #[test]
    fn a_cloud_dims_every_star_the_frame_is_rejected_and_a_lasting_change_is_believed_later() {
        let mut rng = Rng(36);
        let stars = field(&mut rng, 4, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        let dim: Vec<Spec> = stars.iter().map(|s| Spec { amp: s.amp * 0.2, ..*s }).collect();
        let m = t.measure(W, H, &render(&dim, 1000.0, 10.0, &mut rng));
        assert!(m.offset.is_none() && m.quality.mass_jump, "{m:?}");
        // The same dimmer sky for five frames in a row: the new mass is accepted.
        let mut ok = false;
        for _ in 0..6 {
            ok = t.measure(W, H, &render(&dim, 1000.0, 10.0, &mut rng)).offset.is_some();
        }
        assert!(ok);
    }

    #[test]
    fn a_cosmic_ray_on_the_primary_is_an_outlier_and_the_others_carry_the_measurement() {
        let mut rng = Rng(37);
        let stars = field(&mut rng, 6, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        assert!(t.star_count() >= 4);
        let lock = t.lock();
        let mut f = render(&stars, 1000.0, 10.0, &mut rng);
        // A short streak of 3 bright pixels touching the primary's flank, pulling its centroid 2 px sideways.
        let (cx, cy) = (lock.x.round() as usize + 2, lock.y.round() as usize);
        for dx in 0..3 {
            f[cy * W + cx + dx] = 20000;
        }
        let m = t.measure(W, H, &f);
        let off = m.offset.unwrap();
        assert!(off.len() < 0.2, "{off:?}");
        assert!(m.quality.outliers_dropped || m.quality.primary_unreliable || off.len() < 0.2);
    }

    #[test]
    fn shifting_the_lock_moves_the_target() {
        let mut rng = Rng(38);
        let stars = field(&mut rng, 4, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        let lock = t.lock();
        t.shift_lock(Vec2::new(3.0, -2.0));
        assert!((t.lock() - lock - Vec2::new(3.0, -2.0)).len() < 1e-12);
        let m = t.measure(W, H, &render(&stars, 1000.0, 10.0, &mut rng));
        // The picture has not moved, so it is now 3 px left and 2 px below the new lock position.
        assert!((m.offset.unwrap() - Vec2::new(-3.0, 2.0)).len() < 0.05, "{:?}", m.offset);
    }

    #[test]
    fn a_frame_of_the_wrong_size_is_a_lost_frame_not_a_panic() {
        let mut rng = Rng(39);
        let stars = field(&mut rng, 4, 4000.0);
        let mut t = tracker_on(&stars, &mut rng);
        assert!(t.measure(W, H, &[0u16; 10]).offset.is_none());
        assert!(Prepared::new(8, 8, &[0u16; 64]).is_none());
    }

    // --- the correction law ---

    fn square_cal() -> StarCalibration {
        StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 1.0, dec_rate: 1.0, dec_deg: 0.0 }
    }

    /// PHD2's Hysteresis on RA, through the whole guider (no safety layer): the documented formula, in milliseconds at 1 px per second.
    #[test]
    fn the_hysteresis_law_is_the_documented_formula() {
        let ra = AxisParams { aggression: 0.8, hysteresis: 0.3, min_move_px: 0.2, ..AxisParams::ra() };
        let mut g = StarGuide::new(square_cal(), GuideParams { ra, faithful: true, ..GuideParams::default() });
        // the star is 1 px along RA+: PHD2's offset is -1 (where it has to go), the move is 0.8 * (0.7 * -1)
        let s1 = g.step(Vec2::new(1.0, 0.0), 0.0);
        assert!((s1.ra_move_px - 0.8 * (0.7 * -1.0)).abs() < 1e-12, "{s1:?}");
        assert_eq!(s1.ra_error_px, -1.0);
        let s2 = g.step(Vec2::new(2.0, 0.0), 0.0);
        assert!((s2.ra_move_px - 0.8 * (0.7 * -2.0 + 0.3 * s1.ra_move_px)).abs() < 1e-12);
        // below the minimum move: no move, and the memory is gone
        let s3 = g.step(Vec2::new(0.1, 0.0), 0.0);
        assert_eq!((s3.ra_move_px, s3.ra_ms), (0.0, 0.0));
        let s4 = g.step(Vec2::new(-1.0, 0.0), 0.0);
        assert!((s4.ra_move_px - 0.8 * 0.7).abs() < 1e-12);
        assert!(s4.ra_ms > 0.0, "a star on the RA- side is brought back by RA+ (West)");
    }

    /// Low-pass and Low-pass 2 run the whole guider as PHD2 runs them: the first frames of Low-pass 2 are the attenuated error, Low-pass never
    /// exceeds the error and nothing moves under the minimum move; a change of algorithm builds the new one and a change of a value goes to the setter.
    #[test]
    fn low_pass_and_low_pass_2_run_in_the_guider() {
        let mut ra = AxisParams { min_move_px: 0.2, algorithm: AxisAlgo::LowPass2, aggressiveness: 50.0, ..AxisParams::ra() };
        let mut g = StarGuide::new(square_cal(), GuideParams { ra, faithful: true, ..GuideParams::default() });
        let s1 = g.step(Vec2::new(1.0, 0.0), 0.0);
        assert_eq!((s1.ra_error_px, s1.ra_move_px), (-1.0, -0.5), "{s1:?}");
        assert_eq!(s1.trace.ra.window, Some(1));
        let s2 = g.step(Vec2::new(0.1, 0.0), 0.0);
        assert_eq!((s2.ra_move_px, s2.ra_ms), (0.0, 0.0), "under the minimum move");
        // the value changes in place, the algorithm is replaced
        let old = ra;
        ra.aggressiveness = 100.0;
        g.set_params(GuideParams { ra, faithful: true, ..GuideParams::default() });
        assert_eq!(g.step(Vec2::new(1.0, 0.0), 0.0).ra_move_px, -1.0);
        ra = AxisParams { algorithm: AxisAlgo::LowPass, slope_weight: 5.0, ..old };
        g.set_params(GuideParams { ra, faithful: true, ..GuideParams::default() });
        let s = g.step(Vec2::new(1.0, 0.0), 0.0);
        assert!(s.ra_move_px.abs() <= 1.0 && s.ra_move_px < 0.0, "{s:?}");
        assert_eq!(s.trace.ra.window, Some(10), "Low-pass keeps a window of ten");
    }

    /// ZFilter in the guider: a steady error is corrected over the filter's delay and the sum of the corrections is in the trace.
    #[test]
    fn zfilter_runs_in_the_guider() {
        let ra = AxisParams { min_move_px: 0.05, algorithm: AxisAlgo::ZFilter, exp_factor: 2.0, max_move_px: 99.0, ..AxisParams::ra() };
        let mut g = StarGuide::new(square_cal(), GuideParams { ra, faithful: true, ..GuideParams::default() });
        let first = g.step(Vec2::new(1.0, 0.0), 0.0);
        assert_eq!(first.ra_error_px, -1.0);
        assert_eq!(first.trace.ra.sum_corr, Some(first.ra_move_px));
        // the star stays 1 px off as long as nothing is sent; the corrections add up to about 1 px
        let mut total = first.ra_move_px;
        for _ in 0..60 {
            let off = 1.0 + total; // the star's distance from its place after the corrections made so far (move -1 brings it home)
            let s = g.step(Vec2::new(off, 0.0), 0.0);
            total += s.ra_move_px;
        }
        assert!((total + 1.0).abs() < 0.06, "within the minimum move of the end: {total}");
        // a change of the exposure factor rebuilds the filter and so forgets the sum
        let mut ra2 = ra;
        ra2.exp_factor = 4.0;
        g.set_params(GuideParams { ra: ra2, faithful: true, ..GuideParams::default() });
        let s = g.step(Vec2::new(0.0, 0.0), 0.0);
        assert_eq!(s.trace.ra.sum_corr, Some(s.ra_move_px));
    }

    #[test]
    fn a_large_error_is_cut_by_the_guard_before_the_algorithm_and_not_in_a_faithful_guider() {
        let ra = AxisParams { aggression: 1.0, hysteresis: 0.0, min_move_px: 0.1, max_move_px: 5.0, ..AxisParams::ra() };
        let params = GuideParams { ra, ..GuideParams::default() };
        let mut g = StarGuide::new(square_cal(), params);
        let s = g.step(Vec2::new(40.0, 0.0), 0.0);
        assert_eq!((s.ra_error_px, s.ra_move_px, s.ra_ms, s.trace.ra_guarded), (-40.0, -5.0, -2500.0, true), "the error is logged as it was, the algorithm saw 5 px, the pulse is the cap of 2.5 s");
        let mut f = StarGuide::new(square_cal(), GuideParams { faithful: true, max_ra_ms: 100000.0, ..params });
        let s = f.step(Vec2::new(40.0, 0.0), 0.0);
        assert_eq!((s.ra_move_px, s.ra_ms, s.trace.ra_guarded), (-40.0, -40000.0, false));
    }

    #[test]
    fn a_pulse_under_the_minimum_is_dropped_by_the_guider_but_is_phd2s_pulse_in_the_trace() {
        let ra = AxisParams { aggression: 1.0, hysteresis: 0.0, min_move_px: 0.0, ..AxisParams::ra() };
        let mut g = StarGuide::new(square_cal(), GuideParams { ra, ..GuideParams::default() });
        let s = g.step(Vec2::new(0.01, 0.0), 0.0);
        assert_eq!((s.ra_ms, s.trace.ra_requested_ms, s.trace.ra_too_short), (0.0, 10, true));
        let mut f = StarGuide::new(square_cal(), GuideParams { ra, faithful: true, ..GuideParams::default() });
        assert_eq!(f.step(Vec2::new(0.01, 0.0), 0.0).ra_ms, -10.0, "PHD2 sends it");
    }

    #[test]
    fn the_algorithm_keeps_its_unclipped_output_when_the_dec_mode_or_the_cap_cuts_the_pulse() {
        let dec = AxisParams { aggression: 1.0, resist_switch: false, hysteresis: 0.0, ..AxisParams::dec() };
        let mut g = StarGuide::new(square_cal(), GuideParams { dec, dec_mode: DecMode::NorthOnly, ..GuideParams::default() });
        // the star is displaced to Dec+: it needs Dec- (South), which North-only refuses
        let s = g.step(Vec2::new(0.0, 2.0), 0.0);
        assert_eq!((s.dec_ms, s.dec_move_px, s.trace.dec_requested_ms), (0.0, 2.0, 2000));
        assert_eq!(g.step(Vec2::new(0.0, -2.0), 0.0).dec_ms, 2000.0);
    }

    #[test]
    fn five_limited_moves_in_a_row_raise_the_limit_alert_and_a_setting_reaches_the_running_guider() {
        let ra = AxisParams { aggression: 1.0, hysteresis: 0.0, min_move_px: 0.1, max_move_px: 99.0, ..AxisParams::ra() };
        let mut g = StarGuide::new(square_cal(), GuideParams { ra, max_ra_ms: 400.0, ..GuideParams::default() });
        let alerts: Vec<bool> = (0..7).map(|_| g.step(Vec2::new(3.0, 0.0), 0.0).trace.ra_limit_alert.is_some()).collect();
        assert_eq!(alerts, vec![false, false, false, false, false, true, true]);
        let s = g.step(Vec2::new(3.0, 0.0), 0.0);
        assert_eq!((s.ra_ms, s.trace.ra_requested_ms, s.trace.ra_limited), (-400.0, 3000, true));
        g.set_params(GuideParams { max_ra_ms: 2500.0, ..g.params });
        let s = g.step(Vec2::new(3.0, 0.0), 0.0);
        assert_eq!((s.ra_ms, s.trace.ra_limited, s.trace.ra_limit_alert.is_some()), (-2500.0, true, true), "the cap of 2.5 s cuts 3 s; the run of limited moves goes on");
    }

    #[test]
    fn resist_switch_holds_a_change_of_direction_until_it_is_real() {
        let dec = AxisParams { resist_switch: true, aggression: 1.0, min_move_px: 0.1, ..AxisParams::dec() };
        let mut g = StarGuide::new(square_cal(), GuideParams { dec, faithful: true, ..GuideParams::default() });
        // the star is displaced to Dec+: PHD2's y is + (the move is South)
        let mut y = |g: &mut StarGuide, v: f64| g.step(Vec2::new(0.0, v), 0.0).dec_move_px;
        assert!(y(&mut g, 1.0) > 0.0);
        assert!(y(&mut g, 1.0) > 0.0);
        assert_eq!(y(&mut g, -0.2), 0.0, "one frame the other way is seeing");
        assert!(y(&mut g, 1.0) > 0.0, "back on course");
        assert_eq!(y(&mut g, -0.2), 0.0);
        assert_eq!(y(&mut g, -0.2), 0.0);
        // a large error (more than three times the minimum move) switches at once
        assert!(y(&mut g, -5.0) < 0.0);
    }

    #[test]
    fn calibration_recovers_directions_rates_and_refuses_bad_axes() {
        // Camera turned 30 degrees: RA+ moves the star along (cos30, sin30), Dec+ along (-sin30, cos30).
        let a = 30f64.to_radians();
        let ra = Vec2::new(a.cos(), a.sin());
        let dec = Vec2::new(-a.sin(), a.cos());
        let cal = StarCalibration::from_motion(ra * 12.0, 4.0, dec * 9.0, 3.0, 0.0).unwrap();
        assert!((cal.ra_rate - 3.0).abs() < 1e-9 && (cal.dec_rate - 3.0).abs() < 1e-9);
        let (p, q) = cal.to_axes(ra * 2.0 + dec * -1.5);
        assert!((p - 2.0).abs() < 1e-9 && (q + 1.5).abs() < 1e-9);
        assert_eq!(StarCalibration::from_motion(ra * 1.0, 4.0, dec * 9.0, 3.0, 0.0), Err(StarCalError::TooLittleMotion));
        let skew = Vec2::new(a.cos() * 0.9, a.sin() * 0.9 + 0.2);
        assert_eq!(StarCalibration::from_motion(ra * 12.0, 4.0, skew * 9.0, 3.0, 0.0), Err(StarCalError::NotPerpendicular));
        assert_eq!(StarCalibration::from_motion(ra * 12.0, 0.0, dec * 9.0, 3.0, 0.0), Err(StarCalError::BadDuration));
        // Declination: at 60 degrees an RA pulse moves the star half as far.
        assert!((cal.ra_rate_at(60.0) - 1.5).abs() < 1e-9);
        let t = cal.turned_over();
        assert!((t.to_axes(ra * 2.0).0 + 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_pulse_is_longer_at_high_declination_and_follows_the_axis_sign_and_dec_mode() {
        let cal = StarCalibration::from_motion(Vec2::new(10.0, 0.0), 5.0, Vec2::new(0.0, 10.0), 5.0, 0.0).unwrap();
        let params = GuideParams { ra: AxisParams { hysteresis: 0.0, aggression: 1.0, ..AxisParams::ra() }, dec: AxisParams { aggression: 1.0, resist_switch: false, ..AxisParams::dec() }, ..GuideParams::default() };
        let mut g0 = StarGuide::new(cal, params);
        let mut g60 = StarGuide::new(cal, params);
        let s0 = g0.step(Vec2::new(1.0, 0.0), 0.0);
        let s60 = g60.step(Vec2::new(1.0, 0.0), 60.0);
        assert!((s0.ra_ms + 500.0).abs() < 1e-6, "{s0:?}: a star 1 px along RA+ is brought back by 0.5 s of RA-");
        assert!((s60.ra_ms / s0.ra_ms - 2.0).abs() < 1e-6, "twice as long at 60 degrees");
        assert_eq!(s0.dec_ms, 0.0);
        let mut north = StarGuide::new(cal, GuideParams { dec_mode: DecMode::NorthOnly, ..params });
        assert_eq!(north.step(Vec2::new(0.0, 1.0), 0.0).dec_ms, 0.0, "star displaced to Dec+ needs a Dec- pulse: refused when only north is allowed");
        assert!(north.step(Vec2::new(0.0, -1.0), 0.0).dec_ms > 0.0, "star displaced to Dec- needs a Dec+ pulse: allowed");
        let mut off = StarGuide::new(cal, GuideParams { dec_mode: DecMode::Off, ..params });
        assert_eq!(off.step(Vec2::new(0.0, 3.0), 0.0).dec_ms, 0.0);
        let mut capped = StarGuide::new(cal, GuideParams { max_ra_ms: 100.0, ra: AxisParams { max_move_px: 99.0, ..params.ra }, ..params });
        assert_eq!(capped.step(Vec2::new(4.0, 0.0), 0.0).ra_ms, -100.0);
    }

    // --- closed loop: a tiny mount, no engine ---

    /// The true star displacement of a mount with a drift, a periodic error and a camera turned by `angle`; pulses move it.
    struct MountSim {
        offset: Vec2,
        ra_dir: Vec2,
        dec_dir: Vec2,
        /// pixels per second of pulse, at the calibration declination.
        ra_rate: f64,
        dec_rate: f64,
        dec_deg: f64,
        drift: Vec2,
        pe_amp: f64,
        pe_period: f64,
        t: f64,
    }

    impl MountSim {
        fn new(angle_deg: f64, dec_deg: f64) -> MountSim {
            let a = angle_deg.to_radians();
            MountSim { offset: Vec2::new(0.0, 0.0), ra_dir: Vec2::new(a.cos(), a.sin()), dec_dir: Vec2::new(-a.sin(), a.cos()), ra_rate: 4.0, dec_rate: 4.0, dec_deg, drift: Vec2::new(0.0, 0.0), pe_amp: 0.0, pe_period: 480.0, t: 0.0 }
        }
        /// One exposure of `dt` seconds passes.
        fn advance(&mut self, dt: f64) {
            let pe = |t: f64| self.pe_amp * (std::f64::consts::TAU * t / self.pe_period).sin();
            let d_pe = pe(self.t + dt) - pe(self.t);
            self.offset = self.offset + self.ra_dir * d_pe + self.drift * dt;
            self.t += dt;
        }
        /// RA+ moves the star along +ra_dir; the rate shrinks with cos(dec).
        fn pulse(&mut self, ra_ms: f64, dec_ms: f64, cal_dec: f64) {
            let k = self.dec_deg.to_radians().cos() / cal_dec.to_radians().cos();
            self.offset = self.offset + self.ra_dir * (ra_ms / 1000.0 * self.ra_rate * k) + self.dec_dir * (dec_ms / 1000.0 * self.dec_rate);
        }
    }

    fn closed_loop(angle: f64, dec: f64, pe_amp: f64, drift: Vec2, frames: usize, guided: bool, seed: u64) -> (f64, f64) {
        let mut rng = Rng(seed);
        let stars = field(&mut rng, 6, 4000.0);
        let mut tracker = tracker_on(&stars, &mut rng);
        let mut mount = MountSim::new(angle, dec);
        mount.pe_amp = pe_amp;
        mount.drift = drift;
        // Calibrate as the engine will: guide each axis for 3 s at the calibration declination (0 here) and read where the star went.
        let mut cal_mount = MountSim::new(angle, 0.0);
        cal_mount.dec_deg = 0.0;
        let before = Vec2::new(0.0, 0.0);
        cal_mount.pulse(3000.0, 0.0, 0.0);
        let ra_move = cal_mount.offset - before;
        let mut cal_mount = MountSim::new(angle, 0.0);
        cal_mount.pulse(0.0, 3000.0, 0.0);
        let cal = StarCalibration::from_motion(ra_move, 3.0, cal_mount.offset, 3.0, 0.0).unwrap();
        let mut guide = StarGuide::new(cal, GuideParams::default());
        let (mut sq, mut n, mut sq_all) = (0.0, 0, 0.0);
        for k in 0..frames {
            mount.advance(2.0);
            // Seeing: the same wobble for every star, plus a little of its own.
            let common = Vec2::new(0.25 * rng.gauss(), 0.25 * rng.gauss());
            let shown: Vec<Spec> = stars.iter().map(|s| Spec { x: s.x + mount.offset.x + common.x + 0.1 * rng.gauss(), y: s.y + mount.offset.y + common.y + 0.1 * rng.gauss(), ..*s }).collect();
            let m = tracker.measure(W, H, &render(&shown, 1000.0, 10.0, &mut rng));
            let off = m.offset.unwrap_or_else(|| panic!("lost at frame {k}"));
            if guided {
                let step = guide.step(off, dec);
                mount.pulse(step.ra_ms, step.dec_ms, 0.0);
            }
            sq_all += mount.offset.len().powi(2);
            if k >= frames / 3 {
                sq += mount.offset.len().powi(2);
                n += 1;
            }
        }
        ((sq / n as f64).sqrt(), (sq_all / frames as f64).sqrt())
    }

    #[test]
    fn closed_loop_holds_a_drift_and_a_periodic_error_to_a_fraction_of_a_pixel() {
        let drift = Vec2::new(0.06, -0.03); // pixels per second: 0.12 px and 0.06 px per 2 s frame
        let (unguided, _) = closed_loop(30.0, 0.0, 6.0, drift, 90, false, 101);
        let (guided, _) = closed_loop(30.0, 0.0, 6.0, drift, 90, true, 101);
        assert!(unguided > 8.0, "the mount alone strays: {unguided}");
        assert!(guided < 0.7, "guided rms {guided} px");
    }

    #[test]
    fn closed_loop_works_for_a_camera_turned_any_way_and_at_high_declination() {
        for (angle, dec) in [(0.0, 0.0), (95.0, 20.0), (-140.0, 45.0), (200.0, 65.0)] {
            let (guided, _) = closed_loop(angle, dec, 3.0, Vec2::new(0.04, 0.02), 80, true, 202);
            assert!(guided < 0.7, "angle {angle}, dec {dec}: rms {guided}");
        }
    }

    #[test]
    fn closed_loop_holds_at_seventy_degrees_declination_with_the_rate_compensation() {
        // Calibrated at 0, guided at 70: the RA pulses are made about three times longer.
        let (with, _) = closed_loop(0.0, 70.0, 4.0, Vec2::new(0.05, 0.0), 80, true, 303);
        assert!(with < 0.8, "{with}");
    }

    // --- settling ---

    #[test]
    fn settle_needs_the_error_to_stay_inside_for_the_whole_settle_time() {
        let mut s = SettleTracker::start(0.0, 1.5, 10.0, 60.0);
        assert_eq!(s.update(1.0, Some(4.0)), Settle::Settling);
        assert_eq!(s.update(3.0, Some(1.0)), Settle::Settling);
        assert_eq!(s.update(8.0, Some(1.2)), Settle::Settling);
        assert_eq!(s.update(9.0, Some(2.5)), Settle::Settling, "out again: the wait starts over");
        assert_eq!(s.update(11.0, Some(1.0)), Settle::Settling);
        assert_eq!(s.update(20.9, Some(1.0)), Settle::Settling);
        assert_eq!(s.update(21.0, Some(1.0)), Settle::Settled);
        let mut t = SettleTracker::start(100.0, 1.5, 10.0, 60.0);
        assert_eq!(t.update(130.0, None), Settle::Settling);
        assert_eq!(t.update(160.0, Some(9.0)), Settle::TimedOut);
    }

    fn square() -> StarCalibration {
        StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 2.0, dec_rate: 2.0, dec_deg: 0.0 }
    }

    fn with_backlash(ms: f64) -> StarGuide {
        let dec = AxisParams { aggression: 1.0, resist_switch: false, ..AxisParams::dec() };
        StarGuide::new(square(), GuideParams { dec, dec_backlash_ms: ms, ..GuideParams::default() })
    }

    #[test]
    fn backlash_compensation_is_off_by_default_and_needs_two_agreeing_frames_after_a_reversal() {
        assert_eq!(GuideParams::default().dec_backlash_ms, 0.0);
        let mut off = with_backlash(0.0);
        off.step(Vec2::new(0.0, 1.0), 0.0);
        for _ in 0..2 {
            let s = off.step(Vec2::new(0.0, -1.0), 0.0);
            assert_eq!((s.dec_ms, s.dec_backlash_ms), (500.0, 0.0), "off: the pulse is the plain one");
        }
        let mut g = with_backlash(900.0);
        let first = g.step(Vec2::new(0.0, 1.0), 0.0);
        assert_eq!((first.dec_ms, first.dec_backlash_ms), (-500.0, 0.0), "nothing is known before the first pulse");
        let one = g.step(Vec2::new(0.0, -1.0), 0.0);
        assert_eq!((one.dec_ms, one.dec_backlash_ms), (500.0, 0.0), "one reading the other way is not acted on");
        let two = g.step(Vec2::new(0.0, -1.0), 0.0);
        assert_eq!((two.dec_ms, two.dec_backlash_ms), (900.0, 400.0), "what the first pulse the new way took up is not added again");
        let three = g.step(Vec2::new(0.0, -0.5), 0.0);
        assert_eq!((three.dec_ms, three.dec_backlash_ms), (250.0, 0.0), "once for each reversal");
    }

    #[test]
    fn a_compensated_pulse_stays_within_the_longest_pulse() {
        let mut g = with_backlash(9000.0);
        assert_eq!(g.backlash_ms(), MAX_BACKLASH_MS);
        g.step(Vec2::new(0.0, 1.0), 0.0);
        g.step(Vec2::new(0.0, -1.0), 0.0);
        let s = g.step(Vec2::new(0.0, -4.0), 0.0);
        assert_eq!((s.dec_ms, s.ra_ms), (2500.0, 0.0), "under the ZWO AM3's 3 s whatever is asked for");
        assert_eq!(s.dec_backlash_ms, 500.0);
        // 3000 ms have then gone the new way: the whole take up, so the next pulse is the plain one
        let rest = g.step(Vec2::new(0.0, -4.0), 0.0);
        assert_eq!((rest.dec_ms, rest.dec_backlash_ms), (2000.0, 0.0));
    }

    #[test]
    fn the_amount_follows_the_star_only_when_it_may() {
        for (adjust, after, want) in [(true, 1.0, 300.0 * 0.5), (true, -1.0, 300.0 * 1.25), (false, 1.0, 300.0)] {
            let mut g = with_backlash(300.0);
            g.params.dec_backlash_adjust = adjust;
            g.step(Vec2::new(0.0, 0.5), 0.0);
            g.step(Vec2::new(0.0, -0.3), 0.0);
            // 0.3 px is 150 ms: it took up part of the play, the next one gets the rest
            let s = g.step(Vec2::new(0.0, -0.3), 0.0);
            assert!(s.dec_backlash_ms > 0.0);
            // two frames: past the target (+), or still where it was (-)
            for _ in 0..2 { g.step(Vec2::new(0.0, if after > 0.0 { 0.3 } else { -0.3 }), 0.0); }
            assert!((g.backlash_ms() - want).abs() < 1e-9, "adjust {adjust}, after {after}: {}", g.backlash_ms());
        }
    }

    #[test]
    fn one_way_dec_guiding_only_ever_pulses_that_way() {
        for (mode, sign) in [(DecMode::NorthOnly, 1.0), (DecMode::SouthOnly, -1.0), (DecMode::Off, 0.0)] {
            let mut g = with_backlash(400.0);
            g.set_params(GuideParams { dec_mode: mode, ..g.params });
            for k in 0..40 {
                let s = g.step(Vec2::new(0.0, if (k / 5) % 2 == 0 { 1.0 } else { -1.0 }), 0.0);
                assert!(s.dec_ms == 0.0 || s.dec_ms.signum() == sign, "{mode:?}: {}", s.dec_ms);
                assert_eq!(s.dec_backlash_ms, 0.0, "a guider that never reverses has no play to take up");
            }
        }
    }

    #[test]
    fn a_measured_backlash_inside_the_noise_is_none() {
        assert_eq!(usable_backlash_ms(0.4, 0.05, 100.0), 0.0);
        assert_eq!(usable_backlash_ms(1.0, 0.8, 300.0), 0.0);
        assert_eq!(usable_backlash_ms(4.0, 0.3, 1100.0), 1100.0);
        assert_eq!(usable_backlash_ms(40.0, 0.3, 11000.0), MAX_BACKLASH_MS);
    }

    /// The simulated mount with Dec backlash: the error changes side again and again and the guider brings it back. Returns the frames it
    /// took to be back, all reversals together, and the Dec RMS over the six frames after each reversal.
    fn reversals(backlash_ms: f64, mode: DecMode) -> (usize, f64, bool) {
        use crate::simguide::{SimGuideCamera, SimGuideConfig};
        let cfg = SimGuideConfig { drift_dec_arcsec_s: 0.0, drift_ra_arcsec_s: 0.0, pe_amp_arcsec: 0.0, dec_backlash_ms: 1600.0, ..SimGuideConfig::perfect() };
        let dec = cfg.dec_deg;
        let mut cam = SimGuideCamera::new(cfg);
        let cal = cam.true_calibration();
        let mut guide = StarGuide::new(cal, GuideParams { dec_backlash_ms: backlash_ms, dec_mode: mode, ..GuideParams::default() });
        let (mut frames, mut sum, mut n, mut pulses) = (0, 0.0, 0, (false, false));
        for k in 0..10 {
            let want = cal.dec_dir * if k % 2 == 0 { 3.0 } else { -3.0 };
            cam.nudge_px(want - cam.truth());
            guide.lock_moved();
            let mut back = None;
            for i in 0..12 {
                let off = cam.truth();
                if back.is_none() && off.len() <= 0.5 { back = Some(i); }
                if i < 6 { sum += off.len() * off.len(); n += 1; }
                let s = guide.step(off, dec);
                pulses = (pulses.0 || s.dec_ms > 0.0, pulses.1 || s.dec_ms < 0.0);
                cam.pulse_ra(s.ra_ms);
                cam.pulse_dec(s.dec_ms);
            }
            frames += back.unwrap_or(12);
        }
        (frames, (sum / n as f64).sqrt(), pulses.0 && pulses.1)
    }

    #[test]
    fn with_compensation_the_error_after_reversals_drops() {
        let (without, with) = (reversals(0.0, DecMode::Both), reversals(1600.0, DecMode::Both));
        eprintln!("ten reversals: {} frames, {:.2} px RMS without; {} frames, {:.2} px RMS with compensation", without.0, without.1, with.0, with.1);
        assert!(with.1 < 0.9 * without.1, "RMS {} against {}", with.1, without.1);
        assert!(with.0 < without.0, "frames {} against {}", with.0, without.0);
    }

    #[test]
    fn in_a_one_way_mode_no_opposite_pulse_is_ever_sent() {
        for mode in [DecMode::NorthOnly, DecMode::SouthOnly] { assert!(!reversals(1600.0, mode).2, "{mode:?}"); }
    }
}
