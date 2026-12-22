//! Finding the stars for the plate solver ourselves, for a long focal length.
//!
//! `solve-field` finds stars with `image2xy`, which looks for peaks a few pixels wide. At 6000 mm the stars are 8 to 14 pixels wide (seeing),
//! so what it ranks first, after the real stars, is noise, hot pixels and the sensor's fixed bright spots, all only 1 to 3 pixels wide, and the
//! faint stars that make the difference come after dozens of them (a real test at 6500 mm on the edge of M42: 0 of 23 pictures solved).
//! Here the picture is smoothed to the size of a star, the peaks are found in that, and a peak much narrower than the brightest stars is not a
//! star and is dropped. The list goes to the solver as an `.xyls` file. When the stars are not clearly wider than a hot pixel (a short focal
//! length), nothing is dropped and the solver is left to do it its own way: [`find_stars`] answers None.

use skyctl_core::Frame;

/// A star for the solver: position in FITS pixel numbering (first pixel is 1,1; the first stored row is at the bottom, how `write_fits` writes
/// it), and a brightness to rank by.
#[derive(Clone, Debug, PartialEq)]
pub struct Star {
    pub x: f64,
    pub y: f64,
    pub flux: f64,
}

/// The stars have to be at least this wide (diameter of the area above half the peak, in pixels) for the narrow-source test to be safe: a hot
/// pixel measures 2.5 to 3 after the light smoothing used here.
const MIN_STAR_WIDTH: f64 = 6.0;
/// A source narrower than this fraction of the brightest stars' width is a defect, not a star.
const NARROW_FRACTION: f64 = 0.5;
const SMOOTH_SIGMA: f32 = 2.5;
const THRESHOLD_SIGMA: f32 = 6.0;
const MAX_STARS: usize = 40;

fn pixels(f: &Frame) -> Vec<f32> {
    let n = f.width as usize * f.height as usize;
    if f.format.bytes_per_pixel() == 2 { (0..n).map(|i| u16::from_le_bytes([f.data[2 * i], f.data[2 * i + 1]]) as f32).collect() } else { f.data[..n].iter().map(|&v| v as f32).collect() }
}

/// Gaussian blur, separable, edges repeated.
fn blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (3.0 * sigma).ceil() as isize;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = k.iter().sum();
    let k: Vec<f32> = k.iter().map(|v| v / sum).collect();
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        for x in 0..w {
            let mut s = 0.0;
            for (j, kv) in k.iter().enumerate() { s += kv * row[(x as isize + j as isize - r).clamp(0, w as isize - 1) as usize]; }
            tmp[y * w + x] = s;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for (j, kv) in k.iter().enumerate() {
            let yy = (y as isize + j as isize - r).clamp(0, h as isize - 1) as usize;
            let row = &tmp[yy * w..(yy + 1) * w];
            for x in 0..w { out[y * w + x] += kv * row[x]; }
        }
    }
    out
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() { return 0.0; }
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1
}

/// The sky background: the median of tiles, the grid smoothed by a 3x3 median (a bright star or nebula does not pull a tile), then interpolated.
fn background(img: &[f32], w: usize, h: usize) -> Vec<f32> {
    const T: usize = 48;
    let (gw, gh) = (w.div_ceil(T), h.div_ceil(T));
    let mut grid = vec![0f32; gw * gh];
    for gy in 0..gh {
        for gx in 0..gw {
            let mut v = Vec::with_capacity(T * T / 4);
            for y in (gy * T..((gy + 1) * T).min(h)).step_by(2) { for x in (gx * T..((gx + 1) * T).min(w)).step_by(2) { v.push(img[y * w + x]); } }
            grid[gy * gw + gx] = median(&mut v);
        }
    }
    let mut sm = grid.clone();
    for gy in 0..gh {
        for gx in 0..gw {
            let mut v = Vec::with_capacity(9);
            for dy in -1i32..=1 { for dx in -1i32..=1 {
                let (x, y) = ((gx as i32 + dx).clamp(0, gw as i32 - 1) as usize, (gy as i32 + dy).clamp(0, gh as i32 - 1) as usize);
                v.push(grid[y * gw + x]);
            } }
            sm[gy * gw + gx] = median(&mut v);
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let fy = ((y as f32 + 0.5) / T as f32 - 0.5).clamp(0.0, gh as f32 - 1.0);
        let (y0, ty) = (fy.floor() as usize, fy - fy.floor());
        let y1 = (y0 + 1).min(gh - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) / T as f32 - 0.5).clamp(0.0, gw as f32 - 1.0);
            let (x0, tx) = (fx.floor() as usize, fx - fx.floor());
            let x1 = (x0 + 1).min(gw - 1);
            let top = sm[y0 * gw + x0] * (1.0 - tx) + sm[y0 * gw + x1] * tx;
            let bot = sm[y1 * gw + x0] * (1.0 - tx) + sm[y1 * gw + x1] * tx;
            out[y * w + x] = top * (1.0 - ty) + bot * ty;
        }
    }
    out
}

