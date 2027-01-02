//! The arithmetic of autofocus on stars, pure (numbers in, numbers out): the V-curve fit and the plan of a sweep that takes up the focuser's backlash.
//!
//! A star's half-flux radius against the focuser's position is a hyperbola, `hfr^2 = h0^2 + k^2 (x - x0)^2`, so `hfr^2` against `x` is a parabola and
//! the fit is a linear least squares in `hfr^2` (`x0` is the best focus, `h0` the radius there). A measurement that is far off the curve (a cloud, a
//! satellite trail, a frame that lost its stars) is dropped one at a time, the worst first, while enough points remain on both sides. A sweep that has no
//! points on both sides of the minimum is refused: the best focus is outside it and the answer would be a guess. Used by the focus run
//! (`starfocus.rs`, wired in a later step); this file touches no device.

/// One measurement of a sweep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub position: f64,
    /// Half-flux radius in pixels.
    pub hfr: f64,
    /// Stars the number is the median of (a sample of fewer than `MIN_STARS` is left out).
    pub stars: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Position of the best focus (focuser steps).
    pub best: f64,
    /// The radius there (pixels).
    pub hfr_at_best: f64,
    /// Slope of the arms (pixels per step), about `k`.
    pub slope: f64,
    /// RMS of the residuals (pixels of HFR) over the points kept.
    pub rms: f64,
    /// The points that were left out, as indexes into the `samples` given.
    pub dropped: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CurveError {
    /// Fewer than 5 usable points.
    TooFew,
    /// The curve does not bend like a focus curve (flat, or opening downwards).
    Flat,
    /// The minimum is outside the sweep, or one side of it has fewer than 2 points: `below` says which side is missing (true: the sweep never went
    /// below the minimum, so the best focus is at a lower position).
    OneSided { below: bool },
}

pub const MIN_STARS: u32 = 4;
const MIN_POINTS: usize = 5;
/// A point is an outlier when its residual is over this many times the robust scale of the residuals.
const OUTLIER_K: f64 = 3.5;

fn solve3(m: [[f64; 4]; 3]) -> Option<[f64; 3]> {
    let mut a = m;
    for c in 0..3 {
        let p = (c..3).max_by(|&i, &j| a[i][c].abs().partial_cmp(&a[j][c].abs()).unwrap_or(std::cmp::Ordering::Equal))?;
        if a[p][c].abs() < 1e-12 { return None }
        a.swap(c, p);
        for r in 0..3 {
            if r != c {
                let f = a[r][c] / a[c][c];
                for k in c..4 { a[r][k] -= f * a[c][k] }
            }
        }
    }
    Some([a[0][3] / a[0][0], a[1][3] / a[1][1], a[2][3] / a[2][2]])
}

/// Least squares `y = a u^2 + b u + c` with `u` centred and scaled for the numbers' sake: `(a, b, c)` in `u`, with `u = (x - x0) / s`.
fn parabola(pts: &[(f64, f64)], x0: f64, s: f64) -> Option<[f64; 3]> {
    let (mut s1, mut s2, mut s3, mut s4, mut t0, mut t1, mut t2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &(x, y) in pts {
        let u = (x - x0) / s;
        s1 += u; s2 += u * u; s3 += u.powi(3); s4 += u.powi(4);
        t0 += y; t1 += u * y; t2 += u * u * y;
    }
    solve3([[s4, s3, s2, t2], [s3, s2, s1, t1], [s2, s1, pts.len() as f64, t0]])
}

fn median(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n == 0 { 0.0 } else if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// One fit over the points given (indexes into `samples`): `(best, h0 squared, k squared)` or why not.
fn fit_once(samples: &[Sample], idx: &[usize]) -> Result<(f64, f64, f64), CurveError> {
    let pts: Vec<(f64, f64)> = idx.iter().map(|&i| (samples[i].position, samples[i].hfr * samples[i].hfr)).collect();
    let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.0), h.max(p.0)));
    let s = (hi - lo).max(1.0);
    let x0 = (lo + hi) / 2.0;
    let [a, b, c] = parabola(&pts, x0, s).ok_or(CurveError::Flat)?;
    if !(a > 1e-9) { return Err(CurveError::Flat) }
    let uv = -b / (2.0 * a);
    let best = x0 + uv * s;
    let h0sq = c - b * b / (4.0 * a);
    if !(h0sq > 0.0) { return Err(CurveError::Flat) }
    Ok((best, h0sq, a / (s * s)))
}

