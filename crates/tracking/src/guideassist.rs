//! The Guiding Assistant (slice GA3 of docs/project/deep-sky/guiding-assistant/server-design.md): the pure parts, with no I/O and no clock of
//! their own. PHD2's published measurements and thresholds written again from its manual, except the seeing measure (PHD2's 1 s high-pass
//! filter) and the minimum-move recommendation (PHD2's `GetMinMoveRecs`), which are ported in `phd2::smartmove` (stage 4 of the PHD2
//! parity plan) and called from here.
//!
//! * [`MeasureStats`]: the star left alone. Fast motion (the seeing, PHD2's high-pass RMS), drift of both axes, RA peak to peak and largest RA rate, polar error.
//! * [`BacklashTest`]: Dec pulses north until the star moves steadily, then equal steps north, the same steps south, and back to where it
//!   started. The backlash is the south time that did not move the star, corrected for the drift.
//! * [`recommend`]: Dec mode and backlash compensation from the two, with the minimum moves PHD2's recommendation gives.
//!
//! Positions are pixels along the calibration's axes (`StarCalibration::to_axes`): positive is the way a positive pulse moves the star, and a
//! positive Dec pulse is what `DecMode::NorthOnly` allows.

use crate::phd2::smartmove::{DescriptiveStats, HighPassFilter};
use crate::starguide::DecMode;

/// The shortest and longest a measurement may be asked for (seconds).
pub const MIN_SECONDS: f64 = 10.0;
pub const MAX_SECONDS: f64 = 600.0;
/// The fewest frames a result is made from.
pub const MIN_SAMPLES: usize = 10;

/// Below this the backlash is left alone, above [`ONE_WAY_MS`] one-way Dec is recommended (PHD2's thresholds).
pub const COMPENSATE_MS: f64 = 100.0;
pub const ONE_WAY_MS: f64 = 3000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub ra: f64,
    pub dec: f64,
}

#[derive(Clone, Debug, Default)]
pub struct MeasureStats {
    samples: Vec<Sample>,
    /// The guide exposure (seconds): the high-pass filter's sample period, at least one second as in PHD2.
    exposure_s: f64,
}

/// What the measurement says, in pixels and seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measured {
    pub frames: usize,
    pub seconds: f64,
    /// PHD2's high-pass RMS (its Guiding Assistant's "RA HPF-RMS" and "Dec HPF-RMS"): the sigma of the offsets after a high-pass filter of
    /// 1 s cutoff, `alpha = 1 / (1 + max(1, exposure))`. The slow drift does not count.
    pub hf_ra_px: f64,
    pub hf_dec_px: f64,
    pub ra_drift_px_s: f64,
    pub dec_drift_px_s: f64,
    pub ra_peak_px: f64,
    /// The fastest RA motion over about ten seconds (the periodic error's steepest part).
    pub ra_rate_max_px_s: f64,
}

/// The least-squares line of `v` against `t`: (slope, value at t = 0).
fn fit(s: &[Sample], v: impl Fn(&Sample) -> f64) -> (f64, f64) {
    let n = s.len() as f64;
    let mt = s.iter().map(|x| x.t).sum::<f64>() / n;
    let mv = s.iter().map(&v).sum::<f64>() / n;
    let (mut top, mut bot) = (0.0, 0.0);
    for x in s {
        top += (x.t - mt) * (v(x) - mv);
        bot += (x.t - mt) * (x.t - mt);
    }
    let slope = if bot > 0.0 { top / bot } else { 0.0 };
    (slope, mv - slope * mt)
}

impl MeasureStats {
    /// A run at this guide exposure (seconds).
    pub fn new(exposure_s: f64) -> MeasureStats {
        MeasureStats { samples: Vec::new(), exposure_s }
    }

    /// The Dec positions with their times, the series PHD2's recommendation reads.
    pub fn dec_series(&self) -> Vec<(f64, f64)> {
        self.samples.iter().map(|s| (s.t, s.dec)).collect()
    }

