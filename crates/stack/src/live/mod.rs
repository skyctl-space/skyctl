//! The live (running) stack for outreach and deep-sky viewing: add one frame at a time, align it by its stars, keep a running
//! mean per colour plane, show an automatic stretch of it at any moment. Additive: the offline stacker (`stack`, `align`, the
//! lucky-imaging path) is untouched. Design: `docs/project/deep-sky-eaa-and-monitor-name-2026-12-21.md`; API and maths:
//! `docs/project/live-stack.md`.
//!
//! * Alignment: stars (`stars`), triangle matching and a least-squares similarity transform (`matching`). A frame that does not
//!   align is rejected with a reason and never added.
//! * Accumulation: per plane a running mean and count (and, with sigma clipping, Welford's running sum of squares). A colour
//!   (Bayer) frame is stacked as three planes as in ADR 0041 (bilinear debayer, no white balance). The sky level of each frame is
//!   matched to the first frame's so a brightening sky does not trip the clip. No frame history is kept.
//! * Display: `snapshot` stretches (`stretch`) without changing the stack. A checkpoint (`checkpoint`) saves and resumes a stack.

pub mod checkpoint;
pub mod matching;
pub mod stars;
pub mod stretch;

use crate::colour::{channel_plane, Bayer};
use matching::{MatchParams, Tri};
use stars::Star;
pub use matching::Similarity;
pub use stretch::{ColourMode, Depth, Display, Picture};

/// What a frame's pixels are: a mono picture, or a Bayer mosaic (stacked as three colour planes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Mono,
    Bayer(Bayer),
}

#[derive(Clone, Debug)]
pub struct LiveConfig {
    pub width: usize,
    pub height: usize,
    pub layout: Layout,
    /// Reject a pixel that is more than this many standard deviations from the running mean (satellites, planes, cosmic rays).
    /// Needs `clip_min_frames` frames at that pixel first. `None` keeps no variance (6 bytes a pixel and plane instead of 10).
    pub sigma_clip: Option<f32>,
    pub clip_min_frames: u16,
    /// Star threshold, in noises above the local background.
    pub detect_sigma: f32,
    pub max_stars: usize,
    /// A frame with fewer stars than this is rejected (`TooFewStars`).
    pub min_stars: usize,
    /// Stars that must agree on the transform.
    pub min_matches: usize,
    /// A star agrees when it lands this close (frame pixels) to a reference star.
    pub match_tolerance_px: f64,
    /// Fit a scale too (off by default: the pixel scale of a telescope does not change).
    pub allow_scale: bool,
    pub max_scale_dev: f64,
    /// A frame with fewer than this fraction of the reference's stars is rejected as cloud (`StarLoss`).
    pub min_star_fraction: f32,
    /// Match each frame's sky level to the first frame's before adding.
    pub subtract_sky: bool,
    /// Threads for the accumulation (1 or 2 on a Pi).
    pub threads: usize,
}

impl LiveConfig {
    pub fn new(width: usize, height: usize, layout: Layout) -> LiveConfig {
        LiveConfig {
            width,
            height,
            layout,
            sigma_clip: Some(3.5),
            clip_min_frames: 6,
            detect_sigma: 5.0,
            max_stars: 150,
            min_stars: 8,
            min_matches: 6,
            match_tolerance_px: 1.5,
            allow_scale: false,
            max_scale_dev: 0.01,
            min_star_fraction: 0.4,
            subtract_sky: true,
            threads: 1,
        }
    }
    pub fn planes(&self) -> usize { if matches!(self.layout, Layout::Bayer(_)) { 3 } else { 1 } }
}