/// Where the best focus is, from the samples of one sweep (any order). Points with too few stars are left out first, then outliers.
pub fn fit(samples: &[Sample]) -> Result<Fit, CurveError> {
    let mut idx: Vec<usize> = (0..samples.len()).filter(|&i| samples[i].stars >= MIN_STARS && samples[i].hfr.is_finite() && samples[i].hfr > 0.0).collect();
    let mut dropped: Vec<usize> = (0..samples.len()).filter(|i| !idx.contains(i)).collect();
    if idx.len() < MIN_POINTS { return Err(CurveError::TooFew) }
    // far from the focus the size of a star stops growing (the blur saturates, stars merge), so the wings of a wide sweep are flatter than the curve and
    // can make the fit bend the wrong way: when the fit is refused, the largest star size is left out and it is tried again, down to the least points
    loop {
        match fit_points(samples, idx.clone(), dropped.clone()) {
            Err(CurveError::Flat | CurveError::OneSided { .. }) if idx.len() > MIN_POINTS => {
                let Some(&worst) = idx.iter().max_by(|&&a, &&b| samples[a].hfr.partial_cmp(&samples[b].hfr).unwrap_or(std::cmp::Ordering::Equal)) else { return Err(CurveError::TooFew) };
                idx.retain(|&j| j != worst);
                dropped.push(worst);
            }
            r => return r,
        }
    }
}

fn fit_points(samples: &[Sample], mut idx: Vec<usize>, mut dropped: Vec<usize>) -> Result<Fit, CurveError> {
    loop {
        let (best, h0sq, ksq) = fit_once(samples, &idx)?;
        // the worst point is found by leaving each one out: a wild point drags the fit toward itself, so its own residual to the fit with it is small
        // while its residual to the fit without it is large
        if idx.len() > MIN_POINTS {
            let mut worst: Option<(usize, f64, f64)> = None; // (index, residual without it, scale of the others)
            for &i in &idx {
                let rest: Vec<usize> = idx.iter().copied().filter(|&j| j != i).collect();
                let Ok((b2, h2, k2)) = fit_once(samples, &rest) else { continue };
                let model = |j: usize| (h2 + k2 * (samples[j].position - b2).powi(2)).sqrt();
                let mut abs: Vec<f64> = rest.iter().map(|&j| (samples[j].hfr - model(j)).abs()).collect();
                let scale = (1.4826 * median(&mut abs)).max(0.02 * h2.sqrt()).max(1e-6);
                let r = (samples[i].hfr - model(i)).abs();
                if worst.map_or(true, |w| r / scale > w.1 / w.2) { worst = Some((i, r, scale)) }
            }
            if let Some((i, r, scale)) = worst {
                if r > OUTLIER_K * scale {
                    idx.retain(|&j| j != i);
                    dropped.push(i);
                    continue;
                }
            }
        }
        let resid: Vec<f64> = idx.iter().map(|&i| samples[i].hfr - (h0sq + ksq * (samples[i].position - best).powi(2)).sqrt()).collect();
        // both sides of the minimum need two points, and the minimum must be inside what was measured
        let below = idx.iter().filter(|&&i| samples[i].position < best).count();
        let above = idx.iter().filter(|&&i| samples[i].position > best).count();
        if below < 2 { return Err(CurveError::OneSided { below: true }) }
        if above < 2 { return Err(CurveError::OneSided { below: false }) }
        let rms = (resid.iter().map(|r| r * r).sum::<f64>() / resid.len() as f64).sqrt();
        dropped.sort_unstable();
        return Ok(Fit { best, hfr_at_best: h0sq.sqrt(), slope: ksq.sqrt(), rms, dropped });
    }
}

/// How many times the radius at the minimum the arms of the curve reach at the ends of a sweep that suits the setup: stars that are three times as wide are
/// still measured (they are not merged into one blob) and the curve is bent clearly enough to put the minimum between two points on each side.
pub const WING_RATIO: f64 = 3.0;

