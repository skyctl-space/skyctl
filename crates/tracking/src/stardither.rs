//! The seeded dither planner of the star guider (slice G1b of docs/project/deep-sky/guiding-sources.md, section 4.3).
//!
//! With guiding on, a dither moves the guider's lock position, not the mount: [`StarTracker::shift_lock`] takes the lock by the planned
//! offset and the guider brings the picture to the new place (PHD2's way, and what ADR 0077 item 5 is amended to say). This module plans
//! the offset and watches the settling. It is pure: times are passed in, nothing is sent.
//!
//! * The walk is the seeded walk of ADR 0077 (`night.rs`, `Dither`): places inside a disc around where the run started, a move is the step
//!   from where the picture is to the next place, never shorter than a quarter of the radius, and the same seed gives the same places.
//!   The amplitude is in guide-camera pixels along the mount's axes; for another camera it is scaled by the optics ratio.
//! * RA only: the places lie on the RA axis.
//! * Never the same direction twice in a row (optional): a move within 30 degrees of the last one is drawn again.
//! * Settle by measurement with a guide camera ([`SettlePlan::ByMeasurement`]): the error stays within the tolerance for the settle time, or the
//!   time-out ends (the run goes on, the dither counts as not settled). Settle by time with the main camera ([`SettlePlan::ByTime`]): a settle
//!   by measurement would cost a whole light frame, so the move is made, the time is waited, and the next frame's measurement is judged with
//!   [`frame_is_suspect`] (more than three times the tolerance: tag `guide_suspect`).
//! * A dither is refused while the last one is still settling.
//!
//! Unverified on a real mount and real stars: the tests run on [`crate::simguide::SimGuideCamera`].

use crate::phd2::dither::{move_lock_position, DitherSpiral, LockFrame};
use crate::phd2::output::MountCal;
use crate::starguide::{Settle, SettleTracker, StarCalibration, StarTracker};
use skyctl_core::Vec2;

/// How the places of a run are chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DitherPattern {
    /// ADR 0077's seeded walk inside a disc (the default, unchanged).
    #[default]
    Walk,
    /// PHD2's square spiral (`phd2::dither`), in mount-axis pixels; the lock is kept inside the frame by reflecting the step.
    Spiral,
    /// PHD2's random dither: each axis a uniform draw in -amount..amount from the run's seeded stream (so a run is reproducible and logged).
    Random,
}

impl DitherPattern {
    /// `walk`, `random` or `spiral`: the words of the plan, the API and the log.
    pub fn word(self) -> &'static str {
        match self {
            DitherPattern::Walk => "walk",
            DitherPattern::Random => "random",
            DitherPattern::Spiral => "spiral",
        }
    }

    pub fn from_word(w: &str) -> Option<DitherPattern> {
        match w {
            "walk" => Some(DitherPattern::Walk),
            "random" => Some(DitherPattern::Random),
            "spiral" => Some(DitherPattern::Spiral),
            _ => None,
        }
    }
}

/// What a PHD2 pattern needs to move the lock: the guide image, the search region and the calibration in PHD2's form.
#[derive(Clone, Copy, Debug)]
pub struct LockSpace {
    pub frame: LockFrame,
    pub mount: MountCal,
}

#[derive(Clone, Copy, Debug)]
pub struct DitherConfig {
    /// The pattern (the walk unless chosen otherwise).
    pub pattern: DitherPattern,
    /// The radius of the walk, in guide-camera pixels.
    pub amplitude_px: f64,
    /// Dither along RA only.
    pub ra_only: bool,
    /// Never two moves in about the same direction in a row.
    pub no_repeat_direction: bool,
    pub seed: u64,
}

impl Default for DitherConfig {
    fn default() -> Self {
        DitherConfig { pattern: DitherPattern::Walk, amplitude_px: 5.0, ra_only: false, no_repeat_direction: true, seed: 1 }
    }
}

/// One planned dither: the move along the mount's axes in guide-camera pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DitherMove {
    pub ra_px: f64,
    pub dec_px: f64,
    /// Which dither of the run this is (from 1).
    pub index: u32,
}

impl DitherMove {
    pub fn len_px(&self) -> f64 {
        self.ra_px.hypot(self.dec_px)
    }