    pub fn push(&mut self, s: Sample) {
        if s.t.is_finite() && s.ra.is_finite() && s.dec.is_finite() {
            self.samples.push(s);
        }
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn measured(&self) -> Option<Measured> {
        let s = &self.samples;
        if s.len() < MIN_SAMPLES {
            return None;
        }
        let exposure = self.exposure_s;
        let hf = |v: &dyn Fn(&Sample) -> f64| {
            let (mut f, mut st) = (HighPassFilter::new(1.0, exposure), DescriptiveStats::default());
            for x in s {
                st.add(f.add(v(x)));
            }
            st.sigma()
        };
        let lo = s.iter().map(|x| x.ra).fold(f64::INFINITY, f64::min);
        let hi = s.iter().map(|x| x.ra).fold(f64::NEG_INFINITY, f64::max);
        // the rate over windows of about ten seconds, each a fitted line, so the seeing does not count
        let mut rate_max = 0.0f64;
        let mut i = 0;
        while i + 1 < s.len() {
            let mut j = i + 1;
            while j + 1 < s.len() && s[j].t - s[i].t < 10.0 {
                j += 1;
            }
            if s[j].t - s[i].t >= 8.0 {
                rate_max = rate_max.max(fit(&s[i..=j], |x| x.ra).0.abs());
            }
            i += 1;
        }
        Some(Measured {
            frames: s.len(),
            seconds: s[s.len() - 1].t - s[0].t,
            hf_ra_px: hf(&|x| x.ra),
            hf_dec_px: hf(&|x| x.dec),
            ra_drift_px_s: fit(s, |x| x.ra).0,
            dec_drift_px_s: fit(s, |x| x.dec).0,
            ra_peak_px: hi - lo,
            ra_rate_max_px_s: rate_max,
        })
    }
}

/// The polar alignment error (arc minutes) a Dec drift means, PHD2's published relation: 3.82 x drift (arc seconds a minute) / cos(dec).
/// Far from the equator it is a rough number, and near the pole none is given.
pub fn polar_error_arcmin(dec_drift_arcsec_min: f64, dec_deg: f64) -> Option<f64> {
    let c = dec_deg.to_radians().cos();
    (c > 0.1).then(|| 3.8197 * dec_drift_arcsec_min.abs() / c)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Backlash
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BacklashParams {
    /// Dec travel of a second of pulse, pixels (the calibration's).
    pub dec_rate_px_s: f64,
    /// One step (milliseconds, at most 2500: the AM3 family ends a pulse after 3 s).
    pub step_ms: f64,
    pub steps: u32,
    /// The Dec drift with no pulses (pixels a second).
    pub drift_px_s: f64,
    /// The Dec seeing (pixels): a lost travel inside it is no backlash.
    pub noise_px: f64,
}

/// The longest one pulse of the test.
pub const MAX_STEP_MS: f64 = 2500.0;
const CLEAR_MAX: u32 = 10;
const RETURN_MAX: u32 = 12;
const LOST_MAX: u32 = 3;

impl BacklashParams {
    /// 8 steps of 2 s each way: 16 s of pulse, about 2 arc minutes at half the sidereal rate.
    pub fn new(dec_rate_px_s: f64, drift_px_s: f64, noise_px: f64) -> BacklashParams {
        BacklashParams { dec_rate_px_s, step_ms: 2000.0, steps: 8, drift_px_s, noise_px }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    Start,
    Clear,
    North,
    South,
    Return,
}

impl Leg {
    pub fn word(self) -> &'static str {
        match self {
            Leg::Start => "start",
            Leg::Clear => "clear",
            Leg::North => "north",
            Leg::South => "south",
            Leg::Return => "return",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BacklashRefusal {
    /// The star did not move on the north pulses.
    NoMotion,
    /// The south pulses moved it much less than the north ones (a binding axis or a bad balance).
    SouthWeak,
    StarLost,
}

impl BacklashRefusal {
    pub fn word(self) -> &'static str {
        match self {
            BacklashRefusal::NoMotion => "no_motion",
            BacklashRefusal::SouthWeak => "south_weak",
            BacklashRefusal::StarLost => "star_lost",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BacklashResult {
    pub ms: f64,
    pub px: f64,
    /// The gears took longer than all the south steps: the backlash is at least `ms`.
    pub at_least: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BacklashAction {
    /// A Dec pulse: signed milliseconds, positive north.
    Pulse(f64),
    /// A frame taken after the last pulse settled.
    Measure,
    Done,
    Failed(BacklashRefusal),
}

/// One step of the trace, for the picture: the leg and the star's Dec position relative to the start (pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracePoint {
    pub leg: Leg,
    pub dec_px: f64,
}

#[derive(Clone, Debug)]
pub struct BacklashTest {
    p: BacklashParams,
    leg: Leg,
    done_in_leg: u32,
    moved_steadily: u32,
    start: f64,
    last: (f64, f64),
    /// The drift-corrected travel of each step, north and south (positive the way it was asked).
    north: Vec<f64>,
    south: Vec<f64>,
    lost: u32,
    result: Option<Result<BacklashResult, BacklashRefusal>>,
    trace: Vec<TracePoint>,
    pulsed: bool,
}

impl BacklashTest {
    pub fn new(p: BacklashParams) -> BacklashTest {
        let p = BacklashParams { step_ms: p.step_ms.clamp(100.0, MAX_STEP_MS), steps: p.steps.max(2), ..p };
        BacklashTest { p, leg: Leg::Start, done_in_leg: 0, moved_steadily: 0, start: 0.0, last: (0.0, 0.0), north: vec![], south: vec![], lost: 0, result: None, trace: vec![], pulsed: false }
    }

    pub fn leg(&self) -> Leg {
        self.leg
    }

    /// The step of the leg now and how many it has (0 of 0 where the number is not fixed).
    pub fn progress(&self) -> (u32, u32) {
        match self.leg {
            Leg::North | Leg::South => ((self.done_in_leg + 1).min(self.p.steps), self.p.steps),
            _ => (0, 0),
        }
    }

    pub fn trace(&self) -> &[TracePoint] {
        &self.trace
    }

    pub fn result(&self) -> Option<Result<BacklashResult, BacklashRefusal>> {
        self.result
    }

    fn expected(&self) -> f64 {
        self.p.dec_rate_px_s * self.p.step_ms / 1000.0
    }

    pub fn next_action(&self) -> BacklashAction {
        match (self.leg, self.pulsed) {
            (Leg::Start, _) | (_, true) => BacklashAction::Measure,
            (Leg::Clear | Leg::North, false) => BacklashAction::Pulse(self.p.step_ms),
            (Leg::South, false) => BacklashAction::Pulse(-self.p.step_ms),
            (Leg::Return, false) => {
                let ms = -(self.last.0 - self.start) / self.p.dec_rate_px_s * 1000.0;
                BacklashAction::Pulse(ms.clamp(-MAX_STEP_MS, MAX_STEP_MS))
            }
        }
    }

    /// The pulse asked for was sent and has ended.
    pub fn pulsed(&mut self) {
        self.pulsed = true;
    }

    /// The star's Dec position (pixels) on a frame at `t` seconds, `None` when it was not found. Answers what to do next.
    pub fn measured(&mut self, dec: Option<f64>, t: f64) -> BacklashAction {
        // never act on a wild measurement: a star that is suddenly much further than a pulse can move it was not measured
        let wild = |d: f64| self.leg != Leg::Start && (d - self.last.0).abs() > (3.0 * self.expected()).max(8.0);
        let Some(d) = dec.filter(|d| !wild(*d)) else {
            self.lost += 1;
            if self.lost >= LOST_MAX {
                return self.finish(Err(BacklashRefusal::StarLost));
            }
            return BacklashAction::Measure;
        };
        self.lost = 0;
        let (before, t0) = self.last;
        self.last = (d, t);
        let drifted = self.p.drift_px_s * (t - t0);
        let travel = d - before - drifted;
        self.pulsed = false;
        match self.leg {
            Leg::Start => {
                self.start = d;
                self.leg = Leg::Clear;
            }
            Leg::Clear => {
                self.done_in_leg += 1;
                self.moved_steadily = if travel >= 0.6 * self.expected() { self.moved_steadily + 1 } else { 0 };
                if self.moved_steadily >= 2 {
                    self.leg = Leg::North;
                    self.done_in_leg = 0;
                } else if self.done_in_leg >= CLEAR_MAX {
                    return self.finish(Err(BacklashRefusal::NoMotion));
                }
            }
            Leg::North => {
                self.north.push(travel);
                self.done_in_leg += 1;
                if self.done_in_leg >= self.p.steps {
                    self.leg = Leg::South;
                    self.done_in_leg = 0;
                }
            }
            Leg::South => {
                self.south.push(-travel);
                self.done_in_leg += 1;
                if self.done_in_leg >= self.p.steps {
                    let r = self.judge();
                    if let Err(e) = r {
                        self.result = Some(Err(e));
                    } else {
                        self.result = Some(r);
                    }
                    self.leg = Leg::Return;
                    self.done_in_leg = 0;
                }
            }
            Leg::Return => {
                self.done_in_leg += 1;
            }
        }
        self.trace.push(TracePoint { leg: if self.trace.is_empty() { Leg::Start } else { self.leg_of_trace() }, dec_px: d - self.start });
        if self.leg == Leg::Return && ((self.last.0 - self.start).abs() <= (0.25 * self.expected()).max(2.0) || self.done_in_leg >= RETURN_MAX) {
            return BacklashAction::Done;
        }
        self.next_action()
    }

    /// The leg the point just measured belongs to (a leg that just began has no point of its own yet).
    fn leg_of_trace(&self) -> Leg {
        match self.leg {
            Leg::North if self.done_in_leg == 0 => Leg::Clear,
            Leg::South if self.done_in_leg == 0 => Leg::North,
            Leg::Return if self.done_in_leg == 0 => Leg::South,
            l => l,
        }
    }

    fn finish(&mut self, r: Result<BacklashResult, BacklashRefusal>) -> BacklashAction {
        self.result = Some(r);
        match r {
            Ok(_) => BacklashAction::Done,
            Err(e) => BacklashAction::Failed(e),
        }
    }

    fn judge(&self) -> Result<BacklashResult, BacklashRefusal> {
        let step_s = self.p.step_ms / 1000.0;
        let n = self.north.len() as f64;
        let north_step = self.north.iter().sum::<f64>() / n;
        if north_step < 0.5 * self.expected() {
            return Err(BacklashRefusal::NoMotion);
        }
        let north_rate = north_step / step_s;
        let asked_s = n * step_s;
        // the south steps once the gears have taken up: from the first that moves most of a north step
        let Some(first) = self.south.iter().position(|&v| v >= 0.75 * north_step) else {
            // moving slowly the whole time is a weak axis, not play in the gears
            if self.south.iter().rev().take(2).all(|&v| v >= 0.25 * north_step) {
                return Err(BacklashRefusal::SouthWeak);
            }
            let got = self.south.iter().map(|v| v.max(0.0)).sum::<f64>();
            let lost_s = (asked_s - got / north_rate).max(0.0);
            return Ok(BacklashResult { ms: lost_s * 1000.0, px: lost_s * north_rate, at_least: true });
        };
        let steady = &self.south[first..];
        if steady.iter().sum::<f64>() / (steady.len() as f64) < 0.9 * north_step {
            return Err(BacklashRefusal::SouthWeak);
        }
        let got: f64 = self.south.iter().sum();
        let lost_px = (north_step * n - got).max(0.0);
        let lost_px = if lost_px < (2.0 * self.p.noise_px).max(0.5) { 0.0 } else { lost_px };
        Ok(BacklashResult { ms: lost_px / north_rate * 1000.0, px: lost_px, at_least: false })
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Recommendations
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recommendation {
    pub min_move_ra_px: f64,
    pub min_move_dec_px: f64,
    /// The minimum moves are the smart default of the rig (PHD2 falls back to it when the seeing estimate is not credible).
    pub min_move_is_smart_default: bool,
    pub dec_mode: DecMode,
    pub backlash_ms: f64,
}

/// What to set. `now` is the Dec mode and compensation in use: they stay when the backlash was not measured. `min_move` is PHD2's
/// recommendation (`phd2::smartmove::min_move_recs`: RA, Dec) and `smart` whether it fell back to the rig's smart default.
pub fn recommend(m: &Measured, backlash: Option<BacklashResult>, now: (DecMode, f64), min_move: (f64, f64), smart: bool) -> Recommendation {
    let (dec_mode, backlash_ms) = match backlash {
        None => now,
        Some(b) if b.ms < COMPENSATE_MS => (DecMode::Both, 0.0),
        Some(b) if b.ms <= ONE_WAY_MS && !b.at_least => (DecMode::Both, (b.ms / 10.0).round() * 10.0),
        // the guider pulses against the drift: a star drifting toward +Dec needs south pulses only
        Some(_) => (if m.dec_drift_px_s > 0.0 { DecMode::SouthOnly } else { DecMode::NorthOnly }, 0.0),
    };
    Recommendation { min_move_ra_px: min_move.0, min_move_dec_px: min_move.1, min_move_is_smart_default: smart, dec_mode, backlash_ms }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simguide::{SimGuideCamera, SimGuideConfig};

    #[test]
    fn a_drift_and_seeing_are_read_back() {
        let mut m = MeasureStats::new(2.0);
        let mut r = crate::simguide::Rng::new(3);
        for i in 0..200 {
            let t = i as f64 * 2.0;
            m.push(Sample { t, ra: 0.3 * r.gauss() + 2.0 * (t / 100.0).sin(), dec: 0.01 * t + 0.2 * r.gauss() });
        }
        let v = m.measured().unwrap();
        assert!((v.dec_drift_px_s - 0.01).abs() < 0.0015, "{v:?}");
        // PHD2's 1 s high-pass at a 2 s exposure (alpha 1/3) keeps about 0.45 of white noise, and none of the slow motion
        assert!((v.hf_ra_px - 0.135).abs() < 0.03 && (v.hf_dec_px - 0.09).abs() < 0.03 && v.hf_ra_px > v.hf_dec_px, "{v:?}");
        assert!(v.ra_peak_px > 3.5 && v.ra_peak_px < 6.0 && v.ra_rate_max_px_s > 0.01, "{v:?}");
        assert!(MeasureStats::default().measured().is_none());
    }

    #[test]
    fn the_polar_error_follows_phd2() {
        assert!((polar_error_arcmin(1.0, 0.0).unwrap() - 3.82).abs() < 0.01);
        assert!((polar_error_arcmin(-1.0, 60.0).unwrap() - 7.64).abs() < 0.01);
        assert!(polar_error_arcmin(1.0, 89.0).is_none());
    }

    /// Runs the test on the simulated guide camera's mount: pulses move it, the camera's own truth is read.
    fn run(lash_ms: f64, drift_arcsec_s: f64) -> (BacklashTest, f64) {
        let cfg = SimGuideConfig { dec_backlash_ms: lash_ms, drift_dec_arcsec_s: drift_arcsec_s, drift_ra_arcsec_s: 0.0, pe_amp_arcsec: 0.0, ..SimGuideConfig::perfect() };
        let mut sim = SimGuideCamera::new(cfg);
        let cal = sim.true_calibration();
        let drift_px = drift_arcsec_s / sim.config().scale();
        let mut test = BacklashTest::new(BacklashParams::new(cal.dec_rate, drift_px, 0.0));
        let (mut t, mut act) = (0.0, test.next_action());
        let start_dec = cal.to_axes(sim.truth()).1;
        for _ in 0..200 {
            match act {
                BacklashAction::Pulse(ms) => {
                    sim.pulse_dec(ms);
                    sim.advance(ms.abs() / 1000.0);
                    t += ms.abs() / 1000.0;
                    test.pulsed();
                    act = test.next_action();
                }
                BacklashAction::Measure => {
                    sim.advance(1.0);
                    t += 1.0;
                    let d = cal.to_axes(sim.truth()).1;
                    act = test.measured(Some(d), t);
                }
                BacklashAction::Done | BacklashAction::Failed(_) => break,
            }
        }
        assert!(matches!(act, BacklashAction::Done), "{act:?} {:?}", test.result());
        let end = cal.to_axes(sim.truth()).1 - start_dec - drift_px * t;
        (test, end)
    }

    #[test]
    fn the_backlash_of_the_simulated_mount_is_recovered_and_the_star_comes_back() {
        for (lash, drift) in [(0.0, 0.0), (800.0, 0.0), (2400.0, 0.05), (3400.0, -0.05)] {
            let (test, end) = run(lash, drift);
            let got = test.result().unwrap().unwrap().ms;
            assert!((got - lash).abs() <= 120.0, "lash {lash} drift {drift}: got {got}");
            assert!(end.abs() < 4.0, "lash {lash}: ended {end} px from the start");
        }
    }

    #[test]
    fn a_backlash_longer_than_the_south_steps_is_at_least_that() {
        let (test, _) = run(19_000.0, 0.0);
        let r = test.result().unwrap().unwrap();
        assert!(r.at_least && r.ms > 10_000.0, "{r:?}");
    }

    #[test]
    fn an_axis_that_does_not_move_and_a_weak_south_are_refused() {
        let mut t = BacklashTest::new(BacklashParams::new(2.0, 0.0, 0.0));
        let mut act = t.next_action();
        let mut time = 0.0;
        while !matches!(act, BacklashAction::Failed(_)) {
            if let BacklashAction::Pulse(_) = act { t.pulsed(); act = t.next_action(); continue; }
            time += 1.0;
            act = t.measured(Some(0.0), time);
        }
        assert_eq!(act, BacklashAction::Failed(BacklashRefusal::NoMotion));
        // north moves 4 px a step, south only 2
        let mut t = BacklashTest::new(BacklashParams::new(2.0, 0.0, 0.0));
        let (mut act, mut pos, mut time) = (t.next_action(), 0.0, 0.0);
        for _ in 0..100 {
            match act {
                BacklashAction::Pulse(ms) => { pos += if ms > 0.0 { 4.0 } else { -2.0 }; t.pulsed(); act = t.next_action(); }
                BacklashAction::Measure => { time += 1.0; act = t.measured(Some(pos), time); }
                _ => break,
            }
        }
        assert_eq!(t.result(), Some(Err(BacklashRefusal::SouthWeak)));
    }

    #[test]
    fn a_star_that_jumps_is_not_measured_and_the_test_gives_no_answer() {
        let mut t = BacklashTest::new(BacklashParams::new(2.0, 0.0, 0.0));
        let (mut act, mut pos, mut time) = (t.next_action(), 0.0, 0.0);
        for _ in 0..100 {
            match act {
                BacklashAction::Pulse(ms) => { pos += if ms > 0.0 { 4.0 } else { -200.0 }; t.pulsed(); act = t.next_action(); }
                BacklashAction::Measure => { time += 1.0; act = t.measured(Some(pos), time); }
                _ => break,
            }
        }
        assert_eq!(t.result(), Some(Err(BacklashRefusal::StarLost)));
    }

    #[test]
    fn the_recommendations_follow_phd2s_thresholds() {
        let m = Measured { hf_ra_px: 0.2, hf_dec_px: 0.02, dec_drift_px_s: -0.01, ..Measured::default() };
        let b = |ms| Some(BacklashResult { ms, px: 1.0, at_least: false });
        let now = (DecMode::Off, 70.0);
        let mm = (0.3, 0.45);
        let r = recommend(&m, None, now, mm, false);
        assert_eq!((r.min_move_ra_px, r.min_move_dec_px, r.dec_mode, r.backlash_ms), (0.3, 0.45, DecMode::Off, 70.0));
        assert_eq!(recommend(&m, b(60.0), now, mm, false).backlash_ms, 0.0);
        let r = recommend(&m, b(1234.0), now, mm, true);
        assert_eq!((r.dec_mode, r.backlash_ms, r.min_move_is_smart_default), (DecMode::Both, 1230.0, true));
        assert_eq!(recommend(&m, b(3400.0), now, mm, false).dec_mode, DecMode::NorthOnly);
        assert_eq!(recommend(&Measured { dec_drift_px_s: 0.01, ..m }, b(3400.0), now, mm, false).dec_mode, DecMode::SouthOnly);
    }
}
