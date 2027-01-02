//! The search for a target by hand at a long focal length (issue #1333): where to look, and what counts as found. Pure; the engine owns the mount,
//! the camera and the clock (`engine/hand_search.rs`).
//!
//! At planetary focal lengths the field (17 x 10 arcminutes at 2250 mm, 9.4 arcminutes at 4125 mm) is smaller than a roughly aligned mount's pointing
//! error (a Go to landed 1.5 to 6 degrees off on a Wave 150i with no plate solve). The person starts a square spiral of small moves around where the
//! mount points now, a short frame at each place, and it stops at the first frame with a target in it. Detection works on the full-resolution frame: a
//! blob of several connected pixels well above the background, so a defocused bright planet counts and a hot pixel or a noise speck does not (the
//! low-resolution preview had mistaken noise for stars, and a histogram summary had missed a bright planet).
//!
//! Units: degrees on the sky, east and north of the place the search started from.

use skyctl_core::Frame;

/// The cell of the spiral is this much of the frame's short side: the picture's orientation on the sky is not known here, so the cells are squares
/// whose half diagonal (0.7 x 0.707 = 0.495 of the short side) stays inside the inscribed circle of every look, whatever the angle: no place is missed.
pub const CELL_FRACTION: f64 = 0.7;
/// The search never plans more looks than this, and never goes farther than `MAX_RADIUS_DEG` from where it started.
pub const MAX_LOOKS: usize = 121;
pub const MAX_RADIUS_DEG: f64 = 3.0;
/// The looks when the person does not ask for another number: a 7 by 7 square (three cells out).
pub const DEFAULT_LOOKS: usize = 49;

/// The places to look at, in order, as (east, north) degrees from the start: the start itself, then a square spiral outward. `frame_deg` is the
/// picture's size (width, height); the cell is `CELL_FRACTION` of the short side. Places farther than `max_radius_deg` are left out (the spiral is cut
/// there), and at most `max_looks` are planned. Empty when the frame size is not a positive finite number.
pub fn plan(frame_deg: (f64, f64), max_looks: usize, max_radius_deg: f64) -> Vec<(f64, f64)> {
    if !(frame_deg.0.is_finite() && frame_deg.1.is_finite()) { return vec![]; }
    let short = frame_deg.0.min(frame_deg.1);
    if !(short > 0.0) || !max_radius_deg.is_finite() || max_radius_deg <= 0.0 { return vec![]; }
    let cell = short * CELL_FRACTION;
    let max_looks = max_looks.clamp(1, MAX_LOOKS);
    let radius = max_radius_deg.min(MAX_RADIUS_DEG);
    let mut out = vec![(0.0, 0.0)];
    // grid spiral: right 1, up 1, left 2, down 2, right 3, up 3 ...
    let (mut x, mut y, mut leg, mut dir) = (0i32, 0i32, 1i32, 0usize);
    let dirs = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let mut beyond = 0; // consecutive legs entirely outside the radius: the spiral only goes outward, so it is done
    'outer: while out.len() < max_looks && beyond < 3 {
        for _ in 0..2 {
            let mut any = false;
            for _ in 0..leg {
                x += dirs[dir].0;
                y += dirs[dir].1;
                let p = (x as f64 * cell, y as f64 * cell);
                if p.0.hypot(p.1) <= radius {
                    any = true;
                    out.push(p);
                    if out.len() >= max_looks { break 'outer; }
                }
            }
            beyond = if any { 0 } else { beyond + 1 };
            dir = (dir + 1) % 4;
        }
        leg += 1;
    }
    out
}

/// What a frame shows: a blob above the background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detection {
    /// Centroid, pixels from the top-left corner of the frame (the middle of the first pixel is 0.5).
    pub x: f64,
    pub y: f64,
    /// Connected pixels above the threshold.
    pub area: u32,
    /// The brightest pixel over the background, in units of the noise.
    pub peak_sigma: f64,
}

