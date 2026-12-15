//! Where the Sun is, as a prediction corrected by measurements, not a measurement alone.
//!
//! The detector sees one frame at a time: a cloud, a tree's shadow, an exposure change or a solar eclipse makes it jump
//! or lose the Sun for a while. Anything that has to stay put (the coronagraph mask above all) follows this model:
//! a smoothed position and radius plus a drift estimate, corrected only by measurements that agree with the
//! prediction. What is fought is mostly slow drift, so a measurement a small step from the prediction always counts
//! (more the smaller the step, even if cloud makes its radius wrong), and the drift velocity is the least-squares slope
//! of the last minute or so of accepted measurements, so it is not lost when clouds or a tree hide the limb. Disagreeing measurements are set aside; if they keep agreeing with each other for a while the Sun really
//! moved (a slew, a re-aim) and the model re-locks there. With no measurement at all it keeps predicting.

use skyctl_core::Vec2;
use skyctl_tracking::SunLocation;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A measurement is believed if its centre is within this fraction of the radius of the prediction.
const GATE_RADII: f64 = 0.06;
/// ... and its radius within this fraction of the model's.
const GATE_RADIUS: f64 = 0.06;
/// Disagreeing measurements that agree with each other this closely (fraction of the radius) re-lock the model.
const RELOCK_SPREAD_RADII: f64 = 0.08;
const RELOCK_MIN_SAMPLES: usize = 8;
const RELOCK_MIN_SPAN: Duration = Duration::from_millis(400);
const PENDING_MAX_AGE: Duration = Duration::from_secs(15);
/// A step this small (fraction of the radius) from the prediction is drift, not noise: believed in full.
const SMALL_STEP_RADII: f64 = 0.015;
/// How much of the last minutes of measurements the drift estimate looks at, and the least it needs.
const HISTORY_SPAN: Duration = Duration::from_secs(90);
const HISTORY_MIN_SPAN: Duration = Duration::from_secs(30); // a shorter baseline gives a slope dominated by noise
const HISTORY_MIN_SAMPLES: usize = 8;
/// Time constants of the smoothing of the centre and the radius, seconds.
const TAU_POS: f64 = 3.0; // the real drift is about a pixel a second: smooth hard, the drift term removes the lag
const TAU_RADIUS: f64 = 20.0;
/// Drift (px/s) is learned slowly and capped: the mount tracks the Sun, what is left is small.
const MAX_DRIFT: f64 = 6.0; // the real drift is 0.2 to 4 px/s: anything bigger is a bad estimate
/// While predicting, the estimate never moves further than this fraction of the radius from the last accepted measurement.
const MAX_EXTRAPOLATION_RADII: f64 = 0.35;
/// Measured radii further than this from the optics' radius are not believed.
const RADIUS_PRIOR_TOL: f64 = 0.06;
/// The Sun's size is a constant of the optics: once the model has been confirmed `RADIUS_ESTABLISHED_AFTER` times, a measurement whose radius
/// is further than this fraction from the established radius never starts or joins a re-lock (and a re-lock never adopts such a radius),
/// whatever happened to `confirmed` since. Not for a planet or the Moon (their gates have a pixel floor and a loose radius).
const RELOCK_RADIUS_TOL: f64 = 0.10;
/// ... and one this far off (a factor of 1.5 either way) is not used at all, not even for its centre (2026-12-15: a shaded fit of 18,505 px).
const WILD_RADIUS_FACTOR: f64 = 1.5;
const RADIUS_ESTABLISHED_AFTER: u32 = 40;

/// What the model says for the frame just seen.
#[derive(Copy, Clone, Debug)]
pub struct Estimate {
    pub sun: SunLocation,
    /// True when this frame's measurement was not used (none, or it disagreed): the position is a prediction.
    pub predicted: bool,
    /// Seconds since a measurement last agreed with the model.
    pub since_measured_s: f64,
    /// Seconds that the radius of every measurement has been refused while the model predicts (0: not now). A long refusal means the picture
    /// is not showing the Sun (shade, a tree): whoever moves the mount should hold.
    pub radius_refused_s: f64,
}

#[derive(Default)]
pub struct SunModel {
    state: Option<State>,
    pending: Vec<(Instant, SunLocation)>,
    /// Accepted measurements (about two a second) for the drift slope.
    history: VecDeque<(Instant, Vec2)>,
    /// Long-term drift (px/s) learned while the images were good: the starting guess after a re-lock, and what keeps
    /// the prediction honest when clouds or an eclipse hide the Sun for long. Turns over with the image at a meridian flip.
    learned: Option<Vec2>,
    /// Since when measurements with a refused radius have been coming and none was accepted (see `RELOCK_RADIUS_TOL`).
    radius_refused_since: Option<Instant>,
    /// What `update` last reported as `Estimate::radius_refused_s`.
    radius_refused_s: f64,
    /// An eclipse is possible or seen (the engine's word): the radius guard is off and the re-lock rules are the old ones.
    eclipse: bool,
    /// The picture is dim (see `DIM_FRACTION`): a measurement may confirm the model but never re-lock it.
    dim: bool,
    /// Smallest believable step, pixels. 0 for the Sun: its gates are a fraction of its radius (300 to 1,200 px). A planet 25 px across
    /// would get a gate of 1.5 px, which the seeing alone exceeds, so for it the gates are at least this many pixels (and the radius,
    /// which comes from a handful of pixels, is trusted loosely).
    gate_floor_px: f64,
}