#[derive(Clone, Copy, Debug)]
pub enum Pixels<'a> {
    U16(&'a [u16]),
    F32(&'a [f32]),
}

impl Pixels<'_> {
    fn len(&self) -> usize { match self { Pixels::U16(p) => p.len(), Pixels::F32(p) => p.len() } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Fewer than `min_stars` found (cloud, or a frame with no stars).
    TooFewStars,
    /// Far fewer stars than the reference had (thin cloud, a bump).
    StarLoss,
    /// Stars found but no transform that `min_matches` of them agree on.
    NoMatch,
}

impl Reason {
    pub const ALL: [Reason; 3] = [Reason::TooFewStars, Reason::StarLoss, Reason::NoMatch];
    pub fn code(self) -> &'static str { match self { Reason::TooFewStars => "few_stars", Reason::StarLoss => "star_loss", Reason::NoMatch => "no_match" } }
    pub(crate) fn index(self) -> usize { match self { Reason::TooFewStars => 0, Reason::StarLoss => 1, Reason::NoMatch => 2 } }
}

#[derive(Clone, Copy, Debug)]
pub enum AddOutcome {
    Added {
        /// Frame to stack coordinates.
        transform: Similarity,
        matched: usize,
        rms_px: f64,
        /// Pixels the sigma clip left out of this frame.
        clipped: u64,
    },
    Rejected { reason: Reason, stars_found: usize, matched: usize },
}

#[derive(Debug)]
pub enum LiveError {
    /// Width or height unusable (a Bayer frame needs even sizes; at least 16 x 16).
    BadSize,
    /// The pixel count or a calibration frame does not match the configured size.
    BadFrame(String),
    Checkpoint(String),
    Io(std::io::Error),
}

impl std::fmt::Display for LiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LiveError::BadSize => write!(f, "unusable frame size"),
            LiveError::BadFrame(s) => write!(f, "bad frame: {s}"),
            LiveError::Checkpoint(s) => write!(f, "bad checkpoint: {s}"),
            LiveError::Io(e) => write!(f, "io: {e}"),
        }
    }
}
impl std::error::Error for LiveError {}
impl From<std::io::Error> for LiveError {
    fn from(e: std::io::Error) -> Self { LiveError::Io(e) }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub frames_added: u32,
    pub frames_rejected: u32,
    /// Rejections by `Reason::ALL` order.
    pub rejected_by_reason: [u32; 3],
    pub exposure_s: f64,
    /// Mean of the added frames' alignment RMS (frame pixels); 0 for the reference frame.
    pub align_rms_px: f64,
    pub last_rms_px: f64,
    pub last_transform: Option<Similarity>,
    pub clipped_pixels: u64,
    pub reference_stars: usize,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub picture: Picture,
    pub stats: Stats,
}

/// Dark and flat applied to the mosaic (or mono frame) before anything else: `(raw - dark) / flat`. A flat should be normalised
/// to a mean of 1 per colour-filter position (ADR 0041); values below 0.01 are treated as 0.01.
#[derive(Clone, Debug, Default)]
pub struct Calibration {
    pub dark: Option<Vec<f32>>,
    pub flat: Option<Vec<f32>>,
}

pub(crate) struct Plane {
    pub mean: Vec<f32>,
    /// Welford's sum of squared differences; empty without sigma clipping.
    pub m2: Vec<f32>,
    pub n: Vec<u16>,
}

impl Plane {
    fn new(len: usize, clip: bool) -> Plane { Plane { mean: vec![0.0; len], m2: if clip { vec![0.0; len] } else { Vec::new() }, n: vec![0; len] } }
}

pub struct LiveStack {
    cfg: LiveConfig,
    pub(crate) planes: Vec<Plane>,
    pub(crate) sky_ref: [f32; 3],
    pub(crate) reference: Vec<Star>,
    ref_tris: Vec<Tri>,
    pub(crate) stats: Stats,
    pub(crate) rms_sum: f64,
    calib: Calibration,
    scratch: Vec<f32>,
}

fn sky_of(v: &[f32]) -> f32 { stars::sample_median(v, 50_000) }

impl LiveStack {
    pub fn new(cfg: LiveConfig) -> Result<LiveStack, LiveError> {
        let even = cfg.width % 2 == 0 && cfg.height % 2 == 0;
        if cfg.width < 16 || cfg.height < 16 || (matches!(cfg.layout, Layout::Bayer(_)) && !even) {
            return Err(LiveError::BadSize);
        }
        let len = cfg.width * cfg.height;
        let planes = (0..cfg.planes()).map(|_| Plane::new(len, cfg.sigma_clip.is_some())).collect();
        Ok(LiveStack { cfg, planes, sky_ref: [0.0; 3], reference: Vec::new(), ref_tris: Vec::new(), stats: Stats::default(), rms_sum: 0.0, calib: Calibration::default(), scratch: Vec::new() })
    }

    pub fn config(&self) -> &LiveConfig { &self.cfg }
    pub fn stats(&self) -> &Stats { &self.stats }
    pub fn is_empty(&self) -> bool { self.stats.frames_added == 0 }

    pub fn set_calibration(&mut self, c: Calibration) -> Result<(), LiveError> {
        let len = self.cfg.width * self.cfg.height;
        for (name, f) in [("dark", &c.dark), ("flat", &c.flat)] {
            if f.as_ref().map_or(false, |v| v.len() != len) {
                return Err(LiveError::BadFrame(format!("{name} has the wrong size")));
            }
        }
        self.calib = c;
        Ok(())
    }