/// Diameter of the area above half the peak around (x, y), in pixels, of the lightly smoothed picture (4-connected flood fill inside a window).
fn width_at(sm: &[f32], w: usize, h: usize, x: usize, y: usize) -> f64 {
    const R: isize = 20;
    let (x0, y0) = ((x as isize - R).max(0) as usize, (y as isize - R).max(0) as usize);
    let (x1, y1) = ((x as isize + R).min(w as isize - 1) as usize, (y as isize + R).min(h as isize - 1) as usize);
    let mut pk = f32::MIN;
    let (mut px, mut py) = (x, y);
    for yy in y.saturating_sub(2)..=(y + 2).min(h - 1) { for xx in x.saturating_sub(2)..=(x + 2).min(w - 1) { if sm[yy * w + xx] > pk { pk = sm[yy * w + xx]; px = xx; py = yy; } } }
    if pk <= 0.0 { return 0.0; }
    let (ww, hh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut seen = vec![false; ww * hh];
    let mut stack = vec![(px, py)];
    seen[(py - y0) * ww + (px - x0)] = true;
    let mut area = 0usize;
    while let Some((cx, cy)) = stack.pop() {
        area += 1;
        for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (cx as isize + dx, cy as isize + dy);
            if nx < x0 as isize || ny < y0 as isize || nx > x1 as isize || ny > y1 as isize { continue; }
            let (nx, ny) = (nx as usize, ny as usize);
            let i = (ny - y0) * ww + (nx - x0);
            if !seen[i] && sm[ny * w + nx] > 0.5 * pk { seen[i] = true; stack.push((nx, ny)); }
        }
    }
    2.0 * (area as f64 / std::f64::consts::PI).sqrt()
}

