//! The stacking pipeline for one recording: align every frame, rank them by how much real detail they carry, keep the best,
//! average.
//!
//! Ranking by the Laplacian variance of a single frame mostly ranks noise (the granulation and chromospheric texture are low
//! contrast), so the default score compares each aligned frame's high-pass detail with that of the recording's own mean: noise
//! does not correlate with it, real detail and seeing blur do.

use crate::align::{accumulate_shifted, Aligner};
use crate::calib::Calibration;
use crate::image::{bin, mask_f32, sharpness_masked, valid_mask, Img};
use crate::multipoint::{add_box, box_level, build_grid, hann_window, LocalAligner, Patch};
use crate::ser::Ser;
use crate::source::FrameSource;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    /// Correlation of the aligned frame's detail with the recording's mean (default).
    Reference,
    /// Laplacian variance of the single frame (noise sensitive; for comparison).
    Laplacian,
    /// File order: the first frames (for comparison).
    Order,
    /// The worst frames by the reference score (for comparison and tests).
    Worst,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Fraction of the frames to keep, the best first (0 to 1).
    pub keep: f64,
    pub align: bool,
    pub threads: usize,
    /// Binning of the images used for ranking and alignment.
    pub bin: usize,
    /// 0 = plain cross-correlation, 1 = full phase correlation.
    pub whiten: f32,
    /// Pixels (after binning) to stay away from a masked area's edge.
    pub erode: usize,
    pub rank: Rank,
    /// RAM for the binned frames, so the passes over the recording do not read it again (MB).
    pub cache_mb: usize,
    /// Shift by whole pixels only: no resampling blur, at most half a pixel of misalignment.
    pub integer_shifts: bool,
    /// Sigma clipping of the mean: pixels further than this many standard deviations from the mean of the kept frames are left
    /// out (0 = off).
    pub clip: f32,
    /// Fraction of the frames whose aligned mean is the reference of the second alignment pass (0 = one pass only).
    pub refine: f64,
    /// Multi-point alignment (needs `align`): a shift and a frame selection per alignment point.
    pub multipoint: bool,
    /// Half-width of an alignment point's box, in binned pixels (the grid pitch is 1.5 times this).
    pub ap_half: usize,
    /// How far (binned pixels) a point may move from the global shift.
    pub search: usize,
    /// Fraction of the frames (the best by global score) whose points are measured.
    pub register: f64,
    /// A point needs this fraction of the 90th-percentile detail of all points.
    pub min_structure: f64,
    /// Draw a black disc over the Sun in stacks whose recording carries disc positions (prominence lanes), after stacking.
    pub disc_mask: bool,
    /// Size of that black disc as a multiple of the disc's radius.
    pub disc_scale: f64,
    /// Multi-point: bring every box to the light the kept frames had at that place, so that frames of changing, uneven light (a shadow edge
    /// crossing the picture) do not make a patchwork of tiles of different brightness (ADR 0036, amendment of 2026-12-11).
    pub level_match: bool,
    /// Only rank: read, align and score every frame (the same passes, the same numbers), then return a `Stacked` with no picture. For the seeing
    /// summary of a recording that was never stacked (`seeing::summarise`, ADR 0050).
    pub rank_only: bool,
}

impl Default for Options {
    fn default() -> Self { Options { keep: 0.25, align: true, threads: 2, bin: 2, whiten: 0.7, erode: 8, rank: Rank::Reference, cache_mb: 1024, integer_shifts: false, clip: 0.0, refine: 0.10, multipoint: true, ap_half: 24, search: 14, register: 0.5, min_structure: 0.05, disc_mask: true, disc_scale: 1.0, level_match: true, rank_only: false } }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub frames: usize,
    pub kept: usize,
    /// The ranking score of every frame, in file order (higher is better).
    pub score: Vec<f64>,
    /// Indices of the frames kept, best first.
    pub kept_frames: Vec<usize>,
    /// Shift of each frame from the reference frame, in full-resolution pixels: (frame, dx, dy), kept frames only.
    pub shifts: Vec<(usize, f64, f64)>,
    pub shift_rms_px: f64,
    /// How far the second alignment pass moved the frames from the first (full-resolution pixels, rms): small means the alignment had converged.
    pub refine_change_px: f64,
    /// Pixel values left out by sigma clipping, as a fraction of all.
    pub clipped_fraction: f64,
    /// Detail the two halves of the stack have in common (noise cancels): the quality measure to compare stacks with.
    pub signal: f64,
    /// The same measure for the global-shift stack, when multi-point alignment ran.
    pub signal_global: f64,
    /// Alignment points used (0 = global alignment only) and how far their shifts differ from the global one (full-resolution px, rms).
    pub aps: usize,
    pub local_shift_rms_px: f64,
    pub multipoint_seconds: f64,
    /// Seconds spent in each phase of the pipeline, in order.
    pub phases: Vec<(String, f64)>,
    pub first_timestamp: Option<f64>,
    /// The last frame's time stamp, and whether the stamps are exposure starts (see `FrameSource::stamps_are_exposure_start`).
    pub last_timestamp: Option<f64>,
    pub stamps_are_exposure_start: bool,
    pub rank_seconds: f64,
    pub stack_seconds: f64,
    pub flat_applied: bool,
    pub dark_applied: bool,
    /// The flat had its own dark (taken at the flat's exposure) taken off before it was normalised.
    pub flat_dark_applied: bool,
    /// The kept frames' median brightness over the 90th percentile of all the frames' brightness (1 = the kept frames had the burst's best light).
    pub kept_brightness_rel: f64,
    /// Multi-point only: how uneven the light of the boxes of the finished stack still is, the spread (95th minus 5th percentile) over the
    /// alignment points of the mean light of their chosen frames, relative to the kept frames' light at that place (0 = every tile has the
    /// light of its surroundings; 0.05 = tiles differ by 5 %, which shows as a patchwork). After the level matching, when it is on.
    pub quilt: Option<f64>,
    /// The same spread as it would have been without the level matching.
    pub quilt_raw: Option<f64>,
    /// Multi-point only: the step in light across the outline of the gridded area, finished picture against the global stack (fraction; 0.01 = 1 %).
    pub border: Option<f64>,
    /// Multi-point only: the amplitude of the pattern at the grid's pitch in the finished picture against the global stack (fraction).
    pub grid: Option<f64>,
    /// The colour-filter pattern of a colour (mosaic) recording: the stack has three planes (ADR 0041).
    pub bayer: Option<String>,
    /// How good the seeing was in this burst (ADR 0050): the summary of the ranking scores and of the wobble between frames.
    pub seeing: Option<crate::seeing::Seeing>,
}

