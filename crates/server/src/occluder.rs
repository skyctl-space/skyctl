//! The Moon's disc in an eclipse, modelled relative to the Sun's.
//!
//! The detector can fit the Moon's edge only while part of the Sun is still lit (the bite in the partial phases). In totality there is nothing to
//! measure, but the Moon keeps crossing the Sun at a steady rate, so the model keeps what it learned: the Moon's position *relative to the Sun*
//! (so the drift of the whole picture does not enter it) and how fast that position changes, and carries it on from the last measurement.
//! The Sun's own position comes from the sun model; this only says where the Moon's disc is against it.

use skyctl_core::Vec2;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long measurements are kept for the speed, and how far back they may be.
const WINDOW: Duration = Duration::from_secs(90);
/// A prediction with no measurement for this long is dropped: an eclipse is over in hours, but a model that nothing has confirmed for this long
/// is a guess about something else.
const MAX_AGE: Duration = Duration::from_secs(20 * 60);
/// A measurement this far (in units of the Moon's radius) from where the model says is set aside, unless the next ones agree with it.
const GATE: f64 = 0.25;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Occluder {
    /// The Moon's centre minus the Sun's centre, pixels.
    pub offset: Vec2,
    pub radius: f64,
    /// No measurement of this frame: carried on from earlier ones.
    pub predicted: bool,
}

#[derive(Default)]
pub struct OccluderModel {
    samples: VecDeque<(Instant, Vec2, f64)>,
    /// A measurement that disagreed with the model, waiting for a second that agrees with it.
    pending: Option<(Instant, Vec2, f64)>,
    /// Detections in a row that found the whole Sun lit with no bite in it.
    whole: u32,
    /// Three fits that agree have been seen: until then a Moon is only a candidate and is not drawn (one bad frame, a cloud edge or a shadow must not
    /// start an eclipse). Cleared by `reset`.
    confirmed: bool,
    /// Draw from the first fit (the owner forces eclipse mode: a filter, a partial Moon, a test).
    force: bool,
}

/// Fits that agree before a Moon is drawn.
const CONFIRM_SAMPLES: usize = 3;

impl OccluderModel {
    /// The picture turned over (a meridian flip): the Moon's place against the Sun and its speed turn with it.
    pub fn flipped(&mut self) {
        for s in self.samples.iter_mut() { s.1 = s.1 * -1.0; }
        if let Some(p) = self.pending.as_mut() { p.1 = p.1 * -1.0; }
    }

    pub fn reset(&mut self) {
        self.samples.clear();
        self.pending = None;
        self.whole = 0;
        self.confirmed = false;
    }

    pub fn set_force(&mut self, force: bool) {
        self.force = force;
    }

    /// Whether the Moon may be drawn and reported: three fits agreed, or the owner forced it.
    fn shown(&self) -> bool {
        self.force || self.confirmed
    }

    /// The detector found the whole Sun lit, with nothing across it. Once is a blink of the fit; three in a row is the end of the eclipse (or
    /// there was none), and a Moon the model was still carrying on is dropped.
    pub fn whole_sun_seen(&mut self) {
        self.whole += 1;
        if self.whole >= 3 { self.reset(); }
    }

    /// The speed of the Moon across the Sun in pixels a second (least squares over the window), when there are enough measurements spread
    /// over enough time to say; zero otherwise (then the last position is held).
    fn velocity(&self) -> Vec2 {
        if self.samples.len() < 3 { return Vec2::default(); }
        let t0 = self.samples.front().unwrap().0;
        let span = self.samples.back().unwrap().0.duration_since(t0).as_secs_f64();
        if span < 4.0 { return Vec2::default(); }
        let n = self.samples.len() as f64;
        let ts: Vec<f64> = self.samples.iter().map(|(t, ..)| t.duration_since(t0).as_secs_f64()).collect();
        let tm = ts.iter().sum::<f64>() / n;
        let (xm, ym) = (self.samples.iter().map(|s| s.1.x).sum::<f64>() / n, self.samples.iter().map(|s| s.1.y).sum::<f64>() / n);
        let var: f64 = ts.iter().map(|t| (t - tm).powi(2)).sum();
        if var < 1e-6 { return Vec2::default(); }
        let (cx, cy) = (
            ts.iter().zip(&self.samples).map(|(t, s)| (t - tm) * (s.1.x - xm)).sum::<f64>() / var,
            ts.iter().zip(&self.samples).map(|(t, s)| (t - tm) * (s.1.y - ym)).sum::<f64>() / var,
        );
        Vec2::new(cx, cy)
    }

