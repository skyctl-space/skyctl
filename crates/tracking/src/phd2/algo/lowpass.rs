// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm_lowpass.cpp (`reset`, `result`, the setters and their ranges). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team. The licence conditions and the disclaimer are in
// LICENSE.phd2 at the repository root; see the header of `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.

//! PHD2's Low-pass algorithm: the median of the last eleven errors (the window starts filled with zeros) plus the slope of the last ten
//! times a weight, never more than the input itself, and nothing under the minimum move.

use super::{AlgoTrace, AxisAlgorithm};
use crate::phd2::mutant::Mutant;
use crate::phd2::stats::WindowedAxisStats;

const DEFAULT_MIN_MOVE: f64 = 0.2;
const DEFAULT_SLOPE_WEIGHT: f64 = 5.0;
const HISTORY_SIZE: usize = 10;

#[derive(Clone, Debug)]
pub struct LowPass {
    min_move: f64,
    slope_weight: f64,
    stats: WindowedAxisStats,
    time_base: f64,
    mutant: Option<Mutant>,
}

impl Default for LowPass {
    fn default() -> Self {
        LowPass::new()
    }
}

impl LowPass {
    /// With PHD2's defaults (minimum move 0.2 px, slope weight 5), the window filled with zeros.
    pub fn new() -> LowPass {
        let mut a = LowPass {
            min_move: DEFAULT_MIN_MOVE,
            slope_weight: DEFAULT_SLOPE_WEIGHT,
            stats: WindowedAxisStats::new(0),
            time_base: 0.0,
            mutant: None,
        };
        a.refill();
        a
    }

    fn refill(&mut self) {
        self.stats.clear();
        self.time_base = 0.0;
        // needs to be zero filled to start
        let n = if self.mutant == Some(Mutant::LowPassWindowNine) {
            HISTORY_SIZE - 1
        } else {
            HISTORY_SIZE
        };
        while self.stats.count() < n {
            self.stats.add(self.time_base, 0.0);
            self.time_base += 1.0;
        }
    }

    /// `SetMinMove`: a negative value is refused and the default is used.
    pub fn set_min_move(&mut self, v: f64) -> bool {
        if v < 0.0 {
            self.min_move = DEFAULT_MIN_MOVE;
            true
        } else {
            self.min_move = v;
            false
        }
    }

    /// `SetSlopeWeight`: a negative value is refused and the default is used.
    pub fn set_slope_weight(&mut self, v: f64) -> bool {
        if v < 0.0 {
            self.slope_weight = DEFAULT_SLOPE_WEIGHT;
            true
        } else {
            self.slope_weight = v;
            false
        }
    }
}

impl AxisAlgorithm for LowPass {
    fn name(&self) -> &'static str {
        "Low-pass"
    }

    fn result(&mut self, input: f64) -> f64 {
        // manual trimming of the window (instead of auto-size) is PHD2's, for backward compatibility with its original algorithm
        self.stats.add(self.time_base, input);
        self.time_base += 1.0;
        let median = self.stats.median();
        self.stats.remove_oldest();
        let (slope, _intercept) = self.stats.linear_fit();
        let mut d = median + self.slope_weight * slope;
        if d.abs() > input.abs() {
            d = input;
        }
        let under = if self.mutant == Some(Mutant::LowPassMinMoveLe) {
            input.abs() <= self.min_move
        } else {
            input.abs() < self.min_move
        };
        if under {
            d = 0.0;
        }
        d
    }

    fn reset(&mut self) {
        self.refill();
    }

    fn min_move(&self) -> f64 {
        self.min_move
    }

    fn set_param(&mut self, name: &str, value: f64) -> bool {
        let err = match name {
            "minMove" => self.set_min_move(value),
            "slopeWeight" => self.set_slope_weight(value),
            _ => true,
        };
        !err
    }

    fn get_param(&self, name: &str) -> Option<f64> {
        match name {
            "minMove" => Some(self.min_move),
            "slopeWeight" => Some(self.slope_weight),
            _ => None,
        }
    }

    fn param_names(&self) -> &'static [&'static str] {
        &["minMove", "slopeWeight"]
    }

    fn trace(&self) -> AlgoTrace {
        AlgoTrace {
            window: Some(self.stats.count()),
            ..AlgoTrace::default()
        }
    }

    fn set_mutant(&mut self, m: Option<Mutant>) {
        self.mutant = m;
        self.refill();
    }

    fn boxed_clone(&self) -> Box<dyn AxisAlgorithm> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_with_ten_zeros_and_a_small_input_is_left_alone() {
        let mut a = LowPass::new();
        assert_eq!(a.trace().window, Some(10));
        // under the minimum move
        assert_eq!(a.result(0.1), 0.0);
        assert_eq!(a.trace().window, Some(10));
    }

    #[test]
    fn a_result_never_exceeds_the_input() {
        let mut a = LowPass::new();
        a.set_param("slopeWeight", 100.0);
        for i in 0..50 {
            let x = (i % 7) as f64 - 3.0;
            let y = a.result(x);
            assert!(y.abs() <= x.abs(), "{x} -> {y}");
        }
    }

    #[test]
    fn a_refused_value_is_replaced_as_phd2_does() {
        let mut a = LowPass::new();
        assert!(!a.set_param("minMove", -1.0) && a.get_param("minMove") == Some(0.2));
        assert!(!a.set_param("slopeWeight", -1.0) && a.get_param("slopeWeight") == Some(5.0));
        assert!(!a.set_param("aggression", 1.0));
    }
}
