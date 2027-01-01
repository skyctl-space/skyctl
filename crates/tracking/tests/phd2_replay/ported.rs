//! The ported algorithms (`skyctl_tracking::phd2::algo`) as an axis law for the replay: guider `phd2` in the expectations.

use crate::replay::AxisLaw;
use skyctl_tracking::phd2::algo::{AxisAlgorithm, Hysteresis, Identity, LowPass, LowPass2, ResistSwitch, ZFilter};
use skyctl_tracking::phd2::log::AlgoKind;

pub struct Ported(Box<dyn AxisAlgorithm>);

impl Ported {
    pub fn from_kind(kind: &AlgoKind) -> Option<Ported> {
        match kind {
            AlgoKind::Hysteresis { hysteresis, aggression, min_move } => {
                let mut a = Hysteresis::new();
                a.set_param("minMove", *min_move);
                a.set_param("hysteresis", *hysteresis);
                a.set_param("aggression", *aggression);
                Some(Ported(Box::new(a)))
            }
            AlgoKind::ResistSwitch { aggression, min_move, fast_switch } => {
                let mut a = ResistSwitch::new();
                a.set_param("minMove", *min_move);
                a.set_param("aggression", *aggression);
                a.set_param("fastSwitch", if *fast_switch { 1.0 } else { 0.0 });
                Some(Ported(Box::new(a)))
            }
            AlgoKind::LowPass { slope_weight, min_move } => {
                let mut a = LowPass::new();
                a.set_param("minMove", *min_move);
                a.set_param("slopeWeight", *slope_weight);
                Some(Ported(Box::new(a)))
            }
            AlgoKind::LowPass2 { aggressiveness, min_move } => {
                let mut a = LowPass2::new();
                a.set_param("minMove", *min_move);
                a.set_param("aggressiveness", *aggressiveness);
                Some(Ported(Box::new(a)))
            }
            AlgoKind::ZFilter { exp_factor, min_move } => {
                let mut a = ZFilter::new();
                a.set_param("minMove", *min_move);
                a.set_param("expFactor", *exp_factor);
                Some(Ported(Box::new(a)))
            }
            AlgoKind::Identity => Some(Ported(Box::new(Identity))),
            AlgoKind::Unsupported(_) => None,
        }
    }
}

impl AxisLaw for Ported {
    fn result(&mut self, input: f64) -> f64 {
        self.0.result(input)
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn set(&mut self, param: &str, value: f64) {
        let name = match param {
            "aggression" => "aggression",
            "hysteresis" => "hysteresis",
            "minimum move" => "minMove",
            "slope weight" => "slopeWeight",
            "aggressiveness" => "aggressiveness",
            "exp-factor" | "exposure factor" => "expFactor",
            _ => return,
        };
        self.0.set_param(name, value);
    }
    fn min_move(&self) -> f64 {
        self.0.min_move()
    }
    fn trace(&self) -> Vec<(&'static str, f64)> {
        let t = self.0.trace();
        let mut v = vec![];
        if let Some(l) = t.last_move {
            v.push(("last_move", l));
        }
        if let Some(s) = t.side {
            v.push(("side", s as f64));
        }
        v
    }
}
