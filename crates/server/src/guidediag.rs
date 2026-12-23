//! What the guider did and what the picture did about it, kept in the event log so a failed guiding session can be judged afterwards.
//!
//! The 2026-12-13 session stopped itself (`guiding_diverged`) and the logs could not say whether the calibration had the wrong sign, the gain was
//! wrong or the measurement wandered with the cloud: the pulses and the positions were in different files at different rates. Each correction now
//! writes `guide_correction` (what was sent and what the calibration says it should do to the picture) and, a few seconds after its last pulse,
//! `guide_response` (what the tracker saw move, the gain along and the angle off the expectation, with the quality of the measurement). A calibration
//! also writes the positions it measured. Nothing here moves anything.

use skyctl_core::Vec2;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const HISTORY: Duration = Duration::from_secs(40);
/// Tracker changes and dead reckoning spans are kept this long (a response looks back a few seconds only).
const FLICKER_KEEP: Duration = Duration::from_secs(120);
/// Pulses of one correction (the first axis, then the second, or a long one cut into chunks) closer than this are one response.
const MERGE: Duration = Duration::from_secs(8);
/// The picture is read this long after the last pulse ended (the mount and the picture settle first).
const SETTLE_FROM: Duration = Duration::from_secs(2);
const SETTLE_TO: Duration = Duration::from_secs(5);
const BEFORE: Duration = Duration::from_secs(4);
const KEEP_RESPONSES: usize = 8;
const CAL_TRACE_MAX: usize = 240;

struct Pending {
    start: Instant,
    end: Instant,
    expected: Vec2,
    pulses: Vec<Value>,
    offset: Option<Vec2>,
    target: Vec2,
    quality: Value,
    /// Another correction started after the picture had begun to settle from this one.
    overlapped: bool,
    /// What the picture did on its own (px/s) in the quiet before this correction.
    drift: Option<Vec2>,
}

/// The drift is read over at most this long before a correction, and only when at least `DRIFT_SPAN_MIN` of it was free of pulses.
const DRIFT_LOOK_BACK: Duration = Duration::from_secs(20);
const DRIFT_SPAN_MIN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Diag {
    /// When the tracker lost or found the Sun again (each change of state counts once).
    flips: VecDeque<Instant>,
    lost: bool,
    /// Dead reckoning spans: (start, end), the end is `None` while it goes on.
    dead: VecDeque<(Instant, Option<Instant>)>,
    /// A response cut short by the next correction, given out by the next `poll`.
    early: Option<Value>,
    hist: VecDeque<(Instant, Vec2)>,
    pending: Option<Pending>,
    recent: VecDeque<Value>,
    /// When the last pulse ends.
    pulse_end: Option<Instant>,
    cal_t0: Option<Instant>,
    cal: Vec<[f64; 3]>,
}

fn median(v: &[Vec2]) -> Option<Vec2> {
    if v.is_empty() { return None; }
    let mid = |mut a: Vec<f64>| { a.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)); a[a.len() / 2] };
    Some(Vec2::new(mid(v.iter().map(|p| p.x).collect()), mid(v.iter().map(|p| p.y).collect())))
}

impl Diag {
    /// A trusted position the guider was given.
    pub fn position(&mut self, now: Instant, pos: Vec2) {
        self.hist.push_back((now, pos));
        while self.hist.front().is_some_and(|(t, _)| now.duration_since(*t) > HISTORY) { self.hist.pop_front(); }
    }

    fn window(&self, from: Instant, to: Instant) -> Vec<Vec2> {
        self.hist.iter().filter(|(t, _)| *t >= from && *t <= to).map(|(_, p)| *p).collect()
    }

