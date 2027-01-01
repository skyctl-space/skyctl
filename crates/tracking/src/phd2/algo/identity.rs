// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guide_algorithm_identity.cpp. Copyright (c) 2006-2010 Craig Stark, (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding
// development team. The licence conditions and the disclaimer are in LICENSE.phd2 at the repository root; see the header of
// `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.

//! PHD2's Identity algorithm: the output is the input. It is the reference the harness and the tests use to see the output stage alone.

use super::{AlgoTrace, AxisAlgorithm};

#[derive(Clone, Debug, Default)]
pub struct Identity;

impl AxisAlgorithm for Identity {
    fn name(&self) -> &'static str {
        "Identity"
    }
    fn result(&mut self, input_px: f64) -> f64 {
        input_px
    }
    fn reset(&mut self) {}
    fn min_move(&self) -> f64 {
        0.0
    }
    fn set_param(&mut self, _name: &str, _value: f64) -> bool {
        false
    }
    fn get_param(&self, _name: &str) -> Option<f64> {
        None
    }
    fn param_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn trace(&self) -> AlgoTrace {
        AlgoTrace::default()
    }
    fn boxed_clone(&self) -> Box<dyn AxisAlgorithm> {
        Box::new(self.clone())
    }
}