    fn radius(&self) -> Option<f64> {
        let mut r: Vec<f64> = self.samples.iter().map(|s| s.2).collect();
        if r.is_empty() { return None; }
        r.sort_by(|a, b| a.total_cmp(b));
        Some(r[r.len() / 2])
    }

    /// Where the model puts the Moon at `now`: the last measurement carried on at the learned speed.
    pub fn predict(&self, now: Instant) -> Option<(Vec2, f64)> {
        let (t, p, _) = *self.samples.back()?;
        let age = now.saturating_duration_since(t);
        if age > MAX_AGE { return None; }
        let v = self.velocity();
        Some((p + v * age.as_secs_f64(), self.radius()?))
    }

    /// Feeds one frame: the Moon's fitted centre relative to the Sun and its radius, or `None` when it could not be fitted (no bite to see, or no
    /// lit part left), and returns what the model says now (`None` when it has nothing to go on, or nothing for too long).
    pub fn update(&mut self, now: Instant, meas: Option<(Vec2, f64)>) -> Option<Occluder> {
        if meas.is_some() { self.whole = 0; }
        if let Some((off, r)) = meas {
            let expected = self.predict(now);
            let agrees = expected.map_or(true, |(p, er)| (off - p).len() <= GATE * er.max(r));
            if agrees {
                self.samples.push_back((now, off, r));
                // the speed comes from the newest measurements: a long totality with none must not wear it away
                while self.samples.front().is_some_and(|(t, ..)| now.saturating_duration_since(*t) > WINDOW) { self.samples.pop_front(); }
                self.pending = None;
            } else if let Some((t, po, _)) = self.pending.filter(|(t, ..)| now.duration_since(*t) < Duration::from_secs(10)) {
                // two measurements in a row that agree with each other and not with the model: the model was wrong (or it was lost and found)
                if (off - po).len() <= GATE * r {
                    let _ = t;
                    self.samples.clear();
                    self.samples.push_back((now, off, r));
                    self.pending = None;
                }
            } else {
                self.pending = Some((now, off, r));
            }
        }
        if self.samples.len() >= CONFIRM_SAMPLES { self.confirmed = true; }
        if !self.shown() { return None; }
        let fresh = self.samples.back().is_some_and(|(t, ..)| *t == now);
        self.predict(now).map(|(offset, radius)| Occluder { offset, radius, predicted: !fresh })
    }

    /// How long ago the Moon was last measured, when the model has anything.
    pub fn since_measured(&self, now: Instant) -> Option<Duration> {
        self.samples.back().map(|(t, ..)| now.saturating_duration_since(*t))
    }

    /// The model at `now`, without a new measurement (for a frame the detector did not look at).
    pub fn current(&self, now: Instant) -> Option<Occluder> {
        if !self.shown() { return None; }
        let fresh = self.samples.back().is_some_and(|(t, ..)| now.saturating_duration_since(*t) < Duration::from_millis(1500));
        self.predict(now).map(|(offset, radius)| Occluder { offset, radius, predicted: !fresh })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, s: f64) -> Instant { t0 + Duration::from_secs_f64(s) }

    /// The Moon crosses the Sun at 6 px a second from the right; measured every second until `until`, then nothing (totality).
    fn crossing(until: f64) -> (OccluderModel, Instant) {
        let t0 = Instant::now();
        let mut m = OccluderModel::default();
        for s in 0..=(until as i32) {
            m.update(at(t0, s as f64), Some((Vec2::new(500.0 - 6.0 * s as f64, -3.0), 318.0)));
        }
        (m, t0)
    }

    #[test]
    fn it_learns_the_speed_and_carries_the_moon_through_totality() {
        let (mut m, t0) = crossing(30.0);
        // 60 s of totality: nothing measured, the Moon is where it would be at 6 px a second
        let o = m.update(at(t0, 90.0), None).expect("a prediction");
        assert!(o.predicted);
        assert!((o.offset.x - (500.0 - 6.0 * 90.0)).abs() < 3.0 && (o.offset.y + 3.0).abs() < 1.0, "{o:?}");
        assert!((o.radius - 318.0).abs() < 1.0);
        // and when the Moon is seen again where it should be, the measurement is taken
        let o = m.update(at(t0, 100.0), Some((Vec2::new(500.0 - 6.0 * 100.0 + 2.0, -3.0), 318.0))).unwrap();
        assert!(!o.predicted && (o.offset.x - (500.0 - 600.0 + 2.0)).abs() < 1.0, "{o:?}");
    }

