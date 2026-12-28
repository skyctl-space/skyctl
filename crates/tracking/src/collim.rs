//! Collimation by a defocused star (issue #562): the measure.
//!
//! A defocused star is a bright disc (the telescope's pupil) with a dark hole in it (the shadow of the secondary). In a collimated telescope the hole
//! sits in the middle; a tilted mirror moves it aside. This module finds the two circles in the average of a short fast video and reports where the
//! shadow's centre is against the disc's, in per cent of the disc's radius. Everything here is pure (images in, numbers out) so it is tested on
//! synthetic rings, with noise, seeing and a clipped edge, without a sky.
//!
//! The picture is a plain luminance window, `w * h` floats in 0 ..= 1 (a fraction of full scale), row by row.

use serde::{Deserialize, Serialize};

/// The ring's diameter the person aims for, in pixels: big enough to measure the shadow, small enough to stay sensitive.
pub const BAND_MIN_PX: f64 = 100.0;
pub const BAND_MAX_PX: f64 = 160.0;
/// The star must be within this many pixels of the frame's centre for the number to count (a fixed limit, decision 6).
pub const ON_AXIS_PX: f64 = 60.0;
/// Collimated is under this share of the disc's radius (decision 9).
pub const GOAL_PCT: f64 = 1.0;

#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Circle {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

/// Why a window could not be measured.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    /// Nothing bright enough, or no round disc.
    NoStar,
    /// A disc, but no shadow inside it (not defocused enough, or the shadow is lost in the glare).
    NoShadow,
}

/// The two circles and what comes from them.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct RingFit {
    pub disc: Circle,
    pub shadow: Circle,
    /// The shadow's centre minus the disc's, in per cent of the disc's radius (x to the right, y down, as in the picture).
    pub dx_pct: f64,
    pub dy_pct: f64,
    pub offset_pct: f64,
    /// The disc's and the shadow's diameter in pixels.
    pub disc_px: f64,
    pub shadow_px: f64,
    /// How soft the shadow's edge is: the width of its 20 to 80 per cent rise as a share of the disc's radius. Over 0.12 the fit is not trusted.
    pub softness: f64,
    /// Over a tenth of the disc is at full scale: a flat-topped ring moves the fitted edges.
    pub clipped: bool,
}

pub fn offset_of(disc: &Circle, shadow: &Circle) -> (f64, f64, f64) {
    let dx = (shadow.x - disc.x) / disc.r * 100.0;
    let dy = (shadow.y - disc.y) / disc.r * 100.0;
    (dx, dy, dx.hypot(dy))
}

fn at(img: &[f32], w: usize, h: usize, x: f64, y: f64) -> f64 {
    let x = x.clamp(0.0, (w - 1) as f64);
    let y = y.clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let p = |xx: usize, yy: usize| img[yy * w + xx] as f64;
    p(x0, y0) * (1.0 - fx) * (1.0 - fy) + p(x1, y0) * fx * (1.0 - fy) + p(x0, y1) * (1.0 - fx) * fy + p(x1, y1) * fx * fy
}

fn percentile(v: &mut [f32], q: f64) -> f64 {
    if v.is_empty() { return 0.0 }
    let i = ((v.len() - 1) as f64 * q).round() as usize;
    let (_, m, _) = v.select_nth_unstable_by(i, |a, b| a.total_cmp(b));
    *m as f64
}

/// The sky level (the median of a frame of pixels along the border) and the brightest level (99.5th percentile of a sample).
fn levels(img: &[f32], w: usize, h: usize) -> (f64, f64) {
    let mut border: Vec<f32> = Vec::with_capacity(2 * (w + h));
    let m = 2.min(h / 2).min(w / 2);
    for k in 0..m {
        border.extend_from_slice(&img[k * w..(k + 1) * w]);
        border.extend_from_slice(&img[(h - 1 - k) * w..(h - k) * w]);
        for y in 0..h { border.push(img[y * w + k]); border.push(img[y * w + w - 1 - k]); }
    }
    let bg = percentile(&mut border, 0.5);
    let mut sample: Vec<f32> = img.iter().step_by(7).copied().collect();
    (bg, percentile(&mut sample, 0.995))
}

