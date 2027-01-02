// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm_lowpass2.cpp (`reset`, `result`, the setters and their ranges). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team. The licence conditions and the disclaimer are in
// LICENSE.phd2 at the repository root; see the header of `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.

//! PHD2's Low-pass 2 algorithm: the slope of the last ten errors times the number of them and the aggressiveness (a percentage), never
//! against the error's sign and never more than the input; a large error clears the history, and so do four corrections in a row that were
//! cut to the input.

use super::{AlgoTrace, AxisAlgorithm};
use crate::phd2::mutant::Mutant;
use crate::phd2::stats::WindowedAxisStats;

const DEFAULT_MIN_MOVE: f64 = 0.2;
const DEFAULT_AGGRESSIVENESS: f64 = 80.0;
const HISTORY_SIZE: usize = 10;

#[derive(Clone, Debug)]
pub struct LowPass2 {
    min_move: f64,
    aggressiveness: f64,
    stats: WindowedAxisStats,
    time_base: f64,
    rejects: u32,
    mutant: Option<Mutant>,
}

impl Default for LowPass2 {
    fn default() -> Self {
        LowPass2::new()
    }
}

impl LowPass2 {
    /// With PHD2's defaults (minimum move 0.2 px, aggressiveness 80 %).
    pub fn new() -> LowPass2 {
        LowPass2 {
            min_move: DEFAULT_MIN_MOVE,
            aggressiveness: DEFAULT_AGGRESSIVENESS,
            stats: WindowedAxisStats::new(HISTORY_SIZE),
            time_base: 0.0,
            rejects: 0,
            mutant: None,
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

    /// `SetAggressiveness`: a negative value is refused. PHD2 then writes the default into its profile but leaves the value in use as it
    /// was (the assignment goes to a local variable), and that is kept here.
    pub fn set_aggressiveness(&mut self, v: f64) -> bool {
        if v < 0.0 {
            true
        } else {
            self.aggressiveness = v;
            false
        }
    }
}

impl AxisAlgorithm for LowPass2 {
    fn name(&self) -> &'static str {
        "Low-pass 2"
    }

    fn result(&mut self, input: f64) -> f64 {
        self.stats.add(self.time_base, input); // auto-windowed
        self.time_base += 1.0;
        let numpts = self.stats.count();
        let attenuation = self.aggressiveness / 100.0;
        let min_pts = if self.mutant == Some(Mutant::LowPass2FiveValues) {
            5
        } else {
            4
        };
        let mut d_return;
        if numpts < min_pts {
            d_return = input * attenuation; // don't fall behind while we are figuring things out
        } else {
            let outlier = if self.mutant == Some(Mutant::LowPass2OutlierGe) {
                input.abs() >= 4.0 * self.min_move
            } else {
                input.abs() > 4.0 * self.min_move
            };
            if outlier {
                // outlier deflection: dump the history
                d_return = input * attenuation;
                self.reset();
            } else {
                let (new_slope, _) = self.stats.linear_fit();
                d_return = new_slope * numpts as f64 * attenuation;
                // don't return a result that will push the star further in the wrong direction
                if input * d_return < 0.0 {
                    d_return = 0.0;
                }
            }
        }
        if d_return.abs() > input.abs() {
            // keep guide pulses below the magnitude of the last deflection
            d_return = input * attenuation;
            self.rejects += 1;
            let limit_hit = if self.mutant == Some(Mutant::LowPass2RejectsGe) {
                self.rejects >= 3
            } else {
                self.rejects > 3
            };
            if limit_hit {
                // 3 in a row: the slope is not useful
                self.reset();
            }
        } else {
            self.rejects = 0;
        }
        let under = if self.mutant == Some(Mutant::LowPass2MinMoveLe) {
            input.abs() <= self.min_move
        } else {
            input.abs() < self.min_move
        };
        if under {
            d_return = 0.0;
        }
        d_return
    }

    fn reset(&mut self) {
        self.stats.clear();
        self.time_base = 0.0;
        self.rejects = 0;
    }

    fn min_move(&self) -> f64 {
        self.min_move
    }

    fn set_param(&mut self, name: &str, value: f64) -> bool {
        let err = match name {
            "minMove" => self.set_min_move(value),
            "aggressiveness" => self.set_aggressiveness(value),
            _ => true,
        };
        !err
    }

    fn get_param(&self, name: &str) -> Option<f64> {
        match name {
            "minMove" => Some(self.min_move),
            "aggressiveness" => Some(self.aggressiveness),
            _ => None,
        }
    }

    fn param_names(&self) -> &'static [&'static str] {
        &["minMove", "aggressiveness"]
    }

    fn trace(&self) -> AlgoTrace {
        AlgoTrace {
            window: Some(self.stats.count()),
            rejects: Some(self.rejects),
            ..AlgoTrace::default()
        }
    }

    fn set_mutant(&mut self, m: Option<Mutant>) {
        self.mutant = m;
    }

    fn boxed_clone(&self) -> Box<dyn AxisAlgorithm> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_three_frames_are_the_attenuated_input() {
        let mut a = LowPass2::new();
        assert_eq!(a.result(1.0), 0.8);
        assert_eq!(a.result(1.0), 0.8);
        assert_eq!(a.result(1.0), 0.8);
    }

    #[test]
    fn an_outlier_clears_the_history() {
        let mut a = LowPass2::new();
        for _ in 0..5 {
            a.result(0.3);
        }
        assert!(a.trace().window.unwrap() >= 4);
        // 4 x 0.2 = 0.8: larger than that is an outlier
        assert_eq!(a.result(2.0), 2.0 * 0.8);
        assert_eq!(a.trace().window, Some(0));
    }

    #[test]
    fn a_refused_aggressiveness_keeps_the_value_in_use_as_phd2_does() {
        let mut a = LowPass2::new();
        assert!(a.set_param("aggressiveness", 50.0));
        assert!(!a.set_param("aggressiveness", -1.0));
        assert_eq!(a.get_param("aggressiveness"), Some(50.0));
        assert!(!a.set_param("minMove", -1.0) && a.get_param("minMove") == Some(0.2));
    }
}
