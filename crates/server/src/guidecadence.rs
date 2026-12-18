//! Whether the guider's frames arrive on time while the machine is busy with a stack or a flush, and the one bounded answer to it.
//!
//! The owner, 2026-12-17: "stacker should have less priority than guiding". The stacker runs in its own process at the lowest CPU and disk
//! priority (`packaging/skyctl-stack.service`, `skyctl-stack`'s own `priority` module) and the frame writer runs below the engine thread, but
//! a shared memory bus, a drive flush or a busy core can still delay a frame. This watches the gaps between the frames the engine analyses
//! (the frames the guider is fed from): a gap well over the usual one while a burst is being flushed or stacked is a late guiding frame. It
//! counts them (`status.after_burst.guide_late_frames`), keeps the worst gap, writes ONE event per busy spell that had any, and, if a frame
//! was late, asks the stacker to yield for a while (`{"t":"yield","percent":N}`: each of its work items sleeps that share of its own time;
//! the stacker caps one sleep at 250 ms). The yield lifts by itself after `YIELD_HOLD` without a late frame, and when the work ends. Nothing
//! here ever moves the mount or touches a measurement: it only observes timestamps and asks the stacker to slow down.

use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// A gap is late when it is over this many times the usual gap (and over `MIN_LATE`).
const LATE_FACTOR: f64 = 3.0;
const MIN_LATE: Duration = Duration::from_millis(1000);
/// A gap this long is a pause (a stop, a mode change, a slew), not a late frame.
const MAX_GAP: Duration = Duration::from_secs(30);
/// Gaps needed before the usual gap is trusted.
const WARMUP: u32 = 10;
/// How hard the stacker is asked to yield while frames are late, and for how long after the last late frame.
pub const YIELD_PERCENT: u32 = 60;
const YIELD_HOLD: Duration = Duration::from_secs(10);

/// What the engine should do after a frame.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Tell the stacker to yield this share of its time (0 lifts it).
    Yield(u32),
    /// Log this event (`guide_frames_late_during_stack`).
    Event(Value),
}

#[derive(Default)]
pub struct GuideCadence {
    last: Option<Instant>,
    /// The usual gap between analysed frames, seconds (moving average of the on-time gaps).
    usual_s: f64,
    seen: u32,
    /// Late frames and the worst gap while busy, since the program started (status) and in the busy spell now under way (event).
    pub late_total: u32,
    pub worst_gap_s: f64,
    spell_late: u32,
    spell_worst_s: f64,
    busy: bool,
    yielding_until: Option<Instant>,
    yielding: bool,
}

impl GuideCadence {
    pub fn yielding(&self) -> bool { self.yielding }

    /// A yield is on but no frame has come for 5 s (the camera stopped): it should be lifted by `idle`.
    pub fn stalled(&self, now: Instant) -> bool { self.yielding && self.last.is_some_and(|l| now.duration_since(l) > Duration::from_secs(5)) }

    /// One analysed frame arrived at `now`; `busy` is whether a burst is being flushed or stacked. Returns what to do.
    pub fn observe(&mut self, now: Instant, busy: bool) -> Vec<Action> {
        let mut out = Vec::new();
        if let Some(prev) = self.last.replace(now) {
            let gap = now.duration_since(prev);
            if gap <= MAX_GAP {
                let g = gap.as_secs_f64();
                let late = self.seen >= WARMUP && gap >= MIN_LATE && g > LATE_FACTOR * self.usual_s;
                if late {
                    if busy {
                        self.late_total += 1;
                        self.worst_gap_s = self.worst_gap_s.max(g);
                        self.spell_late += 1;
                        self.spell_worst_s = self.spell_worst_s.max(g);
                        self.yielding_until = Some(now + YIELD_HOLD);
                        if !self.yielding {
                            self.yielding = true;
                            out.push(Action::Yield(YIELD_PERCENT));
                        }
                    }
                } else {
                    self.usual_s = if self.seen == 0 { g } else { 0.9 * self.usual_s + 0.1 * g };
                    self.seen = self.seen.saturating_add(1);
                }
            }
        }
        if self.yielding && (!busy || self.yielding_until.is_some_and(|t| now >= t)) {
            self.yielding = false;
            self.yielding_until = None;
            out.push(Action::Yield(0));
        }
        if self.busy && !busy {
            if self.spell_late > 0 {
                out.push(Action::Event(json!({ "late_frames": self.spell_late, "worst_gap_s": (self.spell_worst_s * 10.0).round() / 10.0, "usual_gap_s": (self.usual_s * 100.0).round() / 100.0 })));
            }
            self.spell_late = 0;
            self.spell_worst_s = 0.0;
        }
        self.busy = busy;
        out
    }

    /// The busy spell ended while no frame arrived (the camera stopped): lift a yield and report what was seen.
    pub fn idle(&mut self) -> Vec<Action> { self.last = None; self.observe_end() }

