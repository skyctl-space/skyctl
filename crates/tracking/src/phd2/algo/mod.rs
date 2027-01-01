// The guide algorithms of PHD2, as one trait and the three algorithms of stage 2.1.
//
// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm.cpp and .h (the base class: the parameter interface), src/guide_algorithm_identity.cpp,
// src/guide_algorithm_hysteresis.cpp and src/guide_algorithm_resistswitch.cpp (stage 2.2: src/guide_algorithm_lowpass.cpp and
// src/guide_algorithm_lowpass2.cpp; stage 2.3: src/guide_algorithm_zfilter.cpp). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team.
//
// Redistribution and use in source and binary forms, with or without modification, are permitted provided that the conditions of
// PHD2's BSD 3-Clause licence are met: the copyright notice, the list of conditions and the disclaimer are kept (they are in
// LICENSE.phd2 at the repository root, installed in /usr/share/doc/skyctl/), and neither the name of the copyright holders nor the
// names of the contributors are used to endorse or promote this product. THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES ARE DISCLAIMED (the full disclaimer is in LICENSE.phd2). SkyCtl is not
// affiliated with or endorsed by the PHD2 project.
//
// What is changed: Rust, no wxWidgets (no profile, no dialogs, no Debug log), the parameter setters keep PHD2's ranges and what
// they do when a value is refused (a default or a clip, the error returned), and the state a test reads is `trace()`.

//! The per-axis guide algorithms (Identity, Hysteresis, Resist Switch, Low-pass and Low-pass 2): a number of pixels in, a number of pixels out (PHD2's `GuideAlgorithm::result`).
//!
//! The input is the star's distance from the lock position along one mount axis, in PHD2's sign (the move the mount has to make);
//! the output is the part of it to correct. Units are image pixels throughout; the output stage ([`super::output`]) turns the output
//! into milliseconds.

pub mod hysteresis;
pub mod identity;
pub mod lowpass;
pub mod lowpass2;
pub mod resist_switch;
pub mod zfilter;

pub use hysteresis::Hysteresis;
pub use identity::Identity;
pub use lowpass::LowPass;
pub use lowpass2::LowPass2;
pub use resist_switch::ResistSwitch;
pub use zfilter::ZFilter;

use super::mutant::Mutant;

/// A parameter PHD2 refused (it is clipped or replaced by its default, as PHD2 does, and the error is returned so a caller can say so).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamError {
    pub name: String,
}

impl std::fmt::Display for ParamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the parameter {} was refused", self.name)
    }
}

/// Parameters to set on an algorithm, by PHD2's names (`minMove`, `hysteresis`, `aggression`, `fastSwitch`). A name the algorithm
/// does not have is ignored by `set_param` and reported by [`AxisAlgorithm::set`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AlgoParams {
    pub min_move: Option<f64>,
    pub hysteresis: Option<f64>,
    pub aggression: Option<f64>,
    pub fast_switch: Option<bool>,
}

/// Why the last `result` gave no move (Resist Switch's reasons, in PHD2's words).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Veto {
    /// `|input| < minMove`.
    BelowMinMove,
    /// The history does not say the error has been on the other side long enough.
    NotCompelling,
    /// The newest three errors are not larger than the oldest three.
    NotGettingWorse,
    /// The move is against the side the algorithm has chosen: the last pulse overshot.
    Overshot,
}

/// What an algorithm remembers, for the guide log and the tests (PHD2 has the same as private members).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AlgoTrace {
    /// Hysteresis: the last output (`m_lastMove`).
    pub last_move: Option<f64>,
    /// Resist Switch: the side the correction is allowed on, -1, 0 or 1 (`m_currentSide`).
    pub side: Option<i32>,
    /// Resist Switch: why the last move was refused.
    pub veto: Option<Veto>,
    /// Resist Switch: the last step switched the side (`switched_fast` when a large excursion forced it).
    pub switched: bool,
    pub switched_fast: bool,
    /// LowPass and LowPass2: how many entries the window holds after the step.
    pub window: Option<usize>,
    /// LowPass2: corrections in a row that were cut to the input (`m_rejects`).
    pub rejects: Option<u32>,
    /// ZFilter: the sum of every correction issued (`m_sumCorr`).
    pub sum_corr: Option<f64>,
}

pub trait AxisAlgorithm: Send + std::fmt::Debug {
    /// PHD2's name of the algorithm (`Hysteresis`, `Resist Switch`, `Identity`).
    fn name(&self) -> &'static str;
    /// One guide step (`GuideAlgorithm::result`). PHD2 calls it once per frame, and it changes the algorithm's state.
    fn result(&mut self, input_px: f64) -> f64;
    /// `GuideAlgorithm::deduceResult`: the move when there is no measurement (dead reckoning); none of these algorithms has one.
    fn deduce_result(&mut self) -> f64 {
        0.0
    }
    /// Forget what the algorithm remembers (a dither, a resume, a lock on a new star).
    fn reset(&mut self);
    fn min_move(&self) -> f64;
    /// `SetParam`: true when the value was accepted (PHD2's `!err`); a refused value is clipped or replaced as PHD2 does.
    fn set_param(&mut self, name: &str, value: f64) -> bool;
    fn get_param(&self, name: &str) -> Option<f64>;
    /// The names of the parameters, in PHD2's order (`GetParamNames`).
    fn param_names(&self) -> &'static [&'static str];
    fn trace(&self) -> AlgoTrace;
    /// Plant a bug for the mutation check of the golden tests. Never called by the product.
    #[doc(hidden)]
    fn set_mutant(&mut self, _m: Option<Mutant>) {}
    fn boxed_clone(&self) -> Box<dyn AxisAlgorithm>;

    /// Sets each parameter that is present, in PHD2's order; the first refusal is returned after all have been applied.
    fn set(&mut self, p: &AlgoParams) -> Result<(), ParamError> {
        let mut first: Option<ParamError> = None;
        let mut put = |name: &str, v: f64, me: &mut Self| {
            if !me.set_param(name, v) && first.is_none() {
                first = Some(ParamError { name: name.to_string() });
            }
        };
        if let Some(v) = p.min_move {
            put("minMove", v, self);
        }
        if let Some(v) = p.hysteresis {
            put("hysteresis", v, self);
        }
        if let Some(v) = p.aggression {
            put("aggression", v, self);
        }
        if let Some(v) = p.fast_switch {
            put("fastSwitch", if v { 1.0 } else { 0.0 }, self);
        }
        match first {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

impl Clone for Box<dyn AxisAlgorithm> {
    fn clone(&self) -> Self {
        self.boxed_clone()
    }
}