    /// The straight-line rate of the positions since the last pulse settled: what the picture does with no pulse.
    fn quiet_drift(&self, now: Instant) -> Option<Vec2> {
        let settled = self.pulse_end.map(|e| e + SETTLE_FROM);
        let from = now.checked_sub(DRIFT_LOOK_BACK).unwrap_or(now).max(settled.unwrap_or_else(|| now.checked_sub(DRIFT_LOOK_BACK).unwrap_or(now)));
        let pts: Vec<(f64, Vec2)> = self.hist.iter().filter(|(t, _)| *t >= from && *t <= now).map(|(t, p)| (t.duration_since(from).as_secs_f64(), *p)).collect();
        let (first, last) = (pts.first()?, pts.last()?);
        if pts.len() < 6 || last.0 - first.0 < DRIFT_SPAN_MIN.as_secs_f64() { return None; }
        let n = pts.len() as f64;
        let mt = pts.iter().map(|p| p.0).sum::<f64>() / n;
        let var = pts.iter().map(|p| (p.0 - mt) * (p.0 - mt)).sum::<f64>();
        let slope = |v: fn(&Vec2) -> f64| pts.iter().map(|p| (p.0 - mt) * v(&p.1)).sum::<f64>() / var;
        (var > 0.0).then(|| Vec2::new(slope(|p| p.x), slope(|p| p.y)))
    }

    /// A pulse was started: what it is expected to do to the picture, from the calibration. Returns the body of the `guide_correction` event.
    pub fn correction(&mut self, now: Instant, primary: f64, secondary: f64, dur: Duration, expected: Vec2, offset: Option<Vec2>, target: Vec2, quality: Value) -> Value {
        let pulse = json!({ "primary": primary, "secondary": secondary, "secs": dur.as_secs_f64(), "expected_px": [expected.x, expected.y] });
        let settling = self.pending.as_ref().is_some_and(|p| now > p.end + SETTLE_FROM && now.duration_since(p.end) < MERGE);
        if settling {
            // the picture was already being read for the last correction: it ends there, flagged, and this one starts its own response
            if let Some(mut p) = self.pending.take() {
                p.overlapped = true;
                let to = now.min(p.end + SETTLE_TO);
                self.early = Some(self.finish(p, to));
            }
        }
        let drift = self.quiet_drift(now);
        self.pulse_end = Some(now + dur);
        match self.pending.as_mut() {
            Some(p) if now.duration_since(p.end) < MERGE => {
                p.end = now + dur;
                p.expected = p.expected + expected;
                p.pulses.push(pulse.clone());
            }
            _ => self.pending = Some(Pending { start: now, end: now + dur, expected, pulses: vec![pulse.clone()], offset, target, quality: quality.clone(), overlapped: false, drift }),
        }
        json!({ "pulse": pulse, "offset_px": offset.map(|o| [o.x, o.y]), "target": [target.x, target.y], "quality": quality })
    }

    /// The tracker has the Sun (`true`) or has lost it (`false`). Call whenever that is known; only a change counts.
    pub fn tracking(&mut self, now: Instant, found: bool) {
        if self.lost == !found { return; }
        self.lost = !found;
        self.flips.push_back(now);
        while self.flips.front().is_some_and(|t| now.duration_since(*t) > FLICKER_KEEP) { self.flips.pop_front(); }
    }

    /// The guider is on dead reckoning (`true`) or on measured positions. Call whenever that is known; only a change counts.
    pub fn dead_reckoning(&mut self, now: Instant, on: bool) {
        let open = self.dead.back().is_some_and(|(_, e)| e.is_none());
        if on && !open { self.dead.push_back((now, None)); }
        if !on && open { if let Some(last) = self.dead.back_mut() { last.1 = Some(now); } }
        while self.dead.front().is_some_and(|(_, e)| e.is_some_and(|e| now.duration_since(e) > FLICKER_KEEP)) { self.dead.pop_front(); }
    }

    /// Changes of the tracker's state and seconds of dead reckoning from `from` to `to`.
    fn flicker(&self, from: Instant, to: Instant) -> Value {
        let n = self.flips.iter().filter(|t| **t >= from && **t <= to).count();
        let secs: f64 = self.dead.iter().map(|(s, e)| {
            let (s, e) = ((*s).max(from), e.unwrap_or(to).min(to));
            if e > s { e.duration_since(s).as_secs_f64() } else { 0.0 }
        }).sum();
        json!({ "lost_found_transitions": n, "dead_reckoning_s": secs })
    }