/// The width of a star sweep (steps, end to end) that suits the setup this fit came from: the arms reach `WING_RATIO` times the radius at the minimum at
/// `x0 +- w`, with `hfr^2 = h0^2 + k^2 (x - x0)^2`, so `w = sqrt(WING_RATIO^2 - 1) * h0 / k` and the span is `2 w`. `None` when the numbers are not usable.
pub fn sweep_span_for(fit: &Fit) -> Option<u32> {
    if !(fit.slope.is_finite() && fit.slope > 1e-9 && fit.hfr_at_best.is_finite() && fit.hfr_at_best > 0.0) { return None }
    let w = (WING_RATIO * WING_RATIO - 1.0).sqrt() * fit.hfr_at_best / fit.slope;
    (w.is_finite() && w >= 1.0).then(|| (2.0 * w).round().min(u32::MAX as f64) as u32)
}

/// The radius the result of a sweep may be worse than where the run began and still count as no worse: one standard deviation of the difference of two
/// pictures that each scatter as the sweep's own points do around their curve (`fit.rms`, in pixels of radius), `sqrt(2) * rms`. Where the sweep fitted
/// perfectly the margin is nothing.
pub fn no_worse_margin(fit: &Fit) -> f64 {
    if fit.rms.is_finite() && fit.rms > 0.0 { std::f64::consts::SQRT_2 * fit.rms } else { 0.0 }
}

/// The moves of a sweep that always arrives from below: a first move below the start by the backlash plus a margin, then `points` positions rising over
/// `span`, centred on `centre`, kept inside `0..=max`.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepPlan {
    pub lead_in: u32,
    pub positions: Vec<u32>,
}

pub fn plan_sweep(centre: u32, span: u32, points: u32, max: u32, backlash: u32) -> SweepPlan {
    let n = points.max(2) as i64;
    let span = (span as i64).min(max as i64);
    let lo = (centre as i64 - span / 2).clamp(0, max as i64 - span);
    let positions: Vec<u32> = (0..n).map(|i| (lo + span * i / (n - 1)) as u32).collect();
    let lead_in = positions[0].saturating_sub(backlash + span as u32 / 20 + 10);
    SweepPlan { lead_in, positions }
}

/// The two moves that put the focuser on the best position from below: one under it by the backlash plus a margin, then up to it.
pub fn final_approach(best: u32, backlash: u32, max: u32) -> (u32, u32) {
    (best.saturating_sub(backlash + 50), best.min(max))
}

