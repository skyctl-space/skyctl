// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm_hysteresis.cpp (`result`, the setters and their ranges). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team. The licence conditions and the disclaimer are in
// LICENSE.phd2 at the repository root; see the header of `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.

//! PHD2's Hysteresis algorithm (its default for RA): a part of the last output is carried into this one, the result is scaled by the
//! aggressiveness, and an error under the minimum move is left alone.

use super::{AlgoTrace, AxisAlgorithm};
use crate::phd2::mutant::Mutant;

const DEFAULT_MIN_MOVE: f64 = 0.2;
const DEFAULT_HYSTERESIS: f64 = 0.1;
const DEFAULT_AGGRESSION: f64 = 0.7;
const MAX_AGGRESSION: f64 = 2.0;
const MAX_HYSTERESIS: f64 = 0.99;

#[derive(Clone, Debug)]
pub struct Hysteresis {
    min_move: f64,
    hysteresis: f64,
    aggression: f64,
    last_move: f64,
    mutant: Option<Mutant>,
}

impl Default for Hysteresis {
    fn default() -> Self {
        Hysteresis::new()
    }
}

impl Hysteresis {
    /// With PHD2's defaults (minimum move 0.2 px, hysteresis 10 %, aggressiveness 70 %).
    pub fn new() -> Hysteresis {
        Hysteresis { min_move: DEFAULT_MIN_MOVE, hysteresis: DEFAULT_HYSTERESIS, aggression: DEFAULT_AGGRESSION, last_move: 0.0, mutant: None }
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

    /// `SetHysteresis`: outside 0 to 0.99 is refused and clipped.
    pub fn set_hysteresis(&mut self, v: f64) -> bool {
        if !(0.0..=MAX_HYSTERESIS).contains(&v) {
            self.hysteresis = v.clamp(0.0, MAX_HYSTERESIS);
            true
        } else {
            self.hysteresis = v;
            false
        }
    }

    /// `SetAggression`: outside 0 to 2 is refused and the default is used. Setting it, even to the same value, forgets the last move.
    pub fn set_aggression(&mut self, v: f64) -> bool {
        let err = if !(0.0..=MAX_AGGRESSION).contains(&v) {
            self.aggression = DEFAULT_AGGRESSION;
            true
        } else {
            self.aggression = v;
            false
        };
        self.last_move = 0.0;
        err
    }
}

impl AxisAlgorithm for Hysteresis {
    fn name(&self) -> &'static str {
        "Hysteresis"
    }

    fn result(&mut self, input: f64) -> f64 {
        let mut d = (1.0 - self.hysteresis) * input + self.hysteresis * self.last_move;
        d *= self.aggression;
        let under = if self.mutant == Some(Mutant::HysteresisMinMoveLe) { input.abs() <= self.min_move } else { input.abs() < self.min_move };
        if under {
            d = 0.0;
        }
        self.last_move = d;
        d
    }

    fn reset(&mut self) {
        self.last_move = 0.0;
    }

    fn min_move(&self) -> f64 {
        self.min_move
    }

    fn set_param(&mut self, name: &str, value: f64) -> bool {
        let err = match name {
            "minMove" => self.set_min_move(value),
            "hysteresis" => self.set_hysteresis(value),
            "aggression" => self.set_aggression(value),
            _ => true,
        };
        !err
    }

    fn get_param(&self, name: &str) -> Option<f64> {
        match name {
            "minMove" => Some(self.min_move),
            "hysteresis" => Some(self.hysteresis),
            "aggression" => Some(self.aggression),
            _ => None,
        }
    }

    fn param_names(&self) -> &'static [&'static str] {
        &["minMove", "hysteresis", "aggression"]
    }

    fn trace(&self) -> AlgoTrace {
        AlgoTrace { last_move: Some(self.last_move), ..AlgoTrace::default() }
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
    fn the_formula_and_the_dead_zone() {
        let mut h = Hysteresis::new();
        assert!(h.set_param("minMove", 0.2) && h.set_param("hysteresis", 0.1) && h.set_param("aggression", 0.7));
        // (1 - 0.1) * 1 + 0.1 * 0 = 0.9, times 0.7
        assert_eq!(h.result(1.0), 0.9 * 0.7);
        assert_eq!(h.trace().last_move, Some(0.9 * 0.7));
        // under the minimum move the output is zero, and the memory too
        assert_eq!(h.result(0.19), 0.0);
        assert_eq!(h.trace().last_move, Some(0.0));
        // exactly at the minimum move the move is made (the test is `<`)
        assert_ne!(h.result(0.2), 0.0);
    }

    #[test]
    fn a_refused_value_is_replaced_as_phd2_does() {
        let mut h = Hysteresis::new();
        assert!(!h.set_param("minMove", -1.0));
        assert_eq!(h.get_param("minMove"), Some(0.2));
        assert!(!h.set_param("hysteresis", 1.5));
        assert_eq!(h.get_param("hysteresis"), Some(0.99));
        assert!(!h.set_param("aggression", 3.0));
        assert_eq!(h.get_param("aggression"), Some(0.7));
        assert!(!h.set_param("nonsense", 1.0));
    }

    #[test]
    fn setting_the_aggression_forgets_the_last_move() {
        let mut h = Hysteresis::new();
        h.result(2.0);
        assert_ne!(h.trace().last_move, Some(0.0));
        assert!(h.set_param("aggression", 0.7));
        assert_eq!(h.trace().last_move, Some(0.0));
    }
}
