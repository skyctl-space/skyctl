// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm_resistswitch.cpp (`result`, the setters and their ranges). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team. The licence conditions and the disclaimer are in
// LICENSE.phd2 at the repository root; see the header of `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.

//! PHD2's Resist Switch algorithm (its default for Dec): the correction stays on one side until the last ten errors say, with a count of
//! at least three and getting worse, that the star is really on the other side; a large excursion (more than three times the minimum
//! move) switches at once when fast switch is on, and a move against the chosen side is vetoed as an overshoot.

use super::{AlgoTrace, AxisAlgorithm, Veto};
use crate::phd2::mutant::Mutant;

const DEFAULT_MIN_MOVE: f64 = 0.2;
const DEFAULT_AGGRESSION: f64 = 1.0;
const HISTORY_SIZE: usize = 10;

fn sign(x: f64) -> i32 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

#[derive(Clone, Debug)]
pub struct ResistSwitch {
    min_move: f64,
    aggression: f64,
    fast_switch: bool,
    history: [f64; HISTORY_SIZE],
    current_side: i32,
    veto: Option<Veto>,
    switched: bool,
    switched_fast: bool,
    mutant: Option<Mutant>,
}

impl Default for ResistSwitch {
    fn default() -> Self {
        ResistSwitch::new()
    }
}

impl ResistSwitch {
    /// With PHD2's defaults (minimum move 0.2 px, aggressiveness 100 %, fast switch on).
    pub fn new() -> ResistSwitch {
        ResistSwitch { min_move: DEFAULT_MIN_MOVE, aggression: DEFAULT_AGGRESSION, fast_switch: true, history: [0.0; HISTORY_SIZE], current_side: 0, veto: None, switched: false, switched_fast: false, mutant: None }
    }

    /// `SetMinMove`: zero or less is refused and the default is used. A valid value forgets the side.
    pub fn set_min_move(&mut self, v: f64) -> bool {
        if v <= 0.0 {
            self.min_move = DEFAULT_MIN_MOVE;
            true
        } else {
            self.min_move = v;
            self.current_side = 0;
            false
        }
    }

    /// `SetAggression`: outside 0 to 1 is refused and the default is used.
    pub fn set_aggression(&mut self, v: f64) -> bool {
        if !(0.0..=1.0).contains(&v) {
            self.aggression = DEFAULT_AGGRESSION;
            true
        } else {
            self.aggression = v;
            false
        }
    }

    pub fn set_fast_switch(&mut self, on: bool) {
        self.fast_switch = on;
    }

    /// The body of `result` between `try` and `catch`: `Err` is a `throw`.
    fn decide(&mut self, input: f64) -> Result<(), Veto> {
        let m = self.mutant;
        let below = if m == Some(Mutant::ResistMinMoveLe) { input.abs() <= self.min_move } else { input.abs() < self.min_move };
        if below {
            return Err(Veto::BelowMinMove);
        }

        if self.fast_switch {
            let factor = if m == Some(Mutant::FastSwitchFactor) { 3.01 } else { 3.0 };
            let thresh = factor * self.min_move;
            let large = if m == Some(Mutant::FastSwitchGe) { input.abs() >= thresh } else { input.abs() > thresh };
            if sign(input) != self.current_side && large {
                // force switch
                self.current_side = 0;
                self.switched_fast = true;
                for i in 0..HISTORY_SIZE - 3 {
                    self.history[i] = 0.0;
                }
                for i in HISTORY_SIZE - 3..HISTORY_SIZE {
                    self.history[i] = input;
                }
            }
        }

        let mut dec_history: i32 = 0;
        for i in 0..HISTORY_SIZE {
            let counts = if m == Some(Mutant::HistoryMinMoveGe) { self.history[i].abs() >= self.min_move } else { self.history[i].abs() > self.min_move };
            if counts {
                dec_history += sign(self.history[i]);
            }
        }

        if self.current_side == 0 || sign(self.current_side as f64) == -sign(dec_history as f64) {
            let weak = if m == Some(Mutant::CompellingLe) { dec_history.abs() <= 3 } else { dec_history.abs() < 3 };
            if weak {
                return Err(Veto::NotCompelling);
            }

            let mut oldest = 0.0;
            let mut newest = 0.0;
            for i in 0..3 {
                oldest += self.history[i];
                newest += self.history[HISTORY_SIZE - (i + 1)];
            }

            let not_worse = if m == Some(Mutant::NotWorseLt) { newest.abs() < oldest.abs() } else { newest.abs() <= oldest.abs() };
            if not_worse {
                return Err(Veto::NotGettingWorse);
            }

            self.current_side = sign(dec_history as f64);
            self.switched = true;
        }

        if self.current_side != sign(input) {
            return Err(Veto::Overshot);
        }
        Ok(())
    }
}