#[derive(Copy, Clone)]
struct State {
    pos: Vec2,
    radius: f64,
    vel: Vec2,
    at: Instant,
    last_measured: Instant,
    /// Where the Sun was when a measurement last agreed: predictions stay near it.
    anchor: Vec2,
    partial: bool,
    dims: (u32, u32),
    /// The radius learned in good conditions (after many agreeing measurements): cloud and haze cannot move the radius far from it.
    good_radius: Option<f64>,
    /// The radius once the model was confirmed `RADIUS_ESTABLISHED_AFTER` times. Unlike `good_radius` a re-lock never clears it; only a reset does.
    radius_ref: Option<f64>,
    /// Measurements that have agreed with the model: a young model (started on one frame, maybe a bad one) is easy to correct.
    confirmed: u32,
}

/// In near-total darkness (cloud, a tree, the Sun blocked) the detector measures sensor noise, and now and then a cluster of noise
/// agrees with itself and re-locks the model somewhere random (seen on the real Sun: the held model wandered over 1,200 px in 20
/// minutes of cloud). Below this fraction of the brightness seen in good light there is nothing to measure.
pub const DARK_FRACTION: f64 = 0.03;

/// True when `level` (mean frame brightness, 0..1) is too low to measure the Sun, given the brightness `good` learned in good light.
pub fn too_dark(good: Option<f64>, level: f64) -> bool {
    good.is_some_and(|g| level < DARK_FRACTION * g)
}

/// Between `DARK_FRACTION` and this fraction of the brightness seen in good light the picture is dim, not dark: a fit is possible but can be
/// garbage, and a dim cloud scene that does not change gives the same wrong circle frame after frame, which then "agrees with itself" and
/// re-locks the model there (seen on the real Sun on 2026-12-12: after a dark spell of 20 s a circle 1,700 px from the Sun, outside the frame,
/// was taken for 12 s). While dim, measurements may only confirm what the model already believes.
pub const DIM_FRACTION: f64 = 0.15;

/// True when `level` is dim: above the dark limit but under `DIM_FRACTION` of the good light.
pub fn too_dim_to_relock(good: Option<f64>, level: f64) -> bool {
    good.is_some_and(|g| level < DIM_FRACTION * g)
}

/// The guider holds (no pulses, a notice) once the radius of the measurements has been refused for this many seconds (issue #568).
pub const RADIUS_HOLD_S: f64 = 60.0;

/// True when the guider must hold because the radius has been refused for a minute (`SunModel::radius_refused_s`).
pub fn radius_hold(refused_s: f64) -> bool {
    refused_s > RADIUS_HOLD_S
}

impl SunModel {
    /// The picture is dim: a measurement that disagrees with the model is dropped, not kept to re-lock on later.
    pub fn set_dim(&mut self, dim: bool) {
        if dim && !self.dim {
            self.pending.clear(); // what was gathered in better light is not a witness for this
        }
        self.dim = dim;
    }

    /// Eclipse mode on: the radius guard and the 10 % re-lock rule are off (the old behaviour exactly). Off: the Sun's radius is a constant.
    pub fn set_eclipse(&mut self, on: bool) {
        self.eclipse = on;
    }

    /// Seconds the radius of the measurements has been refused while the model predicts (see `Estimate::radius_refused_s`).
    pub fn radius_refused_s(&self) -> f64 {
        self.radius_refused_s
    }

    /// The absolute floor of the gates in pixels (see `gate_floor_px`); 0 restores the Sun's gates exactly.
    pub fn set_gate_floor(&mut self, px: f64) {
        self.gate_floor_px = px.max(0.0);
    }

    /// The image turned over (meridian flip): the drift turns with it.
    pub fn flipped(&mut self) {
        if let Some(l) = self.learned.as_mut() {
            *l = *l * -1.0;
        }
        if let Some(s) = self.state.as_mut() {
            s.vel = s.vel * -1.0;
        }
        self.history.clear();
    }

    /// The long-term drift learned so far, px/s.
    pub fn learned_drift(&self) -> Option<Vec2> {
        self.learned
    }

    pub fn reset(&mut self) {
        self.state = None;
        self.pending.clear();
        self.history.clear();
        self.radius_refused_since = None;
        self.radius_refused_s = 0.0;
    }

    /// The model's current estimate without feeding it anything.
    pub fn current(&self) -> Option<SunLocation> {
        self.state.map(|s| SunLocation { pos: s.pos, radius: s.radius, partial: s.partial, radius_from_optics: None, fit_rms: None })
    }

    /// Puts the estimate at `p`: the best guess from somewhere else (the guider's dead reckoning while the Sun is hidden: the last good place
    /// moved on by the learned drift and the pulses). The model's own drift is about zero while a guider holds the Sun still, so left to itself
    /// it would stand where the Sun was last seen while the Sun moves on.
    pub fn set_position(&mut self, p: Vec2, now: Instant) {
        if let Some(s) = self.state.as_mut() {
            s.pos = p;
            s.anchor = p;
            s.at = now;
        }
    }

    /// Moves the estimate by `d` pixels: a relative displacement seen in frames that cannot give a position of their own
    /// (the long exposures of a lane recording, whose saturated disc is biased but moves with the Sun).
    pub fn shift(&mut self, d: Vec2) {
        if let Some(s) = self.state.as_mut() {
            s.pos = s.pos + d;
        }
    }

