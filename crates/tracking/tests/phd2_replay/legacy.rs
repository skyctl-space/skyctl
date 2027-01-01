//! The star guider's axis law and image-to-axes transform as they are at the start of stage 1 ("legacy"), copied here so the
//! baseline recorded in the `.expect.toml` files stays the baseline when stage 2 replaces `AxisCorrector`. The copy is proven equal
//! to `skyctl_tracking::starguide::AxisCorrector` by the test `legacy_copy_matches_the_guider`; delete both together with the
//! original when the legacy guider goes (stage 5).

use crate::replay::AxisLaw;
use skyctl_tracking::phd2::log::AlgoKind;

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub aggression: f64,
    pub hysteresis: f64,
    pub min_move_px: f64,
    pub max_move_px: f64,
    pub resist_switch: bool,
    pub fast_switch_px: f64,
}

#[derive(Clone, Debug)]
pub struct Legacy {
    pub p: Params,
    last_move: f64,
    signs: [i8; 3],
    direction: i8,
}

impl Legacy {
    pub fn new(p: Params) -> Legacy {
        Legacy { p, last_move: 0.0, signs: [0; 3], direction: 0 }
    }

    /// The law a PHD2 header asks for, with the legacy guider's own cap (5 px) and fast-switch distance (3 px).
    pub fn from_kind(kind: &AlgoKind) -> Option<Legacy> {
        let base = Params { aggression: 0.7, hysteresis: 0.0, min_move_px: 0.15, max_move_px: 5.0, resist_switch: false, fast_switch_px: 3.0 };
        match kind {
            AlgoKind::Hysteresis { hysteresis, aggression, min_move } => Some(Legacy::new(Params { aggression: *aggression, hysteresis: *hysteresis, min_move_px: *min_move, ..base })),
            AlgoKind::ResistSwitch { aggression, min_move, fast_switch } => {
                Some(Legacy::new(Params { aggression: *aggression, min_move_px: *min_move, resist_switch: true, fast_switch_px: if *fast_switch { 3.0 } else { 0.0 }, ..base }))
            }
            AlgoKind::Identity => Some(Legacy::new(Params { aggression: 1.0, min_move_px: 0.0, max_move_px: f64::INFINITY, ..base })),
            AlgoKind::Unsupported(_) => None,
        }
    }

    pub fn correct(&mut self, error: f64) -> f64 {
        let p = self.p;
        let sign = if error > 0.0 { 1 } else if error < 0.0 { -1 } else { 0 };
        self.signs = [self.signs[1], self.signs[2], sign];
        let mut out = (1.0 - p.hysteresis) * error + p.hysteresis * self.last_move;
        out *= p.aggression;
        if error.abs() < p.min_move_px {
            out = 0.0;
        }
        if p.resist_switch && out != 0.0 {
            let dir = if out > 0.0 { 1 } else { -1 };
            if self.direction != 0 && dir != self.direction && error.abs() < p.fast_switch_px && !self.signs.iter().all(|&s| s == dir) {
                out = 0.0;
            } else {
                self.direction = dir;
            }
        }
        out = out.clamp(-p.max_move_px, p.max_move_px);
        self.last_move = out;
        out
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
