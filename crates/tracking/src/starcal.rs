//! The star guider's calibration step sequence (slice G1b of docs/project/deep-sky/guiding-sources.md, section 5.1), as a pure state machine.
//!
//! No I/O, no clock: the caller sends the pulses this asks for, takes a frame, measures the star's place with
//! [`crate::starguide::StarTracker`] and feeds that place back. The sequence follows the published description of PHD2's step
//! calibration (nothing of its source is copied), with our refusals as a layer around it:
//!
//! 1. RA+ (west) in steps until the star has moved `target_px`, then the same number of steps back (RA-);
//! 2. optionally a Dec backlash clearing (Dec+ steps until the star has moved a few pixels);
//! 3. Dec+ (north) in steps until the star has moved `target_px`, then the same number of steps back (Dec-), which also measures the backlash;
//! 4. the fit: the direction and the rate of each axis from a least-squares line through the steps, [`StarCalibration::from_motion`].
//!
//! Refusals ([`StarCalRefusal`]): too little motion, axes not perpendicular, the star did not come back (residual above half the
//! distance), the star lost, the atmosphere too noisy for the line to mean anything. A pulse is cut in chunks of at most 2.5 s (the
//! ZWO AM3 stops a guide move after 3 s whatever it is asked for, AGENTS.md); the caller sends the chunks one after the other.
//!
//! The result is for one source and one side of the pier ([`CalRecord`], ADR 0037): the other side gets [`CalRecord::turned_over`]. The
//! RA rate is made at a declination and scales with cos(dec) afterwards ([`StarCalibration::ra_rate_at`]); the RA step is made longer by
//! 1/cos(dec) so that the star moves about as far at 60 degrees as at the equator.
//!
//! Unverified on a real mount and real stars: every test runs on [`crate::simguide::SimGuideCamera`].

use crate::starguide::{StarCalError, StarCalibration};
use skyctl_core::Vec2;
use std::collections::VecDeque;

/// The longest single pulse this asks for (milliseconds): the AM3 stops a guide move after 3 s.
pub const MAX_CHUNK_MS: f64 = 2500.0;

/// Where the pictures for guiding come from. A calibration is made per source and never stands in for the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuideSource {
    GuideCamera,
    MainCamera,
}

/// The side of the pier a calibration was made on (from the mount's hour angle, never guessed: ADR 0037).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PierSide {
    East,
    West,
}

