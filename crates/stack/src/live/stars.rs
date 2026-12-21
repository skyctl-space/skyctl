//! Star detection for the live stack: a small robust finder on a luminance picture.
//!
//! The picture is the 2x2 block mean of the frame (for a Bayer mosaic that is the luminance at half size, as in ADR 0041; for a
//! mono frame it is a 2x binning). The local background is a box blur of radius `BG_RADIUS`; the noise is the median absolute
//! deviation of the residual; a star is a local maximum of the residual above `sigma_k` noises whose neighbours carry flux too
//! (a hot pixel has none) and that fall off in every direction (a trail does not). Centroids are weighted by the residual over a 5x5 window. Positions are returned in the frame's own
//! pixel coordinates (the centre of pixel (i, j) is (i, j); the 2x2 block (bx, by) is centred on (2bx + 0.5, 2by + 0.5)).

use crate::image::box_blur;

const BG_RADIUS: usize = 12;
const EDGE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Star {
    pub x: f32,
    pub y: f32,
    /// Residual flux in the centroid window (arbitrary units, only used to rank).
    pub flux: f32,
}

/// 2x2 block mean of `src` (any pixels that do not fill a block are dropped).
pub fn luminance_half(src: &[f32], w: usize, h: usize) -> (Vec<f32>, usize, usize) {
    let (ow, oh) = (w / 2, h / 2);
    let mut out = vec![0f32; ow * oh];
    for y in 0..oh {
        let (r0, r1) = (&src[2 * y * w..2 * y * w + w], &src[(2 * y + 1) * w..(2 * y + 1) * w + w]);
        for x in 0..ow {
            out[y * ow + x] = 0.25 * (r0[2 * x] + r0[2 * x + 1] + r1[2 * x] + r1[2 * x + 1]);
        }
    }
    (out, ow, oh)
}

/// Median of a strided sample (deterministic).
pub fn sample_median(v: &[f32], target: usize) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let step = (v.len() / target.max(1)).max(1);
    let mut s: Vec<f32> = v.iter().step_by(step).copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return 0.0;
    }
    let m = s.len() / 2;
    let (_, mid, _) = s.select_nth_unstable_by(m, |a, b| a.total_cmp(b));
    *mid
}

/// Find up to `max_stars` stars in a luminance picture of size `w` x `h`, brightest first. The result is in the picture's own
/// pixel coordinates; `scale` and `offset` map them to the frame (`x_frame = x * scale + offset`).
pub fn detect(lum: &[f32], w: usize, h: usize, sigma_k: f32, max_stars: usize, scale: f32, offset: f32) -> Vec<Star> {
    if w < 2 * EDGE + 8 || h < 2 * EDGE + 8 || lum.len() != w * h {
        return Vec::new();
    }
    let bg = box_blur(lum, w, h, BG_RADIUS.min(w.min(h) / 4).max(2));
    let resid: Vec<f32> = lum.iter().zip(&bg).map(|(a, b)| a - b).collect();
    let med = sample_median(&resid, 60_000);
    let dev: Vec<f32> = resid.iter().step_by((resid.len() / 60_000).max(1)).map(|v| (v - med).abs()).collect();
    let sigma = (1.4826 * sample_median(&dev, 60_000)).max(1e-6);
    let thr = sigma_k * sigma;
    let r = |x: usize, y: usize| resid[y * w + x] - med;
    let mut cand: Vec<(f32, usize, usize)> = Vec::new();
    for y in EDGE..h - EDGE {
        for x in EDGE..w - EDGE {
            let v = r(x, y);
            if v <= thr {
                continue;
            }
            // local maximum, ties broken towards the earlier pixel
            let mut peak = true;
            'n: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (nx, ny) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                    let nv = r(nx, ny);
                    let earlier = dy < 0 || (dy == 0 && dx < 0);
                    if nv > v || (earlier && nv == v) {
                        peak = false;
                        break 'n;
                    }
                }
            }
            if !peak {
                continue;
            }
            // a hot pixel has no light around it: the four direct neighbours must carry a fair part of the peak
            let around = r(x - 1, y).max(0.0) + r(x + 1, y).max(0.0) + r(x, y - 1).max(0.0) + r(x, y + 1).max(0.0);
            if around < 0.35 * v {
                continue;
            }
            // a star falls off in every direction; a satellite or plane trail (a line) does not, and would fill the list with
            // false stars: the ring at about 3 pixels must be well below the peak
            let ring = [(3, 0), (-3, 0), (0, 3), (0, -3), (2, 2), (2, -2), (-2, 2), (-2, -2)]
                .iter()
                .map(|&(dx, dy): &(i32, i32)| r((x as i32 + dx) as usize, (y as i32 + dy) as usize))
                .fold(f32::MIN, f32::max);
            if ring > 0.5 * v + 2.0 * sigma {
                continue;
            }
            cand.push((v, x, y));
        }
    }
    // centroid every candidate, rank by flux (index tie-break keeps it deterministic)
    let mut stars: Vec<(f32, usize, Star)> = Vec::with_capacity(cand.len());
    for (_, x, y) in cand {
        let (mut sw, mut sx, mut sy) = (0f32, 0f32, 0f32);
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let (nx, ny) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                if nx >= w || ny >= h {
                    continue;
                }
                let v = (r(nx, ny) - 0.5 * thr).max(0.0);
                sw += v;
                sx += v * nx as f32;
                sy += v * ny as f32;
            }
        }
        if sw <= 0.0 {
            continue;
        }
        let (cx, cy) = (sx / sw, sy / sw);
        stars.push((sw, y * w + x, Star { x: cx * scale + offset, y: cy * scale + offset, flux: sw }));
    }
    stars.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // drop duplicates: a broad star gives several maxima
    let min_sep = 3.5 * scale;
    let mut out: Vec<Star> = Vec::new();
    for (_, _, s) in stars {
        if out.iter().all(|o| (o.x - s.x).hypot(o.y - s.y) > min_sep) {
            out.push(s);
            if out.len() >= max_stars {
                break;
            }
        }
    }
    out
}