    /// The response of one correction, the picture read up to `after_to` at the latest.
    fn finish(&mut self, p: Pending, after_to: Instant) -> Value {
        let b_from = p.start.checked_sub(BEFORE).unwrap_or(p.start);
        let before = self.window(b_from, p.start);
        let after = self.window(p.end + SETTLE_FROM, after_to);
        let (b, a) = (median(&before), median(&after));
        let flicker = self.flicker(b_from, after_to);
        let note = "another correction started before the picture had settled from this one";
        let mut ev = match (b, a) {
            (Some(b), Some(a)) => {
                let (m, e) = (a - b, p.expected);
                let (ml, el) = (m.len(), e.len());
                let along = if el > 1e-9 { (m.x * e.x + m.y * e.y) / (el * el) } else { f64::NAN };
                let angle = if el > 1e-9 && ml > 1e-9 { (m.x * e.y - m.y * e.x).atan2(m.x * e.x + m.y * e.y).to_degrees() } else { f64::NAN };
                // the middle of each window: the drift acted for the time between them
                let mid = |from: Instant, to: Instant| { let t: Vec<f64> = self.hist.iter().filter(|(t, _)| *t >= from && *t <= to).map(|(t, _)| t.duration_since(b_from).as_secs_f64()).collect(); t.iter().sum::<f64>() / t.len().max(1) as f64 };
                let less = p.drift.map(|d| m - d * (mid(p.end + SETTLE_FROM, after_to) - mid(b_from, p.start)));
                json!({ "drift_px_s": p.drift.map(|d| [d.x, d.y]), "moved_less_drift_px": less.map(|l| [l.x, l.y]), "measured_px": [m.x, m.y], "expected_px": [e.x, e.y], "gain_along": along, "angle_off_deg": angle,
                    "before": [b.x, b.y], "after": [a.x, a.y], "n_before": before.len(), "n_after": after.len(), "pulses": p.pulses,
                    "offset_px": p.offset.map(|o| [o.x, o.y]), "target": [p.target.x, p.target.y], "quality": p.quality })
            }
            _ => json!({ "measured_px": null, "expected_px": [p.expected.x, p.expected.y], "n_before": before.len(), "n_after": after.len(), "pulses": p.pulses,
                "why": "too few trusted positions before or after the correction (dark, lost or dead reckoned)", "quality": p.quality }),
        };
        if let Some(o) = ev.as_object_mut() {
            o.insert("flicker".into(), flicker);
            o.insert("overlapped_by_next_correction".into(), json!(p.overlapped));
            if p.overlapped { o.entry("why").or_insert(json!(note)); }
        }
        self.recent.push_back(ev.clone());
        while self.recent.len() > KEEP_RESPONSES { self.recent.pop_front(); }
        ev
    }

    /// Call often: when the picture has settled after a correction, the `guide_response` event body.
    pub fn poll(&mut self, now: Instant) -> Option<Value> {
        if let Some(ev) = self.early.take() { return Some(ev); }
        let p = self.pending.as_ref()?;
        if now < p.end + SETTLE_TO { return None; }
        let p = self.pending.take()?;
        let to = p.end + SETTLE_TO;
        Some(self.finish(p, to))
    }

    /// The last responses, for the event that says why guiding stopped.
    pub fn recent(&self) -> Vec<Value> { self.recent.iter().cloned().collect() }

    pub fn clear(&mut self) {
        self.hist.clear();
        self.pending = None;
    }

    /// A position measured while calibrating: kept (about 4 a second, decimated at the end) for the calibration's event.
    pub fn cal_sample(&mut self, now: Instant, pos: Vec2) {
        let t0 = *self.cal_t0.get_or_insert(now);
        let t = now.duration_since(t0).as_secs_f64();
        if self.cal.last().is_some_and(|l| t - l[0] < 0.25) { return; }
        if self.cal.len() < 4000 { self.cal.push([t, pos.x, pos.y]); }
    }