    /// Start again: the next frame becomes the reference. The configuration and calibration stay.
    pub fn reset(&mut self) {
        let len = self.cfg.width * self.cfg.height;
        self.planes = (0..self.cfg.planes()).map(|_| Plane::new(len, self.cfg.sigma_clip.is_some())).collect();
        self.sky_ref = [0.0; 3];
        self.reference.clear();
        self.ref_tris.clear();
        self.stats = Stats::default();
        self.rms_sum = 0.0;
    }

    pub(crate) fn set_reference(&mut self, stars: Vec<Star>) {
        self.ref_tris = matching::triangles(&stars);
        self.stats.reference_stars = stars.len();
        self.reference = stars;
    }

    /// Add one frame. `Ok(Rejected)` is a normal outcome (counted in the stats, the stack untouched); `Err` is a caller bug.
    pub fn add(&mut self, pixels: Pixels<'_>, exposure_s: f64) -> Result<AddOutcome, LiveError> {
        let (w, h) = (self.cfg.width, self.cfg.height);
        if pixels.len() != w * h {
            return Err(LiveError::BadFrame(format!("{} pixels, expected {}", pixels.len(), w * h)));
        }
        // the mosaic (or mono picture) as float, calibrated
        let mut mosaic = std::mem::take(&mut self.scratch);
        mosaic.clear();
        match pixels {
            Pixels::U16(p) => mosaic.extend(p.iter().map(|&v| v as f32)),
            Pixels::F32(p) => mosaic.extend_from_slice(p),
        }
        if let Some(d) = &self.calib.dark {
            mosaic.iter_mut().zip(d).for_each(|(v, d)| *v -= d);
        }
        if let Some(f) = &self.calib.flat {
            mosaic.iter_mut().zip(f).for_each(|(v, f)| *v /= f.max(0.01));
        }
        let out = self.add_mosaic(&mosaic);
        self.scratch = mosaic;
        out.map(|o| {
            match o {
                AddOutcome::Added { rms_px, .. } => {
                    self.stats.exposure_s += exposure_s;
                    self.rms_sum += rms_px;
                    self.stats.align_rms_px = self.rms_sum / self.stats.frames_added as f64;
                }
                AddOutcome::Rejected { reason, .. } => {
                    self.stats.frames_rejected += 1;
                    self.stats.rejected_by_reason[reason.index()] += 1;
                }
            }
            o
        })
    }

    fn add_mosaic(&mut self, mosaic: &[f32]) -> Result<AddOutcome, LiveError> {
        let (w, h) = (self.cfg.width, self.cfg.height);
        let (lum, lw, lh) = stars::luminance_half(mosaic, w, h);
        let found = stars::detect(&lum, lw, lh, self.cfg.detect_sigma, self.cfg.max_stars, 2.0, 0.5);
        let reject = |reason, matched| Ok(AddOutcome::Rejected { reason, stars_found: found.len(), matched });
        if found.len() < self.cfg.min_stars {
            return reject(Reason::TooFewStars, 0);
        }
        let (transform, matched, rms) = if self.reference.is_empty() {
            (Similarity::IDENTITY, found.len(), 0.0)
        } else {
            if (found.len() as f32) < self.cfg.min_star_fraction * self.reference.len() as f32 {
                return reject(Reason::StarLoss, 0);
            }
            let p = MatchParams { tol: self.cfg.match_tolerance_px, allow_scale: self.cfg.allow_scale, max_scale_dev: self.cfg.max_scale_dev };
            match matching::find(&self.reference, &self.ref_tris, &found, &p, self.cfg.min_matches) {
                Ok(m) => (m.transform, m.inliers, m.rms),
                Err(best) => return reject(Reason::NoMatch, best),
            }
        };
        let first = self.reference.is_empty();
        let inv = transform.inverse();
        let mut clipped = 0u64;
        for c in 0..self.planes.len() {
            let plane_buf;
            let src: &[f32] = match self.cfg.layout {
                Layout::Mono => mosaic,
                Layout::Bayer(b) => {
                    plane_buf = channel_plane(mosaic, w, h, b, c);
                    &plane_buf
                }
            };
            let sky = if self.cfg.subtract_sky { sky_of(src) } else { 0.0 };
            if first {
                self.sky_ref[c] = sky;
            }
            let offset = self.sky_ref[c] - sky;
            clipped += accumulate(&mut self.planes[c], src, w, h, &inv, offset, self.cfg.sigma_clip.map(|k| (k, self.cfg.clip_min_frames)), self.cfg.threads);
        }
        if first {
            self.set_reference(found);
        }
        self.stats.frames_added += 1;
        self.stats.last_rms_px = rms;
        self.stats.last_transform = Some(transform);
        self.stats.clipped_pixels += clipped;
        Ok(AddOutcome::Added { transform, matched, rms_px: rms, clipped })
    }