impl PierSide {
    pub fn opposite(self) -> PierSide {
        match self {
            PierSide::East => PierSide::West,
            PierSide::West => PierSide::East,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalAxis {
    Ra,
    Dec,
}

/// The direction names of PHD2's calibration table. RA+ is west and Dec+ is north.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalDirection {
    West,
    East,
    Backlash,
    North,
    South,
}

impl CalDirection {
    pub fn name(self) -> &'static str {
        match self {
            CalDirection::West => "West",
            CalDirection::East => "East",
            CalDirection::Backlash => "Backlash",
            CalDirection::North => "North",
            CalDirection::South => "South",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CalParams {
    /// How far the star must move on each axis before the way back (pixels). PHD2 uses about 25.
    pub target_px: f64,
    /// The length of one RA step and one Dec step (milliseconds; longer than a chunk is sent as several).
    pub ra_step_ms: f64,
    pub dec_step_ms: f64,
    /// At most this many steps per leg; a leg that has moved less than half the target by then is refused.
    pub max_steps: u32,
    /// Clear the Dec backlash first (a Dec+ run until the star has moved `clear_px`, at most `clear_max_steps` steps).
    pub clear_backlash: bool,
    pub clear_px: f64,
    pub clear_max_steps: u32,
    /// The star must come back to within this fraction of the distance it went (0.5 is our refusal limit).
    pub max_residual: f64,
    /// The scatter of the steps around their line, as a fraction of the distance, above which the calibration is refused.
    pub max_noise_frac: f64,
    /// Frames in a row without the star that are tolerated (each is asked again); one more and it is refused as lost.
    pub max_missed: u32,
    /// The declination (degrees) the calibration is made at.
    pub dec_deg: f64,
}

impl CalParams {
    /// Steps sized for the optics: about eight steps to the target at half the sidereal guide rate by default. `scale` is arc seconds a
    /// pixel, `guide_rate` the mount's guide rate as a fraction of sidereal. The RA step is longer by 1/cos(dec).
    pub fn for_optics(scale_arcsec_px: f64, guide_rate: f64, dec_deg: f64, clear_backlash: bool) -> CalParams {
        let target_px = 25.0;
        let dec_rate = (guide_rate.max(0.05) * 15.0417 / scale_arcsec_px.max(0.01)).max(1e-3);
        let c = dec_deg.to_radians().cos().abs().max(0.2);
        let dec_step_ms = (target_px / dec_rate / 8.0 * 1000.0).clamp(200.0, 20000.0);
        CalParams {
            target_px,
            ra_step_ms: (dec_step_ms / c).clamp(200.0, 30000.0),
            dec_step_ms,
            max_steps: 30,
            clear_backlash,
            clear_px: 4.0,
            clear_max_steps: 10,
            max_residual: 0.5,
            max_noise_frac: 0.2,
            max_missed: 2,
            dec_deg,
        }
    }
}

/// Why a calibration is refused. The engine turns these into `guide_calibration_failed` (2 attempts, then the run goes on unguided).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StarCalRefusal {
    /// The axis moved the star less than half the target (or less than the least that can be measured).
    TooLittleMotion { axis: CalAxis },
    /// The axes are more than 25 degrees from perpendicular.
    NotPerpendicular,
    /// The star did not come back: it ended `residual` (a fraction of the distance it went) from where the leg began.
    NotReturned { axis: CalAxis, residual: f64 },
    /// No star in more frames than allowed.
    StarLost,
    /// The steps scatter around their line by more than the limit (`noise_frac` of the distance): seeing, wind, a loose mount.
    TooNoisy { axis: CalAxis, noise_frac: f64 },
    /// A parameter makes no sense (a step of no length, a target of no distance).
    BadParams,
    /// The caller gave up.
    Aborted,
}

/// One row of PHD2's calibration table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalStepRecord {
    pub direction: CalDirection,
    pub step: u32,
    /// The star's displacement from where the calibration began, and its place (the lock-relative place the caller measured), and the distance.
    pub dx: f64,
    pub dy: f64,
    pub x: f64,
    pub y: f64,
    pub dist: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StarCalResult {
    pub calibration: StarCalibration,
    pub ra_steps: u32,
    pub dec_steps: u32,
    /// How far the star was from its start after the way back, as a fraction of the way out.
    pub ra_residual: f64,
    pub dec_residual: f64,
    /// The Dec backlash seen on the way back (pixels, and the pulse milliseconds it costs); 0 when there was none.
    pub backlash_px: f64,
    pub backlash_ms: f64,
    /// The scatter around the lines (pixels, the larger of the two axes).
    pub noise_px: f64,
    /// Where RA+ and Dec+ move the star, degrees in the image (x to the right, y down).
    pub ra_angle_deg: f64,
    pub dec_angle_deg: f64,
    /// The image is mirrored (Dec+ is on the other side of RA+ than in an unmirrored image).
    pub mirrored: bool,
    /// The table, as PHD2's guide log wants it.
    pub steps: Vec<CalStepRecord>,
}

/// What the caller does next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CalAction {
    /// Send this guide pulse: signed milliseconds, never longer than [`MAX_CHUNK_MS`]; positive is RA+ (or Dec+). When it has ended, call [`StarCalibrator::next_action`].
    Pulse { axis: CalAxis, ms: f64 },
    /// Take a settled frame, find the star, and call [`StarCalibrator::measured`] with its place (`None` when there is none).
    Measure,
    Done,
    Failed(StarCalRefusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Init,
    RaOut,
    RaBack,
    DecClear,
    DecOut,
    DecBack,
    Finished,
}

/// The calibration as a state machine. Create it, call [`next_action`](Self::next_action) and do what it says until `Done` or `Failed`.
#[derive(Clone, Debug)]
pub struct StarCalibrator {
    p: CalParams,
    phase: Phase,
    chunks: VecDeque<(CalAxis, f64)>,
    want_measure: bool,
    awaiting: bool,
    missed: u32,
    /// Where the calibration began, and where the current leg began.
    start: Vec2,
    leg_origin: Vec2,
    /// The steps of the current way out: (seconds of pulse so far, place relative to the leg's origin).
    pts: Vec<(f64, Vec2)>,
    steps_done: u32,
    secs: f64,
    ra_fit: Option<(Vec2, f64, u32, f64, f64)>,
    dec_out_end: Vec2,
    dec_fit: Option<(Vec2, f64, u32, f64, f64)>,
    noise_ra: f64,
    table: Vec<CalStepRecord>,
    outcome: Option<CalAction>,
    result: Option<StarCalResult>,
}

fn chunks_of(axis: CalAxis, ms: f64, out: &mut VecDeque<(CalAxis, f64)>) {
    let mut left = ms.abs();
    let sign = if ms < 0.0 { -1.0 } else { 1.0 };
    while left > 1e-9 {
        let c = left.min(MAX_CHUNK_MS);
        out.push_back((axis, sign * c));
        left -= c;
    }
}

/// The slope (per second of pulse) of the least-squares line through the points, with an intercept, and the rms scatter around it.
fn fit_line(pts: &[(f64, Vec2)]) -> (Vec2, f64) {
    let n = pts.len() as f64;
    let (mt, mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1.x).sum::<f64>() / n, pts.iter().map(|p| p.1.y).sum::<f64>() / n);
    let var: f64 = pts.iter().map(|p| (p.0 - mt).powi(2)).sum();
    if var < 1e-12 {
        return (Vec2::new(0.0, 0.0), f64::INFINITY);
    }
    let sx: f64 = pts.iter().map(|p| (p.0 - mt) * (p.1.x - mx)).sum::<f64>() / var;
    let sy: f64 = pts.iter().map(|p| (p.0 - mt) * (p.1.y - my)).sum::<f64>() / var;
    let ss: f64 = pts.iter().map(|p| (p.1.x - (mx + sx * (p.0 - mt))).powi(2) + (p.1.y - (my + sy * (p.0 - mt))).powi(2)).sum();
    (Vec2::new(sx, sy), (ss / n).sqrt())
}

impl StarCalibrator {
    pub fn new(p: CalParams) -> StarCalibrator {
        let bad = !(p.target_px > 0.0 && p.ra_step_ms > 0.0 && p.dec_step_ms > 0.0 && p.max_steps > 0);
        StarCalibrator {
            p,
            phase: Phase::Init,
            chunks: VecDeque::new(),
            want_measure: true,
            awaiting: false,
            missed: 0,
            start: Vec2::default(),
            leg_origin: Vec2::default(),
            pts: Vec::new(),
            steps_done: 0,
            secs: 0.0,
            ra_fit: None,
            dec_out_end: Vec2::default(),
            dec_fit: None,
            noise_ra: 0.0,
            table: Vec::new(),
            outcome: if bad { Some(CalAction::Failed(StarCalRefusal::BadParams)) } else { None },
            result: None,
        }
    }

    pub fn params(&self) -> &CalParams {
        &self.p
    }

    /// The result, once `Done` was returned.
    pub fn result(&self) -> Option<&StarCalResult> {
        self.result.as_ref()
    }

    /// The table so far (also after a refusal, for the guide log).
    pub fn table(&self) -> &[CalStepRecord] {
        &self.table
    }

    pub fn abort(&mut self) {
        if self.outcome.is_none() {
            self.fail(StarCalRefusal::Aborted);
        }
    }

    fn fail(&mut self, r: StarCalRefusal) -> CalAction {
        self.phase = Phase::Finished;
        self.chunks.clear();
        self.outcome = Some(CalAction::Failed(r));
        CalAction::Failed(r)
    }

    /// What to do next: the first call, and after every pulse has ended.
    pub fn next_action(&mut self) -> CalAction {
        if let Some(o) = self.outcome {
            return o;
        }
        if let Some((axis, ms)) = self.chunks.pop_front() {
            return CalAction::Pulse { axis, ms };
        }
        if self.want_measure {
            self.want_measure = false;
            self.awaiting = true;
            return CalAction::Measure;
        }
        // A step was asked for with no frame to follow and no pulse left: nothing is waiting, which cannot happen.
        self.fail(StarCalRefusal::Aborted)
    }

    fn enqueue_step(&mut self, axis: CalAxis, sign: f64, measure: bool) {
        let ms = if axis == CalAxis::Ra { self.p.ra_step_ms } else { self.p.dec_step_ms };
        chunks_of(axis, sign * ms, &mut self.chunks);
        self.want_measure = measure;
    }

    fn step_ms(&self, axis: CalAxis) -> f64 {
        if axis == CalAxis::Ra { self.p.ra_step_ms } else { self.p.dec_step_ms }
    }

    fn record(&mut self, direction: CalDirection, step: u32, pos: Vec2) {
        let d = pos - self.start;
        self.table.push(CalStepRecord { direction, step, dx: d.x, dy: d.y, x: pos.x, y: pos.y, dist: d.len() });
    }

    /// The star's place after a step (`None`: no star found). Returns what to do next, like [`next_action`](Self::next_action).
    pub fn measured(&mut self, pos: Option<Vec2>) -> CalAction {
        if let Some(o) = self.outcome {
            return o;
        }
        if !self.awaiting {
            return self.next_action();
        }
        let Some(pos) = pos else {
            self.missed += 1;
            if self.missed > self.p.max_missed {
                return self.fail(StarCalRefusal::StarLost);
            }
            self.want_measure = true;
            self.awaiting = false;
            return self.next_action();
        };
        self.missed = 0;
        self.awaiting = false;
        match self.phase {
            Phase::Init => {
                self.start = pos;
                self.leg_origin = pos;
                self.begin_out(Phase::RaOut);
            }
            Phase::RaOut => {
                self.steps_done += 1;
                self.secs += self.step_ms(CalAxis::Ra) / 1000.0;
                self.pts.push((self.secs, pos - self.leg_origin));
                self.record(CalDirection::West, self.steps_done - 1, pos);
                if let Some(r) = self.out_finished(CalAxis::Ra, pos) {
                    return r;
                }
            }
            Phase::RaBack => {
                let out = self.ra_fit.expect("fit made on the way out");
                let residual = (pos - self.leg_origin).len() / out.3.max(1e-9);
                self.record(CalDirection::East, self.steps_done, pos);
                if residual > self.p.max_residual {
                    return self.fail(StarCalRefusal::NotReturned { axis: CalAxis::Ra, residual });
                }
                self.ra_fit = Some((out.0, out.1, out.2, out.3, residual));
                self.leg_origin = pos;
                if self.p.clear_backlash {
                    self.phase = Phase::DecClear;
                    self.steps_done = 0;
                    self.enqueue_step(CalAxis::Dec, 1.0, true);
                } else {
                    self.begin_out(Phase::DecOut);
                }
            }
            Phase::DecClear => {
                self.steps_done += 1;
                self.record(CalDirection::Backlash, self.steps_done - 1, pos);
                if (pos - self.leg_origin).len() >= self.p.clear_px || self.steps_done >= self.p.clear_max_steps {
                    self.leg_origin = pos;
                    self.begin_out(Phase::DecOut);
                } else {
                    self.enqueue_step(CalAxis::Dec, 1.0, true);
                }
            }
            Phase::DecOut => {
                self.steps_done += 1;
                self.secs += self.step_ms(CalAxis::Dec) / 1000.0;
                self.pts.push((self.secs, pos - self.leg_origin));
                self.record(CalDirection::North, self.steps_done - 1, pos);
                if let Some(r) = self.out_finished(CalAxis::Dec, pos) {
                    return r;
                }
            }
            Phase::DecBack => {
                self.record(CalDirection::South, self.steps_done, pos);
                return self.finish(pos);
            }
            Phase::Finished => {}
        }
        self.next_action()
    }

    /// Starts a leg out: the first step, with its frame.
    fn begin_out(&mut self, phase: Phase) {
        self.phase = phase;
        self.steps_done = 0;
        self.secs = 0.0;
        self.pts.clear();
        self.pts.push((0.0, Vec2::default()));
        self.leg_origin = self.table.last().map(|r| Vec2::new(r.x, r.y)).unwrap_or(self.start);
        let axis = if phase == Phase::RaOut { CalAxis::Ra } else { CalAxis::Dec };
        // The first row of a leg is the place it begins at (as PHD2 writes step 0).
        let dir = if axis == CalAxis::Ra { CalDirection::West } else { CalDirection::North };
        let o = self.leg_origin;
        self.table.push(CalStepRecord { direction: dir, step: 0, dx: o.x - self.start.x, dy: o.y - self.start.y, x: o.x, y: o.y, dist: (o - self.start).len() });
        self.enqueue_step(axis, 1.0, true);
    }

    /// After a step out: has the star moved far enough, or are the steps used up? If so the way back (or a refusal) is set up.
    fn out_finished(&mut self, axis: CalAxis, pos: Vec2) -> Option<CalAction> {
        let dist = (pos - self.leg_origin).len();
        if dist < self.p.target_px && self.steps_done < self.p.max_steps {
            self.enqueue_step(axis, 1.0, true);
            return None;
        }
        if dist < 0.5 * self.p.target_px || dist < crate::starguide::MIN_CAL_MOTION_PX {
            return Some(self.fail(StarCalRefusal::TooLittleMotion { axis }));
        }
        let (slope, rms) = fit_line(&self.pts);
        if !rms.is_finite() || rms > self.p.max_noise_frac * dist {
            return Some(self.fail(StarCalRefusal::TooNoisy { axis, noise_frac: rms / dist }));
        }
        let total = self.secs;
        let n = self.steps_done;
        match axis {
            CalAxis::Ra => {
                self.ra_fit = Some((slope, total, n, dist, 0.0));
                self.phase = Phase::RaBack;
                self.dec_out_end = Vec2::default();
            }
            CalAxis::Dec => {
                self.dec_out_end = pos;
                self.phase = Phase::DecBack;
            }
        }
        // The same number of steps back, with one frame at the end.
        for _ in 0..n {
            let ms = self.step_ms(axis);
            chunks_of(axis, -ms, &mut self.chunks);
        }
        self.want_measure = true;
        // Remember what the way out gave for the Dec leg (the Ra one sits in ra_fit).
        if axis == CalAxis::Dec {
            self.dec_fit = Some((slope, total, n, dist, rms));
        } else {
            self.noise_ra = rms;
        }
        None
    }

    fn finish(&mut self, pos: Vec2) -> CalAction {
        let (ra_slope, ra_secs, ra_n, ra_dist, ra_res) = self.ra_fit.expect("ra leg");
        let (dec_slope, dec_secs, dec_n, dec_dist, dec_rms) = self.dec_fit.expect("dec leg");
        let _ = ra_dist;
        // The Dec way back: how far from where the way out began, and how much of the way out was left (the backlash).
        let north_end = self.dec_out_end - self.leg_origin;
        let e = pos - self.leg_origin;
        let u = north_end.normalized().unwrap_or(Vec2::new(1.0, 0.0));
        let remaining = e.x * u.x + e.y * u.y;
        let dec_residual = e.len() / dec_dist.max(1e-9);
        if dec_residual > self.p.max_residual {
            return self.fail(StarCalRefusal::NotReturned { axis: CalAxis::Dec, residual: dec_residual });
        }
        let cal = match StarCalibration::from_motion(ra_slope * ra_secs, ra_secs, dec_slope * dec_secs, dec_secs, self.p.dec_deg) {
            Ok(c) => c,
            Err(StarCalError::NotPerpendicular) => return self.fail(StarCalRefusal::NotPerpendicular),
            Err(StarCalError::TooLittleMotion) => return self.fail(StarCalRefusal::TooLittleMotion { axis: CalAxis::Ra }),
            Err(StarCalError::BadDuration) => return self.fail(StarCalRefusal::BadParams),
        };
        let backlash_px = remaining.max(0.0);
        let det = cal.ra_dir.x * cal.dec_dir.y - cal.ra_dir.y * cal.dec_dir.x;
        self.result = Some(StarCalResult {
            calibration: cal,
            ra_steps: ra_n,
            dec_steps: dec_n,
            ra_residual: ra_res,
            dec_residual,
            backlash_px,
            backlash_ms: backlash_px / cal.dec_rate.max(1e-9) * 1000.0,
            noise_px: self.noise_ra.max(dec_rms),
            ra_angle_deg: cal.ra_dir.y.atan2(cal.ra_dir.x).to_degrees(),
            dec_angle_deg: cal.dec_dir.y.atan2(cal.dec_dir.x).to_degrees(),
            mirrored: det < 0.0,
            steps: self.table.clone(),
        });
        self.phase = Phase::Finished;
        self.outcome = Some(CalAction::Done);
        CalAction::Done
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The result for a source and a side of the pier
// ---------------------------------------------------------------------------------------------------------------------------------

/// Why a saved calibration cannot be used on this side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreRefused {
    /// It is for another source.
    WrongSource,
    /// It is for the other side of the pier and the caller does not allow turning it over (or the side is not known).
    OtherSide,
}

/// A calibration with what it is for: one source, one side of the pier. It is never used for another source (the pixels differ).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalRecord {
    pub source: GuideSource,
    pub side: PierSide,
    pub calibration: StarCalibration,
    /// The camera was turned by a rotator since: the directions are a first guess ("rotated: recalibrate when you can").
    pub rotated: bool,
}

impl StarCalResult {
    pub fn record(&self, source: GuideSource, side: PierSide) -> CalRecord {
        CalRecord { source, side, calibration: self.calibration, rotated: false }
    }
}

impl CalRecord {
    /// The same calibration for the other side of the pier: the motions reverse ([`StarCalibration::turned_over`]).
    pub fn turned_over(&self) -> CalRecord {
        CalRecord { side: self.side.opposite(), calibration: self.calibration.turned_over(), ..*self }
    }

    /// The calibration to use for `source` on `side`: as saved, turned over, or refused. `side` is `None` when the pier side is not known
    /// (a mount at home or parked): it is then used as saved and never judged.
    pub fn restore(&self, source: GuideSource, side: Option<PierSide>, allow_turn: bool) -> Result<CalRecord, RestoreRefused> {
        if source != self.source {
            return Err(RestoreRefused::WrongSource);
        }
        match side {
            None => Ok(*self),
            Some(s) if s == self.side => Ok(*self),
            Some(_) if allow_turn => Ok(self.turned_over()),
            Some(_) => Err(RestoreRefused::OtherSide),
        }
    }

    /// The camera was turned by `deg` degrees (counter-clockwise in the image) by a rotator: the directions turn with it, as a first guess.
    pub fn rotated_by(&self, deg: f64) -> CalRecord {
        let (s, c) = deg.to_radians().sin_cos();
        let r = |v: Vec2| Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c);
        CalRecord { calibration: StarCalibration { ra_dir: r(self.calibration.ra_dir), dec_dir: r(self.calibration.dec_dir), ..self.calibration }, rotated: true, ..*self }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::simguide::{SimGuideCamera, SimGuideConfig};
    use crate::starguide::{StarTracker, TrackParams};

    /// Runs a calibration against the simulated camera the way the engine will: pulses, a settled frame, the tracker's measurement.
    pub(crate) fn drive(sim: &mut SimGuideCamera, p: CalParams) -> (Result<StarCalResult, StarCalRefusal>, Vec<f64>) {
        let (w, h) = (sim.width(), sim.height());
        let tp = TrackParams { search_radius: 45.0, ..TrackParams::default() };
        let f0 = sim.expose(2.0);
        let mut tr = StarTracker::lock_on(w, h, &f0, tp).expect("stars");
        let mut cal = StarCalibrator::new(p);
        let mut chunks = Vec::new();
        let mut act = cal.next_action();
        for _ in 0..2000 {
            match act {
                CalAction::Pulse { axis, ms } => {
                    chunks.push(ms.abs());
                    match axis {
                        CalAxis::Ra => sim.pulse_ra(ms),
                        CalAxis::Dec => sim.pulse_dec(ms),
                    }
                    sim.advance(ms.abs() / 1000.0 + 0.3);
                    act = cal.next_action();
                }
                CalAction::Measure => {
                    let f = sim.expose(2.0);
                    let m = tr.measure(w, h, &f);
                    act = cal.measured(m.offset);
                }
                CalAction::Done => return (Ok(cal.result().unwrap().clone()), chunks),
                CalAction::Failed(r) => return (Err(r), chunks),
            }
        }
        panic!("calibration did not end");
    }

    fn angle_diff(a: Vec2, b: Vec2) -> f64 {
        (a.x * b.y - a.y * b.x).atan2(a.x * b.x + a.y * b.y).to_degrees().abs()
    }

    fn params(sim: &SimGuideCamera, clear: bool) -> CalParams {
        let c = sim.config();
        CalParams::for_optics(c.scale(), c.guide_rate, c.dec_deg, clear)
    }

    fn check_against_truth(cfg: SimGuideConfig, clear: bool) -> StarCalResult {
        let mut sim = SimGuideCamera::new(cfg);
        let t = sim.true_calibration();
        let p = params(&sim, clear);
        let (r, chunks) = drive(&mut sim, p);
        let r = r.expect("calibration");
        assert!(chunks.iter().all(|c| *c <= MAX_CHUNK_MS + 1e-6), "a chunk was longer than 2.5 s");
        assert!(angle_diff(r.calibration.ra_dir, t.ra_dir) < 2.0, "ra angle {} vs {}", r.ra_angle_deg, t.ra_dir.y.atan2(t.ra_dir.x).to_degrees());
        assert!(angle_diff(r.calibration.dec_dir, t.dec_dir) < 3.0, "dec angle {} vs {}", r.dec_angle_deg, t.dec_dir.y.atan2(t.dec_dir.x).to_degrees());
        assert!((r.calibration.ra_rate / t.ra_rate - 1.0).abs() < 0.08, "ra rate {} vs {}", r.calibration.ra_rate, t.ra_rate);
        assert!((r.calibration.dec_rate / t.dec_rate - 1.0).abs() < 0.08, "dec rate {} vs {}", r.calibration.dec_rate, t.dec_rate);
        assert_eq!(r.calibration.dec_deg, t.dec_deg);
        r
    }

    #[test]
    fn recovers_the_true_calibration_with_seeing_and_noise() {
        let r = check_against_truth(SimGuideConfig::default(), false);
        assert!(!r.mirrored);
        assert!(r.backlash_px < 1.0);
        assert!(!r.steps.is_empty());
    }

    #[test]
    fn recovers_a_rotated_and_a_mirrored_camera() {
        for angle in [0.0, 95.0, 137.0, -60.0, 200.0] {
            check_against_truth(SimGuideConfig { camera_angle_deg: angle, seed: 7, ..SimGuideConfig::default() }, false);
        }
        let r = check_against_truth(SimGuideConfig { camera_angle_deg: 33.0, mirrored: true, seed: 9, ..SimGuideConfig::default() }, false);
        assert!(r.mirrored);
    }

    #[test]
    fn recovers_a_flipped_mount_as_the_turned_over_calibration() {
        let mut sim = SimGuideCamera::new(SimGuideConfig::default());
        let before = sim.true_calibration();
        sim.flip_pier();
        let p = params(&sim, false);
        let (r, _) = drive(&mut sim, p);
        let r = r.unwrap();
        let rec = r.record(GuideSource::GuideCamera, PierSide::West);
        let back = rec.turned_over();
        assert_eq!(back.side, PierSide::East);
        assert!(angle_diff(back.calibration.ra_dir, before.ra_dir) < 2.0);
        assert!(angle_diff(back.calibration.dec_dir, before.dec_dir) < 2.0);
    }

    #[test]
    fn high_declination_lengthens_the_ra_step_and_keeps_the_rate() {
        let lo = CalParams::for_optics(3.2, 0.5, 0.0, false);
        let hi = CalParams::for_optics(3.2, 0.5, 60.0, false);
        assert!((hi.ra_step_ms / lo.ra_step_ms - 2.0).abs() < 0.01);
        let r = check_against_truth(SimGuideConfig { dec_deg: 60.0, seed: 3, ..SimGuideConfig::default() }, false);
        assert!(r.ra_steps >= 4);
        let c = r.calibration;
        assert!((c.ra_rate_at(0.0) / c.ra_rate - 2.0).abs() < 0.01);
    }

    #[test]
    fn clearing_the_dec_backlash_gives_the_true_dec_rate_and_measures_it() {
        let cfg = SimGuideConfig { dec_backlash_arcsec: 16.0, seed: 5, ..SimGuideConfig::default() };
        let r = check_against_truth(cfg.clone(), true);
        let want_px = 16.0 / cfg.scale();
        assert!((r.backlash_px - want_px).abs() < 1.5, "backlash {} want {}", r.backlash_px, want_px);
        assert!(r.backlash_ms > 1000.0);
        // Without the clearing the first steps are lost to the lash: the rate comes out low or the calibration is refused.
        let mut sim = SimGuideCamera::new(cfg);
        let t = sim.true_calibration();
        let p = params(&sim, false);
        if let Ok(r) = drive(&mut sim, p).0 {
            assert!(r.calibration.dec_rate < t.dec_rate * 0.97, "no clearing should read low");
        }
    }

    #[test]
    fn refuses_too_little_motion() {
        // Guide pulses that move nothing: a rate of a hundredth of sidereal.
        let mut sim = SimGuideCamera::new(SimGuideConfig { guide_rate: 0.5, ..SimGuideConfig::default() });
        let mut p = params(&sim, false);
        p.max_steps = 3;
        p.ra_step_ms = 30.0;
        p.dec_step_ms = 30.0;
        assert_eq!(drive(&mut sim, p).0, Err(StarCalRefusal::TooLittleMotion { axis: CalAxis::Ra }));
    }

    #[test]
    fn refuses_a_star_that_does_not_come_back() {
        // A drift of 2 arc seconds a second carries the field away during the legs.
        let mut sim = SimGuideCamera::new(SimGuideConfig { drift_ra_arcsec_s: 3.0, drift_dec_arcsec_s: 0.0, seed: 4, ..SimGuideConfig::default() });
        let p = params(&sim, false);
        let r = drive(&mut sim, p).0;
        assert!(matches!(r, Err(StarCalRefusal::NotReturned { axis: CalAxis::Ra, .. }) | Err(StarCalRefusal::TooNoisy { .. })), "{:?}", r);
    }

    #[test]
    fn refuses_axes_that_are_not_perpendicular() {
        // Feed the state machine a crafted world: Dec+ moves the star almost along RA+.
        let mut cal = StarCalibrator::new(CalParams { max_steps: 10, ..CalParams::for_optics(3.2, 0.5, 0.0, false) });
        let mut pos = Vec2::new(100.0, 100.0);
        let mut act = cal.next_action();
        let mut leg_dec = false;
        for _ in 0..500 {
            match act {
                CalAction::Pulse { axis, ms } => {
                    leg_dec = axis == CalAxis::Dec;
                    let dir = if leg_dec { Vec2::new(0.9, 0.436) } else { Vec2::new(1.0, 0.0) };
                    pos = pos + dir * (ms / 1000.0 * 3.0);
                    act = cal.next_action();
                }
                CalAction::Measure => act = cal.measured(Some(pos)),
                CalAction::Failed(r) => {
                    assert_eq!(r, StarCalRefusal::NotPerpendicular);
                    assert!(leg_dec);
                    return;
                }
                CalAction::Done => panic!("accepted"),
            }
        }
        panic!("no end");
    }

    #[test]
    fn refuses_a_lost_star_after_the_allowed_misses_and_a_noisy_sky() {
        let mut cal = StarCalibrator::new(CalParams::for_optics(3.2, 0.5, 30.0, false));
        assert_eq!(cal.next_action(), CalAction::Measure);
        assert!(matches!(cal.measured(Some(Vec2::new(10.0, 10.0))), CalAction::Pulse { axis: CalAxis::Ra, .. }));
        let mut cal = StarCalibrator::new(CalParams::for_optics(3.2, 0.5, 30.0, false));
        assert_eq!(cal.next_action(), CalAction::Measure);
        assert_eq!(cal.measured(None), CalAction::Measure);
        assert_eq!(cal.measured(None), CalAction::Measure);
        assert_eq!(cal.measured(None), CalAction::Failed(StarCalRefusal::StarLost));
        // Noise: the star jumps about by 6 px between steps while it drifts along 3 px a second.
        let mut cal = StarCalibrator::new(CalParams { max_steps: 30, ..CalParams::for_optics(3.2, 0.5, 0.0, false) });
        let mut t = 0.0;
        let mut k = 0u32;
        let mut act = cal.next_action();
        let mut refused = None;
        for _ in 0..600 {
            match act {
                CalAction::Pulse { ms, .. } => {
                    t += ms / 1000.0;
                    act = cal.next_action();
                }
                CalAction::Measure => {
                    k += 1;
                    let jitter = if k.is_multiple_of(2) { 7.0 } else { -7.0 };
                    act = cal.measured(Some(Vec2::new(50.0 + t * 1.2, 50.0 + jitter)));
                }
                CalAction::Failed(r) => {
                    refused = Some(r);
                    break;
                }
                CalAction::Done => break,
            }
        }
        assert!(matches!(refused, Some(StarCalRefusal::TooNoisy { axis: CalAxis::Ra, .. })), "{:?}", refused);
    }

    #[test]
    fn bad_parameters_and_abort() {
        let mut cal = StarCalibrator::new(CalParams { target_px: 0.0, ..CalParams::for_optics(3.2, 0.5, 0.0, false) });
        assert_eq!(cal.next_action(), CalAction::Failed(StarCalRefusal::BadParams));
        let mut cal = StarCalibrator::new(CalParams::for_optics(3.2, 0.5, 0.0, false));
        cal.abort();
        assert_eq!(cal.next_action(), CalAction::Failed(StarCalRefusal::Aborted));
    }

    #[test]
    fn a_long_step_is_sent_in_chunks_of_at_most_two_and_a_half_seconds() {
        let mut p = CalParams::for_optics(3.2, 0.5, 0.0, false);
        p.ra_step_ms = 6200.0;
        let mut cal = StarCalibrator::new(p);
        assert_eq!(cal.next_action(), CalAction::Measure);
        let mut a = cal.measured(Some(Vec2::new(0.0, 0.0)));
        let mut got = Vec::new();
        while let CalAction::Pulse { ms, .. } = a {
            got.push(ms);
            a = cal.next_action();
        }
        assert_eq!(got, vec![2500.0, 2500.0, 1200.0]);
        assert_eq!(a, CalAction::Measure);
    }

    #[test]
    fn records_are_per_source_and_per_side() {
        let c = StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 2.0, dec_rate: 2.0, dec_deg: 10.0 };
        let rec = CalRecord { source: GuideSource::GuideCamera, side: PierSide::West, calibration: c, rotated: false };
        assert_eq!(rec.restore(GuideSource::MainCamera, Some(PierSide::West), true), Err(RestoreRefused::WrongSource));
        assert_eq!(rec.restore(GuideSource::GuideCamera, Some(PierSide::West), false), Ok(rec));
        assert_eq!(rec.restore(GuideSource::GuideCamera, Some(PierSide::East), false), Err(RestoreRefused::OtherSide));
        let t = rec.restore(GuideSource::GuideCamera, Some(PierSide::East), true).unwrap();
        assert_eq!(t.side, PierSide::East);
        assert_eq!(t.calibration.ra_dir, Vec2::new(-1.0, 0.0));
        assert_eq!(rec.restore(GuideSource::GuideCamera, None, false), Ok(rec));
        let r = rec.rotated_by(90.0);
        assert!(r.rotated);
        assert!((r.calibration.ra_dir.y - 1.0).abs() < 1e-9);
    }
}