/// The stars in a monochrome picture, brightest first, when the stars in it are wide enough for the narrow-source test (see the module notes).
/// None: not applicable (the stars are as narrow as a hot pixel, or fewer than `min_stars` were found): let the solver find its own.
pub fn find_stars(f: &Frame, min_stars: usize) -> Option<Vec<Star>> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w < 64 || h < 64 || f.data.len() < w * h * f.format.bytes_per_pixel() { return None; }
    let img = pixels(f);
    let bg = background(&img, w, h);
    let res: Vec<f32> = img.iter().zip(&bg).map(|(a, b)| a - b).collect();
    let sm = blur(&res, w, h, SMOOTH_SIGMA);
    // noise of the smoothed picture: the median absolute deviation of every 3rd pixel
    let mut sample: Vec<f32> = sm.iter().step_by(3).copied().collect();
    let med = median(&mut sample);
    let mut dev: Vec<f32> = sample.iter().map(|v| (v - med).abs()).collect();
    let sigma = 1.4826 * median(&mut dev);
    if !(sigma > 0.0) { return None; }
    let thr = med + THRESHOLD_SIGMA * sigma;
    // local maxima above the threshold: the largest in a 15 x 15 window (first of equals wins, so a flat top is one peak)
    const R: isize = 7;
    let mut peaks: Vec<(usize, usize, f32)> = Vec::new();
    for y in 8..h - 8 {
        for x in 8..w - 8 {
            let v = sm[y * w + x];
            if v <= thr { continue; }
            let mut is_max = true;
            'win: for dy in -R..=R { for dx in -R..=R {
                if dx == 0 && dy == 0 { continue; }
                let o = sm[(y as isize + dy) as usize * w + (x as isize + dx) as usize];
                if o > v || (o == v && (dy < 0 || (dy == 0 && dx < 0))) { is_max = false; break 'win; }
            } }
            if is_max { peaks.push((x, y, (v - med) / sigma)); }
        }
    }
    peaks.sort_by(|a, b| b.2.total_cmp(&a.2));
    peaks.truncate(400);
    if peaks.len() < min_stars { return None; }
    let light = blur(&res, w, h, 1.0);
    let measured: Vec<(usize, usize, f32, f64)> = peaks.iter().map(|&(x, y, s)| (x, y, s, width_at(&light, w, h, x, y))).collect();
    // how wide the real stars are: the 75th percentile of the widths of the 12 strongest sources (hot spots are the narrow ones among them)
    let mut top: Vec<f64> = measured.iter().take(12).map(|m| m.3).collect();
    top.sort_by(|a, b| a.total_cmp(b));
    let reference = top[(top.len() * 3 / 4).min(top.len() - 1)];
    if reference < MIN_STAR_WIDTH { return None; }
    let keep = NARROW_FRACTION * reference;
    let mut stars = Vec::new();
    for (x, y, snr, width) in measured {
        if width <= keep { continue; }
        // centroid of the positive residual in a 13 x 13 window
        let (mut sx, mut sy, mut sf) = (0f64, 0f64, 0f64);
        for yy in y - 6..=y + 6 { for xx in x - 6..=x + 6 {
            if yy >= h || xx >= w { continue; }
            let v = res[yy * w + xx].max(0.0) as f64;
            sx += v * xx as f64; sy += v * yy as f64; sf += v;
        } }
        if sf <= 0.0 { continue; }
        stars.push((snr, Star { x: sx / sf + 1.0, y: h as f64 - sy / sf, flux: sf }));
        if stars.len() >= MAX_STARS { break; }
    }
    if stars.len() < min_stars { return None; }
    Some(stars.into_iter().map(|(_, s)| s).collect())
}

/// The brightest spots of a picture that are more than one pixel (a hot pixel is not), brightest first, in the same pixel numbering as `find_stars`: a
/// way to find A star to draw on when the stars are too narrow for `find_stars`' own test (a well focused picture at a short focal length). Not for the
/// solver: it only needs a bright, extended spot that stays where the star is. At most 8; none when the picture is flat.
pub fn bright_spots(f: &Frame) -> Vec<Star> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w < 64 || h < 64 || f.data.len() < w * h * f.format.bytes_per_pixel() { return Vec::new(); }
    let img = pixels(f);
    let bg = background(&img, w, h);
    let res: Vec<f32> = img.iter().zip(&bg).map(|(a, b)| a - b).collect();
    let sm = blur(&res, w, h, 1.2);
    let mut sample: Vec<f32> = sm.iter().step_by(3).copied().collect();
    let med = median(&mut sample);
    let mut dev: Vec<f32> = sample.iter().map(|v| (v - med).abs()).collect();
    let mut sigma = 1.4826 * median(&mut dev);
    // a picture without noise (the simulator's): the threshold is a fraction of the brightest spot
    if !(sigma > 0.0) { sigma = 0.02 * sm.iter().cloned().fold(0.0f32, f32::max); }
    if !(sigma > 0.0) { return Vec::new(); }
    let thr = med + 8.0 * sigma;
    const R: isize = 5;
    let mut peaks: Vec<(usize, usize, f32)> = Vec::new();
    for y in 8..h - 8 {
        for x in 8..w - 8 {
            let v = sm[y * w + x];
            if v <= thr { continue; }
            let mut is_max = true;
            'win: for dy in -R..=R { for dx in -R..=R {
                if dx == 0 && dy == 0 { continue; }
                let o = sm[(y as isize + dy) as usize * w + (x as isize + dx) as usize];
                if o > v || (o == v && (dy < 0 || (dy == 0 && dx < 0))) { is_max = false; break 'win; }
            } }
            // a star spreads over its neighbours; a hot pixel does not
            let ring: f32 = [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dy)| res[(y as isize + dy) as usize * w + (x as isize + dx) as usize]).sum::<f32>() / 4.0;
            if is_max && ring >= 0.25 * res[y * w + x] { peaks.push((x, y, v)); }
        }
    }
    peaks.sort_by(|a, b| b.2.total_cmp(&a.2));
    peaks.truncate(8);
    peaks.into_iter().map(|(x, y, _)| {
        let (mut sx, mut sy, mut sf) = (0f64, 0f64, 0f64);
        for yy in y - 4..=y + 4 { for xx in x - 4..=x + 4 {
            let v = res[yy * w + xx].max(0.0) as f64;
            sx += v * xx as f64; sy += v * yy as f64; sf += v;
        } }
        Star { x: sx / sf.max(1e-9) + 1.0, y: h as f64 - sy / sf.max(1e-9), flux: sf }
    }).collect()
}