    /// The calibration's positions, at most `CAL_TRACE_MAX` of them (time in seconds from its start, x, y), and the trace emptied.
    pub fn cal_take(&mut self) -> Vec<[f64; 3]> {
        self.cal_t0 = None;
        let all = std::mem::take(&mut self.cal);
        let step = all.len().div_ceil(CAL_TRACE_MAX).max(1);
        all.into_iter().step_by(step).map(|[t, x, y]| [(t * 10.0).round() / 10.0, (x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(d: &mut Diag, t0: Instant, from: f64, to: f64, pos: impl Fn(f64) -> Vec2) {
        let mut s = from;
        while s <= to + 1e-9 { d.position(t0 + Duration::from_secs_f64(s), pos(s)); s += 0.5; }
    }

    #[test]
    fn a_response_says_how_far_and_in_which_direction_the_picture_moved_against_what_was_expected() {
        let t0 = Instant::now();
        let mut d = Diag::default();
        // steady at (100, 100), a correction at 10 s that should move the picture by (+6, +8), and the picture goes the other way by (-6, -8) x 1.5
        feed(&mut d, t0, 0.0, 10.0, |_| Vec2::new(100.0, 100.0));
        d.correction(t0 + Duration::from_secs(10), 0.2, 0.0, Duration::from_millis(1500), Vec2::new(6.0, 8.0), Some(Vec2::new(-5.0, -7.0)), Vec2::new(90.0, 90.0), json!({ "partial": true }));
        feed(&mut d, t0, 10.5, 20.0, |_| Vec2::new(91.0, 88.0));
        assert!(d.poll(t0 + Duration::from_secs(11)).is_none(), "not settled yet");
        let ev = d.poll(t0 + Duration::from_secs(17)).expect("settled");
        let m = ev["measured_px"].as_array().unwrap();
        assert!((m[0].as_f64().unwrap() + 9.0).abs() < 1e-9 && (m[1].as_f64().unwrap() + 12.0).abs() < 1e-9, "{ev}");
        assert!((ev["gain_along"].as_f64().unwrap() + 1.5).abs() < 1e-9, "opposite and one and a half times as far: {ev}");
        assert!((ev["angle_off_deg"].as_f64().unwrap().abs() - 180.0).abs() < 1e-6, "{ev}");
        assert_eq!(ev["quality"]["partial"], json!(true));
        assert_eq!(d.recent().len(), 1);
        assert!(d.poll(t0 + Duration::from_secs(30)).is_none(), "one response per correction");
    }

    #[test]
    fn two_pulses_of_one_correction_are_one_response_and_no_trusted_positions_is_said() {
        let t0 = Instant::now();
        let mut d = Diag::default();
        feed(&mut d, t0, 0.0, 10.0, |_| Vec2::new(0.0, 0.0));
        d.correction(t0 + Duration::from_secs(10), 0.2, 0.0, Duration::from_secs(1), Vec2::new(3.0, 0.0), None, Vec2::default(), json!({}));
        d.correction(t0 + Duration::from_secs(11), 0.0, 0.2, Duration::from_secs(1), Vec2::new(0.0, 4.0), None, Vec2::default(), json!({}));
        // nothing measured after (a cloud): the response says so and still carries the whole expectation
        let ev = d.poll(t0 + Duration::from_secs(19)).expect("settled");
        assert!(ev["measured_px"].is_null() && ev["why"].is_string(), "{ev}");
        assert_eq!(ev["expected_px"], json!([3.0, 4.0]));
        assert_eq!(ev["pulses"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_calibration_trace_is_thinned_to_a_few_hundred_points() {
        let t0 = Instant::now();
        let mut d = Diag::default();
        for i in 0..3000 { d.cal_sample(t0 + Duration::from_millis(i * 300), Vec2::new(i as f64, 1.0)); }
        let tr = d.cal_take();
        assert!(tr.len() <= 240 && tr.len() > 100, "{}", tr.len());
        assert!(d.cal_take().is_empty());
    }

    #[test]
    fn a_response_counts_the_tracker_flicker_and_the_dead_reckoning_around_it() {
        let t0 = Instant::now();
        let mut d = Diag::default();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        d.tracking(at(1.0), false); // before the window of this response (it starts at 6 s): not counted
        d.tracking(at(2.0), true);
        feed(&mut d, t0, 0.0, 10.0, |_| Vec2::new(5.0, 5.0));
        d.tracking(at(7.0), false);
        d.dead_reckoning(at(7.0), true);
        d.tracking(at(8.0), false); // not a change: still lost
        d.tracking(at(9.0), true);
        d.dead_reckoning(at(9.5), false);
        d.correction(at(10.0), 0.2, 0.0, Duration::from_secs(1), Vec2::new(3.0, 0.0), None, Vec2::default(), json!({}));
        d.tracking(at(12.0), false);
        d.dead_reckoning(at(12.0), true); // goes on past the end of the response (16 s)
        feed(&mut d, t0, 13.0, 20.0, |_| Vec2::new(5.0, 5.0));
        let ev = d.poll(at(17.0)).expect("settled");
        assert_eq!(ev["flicker"]["lost_found_transitions"], json!(3), "{ev}");
        let dr = ev["flicker"]["dead_reckoning_s"].as_f64().unwrap();
        assert!((dr - (2.5 + 4.0)).abs() < 1e-9, "{ev}");
        assert_eq!(ev["overlapped_by_next_correction"], json!(false));
        assert!(ev.get("why").is_none(), "{ev}");
    }

    #[test]
    fn a_calm_response_has_no_flicker() {
        let t0 = Instant::now();
        let mut d = Diag::default();
        feed(&mut d, t0, 0.0, 10.0, |_| Vec2::new(0.0, 0.0));
        d.correction(t0 + Duration::from_secs(10), 0.2, 0.0, Duration::from_secs(1), Vec2::new(3.0, 0.0), None, Vec2::default(), json!({}));
        feed(&mut d, t0, 11.0, 20.0, |_| Vec2::new(3.0, 0.0));
        let ev = d.poll(t0 + Duration::from_secs(17)).unwrap();
        assert_eq!(ev["flicker"], json!({ "lost_found_transitions": 0, "dead_reckoning_s": 0.0 }));
    }

    #[test]
    fn a_correction_that_starts_while_the_picture_is_read_ends_the_response_flagged_with_its_numbers() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut d = Diag::default();
        feed(&mut d, t0, 0.0, 10.0, |_| Vec2::new(0.0, 0.0));
        d.correction(at(10.0), 0.2, 0.0, Duration::from_secs(1), Vec2::new(3.0, 0.0), None, Vec2::default(), json!({}));
        feed(&mut d, t0, 11.0, 14.0, |_| Vec2::new(3.0, 0.0));
        // the pulse ended at 11 s; at 14 s (after 11 + 2) the next correction starts, before the window (up to 16 s) is over
        d.correction(at(14.0), 0.2, 0.0, Duration::from_secs(1), Vec2::new(1.0, 0.0), None, Vec2::default(), json!({}));
        let ev = d.poll(at(14.1)).expect("the first one is given out at once");
        assert_eq!(ev["overlapped_by_next_correction"], json!(true));
        assert!(ev["why"].is_string(), "{ev}");
        assert_eq!(ev["measured_px"], json!([3.0, 0.0]), "the numbers are still there: {ev}");
        assert_eq!(ev["expected_px"], json!([3.0, 0.0]), "only its own pulse");
        assert!(d.poll(at(14.2)).is_none(), "the second one waits to settle");
        feed(&mut d, t0, 14.5, 25.0, |_| Vec2::new(4.0, 0.0));
        let ev2 = d.poll(at(20.0)).expect("settled");
        assert_eq!(ev2["overlapped_by_next_correction"], json!(false));
    }
}
