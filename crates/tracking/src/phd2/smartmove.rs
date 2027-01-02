// The smart default minimum move and the Guiding Assistant's minimum-move recommendation, ported from PHD2
// (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause): src/guide_algorithm.cpp
// `GuideAlgorithm::SmartDefaultMinMove` (lines 64 to 69, and 71 onward for the unknown-optics 0.2), src/guiding_assistant.cpp
// `GuidingAsstWin::GetMinMoveRecs` (lines 1144 to 1278), src/guiding_stats.cpp `AxisStats` (`AddGuideInfo`, `GetSigma`,
// `GetLinearFitResults`) and `HighPassFilter`, `DescriptiveStats`. Copyright (c) 2006-2010 Craig Stark, (c) 2012 Bret McKee,
// (c) 2013-2019 Open PHD Guiding development team, (c) 2013-2020 Bruce Waddington.
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the conditions of
// PHD2's BSD 3-Clause licence are met: the copyright notice, the list of conditions and the disclaimer are kept (they are in
// LICENSE.phd2 at the repository root, installed in /usr/share/doc/skyctl/), and neither the name of the copyright holders nor the
// names of the contributors are used to endorse or promote this product. THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED (the full disclaimer is in LICENSE.phd2). SkyCtl is not
// affiliated with or endorsed by the PHD2 project.
//
// What is changed: Rust, no wxWidgets, no debug log; the series is an argument (PHD2 reads its dialog's Dec statistics); the image
// scale and the multi-star and encoder flags are arguments; PHD2's `catch (wxString)` (an entry that is not there) cannot happen here.

//! The minimum move that follows the image scale, and PHD2's recommendation after a Guiding Assistant run.

/// `GuideAlgorithm::SmartDefaultMinMove()` when the focal length is unknown: 0.2.
pub const UNKNOWN_OPTICS_MIN_MOVE: f64 = 0.2;

/// `GuideAlgorithm::SmartDefaultMinMove(focal, pixel, binning)` from the image scale (arc seconds a pixel): `max(0.1515 + 0.1548 / scale, 0.15)`,
/// PHD2's fit to empirical data over a range of scales.
pub fn smart_default_min_move(scale_arcsec_px: f64) -> f64 {
    (0.1515 + 0.1548 / scale_arcsec_px).max(0.15)
}

/// The smart default where the scale may be unknown (no optics set): 0.2, as PHD2.
pub fn smart_default_or_unknown(scale_arcsec_px: Option<f64>) -> f64 {
    match scale_arcsec_px.filter(|s| s.is_finite() && *s > 0.0) {
        Some(s) => smart_default_min_move(s),
        None => UNKNOWN_OPTICS_MIN_MOVE,
    }
}

/// PHD2's `HighPassFilter` (guiding_stats.cpp:185 to 218): the first value passes as it is.
#[derive(Clone, Copy, Debug)]
pub struct HighPassFilter {
    alpha: f64,
    count: u32,
    prev: f64,
    result: f64,
}

impl HighPassFilter {
    /// `alphaCutoff = CutoffPeriod / (CutoffPeriod + max(1, SamplePeriod))`; the Guiding Assistant uses a cutoff of 1 s.
    pub fn new(cutoff_period_s: f64, sample_period_s: f64) -> HighPassFilter {
        HighPassFilter { alpha: cutoff_period_s / (cutoff_period_s + sample_period_s.max(1.0)), count: 0, prev: 0.0, result: 0.0 }
    }

    pub fn add(&mut self, v: f64) -> f64 {
        if self.count == 0 {
            self.result = v;
        } else {
            self.result = self.alpha * (self.result + v - self.prev);
        }
        self.prev = v;
        self.count += 1;
        self.result
    }
}

/// PHD2's `DescriptiveStats` (guiding_stats.cpp:50 to 181), the mean and the sigma.
#[derive(Clone, Copy, Debug, Default)]
pub struct DescriptiveStats {
    count: u32,
    mean: f64,
    s: f64,
}

impl DescriptiveStats {
    pub fn add(&mut self, v: f64) {
        self.count += 1;
        if self.count == 1 {
            self.mean = v;
        } else {
            let new_mean = self.mean + (v - self.mean) / self.count as f64;
            self.s += (v - self.mean) * (v - new_mean);
            self.mean = new_mean;
        }
    }

    /// `GetSigma`: the sample standard deviation.
    pub fn sigma(&self) -> f64 {
        if self.count > 0 { (self.s / (self.count as f64 - 1.0)).sqrt() } else { 0.0 }
    }
}

