//! The automatic display stretch of the live stack (a display product: the stack itself stays linear).
//!
//! For a group of values (the luminance for `Natural` and `Mono`, each plane for `Vivid`):
//!   black = the `black_percentile` of the covered pixels, white = the `white_percentile`,
//!   x = clamp((v - black) / (white - black), 0, 1),
//!   xm = the median of x over the covered pixels (floored at 1e-4),
//!   the midtone parameter m is chosen so that the transfer function sends xm to `strength` (the target background level):
//!     MTF(x, m) = (m - 1) x / ((2m - 1) x - m)  and  MTF(xm, m) = t  gives  m = xm (1 - t) / (xm (1 - 2t) + t),
//!   y = MTF(x, m). `strength` near 0.5 is a strong stretch, 0.1 a gentle one; 0.25 is the default.
//! `Natural` uses one set of numbers for all planes (the colour cast of the sky stays, no white balance); `Vivid` uses one set per
//! plane, which also neutralises the background colour; `Mono` shows the mean of the planes. Pixels no frame covered are black.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourMode {
    Natural,
    Vivid,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Eight,
    Sixteen,
}

#[derive(Clone, Copy, Debug)]
pub struct Display {
    /// Percent (0 to 100) of covered pixels that are shown black.
    pub black_percentile: f32,
    pub white_percentile: f32,
    /// Target level (0 to 1, exclusive) of the median after the stretch.
    pub strength: f32,
    pub colour: ColourMode,
    pub depth: Depth,
}

impl Default for Display {
    fn default() -> Self {
        Display { black_percentile: 0.5, white_percentile: 99.95, strength: 0.25, colour: ColourMode::Natural, depth: Depth::Eight }
    }
}

/// A display-ready picture: `channels` (1 or 3) interleaved samples per pixel; `data8` is filled for `Depth::Eight`, `data16` for
/// `Depth::Sixteen`.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data8: Vec<u8>,
    pub data16: Vec<u16>,
}

pub fn mtf(x: f32, m: f32) -> f32 {
    if x <= 0.0 { 0.0 } else if x >= 1.0 { 1.0 } else { (m - 1.0) * x / ((2.0 * m - 1.0) * x - m) }
}

struct Group {
    black: f32,
    scale: f32,
    m: f32,
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((p.clamp(0.0, 100.0) / 100.0) * (sorted.len() - 1) as f32).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn group(values: &[f32], covered: &[u16], d: &Display) -> Group {
    let step = (values.len() / 200_000).max(1);
    let mut s: Vec<f32> = (0..values.len()).step_by(step).filter(|&i| covered[i] > 0 && values[i].is_finite()).map(|i| values[i]).collect();
    s.sort_by(|a, b| a.total_cmp(b));
    let black = percentile(&s, d.black_percentile);
    let mut white = percentile(&s, d.white_percentile);
    if white <= black {
        white = black + 1.0;
    }
    let scale = 1.0 / (white - black);
    let med = ((percentile(&s, 50.0) - black) * scale).clamp(1e-4, 0.999);
    let t = d.strength.clamp(0.01, 0.99);
    let m = (med * (1.0 - t) / (med * (1.0 - 2.0 * t) + t)).clamp(1e-4, 0.9999);
    Group { black, scale, m }
}

/// Stretch `planes` (one or three, each `w * h`) given the per-plane count of frames that covered each pixel.
pub fn stretch(planes: &[&[f32]], counts: &[&[u16]], w: usize, h: usize, d: &Display) -> Picture {
    let n = w * h;
    let mut pic = Picture { width: w, height: h, ..Default::default() };
    if n == 0 || planes.is_empty() {
        return pic;
    }
    let colour = planes.len() == 3 && d.colour != ColourMode::Mono;
    let lum: Vec<f32>;
    let lum_counts: Vec<u16>;
    let (lum_ref, lum_cnt): (&[f32], &[u16]) = if planes.len() == 3 {
        lum = (0..n).map(|i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0).collect();
        lum_counts = (0..n).map(|i| counts[0][i].min(counts[1][i]).min(counts[2][i])).collect();
        (&lum, &lum_counts)
    } else {
        (planes[0], counts[0])
    };
    let channels = if colour { 3 } else { 1 };
    let groups: Vec<Group> = if colour && d.colour == ColourMode::Vivid {
        (0..3).map(|c| group(planes[c], counts[c], d)).collect()
    } else {
        let g = group(lum_ref, lum_cnt, d);
        (0..channels).map(|_| Group { black: g.black, scale: g.scale, m: g.m }).collect()
    };
    let eight = d.depth == Depth::Eight;
    if eight { pic.data8 = vec![0; n * channels]; } else { pic.data16 = vec![0; n * channels]; }
    for i in 0..n {
        for c in 0..channels {
            let (v, cov) = if colour { (planes[c][i], counts[c][i]) } else { (lum_ref[i], lum_cnt[i]) };
            let y = if cov == 0 { 0.0 } else { let g = &groups[c]; mtf(((v - g.black) * g.scale).clamp(0.0, 1.0), g.m) };
            if eight { pic.data8[i * channels + c] = (y * 255.0 + 0.5) as u8; } else { pic.data16[i * channels + c] = (y * 65535.0 + 0.5) as u16; }
        }
    }
    pic.channels = channels;
    pic
}