impl AxisAlgorithm for ResistSwitch {
    fn name(&self) -> &'static str {
        "Resist Switch"
    }

    fn result(&mut self, input: f64) -> f64 {
        let mut rslt = input;

        // m_history.Add(input); m_history.RemoveAt(0)
        self.history.copy_within(1.., 0);
        self.history[HISTORY_SIZE - 1] = input;

        self.veto = None;
        self.switched = false;
        self.switched_fast = false;
        if let Err(v) = self.decide(input) {
            self.veto = Some(v);
            rslt = 0.0;
        }

        rslt *= self.aggression;
        rslt
    }

    fn reset(&mut self) {
        self.history = [0.0; HISTORY_SIZE];
        self.current_side = 0;
    }

    fn min_move(&self) -> f64 {
        self.min_move
    }

    fn set_param(&mut self, name: &str, value: f64) -> bool {
        let err = match name {
            "minMove" => self.set_min_move(value),
            "fastSwitch" => {
                self.set_fast_switch(value != 0.0);
                false
            }
            "aggression" => self.set_aggression(value),
            _ => true,
        };
        !err
    }

    fn get_param(&self, name: &str) -> Option<f64> {
        match name {
            "minMove" => Some(self.min_move),
            "fastSwitch" => Some(if self.fast_switch { 1.0 } else { 0.0 }),
            "aggression" => Some(self.aggression),
            _ => None,
        }
    }

    fn param_names(&self) -> &'static [&'static str] {
        &["minMove", "fastSwitch", "aggression"]
    }

    fn trace(&self) -> AlgoTrace {
        AlgoTrace { side: Some(self.current_side), veto: self.veto, switched: self.switched, switched_fast: self.switched_fast, ..AlgoTrace::default() }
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

    fn rs() -> ResistSwitch {
        let mut r = ResistSwitch::new();
        r.set_param("minMove", 0.2);
        r
    }

    #[test]
    fn a_large_excursion_switches_at_once_and_a_small_one_waits() {
        let mut r = rs();
        assert_eq!(r.result(1.0), 1.0, "1.0 is more than 3 x 0.2: the side is taken at once");
        assert_eq!(r.trace().side, Some(1));
        assert!(r.trace().switched_fast);
        // a small error on the other side is not acted on: the side holds, and the move is an overshoot
        assert_eq!(r.result(-0.3), 0.0);
        assert_eq!(r.trace().veto, Some(Veto::Overshot));
        assert_eq!(r.trace().side, Some(1));
    }

    #[test]
    fn under_the_minimum_move_nothing_is_done_and_exactly_at_it_something_is() {
        let mut r = rs();
        assert_eq!(r.result(0.19), 0.0);
        assert_eq!(r.trace().veto, Some(Veto::BelowMinMove));
        // 0.2 is not below 0.2: it goes on to the side rules, which do not let one small error switch
        assert_eq!(r.result(0.2), 0.0);
        assert_eq!(r.trace().veto, Some(Veto::NotCompelling));
    }

    #[test]
    fn a_move_against_the_chosen_side_is_an_overshoot_and_is_vetoed() {
        let mut r = rs();
        r.result(1.0);
        // one error of -0.3 on the other side: the history holds +1 three times and -0.3 once, so the side stays and the move is vetoed
        r.set_param("fastSwitch", 0.0);
        assert_eq!(r.result(-0.3), 0.0);
    }

    #[test]
    fn refused_values_and_the_side_reset() {
        let mut r = rs();
        assert!(!r.set_param("minMove", 0.0));
        assert_eq!(r.get_param("minMove"), Some(0.2));
        assert!(!r.set_param("aggression", 1.5));
        assert_eq!(r.get_param("aggression"), Some(1.0));
        r.result(1.0);
        assert_eq!(r.trace().side, Some(1));
        r.set_param("minMove", 0.3);
        assert_eq!(r.trace().side, Some(0), "a new minimum move forgets the side");
    }

    #[test]
    fn the_aggression_scales_the_output() {
        let mut r = rs();
        r.set_param("aggression", 0.5);
        assert_eq!(r.result(2.0), 1.0);
    }
}
