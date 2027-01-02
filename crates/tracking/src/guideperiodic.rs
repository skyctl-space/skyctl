//! Periodic error from a guide log (slice 5 of docs/project/mockups-guide-log-2027-01-02/README.md, page 4): the RA error with the guider's
//! corrections undone, and a Lomb-Scargle periodogram of it.
//!
//! Pure: frames in, numbers out. It runs at request time only, never on the engine thread.
//!
//! **Undoing the corrections** (the unguided RA; the idea is that of PHD2 Log Viewer's option to "undo" the RA corrections, from its public
//! documentation, no code read). The log's RA error of a frame is PHD2's raw distance (where the star has to go) and the pulse sent after it is
//! in the same sign (positive is West), so a pulse of `p` ms moves the error by `-p * rate / 1000` pixels, `rate` being the calibration's RA
//! rate in pixels per second (the `xRate` of the `Mount = ...` line written at each `Guiding Begins`). What the mount did on its own up to
//! frame `i` is the error plus every correction sent before it: `u_i = e_i + sum_{j<i} p_j * rate / 1000`. Without that rate nothing is drawn:
//! a rate is never guessed. The rate is the calibration's, at its own declination: a star far from it is off by the ratio of the cosines,
//! which is why the screen says "approximate".
//!
//! **Segments.** The sum starts again (and the mean is taken off) where it cannot be trusted: after a settling span when settling is left
//! out (a dither moves the mount by design, and the guider's pulses for it are not drift), and after more than [`GAP_BREAK_S`] seconds with
//! no measured frame (the star may come back on another place). A segment under [`MIN_SEGMENT_S`] seconds or [`MIN_SEGMENT_SAMPLES`]
//! samples is dropped. Lost frames inside a segment are simply missing samples: the periodogram takes unevenly spaced data.
//!
//! **The periodogram** is the Lomb-Scargle one in its least-squares form: at each frequency the amplitude of the best sinusoid
//! `a cos(wt) + b sin(wt)` through the samples (each segment's mean and straight line taken off), which is exact for uneven spacing. Periods
//! run from [`MIN_PERIOD_S`] to half the stretch (the longest a span shows at least two turns of), on a frequency grid [`OVERSAMPLE`] times
//! finer than the span resolves; more than [`MAX_SAMPLES`] samples are first averaged in equal time bins. **The peaks** are local maxima of
//! the amplitude: at least [`PEAK_REL`] of the highest power (a sinusoid's own side lobes stay under 5 %), refined on a finer grid, and a
//! share of the variance (`A^2 / 2` over the variance of the samples) above both [`MIN_SHARE`] and what white noise of this many samples
//! would reach by chance once in a thousand (`2 ln(1000 F) / N`, `F` the independent frequencies). At most [`MAX_PEAKS`], strongest first.
//! No worm period is assumed: a table of mount periods needs a source per value and is not built (decision 9).

use serde::Serialize;

pub const MIN_PERIOD_S: f64 = 30.0;
pub const GAP_BREAK_S: f64 = 120.0;
pub const MIN_SEGMENT_S: f64 = 120.0;
pub const MIN_SEGMENT_SAMPLES: usize = 20;
/// The least span (seconds) and samples a periodogram is drawn for.
pub const MIN_SPAN_S: f64 = 300.0;
pub const MIN_SAMPLES: usize = 30;
pub const MAX_SAMPLES: usize = 6000;
pub const OVERSAMPLE: f64 = 6.0;
pub const MAX_GRID: usize = 20_000;
pub const PEAK_REL: f64 = 0.08;
pub const MIN_SHARE: f64 = 0.02;
pub const MAX_PEAKS: usize = 5;
/// The points of the curve the page draws (the largest amplitude in each slice of log period).
pub const CURVE_POINTS: usize = 200;
pub const MAX_COLUMNS: usize = 2000;

/// One frame of a stretch as the reconstruction needs it.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub t_ms: i64,
    /// The raw RA distance in pixels; `None` for a frame with no measurement.
    pub ra_px: Option<f64>,
    /// The RA pulse sent after it, signed milliseconds (positive is West).
    pub ra_ms: f64,
    pub settling: bool,
}