/// The stars as the `.xyls` file `solve-field` reads in place of a picture: a FITS file with a binary table of X, Y and FLUX (doubles) whose header
/// carries the picture's size.
pub fn xyls_bytes(stars: &[Star], width: u32, height: u32) -> Vec<u8> {
    fn card(s: &str) -> Vec<u8> { let mut c = s.as_bytes().to_vec(); c.resize(80, b' '); c }
    fn header(cards: &[String]) -> Vec<u8> {
        let mut h: Vec<u8> = cards.iter().flat_map(|c| card(c)).collect();
        h.extend(card("END"));
        h.resize(h.len().div_ceil(2880) * 2880, b' ');
        h
    }
    let mut out = header(&["SIMPLE  =                    T".into(), "BITPIX  =                    8".into(), "NAXIS   =                    0".into(), "EXTEND  =                    T".into()]);
    out.extend(header(&[
        "XTENSION= 'BINTABLE'".into(), "BITPIX  =                    8".into(), "NAXIS   =                    2".into(), "NAXIS1  =                   24".into(),
        format!("NAXIS2  = {:>20}", stars.len()), "PCOUNT  =                    0".into(), "GCOUNT  =                    1".into(), "TFIELDS =                    3".into(),
        "TTYPE1  = 'X       '".into(), "TFORM1  = '1D      '".into(), "TTYPE2  = 'Y       '".into(), "TFORM2  = '1D      '".into(), "TTYPE3  = 'FLUX    '".into(), "TFORM3  = '1D      '".into(),
        format!("IMAGEW  = {width:>20}"), format!("IMAGEH  = {height:>20}"),
    ]));
    let mut data: Vec<u8> = stars.iter().flat_map(|s| [s.x, s.y, s.flux]).flat_map(|v| v.to_be_bytes()).collect();
    data.resize(data.len().div_ceil(2880) * 2880, 0);
    out.extend(data);
    out
}