/// The centroid of the bright part of a window (a defocused star's disc) and its peak above the sky, or None when there is nothing bright.
pub fn disc_centroid(img: &[f32], w: usize, h: usize) -> Option<(f64, f64)> {
    let (bg, hi) = levels(img, w, h);
    if hi - bg < 0.01 { return None }
    let level = (bg + 0.5 * (hi - bg)) as f32;
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for y in 0..h {
        for x in 0..w {
            if img[y * w + x] >= level { sx += x as f64; sy += y as f64; n += 1.0; }
        }
    }
    (n >= 30.0).then(|| (sx / n, sy / n))
}

/// A sum of windows each shifted so that its disc is in the same place: what removes the seeing. `mean` is the average so far.
#[derive(Clone)]
pub struct Accum {
    pub w: usize,
    pub h: usize,
    sum: Vec<f32>,
    pub n: u32,
}

impl Accum {
    pub fn new(w: usize, h: usize) -> Accum { Accum { w, h, sum: vec![0.0; w * h], n: 0 } }
    /// Adds `img` moved by (`dx`, `dy`) pixels (positive: to the right and down), with linear interpolation.
    pub fn add_shifted(&mut self, img: &[f32], dx: f64, dy: f64) {
        let (w, h) = (self.w, self.h);
        for y in 0..h {
            for x in 0..w {
                self.sum[y * w + x] += at(img, w, h, x as f64 - dx, y as f64 - dy) as f32;
            }
        }
        self.n += 1;
    }
    pub fn add(&mut self, other: &Accum) {
        for (a, b) in self.sum.iter_mut().zip(&other.sum) { *a += *b }
        self.n += other.n;
    }
    pub fn mean(&self) -> Vec<f32> {
        let k = 1.0 / self.n.max(1) as f32;
        self.sum.iter().map(|v| v * k).collect()
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize
    }
}

