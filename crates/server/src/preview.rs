//! JPEG preview encoding on its own thread so it never delays capture.

use skyctl_core::{Frame, PixelFormat};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::watch;

const MAX_WIDTH: u32 = 1280;

/// Software coronagraph for the live view: black out the Sun's disc so the stretch is set by the faint prominences and
/// limb structure around it. Display only; recordings and tracking use the untouched frame.
#[derive(Default)]
pub struct Corona {
    pub enabled: bool,
    /// Mask radius as a fraction of the detected Sun radius (a little over 1 hides the bright limb, which would otherwise set the white point).
    pub scale: f64,
    /// Latest detected Sun (x, y, radius) in frame pixels, set by the engine.
    pub sun: Option<(f64, f64, f64)>,
}
pub type SharedCorona = Arc<std::sync::Mutex<Corona>>;

/// White balance of the colour live view and the colour stills of a one-shot-colour camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Colour {
    /// "off" (sensor colours), "auto" (the bright disc is made neutral) or "manual".
    pub mode: &'static str,
    pub r: f64,
    pub b: f64,
    /// Gains in effect now (auto: measured on the latest frame, smoothed; manual: the sliders).
    pub applied: [f64; 3],
    /// Auto gains saved before a restart and the camera (by name) they were measured with: given back once, to that camera only.
    pub pending: Option<(String, [f64; 3])>,
    /// The gains last written to the settings file.
    pub saved: [f64; 3],
}
impl Default for Colour {
    fn default() -> Self { Colour { mode: "auto", r: 1.0, b: 1.0, applied: [1.0; 3], pending: None, saved: [1.0; 3] } }
}
pub type SharedColour = Arc<std::sync::Mutex<Colour>>;

/// Sets every pixel inside the circle to zero.
pub fn mask_disc(frame: &mut Frame, cx: f64, cy: f64, r: f64) {
    let (w, h) = (frame.width as i64, frame.height as i64);
    let bpp = frame.format.bytes_per_pixel();
    let y0 = ((cy - r).floor() as i64).max(0);
    let y1 = ((cy + r).ceil() as i64).min(h - 1);
    for y in y0..=y1 {
        let dy = y as f64 - cy;
        let half = (r * r - dy * dy).max(0.0).sqrt();
        let x0 = ((cx - half).ceil() as i64).max(0);
        let x1 = ((cx + half).floor() as i64).min(w - 1);
        if x1 < x0 {
            continue;
        }
        let a = (y * w + x0) as usize * bpp;
        let b = (y * w + x1 + 1) as usize * bpp;
        frame.data[a..b].fill(0);
    }
}