    /// The move in the picture of a camera: `cal` is that camera's calibration, `ratio` its pixel size on the sky divided by the guide
    /// camera's (1 for the guide camera itself; for the main camera guide arc seconds a pixel over main arc seconds a pixel).
    pub fn image_delta(&self, cal: &StarCalibration, ratio: f64) -> Vec2 {
        cal.ra_dir * (self.ra_px * ratio) + cal.dec_dir * (self.dec_px * ratio)
    }

    /// The move in the main camera's pixels along the axes, for the log and the picture.
    pub fn main_px(&self, ratio: f64) -> (f64, f64) {
        (self.ra_px * ratio, self.dec_px * ratio)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettleSpec {
    /// Within this many pixels (of the source camera).
    pub tolerance_px: f64,
    /// ... for this long (seconds).
    pub settle_secs: f64,
    /// ... or the wait ends after this long.
    pub timeout_secs: f64,
}

impl Default for SettleSpec {
    fn default() -> Self {
        SettleSpec { tolerance_px: 1.5, settle_secs: 10.0, timeout_secs: 60.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettlePlan {
    /// A guide camera: settle by measurement.
    ByMeasurement(SettleSpec),
    /// The main camera: wait this long (seconds); the next frame's measurement is judged against `tolerance_px`.
    ByTime { wait_secs: f64, tolerance_px: f64 },
}

impl SettlePlan {
    pub fn tolerance_px(&self) -> f64 {
        match self {
            SettlePlan::ByMeasurement(s) => s.tolerance_px,
            SettlePlan::ByTime { tolerance_px, .. } => *tolerance_px,
        }
    }
}

/// The frame after a settle by time: is its measured offset far (more than three times the tolerance) from the new lock position?
pub fn frame_is_suspect(error_px: f64, tolerance_px: f64) -> bool {
    error_px > 3.0 * tolerance_px
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DitherRefused {
    /// The last dither is still settling (PHD2's refusal).
    Settling,
    /// An amplitude of nothing.
    NoAmplitude,
    /// A PHD2 pattern needs the guide image's size and the calibration (`begin_in`).
    NoFrame,
    /// The lock could not be moved (the dither is not a number, or leaves the image altogether).
    LockRefused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DitherOutcome {
    Settled,
    /// The time-out ended first: the run goes on and the dither is logged as not settled (`dither_not_settled`).
    NotSettled,
}

enum Running {
    Measured(SettleTracker),
    Timed { started: f64, wait: f64 },
}

pub struct DitherPlanner {
    cfg: DitherConfig,
    rng: u64,
    at: (f64, f64),
    last: Option<(f64, f64)>,
    running: Option<Running>,
    count: u32,
    failed: u32,
    spiral: DitherSpiral,
    /// The move of the lock made by the last dither, in image pixels (after any reflection).
    last_image: Option<Vec2>,
}

impl DitherPlanner {
    pub fn new(cfg: DitherConfig) -> DitherPlanner {
        // The same stream as `night.rs`'s `Dither` for the same seed.
        DitherPlanner { cfg, rng: cfg.seed ^ 0x9E37_79B9_7F4A_7C15, at: (0.0, 0.0), last: None, running: None, count: 0, failed: 0, spiral: DitherSpiral::new(), last_image: None }
    }

    fn next_u64(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Where the picture sits now, relative to where the run began (guide pixels along RA and Dec).
    pub fn at(&self) -> (f64, f64) {
        self.at
    }
    /// Whether this walk moves along RA only.
    pub fn ra_only(&self) -> bool { self.cfg.ra_only }
    pub fn amplitude_px(&self) -> f64 { self.cfg.amplitude_px }
    pub fn pattern(&self) -> DitherPattern { self.cfg.pattern }
    /// The spiral's RA-only choice of the next step (PHD2 decides it for every dither from the Dec mode).
    pub fn set_ra_only(&mut self, yes: bool) { self.cfg.ra_only = yes; }
    /// The amount of the spiral's steps, in pixels (PHD2 passes it on every dither).
    pub fn set_amplitude(&mut self, px: f64) { self.cfg.amplitude_px = px; }
    /// The move the last dither made to the lock, in image pixels, as it was made (the reflection that was used included).
    pub fn last_image_delta(&self) -> Option<Vec2> { self.last_image }

    pub fn count(&self) -> u32 {
        self.count
    }
    /// Dithers that did not settle.
    pub fn failed(&self) -> u32 {
        self.failed
    }
    #[cfg(test)]
    fn reset_settle(&mut self) { self.running = None; }
    pub fn settling(&self) -> bool {
        self.running.is_some()
    }

    /// The mount was sent somewhere (a flip's Go to, a new target): this is the new start. The next dither is not held to the old walk.
    pub fn reset(&mut self) {
        self.at = (0.0, 0.0);
        self.last = None;
        self.running = None;
        self.spiral.reset();
    }

    /// The next move, without making it. The walk advances.
    fn plan(&mut self) -> DitherMove {
        let r = self.cfg.amplitude_px;
        let mut mv = (-self.at.0, -self.at.1);
        for _ in 0..80 {
            let (x, y) = (self.unit() * 2.0 - 1.0, self.unit() * 2.0 - 1.0);
            let to = if self.cfg.ra_only {
                (x * r, 0.0)
            } else {
                if x * x + y * y > 1.0 {
                    continue;
                }
                (x * r, y * r)
            };
            let d = (to.0 - self.at.0, to.1 - self.at.1);
            let l = d.0.hypot(d.1);
            if l < r * 0.25 {
                continue;
            }
            if self.cfg.no_repeat_direction {
                if let Some(p) = self.last {
                    let pl = p.0.hypot(p.1);
                    if pl > 0.0 && (d.0 * p.0 + d.1 * p.1) / (l * pl) > 0.866 {
                        continue;
                    }
                }
            }
            mv = d;
            break;
        }
        self.at = (self.at.0 + mv.0, self.at.1 + mv.1);
        self.last = Some(mv);
        self.count += 1;
        DitherMove { ra_px: mv.0, dec_px: mv.1, index: self.count }
    }

    /// Starts a dither: plans the move, shifts the tracker's lock position by it (the guider then brings the picture there) and starts
    /// the settle. `cal` and `ratio` are those of the source being guided (see [`DitherMove::image_delta`]).
    pub fn begin(&mut self, now_secs: f64, tracker: &mut StarTracker, cal: &StarCalibration, ratio: f64, plan: SettlePlan) -> Result<DitherMove, DitherRefused> {
        self.begin_in(now_secs, tracker, cal, ratio, plan, None)
    }

    /// [`begin`](Self::begin) with what a PHD2 pattern needs. The walk ignores `lock`; the spiral and the random pattern refuse to start without it.
    pub fn begin_in(&mut self, now_secs: f64, tracker: &mut StarTracker, cal: &StarCalibration, ratio: f64, plan: SettlePlan, lock: Option<&LockSpace>) -> Result<DitherMove, DitherRefused> {
        if self.running.is_some() {
            return Err(DitherRefused::Settling);
        }
        if self.cfg.amplitude_px <= 0.0 || self.cfg.amplitude_px.is_nan() {
            return Err(DitherRefused::NoAmplitude);
        }
        let mv = match (self.cfg.pattern, lock) {
            (DitherPattern::Walk, _) => {
                let mv = self.plan();
                let d = mv.image_delta(cal, ratio);
                tracker.shift_lock(d);
                self.last_image = Some(d);
                mv
            }
            (_, None) => return Err(DitherRefused::NoFrame),
            (pattern, Some(ls)) => {
                // PHD2's: the step in the mount's axes, moved to the camera through the calibration, reflected at the edges
                let amount = self.cfg.amplitude_px * ratio;
                let step = if pattern == DitherPattern::Spiral {
                    self.spiral.get_dither(amount, self.cfg.ra_only)
                } else {
                    // `MyFrame::Dither`: dRa = amount * (u * 2 - 1); dDec the same unless RA only (and then no draw is made)
                    let ra = amount * (self.unit() * 2.0 - 1.0);
                    (ra, if self.cfg.ra_only { 0.0 } else { amount * (self.unit() * 2.0 - 1.0) })
                };
                let at = tracker.lock();
                let m = move_lock_position((at.x, at.y), step, &ls.mount, &ls.frame, false).map_err(|_| DitherRefused::LockRefused)?;
                let d = Vec2::new(m.camera_delta.0, m.camera_delta.1);
                tracker.shift_lock(d);
                self.last_image = Some(d);
                // reported along our axes (RA+, Dec+), where a step of PHD2's positive Dec goes the other way from our Dec+
                let (a, b) = cal.to_axes(d);
                self.at = (self.at.0 + a, self.at.1 + b);
                self.last = Some((a, b));
                self.count += 1;
                DitherMove { ra_px: a, dec_px: b, index: self.count }
            }
        };
        self.running = Some(match plan {
            SettlePlan::ByMeasurement(s) => Running::Measured(SettleTracker::start(now_secs, s.tolerance_px, s.settle_secs, s.timeout_secs)),
            SettlePlan::ByTime { wait_secs, .. } => Running::Timed { started: now_secs, wait: wait_secs },
        });
        Ok(mv)
    }

    /// Feeds the error after a frame (`None`: no measurement). Returns the outcome once, when the settle ends; `None` while it goes on or
    /// when nothing is settling.
    pub fn update(&mut self, now_secs: f64, error_px: Option<f64>) -> Option<DitherOutcome> {
        let out = match self.running.as_mut()? {
            Running::Measured(t) => match t.update(now_secs, error_px) {
                Settle::Settling => return None,
                Settle::Settled => DitherOutcome::Settled,
                Settle::TimedOut => DitherOutcome::NotSettled,
            },
            Running::Timed { started, wait } => {
                if now_secs - *started < *wait {
                    return None;
                }
                DitherOutcome::Settled
            }
        };
        self.running = None;
        if out == DitherOutcome::NotSettled {
            self.failed += 1;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simguide::{SimGuideCamera, SimGuideConfig};
    use crate::starguide::{GuideParams, StarGuide, TrackParams};

    fn cal() -> StarCalibration {
        StarCalibration { ra_dir: Vec2::new(0.0, 1.0), dec_dir: Vec2::new(-1.0, 0.0), ra_rate: 2.0, dec_rate: 2.0, dec_deg: 20.0 }
    }

    fn walk(cfg: DitherConfig, n: usize) -> Vec<DitherMove> {
        let mut p = DitherPlanner::new(cfg);
        (0..n).map(|_| p.plan()).collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_walk_and_another_seed_another() {
        let c = DitherConfig { seed: 42, ..DitherConfig::default() };
        assert_eq!(walk(c, 20), walk(c, 20));
        assert_ne!(walk(c, 20), walk(DitherConfig { seed: 43, ..c }, 20));
    }

    #[test]
    fn the_walk_never_leaves_the_amplitude_and_every_step_is_a_real_one() {
        let c = DitherConfig { amplitude_px: 4.0, no_repeat_direction: false, ..DitherConfig::default() };
        let mut p = DitherPlanner::new(c);
        for _ in 0..500 {
            let m = p.plan();
            assert!(m.len_px() >= 1.0 - 1e-9, "step {}", m.len_px());
            let (a, d) = p.at();
            assert!(a.hypot(d) <= 4.0 + 1e-9);
        }
    }

    #[test]
    fn the_walk_scales_with_the_radius_for_the_same_seed() {
        // The same stream as night.rs's walk: doubling the radius doubles every place, so the places are the same ones.
        let mut p = DitherPlanner::new(DitherConfig { amplitude_px: 10.0, no_repeat_direction: false, seed: 7, ..DitherConfig::default() });
        let mut q = DitherPlanner::new(DitherConfig { amplitude_px: 20.0, no_repeat_direction: false, seed: 7, ..DitherConfig::default() });
        for _ in 0..30 {
            p.plan();
            q.plan();
        }
        assert!((q.at().0 - 2.0 * p.at().0).abs() < 1e-6 && (q.at().1 - 2.0 * p.at().1).abs() < 1e-6);
    }

    #[test]
    fn never_the_same_direction_twice_in_a_row() {
        let ms = walk(DitherConfig { seed: 9, ..DitherConfig::default() }, 200);
        for w in ms.windows(2) {
            let (a, b) = (w[0], w[1]);
            let cos = (a.ra_px * b.ra_px + a.dec_px * b.dec_px) / (a.len_px() * b.len_px());
            assert!(cos <= 0.866 + 1e-9, "cos {cos}");
        }
        // Without the option such pairs do occur.
        let ms = walk(DitherConfig { seed: 9, no_repeat_direction: false, ..DitherConfig::default() }, 200);
        assert!(ms.windows(2).any(|w| (w[0].ra_px * w[1].ra_px + w[0].dec_px * w[1].dec_px) / (w[0].len_px() * w[1].len_px()) > 0.866));
    }

    #[test]
    fn ra_only_stays_on_the_ra_axis_and_alternates() {
        let ms = walk(DitherConfig { ra_only: true, seed: 5, ..DitherConfig::default() }, 100);
        assert!(ms.iter().all(|m| m.dec_px == 0.0 && m.ra_px != 0.0));
        assert!(ms.windows(2).all(|w| w[0].ra_px.signum() != w[1].ra_px.signum()));
    }

    #[test]
    fn the_move_is_scaled_to_the_other_camera_and_turned_by_its_calibration() {
        let m = DitherMove { ra_px: 3.0, dec_px: -2.0, index: 1 };
        let d = m.image_delta(&cal(), 1.0);
        assert!((d.x - 2.0).abs() < 1e-9 && (d.y - 3.0).abs() < 1e-9);
        let d = m.image_delta(&cal(), 0.5);
        assert!((d.x - 1.0).abs() < 1e-9 && (d.y - 1.5).abs() < 1e-9);
        assert_eq!(m.main_px(0.5), (1.5, -1.0));
    }

    #[test]
    fn settle_by_time_waits_and_the_frame_is_judged_after() {
        let mut p = DitherPlanner::new(DitherConfig::default());
        let sim = SimGuideCamera::new(SimGuideConfig::perfect());
        let mut sim = sim;
        let f = sim.expose(1.0);
        let mut tr = StarTracker::lock_on(sim.width(), sim.height(), &f, TrackParams::default()).unwrap();
        let plan = SettlePlan::ByTime { wait_secs: 8.0, tolerance_px: 1.5 };
        let m = p.begin(100.0, &mut tr, &cal(), 1.0, plan).unwrap();
        assert_eq!(m.index, 1);
        assert_eq!(p.begin(101.0, &mut tr, &cal(), 1.0, plan), Err(DitherRefused::Settling));
        assert_eq!(p.update(104.0, Some(9.0)), None);
        assert_eq!(p.update(108.0, None), Some(DitherOutcome::Settled));
        assert!(!p.settling());
        assert_eq!(p.update(109.0, None), None);
        assert!(frame_is_suspect(4.6, 1.5) && !frame_is_suspect(4.4, 1.5));
        assert!(p.begin(110.0, &mut tr, &cal(), 1.0, plan).is_ok());
    }

    #[test]
    fn no_amplitude_is_refused() {
        let mut p = DitherPlanner::new(DitherConfig { amplitude_px: 0.0, ..DitherConfig::default() });
        let mut sim = SimGuideCamera::new(SimGuideConfig::perfect());
        let f = sim.expose(1.0);
        let mut tr = StarTracker::lock_on(sim.width(), sim.height(), &f, TrackParams::default()).unwrap();
        assert_eq!(p.begin(0.0, &mut tr, &cal(), 1.0, SettlePlan::ByMeasurement(SettleSpec::default())), Err(DitherRefused::NoAmplitude));
    }

    /// The closed loop: dither, guide, and watch the settle, on a simulated camera with seeing and noise.
    fn closed_loop(guided: bool, seed: u64) -> (Option<DitherOutcome>, f64) {
        let mut sim = SimGuideCamera::new(SimGuideConfig { seed, ..SimGuideConfig::default() });
        let (w, h) = (sim.width(), sim.height());
        let truth = sim.true_calibration();
        let f = sim.expose(2.0);
        let mut tr = StarTracker::lock_on(w, h, &f, TrackParams::default()).unwrap();
        let mut guide = StarGuide::new(truth, GuideParams::default());
        let mut pl = DitherPlanner::new(DitherConfig { amplitude_px: 6.0, seed, ..DitherConfig::default() });
        let spec = SettleSpec { tolerance_px: 1.5, settle_secs: 10.0, timeout_secs: 60.0 };
        // Settle in first.
        let mut now = 0.0;
        for _ in 0..8 {
            now += 2.0;
            let m = tr.measure(w, h, &sim.expose(2.0));
            if let Some(o) = m.offset {
                let s = guide.step(o, truth.dec_deg);
                sim.pulse_ra(s.ra_ms);
                sim.pulse_dec(s.dec_ms);
            }
        }
        pl.begin(now, &mut tr, &truth, 1.0, SettlePlan::ByMeasurement(spec)).unwrap();
        let start = now;
        let mut outcome = None;
        for _ in 0..60 {
            now += 2.0;
            let m = tr.measure(w, h, &sim.expose(2.0));
            if guided {
                if let Some(o) = m.offset {
                    let s = guide.step(o, truth.dec_deg);
                    sim.pulse_ra(s.ra_ms);
                    sim.pulse_dec(s.dec_ms);
                }
            }
            if let Some(o) = pl.update(now, m.offset.map(|o| o.len())) {
                outcome = Some(o);
                break;
            }
        }
        (outcome, now - start)
    }

    #[test]
    fn a_guided_dither_settles_by_measurement_and_an_unguided_one_times_out() {
        for seed in [1u64, 2, 3] {
            let (o, secs) = closed_loop(true, seed);
            assert_eq!(o, Some(DitherOutcome::Settled), "seed {seed}");
            assert!(secs < 40.0, "took {secs} s");
        }
        let (o, secs) = closed_loop(false, 1);
        assert_eq!(o, Some(DitherOutcome::NotSettled));
        assert!(secs >= 58.0);
    }

    #[test]
    fn a_failed_settle_is_counted_and_the_next_dither_is_allowed() {
        let mut p = DitherPlanner::new(DitherConfig::default());
        let mut sim = SimGuideCamera::new(SimGuideConfig::perfect());
        let f = sim.expose(1.0);
        let mut tr = StarTracker::lock_on(sim.width(), sim.height(), &f, TrackParams::default()).unwrap();
        let plan = SettlePlan::ByMeasurement(SettleSpec { tolerance_px: 1.0, settle_secs: 5.0, timeout_secs: 20.0 });
        p.begin(0.0, &mut tr, &cal(), 1.0, plan).unwrap();
        assert_eq!(p.update(10.0, Some(5.0)), None);
        assert_eq!(p.update(21.0, Some(5.0)), Some(DitherOutcome::NotSettled));
        assert_eq!(p.failed(), 1);
        assert!(p.begin(22.0, &mut tr, &cal(), 1.0, plan).is_ok());
        p.reset();
        assert!(!p.settling());
        assert_eq!(p.at(), (0.0, 0.0));
    }

    #[test]
    fn the_phd2_patterns_step_in_the_mount_axes_and_the_random_one_is_seeded() {
        use crate::phd2::dither::LockFrame;
        let mut sim = SimGuideCamera::new(SimGuideConfig::perfect());
        let f = sim.expose(1.0);
        let c = cal();
        let ls = LockSpace { frame: LockFrame { width: sim.width(), height: sim.height(), search_region: 12 }, mount: c.mount_cal(0.0) };
        let plan = SettlePlan::ByMeasurement(SettleSpec::default());
        let run = |pattern: DitherPattern, seed: u64, ra_only: bool| {
            let mut tr = StarTracker::lock_on(sim.width(), sim.height(), &f, TrackParams::default()).unwrap();
            let mut p = DitherPlanner::new(DitherConfig { pattern, amplitude_px: 3.0, ra_only, no_repeat_direction: false, seed });
            let mut v = vec![];
            for i in 0..6 {
                let m = p.begin_in(f64::from(i) * 100.0, &mut tr, &c, 1.0, plan, Some(&ls)).unwrap();
                assert_eq!(p.update(f64::from(i) * 100.0 + 50.0, None), None);
                p.reset_settle();
                v.push((m.ra_px, m.dec_px));
            }
            v
        };
        // both axes: the spiral's first steps are (0, 1), (1, 0), (0, -1) times 3 px along the mount's axes; PHD2's positive Dec is against our Dec+
        let sp = run(DitherPattern::Spiral, 1, false);
        assert!((sp[0].0).abs() < 1e-9 && (sp[0].1 + 3.0).abs() < 1e-9 && (sp[1].0 - 3.0).abs() < 1e-9 && (sp[1].1).abs() < 1e-9, "{sp:?}");
        // the same seed, the same draws; RA only keeps Dec at nothing
        assert_eq!(run(DitherPattern::Random, 4, false), run(DitherPattern::Random, 4, false));
        assert_ne!(run(DitherPattern::Random, 4, false), run(DitherPattern::Random, 5, false));
        assert!(run(DitherPattern::Random, 4, true).iter().all(|m| m.1.abs() < 1e-9));
        // a PHD2 pattern without the frame is refused
        let mut tr = StarTracker::lock_on(sim.width(), sim.height(), &f, TrackParams::default()).unwrap();
        let mut p = DitherPlanner::new(DitherConfig { pattern: DitherPattern::Random, ..DitherConfig::default() });
        assert_eq!(p.begin(0.0, &mut tr, &c, 1.0, plan), Err(DitherRefused::NoFrame));
    }
}