/// PHD2's `AxisStats` as `GetMinMoveRecs` uses it: the entries and the running sums, in PHD2's order of addition.
#[derive(Clone, Debug, Default)]
struct AxisStats {
    entries: Vec<(f64, f64)>,
    sum_x: f64,
    sum_y: f64,
    sum_xy: f64,
    sum_x_sq: f64,
    sum_y_sq: f64,
}

impl AxisStats {
    fn add(&mut self, t: f64, pos: f64) {
        self.sum_x += t;
        self.sum_xy += t * pos;
        self.sum_x_sq += t * t;
        self.sum_y_sq += pos * pos;
        self.sum_y += pos;
        self.entries.push((t, pos));
    }

    fn clear(&mut self) {
        *self = AxisStats::default();
    }

    fn count(&self) -> usize {
        self.entries.len()
    }

    /// `GetSigma`.
    fn sigma(&self) -> f64 {
        let sz = self.entries.len();
        if sz > 1 {
            let n = sz as f64;
            let variance = (n * self.sum_y_sq - self.sum_y * self.sum_y) / (n * (n - 1.0));
            if variance >= 0.0 { variance.sqrt() } else { 0.0 }
        } else {
            0.0
        }
    }

    /// `GetLinearFitResults`: the sigma after the fitted line is removed (the fit's slope is not read here).
    fn corrected_sigma(&self) -> f64 {
        let n = self.entries.len();
        if n <= 1 {
            return 0.0;
        }
        let nv = n as f64;
        let slope = ((nv * self.sum_xy) - (self.sum_x * self.sum_y)) / ((nv * self.sum_x_sq) - (self.sum_x * self.sum_x));
        let intcpt = (self.sum_y - (slope * self.sum_x)) / nv;
        let (mut current_variance, mut current_mean) = (0.0, 0.0);
        for (inx, e) in self.entries.iter().enumerate() {
            let new_val = e.1 - (e.0 * slope + intcpt);
            if inx == 0 {
                current_mean = new_val;
            } else {
                let delta = new_val - current_mean;
                let new_mean = current_mean + delta / nv;
                current_variance += delta * delta;
                current_mean = new_mean;
            }
        }
        (current_variance / (nv - 1.0)).sqrt()
    }
}

/// `GetMinMoveRecs`'s inputs besides the series.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinMoveContext {
    /// Arc seconds a pixel of the guide camera.
    pub scale_arcsec_px: f64,
    /// PHD2 multiplies its estimate by 0.9 and lowers the floor to 0.05 px when the person had multi-star on (it measures with one star).
    pub multistar: bool,
    /// A mount with high-precision encoders takes 100 % of the Dec recommendation for RA, not 65 %.
    pub hp_encoders: bool,
}

const MEASUREMENT_WINDOW_SIZE: f64 = 120.0; // seconds
const WINDOW_ADJUSTMENT: f64 = MEASUREMENT_WINDOW_SIZE / 2.0;

/// The seeing estimate of `GetMinMoveRecs`: the smaller of the Dec sigma and the drift-corrected sigma, for the whole run when it is at most
/// 2.4 minutes, else the smallest over sliding, overlapping 2-minute windows (the final one counts from 1.6 minutes). `None` is PHD2's 1000,
/// its starting value, left when there are fewer than two entries.
pub fn seeing_estimate(dec_axis: &[(f64, f64)]) -> f64 {
    let mut best = 1000.0_f64;
    let Some(&(t_first, _)) = dec_axis.first() else { return best };
    let last_inx = dec_axis.len() - 1;
    let mut t_start = t_first;
    if dec_axis[last_inx].0 - t_start > 1.2 * MEASUREMENT_WINDOW_SIZE {
        let mut vals = AxisStats::default();
        let mut inx: usize = 0;
        loop {
            let val = dec_axis[inx];
            vals.add(val.0, val.1);
            if val.0 - t_start >= MEASUREMENT_WINDOW_SIZE || (inx == last_inx && val.0 - t_start >= 0.8 * MEASUREMENT_WINDOW_SIZE) {
                if vals.count() > 1 {
                    let simple = vals.sigma();
                    let corrected = vals.corrected_sigma();
                    if corrected < simple {
                        if corrected < best {
                            best = corrected;
                        }
                    } else {
                        best = best.min(simple);
                    }
                }
                // move the start of the next window earlier by 1 minute
                let target = val.0 - WINDOW_ADJUSTMENT;
                while inx > 0 && dec_axis[inx].0 > target {
                    inx -= 1;
                }
                t_start = dec_axis[inx].0;
                vals.clear();
            } else {
                inx += 1;
            }
            if inx > last_inx {
                break;
            }
        }
    } else if dec_axis.len() > 1 {
        let mut all = AxisStats::default();
        for e in dec_axis {
            all.add(e.0, e.1);
        }
        let simple = all.sigma();
        let corrected = all.corrected_sigma();
        best = if corrected < simple { corrected } else { simple };
    }
    best
}

