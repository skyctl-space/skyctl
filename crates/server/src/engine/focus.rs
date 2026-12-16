use super::*;

/// An open focuser and what is known of it between two polls.
/// One autofocus sweep: positions to visit (rising, so every measurement is approached from the same side), a score for each, then the move to the peak.
pub(super) struct AutoFocus {
    pub(super) start: u32,
    pub(super) plan: Vec<u32>,
    pub(super) idx: usize,
    pub(super) phase: AfPhase,
    /// Moves still to make before the phase ends (the first goes a little past, then to the target, so the last move is always upward).
    pub(super) moves: std::collections::VecDeque<u32>,
    pub(super) points: Vec<[f64; 3]>,
    /// When the focus bursts that count began (seconds on the focus session's clock).
    pub(super) t0: f64,
    pub(super) phase_since: Instant,
    pub(super) best: Option<u32>,
    pub(super) message: String,
    /// Focus bursts averaged at each point (more of them for a finer pass: seeing averages out).
    pub(super) bursts: usize,
}

#[derive(Copy, Clone, PartialEq)]
pub(super) enum AfPhase { Moving, Settling(Instant), Measuring, Returning }

/// Bursts averaged at each point, and the wait after a move for the picture to settle.
pub(super) const AF_BURSTS: usize = 2;

pub(super) const AF_SETTLE: Duration = Duration::from_millis(1200);

/// A phase that takes longer than this has failed (a focuser that does not arrive, a picture that gives no score).
pub(super) const AF_TIMEOUT: Duration = Duration::from_secs(90);

pub(super) struct OpenFocuser {
    pub(super) driver: String,
    pub(super) id: String,
    pub(super) dev: Box<dyn skyctl_core::Focuser>,
    pub(super) target: Option<u32>,
    pub(super) settings: skyctl_core::FocuserSettings,
    pub(super) state: skyctl_core::FocuserState,
}

/// Picks the focus from a sweep of (position, score, error): the sharpest point, refined by a parabola through it and its neighbours.
/// Returns where to go (None when the scores show no peak at all) and what to tell the owner.
pub(super) fn analyse_sweep(points: &[[f64; 3]], start: u32) -> (Option<u32>, String) {
    let n = points.len();
    let (mut bi, mut hi, mut lo) = (0usize, f64::MIN, f64::MAX);
    for (i, p) in points.iter().enumerate() {
        if p[1] > hi { hi = p[1]; bi = i; }
        lo = lo.min(p[1]);
    }
    if n < 3 || !(hi > 0.0) || hi < 1.25 * lo.max(1e-9) {
        return (None, format!("No clear peak: the scores hardly changed across the sweep. Is the target in view, the cap off and the exposure right? The focuser went back to {start}."));
    }
    let noise = points[bi][2];
    let a = bi.saturating_sub(2);
    let b = (bi + 2).min(n - 1);
    let w = &points[a..=b];
    // least squares parabola y = c0 + c1 x + c2 x^2 on x centred on the best point
    let x0 = points[bi][0];
    let (mut s0, mut s1, mut s2, mut s3, mut s4, mut t0, mut t1, mut t2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in w {
        let x = (p[0] - x0) / 100.0;
        s0 += 1.0; s1 += x; s2 += x * x; s3 += x * x * x; s4 += x * x * x * x;
        t0 += p[1]; t1 += x * p[1]; t2 += x * x * p[1];
    }
    // solve the 3x3 normal equations by Cramer's rule
    let det = |m: [[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let m = [[s0, s1, s2], [s1, s2, s3], [s2, s3, s4]];
    let d = det(m);
    let mut best = x0;
    if w.len() >= 3 && d.abs() > 1e-9 {
        let c1 = det([[s0, t0, s2], [s1, t1, s3], [s2, t2, s4]]) / d;
        let c2 = det([[s0, s1, t0], [s1, s2, t1], [s2, s3, t2]]) / d;
        if c2 < 0.0 {
            let v = x0 + (-c1 / (2.0 * c2)) * 100.0;
            best = v.clamp(w[0][0], w[w.len() - 1][0]);
        }
    }
    let target = best.round().max(0.0) as u32;
    let edge = bi == 0 || bi == n - 1;
    let mut msg = format!("Focus at {target} (score {:.2} at the best point, {:.2} at the weakest; {n} points).", hi, lo);
    if edge { msg.push_str(" The sharpest point was at the end of the sweep, so the true focus may lie further that way: run it again from here, with a wider range."); }
    else if hi - lo < 2.0 * noise { msg.push_str(" The difference between the best and the weakest point is within the noise: treat the result with care."); }
    (Some(target), msg)
}