/// One unbroken run of reconstructed RA (pixels, the mean of the run taken off).
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub t_ms: Vec<i64>,
    pub ra_px: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Column {
    pub t_ms: i64,
    pub min: f64,
    pub max: f64,
    /// The first column of a segment: the line does not join it to the one before.
    pub start: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Peak {
    pub period_s: f64,
    pub amp_px: f64,
    pub amp_arcsec: Option<f64>,
    /// Of the variance of the reconstructed RA, 0 to 1.
    pub share: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Periodic {
    /// `false` when the view cannot be drawn; `reason` says why (`no_rate`, `no_frames`, `too_short`).
    pub available: bool,
    pub reason: Option<&'static str>,
    /// The RA rate of the calibration the corrections were undone with (pixels per second); `null` when the log has none.
    pub rate_px_s: Option<f64>,
    pub unit: &'static str,
    /// The mount's name in the log (the page keeps a period the person marked under it); `null` when the log has none.
    pub mount: Option<String>,
    pub samples: usize,
    pub segments: usize,
    /// The span of the samples, first to last.
    pub span_s: f64,
    pub period_min_s: Option<f64>,
    pub period_max_s: Option<f64>,
    /// RMS of the reconstructed RA (pixels).
    pub rms_px: Option<f64>,
    pub columns: Vec<Column>,
    /// `[period in seconds, amplitude in pixels]`, periods rising.
    pub curve: Vec<[f64; 2]>,
    pub peaks: Vec<Peak>,
}

impl Periodic {
    pub fn unavailable(reason: &'static str, rate_px_s: Option<f64>) -> Periodic {
        Periodic { available: false, reason: Some(reason), rate_px_s, unit: "px", mount: None, samples: 0, segments: 0, span_s: 0.0, period_min_s: None, period_max_s: None, rms_px: None, columns: Vec::new(), curve: Vec::new(), peaks: Vec::new() }
    }
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The reconstructed RA of one stretch's frames (time order), as segments.
pub fn reconstruct(frames: &[Frame], rate_px_s: f64, exclude_settling: bool) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let (mut t, mut u): (Vec<i64>, Vec<f64>) = (Vec::new(), Vec::new());
    let mut c = 0.0f64;
    let mut last_measured: Option<i64> = None;
    let close = |t: &mut Vec<i64>, u: &mut Vec<f64>, out: &mut Vec<Segment>| {
        let long = t.len() >= MIN_SEGMENT_SAMPLES && (t[t.len() - 1] - t[0]) as f64 / 1000.0 >= MIN_SEGMENT_S;
        if long {
            let mean = u.iter().sum::<f64>() / u.len() as f64;
            out.push(Segment { t_ms: std::mem::take(t), ra_px: u.iter().map(|v| v - mean).collect() });
            u.clear();
        } else {
            t.clear();
            u.clear();
        }
    };
    for f in frames {
        if exclude_settling && f.settling {
            close(&mut t, &mut u, &mut out);
            c = 0.0;
            last_measured = None;
            continue;
        }
        if let (Some(last), Some(_)) = (last_measured, f.ra_px) {
            if (f.t_ms - last) as f64 / 1000.0 > GAP_BREAK_S {
                close(&mut t, &mut u, &mut out);
                c = 0.0;
            }
        }
        if let Some(e) = f.ra_px {
            t.push(f.t_ms);
            u.push(e + c);
            last_measured = Some(f.t_ms);
        }
        c += f.ra_ms * rate_px_s / 1000.0;
    }
    close(&mut t, &mut u, &mut out);
    out
}

/// The samples of the periodogram: seconds from the first, and the value with each segment's own straight line taken off.
fn detrended(segs: &[Segment], t0: i64) -> (Vec<f64>, Vec<f64>) {
    let (mut ts, mut rs) = (Vec::new(), Vec::new());
    for s in segs {
        let n = s.t_ms.len() as f64;
        let x: Vec<f64> = s.t_ms.iter().map(|t| (*t - t0) as f64 / 1000.0).collect();
        let (mx, my) = (x.iter().sum::<f64>() / n, s.ra_px.iter().sum::<f64>() / n);
        let (mut sxx, mut sxy) = (0.0, 0.0);
        for (xi, yi) in x.iter().zip(&s.ra_px) {
            sxx += (xi - mx) * (xi - mx);
            sxy += (xi - mx) * (yi - my);
        }
        let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
        for (xi, yi) in x.iter().zip(&s.ra_px) {
            ts.push(*xi);
            rs.push(yi - my - slope * (xi - mx));
        }
    }
    (ts, rs)
}

/// Equal time bins when there are too many samples (the mean time and the mean value of each bin).
fn binned(ts: Vec<f64>, rs: Vec<f64>) -> (Vec<f64>, Vec<f64>) {
    if ts.len() <= MAX_SAMPLES {
        return (ts, rs);
    }
    let (t0, t1) = (ts[0], ts[ts.len() - 1]);
    let w = (t1 - t0).max(1e-9) / MAX_SAMPLES as f64;
    let mut acc = vec![(0.0f64, 0.0f64, 0u32); MAX_SAMPLES];
    for (t, r) in ts.iter().zip(&rs) {
        let k = (((t - t0) / w) as usize).min(MAX_SAMPLES - 1);
        acc[k].0 += t;
        acc[k].1 += r;
        acc[k].2 += 1;
    }
    let mut o = (Vec::new(), Vec::new());
    for (st, sr, n) in acc.into_iter().filter(|a| a.2 > 0) {
        o.0.push(st / n as f64);
        o.1.push(sr / n as f64);
    }
    o
}

/// The amplitude of the least-squares sinusoid of frequency `f` (hertz) through the samples, and its phase-free form.
fn amplitude(ts: &[f64], rs: &[f64], f: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f;
    let (mut scc, mut sss, mut scs, mut sxc, mut sxs) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (t, r) in ts.iter().zip(rs) {
        let (s, c) = (w * t).sin_cos();
        scc += c * c;
        sss += s * s;
        scs += s * c;
        sxc += r * c;
        sxs += r * s;
    }
    let det = scc * sss - scs * scs;
    if det.abs() < 1e-12 * (scc * sss).abs().max(1e-300) {
        return 0.0;
    }
    let a = (sxc * sss - sxs * scs) / det;
    let b = (sxs * scc - sxc * scs) / det;
    a.hypot(b)
}

/// The curve, the peaks and the numbers of the reconstructed RA. `scale` (arcseconds per pixel) only adds `amp_arcsec`.
pub fn analyse(segs: &[Segment], rate_px_s: f64, scale: Option<f64>, columns: usize) -> Periodic {
    let mut p = Periodic::unavailable("no_frames", Some(rate_px_s));
    let t0 = segs.iter().filter_map(|s| s.t_ms.first().copied()).min();
    let t1 = segs.iter().filter_map(|s| s.t_ms.last().copied()).max();
    let (Some(t0), Some(t1)) = (t0, t1) else { return p };
    let total: usize = segs.iter().map(|s| s.t_ms.len()).sum();
    p.samples = total;
    p.segments = segs.len();
    p.span_s = r3((t1 - t0) as f64 / 1000.0);
    p.columns = decimate(segs, columns);
    let all: Vec<f64> = segs.iter().flat_map(|s| s.ra_px.iter().copied()).collect();
    p.rms_px = Some(r3((all.iter().map(|v| v * v).sum::<f64>() / all.len() as f64).sqrt()));
    let span = (t1 - t0) as f64 / 1000.0;
    if span < MIN_SPAN_S || total < MIN_SAMPLES {
        p.reason = Some("too_short");
        return p;
    }
    let (ts, rs) = detrended(segs, t0);
    let var = rs.iter().map(|v| v * v).sum::<f64>() / rs.len() as f64;
    let (ts, rs) = binned(ts, rs);
    let (pmax, pmin) = (span / 2.0, MIN_PERIOD_S);
    let df = 1.0 / (OVERSAMPLE * span);
    let (fmin, fmax) = (1.0 / pmax, 1.0 / pmin);
    let n = (((fmax - fmin) / df).floor() as usize + 1).min(MAX_GRID);
    let df = if n == MAX_GRID { (fmax - fmin) / (MAX_GRID - 1) as f64 } else { df };
    let freq = |i: usize| fmin + df * i as f64;
    let amps: Vec<f64> = (0..n).map(|i| amplitude(&ts, &rs, freq(i))).collect();
    p.available = true;
    p.reason = None;
    p.period_min_s = Some(pmin);
    p.period_max_s = Some(r3(pmax));
    p.curve = curve(&amps, fmin, df);
    // the peaks: interior local maxima, strong enough, refined
    let top = amps.iter().fold(0.0f64, |m, a| m.max(a * a));
    let indep = (n as f64 / OVERSAMPLE).max(1.0);
    let chance = 2.0 * (indep * 1000.0).ln() / ts.len() as f64;
    let min_share = MIN_SHARE.max(chance);
    let mut found: Vec<(f64, f64)> = Vec::new();
    for i in 1..n.saturating_sub(1) {
        if amps[i] > amps[i - 1] && amps[i] >= amps[i + 1] && amps[i] * amps[i] >= PEAK_REL * top && top > 0.0 {
            // two finer passes across the neighbours
            let (mut lo, mut hi) = (freq(i - 1), freq(i + 1));
            let mut best = (freq(i), amps[i]);
            for _ in 0..2 {
                let step = (hi - lo) / 16.0;
                for k in 0..=16 {
                    let f = lo + step * k as f64;
                    let a = amplitude(&ts, &rs, f);
                    if a > best.1 {
                        best = (f, a);
                    }
                }
                lo = best.0 - step;
                hi = best.0 + step;
            }
            found.push(best);
        }
    }
    found.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (f, a) in found {
        let share = if var > 0.0 { (a * a / 2.0 / var).min(1.0) } else { 0.0 };
        if share >= min_share && p.peaks.len() < MAX_PEAKS {
            p.peaks.push(Peak { period_s: r3(1.0 / f), amp_px: r3(a), amp_arcsec: scale.map(|s| r3(a * s)), share: r3(share) });
        }
    }
    p.curve.iter_mut().for_each(|c| c[1] = r3(c[1]));
    p
}

/// The curve the page draws: amplitude at `CURVE_POINTS` log-spaced periods, each the largest amplitude of the grid inside its slice (or
/// the value between the two grid points around it where the grid is sparser than the slices).
fn curve(amps: &[f64], fmin: f64, df: f64) -> Vec<[f64; 2]> {
    let n = amps.len();
    let fmax = fmin + df * (n - 1) as f64;
    let (l0, l1) = (fmin.ln(), fmax.ln());
    let edge = |k: usize| (l0 + (l1 - l0) * k as f64 / CURVE_POINTS as f64).exp();
    let at = |f: f64| -> f64 {
        let x = ((f - fmin) / df).clamp(0.0, (n - 1) as f64);
        let (i, fr) = (x.floor() as usize, x - x.floor());
        let j = (i + 1).min(n - 1);
        amps[i] * (1.0 - fr) + amps[j] * fr
    };
    let mut out = Vec::with_capacity(CURVE_POINTS);
    for k in 0..CURVE_POINTS {
        let (a, b) = (edge(k), edge(k + 1));
        let (ia, ib) = (((a - fmin) / df).ceil().max(0.0) as usize, (((b - fmin) / df).floor().max(-1.0)) as i64);
        let mut v = at((a * b).sqrt());
        if ib >= ia as i64 {
            for a_i in &amps[ia..=(ib as usize).min(n - 1)] {
                v = v.max(*a_i);
            }
        }
        out.push([r3(1.0 / (a * b).sqrt()), v]);
    }
    out.reverse();
    out
}

/// The plotted line: at most `columns` columns of equal time, each the smallest and largest value of its slice, a segment's first column marked.
fn decimate(segs: &[Segment], columns: usize) -> Vec<Column> {
    let columns = columns.clamp(1, MAX_COLUMNS);
    let total: usize = segs.iter().map(|s| s.t_ms.len()).sum();
    let mut out: Vec<Column> = Vec::new();
    if total <= columns {
        for s in segs {
            for (i, (t, v)) in s.t_ms.iter().zip(&s.ra_px).enumerate() {
                out.push(Column { t_ms: *t, min: r3(*v), max: r3(*v), start: i == 0 });
            }
        }
        return out;
    }
    let (t0, t1) = (segs.iter().filter_map(|s| s.t_ms.first().copied()).min().unwrap_or(0), segs.iter().filter_map(|s| s.t_ms.last().copied()).max().unwrap_or(0));
    let span = (t1 - t0).max(1) as f64;
    for s in segs {
        let mut cur: Option<(usize, Column)> = None;
        let mut first = true;
        for (t, v) in s.t_ms.iter().zip(&s.ra_px) {
            let k = ((((t - t0) as f64 / span) * columns as f64) as usize).min(columns - 1);
            match &mut cur {
                Some((ck, c)) if *ck == k => {
                    c.min = c.min.min(*v);
                    c.max = c.max.max(*v);
                }
                _ => {
                    if let Some((_, c)) = cur.take() {
                        out.push(c);
                    }
                    cur = Some((k, Column { t_ms: *t, min: *v, max: *v, start: first }));
                    first = false;
                }
            }
        }
        if let Some((_, c)) = cur {
            out.push(c);
        }
    }
    out.iter_mut().for_each(|c| {
        c.min = r3(c.min);
        c.max = r3(c.max);
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn gauss(&mut self, sigma: f64) -> f64 {
            let mut s = 0.0;
            for _ in 0..4 {
                self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s += ((self.0 >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
            }
            s * sigma * 0.866
        }
    }

    /// Unguided frames of `span_s` seconds at `step_s`: the sinusoids `(period s, amplitude px)` plus noise, every `gap_every`-th run of ten lost.
    fn frames(span_s: f64, step_s: f64, waves: &[(f64, f64)], noise: f64, lose: impl Fn(usize) -> bool) -> Vec<Frame> {
        let mut rng = Rng(11);
        (0..(span_s / step_s) as usize)
            .map(|i| {
                let t = i as f64 * step_s;
                let v: f64 = waves.iter().map(|(p, a)| a * (2.0 * std::f64::consts::PI * t / p + 0.7).sin()).sum::<f64>() + rng.gauss(noise);
                Frame { t_ms: 1_000_000 + (t * 1000.0) as i64, ra_px: (!lose(i)).then_some(v), ra_ms: 0.0, settling: false }
            })
            .collect()
    }

    fn peak_near(p: &Periodic, period: f64) -> Option<&Peak> {
        p.peaks.iter().find(|k| (k.period_s - period).abs() / period < 0.05)
    }

    #[test]
    fn known_sinusoids_with_noise_and_gaps_are_found_within_two_and_ten_percent() {
        let fr = frames(3600.0, 2.0, &[(432.0, 3.0), (150.0, 1.2)], 0.5, |i| (i / 10) % 7 == 3);
        let segs = reconstruct(&fr, 1.0, true);
        let p = analyse(&segs, 1.0, Some(1.5), 600);
        assert!(p.available, "{p:?}");
        let a = peak_near(&p, 432.0).expect("432 s");
        assert!((a.period_s - 432.0).abs() / 432.0 < 0.02, "{a:?}");
        assert!((a.amp_px - 3.0).abs() / 3.0 < 0.10, "{a:?}");
        assert!((a.amp_arcsec.unwrap() - a.amp_px * 1.5).abs() < 0.01);
        let b = peak_near(&p, 150.0).expect("150 s");
        assert!((b.period_s - 150.0).abs() / 150.0 < 0.02, "{b:?}");
        assert!((b.amp_px - 1.2).abs() / 1.2 < 0.10, "{b:?}");
        // the shares: A^2 / 2 of a variance of (9 + 1.44) / 2 + noise
        eprintln!("432 s: {a:?}\n150 s: {b:?}");
        assert!(a.share > 0.7 && a.share < 0.9, "{a:?}");
        assert_eq!(p.peaks[0].period_s, a.period_s, "strongest first");
        assert!(p.peaks.len() <= 3, "{:?}", p.peaks);
        assert!(p.curve.len() == CURVE_POINTS && p.curve.windows(2).all(|w| w[0][0] < w[1][0]));
    }

    #[test]
    fn white_noise_gives_no_peak() {
        let fr = frames(3600.0, 2.0, &[], 1.0, |_| false);
        let p = analyse(&reconstruct(&fr, 1.0, true), 1.0, None, 600);
        assert!(p.available && p.peaks.is_empty(), "{:?}", p.peaks);
    }

    #[test]
    fn a_short_stretch_is_not_drawn_and_says_why() {
        let fr = frames(200.0, 2.0, &[(60.0, 2.0)], 0.1, |_| false);
        let p = analyse(&reconstruct(&fr, 1.0, true), 1.0, None, 600);
        assert!(!p.available);
        assert_eq!(p.reason, Some("too_short"));
        assert_eq!(analyse(&[], 1.0, None, 600).reason, Some("no_frames"));
    }

    #[test]
    fn the_corrections_are_undone_with_the_rate_and_the_sign_of_the_log() {
        // a mount whose own error is a sinusoid and a drift; a guider that answers each frame with a pulse of the error's sign (70 %), which
        // moves the error by -p * rate / 1000: the reconstruction must give the mount's own error back (up to its mean)
        let rate = 2.0; // px per second
        let truth = |i: usize| 2.0 * (i as f64 * 2.0 / 300.0 * 2.0 * std::f64::consts::PI).sin() + 0.01 * i as f64;
        let mut c = 0.0;
        let mut fr = Vec::new();
        for i in 0..300 {
            let e = truth(i) - c;
            let p = (0.7 * e / rate * 1000.0).round();
            c += p * rate / 1000.0;
            fr.push(Frame { t_ms: i as i64 * 2000, ra_px: Some(e), ra_ms: p, settling: false });
        }
        let segs = reconstruct(&fr, rate, true);
        assert_eq!(segs.len(), 1);
        let mean = (0..300).map(truth).sum::<f64>() / 300.0;
        for (i, v) in segs[0].ra_px.iter().enumerate() {
            assert!((v - (truth(i) - mean)).abs() < 0.01, "frame {i}: {v} vs {}", truth(i) - mean);
        }
        // guided, the error stays small; unguided it is what the mount did
        let guided = fr.iter().map(|f| f.ra_px.unwrap().abs()).fold(0.0, f64::max);
        let unguided = segs[0].ra_px.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(unguided > 2.0 * guided, "{unguided} vs {guided}");
        // the wrong rate gives another line: a rate is never guessed
        assert!(reconstruct(&fr, rate * 2.0, true)[0].ra_px.iter().zip(&segs[0].ra_px).any(|(a, b)| (a - b).abs() > 0.5));
    }

    #[test]
    fn settling_and_long_gaps_break_a_segment() {
        let mut fr = frames(1200.0, 2.0, &[(300.0, 1.0)], 0.1, |_| false);
        for f in fr.iter_mut().skip(200).take(5) {
            f.settling = true;
        }
        assert_eq!(reconstruct(&fr, 1.0, true).len(), 2);
        assert_eq!(reconstruct(&fr, 1.0, false).len(), 1);
        let mut gap = frames(1200.0, 2.0, &[(300.0, 1.0)], 0.1, |i| (300..400).contains(&i));
        assert_eq!(reconstruct(&gap, 1.0, true).len(), 2, "200 s without a star is a break");
        gap.truncate(10);
        assert!(reconstruct(&gap, 1.0, true).is_empty(), "a run under two minutes is dropped");
    }

    #[test]
    fn a_plot_is_at_most_as_wide_as_asked_and_keeps_the_extremes() {
        let fr = frames(3600.0, 2.0, &[(432.0, 3.0)], 0.2, |_| false);
        let segs = reconstruct(&fr, 1.0, true);
        let p = analyse(&segs, 1.0, None, 300);
        assert!(p.columns.len() <= 301 && p.columns[0].start);
        let top = segs[0].ra_px.iter().fold(f64::MIN, |m, v| m.max(*v));
        assert!((p.columns.iter().map(|c| c.max).fold(f64::MIN, f64::max) - top).abs() < 0.002);
    }

    /// `cargo test -p skyctl-tracking --lib eight_hour -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn eight_hour_stretch_time() {
        let fr = frames(8.0 * 3600.0, 2.0, &[(432.0, 3.0), (150.0, 1.2)], 0.5, |i| (i / 10) % 7 == 3);
        let t = std::time::Instant::now();
        let p = analyse(&reconstruct(&fr, 1.0, true), 1.0, None, 800);
        eprintln!("{} frames: {:?}, {} peaks", fr.len(), t.elapsed(), p.peaks.len());
    }
}