/// The circle through three points, or None when they are in a line.
fn circle3(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> Option<Circle> {
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    if d.abs() < 1e-9 { return None }
    let (a2, b2, c2) = (a.0 * a.0 + a.1 * a.1, b.0 * b.0 + b.1 * b.1, c.0 * c.0 + c.1 * c.1);
    let x = (a2 * (b.1 - c.1) + b2 * (c.1 - a.1) + c2 * (a.1 - b.1)) / d;
    let y = (a2 * (c.0 - b.0) + b2 * (a.0 - c.0) + c2 * (b.0 - a.0)) / d;
    Some(Circle { x, y, r: (a.0 - x).hypot(a.1 - y) })
}

/// The least-squares circle (Kasa's algebraic fit).
fn fit_ls(pts: &[(f64, f64)]) -> Option<Circle> {
    if pts.len() < 3 { return None }
    let n = pts.len() as f64;
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let (mut suu, mut suv, mut svv, mut suuu, mut svvv, mut suvv, mut svuu) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in pts {
        let (u, v) = (p.0 - mx, p.1 - my);
        suu += u * u; suv += u * v; svv += v * v;
        suuu += u * u * u; svvv += v * v * v; suvv += u * v * v; svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-9 { return None }
    let (r1, r2) = (0.5 * (suuu + suvv), 0.5 * (svvv + svuu));
    let uc = (r1 * svv - r2 * suv) / det;
    let vc = (suu * r2 - suv * r1) / det;
    let r = (uc * uc + vc * vc + (suu + svv) / n).sqrt();
    Some(Circle { x: uc + mx, y: vc + my, r })
}

/// A circle fitted to edge points with the outliers dropped (RANSAC, then a least-squares fit of the inliers); the circle and how many points agree.
pub fn fit_circle(pts: &[(f64, f64)], tol: f64) -> Option<(Circle, usize)> {
    if pts.len() < 6 { return None }
    let mut rng = Lcg(0x9E3779B97F4A7C15);
    let mut best: Option<(Circle, usize)> = None;
    for _ in 0..300 {
        let (i, j, k) = (rng.next() % pts.len(), rng.next() % pts.len(), rng.next() % pts.len());
        if i == j || j == k || i == k { continue }
        let Some(c) = circle3(pts[i], pts[j], pts[k]) else { continue };
        if !(c.r.is_finite()) || c.r > 1e4 { continue }
        let n = pts.iter().filter(|p| ((p.0 - c.x).hypot(p.1 - c.y) - c.r).abs() <= tol).count();
        if best.as_ref().map_or(true, |b| n > b.1) { best = Some((c, n)); }
    }
    let (mut c, mut n) = best?;
    for _ in 0..3 {
        let inl: Vec<(f64, f64)> = pts.iter().copied().filter(|p| ((p.0 - c.x).hypot(p.1 - c.y) - c.r).abs() <= tol).collect();
        let Some(f) = fit_ls(&inl) else { break };
        c = f;
        n = inl.len();
    }
    Some((c, n))
}

/// Along the ray from (`cx`, `cy`) at `angle`, where the picture rises through `level` going outward for the first time: the radius, from `r0` to `r1`.
/// "Rises" needs the next 2 pixels to stay above, so one noisy pixel is not an edge.
fn first_rise(img: &[f32], w: usize, h: usize, cx: f64, cy: f64, angle: f64, r0: f64, r1: f64, level: f64) -> Option<f64> {
    let (s, c) = angle.sin_cos();
    let v = |r: f64| at(img, w, h, cx + r * c, cy + r * s);
    let mut r = r0;
    let mut prev = v(r);
    while r < r1 {
        let nr = r + 0.5;
        let cur = v(nr);
        if prev < level && cur >= level && v(nr + 1.0) >= level && v(nr + 2.0) >= level {
            let t = (level - prev) / (cur - prev).max(1e-9);
            return Some(r + 0.5 * t);
        }
        prev = cur;
        r = nr;
    }
    None
}

/// The outermost place along a ray where the picture is above `level`: the disc's edge (searched from `r1` inward).
fn last_edge(img: &[f32], w: usize, h: usize, cx: f64, cy: f64, angle: f64, r1: f64, level: f64) -> Option<f64> {
    let (s, c) = angle.sin_cos();
    let v = |r: f64| at(img, w, h, cx + r * c, cy + r * s);
    let mut r = r1;
    let mut prev = v(r);
    while r > 2.0 {
        let nr = r - 0.5;
        let cur = v(nr);
        if prev < level && cur >= level && v(nr - 1.0) >= level && v(nr - 2.0) >= level {
            let t = (level - prev) / (cur - prev).max(1e-9);
            return Some(r - 0.5 * t);
        }
        prev = cur;
        r = nr;
    }
    None
}

const RAYS: usize = 120;

struct DiscStage {
    bg: f64,
    plateau: f64,
    level: f64,
    disc: Circle,
}

/// The first stage: the disc's circle (and the levels it was found with).
fn find_disc(img: &[f32], w: usize, h: usize) -> Result<DiscStage, Fail> {
    if w < 32 || h < 32 || img.len() != w * h { return Err(Fail::NoStar) }
    let (bg, hi) = levels(img, w, h);
    if hi - bg < 0.01 { return Err(Fail::NoStar) }
    // the disc's own level: the middle of what is clearly bright (a ring's rim may glow, so the median, not the peak)
    let mut bright: Vec<f32> = img.iter().copied().filter(|v| (*v as f64) > bg + 0.25 * (hi - bg)).collect();
    if bright.len() < 200 { return Err(Fail::NoStar) }
    let plateau = percentile(&mut bright, 0.5);
    let level = bg + 0.5 * (plateau - bg);
    let (cx0, cy0) = disc_centroid(img, w, h).ok_or(Fail::NoStar)?;
    let rmax = (w.min(h) as f64) / 2.0 - 3.0;
    // the disc's edge: the outermost crossing of every ray
    let mut edge = Vec::with_capacity(RAYS);
    for i in 0..RAYS {
        let a = i as f64 / RAYS as f64 * std::f64::consts::TAU;
        if let Some(r) = last_edge(img, w, h, cx0, cy0, a, rmax, level) { edge.push((cx0 + r * a.cos(), cy0 + r * a.sin())); }
    }
    let (disc, n) = fit_circle(&edge, 1.5).ok_or(Fail::NoStar)?;
    if n < RAYS / 2 || disc.r < 8.0 { return Err(Fail::NoStar) }
    Ok(DiscStage { bg, plateau, level, disc })
}

/// Only the disc: its diameter in pixels, for "defocus more" when the shadow cannot be seen yet.
pub fn disc_diameter(img: &[f32], w: usize, h: usize) -> Option<f64> {
    find_disc(img, w, h).ok().map(|d| 2.0 * d.disc.r)
}

/// Measures a window with one defocused star: the disc's circle, the shadow's circle and the offset between them.
pub fn measure(img: &[f32], w: usize, h: usize) -> Result<RingFit, Fail> {
    let DiscStage { bg, plateau, level, disc } = find_disc(img, w, h)?;
    // the shadow: the dark pixels well inside the disc, then rays from their centre out to the first rise
    let (mut sx, mut sy, mut cnt) = (0.0, 0.0, 0.0);
    let (x0, x1) = (((disc.x - 0.7 * disc.r).floor().max(0.0)) as usize, ((disc.x + 0.7 * disc.r).ceil() as usize).min(w - 1));
    let (y0, y1) = (((disc.y - 0.7 * disc.r).floor().max(0.0)) as usize, ((disc.y + 0.7 * disc.r).ceil() as usize).min(h - 1));
    let lvl = level as f32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = (x as f64 - disc.x).hypot(y as f64 - disc.y);
            if d < 0.7 * disc.r && img[y * w + x] < lvl { sx += x as f64; sy += y as f64; cnt += 1.0; }
        }
    }
    if cnt < 20.0 { return Err(Fail::NoShadow) }
    let (mut hx, mut hy) = (sx / cnt, sy / cnt);
    let mut shadow: Option<(Circle, usize)> = None;
    let mut widths: Vec<f64> = Vec::new();
    for _ in 0..2 {
        let mut pts = Vec::with_capacity(RAYS);
        widths.clear();
        for i in 0..RAYS {
            let a = i as f64 / RAYS as f64 * std::f64::consts::TAU;
            if let Some(r) = first_rise(img, w, h, hx, hy, a, 1.0, 0.85 * disc.r, level) {
                pts.push((hx + r * a.cos(), hy + r * a.sin()));
                let lo = bg + 0.2 * (plateau - bg);
                let hi_l = bg + 0.8 * (plateau - bg);
                if let (Some(a20), Some(a80)) = (first_rise(img, w, h, hx, hy, a, 1.0, 0.85 * disc.r, lo), first_rise(img, w, h, hx, hy, a, 1.0, 0.85 * disc.r, hi_l)) { widths.push((a80 - a20).abs()); }
            }
        }
        shadow = fit_circle(&pts, 1.5);
        match &shadow { Some((c, _)) => { hx = c.x; hy = c.y; } None => break }
    }
    let (shadow, n) = shadow.ok_or(Fail::NoShadow)?;
    if n < 24 || shadow.r < 0.04 * disc.r || shadow.r > 0.8 * disc.r { return Err(Fail::NoShadow) }
    widths.sort_by(|a, b| a.total_cmp(b));
    // no 20 per cent crossing at all: the shadow never gets dark, so its edge is too soft to trust
    let softness = if widths.is_empty() { 1.0 } else { widths[widths.len() / 2] / disc.r };
    // clipped: much of the disc at full scale
    let (mut full, mut tot) = (0u32, 0u32);
    for y in (y0..=y1).step_by(2) { for x in (x0..=x1).step_by(2) { tot += 1; if img[y * w + x] >= 0.98 { full += 1; } } }
    let (dx_pct, dy_pct, offset_pct) = offset_of(&disc, &shadow);
    Ok(RingFit { disc, shadow, dx_pct, dy_pct, offset_pct, disc_px: 2.0 * disc.r, shadow_px: 2.0 * shadow.r, softness, clipped: tot > 0 && full as f64 / tot as f64 > 0.10 })
}