/// A picture with Gaussian stars (sigma 4 pixels, about 9 wide), noise, and a few hot pixels and tiny spots brighter than most of the stars.
#[cfg(test)]
pub(crate) fn test_sky(stars: &[(f64, f64, f64)], defects: &[(usize, usize)], w: usize, h: usize) -> Frame {
    use skyctl_core::PixelFormat;
    let mut seed = 12345u64;
    let mut rnd = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5 };
    let mut v = vec![0f64; w * h];
    for i in 0..w * h { v[i] = 1000.0 + 6.0 * (rnd() + rnd() + rnd() + rnd()); }
    for &(sx, sy, a) in stars {
        for y in (sy as isize - 20).max(0) as usize..(sy as usize + 21).min(h) { for x in (sx as isize - 20).max(0) as usize..(sx as usize + 21).min(w) {
            v[y * w + x] += a * (-(((x as f64 - sx).powi(2) + (y as f64 - sy).powi(2)) / (2.0 * 16.0))).exp();
        } }
    }
    for &(x, y) in defects { v[y * w + x] += 4000.0; v[y * w + x + 1] += 1500.0; v[(y + 1) * w + x] += 1500.0; }
    Frame::new(w as u32, h as u32, PixelFormat::Mono16, v.iter().flat_map(|a| (a.round().clamp(0.0, 65535.0) as u16).to_le_bytes()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_core::PixelFormat;
    use super::test_sky as sky;

    #[test]
    fn stars_are_found_and_hot_spots_are_not() {
        let stars = [(100.0, 120.0, 3000.0), (300.5, 80.0, 1500.0), (220.0, 260.0, 400.0), (60.0, 250.0, 300.0), (340.0, 300.0, 250.0), (180.0, 40.0, 220.0), (350.0, 180.0, 200.0), (120.0, 330.0, 180.0)];
        let defects = [(150usize, 150usize), (250, 200), (50, 60), (310, 340)];
        let f = sky(&stars, &defects, 400, 380);
        let found = find_stars(&f, 6).expect("wide stars: the test applies");
        assert!(found.len() >= 8 && found.len() <= 10, "{} stars", found.len());
        // a hot spot is not among them, and every real star is, to a fraction of a pixel (FITS numbering: x + 1, y from the bottom)
        for &(dx, dy) in &defects { assert!(!found.iter().any(|s| (s.x - (dx as f64 + 1.0)).abs() < 3.0 && (s.y - (380.0 - dy as f64)).abs() < 3.0), "defect at {dx},{dy} listed"); }
        for &(sx, sy, _) in &stars {
            let s = found.iter().find(|s| (s.x - (sx + 1.0)).abs() < 1.0 && (s.y - (380.0 - sy)).abs() < 1.0).unwrap_or_else(|| panic!("star {sx},{sy} missing"));
            assert!((s.x - (sx + 1.0)).abs() < 0.3 && (s.y - (380.0 - sy)).abs() < 0.3, "{s:?} for {sx},{sy}");
        }
        // brightest first
        assert!((found[0].x - 101.0).abs() < 0.5 && found[0].flux > found[1].flux);
    }

    #[test]
    fn sharp_stars_are_left_to_the_solver() {
        // stars one pixel wide are no wider than a hot pixel: the narrow-source test would throw them away
        let mut f = sky(&[], &[], 300, 300);
        for (x, y) in [(50usize, 60usize), (120, 200), (220, 90), (80, 250), (260, 240), (150, 40), (30, 150)] {
            let i = (y * 300 + x) * 2;
            f.data[i..i + 2].copy_from_slice(&6000u16.to_le_bytes());
        }
        assert!(find_stars(&f, 6).is_none());
        // an empty sky and a tiny picture
        assert!(find_stars(&sky(&[], &[], 300, 300), 6).is_none());
        assert!(find_stars(&Frame::new(10, 10, PixelFormat::Mono16, vec![0; 200]), 6).is_none());
    }

    #[test]
    fn the_star_table_is_a_fits_file_the_solver_reads() {
        let b = xyls_bytes(&[Star { x: 10.5, y: 20.25, flux: 1e6 }, Star { x: 1.0, y: 2.0, flux: 5.0 }], 1504, 1504);
        assert_eq!(b.len() % 2880, 0);
        assert_eq!(b.len(), 3 * 2880);
        let text = String::from_utf8_lossy(&b[2880..5760]);
        assert!(text.starts_with("XTENSION= 'BINTABLE'") && text.contains("NAXIS2  =                    2") && text.contains("IMAGEW  =                 1504") && text.contains("TTYPE1  = 'X       '"));
        for i in 0..2880 / 80 { assert_eq!(text.as_bytes()[i * 80..(i + 1) * 80].len(), 80); }
        let d = &b[5760..];
        let v: Vec<f64> = d[..48].chunks(8).map(|c| f64::from_be_bytes(c.try_into().unwrap())).collect();
        assert_eq!(v, vec![10.5, 20.25, 1e6, 1.0, 2.0, 5.0]);
    }

    #[test]
    fn bright_spots_finds_the_narrow_stars_and_not_a_hot_pixel() {
        // the simulator's well focused stars (sigma 1.8) are narrower than `find_stars` takes: this finds them, and a hot pixel is not one
        let mut f = skyctl_camera::simulator::star_field_frame(0.0);
        let (w, h) = (f.width as usize, f.height as usize);
        assert!(find_stars(&f, 1).is_none());
        let spots = bright_spots(&f);
        assert!(!spots.is_empty(), "no spots in {w} x {h}");
        // a hot pixel far brighter than any star
        let i = (h / 2 * w + w / 2) * 2;
        f.data[i] = 0xff; f.data[i + 1] = 0xff;
        for s in bright_spots(&f) { assert!((s.x - (w / 2) as f64 - 1.0).abs() > 3.0 || (s.y - (h - h / 2) as f64).abs() > 3.0, "{s:?}"); }
    }
}