/// A box whose light differs from the kept frames' by less than this share is left as it is.
const LEVEL_DEADBAND: f32 = 0.005;

/// The red, green and blue planes of a colour stack (not white balanced), each `width x height`.
pub struct ColourPlanes {
    pub bayer: crate::colour::Bayer,
    pub planes: [Vec<f32>; 3],
}

pub struct Stacked {
    pub width: usize,
    pub height: usize,
    /// The picture of a mono stack; of a colour stack its luminance, (R + 2 G + B) / 4, which ranking, the disc, the measures and the
    /// grade use.
    pub data: Vec<f32>,
    /// The three planes of a colour stack.
    pub colour: Option<ColourPlanes>,
    pub report: Report,
    /// Where the Sun's disc is in this stack, when the recording carried its positions (see `disc`).
    pub disc: Option<crate::disc::DiscInfo>,
    /// What the stack measured (see `measure`), made by `ensure_measure` after the disc is drawn.
    pub measure: Option<crate::measure::Measure>,
}

impl Stacked {
    /// Measures the stack once (after a black disc is drawn over the Sun, if it is): the numbers go into the FITS header and the manifest.
    pub fn ensure_measure(&mut self) {
        if self.measure.is_none() {
            let masked = self.disc.as_ref().map_or(false, |d| d.masked);
            self.measure = crate::measure::measure(self.width, self.height, &self.data, Some(self.report.kept_brightness_rel).filter(|k| *k > 0.0), masked)
                .map(|m| crate::measure::Measure { quilt: self.report.quilt, quilt_raw: self.report.quilt_raw, border: self.report.border, grid: self.report.grid, ..m });
        }
    }
}