/// Whether a sweep that was refused is worth another, wider one, and where it should centre: moves the centre one span toward the missing side.
pub fn recentre_after(err: &CurveError, centre: u32, span: u32, max: u32) -> Option<u32> {
    match err {
        CurveError::OneSided { below: true } => Some(centre.saturating_sub(span / 2)),
        CurveError::OneSided { below: false } => Some((centre + span / 2).min(max)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(best: f64, h0: f64, k: f64, x: f64) -> f64 { (h0 * h0 + k * k * (x - best).powi(2)).sqrt() }
    fn samples(best: f64, h0: f64, k: f64, xs: &[f64]) -> Vec<Sample> {
        xs.iter().map(|&x| Sample { position: x, hfr: curve(best, h0, k, x), stars: 40 }).collect()
    }
    const XS: [f64; 9] = [4000.0, 4100.0, 4200.0, 4300.0, 4400.0, 4500.0, 4600.0, 4700.0, 4800.0];

    #[test]
    fn the_sweep_span_puts_the_ends_at_three_times_the_minimum_radius_and_the_margin_is_the_scatter_of_a_difference() {
        let f = fit(&samples(4437.0, 1.9, 0.012, &XS)).unwrap();
        let span = sweep_span_for(&f).unwrap();
        // at the ends of that span the curve is at three times the radius of the minimum
        let end = curve(4437.0, 1.9, 0.012, 4437.0 + span as f64 / 2.0);
        assert!((end / 1.9 - WING_RATIO).abs() < 0.03, "{end} at {span}");
        assert!(no_worse_margin(&f) < 1e-6, "a perfect curve has no scatter");
        let mut noisy = f.clone();
        noisy.rms = 0.1;
        assert!((no_worse_margin(&noisy) - 0.1414).abs() < 0.001);
        noisy.slope = 0.0;
        assert_eq!(sweep_span_for(&noisy), None);
    }

    #[test]
    fn a_known_curve_gives_back_its_minimum() {
        let f = fit(&samples(4437.0, 1.9, 0.012, &XS)).unwrap();
        assert!((f.best - 4437.0).abs() < 0.5, "{}", f.best);
        assert!((f.hfr_at_best - 1.9).abs() < 0.01);
        assert!((f.slope - 0.012).abs() < 0.0005);
        assert!(f.dropped.is_empty() && f.rms < 1e-6);
    }

    #[test]
    fn a_sweep_whose_far_wing_flattens_is_told_the_focus_is_beyond_its_end() {
        // measured on the simulated star field (2026-12-22): the blur saturates far from the focus, so the wing is flatter than a hyperbola and the whole
        // curve used to be refused as flat; with the wing left out the minimum is found past the last point, which sends the sweep one half span up
        let pts = [(3600.0, 13.1, 9), (3733.0, 12.72, 12), (3866.0, 10.39, 10), (4000.0, 6.27, 20), (4133.0, 3.94, 36), (4266.0, 2.63, 46), (4400.0, 3.02, 39)];
        let s: Vec<Sample> = pts.iter().map(|&(position, hfr, stars)| Sample { position, hfr, stars }).collect();
        let e = fit(&s).unwrap_err();
        assert_eq!(e, CurveError::OneSided { below: false });
        assert_eq!(recentre_after(&e, 4000, 800, 10000), Some(4400));
    }

    #[test]
    fn a_noisy_curve_is_found_within_a_few_steps() {
        // deterministic pseudo noise of +-0.06 px
        let mut s = samples(4310.0, 2.0, 0.01, &XS);
        for (i, p) in s.iter_mut().enumerate() { p.hfr += 0.06 * (((i * 7 + 3) % 11) as f64 / 5.0 - 1.0) }
        let f = fit(&s).unwrap();
        assert!((f.best - 4310.0).abs() < 40.0, "{}", f.best);
    }

    #[test]
    fn one_wild_point_is_dropped_and_the_answer_stays() {
        let mut s = samples(4420.0, 1.8, 0.011, &XS);
        s[6].hfr += 4.0;
        let f = fit(&s).unwrap();
        assert_eq!(f.dropped, vec![6]);
        assert!((f.best - 4420.0).abs() < 1.0, "{}", f.best);
    }

    #[test]
    fn samples_with_too_few_stars_are_left_out() {
        let mut s = samples(4420.0, 1.8, 0.011, &XS);
        s[0].stars = 1;
        s[0].hfr = 9.0;
        let f = fit(&s).unwrap();
        assert!(f.dropped.contains(&0));
        assert!((f.best - 4420.0).abs() < 1.0);
    }

    #[test]
    fn one_sided_sweeps_say_which_way_to_go() {
        // the best is above every point: only the falling arm was measured
        let high = fit(&samples(5500.0, 1.9, 0.012, &XS));
        assert_eq!(high, Err(CurveError::OneSided { below: false }));
        // the best is under every point: only the rising arm
        let low = fit(&samples(3000.0, 1.9, 0.012, &XS));
        assert_eq!(low, Err(CurveError::OneSided { below: true }));
        assert_eq!(recentre_after(&CurveError::OneSided { below: true }, 4400, 800, 10000), Some(4000));
        assert_eq!(recentre_after(&CurveError::OneSided { below: false }, 4400, 800, 10000), Some(4800));
        assert_eq!(recentre_after(&CurveError::Flat, 4400, 800, 10000), None);
    }

    #[test]
    fn a_flat_line_and_too_few_points_are_refused() {
        let flat: Vec<Sample> = XS.iter().map(|&x| Sample { position: x, hfr: 3.0, stars: 30 }).collect();
        assert_eq!(fit(&flat), Err(CurveError::Flat));
        assert_eq!(fit(&samples(4400.0, 1.9, 0.012, &XS[..4])), Err(CurveError::TooFew));
    }

    #[test]
    fn the_sweep_rises_and_starts_below_its_first_position() {
        let p = plan_sweep(5000, 800, 7, 10000, 120);
        assert_eq!(p.positions.len(), 7);
        assert!(p.positions.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((p.positions[0], p.positions[6]), (4600, 5400));
        assert!(p.lead_in + 120 < p.positions[0]);
        // at the bottom of the range the lead-in is zero and the positions stay inside
        let q = plan_sweep(100, 800, 5, 10000, 120);
        assert_eq!((q.lead_in, q.positions[0], q.positions[4]), (0, 0, 800));
        // at the top
        let r = plan_sweep(9900, 800, 5, 10000, 120);
        assert_eq!(r.positions[4], 10000);
    }

    #[test]
    fn the_last_move_is_up_to_the_best_from_below() {
        assert_eq!(final_approach(5000, 120, 10000), (4830, 5000));
        assert_eq!(final_approach(30, 120, 10000), (0, 30));
    }
}