/// What `GetMinMoveRecs` recommends, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinMoveRecs {
    pub ra: f64,
    pub dec: f64,
    /// The seeing estimate was not credible (over 1.25 arc seconds) and both are the smart default of the rig: PHD2 says it reverts.
    pub is_smart_default: bool,
}

/// `GuidingAsstWin::GetMinMoveRecs`: the recommended minimum moves (RA, Dec) in pixels from the Dec axis positions `(seconds, pixels)` of
/// a run. `smart_default` is what the recommendation falls back to (`SmartDefaultMinMove` of the rig) when the estimate is not credible.
pub fn min_move_recs(dec_axis: &[(f64, f64)], ctx: MinMoveContext, smart_default: f64) -> MinMoveRecs {
    let mut best = seeing_estimate(dec_axis);
    let multiplier_dec = if ctx.scale_arcsec_px < 1.5 { 1.28 } else { 1.65 };
    let mut floor: f64 = 0.1;
    if ctx.multistar {
        best *= 0.9;
        floor = 0.05;
    }
    let multiplier_ra = if ctx.hp_encoders { 1.0 } else { 0.65 };
    // round up to the next multiple of 0.05, but not below 0.05 px
    const UNIT: f64 = 0.05;
    let round_up = ((best * multiplier_dec / UNIT + 0.5).round() * UNIT).max(0.05);
    // a minimum move below 1.25 arc seconds is credible
    let credible = ctx.scale_arcsec_px * round_up <= 1.25;
    let dec = if credible { round_up } else { smart_default };
    MinMoveRecs { ra: floor.max(dec * multiplier_ra), dec, is_smart_default: !credible }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smart_default_follows_the_scale() {
        assert_eq!(smart_default_min_move(1.2), (0.1515_f64 + 0.1548 / 1.2).max(0.15));
        assert!((smart_default_min_move(1.2) - 0.2805).abs() < 1e-12);
        // a coarse scale ends just above the floor of 0.15
        assert!((smart_default_min_move(1e9) - 0.1515).abs() < 1e-8);
        assert_eq!(smart_default_or_unknown(None), 0.2);
        assert_eq!(smart_default_or_unknown(Some(0.0)), 0.2);
    }

    #[test]
    fn a_short_flat_run_recommends_a_multiple_of_a_twentieth_of_a_pixel() {
        let series: Vec<(f64, f64)> = (0..60).map(|i| (i as f64 * 2.0, if i % 2 == 0 { 0.2 } else { -0.2 })).collect();
        let MinMoveRecs { ra, dec, is_smart_default } = min_move_recs(&series, MinMoveContext { scale_arcsec_px: 1.0, multistar: false, hp_encoders: false }, 0.3);
        assert!(!is_smart_default);
        assert!((dec / 0.05 - (dec / 0.05).round()).abs() < 1e-9 && dec >= 0.05, "{dec}");
        assert_eq!(ra, (dec * 0.65).max(0.1));
    }

    #[test]
    fn an_estimate_that_is_not_credible_falls_back_to_the_smart_default() {
        // 3 px of noise at 2 "/px: 3 x 1.65 = 4.95 px, 9.9 " over the 1.25 " limit
        let series: Vec<(f64, f64)> = (0..60).map(|i| (i as f64 * 2.0, if i % 2 == 0 { 3.0 } else { -3.0 })).collect();
        let r = min_move_recs(&series, MinMoveContext { scale_arcsec_px: 2.0, multistar: false, hp_encoders: false }, 0.2);
        assert_eq!((r.ra, r.dec, r.is_smart_default), ((0.2_f64 * 0.65).max(0.1), 0.2, true));
    }

    #[test]
    fn one_sample_is_not_credible() {
        assert_eq!(seeing_estimate(&[(0.0, 1.0)]), 1000.0);
        assert_eq!(seeing_estimate(&[]), 1000.0);
    }

    #[test]
    fn the_high_pass_filter_passes_the_first_value_and_the_sigma_is_the_samples() {
        let mut f = HighPassFilter::new(1.0, 2.0);
        assert_eq!(f.add(5.0), 5.0);
        // alpha = 1 / (1 + 2)
        assert!((f.add(5.0) - 5.0 / 3.0).abs() < 1e-15);
        let mut s = DescriptiveStats::default();
        for v in [1.0, 2.0, 3.0, 4.0] {
            s.add(v);
        }
        assert!((s.sigma() - (5.0_f64 / 3.0).sqrt()).abs() < 1e-15);
    }
}