/// Who is looking at the picture. With nobody watching (an unattended recording) the engine skips the preview copy,
/// the downscale and the JPEG encode entirely, about a quarter of a Pi core.
#[derive(Default)]
pub struct Demand {
    viewers: std::sync::atomic::AtomicUsize,
    snapshot_until_ms: std::sync::atomic::AtomicU64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Demand {
    pub fn wanted(&self) -> bool {
        self.viewers.load(Ordering::Relaxed) > 0 || now_ms() < self.snapshot_until_ms.load(Ordering::Relaxed)
    }
    /// A one-off still (`/snapshot.jpg`) keeps the preview running for a few seconds.
    pub fn want_snapshot(&self) {
        self.snapshot_until_ms.store(now_ms() + 3000, Ordering::Relaxed);
    }
    /// Counts a live viewer until the returned guard is dropped.
    pub fn viewer(self: &Arc<Self>) -> ViewerGuard {
        self.viewers.fetch_add(1, Ordering::Relaxed);
        ViewerGuard(self.clone())
    }
}

pub struct ViewerGuard(Arc<Demand>);
impl Drop for ViewerGuard {
    fn drop(&mut self) {
        self.0.viewers.fetch_sub(1, Ordering::Relaxed);
    }
}

pub type JpegTx = watch::Sender<Option<Arc<Vec<u8>>>>;

/// Display range (in the frame's own units) that maps to black..white when auto-stretching:
/// the 0.5th and 99.8th percentile, so a few hot pixels or dark corners don't flatten the picture.
/// White point of the peak-based stretch.
const PEAK_QUANTILE: f64 = 0.9999;

fn stretch_range(frame: &Frame, skip_zero: bool) -> (f64, f64) {
    stretch_range_to(frame, skip_zero, 0.998)
}

/// The same with the white point at the `hi_q` quantile. A planet is well under 0.2 % of the frame, so the 99.8th percentile is the sky
/// beside it and the planet would clip to white: for it the white point is the 99.99th (the brightest few samples).
fn stretch_range_to(frame: &Frame, skip_zero: bool, hi_q: f64) -> (f64, f64) {
    let full = frame.format.full_scale();
    let mut hist = vec![0u32; 4096];
    let mut n = 0u64;
    for y in (0..frame.height).step_by(4) {
        for x in (0..frame.width).step_by(4) {
            let v = frame.pixel(x, y);
            if skip_zero && v == 0 {
                continue;
            }
            hist[((v as f64 / (full + 1.0)) * 4096.0) as usize] += 1;
            n += 1;
        }
    }
    let pick = |frac: f64| {
        let target = (n as f64 * frac) as u64;
        let mut acc = 0u64;
        for (i, c) in hist.iter().enumerate() {
            acc += *c as u64;
            if acc >= target {
                return i as f64 / 4096.0 * (full + 1.0);
            }
        }
        full
    };
    let (lo, hi) = (pick(0.005), pick(hi_q));
    if hi - lo < full / 256.0 { (lo, lo + full / 256.0) } else { (lo, hi) }
}

/// The faint-object stretch of the live view (deep sky), on top of the auto-stretch. Display only, one setting for everyone watching like the
/// stretch itself; kept here and not beside the engine's `stretch` flag so the engine does not have to carry it. One server per process.
static FAINT: AtomicBool = AtomicBool::new(false);
pub fn set_faint(on: bool) {
    FAINT.store(on, Ordering::Relaxed);
}
pub fn faint() -> bool {
    FAINT.load(Ordering::Relaxed)
}

/// Where the sky background lands, as a share of white.
const FAINT_SKY: f64 = 0.25;

/// The midtones transfer function: 0 stays 0, 1 stays 1, `m` becomes one half.
fn mtf(m: f64, x: f64) -> f64 {
    if x <= 0.0 { 0.0 } else if x >= 1.0 { 1.0 } else { ((m - 1.0) * x) / ((2.0 * m - 1.0) * x - m) }
}

/// A screen stretch for faint objects (the one astronomy tools use): black just under the sky (its median less 2.8 times its noise), then a
/// curve that puts the sky at a quarter of white, so what is a little above the sky shows and the stars still do not clip flat. The same curve
/// for the three colours (the white balance stays what it was). Returns a table from a frame value to a screen value.
fn faint_lut(frame: &Frame, skip_zero: bool, gains: [f64; 3]) -> Vec<u8> {
    let full = frame.format.full_scale();
    let top = full as usize;
    let mut hist = vec![0u32; top + 1];
    let mut n = 0u64;
    let mut add = |v: f64| {
        if skip_zero && v <= 0.0 {
            return;
        }
        hist[(v.max(0.0) as usize).min(top)] += 1;
        n += 1;
    };
    match frame.bayer {
        // whole 2x2 blocks, so that each colour counts with its own gain
        Some(p) => {
            let blk = p.block();
            for y in (0..frame.height.saturating_sub(1)).step_by(8) {
                for x in (0..frame.width.saturating_sub(1)).step_by(8) {
                    for (k, c) in blk.iter().enumerate() {
                        add(frame.pixel(x + (k as u32 & 1), y + (k as u32 >> 1)) as f64 * gains[*c]);
                    }
                }
            }
        }
        None => {
            for y in (0..frame.height).step_by(4) {
                for x in (0..frame.width).step_by(4) {
                    add(frame.pixel(x, y) as f64);
                }
            }
        }
    }
    let middle = |h: &[u32]| {
        let mut acc = 0u64;
        for (i, c) in h.iter().enumerate() {
            acc += *c as u64;
            if acc * 2 >= n {
                return i;
            }
        }
        h.len() - 1
    };
    let median = middle(&hist);
    let mut dev = vec![0u32; top + 1];
    for (i, c) in hist.iter().enumerate() {
        dev[i.abs_diff(median)] += *c;
    }
    let noise = 1.4826 * middle(&dev) as f64;
    let black = (median as f64 - 2.8 * noise).max(0.0).min(full - 1.0);
    let sky = ((median as f64 - black) / (full - black)).clamp(1e-5, 0.5);
    let m = mtf(FAINT_SKY, sky);
    (0..=top).map(|v| (mtf(m, (v as f64 - black) / (full - black)) * 255.0).round() as u8).collect()
}

/// Colour preview of a raw Bayer frame: each 2x2 block becomes one RGB pixel (the two greens averaged), so there is no
/// interpolation, no colour fringes and the cost is one pass over the pixels. The picture has half the sensor resolution
/// (further reduced to fit the preview width); recordings keep the full raw mosaic.
fn encode_bayer(frame: &Frame, pattern: skyctl_core::BayerPattern, stretch: bool, masked: bool, gains: [f64; 3], hi_q: f64, lut: Option<&[u8]>) -> Option<Vec<u8>> {
    let (bw, bh) = (frame.width as usize / 2, frame.height as usize / 2);
    let f = bw.div_ceil(MAX_WIDTH as usize).max(1);
    let (w, h) = (bw / f, bh / f);
    let (lo, hi) = if stretch { stretch_range_to(frame, masked, hi_q) } else { (0.0, frame.format.full_scale() + 1.0) };
    let lo_i = lo as i64;
    let mul = ((255.0 / (hi - lo).max(1.0)) * 65536.0) as i64;
    let sixteen = frame.format == PixelFormat::Mono16;
    let stride = frame.width as usize;
    let at = |x: usize, y: usize| -> i64 { if sixteen { let i = (y * stride + x) * 2; u16::from_le_bytes([frame.data[i], frame.data[i + 1]]) as i64 } else { frame.data[y * stride + x] as i64 } };
    let map = |v: i64| -> u8 { if let Some(l) = lut { l[(v.max(0) as usize).min(l.len() - 1)] } else if stretch { (((v - lo_i).max(0) * mul) >> 16).min(255) as u8 } else if sixteen { (v >> 8) as u8 } else { v as u8 } };
    let blk = pattern.block();
    let mut rgb = Vec::with_capacity(w * h * 3);
    for by in 0..h {
        for bx in 0..w {
            let (x, y) = (bx * f * 2, by * f * 2);
            let mut sum = [0i64; 3];
            let mut n = [0i64; 3];
            for (k, c) in blk.iter().enumerate() {
                sum[*c] += at(x + (k & 1), y + (k >> 1));
                n[*c] += 1;
            }
            for c in 0..3 {
                rgb.push(map(((sum[c] / n[c].max(1)) as f64 * gains[c]) as i64));
            }
        }
    }
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 75).encode(&rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb).ok()?;
    Some(out)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn encode(frame: &Frame, stretch: bool, masked: bool) -> Option<Vec<u8>> {
    encode_with(frame, stretch, masked, [1.0; 3])
}

/// `gains`: white balance for a colour (Bayer) frame; ignored for mono.
pub fn encode_with(frame: &Frame, stretch: bool, masked: bool, gains: [f64; 3]) -> Option<Vec<u8>> {
    encode_peak(frame, stretch, masked, gains, false)
}

/// `peak`: auto-stretch to the brightest part of the frame (a small bright target) instead of the 99.8th percentile.
pub fn encode_peak(frame: &Frame, stretch: bool, masked: bool, gains: [f64; 3], peak: bool) -> Option<Vec<u8>> {
    encode_tone(frame, stretch, masked, gains, peak, false)
}

/// The same, with the faint-object stretch in place of the auto-stretch when both are on.
pub fn encode_tone(frame: &Frame, stretch: bool, masked: bool, gains: [f64; 3], peak: bool, faint: bool) -> Option<Vec<u8>> {
    let lut = (stretch && faint).then(|| faint_lut(frame, masked, gains));
    let lut = lut.as_deref();
    let hi_q = if peak { PEAK_QUANTILE } else { 0.998 };
    if let Some(p) = frame.bayer {
        return encode_bayer(frame, p, stretch, masked, gains, hi_q, lut);
    }
    let f = frame.width.div_ceil(MAX_WIDTH).max(1) as usize;
    let (w, h) = (frame.width as usize / f, frame.height as usize / f);
    let (lo, hi) = if stretch { stretch_range_to(frame, masked, hi_q) } else { (0.0, frame.format.full_scale() + 1.0) };
    // Fixed point (16.16) multiplier: one integer multiply and shift per output pixel, no floating point in the loop.
    let lo_i = lo as i64;
    let mul = ((255.0 / (hi - lo).max(1.0)) * 65536.0) as i64;
    let stride = frame.width as usize;
    let mut gray = Vec::with_capacity(w * h);
    match frame.format {
        PixelFormat::Mono16 => {
            for y in 0..h {
                let row = &frame.data[y * f * stride * 2..(y * f + 1) * stride * 2];
                if let Some(l) = lut {
                    gray.extend((0..w).map(|x| l[u16::from_le_bytes([row[x * f * 2], row[x * f * 2 + 1]]) as usize]));
                } else if stretch {
                    gray.extend((0..w).map(|x| {
                        let v = u16::from_le_bytes([row[x * f * 2], row[x * f * 2 + 1]]) as i64;
                        (((v - lo_i).max(0) * mul) >> 16).min(255) as u8
                    }));
                } else {
                    // without stretching: the plain high byte (cheap and exact)
                    gray.extend((0..w).map(|x| row[x * f * 2 + 1]));
                }
            }
        }
        PixelFormat::Mono8 => {
            for y in 0..h {
                let row = &frame.data[y * f * stride..(y * f + 1) * stride];
                if let Some(l) = lut {
                    gray.extend((0..w).map(|x| l[row[x * f] as usize]));
                } else if stretch {
                    gray.extend((0..w).map(|x| (((row[x * f] as i64 - lo_i).max(0) * mul) >> 16).min(255) as u8));
                } else {
                    gray.extend((0..w).map(|x| row[x * f]));
                }
            }
        }
    }
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 75).encode(&gray, w as u16, h as u16, jpeg_encoder::ColorType::Luma).ok()?;
    Some(out)
}

