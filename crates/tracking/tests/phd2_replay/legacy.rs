//! The star guider's axis law and image-to-axes transform as they were at the start of stage 1 ("legacy"): the frozen baseline the
//! `.expect.toml` files record. The law itself is `tests/phd2/legacy_axis.rs` (shared with the golden runner and the closed-loop test);
//! this file adds what the replay needs around it. Delete it together with them when the legacy guider goes (stage 5).

use crate::replay::AxisLaw;
use skyctl_tracking::phd2::log::AlgoKind;

#[path = "../phd2/legacy_axis.rs"]
mod axis;
pub use axis::{Legacy, Params};

impl Legacy {
    /// The law a PHD2 header asks for, with the legacy guider's own cap (5 px) and fast-switch distance (3 px).
    pub fn from_kind(kind: &AlgoKind) -> Option<Legacy> {
        let base = Params { aggression: 0.7, hysteresis: 0.0, min_move_px: 0.15, max_move_px: 5.0, resist_switch: false, fast_switch_px: 3.0 };
        match kind {
            AlgoKind::Hysteresis { hysteresis, aggression, min_move } => Some(Legacy::new(Params { aggression: *aggression, hysteresis: *hysteresis, min_move_px: *min_move, ..base })),
            AlgoKind::ResistSwitch { aggression, min_move, fast_switch } => {
                Some(Legacy::new(Params { aggression: *aggression, min_move_px: *min_move, resist_switch: true, fast_switch_px: if *fast_switch { 3.0 } else { 0.0 }, ..base }))
            }
            AlgoKind::Identity => Some(Legacy::new(Params { aggression: 1.0, min_move_px: 0.0, max_move_px: f64::INFINITY, ..base })),
            AlgoKind::LowPass { .. } | AlgoKind::LowPass2 { .. } | AlgoKind::ZFilter { .. } | AlgoKind::Unsupported(_) => None,
        }
    }

}

impl AxisLaw for Legacy {
    fn result(&mut self, input: f64) -> f64 {
        self.correct(input)
    }
    fn reset(&mut self) {
        self.last_move = 0.0;
        self.signs = [0; 3];
        self.direction = 0;
    }
    fn set(&mut self, param: &str, value: f64) {
        match param {
            "aggression" => self.p.aggression = value,
            "hysteresis" => self.p.hysteresis = value,
            "minimum move" => self.p.min_move_px = value,
            _ => {}
        }
    }
    fn min_move(&self) -> f64 {
        self.p.min_move_px
    }
    fn trace(&self) -> Vec<(&'static str, f64)> {
        vec![("last_move", self.last_move), ("direction", self.direction as f64)]
    }
}

/// `StarCalibration::to_axes` (matrix inverse): `offset = a * ra_dir + b * dec_dir`. The RA direction is the header's xAngle; the Dec
/// direction is where PHD2's own Y axis points (`xAngle + yAngleError + 90 degrees`), so the sign convention is the one the log uses and
/// what is measured is the matrix inverse against PHD2's angle decomposition when the two axes are not perpendicular.
pub fn to_axes(dx: f64, dy: f64, x_angle_deg: f64, y_angle_deg: f64) -> (f64, f64) {
    let xa = x_angle_deg.to_radians();
    let pi = std::f64::consts::PI;
    let y_err = ((xa - y_angle_deg.to_radians() + pi / 2.0) + pi).rem_euclid(2.0 * pi) - pi;
    let da = xa + y_err + pi / 2.0;
    let (rx, ry) = (xa.cos(), xa.sin());
    let (ux, uy) = (da.cos(), da.sin());
    let det = rx * uy - ry * ux;
    if det.abs() < 1e-9 {
        return (0.0, 0.0);
    }
    ((dx * uy - dy * ux) / det, (rx * dy - ry * dx) / det)
}