/// Where the ring's size stands against the band: "defocus more", good, "defocus less".
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Size { Small, Good, Large }

pub fn size_of(disc_px: f64) -> Size {
    if disc_px < BAND_MIN_PX { Size::Small } else if disc_px > BAND_MAX_PX { Size::Large } else { Size::Good }
}

/// A rolling noise figure: the scatter of the last offsets (their x and y), in per cent.
pub fn scatter(recent: &[(f64, f64)]) -> f64 {
    if recent.len() < 3 { return 0.0 }
    let n = recent.len() as f64;
    let (mx, my) = (recent.iter().map(|p| p.0).sum::<f64>() / n, recent.iter().map(|p| p.1).sum::<f64>() / n);
    (recent.iter().map(|p| (p.0 - mx).powi(2) + (p.1 - my).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
}

#[cfg(test)]
pub mod synth {
    //! Synthetic defocused rings for the tests: a disc, a shadow at a known offset, spider vanes, a seeing shift, noise.
    pub struct Rng(pub u64);
    impl Rng {
        pub fn f(&mut self) -> f64 {
            self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        /// roughly normal, mean 0, sigma 1
        pub fn n(&mut self) -> f64 { (0..12).map(|_| self.f()).sum::<f64>() - 6.0 }
    }
    pub struct Ring { pub w: usize, pub h: usize, pub cx: f64, pub cy: f64, pub r: f64, pub rs: f64, pub sx: f64, pub sy: f64, pub vanes: bool, pub blur: f64, pub noise: f64, pub level: f64, pub clip_at: f64 }
    impl Ring {
        pub fn new(r: f64, offset_pct: (f64, f64)) -> Ring {
            Ring { w: 400, h: 400, cx: 200.0, cy: 200.0, r, rs: 0.3 * r, sx: offset_pct.0 / 100.0 * r, sy: offset_pct.1 / 100.0 * r, vanes: false, blur: 1.0, noise: 0.01, level: 0.6, clip_at: 1.0 }
        }
        pub fn render(&self, rng: &mut Rng, jitter: f64) -> Vec<f32> {
            let (jx, jy) = (rng.n() * jitter, rng.n() * jitter);
            let mut out = vec![0f32; self.w * self.h];
            for y in 0..self.h {
                for x in 0..self.w {
                    let (px, py) = (x as f64 - self.cx - jx, y as f64 - self.cy - jy);
                    let d = px.hypot(py);
                    let ds = (px - self.sx).hypot(py - self.sy);
                    let edge = |dist: f64, r: f64| 1.0 / (1.0 + ((dist - r) / (self.blur * 0.5)).exp());
                    let mut v = self.level * edge(d, self.r) * (1.0 - edge(ds, self.rs)) + 0.02;
                    if self.vanes {
                        let (qx, qy) = (px - self.sx, py - self.sy);
                        if (qx.abs() < 1.2 || qy.abs() < 1.2) && ds > self.rs && d < self.r { v *= 0.4; }
                    }
                    v += rng.n() * self.noise;
                    out[y * self.w + x] = v.clamp(0.0, self.clip_at) as f32;
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::synth::*;
    use super::*;

    fn averaged(ring: &Ring, rng: &mut Rng, frames: usize, jitter: f64) -> Vec<f32> {
        let mut acc = Accum::new(ring.w, ring.h);
        for _ in 0..frames {
            let f = ring.render(rng, jitter);
            let (cx, cy) = disc_centroid(&f, ring.w, ring.h).unwrap();
            acc.add_shifted(&f, ring.w as f64 / 2.0 - cx, ring.h as f64 / 2.0 - cy);
        }
        acc.mean()
    }

    #[test]
    fn a_circle_is_fitted_through_outliers() {
        let mut rng = Rng(7);
        let mut pts: Vec<(f64, f64)> = (0..100).map(|i| { let a = i as f64 * 0.0628; (50.0 + 30.0 * a.cos() + rng.n() * 0.2, 40.0 + 30.0 * a.sin() + rng.n() * 0.2) }).collect();
        for i in 0..20 { pts.push((rng.f() * 200.0, rng.f() * 200.0 + i as f64)); }
        let (c, n) = fit_circle(&pts, 1.0).unwrap();
        assert!((c.x - 50.0).abs() < 0.3 && (c.y - 40.0).abs() < 0.3 && (c.r - 30.0).abs() < 0.3, "{c:?}");
        assert!(n >= 98);
    }

    #[test]
    fn a_known_offset_is_measured_on_an_averaged_noisy_ring() {
        let mut rng = Rng(11);
        for (dx, dy) in [(0.0, 0.0), (6.0, -3.0), (-9.0, 5.0), (0.0, 12.0)] {
            let mut ring = Ring::new(64.0, (dx, dy));
            ring.vanes = true;
            let img = averaged(&ring, &mut rng, 40, 2.0);
            let fit = measure(&img, ring.w, ring.h).expect("fit");
            // the whole picture was moved to the middle by the disc's centroid: only the difference counts
            assert!((fit.dx_pct - dx).abs() < 1.3 && (fit.dy_pct - dy).abs() < 1.3, "want ({dx}, {dy}) got ({:.2}, {:.2})", fit.dx_pct, fit.dy_pct);
            assert!((fit.disc_px - 128.0).abs() < 3.0, "{}", fit.disc_px);
            assert!((fit.shadow_px - 38.4).abs() < 3.0, "{}", fit.shadow_px);
        }
    }

    #[test]
    fn averaging_beats_one_boiling_frame() {
        let mut rng = Rng(3);
        let ring = Ring::new(64.0, (5.0, 5.0));
        let spread = |frames: usize, rng: &mut Rng| {
            let mut errs = Vec::new();
            for _ in 0..6 {
                let img = averaged(&ring, rng, frames, 3.0);
                if let Ok(f) = measure(&img, ring.w, ring.h) { errs.push(((f.dx_pct - 5.0).powi(2) + (f.dy_pct - 5.0).powi(2)).sqrt()); }
            }
            errs.iter().sum::<f64>() / errs.len().max(1) as f64
        };
        assert!(spread(40, &mut rng) <= spread(1, &mut rng) + 0.2);
    }

    #[test]
    fn a_partly_clipped_ring_is_flagged_and_still_measured() {
        let mut rng = Rng(5);
        let mut ring = Ring::new(60.0, (4.0, 0.0));
        ring.level = 1.4; // the plateau is above full scale
        ring.clip_at = 1.0;
        let img = averaged(&ring, &mut rng, 20, 1.0);
        let fit = measure(&img, ring.w, ring.h).expect("fit");
        assert!(fit.clipped);
        assert!((fit.dx_pct - 4.0).abs() < 2.0);
        let ok = Ring::new(60.0, (4.0, 0.0));
        let fit = measure(&averaged(&ok, &mut rng, 20, 1.0), ok.w, ok.h).unwrap();
        assert!(!fit.clipped);
    }

    #[test]
    fn an_empty_window_and_a_ring_without_a_shadow_are_misses() {
        let mut rng = Rng(9);
        let blank: Vec<f32> = (0..400 * 400).map(|_| (0.02 + rng.n() * 0.003) as f32).collect();
        assert_eq!(measure(&blank, 400, 400).unwrap_err(), Fail::NoStar);
        let mut ring = Ring::new(64.0, (0.0, 0.0));
        ring.rs = 0.5; // a pin hole: no shadow to speak of
        let img = ring.render(&mut rng, 0.0);
        assert_eq!(measure(&img, 400, 400).unwrap_err(), Fail::NoShadow);
    }

    #[test]
    fn a_soft_shadow_edge_is_said_so() {
        let mut rng = Rng(13);
        let mut sharp = Ring::new(64.0, (3.0, 0.0));
        sharp.blur = 1.0;
        let mut soft = Ring::new(64.0, (3.0, 0.0));
        soft.blur = 22.0;
        let a = measure(&averaged(&sharp, &mut rng, 10, 0.5), 400, 400).unwrap();
        let b = measure(&averaged(&soft, &mut rng, 10, 0.5), 400, 400).unwrap();
        assert!(a.softness < 0.12, "{}", a.softness);
        assert!(b.softness > 0.12, "{}", b.softness);
    }

    #[test]
    fn the_ring_size_is_judged_against_the_band() {
        assert_eq!(size_of(46.0), Size::Small);
        assert_eq!(size_of(128.0), Size::Good);
        assert_eq!(size_of(240.0), Size::Large);
    }

    #[test]
    fn the_scatter_of_a_steady_offset_is_small() {
        assert!(scatter(&[(5.0, 1.0), (5.1, 1.0), (4.9, 1.1), (5.0, 0.9)]) < 0.2);
        assert_eq!(scatter(&[(1.0, 1.0)]), 0.0);
    }
}