/// Returns a sender; frames are dropped (never queued) while the encoder is busy.
pub fn spawn(tx: JpegTx, stretch: Arc<AtomicBool>, peak_stretch: Arc<AtomicBool>, flat: skyctl_capture::SharedFlat, corona: SharedCorona, colour: SharedColour) -> SyncSender<Frame> {
    let (ftx, frx) = sync_channel::<Frame>(1);
    std::thread::Builder::new()
        .name("preview".into())
        .spawn(move || {
            // The picture the viewer sees after a pause (a still, a slow exposure) is kept so that a change of the stretch or the white balance
            // draws it again at once, instead of waiting for the next exposure. Video frames arrive faster than this and are not kept.
            let mut last: Option<Frame> = None;
            let mut last_at = std::time::Instant::now() - std::time::Duration::from_secs(60);
            let mut shown: Option<(bool, bool, bool, &'static str, f64, f64)> = None;
            loop {
                let (mut frame, smooth) = match frx.recv_timeout(std::time::Duration::from_millis(250)) {
                    Ok(f) => {
                        let slow = last_at.elapsed() > std::time::Duration::from_millis(300);
                        last_at = std::time::Instant::now();
                        last = if slow { Some(f.clone()) } else { None };
                        (f, !slow)
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        let now_set = { let c = colour.lock().unwrap(); (stretch.load(Ordering::Relaxed), faint(), peak_stretch.load(Ordering::Relaxed), c.mode, c.r, c.b) };
                        if shown == Some(now_set) { continue; }
                        match last.clone() { Some(f) => (f, false), None => continue }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                };
                // flat-field correction is for display only: recordings stay raw
                let (dark, field) = { let s = flat.lock().unwrap(); (if s.dark_enabled { s.lane_dark.clone().unwrap_or_else(|| s.dark.clone()) } else { None }, if s.enabled { s.field.clone() } else { None }) };
                if let Some(dk) = dark.filter(|d| d.matches(&frame)) {
                    dk.apply(&mut frame);
                }
                if let Some(ff) = field.filter(|ff| ff.matches(&frame)) {
                    ff.apply(&mut frame);
                }
                let mask = { let c = corona.lock().unwrap(); if c.enabled { c.sun.map(|(x, y, r)| (x, y, r * c.scale)) } else { None } };
                if let Some((x, y, r)) = mask {
                    mask_disc(&mut frame, x, y, r);
                }
                // Not forced to stretch: the point of the mask is to judge the exposure, so the picture must keep showing
                // the real brightness unless the viewer chose auto-stretch (which would hide any exposure change).
                let st = stretch.load(Ordering::Relaxed);
                let gains = match frame.bayer {
                    None => [1.0; 3],
                    Some(p) => {
                        let mut c = colour.lock().unwrap();
                        let g = match c.mode {
                            "off" => [1.0; 3],
                            "manual" => [c.r, 1.0, c.b],
                            _ => {
                                // auto: measured on this frame, smoothed so the picture does not flicker
                                // nothing brighter than the sky (cloud, a covered telescope): keep the balance of the last picture that had a target
                                match skyctl_capture::debayer::auto_white_balance_measured(&frame, p) {
                                    None => c.applied,
                                    Some(m) => {
                                        let o = c.applied;
                                        // a picture after a pause (a still, a slow exposure) is not a step of a smooth video: take its own balance
                                        if o == [1.0; 3] || !smooth { m } else { [o[0] * 0.8 + m[0] * 0.2, 1.0, o[2] * 0.8 + m[2] * 0.2] }
                                    }
                                }
                            }
                        };
                        c.applied = g;
                        g
                    }
                };
                let pk = peak_stretch.load(Ordering::Relaxed);
                let ft = faint();
                if let Some(jpg) = encode_tone(&frame, st, mask.is_some(), gains, pk, ft) {
                    tx.send_replace(Some(Arc::new(jpg)));
                }
                shown = { let c = colour.lock().unwrap(); Some((st, ft, pk, c.mode, c.r, c.b)) };
            }
        })
        .expect("spawn preview thread");
    ftx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_planet_does_not_clip_with_the_peak_stretch() {
        // 16-bit: sky 1000, a 25 px planet at 40000 (0.16 % of the frame)
        let (w, h) = (1280u32, 960u32);
        let mut data = vec![0u8; (w * h * 2) as usize];
        for y in 0..h { for x in 0..w {
            let d = ((x as f64 - 640.0).powi(2) + (y as f64 - 480.0).powi(2)).sqrt();
            let v: u16 = if d < 25.0 { 40000 } else { 1000 };
            let i = 2 * (y * w + x) as usize;
            data[i..i + 2].copy_from_slice(&v.to_le_bytes());
        } }
        let f = Frame::new(w, h, skyctl_core::PixelFormat::Mono16, data);
        let (_, hi_std) = stretch_range(&f, false);
        let (_, hi_peak) = stretch_range_to(&f, false, PEAK_QUANTILE);
        assert!(hi_std < 5000.0, "the 99.8th percentile is the sky beside the planet, so the planet saturates: {hi_std}");
        assert!(hi_peak >= 39000.0, "the peak stretch puts white at the planet: {hi_peak}");
    }

    #[test]
    fn the_faint_stretch_puts_the_sky_at_a_quarter_and_lifts_a_faint_object() {
        // 16-bit: a noisy sky around 1000, a nebula 120 ADU above it, one saturated star
        let (w, h) = (128u32, 128u32);
        let mut d = Vec::new();
        for y in 0..h { for x in 0..w {
            let noise = ((x * 7 + y * 13) % 41) as u16;
            let neb = if (48..80).contains(&x) && (48..80).contains(&y) { 120 } else { 0 };
            let v: u16 = if (x, y) == (10, 10) { 65535 } else { 980 + noise + neb };
            d.extend_from_slice(&v.to_le_bytes());
        } }
        let f = Frame::new(w, h, PixelFormat::Mono16, d);
        let l = faint_lut(&f, false, [1.0; 3]);
        assert!((60..=68).contains(&l[1000]), "the sky at a quarter of white: {}", l[1000]);
        assert!(l[1120] > l[1000] + 60, "120 ADU above the sky is plain to see: {} and {}", l[1120], l[1000]);
        assert!(l[900] == 0 && l[65535] == 255);
        assert!(l.windows(2).all(|p| p[0] <= p[1]), "never turns round");
        assert_ne!(encode_tone(&f, true, false, [1.0; 3], false, true), encode_tone(&f, true, false, [1.0; 3], false, false));
        // without the stretch there is no faint stretch either: the picture is the raw one
        assert_eq!(encode_tone(&f, false, false, [1.0; 3], false, true), encode_tone(&f, false, false, [1.0; 3], false, false));
    }

    #[test]
    fn stretch_expands_a_dim_frame() {
        // dim 16-bit frame: sky ~200, "disc" ~2000 (out of 65535): almost black without stretching
        let (w, h) = (64u32, 64u32);
        let mut d = Vec::new();
        for y in 0..h { for x in 0..w {
            let v: u16 = if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) < 400 { 2000 } else { 200 };
            d.extend_from_slice(&v.to_le_bytes());
        } }
        let f = Frame::new(w, h, PixelFormat::Mono16, d);
        let (lo, hi) = stretch_range(&f, false);
        assert!(lo >= 150.0 && lo <= 250.0 && hi >= 1900.0 && hi <= 2100.0, "{lo} {hi}");
        assert!(encode(&f, true, false).is_some() && encode(&f, false, false).is_some());
    }

    /// `cargo test --release -p skyctl-server bench_encode -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_encode() {
        let (w, h) = (1944u32, 1472u32);
        let d: Vec<u8> = (0..w * h).flat_map(|i| (((i % 1000) * 40) as u16).to_le_bytes()).collect();
        let f = Frame::new(w, h, PixelFormat::Mono16, d);
        for stretch in [false, true] {
            let t = std::time::Instant::now();
            for _ in 0..20 { assert!(encode(&f, stretch, false).is_some()); }
            println!("encode stretch={stretch}: {:.1} ms/frame", t.elapsed().as_secs_f64() * 50.0);
        }
        let t = std::time::Instant::now();
        for _ in 0..20 { let _ = f.clone(); }
        println!("clone: {:.1} ms", t.elapsed().as_secs_f64() * 50.0);
    }

    #[test]
    fn coronagraph_masks_the_disc_and_stretches_the_rest() {
        // bright disc (60000) on a faint sky (300) with a faint "prominence" ring (900)
        let (w, h) = (64u32, 64u32);
        let mut d = Vec::new();
        for y in 0..h { for x in 0..w {
            let r2 = (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2);
            let v: u16 = if r2 < 200 { 60000 } else if r2 < 260 { 900 } else { 300 };
            d.extend_from_slice(&v.to_le_bytes());
        } }
        let mut f = Frame::new(w, h, PixelFormat::Mono16, d);
        mask_disc(&mut f, 32.0, 32.0, 14.2);
        assert_eq!(f.pixel(32, 32), 0);
        assert_eq!(f.pixel(0, 0), 300);
        let (lo, hi) = stretch_range(&f, true);
        assert!(hi < 2000.0 && lo >= 250.0, "{lo} {hi}: the disc must not set the white point");
    }

    #[test]
    fn bayer_preview_is_colour_and_orange_for_a_warm_mosaic() {
        use skyctl_core::BayerPattern;
        let (w, h) = (16usize, 8usize);
        let mut d = Vec::new();
        for y in 0..h {
            for x in 0..w {
                // RGGB mosaic of a warm patch: R 60000, G 40000, B 20000
                let v: u16 = match (x & 1, y & 1) { (0, 0) => 60000, (1, 1) => 20000, _ => 40000 };
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut f = Frame::new(w as u32, h as u32, PixelFormat::Mono16, d);
        f.bayer = Some(BayerPattern::Rggb);
        let jpg = encode(&f, false, false).unwrap();
        let img = image_dims(&jpg);
        assert_eq!(img, (8, 4), "half resolution: one RGB pixel per 2x2 block");
        // the same data flagged BGGR must come out blue instead (R and B swapped), so the pattern is honoured
        let mut g = f.clone();
        g.bayer = Some(BayerPattern::Bggr);
        assert_ne!(encode(&g, false, false).unwrap(), jpg);
    }

    fn image_dims(jpg: &[u8]) -> (u16, u16) {
        // SOF0 marker: FF C0, length, precision, height, width
        let i = jpg.windows(2).position(|p| p == [0xFF, 0xC0]).unwrap();
        (u16::from_be_bytes([jpg[i + 7], jpg[i + 8]]), u16::from_be_bytes([jpg[i + 5], jpg[i + 6]]))
    }

    #[test]
    fn a_change_of_stretch_draws_the_last_still_again_without_a_new_exposure() {
        // a dim 16-bit picture: sky ~200, a patch ~2000
        let (w, h) = (64u32, 64u32);
        let mut d = Vec::new();
        for y in 0..h { for x in 0..w { let v: u16 = if (20..40).contains(&x) && (20..40).contains(&y) { 2000 } else { 200 }; d.extend_from_slice(&v.to_le_bytes()); } }
        let frame = Frame::new(w, h, PixelFormat::Mono16, d);
        let (tx, mut rx) = watch::channel(None);
        let stretch = Arc::new(AtomicBool::new(false));
        let ftx = spawn(tx, stretch.clone(), Arc::new(AtomicBool::new(false)), Default::default(), Default::default(), Arc::new(std::sync::Mutex::new(Colour::default())));
        ftx.send(frame).unwrap();
        let wait = |rx: &mut watch::Receiver<Option<Arc<Vec<u8>>>>| {
            for _ in 0..100 { if rx.has_changed().unwrap_or(false) { return rx.borrow_and_update().clone(); } std::thread::sleep(std::time::Duration::from_millis(50)); }
            None
        };
        let plain = wait(&mut rx).expect("the first picture");
        stretch.store(true, Ordering::Relaxed);
        let stretched = wait(&mut rx).expect("the same picture drawn again with the stretch, no new frame sent");
        assert_ne!(*plain, *stretched);
    }
}
