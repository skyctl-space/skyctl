// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm_zfilter.cpp (`reset`, `result`, `BuildFilter`, the setters and their ranges). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team. The licence conditions and the disclaimer are in
// LICENSE.phd2 at the repository root; see the header of `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.
//
// The filter coefficients are NOT PHD2's: PHD2 takes its Bessel poles from a printed table (A. J. Fisher's mkfilter) and designs the
// filter from them. SkyCtl derives the poles and the coefficients itself from the definition of the filters (`zfilter_design.rs`); the
// golden vectors of PHD2 are only compared with.

//! PHD2's ZFilter algorithm: an order-4 low-pass filter (a Bessel filter, or a Butterworth one for a short corner period) over the
//! star's position as it would be without the corrections made so far; the output is what the filter says minus what has been corrected.
//! A result under the minimum move is zero.

use super::{AlgoTrace, AxisAlgorithm};
use crate::phd2::mutant::Mutant;
use crate::phd2::zfilter_design::{design, Design, Filter};

const DEFAULT_MIN_MOVE: f64 = 0.1;
const DEFAULT_EXP_FACTOR: f64 = 2.0;
/// PHD2 always builds a filter of order 4.
const ORDER: usize = 4;

#[derive(Clone, Debug)]
pub struct ZFilter {
    min_move: f64,
    exp_factor: f64,
    filter: Filter,
    /// The newest reading first (`m_xv`) and the newest result first (`m_yv`), as many as there are coefficients.
    xv: Vec<f64>,
    yv: Vec<f64>,
    /// The sum of every correction issued (`m_sumCorr`).
    sum_corr: f64,
    mutant: Option<Mutant>,
}

impl Default for ZFilter {
    fn default() -> Self {
        ZFilter::new()
    }
}

impl ZFilter {
    /// With PHD2's defaults (minimum move 0.1 px, exposure factor 2).
    pub fn new() -> ZFilter {
        let mut a = ZFilter { min_move: DEFAULT_MIN_MOVE, exp_factor: DEFAULT_EXP_FACTOR, filter: design(Design::Bessel, ORDER, 1.0 / 8.0), xv: vec![], yv: vec![], sum_corr: 0.0, mutant: None };
        a.build_filter();
        a
    }

    /// `BuildFilter`: the corner period is four times the exposure factor; under 6 the filter is a Butterworth one, else a Bessel one. It
    /// ends with `reset`, so every setter forgets what the filter remembers.
    fn build_filter(&mut self) {
        let corner = self.exp_factor * 4.0;
        let short = if self.mutant == Some(Mutant::ZFilterCornerLe) { corner <= 6.0 } else { corner < 6.0 };
        let kind = if short { Design::Butterworth } else { Design::Bessel };
        self.filter = design(kind, ORDER, 1.0 / corner);
        self.reset();
    }

    /// `SetMinMove`: a negative value is refused and the default is used; the filter is rebuilt (and so reset) either way.
    pub fn set_min_move(&mut self, v: f64) -> bool {
        let err = v < 0.0;
        self.min_move = if err { DEFAULT_MIN_MOVE } else { v };
        self.build_filter();
        err
    }

    /// `SetExpFactor`: under 1 is refused and the default is used; the filter is rebuilt (and so reset) either way.
    pub fn set_exp_factor(&mut self, v: f64) -> bool {
        let err = if self.mutant == Some(Mutant::ZFilterExpFactorLe) { v <= 1.0 } else { v < 1.0 };
        self.exp_factor = if err { DEFAULT_EXP_FACTOR } else { v };
        self.build_filter();
        err
    }

    /// The filter in use (its coefficients, its gain and which design it is), for the tests and the log.
    pub fn filter(&self) -> &Filter {
        &self.filter
    }
}

impl AxisAlgorithm for ZFilter {
    fn name(&self) -> &'static str {
        "ZFilter"
    }

    fn result(&mut self, input: f64) -> f64 {
        // add the total guide output to the input to get the uncorrected waveform, and shift the readings and the results
        self.xv.insert(0, (input + self.sum_corr) / self.filter.gain);
        self.xv.pop();
        self.yv.insert(0, 0.0);
        self.yv.pop();
        // the filtered value
        for i in 0..self.filter.x.len() {
            self.yv[0] += self.xv[i] * self.filter.x[i];
        }
        for i in 1..self.filter.y.len() {
            self.yv[0] += self.yv[i] * self.filter.y[i];
        }
        // the difference from the uncorrected waveform
        let mut d = self.yv[0] - self.sum_corr;
        if d.abs() < self.min_move {
            if self.mutant == Some(Mutant::ZFilterSumsUnderMinMove) {
                self.sum_corr += d;
            }
            d = 0.0;
        }
        self.sum_corr += d;
        d
    }

    fn reset(&mut self) {
        self.xv = vec![0.0; self.filter.x.len()];
        self.yv = vec![0.0; self.filter.y.len()];
        self.sum_corr = 0.0;
    }

    fn min_move(&self) -> f64 {
        self.min_move
    }

    fn set_param(&mut self, name: &str, value: f64) -> bool {
        let err = match name {
            "minMove" => self.set_min_move(value),
            "expFactor" => self.set_exp_factor(value),
            _ => true,
        };
        !err
    }

    fn get_param(&self, name: &str) -> Option<f64> {
        match name {
            "minMove" => Some(self.min_move),
            "expFactor" => Some(self.exp_factor),
            _ => None,
        }
    }

    fn param_names(&self) -> &'static [&'static str] {
        &["minMove", "expFactor"]
    }

    fn trace(&self) -> AlgoTrace {
        AlgoTrace { sum_corr: Some(self.sum_corr), ..AlgoTrace::default() }
    }

    fn set_mutant(&mut self, m: Option<Mutant>) {
        self.mutant = m;
        self.build_filter();
    }

    fn boxed_clone(&self) -> Box<dyn AxisAlgorithm> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_error_is_corrected_in_the_end_and_the_sum_follows() {
        let mut a = ZFilter::new();
        assert!(a.set_param("minMove", 0.0));
        let mut sum = 0.0;
        for _ in 0..200 {
            // the star sits 1 px away from where the corrections so far have put it
            sum += a.result(1.0 - sum);
        }
        assert!((sum - 1.0).abs() < 1e-6, "{sum}");
        assert_eq!(a.trace().sum_corr, Some(sum));
    }

    #[test]
    fn a_result_under_the_minimum_move_is_zero_and_not_summed() {
        let mut a = ZFilter::new();
        a.set_param("minMove", 5.0);
        assert_eq!(a.result(0.3), 0.0);
        assert_eq!(a.trace().sum_corr, Some(0.0));
    }

    #[test]
    fn a_refused_value_is_replaced_as_phd2_does_and_every_setter_resets() {
        let mut a = ZFilter::new();
        assert!(!a.set_param("expFactor", 0.5) && a.get_param("expFactor") == Some(2.0));
        assert!(!a.set_param("minMove", -1.0) && a.get_param("minMove") == Some(0.1));
        a.set_param("minMove", 0.0);
        a.result(3.0);
        assert_ne!(a.trace().sum_corr, Some(0.0));
        a.set_param("minMove", 0.0);
        assert_eq!(a.trace().sum_corr, Some(0.0), "the filter is rebuilt and reset");
    }

    #[test]
    fn the_corner_period_of_six_is_where_the_design_changes() {
        let mut a = ZFilter::new();
        a.set_param("expFactor", 1.49);
        assert_eq!(a.filter().design, Design::Butterworth);
        a.set_param("expFactor", 1.5);
        assert_eq!(a.filter().design, Design::Bessel);
    }
}
