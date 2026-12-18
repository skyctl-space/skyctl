//! The half-flux radius of the stars in a picture: the number a person judges focus by on a star field.
//!
//! The Sun's and the Moon's focus score (surface texture, `crates/tracking/src/focus.rs`) means nothing on stars. Here the stars are found in a lightly
//! smoothed copy (peaks well above the background noise), each one is measured on the raw pixels (the centre by a flux-weighted centroid, the
//! radius as the flux-weighted mean distance to it, the usual "HFR"), the ones that cannot be trusted are dropped (saturated, touching a neighbour,
//! narrower than a hot pixel, near the edge) and the picture's HFR is the median of the rest. Pure: pixels in, numbers out.

/// What a picture says about its stars.
#[derive(Clone, Debug, PartialEq)]
pub struct Hfr {
    /// Median half-flux radius in pixels of the stars that were measured.
    pub hfr_px: f64,
    /// Median full width at half maximum in pixels, read off each star's radial profile (about 2.35 sigma for a Gaussian star, 1.88 times the HFR).
    pub fwhm_px: f64,
    /// How many stars it is the median of.
    pub stars: usize,
    /// How many candidate stars were left out because they are clipped (saturated): a count worth telling when it is most of them.
    pub clipped: usize,
}

const MIN_STARS: usize = 4;
const MAX_CANDIDATES: usize = 300;
const DETECT_SIGMA: f32 = 6.0;
/// A star that measures narrower than this (pixels of HFR) is a hot pixel or noise.
const MIN_HFR: f64 = 0.7;

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() { return 0.0 }
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, |a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)).1
}

/// A 3x3 mean, edges repeated.
fn smooth(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for dy in [-1isize, 0, 1] {
                for dx in [-1isize, 0, 1] {
                    let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    s += src[yy * w + xx];
                }
            }
            out[y * w + x] = s / 9.0;
        }
    }
    out
}