    #[test]
    fn a_moon_is_only_drawn_after_three_fits_agree_and_at_once_when_forced() {
        let t0 = Instant::now();
        let mut m = OccluderModel::default();
        // one fit, even a good one, is a candidate: not drawn
        assert!(m.update(at(t0, 0.0), Some((Vec2::new(400.0, -3.0), 318.0))).is_none());
        assert!(m.update(at(t0, 0.5), Some((Vec2::new(397.0, -3.0), 318.0))).is_none());
        assert!(m.current(at(t0, 0.5)).is_none());
        // the third that agrees confirms it
        assert!(m.update(at(t0, 1.0), Some((Vec2::new(394.0, -3.0), 318.0))).is_some());
        assert!(m.current(at(t0, 1.2)).is_some());
        // a reset (the eclipse is over) starts the rule again
        m.reset();
        assert!(m.update(at(t0, 5.0), Some((Vec2::new(394.0, -3.0), 318.0))).is_none());
        // forced: drawn from the first fit
        let mut f = OccluderModel::default();
        f.set_force(true);
        assert!(f.update(at(t0, 0.0), Some((Vec2::new(400.0, -3.0), 318.0))).is_some());
    }

    #[test]
    fn with_too_little_to_go_on_the_last_position_is_held_and_not_thrown_forward() {
        let t0 = Instant::now();
        let mut m = OccluderModel::default();
        m.set_force(true); // this is about carrying a Moon on, not about the start rule
        m.update(t0, Some((Vec2::new(300.0, 0.0), 300.0)));
        m.update(at(t0, 1.0), Some((Vec2::new(294.0, 0.0), 300.0)));
        // two samples over one second say nothing about a speed: held
        let o = m.update(at(t0, 20.0), None).unwrap();
        assert!((o.offset.x - 294.0).abs() < 0.1, "{o:?}");
    }

    #[test]
    fn a_wild_measurement_is_set_aside_and_two_that_agree_replace_the_model() {
        let (mut m, t0) = crossing(30.0);
        let good = m.update(at(t0, 31.0), None).unwrap().offset;
        // one far-off fit (a crater rim taken for the Moon's edge): not used
        let o = m.update(at(t0, 32.0), Some((Vec2::new(good.x + 300.0, 80.0), 318.0))).unwrap();
        assert!(o.predicted && (o.offset.x - (500.0 - 6.0 * 32.0)).abs() < 3.0, "{o:?}");
        // the same far-off place again a second later: the model was wrong, it follows
        let o = m.update(at(t0, 33.0), Some((Vec2::new(good.x + 301.0, 80.0), 318.0))).unwrap();
        assert!(!o.predicted && (o.offset.x - (good.x + 301.0)).abs() < 1.0, "{o:?}");
    }

    #[test]
    fn the_whole_sun_seen_three_times_ends_the_eclipse_and_a_measurement_in_between_does_not() {
        let (mut m, t0) = crossing(30.0);
        m.whole_sun_seen();
        m.whole_sun_seen();
        // a bite seen again: it was a blink
        m.update(at(t0, 31.0), Some((Vec2::new(500.0 - 186.0, -3.0), 318.0)));
        m.whole_sun_seen();
        m.whole_sun_seen();
        assert!(m.update(at(t0, 32.0), None).is_some(), "two in a row after a measurement is not three");
        m.whole_sun_seen();
        assert!(m.update(at(t0, 33.0), None).is_none(), "three in a row: the eclipse is over");
    }

    #[test]
    fn nothing_is_said_without_a_measurement_ever_and_not_after_twenty_minutes() {
        let t0 = Instant::now();
        let mut m = OccluderModel::default();
        m.set_force(true);
        assert!(m.update(t0, None).is_none());
        m.update(t0, Some((Vec2::new(100.0, 0.0), 300.0)));
        assert!(m.update(at(t0, 600.0), None).is_some());
        assert!(m.update(at(t0, 1300.0), None).is_none());
    }
}