    /// The current stack, stretched for the screen. The stack is not changed.
    pub fn snapshot(&self, display: &Display) -> Snapshot {
        let (w, h) = (self.cfg.width, self.cfg.height);
        let planes: Vec<&[f32]> = self.planes.iter().map(|p| p.mean.as_slice()).collect();
        let counts: Vec<&[u16]> = self.planes.iter().map(|p| p.n.as_slice()).collect();
        Snapshot { picture: stretch::stretch(&planes, &counts, w, h, display), stats: self.stats.clone() }
    }

    /// The linear stack of plane `c` (mean of the frames that covered each pixel, in the first frame's sky level) and its counts.
    pub fn plane(&self, c: usize) -> Option<(&[f32], &[u16])> { self.planes.get(c).map(|p| (p.mean.as_slice(), p.n.as_slice())) }
}

/// Warp `src` into the stack's grid with `inv` (stack to frame coordinates, bilinear) and add it.
#[allow(clippy::too_many_arguments)]
fn accumulate(plane: &mut Plane, src: &[f32], w: usize, h: usize, inv: &Similarity, offset: f32, clip: Option<(f32, u16)>, threads: usize) -> u64 {
    let rows = (h + threads.max(1) - 1) / threads.max(1);
    let clip_on = !plane.m2.is_empty();
    let work = |y0: usize, mean: &mut [f32], m2: &mut [f32], n: &mut [u16]| -> u64 {
        let mut clipped = 0u64;
        for (ry, ((mrow, nrow), m2row)) in mean.chunks_mut(w).zip(n.chunks_mut(w)).zip(m2_rows(m2, w, clip_on)).enumerate() {
            let y = (y0 + ry) as f64;
            let (mut sx, mut sy) = (-inv.b * y + inv.tx, inv.a * y + inv.ty);
            for x in 0..w {
                let (cx, cy) = (sx, sy);
                sx += inv.a;
                sy += inv.b;
                if cx < 0.0 || cy < 0.0 || cx > (w - 1) as f64 || cy > (h - 1) as f64 {
                    continue;
                }
                let (x0, y0i) = ((cx as usize).min(w - 2), (cy as usize).min(h - 2));
                let (fx, fy) = ((cx - x0 as f64) as f32, (cy - y0i as f64) as f32);
                let i = y0i * w + x0;
                let top = src[i] + (src[i + 1] - src[i]) * fx;
                let bot = src[i + w] + (src[i + w + 1] - src[i + w]) * fx;
                let v = top + (bot - top) * fy + offset;
                let cnt = nrow[x];
                if cnt == 0 {
                    mrow[x] = v;
                    nrow[x] = 1;
                    continue;
                }
                if let (Some((k, min_n)), true) = (clip, clip_on) {
                    if cnt >= min_n {
                        let var = m2row[x] / (cnt - 1) as f32;
                        let floor = 1e-4 * mrow[x].abs().max(1.0);
                        let d = v - mrow[x];
                        if d * d > k * k * (var + floor * floor) {
                            clipped += 1;
                            continue;
                        }
                    }
                }
                let n1 = cnt.saturating_add(1);
                let d = v - mrow[x];
                mrow[x] += d / n1 as f32;
                if clip_on {
                    m2row[x] += d * (v - mrow[x]);
                }
                nrow[x] = n1;
            }
        }
        clipped
    };
    let Plane { mean, m2, n } = plane;
    if threads <= 1 {
        return work(0, mean, m2, n);
    }
    let mut total = 0;
    std::thread::scope(|s| {
        let mut m2_rest: &mut [f32] = m2;
        let handles: Vec<_> = mean
            .chunks_mut(rows * w)
            .zip(n.chunks_mut(rows * w))
            .enumerate()
            .map(|(i, (m, nn))| {
                let take = if clip_on { m.len() } else { 0 };
                let (m2c, rest) = std::mem::take(&mut m2_rest).split_at_mut(take);
                m2_rest = rest;
                let work = &work;
                s.spawn(move || work(i * rows, m, m2c, nn))
            })
            .collect();
        for hd in handles {
            total += hd.join().expect("live stack worker");
        }
    });
    total
}

/// Row chunks of the variance plane, or empty slices (as many as rows) when there is none.
fn m2_rows(m2: &mut [f32], w: usize, on: bool) -> Box<dyn Iterator<Item = &mut [f32]> + '_> {
    if on { Box::new(m2.chunks_mut(w)) } else { Box::new(std::iter::repeat_with(|| &mut [][..])) }
}