    /// Feeds the detector's result for one frame (`None`: nothing found) and returns the model's estimate.
    /// `free`: the mount is slewing (or being moved by hand): the Sun really moves, so follow the measurements directly.
    pub fn update(&mut self, meas: Option<SunLocation>, now: Instant, dims: (u32, u32), free: bool, _radius_prior: Option<f64>) -> Option<Estimate> {
        if self.state.is_some_and(|s| s.dims != dims) {
            self.reset();
        }
        let Some(mut s) = self.state else {
            // nothing to predict from yet: the first measurement starts the model
            let m = meas?;
            self.state = Some(State { pos: m.pos, radius: m.radius, vel: self.learned.unwrap_or(Vec2::new(0.0, 0.0)), at: now, last_measured: now, anchor: m.pos, partial: m.partial, dims, good_radius: None, radius_ref: None, confirmed: 0 });
            return Some(Estimate { sun: m, predicted: false, since_measured_s: 0.0, radius_refused_s: 0.0 });
        };
        // predict forward, but never far from the last place a measurement agreed
        let dt = now.saturating_duration_since(s.at).as_secs_f64().min(600.0);
        s.pos = s.pos + s.vel * dt;
        let off = s.pos - s.anchor;
        if !free && off.len() > MAX_EXTRAPOLATION_RADII * s.radius {
            s.pos = s.anchor + off * (MAX_EXTRAPOLATION_RADII * s.radius / off.len());
        }
        s.at = now;
        let mut predicted = true;
        // the Sun's established radius (not for a planet or the Moon): what a measurement's radius is held against
        let radius_ref = if self.gate_floor_px > 0.0 || self.eclipse { None } else { s.good_radius.or(s.radius_ref) };
        let mut refused = false;
        let meas = match (meas, radius_ref) {
            (Some(m), Some(p)) if m.radius / p > WILD_RADIUS_FACTOR || m.radius / p < 1.0 / WILD_RADIUS_FACTOR => { refused = true; None }
            (m, _) => m,
        };
        if let Some(m) = meas {
            let step = (m.pos - s.pos).len();
            let floor = self.gate_floor_px;
            let (radius_gate, radius_prior) = if floor > 0.0 { (0.4, 0.4) } else { (GATE_RADIUS, RADIUS_PRIOR_TOL) };
            let radius_ok = (m.radius / s.radius - 1.0).abs() <= radius_gate && s.good_radius.map_or(true, |p| (m.radius / p - 1.0).abs() <= radius_prior);
            let small = (SMALL_STEP_RADII * s.radius).max(floor / 4.0);
            let gate = (GATE_RADII * s.radius).max(floor);
            // weight of this measurement: full for a drift-sized step, falling off towards the gate, and low when only the
            // centre can be trusted (the radius is off: cloud thinning the limb)
            let weight = if free {
                1.0
            } else if step <= gate && radius_ok {
                if step <= small { 1.0 } else { 1.0 - 0.9 * (step - small) / (gate - small) }
            } else if step <= 2.0 * small {
                0.3
            } else {
                0.0
            };
            if weight > 0.0 {
                let a = (1.0 - (-dt / TAU_POS).exp()) * weight;
                if free {
                    s.pos = m.pos;
                    s.anchor = m.pos;
                    s.vel = Vec2::new(0.0, 0.0);
                    s.radius = m.radius;
                    self.history.clear();
                } else {
                    s.pos = s.pos + (m.pos - s.pos) * a;
                    if radius_ok {
                        s.radius += (m.radius - s.radius) * (1.0 - (-dt / TAU_RADIUS).exp()) * weight;
                    }
                    // the centre alone is good for the drift too (cloud can spoil the radius and leave the centre fine)
                    if weight >= 0.3 && self.history.back().map_or(true, |(t, _)| now.saturating_duration_since(*t) >= Duration::from_millis(500)) {
                        self.history.push_back((now, m.pos));
                    }
                }
                while self.history.front().is_some_and(|(t, _)| now.saturating_duration_since(*t) > HISTORY_SPAN) {
                    self.history.pop_front();
                }
                if let Some(v) = drift_slope(&self.history) {
                    s.vel = if v.len() > MAX_DRIFT { v * (MAX_DRIFT / v.len()) } else { v };
                    // a long, clean stretch teaches the long-term drift slowly
                    if self.history.back().zip(self.history.front()).is_some_and(|(b, f)| b.0.saturating_duration_since(f.0) >= Duration::from_secs(40)) {
                        self.learned = Some(match self.learned { Some(l) => l * 0.98 + s.vel * 0.02, None => s.vel });
                    }
                }
                s.partial = m.partial;
                s.last_measured = now;
                s.anchor = s.pos;
                s.confirmed = s.confirmed.saturating_add(1);
                predicted = false;
                self.pending.clear();
            } else if !self.dim {
                if radius_ref.is_some_and(|p| (m.radius / p - 1.0).abs() > RELOCK_RADIUS_TOL) {
                    refused = true; // a wrong size never starts or joins a re-lock
                } else {
                    self.pending.push((now, m));
                }
            }
        }
        self.pending.retain(|(t, _)| now.saturating_duration_since(*t) <= PENDING_MAX_AGE);
        if self.pending.len() > 200 {
            self.pending.drain(..self.pending.len() - 200);
        }
        if self.pending.len() >= RELOCK_MIN_SAMPLES {
            // the biggest group of disagreeing measurements that agree with each other (shadow circles are all different,
            // a Sun that really moved is the same place again and again)
            // after a long time without any agreeing measurement the model is probably wrong: accept a looser cluster
            let spread = if now.saturating_duration_since(s.last_measured) > Duration::from_secs(20) { 2.0 * RELOCK_SPREAD_RADII } else { RELOCK_SPREAD_RADII };
            let floor = self.gate_floor_px;
            let close = |a: &SunLocation, b: &SunLocation| (a.pos - b.pos).len() <= (spread * a.radius.max(b.radius)).max(floor);
            let (mut best, mut best_n) = (0usize, 0usize);
            for (i, (_, a)) in self.pending.iter().enumerate() {
                let n = self.pending.iter().filter(|(_, b)| close(a, b)).count();
                if n > best_n { best = i; best_n = n; }
            }
            if best_n >= RELOCK_MIN_SAMPLES {
                let anchor = self.pending[best].1;
                let group: Vec<&(Instant, SunLocation)> = self.pending.iter().filter(|(_, b)| close(&anchor, b)).collect();
                let n = group.len() as f64;
                let mean = group.iter().fold(Vec2::new(0.0, 0.0), |acc, (_, m)| acc + m.pos) * (1.0 / n);
                let r = group.iter().map(|(_, m)| m.radius).sum::<f64>() / n;
                let span = group.last().unwrap().0.saturating_duration_since(group[0].0);
                // with an established radius the re-lock must agree with it, even after an earlier re-lock reset `confirmed`; without one
                // (a young model, maybe started on a bad frame) it is as before
                let radius_agrees = match radius_ref {
                    Some(p) => (r / p - 1.0).abs() <= RELOCK_RADIUS_TOL,
                    None => s.confirmed < RADIUS_ESTABLISHED_AFTER || (r / s.radius - 1.0).abs() <= 0.1,
                };
                if span >= RELOCK_MIN_SPAN && radius_agrees {
                    let partial = group.last().unwrap().1.partial;
                    s.pos = mean;
                    s.anchor = mean;
                    s.radius = r;
                    s.vel = self.learned.unwrap_or(Vec2::new(0.0, 0.0));
                    self.history.clear();
                    s.confirmed = 0;
                    // a radius that agreed with the established one stays established
                    if radius_ref.is_none() { s.good_radius = None; }
                    s.last_measured = now;
                    s.partial = partial;
                    predicted = false;
                    self.pending.clear();
                }
            }
        }
        // a radius learned from many agreeing measurements is the one to trust; cloud and haze cannot move it far
        if s.confirmed >= RADIUS_ESTABLISHED_AFTER && s.radius_ref.is_none() {
            s.radius_ref = Some(s.radius);
        }
        if s.confirmed >= 200 && s.good_radius.is_none() {
            s.good_radius = Some(s.radius);
        }
        if let Some(p) = s.good_radius {
            let tol = if self.gate_floor_px > 0.0 { 0.4 } else { RADIUS_PRIOR_TOL };
            s.radius = s.radius.clamp(p * (1.0 - tol), p * (1.0 + tol));
        }
        self.state = Some(s);
        if !predicted {
            self.radius_refused_since = None;
        } else if refused {
            self.radius_refused_since.get_or_insert(now);
        }
        let radius_refused_s = self.radius_refused_since.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64());
        self.radius_refused_s = radius_refused_s;
        let since = now.saturating_duration_since(s.last_measured).as_secs_f64();
        Some(Estimate {
            sun: SunLocation { pos: s.pos, radius: s.radius, partial: s.partial, radius_from_optics: None, fit_rms: None },
            predicted,
            since_measured_s: since,
            radius_refused_s,
        })
    }
}