/// A blob needs at least this many connected pixels: a hot pixel, a cosmic ray and a pair of noise specks are one to four.
pub const MIN_AREA: u32 = 6;
/// The threshold over the background, in units of the noise (1.4826 x the median absolute deviation).
pub const THRESHOLD_SIGMA: f32 = 8.0;
/// A blob is at least this many grey levels over the background, whatever the noise (a noiseless frame has a noise of nothing), as a fraction of full scale.
const MIN_RISE_FRACTION: f32 = 0.004;
/// A region covering more than this share of the frame is a glow or a gradient, not a target.
const MAX_AREA_SHARE: f64 = 0.2;

fn pixels(f: &Frame) -> Option<Vec<f32>> {
    let n = f.width as usize * f.height as usize;
    let bpp = f.format.bytes_per_pixel();
    if n == 0 || f.data.len() < n * bpp { return None; }
    Some(if bpp == 2 { (0..n).map(|i| u16::from_le_bytes([f.data[2 * i], f.data[2 * i + 1]]) as f32).collect() } else { f.data[..n].iter().map(|&v| v as f32).collect() })
}

fn median(v: &mut [f32]) -> f32 {
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1
}

/// The brightest blob in a monochrome (or undemosaiced) frame, if there is one that a target could be. None for a frame of noise, of hot pixels or of a
/// plain gradient.
pub fn detect(f: &Frame) -> Option<Detection> {
    let (w, h) = (f.width as usize, f.height as usize);
    let img = pixels(f)?;
    if w < 16 || h < 16 { return None; }
    // the background and the noise from a sample of the pixels (every third of every third row): the median is not moved by a target under a fifth of the frame
    let mut sample: Vec<f32> = (0..h).step_by(3).flat_map(|y| (0..w).step_by(3).map(move |x| (x, y))).map(|(x, y)| img[y * w + x]).collect();
    let bg = median(&mut sample);
    let mut dev: Vec<f32> = sample.iter().map(|v| (v - bg).abs()).collect();
    let sigma = 1.4826 * median(&mut dev);
    let full = f.format.full_scale() as f32;
    let rise = (THRESHOLD_SIGMA * sigma).max(MIN_RISE_FRACTION * full);
    let thr = bg + rise;
    let mut seen = vec![false; w * h];
    let mut best: Option<(f64, Detection)> = None;
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if seen[start] || img[start] <= thr { continue; }
        // one 8-connected region above the threshold
        seen[start] = true;
        stack.push(start);
        let (mut area, mut sx, mut sy, mut sw, mut peak) = (0u32, 0f64, 0f64, 0f64, f32::MIN);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            let v = img[i];
            area += 1;
            peak = peak.max(v);
            let wgt = (v - bg) as f64;
            sx += (x as f64 + 0.5) * wgt;
            sy += (y as f64 + 0.5) * wgt;
            sw += wgt;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 { continue; }
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
                    let j = ny as usize * w + nx as usize;
                    if !seen[j] && img[j] > thr { seen[j] = true; stack.push(j); }
                }
            }
        }
        if area < MIN_AREA || area as f64 > MAX_AREA_SHARE * (w * h) as f64 || sw <= 0.0 { continue; }
        let d = Detection { x: sx / sw, y: sy / sw, area, peak_sigma: ((peak - bg) / sigma.max(1e-3)) as f64 };
        if best.as_ref().is_none_or(|(s, _)| sw > *s) { best = Some((sw, d)); }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_core::PixelFormat;

    fn frame(w: u32, h: u32, f: impl Fn(u32, u32) -> u16) -> Frame {
        let mut data = Vec::with_capacity((w * h * 2) as usize);
        for y in 0..h { for x in 0..w { data.extend_from_slice(&f(x, y).to_le_bytes()); } }
        Frame::new(w, h, PixelFormat::Mono16, data)
    }
    /// A tiny deterministic noise, about +-40 levels around 1000.
    fn noise(x: u32, y: u32) -> u16 {
        let mut s = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663) ^ 0x9e3779b9;
        s ^= s << 13; s ^= s >> 17; s ^= s << 5;
        1000 + (s % 81) as u16 - 40
    }
    fn disc(cx: f64, cy: f64, r: f64, peak: u16) -> impl Fn(u32, u32) -> u16 {
        move |x, y| { let d = ((x as f64 - cx).hypot(y as f64 - cy)) / r; if d <= 1.0 { noise(x, y) + (peak as f64 * (1.0 - 0.5 * d * d)) as u16 } else { noise(x, y) } }
    }

    #[test]
    fn the_spiral_starts_where_it_is_and_goes_out_square_by_square() {
        let p = plan((0.28, 0.17), 13, 3.0);
        let cell = 0.17 * CELL_FRACTION;
        assert_eq!(p[0], (0.0, 0.0));
        assert_eq!(p.len(), 13);
        // right, up, left, left, down, down, right, right, right, up, up, up
        let want = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1), (2, -1), (2, 0), (2, 1), (2, 2)];
        for (i, (gx, gy)) in want.iter().enumerate() {
            assert!((p[i + 1].0 - *gx as f64 * cell).abs() < 1e-9 && (p[i + 1].1 - *gy as f64 * cell).abs() < 1e-9, "look {} is {:?}", i + 1, p[i + 1]);
        }
        // no place twice
        for (i, a) in p.iter().enumerate() { for b in &p[i + 1..] { assert!((a.0 - b.0).hypot(a.1 - b.1) > cell * 0.5); } }
    }

    #[test]
    fn the_plan_is_bounded_by_the_radius_the_count_and_nonsense_gives_nothing() {
        let p = plan((0.2, 0.1), 121, 0.3);
        assert!(p.iter().all(|q| q.0.hypot(q.1) <= 0.3 + 1e-9));
        assert!(p.len() < 121, "a small radius ends the spiral before the count does: {}", p.len());
        assert_eq!(plan((0.2, 0.1), 5000, 99.0).len(), MAX_LOOKS);
        assert!(plan((0.0, 0.1), 10, 1.0).is_empty());
        assert!(plan((f64::NAN, 0.1), 10, 1.0).is_empty());
        assert!(plan((0.2, 0.1), 10, 0.0).is_empty());
        assert_eq!(plan((0.2, 0.1), 0, 1.0).len(), 1, "at least the start");
    }

    #[test]
    fn a_bright_disc_is_found_where_it_is() {
        let f = frame(400, 300, disc(250.0, 120.0, 9.0, 6000));
        let d = detect(&f).expect("a planet");
        assert!((d.x - 250.5).abs() < 1.5 && (d.y - 120.5).abs() < 1.5, "{d:?}");
        assert!(d.area > 100);
    }

    #[test]
    fn a_defocused_faint_ring_still_counts_but_noise_a_hot_pixel_and_a_gradient_do_not() {
        assert!(detect(&frame(400, 300, disc(100.0, 100.0, 25.0, 900))).is_some(), "a wide dim blob");
        assert!(detect(&frame(400, 300, noise)).is_none(), "noise alone");
        assert!(detect(&frame(400, 300, |x, y| if (x, y) == (200, 150) || (x, y) == (201, 150) { 60000 } else { noise(x, y) })).is_none(), "a hot pixel or two");
        assert!(detect(&frame(400, 300, |x, y| noise(x, y) + (x as u16) * 2)).is_none(), "a plain gradient");
        assert!(detect(&frame(8, 8, |_, _| 5)).is_none(), "a frame too small");
    }

    #[test]
    fn the_brightest_of_two_blobs_wins() {
        let a = disc(60.0, 60.0, 6.0, 3000);
        let b = disc(300.0, 200.0, 10.0, 9000);
        let f = frame(400, 300, move |x, y| { let (va, vb) = (a(x, y), b(x, y)); va.max(vb) });
        let d = detect(&f).unwrap();
        assert!((d.x - 300.5).abs() < 2.0, "{d:?}");
    }
}