fn run_parallel<T: Send>(n: usize, threads: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let out = Mutex::new((0..n).map(|_| None).collect::<Vec<Option<T>>>());
    std::thread::scope(|s| {
        for _ in 0..threads.max(1).min(n.max(1)) {
            s.spawn(|| {
                let mut pace = crate::priority::Pacer::new();
                loop {
                pace.tick(); // the recorder may have asked the stacker to give way (guiding frames were late)
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let r = work(i);
                out.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|o| o.unwrap()).collect()
}

fn laplacian(img: &[f32], w: usize, h: usize, valid: &[bool]) -> Vec<f32> {
    let mut l = vec![0f32; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if valid[i] {
                l[i] = 4.0 * img[i] - img[i - 1] - img[i + 1] - img[i - w] - img[i + w];
            }
        }
    }
    l
}

/// Detail two images have in common, per squared mean brightness.
fn common_detail(a: &[f32], b: &[f32], w: usize, h: usize, valid: &[bool]) -> f64 {
    let (la, lb) = (laplacian(a, w, h, valid), laplacian(b, w, h, valid));
    let (mut s, mut n, mut m) = (0.0f64, 0usize, 0.0f64);
    for i in 0..w * h {
        if valid[i] {
            s += la[i] as f64 * lb[i] as f64;
            m += (a[i] + b[i]) as f64 * 0.5;
            n += 1;
        }
    }
    if n == 0 || m <= 0.0 { return 0.0; }
    let mean = m / n as f64;
    s / n as f64 / (mean * mean)
}

/// Stack one SER recording (with its `_partN` files).
pub fn stack_ser(path: &Path, opts: &Options, cal: &Calibration) -> Result<Stacked, String> {
    let ser = Ser::open(path).map_err(|e| e.to_string())?;
    let result = stack_frames(&ser, opts, cal);
    ser.release();
    result
}

/// Stack any source of frames: a SER file, frames in memory, a burst in the shared frame ring. The computation is the same whatever the
/// source; a source that can lose its frames (the ring) makes the job fail with an error saying so.
pub fn stack_frames(src: &dyn FrameSource, opts: &Options, cal: &Calibration) -> Result<Stacked, String> {
    let (w, h, n) = (src.width(), src.height(), src.frames());
    if n == 0 {
        return Err(format!("{}: no frames", src.describe()));
    }
    // a colour recording is a mosaic: calibrated as one, ranked and aligned on its 2x2 block means, stacked plane by plane (ADR 0041)
    let bayer = src.bayer();
    if bayer.is_some() && (w % 2 != 0 || h % 2 != 0) {
        return Err(format!("{}: a colour recording must have an even width and height, this one is {w}x{h}", src.describe()));
    }
    let cal_mosaic;
    let cal = if bayer.is_some() {
        cal_mosaic = cal.for_mosaic();
        &cal_mosaic
    } else {
        cal
    };
    if let Some(d) = cal.dark.as_ref().or(cal.flat.as_ref()) {
        if d.len() != w * h {
            return Err(format!("the calibration frames are {}x{} but the recording is {w}x{h}", cal.width, cal.height));
        }
    }
    if memory_needed(w, h) > STACK_MEMORY_LIMIT {
        return Err(format!(
            "{}: frames of {w} x {h} ({:.0} MP) need about {} MB to stack, more than the stacker may use ({} MB): record with 2x2 binning or a region, or stack the raw recording with another program",
            src.describe(),
            w as f64 * h as f64 / 1e6,
            memory_needed(w, h) / 1_000_000,
            STACK_MEMORY_LIMIT / 1_000_000
        ));
    }
    let t0 = Instant::now();
    let trace = std::env::var_os("RF_STACK_TRACE").is_some();
    let phase_log = std::cell::RefCell::new(Vec::<(String, f64)>::new());
    let lap_t = |what: &str, since: &mut Instant| {
        phase_log.borrow_mut().push((what.to_string(), (since.elapsed().as_secs_f64() * 1000.0).round() / 1000.0));
        if trace {
            eprintln!("  {what}: {:.2} s", since.elapsed().as_secs_f64());
        }
        *since = Instant::now();
    };
    let mut tp = Instant::now();
    // the binned pictures of a mosaic are made of whole 2x2 blocks: an even binning, at least 2
    let b = if bayer.is_some() { let b = opts.bin.max(2); b + b % 2 } else { opts.bin.max(1) };
    let (bw, bh) = (w / b, h / b);

    // which pixels carry signal: from a handful of raw frames spread over the recording (a coronagraph mask is exactly black)
    let probe: Vec<usize> = (0..n.min(6)).map(|k| k * n / n.min(6)).collect();
    let mut mean = vec![0f32; w * h];
    for &i in &probe {
        for (m, v) in mean.iter_mut().zip(src.read_frame(i)?.iter()) {
            *m += *v as f32 / probe.len() as f32;
        }
    }
    let valid = valid_mask(&bin(&mean, w, h, b), 2.0, opts.erode);
    let eval_valid = valid_mask(&bin(&mean, w, h, 2), 2.0, opts.erode); // where the quality of the stack is measured
    drop(mean);
    let valid_f = mask_f32(&valid);
    let binned_of = |i: usize| -> Result<Img, String> {
        let raw = src.read_frame(i)?;
        Ok(cal.bin_calibrated(&raw, w, h, b))
    };

    // pass A: read every frame once, bin it, keep it in RAM when it fits, and take the Laplacian score
    let cache_ok = n * bw * bh * 4 <= opts.cache_mb * 1_000_000;
    let a = run_parallel(n, opts.threads, |i| {
        let img = binned_of(i)?;
        let sh = sharpness_masked(&img, &valid_f);
        Ok::<_, String>((sh, if cache_ok { Some(img) } else { None }))
    });
    let mut lap = vec![0f64; n];
    let mut cache: Vec<Option<Img>> = Vec::with_capacity(n);
    for (i, r) in a.into_iter().enumerate() {
        let (sh, img) = r.map_err(|e| format!("frame {i}: {e}"))?;
        lap[i] = sh;
        cache.push(img);
    }
    lap_t("read, bin, score every frame (pass A)", &mut tp);
    let get = |i: usize| -> Result<Img, String> { match &cache[i] { Some(img) => Ok(img.clone()), None => binned_of(i) } };
    let ref0 = (0..n).max_by(|&x, &y| lap[x].partial_cmp(&lap[y]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);

    // With multi-point alignment the global shift only has to land within the points' search range, so it is found on 4x4-binned images
    // (four times less to transform) and not refined; the points do the fine work.
    let fast = opts.multipoint && opts.align && opts.clip == 0.0 && n >= 8;
    let (b4w, b4h) = (bw / 2, bh / 2);
    let valid4: Vec<bool> = (0..b4w * b4h).map(|i| { let (x, y) = (i % b4w * 2, i / b4w * 2); valid[y * bw + x] && valid[y * bw + x + 1] && valid[(y + 1) * bw + x] && valid[(y + 1) * bw + x + 1] }).collect();
    // alignment against a reference, then scoring against the aligned mean: shifts (binned pixels), score, brightness, aligned mean
    let aligner0 = Aligner::new(bw, bh, &valid, opts.whiten);
    let whole = |v: f64| if opts.integer_shifts { (v * b as f64).round() / b as f64 } else { v };
    let align_and_score = |reference: &crate::align::Prepared| -> Result<(Vec<(f64, f64)>, Vec<f64>, Vec<f64>, f64), String> {
        let b_out = run_parallel(n, opts.threads, |i| {
            let img = get(i)?;
            let (dx, dy) = if !opts.align {
                (0.0, 0.0)
            } else if fast {
                let al = Aligner::new(b4w, b4h, &valid4, opts.whiten);
                let (a, c) = al.shift(reference, &al.prepare(&bin(&img.d, bw, bh, 2)));
                (a * 2.0, c * 2.0)
            } else {
                let al = Aligner::new(bw, bh, &valid, opts.whiten);
                al.shift(reference, &al.prepare(&img))
            };
            Ok::<_, String>((whole(dx), whole(dy)))
        });
        let mut shifts = Vec::with_capacity(n);
        for (i, r) in b_out.into_iter().enumerate() {
            shifts.push(r.map_err(|e| format!("frame {i}: {e}"))?);
        }
        let mut mean_b = vec![0f32; bw * bh];
        {
            for i in 0..n {
                accumulate_shifted(&mut mean_b, &get(i)?.d, bw, bh, shifts[i].0, shifts[i].1);
            }
        }
        for v in &mut mean_b {
            *v /= n as f32;
        }
        let lm = crate::simd::laplacian_masked(&mean_b, &valid_f, bw, bh);
        let var_m: f64 = crate::simd::masked_dot_and_sum(&lm, &lm, &valid_f).0.max(1e-30);
        let nvalid = valid.iter().filter(|&&v| v).count().max(1) as f64;
        let c_out = run_parallel(n, opts.threads, |i| {
            let img = get(i)?;
            let mut al = vec![0f32; bw * bh];
            accumulate_shifted(&mut al, &img.d, bw, bh, shifts[i].0, shifts[i].1);
            let l = crate::simd::laplacian_masked(&al, &valid_f, bw, bh);
            let cov = crate::simd::masked_dot_and_sum(&l, &lm, &valid_f).0;
            let mean_v = crate::simd::masked_dot_and_sum(&al, &valid_f, &valid_f).0 / nvalid; // sum of al * mask * mask = sum of al * mask
            Ok::<_, String>((if mean_v > 0.0 { cov / var_m / mean_v } else { 0.0 }, mean_v)) // per unit brightness: dimmer frames are not penalised
        });
        let (mut score, mut bright) = (vec![0f64; n], vec![0f64; n]);
        for (i, r) in c_out.into_iter().enumerate() {
            (score[i], bright[i]) = r.map_err(|e| format!("frame {i}: {e}"))?;
        }
        // what turns the score into a number two bursts compare on (seeing.rs): the length of the mean's Laplacian over the valid pixels
        Ok((shifts, score, bright, var_m.sqrt() / nvalid))
    };
    let by = |v: &Vec<f64>, o: &mut Vec<usize>| o.sort_by(|&x, &y| v[y].partial_cmp(&v[x]).unwrap_or(std::cmp::Ordering::Equal));

    // pass 1 against the sharpest single frame; pass 2 against the aligned mean of the best few (they agree with each other,
    // so the reference carries less noise and less of one frame's seeing)
    let reference = {
        let img = get(ref0)?;
        if fast {
            Aligner::new(b4w, b4h, &valid4, opts.whiten).prepare(&bin(&img.d, bw, bh, 2))
        } else {
            aligner0.prepare(&img)
        }
    };
    let (mut shifts_b, mut score, mut bright, mut detail_scale) = align_and_score(&reference)?;
    lap_t("align and score against the best frame", &mut tp);
    let mut refine_change = 0.0;
    if opts.refine > 0.0 && opts.align && n >= 8 && !fast {
        let mut ord: Vec<usize> = (0..n).collect();
        by(&score, &mut ord);
        let top = ((n as f64 * opts.refine).round() as usize).clamp(3, n);
        let mut mean_top = vec![0f32; bw * bh];
        {
            for &i in &ord[..top] {
                accumulate_shifted(&mut mean_top, &get(i)?.d, bw, bh, shifts_b[i].0, shifts_b[i].1);
            }
        }
        for v in &mut mean_top {
            *v /= top as f32;
        }
        let reference2 = aligner0.prepare(&Img { w: bw, h: bh, d: mean_top });
        let (shifts2, score2, bright2, scale2) = align_and_score(&reference2)?;
        refine_change = (shifts_b.iter().zip(&shifts2).map(|(a, c)| (a.0 - c.0).powi(2) + (a.1 - c.1).powi(2)).sum::<f64>() / n as f64).sqrt() * b as f64;
        (shifts_b, score, bright, detail_scale) = (shifts2, score2, bright2, scale2);
        lap_t("align and score again against the refined reference", &mut tp);
    }
    let mut order: Vec<usize> = (0..n).collect();
    match opts.rank {
        Rank::Reference => by(&score, &mut order),
        Rank::Laplacian => by(&lap, &mut order),
        Rank::Order => {}
        Rank::Worst => {
            by(&score, &mut order);
            order.reverse();
        }
    }
    let kept_n = ((n as f64 * opts.keep).round() as usize).clamp(1, n);
    let kept: Vec<usize> = order[..kept_n].to_vec();
    let rank_seconds = t0.elapsed().as_secs_f64();
    // the seeing of the burst, from what ranking found (no frame is read again): detail per frame and the wobble of the shifts
    let seeing = {
        let detail: Vec<f64> = score.iter().map(|s| s * detail_scale).collect();
        let px: Vec<(f64, f64)> = shifts_b.iter().map(|s| (s.0 * b as f64, s.1 * b as f64)).collect();
        crate::seeing::summarise(&detail, if opts.align { Some(&px) } else { None })
    };
    if opts.rank_only {
        let report = Report { frames: n, kept: kept_n, score, kept_frames: kept, rank_seconds, phases: phase_log.into_inner(), first_timestamp: src.first_timestamp(), last_timestamp: src.last_timestamp(), stamps_are_exposure_start: src.stamps_are_exposure_start(), bayer: bayer.map(|b| b.name().to_string()), seeing, ..Report::default() };
        return Ok(Stacked { width: w, height: h, data: Vec::new(), colour: None, report, disc: None, measure: None });
    }

    // brightness of every kept frame brought to the median one (light changes during a burst)
    let target = {
        let mut v: Vec<f64> = kept.iter().map(|&i| bright[i]).collect();
        v.sort_by(|a, c| a.partial_cmp(c).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    let scale = |i: usize| if bright[i] > 0.0 { (target / bright[i]).clamp(0.5, 2.0) as f32 } else { 1.0 };

    // pass D: the kept frames at full resolution, shifted onto the reference, into two accumulators (even and odd ranks) so
    // the quality of the stack can be measured without noise
    let t1 = Instant::now();
    // a frame that cannot be read (a ring frame overwritten, a truncated file) fails the whole job at the end of the pass, with its message
    let load_err: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    // One channel of the calibrated, brightness-matched frame at full size: the frame itself (mono), or one colour plane of the mosaic
    // (debayered after the dark and the flat, so they work on the photosites as the sensor recorded them).
    let load = |idx: usize, ch: Option<usize>| -> Option<Vec<f32>> {
        let raw = match src.read_frame(idx) {
            Ok(r) => r,
            Err(e) => {
                load_err.lock().unwrap().get_or_insert(e);
                return None;
            }
        };
        let mut frame = cal.apply(&raw);
        let sc = scale(idx);
        if sc != 1.0 {
            for v in &mut frame {
                *v *= sc;
            }
        }
        Some(match (ch, bayer) {
            (Some(c), Some(bay)) => crate::colour::channel_plane(&frame, w, h, bay, c),
            _ => frame,
        })
    };
    // full-size passes hold a handful of full-size planes per thread: fewer threads on a big sensor keep the stacker inside its memory
    let th = pass_threads(opts.threads, w, h);

    // multi-point: each alignment point gets its own shift per frame and its own best frames (found once, on the binned frames; the
    // frames are then added channel by channel)
    struct Plan {
        grid: Vec<(usize, usize)>,
        local: Vec<Vec<(f32, f32, f32)>>,
        /// Per registered frame and point: the factor that brings the box to the light the kept frames had there (1 when it is level).
        gain: Vec<Vec<f32>>,
        chosen: Vec<Vec<u8>>,
        registered: Vec<usize>,
        half: usize,
        /// Half-width of the window the tiles are blended with, in binned pixels: the grid's pitch (twice the pitch wide), so that the windows
        /// add up to exactly one and the tiles fade into each other over a whole pitch (ADR 0036, amendment of 2026-12-11).
        blend_half: usize,
        per_ap: usize,
    }
    let (mut aps_n, mut mp_rms, mut mp_seconds) = (0usize, 0.0f64, 0.0f64);
    let (mut quilt, mut quilt_raw) = (None::<f64>, None::<f64>);
    // sigma clipping works on the global-shift stack: asking for it turns multi-point off
    let plan: Option<Plan> = if opts.multipoint && opts.align && opts.clip == 0.0 && n >= 8 {
        let t2 = Instant::now();
        let mut ord: Vec<usize> = (0..n).collect();
        by(&score, &mut ord);
        let top = ((n as f64 * opts.refine.max(0.1)).round() as usize).clamp(3, n);
        let mut ref_d = vec![0f32; bw * bh];
        {
            for &i in &ord[..top] {
                accumulate_shifted(&mut ref_d, &get(i)?.d, bw, bh, shifts_b[i].0, shifts_b[i].1);
            }
        }
        for v in &mut ref_d {
            *v /= top as f32;
        }
        let ref_img = Img { w: bw, h: bh, d: ref_d };
        let half = opts.ap_half.max(4);
        let grid = build_grid(&ref_img, &valid, half, (half * 3 / 2).max(1), opts.min_structure);
        let plan = if grid.is_empty() {
            None
        } else {
            aps_n = grid.len();
            let la = LocalAligner::new(half, opts.search);
            let refp: Vec<Patch> = grid.iter().map(|&(x, y)| la.prepare(&ref_img.d, bw, bh, x as isize, y as isize)).collect();
            let reg_n = ((n as f64 * opts.register).round() as usize).clamp(kept_n, n);
            let registered: Vec<usize> = ord[..reg_n].to_vec();
            // the light each point's box carries in the reference, and (below) in every frame at the place the box is taken from: the
            // ratio is the frame's light at that place, with the structure of the picture divided out
            let blend_half = half * 3 / 2;
            let win = hann_window(blend_half);
            let ref_level: Vec<f32> = grid.iter().map(|&(x, y)| box_level(&ref_img.d, bw, bh, x as isize, y as isize, blend_half, &win)).collect();
            let local_r = run_parallel(reg_n, opts.threads, |k| {
                let i = registered[k];
                let img = get(i)?;
                let (gx, gy) = (shifts_b[i].0.round() as isize, shifts_b[i].1.round() as isize);
                let s_i = scale(i);
                Ok::<_, String>(grid.iter().enumerate().map(|(j, &(x, y))| {
                    let cur = la.prepare(&img.d, bw, bh, x as isize + gx, y as isize + gy);
                    let (dx, dy, ncc) = la.correlate(&refp[j], &cur);
                    let (lx, ly) = (gx as f32 + dx, gy as f32 + dy);
                    let lvl = box_level(&img.d, bw, bh, x as isize + lx.round() as isize, y as isize + ly.round() as isize, blend_half, &win);
                    let rho = if ref_level[j] > 0.0 && lvl > 0.0 { lvl / ref_level[j] * s_i } else { 1.0 };
                    ((lx, ly, ncc), rho)
                }).collect::<Vec<_>>())
            });
            let mut local: Vec<Vec<(f32, f32, f32)>> = Vec::with_capacity(reg_n);
            let mut light: Vec<Vec<f32>> = Vec::with_capacity(reg_n);
            for (k, r) in local_r.into_iter().enumerate() {
                let r = r.map_err(|e| format!("frame {}: {e}", registered[k]))?;
                local.push(r.iter().map(|v| v.0).collect());
                light.push(r.iter().map(|v| v.1).collect());
            }
            // the light the kept frames had at each point (their mean: the global stack, which shows through outside the grid and a little
            // inside it, has exactly that), and the factor that brings each frame's box to it, within 0.5 to 2 and with the first
            // LEVEL_DEADBAND of a difference left alone (noise and the box's structure, so a burst of even light is not touched at all)
            let in_kept: Vec<bool> = registered.iter().map(|i| kept.contains(i)).collect();
            let nk = in_kept.iter().filter(|&&k| k).count().max(1) as f32;
            let want: Vec<f32> = (0..aps_n).map(|j| {
                let sum: f32 = (0..reg_n).filter(|&k| in_kept[k]).map(|k| light[k][j]).sum();
                if in_kept.iter().any(|&k| k) { sum / nk } else { (0..reg_n).map(|k| light[k][j]).sum::<f32>() / reg_n as f32 }
            }).collect();
            let gain: Vec<Vec<f32>> = (0..reg_n).map(|k| (0..aps_n).map(|j| {
                if !opts.level_match { return 1.0; }
                let g = (want[j] / light[k][j].max(1e-6)).clamp(0.5, 2.0) - 1.0;
                1.0 + g.signum() * (g.abs() - LEVEL_DEADBAND).max(0.0)
            }).collect()).collect();
            // per point: the best `kept_n` frames by correlation, alternately into two halves (to measure the result)
            let per_ap = kept_n.min(reg_n);
            let mut chosen = vec![vec![0u8; aps_n]; reg_n];
            let (mut rs, mut rc) = (0.0f64, 0usize);
            for j in 0..aps_n {
                let mut idx: Vec<usize> = (0..reg_n).collect();
                idx.sort_by(|&a, &c| local[c][j].2.partial_cmp(&local[a][j].2).unwrap_or(std::cmp::Ordering::Equal));
                for (rank, &k) in idx[..per_ap].iter().enumerate() {
                    chosen[k][j] = if rank % 2 == 0 { 1 } else { 2 };
                    let g = shifts_b[registered[k]];
                    rs += ((local[k][j].0 as f64 - g.0).powi(2) + (local[k][j].1 as f64 - g.1).powi(2)) as f64;
                    rc += 1;
                }
            }
            mp_rms = (rs / rc.max(1) as f64).sqrt() * b as f64;
            // how uneven the tiles' light is: per point the mean light of its chosen frames over the light of the kept frames there
            let spread = |with_gain: bool| -> f64 {
                let mut v: Vec<f64> = (0..aps_n).filter_map(|j| {
                    let (mut sum, mut cnt) = (0.0f64, 0usize);
                    for k in 0..reg_n {
                        if chosen[k][j] != 0 {
                            sum += (light[k][j] * if with_gain { gain[k][j] } else { 1.0 }) as f64;
                            cnt += 1;
                        }
                    }
                    if cnt > 0 && want[j] > 0.0 { Some(sum / cnt as f64 / want[j] as f64) } else { None }
                }).collect();
                if v.len() < 8 { return 0.0; }
                v.sort_by(|a, c| a.partial_cmp(c).unwrap_or(std::cmp::Ordering::Equal));
                v[(v.len() - 1) * 95 / 100] - v[(v.len() - 1) * 5 / 100]
            };
            (quilt, quilt_raw) = (Some(spread(true)), Some(spread(false)));
            Some(Plan { grid, local, gain, chosen, registered, half, blend_half, per_ap })
        };
        mp_seconds = t2.elapsed().as_secs_f64();
        plan
    } else {
        None
    };
    drop(cache);
    lap_t("multi-point registration", &mut tp);

    // One channel of the stack (mono: the only one; colour: red, green, blue in turn, so the memory is that of one mono stack plus the
    // planes already done): pass D, the kept frames at full resolution shifted onto the reference into two accumulators (even and odd
    // ranks, so the quality of the stack can be measured without noise); then the multi-point blend; then sigma clipping.
    let stack_channel = |ch: Option<usize>| -> Result<ChannelOut, String> {
        let accs = Mutex::new(Vec::<(Vec<f32>, Vec<f32>, usize, usize)>::new());
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..th.max(1).min(kept_n) {
                s.spawn(|| {
                    let (mut even, mut odd, mut ne, mut no) = (vec![0f32; w * h], vec![0f32; w * h], 0, 0);
                    let mut pace = crate::priority::Pacer::new();
                    loop {
                        pace.tick();
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= kept_n {
                            break;
                        }
                        let idx = kept[k];
                        let Some(frame) = load(idx, ch) else { continue };
                        let (fx, fy) = (shifts_b[idx].0 * b as f64, shifts_b[idx].1 * b as f64);
                        if k % 2 == 0 {
                            accumulate_shifted(&mut even, &frame, w, h, fx, fy);
                            ne += 1;
                        } else {
                            accumulate_shifted(&mut odd, &frame, w, h, fx, fy);
                            no += 1;
                        }
                    }
                    accs.lock().unwrap().push((even, odd, ne, no));
                });
            }
        });
        let (mut even, mut odd, mut ne, mut no) = (vec![0f32; w * h], vec![0f32; w * h], 0usize, 0usize);
        for (e, o, a, c) in accs.into_inner().unwrap() {
            for (d, v) in even.iter_mut().zip(e) { *d += v; }
            for (d, v) in odd.iter_mut().zip(o) { *d += v; }
            ne += a;
            no += c;
        }
        let mut data: Vec<f32> = even.iter().zip(&odd).map(|(e, o)| (e + o) / (ne + no).max(1) as f32).collect();
        let signal_global = if ne > 0 && no > 0 {
            let ea: Vec<f32> = even.iter().map(|v| v / ne as f32).collect();
            let oa: Vec<f32> = odd.iter().map(|v| v / no as f32).collect();
            common_detail(&bin(&ea, w, h, 2).d, &bin(&oa, w, h, 2).d, w / 2, h / 2, &eval_valid)
        } else {
            0.0
        };
        drop((even, odd));
        let mut signal = signal_global;
        let mut mp_secs = 0.0;
        let (mut border, mut grid) = (None::<f64>, None::<f64>);
        if let Some(p) = &plan {
            let t2 = Instant::now();
            let reg_n = p.registered.len();
            let accs = Mutex::new(Vec::<[(Vec<f32>, Vec<f32>); 2]>::new());
            let next = AtomicUsize::new(0);
            std::thread::scope(|sc| {
                for _ in 0..th.max(1).min(reg_n) {
                    sc.spawn(|| {
                        let mut st = [(vec![0f32; w * h], vec![0f32; w * h]), (vec![0f32; w * h], vec![0f32; w * h])];
                        let mut pace = crate::priority::Pacer::new();
                        loop {
                            pace.tick();
                            let k = next.fetch_add(1, Ordering::Relaxed);
                            if k >= reg_n {
                                break;
                            }
                            if p.chosen[k].iter().all(|&c| c == 0) {
                                continue;
                            }
                            let Some(frame) = load(p.registered[k], ch) else { continue };
                            for (j, &(x, y)) in p.grid.iter().enumerate() {
                                let c = p.chosen[k][j];
                                if c == 0 {
                                    continue;
                                }
                                let (dx, dy, _) = p.local[k][j];
                                let g = &mut st[(c - 1) as usize];
                                add_box(&mut g.0, &mut g.1, &frame, w, h, (x * b) as isize, (y * b) as isize, p.blend_half * b, dx * b as f32, dy * b as f32, p.gain[k][j]);
                            }
                        }
                        accs.lock().unwrap().push(st);
                    });
                }
            });
            let mut parts = accs.into_inner().unwrap().into_iter();
            let mut sums = parts.next().unwrap_or_else(|| [(vec![0f32; w * h], vec![0f32; w * h]), (vec![0f32; w * h], vec![0f32; w * h])]);
            for st in parts {
                for (g, part) in sums.iter_mut().zip(st) {
                    for (d, v) in g.0.iter_mut().zip(part.0) { *d += v; }
                    for (d, v) in g.1.iter_mut().zip(part.1) { *d += v; }
                }
            }
            // Where the grid reaches, the picture is the tiles' weighted mean `num / den`; where it does not, the global stack. The tiles' weight
            // fades in over `quilt::RAMP_PX` inside the outline of the covered area, so the outline is a ramp and not a step, and it is 1
            // everywhere else inside: the Hann boxes of a 96 px side every 72 px do not add up to a constant (the sum runs from 0.09 to 1
            // over a pitch), and a global stack added with a fixed weight showed through 2 to 19 % of the time in a pattern at the pitch.
            let cover: Vec<f32> = (0..w * h).map(|i| (sums[0].1[i] + sums[1].1[i]) / p.per_ap as f32).collect();
            let tw = crate::quilt::tile_weight(&cover, w, h);
            let blend = |num: &[f32], den: &[f32]| -> Vec<f32> {
                (0..w * h).map(|i| if tw[i] > 0.0 && den[i] > 0.0 { tw[i] * (num[i] / den[i]) + (1.0 - tw[i]) * data[i] } else { data[i] }).collect()
            };
            let a = blend(&sums[0].0, &sums[0].1);
            let bb = blend(&sums[1].0, &sums[1].1);
            signal = common_detail(&bin(&a, w, h, 2).d, &bin(&bb, w, h, 2).d, w / 2, h / 2, &eval_valid);
            drop((a, bb));
            for i in 0..w * h {
                sums[0].0[i] += sums[1].0[i];
                sums[0].1[i] += sums[1].1[i];
            }
            let global = std::mem::take(&mut data);
            data = {
                let (num, den) = (&sums[0].0, &sums[0].1);
                (0..w * h).map(|i| if tw[i] > 0.0 && den[i] > 0.0 { tw[i] * (num[i] / den[i]) + (1.0 - tw[i]) * global[i] } else { global[i] }).collect()
            };
            let valid_full: Vec<bool> = (0..w * h).map(|i| { let (x, y) = (i % w / 2, i / w / 2); x < w / 2 && y < h / 2 && eval_valid[y * (w / 2) + x] }).collect();
            if let Some(m) = crate::quilt::measure_grid(&data, &global, &cover, &valid_full, w, h, (p.half * 3 / 2 * b) as f64, (p.half * b) as f64) {
                (border, grid) = (Some(m.border), Some(m.grid));
            }
            mp_secs = t2.elapsed().as_secs_f64();
        }
        let signal_global = if plan.is_some() { signal_global } else { signal };

        // sigma clipping: the spread of the kept frames about their mean, then the mean without the outliers (hot pixels, cosmic
        // rays, a frame with a bird in it)
        let mut clipped_fraction = 0.0;
        if opts.clip > 0.0 && kept_n >= 5 && plan.is_none() {
            let mean_px = data.clone();
            let run = |pass: u8, std: &[f32]| -> Vec<(Vec<f32>, Vec<f32>)> {
                let out = Mutex::new(Vec::new());
                let next = AtomicUsize::new(0);
                std::thread::scope(|s| {
                    for _ in 0..th.max(1).min(kept_n) {
                        s.spawn(|| {
                            let (mut a, mut c) = (vec![0f32; w * h], vec![0f32; w * h]);
                            let mut sh = vec![0f32; w * h];
                            let mut pace = crate::priority::Pacer::new();
                            loop {
                                pace.tick();
                                let k = next.fetch_add(1, Ordering::Relaxed);
                                if k >= kept_n {
                                    break;
                                }
                                let idx = kept[k];
                                let Some(frame) = load(idx, ch) else { continue };
                                sh.iter_mut().for_each(|v| *v = 0.0);
                                accumulate_shifted(&mut sh, &frame, w, h, shifts_b[idx].0 * b as f64, shifts_b[idx].1 * b as f64);
                                for i in 0..w * h {
                                    let d = sh[i] - mean_px[i];
                                    if pass == 0 {
                                        a[i] += d * d;
                                    } else if std[i] <= 0.0 || d.abs() <= opts.clip * std[i] {
                                        a[i] += sh[i];
                                        c[i] += 1.0;
                                    }
                                }
                            }
                            out.lock().unwrap().push((a, c));
                        });
                    }
                });
                out.into_inner().unwrap()
            };
            let mut var = vec![0f32; w * h];
            for (a, _) in run(0, &[]) {
                for (v, x) in var.iter_mut().zip(a) { *v += x; }
            }
            let std: Vec<f32> = var.iter().map(|v| (v / (kept_n - 1) as f32).sqrt()).collect();
            let (mut sum, mut cnt) = (vec![0f32; w * h], vec![0f32; w * h]);
            for (a, c) in run(1, &std) {
                for i in 0..w * h { sum[i] += a[i]; cnt[i] += c[i]; }
            }
            let total: f64 = cnt.iter().map(|&c| c as f64).sum();
            clipped_fraction = 1.0 - total / (w * h * kept_n) as f64;
            for i in 0..w * h {
                if cnt[i] > 0.0 { data[i] = sum[i] / cnt[i]; }
            }
        }
        Ok(ChannelOut { data, signal, signal_global, clipped_fraction, mp_secs, border, grid })
    };

    let channels: Vec<Option<usize>> = if bayer.is_some() { vec![Some(crate::colour::R), Some(crate::colour::G), Some(crate::colour::B)] } else { vec![None] };
    let mut outs: Vec<ChannelOut> = Vec::with_capacity(channels.len());
    for ch in channels {
        let o = stack_channel(ch)?;
        mp_seconds += o.mp_secs;
        lap_t(match ch { None => "global stack of the kept frames (pass D)", Some(crate::colour::R) => "stack of the red plane", Some(crate::colour::G) => "stack of the green plane", _ => "stack of the blue plane" }, &mut tp);
        outs.push(o);
    }

    if let Some(e) = load_err.lock().unwrap().take() {
        return Err(format!("{}: {e}", src.describe()));
    }
    let kept_brightness_rel = {
        let med = |mut v: Vec<f64>| { v.sort_by(|a, c| a.partial_cmp(c).unwrap_or(std::cmp::Ordering::Equal)); v[v.len() / 2] };
        let mut all = bright.clone();
        all.sort_by(|a, c| a.partial_cmp(c).unwrap_or(std::cmp::Ordering::Equal));
        let p90 = all[((all.len() - 1) as f64 * 0.9) as usize];
        if p90 > 0.0 { med(kept.iter().map(|&i| bright[i]).collect()) / p90 } else { 0.0 }
    };
    let shifts: Vec<(usize, f64, f64)> = kept.iter().map(|&i| (i, shifts_b[i].0 * b as f64, shifts_b[i].1 * b as f64)).collect();
    let rms = (shifts.iter().map(|s| s.1 * s.1 + s.2 * s.2).sum::<f64>() / shifts.len().max(1) as f64).sqrt();
    // what the report says about the quality is that of the green plane of a colour stack (the one with half the photosites)
    let (signal, signal_global) = { let o = &outs[outs.len() / 2]; (o.signal, o.signal_global) };
    let (border, grid) = { let o = &outs[outs.len() / 2]; (o.border, o.grid) };
    let clipped_fraction = outs.iter().map(|o| o.clipped_fraction).sum::<f64>() / outs.len() as f64;
    aps_n = if plan.is_some() { aps_n } else { 0 };
    let report = Report {
        frames: n,
        kept: kept_n,
        score,
        kept_frames: kept,
        shifts,
        shift_rms_px: rms,
        refine_change_px: refine_change,
        clipped_fraction,
        signal,
        signal_global,
        aps: aps_n,
        local_shift_rms_px: mp_rms,
        multipoint_seconds: mp_seconds,
        phases: phase_log.into_inner(),
        first_timestamp: src.first_timestamp(), last_timestamp: src.last_timestamp(), stamps_are_exposure_start: src.stamps_are_exposure_start(),
        rank_seconds,
        stack_seconds: t1.elapsed().as_secs_f64(),
        flat_applied: cal.flat.is_some(),
        dark_applied: cal.dark.is_some(),
        flat_dark_applied: cal.flat.is_some() && cal.flat_dark_applied,
        kept_brightness_rel,
        quilt: if plan.is_some() { quilt } else { None },
        quilt_raw: if plan.is_some() { quilt_raw } else { None },
        border,
        grid,
        bayer: bayer.map(|b| b.name().to_string()),
        seeing,
    };
    if let Some(bay) = bayer {
        let mut it = outs.into_iter().map(|o| o.data);
        let (r, g, bl) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        let data = crate::colour::luminance(&r, &g, &bl);
        return Ok(Stacked { width: w, height: h, data, colour: Some(ColourPlanes { bayer: bay, planes: [r, g, bl] }), report, disc: None, measure: None });
    }
    let data = outs.pop().map(|o| o.data).unwrap_or_default();
    Ok(Stacked { width: w, height: h, data, colour: None, report, disc: None, measure: None })
}

/// What one channel of the stack gave.
struct ChannelOut {
    data: Vec<f32>,
    signal: f64,
    signal_global: f64,
    clipped_fraction: f64,
    mp_secs: f64,
    border: Option<f64>,
    grid: Option<f64>,
}

/// Memory the full-size passes may use for their per-thread planes (accumulators and frames), in bytes. The stacker service is held to
/// MemoryHigh 1536M (ADR 0035): the rest goes to the binned frames, the calibration, the planes already finished and the ring's copy.
const FULL_SIZE_BUDGET: usize = 700_000_000;
/// Full-size f32 planes one worker thread holds at the most (two accumulators or four sums, the frame, its colour plane).
const PLANES_PER_THREAD: usize = 7;

/// How many threads the full-size passes use: as asked, but no more than the memory budget allows for frames this big (a sensor of
/// 4 MP and smaller never sees a change; 26 MP gets one thread).
pub fn pass_threads(asked: usize, w: usize, h: usize) -> usize {
    asked.max(1).min((FULL_SIZE_BUDGET / (PLANES_PER_THREAD * 4 * w.max(1) * h.max(1))).max(1))
}

/// The most memory the stacker is allowed to need for one stack: the stacker service is killed above `MemoryMax=2560M` (`packaging/skyctl-stack.service`), and the
/// ring's copy of the burst and the binned frames come on top of what [`memory_needed`] counts.
pub const STACK_MEMORY_LIMIT: usize = 2_000_000_000;

/// What stacking frames of `w` x `h` needs at the least, in bytes: one worker's full-size planes, the mean frame of the probe and the calibration's two f32 masters. It is
/// 1.0 GB at 26 MP (a QHY268), 1.9 GB at 47 MP and 2.5 GB at 61 MP (a QHY600): the last is refused with the way out instead of letting the service be killed (audit of
/// 2026-12-14, ADR 0055).
pub fn memory_needed(w: usize, h: usize) -> usize {
    (PLANES_PER_THREAD + 1 + 2) * 4 * w * h
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn frames_of_61_megapixels_are_refused_before_the_stacker_is_killed_and_smaller_ones_are_not() {
        let mb = |b: usize| b / 1_000_000;
        assert_eq!(mb(memory_needed(9600, 6422)), 2466, "a QHY600 frame");
        assert!(memory_needed(9600, 6422) > STACK_MEMORY_LIMIT);
        assert!(memory_needed(6252, 4176) < STACK_MEMORY_LIMIT, "a QHY268 frame (26 MP)");
        assert!(memory_needed(8288, 5644) < STACK_MEMORY_LIMIT, "a QHY294 in its 46.8 MP read mode");
        assert!(memory_needed(1944, 1472) < STACK_MEMORY_LIMIT / 10, "the planetary cameras are nowhere near it");
        // binned 2x2 the same sensor is a quarter of that
        assert!(memory_needed(9600 / 2, 6422 / 2) < STACK_MEMORY_LIMIT);
    }
}