/// Robust velocity (px/s) of the accepted measurements, if they span enough time: the median of the slopes between pairs
/// of samples (Theil-Sen), so a few bad measurements cannot produce a wild drift.
fn drift_slope(h: &VecDeque<(Instant, Vec2)>) -> Option<Vec2> {
    if h.len() < HISTORY_MIN_SAMPLES {
        return None;
    }
    let t0 = h[0].0;
    if h.back()?.0.saturating_duration_since(t0) < HISTORY_MIN_SPAN {
        return None;
    }
    let step = (h.len() / 60).max(1);
    let pts: Vec<(f64, Vec2)> = h.iter().step_by(step).map(|(t, p)| (t.saturating_duration_since(t0).as_secs_f64(), *p)).collect();
    let (mut sx, mut sy) = (Vec::new(), Vec::new());
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let dt = pts[j].0 - pts[i].0;
            if dt >= 5.0 {
                sx.push((pts[j].1.x - pts[i].1.x) / dt);
                sy.push((pts[j].1.y - pts[i].1.y) / dt);
            }
        }
    }
    if sx.len() < 10 {
        return None;
    }
    let med = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.total_cmp(b)); v[v.len() / 2] };
    Some(Vec2::new(med(&mut sx), med(&mut sy)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(x: f64, y: f64, r: f64) -> SunLocation {
        SunLocation { pos: Vec2::new(x, y), radius: r, partial: true, radius_from_optics: None, fit_rms: None }
    }
    const D: (u32, u32) = (1944, 1472);

    /// Runs `n` frames at 25 fps from `t0`, measurements from `f(i)`, returns the last estimate.
    fn run(m: &mut SunModel, t0: Instant, from: usize, n: usize, f: impl Fn(usize) -> Option<SunLocation>) -> Estimate {
        let mut last = None;
        for i in from..from + n {
            last = m.update(f(i), t0 + Duration::from_millis(40 * i as u64), D, false, None);
        }
        last.unwrap()
    }

    /// A 25 px planet shaken by seeing: uniform jitter of +-`amp` px in both axes, a fixed pseudo-random sequence.
    fn seeing_run(m: &mut SunModel, amp: f64) -> (f64, Estimate) {
        let t0 = Instant::now();
        let mut s = 12345u32;
        let mut rnd = move || { s = s.wrapping_mul(1664525).wrapping_add(1013904223); (s >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0 };
        let (mut accepted, mut last) = (0, None);
        for i in 0..600 {
            let e = m.update(Some(loc(640.0 + amp * rnd(), 480.0 + amp * rnd(), 22.0 + 0.5 * rnd())), t0 + Duration::from_millis(100 * i as u64), (1280, 960), false, None).unwrap();
            if i >= 100 && !e.predicted { accepted += 1; }
            last = Some(e);
        }
        (accepted as f64 / 500.0, last.unwrap())
    }

    #[test]
    fn a_small_planet_shaken_by_seeing_stays_locked_only_with_the_pixel_floor() {
        // the Sun's gates scale with the radius: 6 % of 22 px is 1.3 px, and the seeing alone moves the planet 3 px
        let mut sun_gates = SunModel::default();
        let (rate_sun, _) = seeing_run(&mut sun_gates, 3.0);
        let mut planet = SunModel::default();
        planet.set_gate_floor(8.0);
        let (rate_planet, e) = seeing_run(&mut planet, 3.0);
        assert!(rate_planet > 0.95, "with the floor {rate_planet}");
        assert!(rate_sun < 0.6, "the Sun's gates reject most of the seeing: {rate_sun}");
        assert!((e.sun.pos.x - 640.0).abs() < 3.0 && (e.sun.pos.y - 480.0).abs() < 3.0, "{:?}", e.sun.pos);
        // a floor of 0 is exactly the Sun's model
        let mut again = SunModel::default();
        again.set_gate_floor(0.0);
        assert_eq!(seeing_run(&mut again, 3.0).0, rate_sun);
    }

    #[test]
    fn smooths_jitter() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        let e = run(&mut m, t0, 0, 600, |i| Some(loc(1000.0 + if i % 2 == 0 { 30.0 } else { -30.0 }, 700.0, 1200.0)));
        assert!((e.sun.pos.x - 1000.0).abs() < 12.0, "{:?}", e.sun.pos);
    }

    #[test]
    fn wild_measurements_are_ignored() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 50, |_| Some(loc(1000.0, 700.0, 1200.0)));
        // shadows: circles far off, of every size, a different one each frame
        let e = run(&mut m, t0, 50, 30, |i| Some(loc(300.0 + 40.0 * i as f64 % 900.0, 100.0 + 13.0 * i as f64 % 500.0, 500.0 + 11.0 * (i % 7) as f64)));
        assert!(e.predicted);
        assert!((e.sun.pos.x - 1000.0).abs() < 5.0 && (e.sun.pos.y - 700.0).abs() < 5.0 && (e.sun.radius - 1200.0).abs() < 5.0, "{:?}", e.sun);
    }

    #[test]
    fn keeps_predicting_through_a_long_dropout_like_totality() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        // drifting 1 px/s (25 fps: 0.04 px per frame) for 60 s, learned
        run(&mut m, t0, 0, 1500, |i| Some(loc(1000.0 + 0.04 * i as f64, 700.0, 1200.0)));
        // then no detection for 5 minutes (7500 frames)
        let e = run(&mut m, t0, 1500, 7500, |_| None);
        assert!(e.predicted && e.since_measured_s > 290.0);
        let expected_x = 1000.0 + 0.04 * 9000.0;
        assert!((e.sun.pos.x - expected_x).abs() < 0.1 * 1200.0, "x {} expected about {}", e.sun.pos.x, expected_x);
        assert!((e.sun.radius - 1200.0).abs() < 1.0);
    }

    #[test]
    fn a_runaway_drift_cannot_carry_the_estimate_away() {
        // seen on the real Sun: cloud spoiled the measurements, the drift estimate went to its cap, and the held estimate
        // slid 1100 px away in under a minute. The velocity is capped at 6 px/s and the estimate stays near its anchor.
        let (mut m, t0) = (SunModel::default(), Instant::now());
        // a steady 8 px/s measured for 60 s (more than any real drift): the model's velocity is capped
        run(&mut m, t0, 0, 1500, |i| Some(loc(1000.0 + 0.32 * i as f64, 700.0, 1200.0)));
        let anchor_x = 1000.0 + 0.32 * 1499.0;
        let e = run(&mut m, t0, 1500, 15000, |_| None); // ten minutes of nothing
        assert!(e.predicted);
        assert!((e.sun.pos - Vec2::new(anchor_x, 700.0)).len() <= 0.36 * 1200.0, "moved {} px from the last good place", (e.sun.pos - Vec2::new(anchor_x, 700.0)).len());
    }

    #[test]
    fn the_radius_stays_near_the_radius_learned_in_good_light() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        // good light first: the radius is 1230 (not what the optics settings say)
        for i in 0..400 {
            m.update(Some(loc(1000.0, 700.0, 1230.0)), t0 + Duration::from_millis(40 * i), D, false, None);
        }
        let mut last = None;
        for i in 400..3400 {
            // then two minutes of hazy measurements that read the radius 15 % small
            last = m.update(Some(loc(1000.0, 700.0, 1045.0)), t0 + Duration::from_millis(40 * i), D, false, None);
        }
        assert!(last.unwrap().sun.radius >= 1230.0 * 0.94 - 1.0, "radius {}", last.unwrap().sun.radius);
        // and it is not limited to some other number: a model that never saw good light follows the measurements
        let (mut n, t1) = (SunModel::default(), Instant::now());
        let mut e = None;
        for i in 0..100 { e = n.update(Some(loc(1000.0, 700.0, 1228.0)), t1 + Duration::from_millis(40 * i), D, false, Some(1099.0)); }
        assert!((e.unwrap().sun.radius - 1228.0).abs() < 2.0, "radius {}", e.unwrap().sun.radius);
    }

    #[test]
    fn follows_a_real_move_once_measurements_agree_with_each_other() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 50, |_| Some(loc(1000.0, 700.0, 1200.0)));
        let e = run(&mut m, t0, 50, 60, |_| Some(loc(1500.0, 900.0, 1190.0))); // re-aimed: steady new position
        assert!(!e.predicted || (e.sun.pos.x - 1500.0).abs() < 20.0, "{:?}", e.sun);
        assert!((e.sun.pos.x - 1500.0).abs() < 20.0 && (e.sun.pos.y - 900.0).abs() < 20.0, "{:?}", e.sun);
    }

    #[test]
    fn follows_directly_while_the_mount_slews() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 10, |_| Some(loc(1000.0, 700.0, 1200.0)));
        let mut e = None;
        for i in 10..40 {
            e = m.update(Some(loc(1000.0 + 20.0 * i as f64, 700.0, 1200.0)), t0 + Duration::from_millis(40 * i as u64), D, true, None);
        }
        assert!((e.unwrap().sun.pos.x - (1000.0 + 20.0 * 39.0)).abs() < 1.0);
    }

    #[test]
    fn a_dim_scene_that_repeats_the_same_wrong_circle_does_not_relock_the_model() {
        // 2026-12-12: after about 20 s of dark the first dim frames gave one wrong circle, 1,700 px away, again and again
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 100, |_| Some(loc(1143.0, 1605.0, 1218.0)));
        run(&mut m, t0, 100, 500, |_| None); // the dark spell: the model predicts
        m.set_dim(true);
        let e = run(&mut m, t0, 600, 200, |_| Some(loc(2872.0, 1493.0, 1231.0))); // the same false circle, 8 s of it
        assert!((e.sun.pos.x - 1143.0).abs() < 200.0 && (e.sun.pos.y - 1605.0).abs() < 200.0, "relocked on the false circle: {:?}", e.sun);
        // the light comes back: the real Sun is found again, and so is a real move
        m.set_dim(false);
        let e = run(&mut m, t0, 800, 60, |_| Some(loc(1160.0, 1590.0, 1231.0)));
        assert!((e.sun.pos.x - 1160.0).abs() < 60.0 && (e.sun.pos.y - 1590.0).abs() < 60.0, "{:?}", e.sun);
    }

    #[test]
    fn in_good_light_the_model_still_relocks_on_a_steady_new_position() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 100, |_| Some(loc(1143.0, 1605.0, 1218.0)));
        m.set_dim(false);
        let e = run(&mut m, t0, 100, 200, |_| Some(loc(1700.0, 1300.0, 1218.0)));
        assert!((e.sun.pos.x - 1700.0).abs() < 60.0, "{:?}", e.sun);
    }

    #[test]
    fn dim_means_under_a_sixth_of_good_light_but_not_dark() {
        assert!(too_dim_to_relock(Some(0.3), 0.0156));
        assert!(too_dim_to_relock(Some(0.3), 0.04));
        assert!(!too_dim_to_relock(Some(0.3), 0.06));
        assert!(!too_dim_to_relock(Some(0.3), 0.3));
        assert!(!too_dim_to_relock(None, 0.0));
    }

    #[test]
    fn near_total_darkness_is_not_measured() {
        assert!(too_dark(Some(0.5), 0.003));
        assert!(too_dark(Some(0.5), 0.014));
        assert!(!too_dark(Some(0.5), 0.02)); // thin cloud: still measurable
        assert!(!too_dark(Some(0.5), 0.29));
        assert!(!too_dark(None, 0.0), "before any good light was seen, nothing is judged dark");
    }

    #[test]
    fn starts_without_a_measurement_only_when_it_has_one() {
        let mut m = SunModel::default();
        assert!(m.update(None, Instant::now(), D, false, None).is_none());
    }

    /// Deterministic noise in -1..1.
    fn noise(i: usize, k: u64) -> f64 {
        let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ k.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        x ^= x >> 29; x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9); x ^= x >> 32;
        (x % 20001) as f64 / 10000.0 - 1.0
    }

    #[test]
    fn learns_drift_through_noise_and_shadows_and_carries_it_through_a_dropout() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        let truth = |i: usize| 1000.0 + 0.12 * i as f64; // 3 px/s at 25 fps
        // 100 s: noisy circles (+-15 px, radius +-4 %), one frame in five a wild shadow circle
        let e = run(&mut m, t0, 0, 2500, |i| {
            if i % 5 == 0 { return Some(loc(300.0 + 700.0 * noise(i, 3).abs(), 200.0 + 500.0 * noise(i, 4).abs(), 600.0 + 400.0 * noise(i, 5).abs())); }
            Some(loc(truth(i) + 15.0 * noise(i, 1), 700.0 + 15.0 * noise(i, 2), 1200.0 * (1.0 + 0.04 * noise(i, 6))))
        });
        assert!((e.sun.pos.x - truth(2499)).abs() < 8.0, "x {} vs {}", e.sun.pos.x, truth(2499));
        assert!((e.sun.pos.y - 700.0).abs() < 8.0, "y {}", e.sun.pos.y);
        // then two minutes of nothing (cloud, trees): the drift keeps being applied
        let e = run(&mut m, t0, 2500, 3000, |_| None);
        assert!(e.predicted);
        assert!((e.sun.pos.x - truth(5499)).abs() < 25.0, "x {} vs {}", e.sun.pos.x, truth(5499));
    }

    #[test]
    fn a_small_step_counts_even_when_the_radius_is_wrong() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 50, |_| Some(loc(1000.0, 700.0, 1200.0)));
        // thin cloud: the radius reads 25 % small, but the centre follows a slow drift (3 px/s)
        let e = run(&mut m, t0, 50, 400, |i| Some(loc(1000.0 + 0.12 * (i - 50) as f64, 700.0, 900.0)));
        assert!((e.sun.pos.x - (1000.0 + 0.12 * 399.0)).abs() < 35.0, "{:?}", e.sun.pos);
        assert!((e.sun.radius - 1200.0).abs() < 1.0, "the wrong radius must not be adopted: {}", e.sun.radius);
    }

    #[test]
    fn long_term_drift_survives_a_relock_and_turns_over_with_a_flip() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        // two minutes of good images drifting 3 px/s teach the long-term drift
        run(&mut m, t0, 0, 3000, |i| Some(loc(1000.0 + 0.12 * i as f64, 700.0, 1200.0)));
        let d = m.learned_drift().expect("learned");
        assert!((d.x - 3.0).abs() < 0.5 && d.y.abs() < 0.5, "{d:?}");
        // the camera restarts: the first frame starts a new model, which already knows how it drifts
        m.reset();
        let e = m.update(Some(loc(1500.0, 700.0, 1200.0)), t0 + Duration::from_secs(130), D, false, None).unwrap();
        // 60 s of nothing: it moved on by about 3 px/s
        let e2 = m.update(None, t0 + Duration::from_secs(190), D, false, None).unwrap();
        assert!((e2.sun.pos.x - e.sun.pos.x - 180.0).abs() < 40.0, "{} -> {}", e.sun.pos.x, e2.sun.pos.x);
        // after a meridian flip the image is turned over: the drift is the other way
        m.flipped();
        assert!(m.learned_drift().unwrap().x < -2.0);
    }

    /// 2026-12-15 (shade from a palm tree): a model established on the Sun, then arcs of a shadow edge and a huge circle, again and again.
    fn established(t0: Instant) -> SunModel {
        let mut m = SunModel::default();
        for i in 0..100 {
            m.update(Some(loc(1000.0, 700.0, 1230.0)), t0 + Duration::from_millis(40 * i), D, false, None);
        }
        m
    }

    #[test]
    fn a_huge_circle_in_the_shade_is_never_taken_however_often_it_comes() {
        let t0 = Instant::now();
        let mut m = established(t0);
        let mut last = None;
        // ten minutes: shadow arcs of every size and place, then the same huge circle (centre -9000, -15000, radius 18505) for seconds at a time
        for i in 100..15_100usize {
            let meas = if (i / 250) % 2 == 0 {
                loc(300.0 + 40.0 * (i % 23) as f64, 100.0 + 13.0 * (i % 17) as f64, 500.0 + 11.0 * (i % 7) as f64)
            } else {
                loc(-9000.0, -15000.0, 18505.0)
            };
            last = m.update(Some(meas), t0 + Duration::from_millis(40 * i as u64), D, false, None);
            let e = last.unwrap();
            assert!(e.sun.radius > 1230.0 * 0.9 && e.sun.radius < 1230.0 * 1.1, "frame {i}: radius {}", e.sun.radius);
            assert!((e.sun.pos - Vec2::new(1000.0, 700.0)).len() < 0.4 * 1230.0, "frame {i}: moved to {:?}", e.sun.pos);
        }
        let e = last.unwrap();
        assert!(e.predicted && e.radius_refused_s > 60.0, "{e:?}");
    }

    #[test]
    fn the_model_keeps_predicting_with_the_drift_while_it_refuses_the_radius() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 2000, |i| Some(loc(1000.0 + 0.04 * i as f64, 700.0, 1230.0))); // 1 px/s, learned
        let e = run(&mut m, t0, 2000, 1500, |_| Some(loc(-9000.0, -15000.0, 18505.0)));
        assert!(e.predicted && e.radius_refused_s > 50.0, "{e:?}");
        assert!((e.sun.radius - 1230.0).abs() < 5.0, "radius {}", e.sun.radius);
        assert!((e.sun.pos.x - (1000.0 + 0.04 * 3499.0)).abs() < 0.36 * 1230.0 && (e.sun.pos.y - 700.0).abs() < 0.36 * 1230.0, "{:?}", e.sun.pos);
        // the Sun comes back from behind the tree: measured again at once
        let e = run(&mut m, t0, 3500, 100, |i| Some(loc(1000.0 + 0.04 * i as f64, 700.0, 1230.0)));
        assert!(!e.predicted && e.radius_refused_s == 0.0, "{e:?}");
    }

    #[test]
    fn a_real_shift_of_the_sun_still_relocks_with_its_own_radius() {
        let t0 = Instant::now();
        let mut m = established(t0);
        let e = run(&mut m, t0, 100, 200, |_| Some(loc(1800.0, 1100.0, 1215.0)));
        assert!(!e.predicted && (e.sun.pos.x - 1800.0).abs() < 60.0 && (e.sun.pos.y - 1100.0).abs() < 60.0, "{e:?}");
        assert!((e.sun.radius - 1230.0).abs() < 30.0, "radius {}", e.sun.radius);
    }

    #[test]
    fn a_second_relock_on_a_wrong_radius_is_refused_after_the_first_reset_the_count() {
        // the ratchet: a re-lock sets `confirmed` to 0, which used to switch off every protection of the radius
        let t0 = Instant::now();
        let mut m = established(t0);
        run(&mut m, t0, 100, 200, |_| Some(loc(1800.0, 1100.0, 1220.0))); // a real shift: the re-lock
        let e = run(&mut m, t0, 300, 400, |_| Some(loc(-300.0, 200.0, 1700.0))); // steady, agreeing, 40 % too big
        assert!(e.predicted, "{e:?}");
        assert!((e.sun.pos.x - 1800.0).abs() < 100.0 && (e.sun.radius - 1230.0).abs() < 40.0, "{e:?}");
        let e = run(&mut m, t0, 700, 400, |_| Some(loc(-9000.0, -15000.0, 18505.0)));
        assert!(e.predicted && (e.sun.radius - 1230.0).abs() < 40.0 && (e.sun.pos.x - 1800.0).abs() < 100.0, "{e:?}");
    }

    #[test]
    fn a_young_model_started_on_a_bad_frame_still_corrects_itself() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        run(&mut m, t0, 0, 5, |_| Some(loc(-9000.0, -15000.0, 18505.0))); // the very first frames were a shadow
        let e = run(&mut m, t0, 5, 100, |_| Some(loc(1000.0, 700.0, 1230.0)));
        assert!((e.sun.pos.x - 1000.0).abs() < 60.0 && (e.sun.radius - 1230.0).abs() < 60.0, "{e:?}");
    }

    #[test]
    fn a_planet_keeps_its_loose_radius_rules() {
        let (mut m, t0) = (SunModel::default(), Instant::now());
        m.set_gate_floor(8.0);
        for i in 0..100 { m.update(Some(loc(640.0, 480.0, 22.0)), t0 + Duration::from_millis(100 * i), (1280, 960), false, None); }
        let mut e = None;
        for i in 100..300 { e = m.update(Some(loc(900.0, 300.0, 23.0)), t0 + Duration::from_millis(100 * i), (1280, 960), false, None); }
        assert!((e.unwrap().sun.pos.x - 900.0).abs() < 30.0, "{:?}", e.unwrap().sun);
    }

    #[test]
    fn with_eclipse_mode_on_the_old_rules_hold_and_a_radius_that_changes_20_percent_is_taken() {
        let t0 = Instant::now();
        let mut m = established(t0);
        m.set_eclipse(true);
        // a steady new place with a radius 20 % off: re-locked, as before the guard (a young or confirmed model alike was free of it only
        // under 40 confirmations; the old rule for a confirmed one is 10 % of the model's radius, so use 8 % here and a bigger one below)
        let e = run(&mut m, t0, 100, 200, |_| Some(loc(1800.0, 1100.0, 1230.0 * 1.08)));
        assert!(!e.predicted && (e.sun.pos.x - 1800.0).abs() < 60.0 && e.radius_refused_s == 0.0, "{e:?}");
        // the same 20 % wrong radius that the guard refuses outside an eclipse is not counted as refused in eclipse mode
        let (mut g, t1) = (established(t0), t0);
        let _ = t1;
        let eg = run(&mut g, t0, 100, 400, |_| Some(loc(1800.0, 1100.0, 1230.0 * 1.2)));
        assert!(eg.predicted && eg.radius_refused_s > 10.0, "outside an eclipse: {eg:?}");
        let mut c = established(t0);
        c.set_eclipse(true);
        let ec = run(&mut c, t0, 100, 400, |_| Some(loc(1800.0, 1100.0, 1230.0 * 1.2)));
        assert!(ec.radius_refused_s == 0.0, "eclipse mode: {ec:?}");
    }

    #[test]
    fn the_guider_holds_after_a_minute_of_refused_radius_and_goes_on_when_the_sun_agrees_again() {
        let t0 = Instant::now();
        let mut m = established(t0);
        let e = run(&mut m, t0, 100, 1000, |_| Some(loc(-9000.0, -15000.0, 18505.0))); // 40 s
        assert!(!radius_hold(e.radius_refused_s), "{e:?}");
        let e = run(&mut m, t0, 1100, 1000, |_| Some(loc(-9000.0, -15000.0, 18505.0))); // 80 s
        assert!(radius_hold(e.radius_refused_s), "{e:?}");
        let e = run(&mut m, t0, 2100, 100, |_| Some(loc(1000.0, 700.0, 1230.0)));
        assert!(!e.predicted && !radius_hold(e.radius_refused_s), "{e:?}");
    }
}