/// The bin of a colour mosaic: 2x2 means, so the pattern is gone.
pub fn bin2(src: &[f32], w: usize, h: usize) -> (Vec<f32>, usize, usize) {
    let (bw, bh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity(bw * bh);
    for y in 0..bh {
        for x in 0..bw {
            let i = 2 * y * w + 2 * x;
            out.push((src[i] + src[i + 1] + src[i + w] + src[i + w + 1]) / 4.0);
        }
    }
    (out, bw, bh)
}

/// Centroid and HFR of the star near `(cx, cy)` inside a radius, background taken off. None when there is no flux.
fn measure(px: &[f32], w: usize, h: usize, cx: f64, cy: f64, bg: f32, radius: f64) -> Option<(f64, f64, f64)> {
    let (mut cx, mut cy) = (cx, cy);
    for _ in 0..3 {
        let (mut sf, mut sx, mut sy) = (0.0f64, 0.0f64, 0.0f64);
        let (x0, x1) = (((cx - radius).floor().max(0.0)) as usize, ((cx + radius).ceil() as usize).min(w - 1));
        let (y0, y1) = (((cy - radius).floor().max(0.0)) as usize, ((cy + radius).ceil() as usize).min(h - 1));
        for y in y0..=y1 {
            for x in x0..=x1 {
                if (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2) > radius * radius { continue }
                let f = (px[y * w + x] - bg).max(0.0) as f64;
                sf += f; sx += f * x as f64; sy += f * y as f64;
            }
        }
        if sf <= 0.0 { return None }
        cx = sx / sf; cy = sy / sf;
    }
    let (mut sf, mut sr) = (0.0f64, 0.0f64);
    let (x0, x1) = (((cx - radius).floor().max(0.0)) as usize, ((cx + radius).ceil() as usize).min(w - 1));
    let (y0, y1) = (((cy - radius).floor().max(0.0)) as usize, ((cy + radius).ceil() as usize).min(h - 1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let r = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            if r > radius { continue }
            let f = (px[y * w + x] - bg).max(0.0) as f64;
            sf += f; sr += f * r;
        }
    }
    (sf > 0.0).then(|| (cx, cy, sr / sf))
}

/// The HFR of a picture: `px` row by row, `w` by `h`. `saturation` is the pixel value above which a star is clipped (None: the picture's own maximum
/// when many pixels sit on it). None when fewer than four trustworthy stars are found.
pub fn hfr(px: &[f32], w: usize, h: usize, saturation: Option<f32>) -> Option<Hfr> {
    survey(px, w, h, saturation).0
}

/// Full width at half maximum of the star at `(cx, cy)`, from the mean of its pixels in rings half a pixel wide (background `bg` taken off): twice the
/// radius where the profile falls to half of its centre, found by interpolating between the rings. None when the profile never falls that far inside
/// `radius` (a blend, a nebula) or has no centre.
fn fwhm_at(px: &[f32], w: usize, h: usize, cx: f64, cy: f64, bg: f32, radius: f64) -> Option<f64> {
    let nb = (radius * 2.0).ceil() as usize;
    let (mut sum, mut cnt) = (vec![0.0f64; nb], vec![0u32; nb]);
    let (mut c_sum, mut c_n) = (0.0f64, 0u32);
    let (x0, x1) = (((cx - radius).floor().max(0.0)) as usize, ((cx + radius).ceil() as usize).min(w - 1));
    let (y0, y1) = (((cy - radius).floor().max(0.0)) as usize, ((cy + radius).ceil() as usize).min(h - 1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let r = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            if r >= radius { continue }
            let v = (px[y * w + x] - bg) as f64;
            let b = ((r * 2.0) as usize).min(nb - 1);
            sum[b] += v; cnt[b] += 1;
            if r <= 0.75 { c_sum += v; c_n += 1 }
        }
    }
    if c_n == 0 { return None }
    let peak = c_sum / c_n as f64;
    if peak <= 0.0 { return None }
    let prof: Vec<Option<f64>> = (0..nb).map(|b| (cnt[b] > 0).then(|| sum[b] / cnt[b] as f64)).collect();
    let mut prev = (0.0f64, peak);
    for (b, p) in prof.iter().enumerate() {
        let Some(p) = *p else { continue };
        let r = (b as f64 + 0.5) / 2.0;
        if r <= 0.75 { prev = (r, p.max(peak)); continue }
        if p < peak / 2.0 {
            let t = (prev.1 - peak / 2.0) / (prev.1 - p).max(1e-9);
            return Some(2.0 * (prev.0 + t * (r - prev.0)));
        }
        prev = (r, p);
    }
    None
}

/// The same, with what was left out: (the HFR, if there are four trustworthy stars, and how many candidates were clipped).
pub fn survey(px: &[f32], w: usize, h: usize, saturation: Option<f32>) -> (Option<Hfr>, usize) {
    if w < 64 || h < 64 || px.len() < w * h { return (None, 0) }
    let mut sample: Vec<f32> = px.iter().step_by(((w * h) / 20_000).max(1)).copied().collect();
    let bg = median(&mut sample);
    let mut dev: Vec<f32> = sample.iter().map(|v| (v - bg).abs()).collect();
    let sigma = (1.4826 * median(&mut dev)).max(1e-3);
    let sm = smooth(px, w, h);
    let mut sm_sample: Vec<f32> = sm.iter().step_by(((w * h) / 20_000).max(1)).copied().collect();
    let sm_bg = median(&mut sm_sample);
    let mut sm_dev: Vec<f32> = sm_sample.iter().map(|v| (v - sm_bg).abs()).collect();
    let sm_sigma = (1.4826 * median(&mut sm_dev)).max(sigma / 4.0).max(1e-3);
    let limit = sm_bg + DETECT_SIGMA * sm_sigma;
    let max = px.iter().cloned().fold(f32::MIN, f32::max);
    let clip = saturation.unwrap_or_else(|| if px.iter().filter(|v| **v >= max).count() >= 4 { max } else { f32::INFINITY });
    // local maxima of the smoothed picture, brightest first
    let mut peaks: Vec<(usize, usize, f32)> = Vec::new();
    let edge = 12usize;
    for y in edge..h.saturating_sub(edge) {
        for x in edge..w.saturating_sub(edge) {
            let v = sm[y * w + x];
            if v <= limit { continue }
            let mut top = true;
            'n: for dy in -2isize..=2 {
                for dx in -2isize..=2 {
                    if (dx != 0 || dy != 0) && sm[(y as isize + dy) as usize * w + (x as isize + dx) as usize] >= v && (dy < 0 || (dy == 0 && dx < 0) || sm[(y as isize + dy) as usize * w + (x as isize + dx) as usize] > v) { top = false; break 'n }
                }
            }
            if top { peaks.push((x, y, v)) }
        }
    }
    peaks.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    peaks.truncate(MAX_CANDIDATES);
    let mut found: Vec<(f64, f64, f64, Option<f64>)> = Vec::new();
    let mut clipped_n = 0usize;
    for &(x, y, _) in &peaks {
        // clipped: a flat top at the picture's maximum
        let mut clipped = false;
        for dy in -2isize..=2 { for dx in -2isize..=2 { if px[(y as isize + dy) as usize * w + (x as isize + dx) as usize] >= clip { clipped = true } } }
        if clipped { clipped_n += 1; continue }
        let Some((_, _, h1)) = measure(px, w, h, x as f64, y as f64, bg, 12.0) else { continue };
        let radius = (5.0 * h1).clamp(8.0, 40.0);
        let Some((cx, cy, h2)) = measure(px, w, h, x as f64, y as f64, bg, radius) else { continue };
        if h2 < MIN_HFR || cx < radius || cy < radius || cx > (w as f64 - radius) || cy > (h as f64 - radius) { continue }
        found.push((cx, cy, h2, fwhm_at(px, w, h, cx, cy, bg, radius)));
    }
    // a star with another within twice its measuring radius is a blend: its HFR says nothing
    let all = found.clone();
    let kept: Vec<&(f64, f64, f64, Option<f64>)> = all.iter().filter(|(cx, cy, hr, _)| {
        let r = (5.0 * hr).clamp(8.0, 40.0) * 2.0;
        all.iter().filter(|(ox, oy, _, _)| (ox - cx).powi(2) + (oy - cy).powi(2) < r * r).count() == 1
    }).collect();
    if kept.len() < MIN_STARS { return (None, clipped_n) }
    // the stars of a picture differ (colour, tilt): the median, not the mean
    fn med(mut v: Vec<f64>) -> f64 {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let m = v.len() / 2;
        if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 }
    }
    let hfr_px = med(kept.iter().map(|s| s.2).collect());
    let widths: Vec<f64> = kept.iter().filter_map(|s| s.3).collect();
    // a star whose profile never fell to half is skipped for the width; with none left the width follows the Gaussian rule
    let fwhm_px = if widths.is_empty() { hfr_px * 1.8826 } else { med(widths) };
    (Some(Hfr { hfr_px, fwhm_px, stars: kept.len(), clipped: clipped_n }), clipped_n)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 }
        fn gauss(&mut self) -> f64 { (-2.0 * self.next().max(1e-12).ln()).sqrt() * (2.0 * std::f64::consts::PI * self.next()).cos() }
    }

    /// A star field: `n` Gaussian stars of width `sigma` pixels on a background with noise, well apart.
    fn field(n: usize, sigma: f64, noise: f64, seed: u64) -> (Vec<f32>, usize, usize) {
        let (w, h) = (800usize, 600usize);
        let mut r = Rng(seed);
        let mut px = vec![0.0f32; w * h];
        for p in px.iter_mut() { *p = (500.0 + noise * r.gauss()) as f32 }
        let cols = (n as f64).sqrt().ceil() as usize;
        for i in 0..n {
            let (cx, cy) = (60.0 + (i % cols) as f64 * (w as f64 - 120.0) / cols as f64 + 20.0 * r.next(), 60.0 + (i / cols) as f64 * (h as f64 - 120.0) / cols as f64 + 20.0 * r.next());
            let amp = 3000.0 + 6000.0 * r.next();
            for y in (cy as isize - 40).max(0)..(cy as isize + 40).min(h as isize) {
                for x in (cx as isize - 40).max(0)..(cx as isize + 40).min(w as isize) {
                    let d2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                    px[y as usize * w + x as usize] += (amp * (-d2 / (2.0 * sigma * sigma)).exp()) as f32;
                }
            }
        }
        (px, w, h)
    }

    #[test]
    fn a_gaussian_star_measures_about_one_and_a_quarter_sigma() {
        for (sigma, seed) in [(1.6, 1u64), (2.5, 2), (4.0, 3), (6.0, 4)] {
            let (px, w, h) = field(25, sigma, 20.0, seed * 7919);
            let r = hfr(&px, w, h, None).expect("stars");
            let want = 1.2533 * sigma;
            assert!((r.hfr_px - want).abs() / want < 0.1, "sigma {sigma}: HFR {} wanted about {want} ({} stars)", r.hfr_px, r.stars);
            assert!(r.stars >= 15, "{} stars", r.stars);
            // the width read off the profile agrees with 2.355 sigma where the star is wide enough to be sampled
            if sigma >= 2.5 { let fw = 2.3548 * sigma; assert!((r.fwhm_px - fw).abs() / fw < 0.15, "sigma {sigma}: FWHM {} wanted about {fw}", r.fwhm_px); }
        }
    }

    #[test]
    fn a_defocused_field_measures_larger_than_a_focused_one() {
        let a = hfr(&field(25, 2.0, 20.0, 11).0, 800, 600, None).unwrap().hfr_px;
        let b = hfr(&field(25, 5.0, 20.0, 11).0, 800, 600, None).unwrap().hfr_px;
        assert!(b > 2.0 * a, "{a} and {b}");
    }

    #[test]
    fn noise_and_hot_pixels_are_not_stars() {
        let (mut px, w, h) = field(0, 2.0, 25.0, 5);
        assert_eq!(hfr(&px, w, h, None), None);
        for i in 0..40 { px[(37 + 13 * i) % h * w + (91 + 17 * i) % w] += 4000.0 }
        assert_eq!(hfr(&px, w, h, None), None, "single pixels are defects");
    }

    #[test]
    fn a_clipped_star_and_a_blend_are_left_out() {
        let (mut px, w, h) = field(25, 3.0, 20.0, 9);
        let clean = hfr(&px, w, h, None).unwrap();
        // two stars on top of each other near the middle make a blend; they must not pull the median
        for (cx, cy) in [(400.0f64, 300.0f64), (406.0, 300.0)] {
            for y in 260..340usize { for x in 360..450usize { let d2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2); px[y * w + x] += (8000.0 * (-d2 / 18.0).exp()) as f32; } }
        }
        let with = hfr(&px, w, h, None).unwrap();
        assert!((with.hfr_px - clean.hfr_px).abs() / clean.hfr_px < 0.05, "{} then {}", clean.hfr_px, with.hfr_px);
        // everything above the saturation level is ignored
        assert_eq!(hfr(&field(25, 3.0, 20.0, 9).0, w, h, Some(400.0)), None);
        let (none, clipped) = survey(&field(25, 3.0, 20.0, 9).0, w, h, Some(400.0));
        assert!(none.is_none() && clipped >= 15, "{clipped} clipped candidates are counted");
    }

    #[test]
    fn a_colour_mosaic_is_binned_before_measuring() {
        let (px, w, h) = field(25, 4.0, 20.0, 21);
        let (b, bw, bh) = bin2(&px, w, h);
        assert_eq!((bw, bh), (400, 300));
        let r = hfr(&b, bw, bh, None).unwrap();
        assert!((r.hfr_px - 1.2533 * 2.0).abs() < 0.5, "binned HFR {}", r.hfr_px);
    }
}