    fn observe_end(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        if self.yielding {
            self.yielding = false;
            self.yielding_until = None;
            out.push(Action::Yield(0));
        }
        if self.busy && self.spell_late > 0 {
            out.push(Action::Event(json!({ "late_frames": self.spell_late, "worst_gap_s": (self.spell_worst_s * 10.0).round() / 10.0, "usual_gap_s": (self.usual_s * 100.0).round() / 100.0 })));
        }
        self.busy = false;
        self.spell_late = 0;
        self.spell_worst_s = 0.0;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `n` frames `gap_ms` apart starting at `t`, returns the new time and the actions.
    fn feed(c: &mut GuideCadence, t: &mut Instant, n: usize, gap_ms: u64, busy: bool) -> Vec<Action> {
        let mut all = vec![];
        for _ in 0..n {
            *t += Duration::from_millis(gap_ms);
            all.extend(c.observe(*t, busy));
        }
        all
    }

    #[test]
    fn steady_frames_are_never_late_busy_or_not() {
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        assert!(feed(&mut c, &mut t, 100, 100, true).is_empty());
        assert_eq!(c.late_total, 0);
    }

    #[test]
    fn a_late_frame_while_busy_is_counted_asks_the_stacker_to_yield_and_is_reported_once_at_the_end() {
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        feed(&mut c, &mut t, 30, 100, false);
        assert!(feed(&mut c, &mut t, 5, 100, true).is_empty());
        let a = feed(&mut c, &mut t, 1, 2500, true);
        assert_eq!(a, vec![Action::Yield(YIELD_PERCENT)]);
        assert!(c.yielding() && c.late_total == 1 && (c.worst_gap_s - 2.5).abs() < 1e-9);
        // a second late frame does not send it again
        assert!(feed(&mut c, &mut t, 1, 1500, true).is_empty());
        assert_eq!(c.late_total, 2);
        // the work ends: the yield lifts and ONE event says what happened
        let a = feed(&mut c, &mut t, 1, 100, false);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], Action::Yield(0));
        match &a[1] { Action::Event(v) => { assert_eq!(v["late_frames"], 2); assert_eq!(v["worst_gap_s"], 2.5); } other => panic!("{other:?}") }
        assert!(feed(&mut c, &mut t, 20, 100, false).is_empty());
    }

    #[test]
    fn the_yield_lifts_by_itself_when_frames_are_on_time_again() {
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        feed(&mut c, &mut t, 30, 100, true);
        assert_eq!(feed(&mut c, &mut t, 1, 2000, true), vec![Action::Yield(YIELD_PERCENT)]);
        let a = feed(&mut c, &mut t, 150, 100, true); // 15 s of good frames, still stacking
        assert_eq!(a, vec![Action::Yield(0)]);
        assert!(!c.yielding());
    }

    #[test]
    fn a_slow_frame_rate_is_not_late_and_a_pause_is_not_a_late_frame() {
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        feed(&mut c, &mut t, 30, 1500, true); // a long exposure: 1.5 s is the usual gap
        assert_eq!(c.late_total, 0);
        feed(&mut c, &mut t, 1, 60_000, true); // a stop of a minute
        assert_eq!(c.late_total, 0);
        // late frames while nothing is flushed or stacked are not this feature's business
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        feed(&mut c, &mut t, 30, 100, false);
        assert!(feed(&mut c, &mut t, 1, 3000, false).is_empty());
        assert_eq!(c.late_total, 0);
    }

    /// The loop as the recorder and the stacker close it: while the stacker works unthrottled it delays the next frame by 2 s now and then; once
    /// it is asked to yield it does not. Late frames fall to about one per hold period and nothing stays asked after the work.
    #[test]
    fn a_stacker_that_obeys_the_yield_ends_the_lateness_within_one_frame() {
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        feed(&mut c, &mut t, 30, 100, false);
        let mut stacker_yields = false;
        let mut sent = vec![];
        for i in 0..400 {
            let gap = if !stacker_yields && i % 5 == 0 { 2000 } else { 100 }; // the unthrottled stacker hurts every fifth frame
            let busy = i < 300;
            t += Duration::from_millis(gap);
            for a in c.observe(t, busy) {
                if let Action::Yield(p) = a { stacker_yielding_set(&mut stacker_yields, p); sent.push(p); }
            }
        }
        // the yield lifts by itself after 10 s without a late frame, the stacker then hurts one frame again and is asked again: one late frame per
        // 10 s of stack instead of one in five, and everything is lifted when the work ends
        assert!(c.late_total <= 4, "{} late frames", c.late_total);
        assert!(sent.len() % 2 == 0 && sent.iter().step_by(2).all(|p| *p == YIELD_PERCENT) && sent.iter().skip(1).step_by(2).all(|p| *p == 0), "{sent:?}");
        assert!(!c.yielding());
    }
    fn stacker_yielding_set(flag: &mut bool, p: u32) { *flag = p > 0; }

    #[test]
    fn the_camera_stopping_during_a_stack_lifts_the_yield_and_reports() {
        let (mut c, mut t) = (GuideCadence::default(), Instant::now());
        feed(&mut c, &mut t, 30, 100, true);
        feed(&mut c, &mut t, 1, 2000, true);
        let a = c.idle();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], Action::Yield(0));
    }
}
