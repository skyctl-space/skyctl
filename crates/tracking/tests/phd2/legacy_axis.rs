//! The star guider's axis law as it was before stage 2 ("legacy": one formula for both axes, the simplified Resist Switch, a 5 px cap on
//! the output), kept as test code so the baseline of the stage-1 reports stays the baseline. Included by the golden runner, the
//! closed-loop test and the replay (`#[path]`); delete it with them when the legacy guider goes (stage 5, plan section 9). SkyCtl's own code.

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub aggression: f64,
    pub hysteresis: f64,
    pub min_move_px: f64,
    pub max_move_px: f64,
    pub resist_switch: bool,
    pub fast_switch_px: f64,
}

impl Params {
    pub fn ra() -> Params {
        Params { aggression: 0.7, hysteresis: 0.1, min_move_px: 0.15, max_move_px: 5.0, resist_switch: false, fast_switch_px: 3.0 }
    }
    pub fn dec() -> Params {
        Params { aggression: 0.7, hysteresis: 0.0, min_move_px: 0.15, max_move_px: 5.0, resist_switch: true, fast_switch_px: 3.0 }
    }
}

#[derive(Clone, Debug)]
pub struct Legacy {
    pub p: Params,
    pub last_move: f64,
    pub signs: [i8; 3],
    pub direction: i8,
}

impl Legacy {
    pub fn new(p: Params) -> Legacy {
        Legacy { p, last_move: 0.0, signs: [0; 3], direction: 0 }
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

    pub fn reset(&mut self) {
        self.last_move = 0.0;
        self.signs = [0; 3];
        self.direction = 0;
    }
}
