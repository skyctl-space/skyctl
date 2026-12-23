//! When a saved guiding calibration must not be trusted as it is, and how it is checked (ADR 0037, addendum 2026-12-23).
//!
//! The calibration says which way each mount axis moves the picture; the app cannot see that a rig was taken apart and put together again with
//! the same camera, telescope and mount names (measured 2026-12-23: the day before's calibration came back about 16 degrees off). What it can
//! see is that the computer was started again, that hours have passed, that the camera was away for long, or that the rotator turned. A
//! calibration with such a doubt still comes back (the person asked for no new one), says so, and is compared with what the picture does after the
//! person's OWN guiding corrections. Nothing here moves anything.

use crate::calstore::Stamp;
use skyctl_core::Vec2;
use std::collections::VecDeque;
use std::time::Duration;

/// A calibration made or checked longer ago than this is checked again.
pub const OLD_AFTER_H: i64 = 12;
/// The camera away for longer than this (unplugged, powered off) is time enough for the rig to have been rebuilt.
pub const AWAY_AFTER: Duration = Duration::from_secs(600);
/// A rotator that turned more than this since the calibration turned the picture: the calibration is not used.
pub const ROTATOR_TOLERANCE_DEG: f64 = 3.0;

/// Why the saved calibration is in use but not yet checked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Doubt {
    Rebooted,
    Old { hours: i64 },
    Away { minutes: u64 },
    /// It was made with a rotator and none is open now to say where it is.
    RotatorUnknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Use(Option<Doubt>),
    /// The rotator turned this many degrees since: the picture turned with it.
    Turned(f64),
}

/// The smallest angle between two rotator positions, degrees (0 to 180).
pub fn turned_deg(a: f64, b: f64) -> f64 { ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() }

/// `stamp`: what was known when the calibration was made or last checked; `at`: when it was saved; `boot`: this boot (empty where unknown);
/// `rotator`: the open rotator's own angle now.
pub fn judge(stamp: &Stamp, at: i64, now: i64, boot: &str, rotator: Option<f64>) -> Verdict {
    if let (Some(then), Some(now_deg)) = (stamp.rotator_deg, rotator) {
        let d = turned_deg(then, now_deg);
        if d > ROTATOR_TOLERANCE_DEG { return Verdict::Turned(d); }
    }
    if stamp.rotator_deg.is_some() && rotator.is_none() { return Verdict::Use(Some(Doubt::RotatorUnknown)); }
    if !boot.is_empty() && stamp.boot.as_deref().is_some_and(|b| b != boot) { return Verdict::Use(Some(Doubt::Rebooted)); }
    let hours = (now - stamp.checked.unwrap_or(at)) / 3600;
    Verdict::Use((hours >= OLD_AFTER_H).then_some(Doubt::Old { hours }))
}

/// A correction counts only when it was expected to move the picture at least this far (one correction is often only 3 px; the seeing is about one,
/// which is why several are summed) ...
const MIN_EXPECTED_PX: f64 = 2.5;
/// ... and the picture answered with at least this share of it.
const MIN_MEASURED_SHARE: f64 = 0.5;
/// Never judged on fewer corrections than this.
const NEEDED: usize = 4;
/// Kept for the judgement.
const KEPT: usize = 6;
/// The answer's angle off the expectation from which the calibration is rejected (the guider still converges below about this).
pub const REJECT_DEG: f64 = 40.0;
/// Up to this angle it is accepted.
pub const ACCEPT_DEG: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Judgement { Pending, Verified { angle_deg: f64 }, Rejected { angle_deg: f64 } }

/// The comparison of the guiding corrections of a doubted calibration with what the picture did.
#[derive(Clone, Debug)]
pub struct Check {
    pub doubt: Doubt,
    seen: VecDeque<(Vec2, Vec2)>,
}

/// The angle from `e` to `m`, degrees (0 to 180).
fn angle_off(e: Vec2, m: Vec2) -> f64 { (e.x * m.y - e.y * m.x).atan2(e.x * m.x + e.y * m.y).to_degrees().abs() }

impl Check {
    pub fn new(doubt: Doubt) -> Check { Check { doubt, seen: VecDeque::new() } }

    /// One correction's answer: what the calibration expected the picture to move and what it moved (`guidediag`). The caller leaves out an
    /// answer it does not trust (cut short by the next correction, the tracker lost or dead reckoning).
    pub fn correction(&mut self, expected: Vec2, measured: Vec2) -> Judgement {
        if !(expected.len() >= MIN_EXPECTED_PX && measured.len() >= MIN_MEASURED_SHARE * expected.len()) { return Judgement::Pending; }
        self.seen.push_back((expected, measured));
        while self.seen.len() > KEPT { self.seen.pop_front(); }
        if self.seen.len() < NEEDED { return Judgement::Pending; }
        // the sum of the angles as vectors, each weighted by the size of its move
        let (dot, cross) = self.seen.iter().fold((0.0, 0.0), |(d, c), (e, m)| (d + e.x * m.x + e.y * m.y, c + e.x * m.y - e.y * m.x));
        let angle = f64::atan2(cross, dot).to_degrees().abs();
        let off = self.seen.iter().filter(|(e, m)| angle_off(*e, *m) >= REJECT_DEG).count();
        let fine = self.seen.iter().filter(|(e, m)| angle_off(*e, *m) <= ACCEPT_DEG).count();
        if angle >= REJECT_DEG && off >= NEEDED - 1 { Judgement::Rejected { angle_deg: angle } }
        else if angle <= ACCEPT_DEG && fine >= NEEDED - 1 { Judgement::Verified { angle_deg: angle } }
        else { Judgement::Pending }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(boot: &str, rotator: Option<f64>) -> Stamp { Stamp { boot: Some(boot.into()), rotator_deg: rotator, checked: None } }
    fn turn(v: Vec2, deg: f64) -> Vec2 { let a = deg.to_radians(); Vec2::new(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos()) }

    #[test]
    fn a_reboot_hours_or_a_turned_rotator_are_doubts_and_a_restart_minutes_later_is_not() {
        let h = 3600;
        assert_eq!(judge(&stamp("a", None), 0, 7 * 60, "a", None), Verdict::Use(None));
        assert_eq!(judge(&stamp("a", None), 0, 7 * 60, "b", None), Verdict::Use(Some(Doubt::Rebooted)));
        assert_eq!(judge(&stamp("a", None), 0, 20 * h, "a", None), Verdict::Use(Some(Doubt::Old { hours: 20 })));
        // a file from before the stamp: only its age can say
        assert_eq!(judge(&Stamp::default(), 0, h, "b", None), Verdict::Use(None));
        assert_eq!(judge(&Stamp::default(), 0, 24 * h, "b", None), Verdict::Use(Some(Doubt::Old { hours: 24 })));
        // checked an hour ago: its age no longer counts
        assert_eq!(judge(&Stamp { checked: Some(20 * h), ..stamp("a", None) }, 0, 21 * h, "a", None), Verdict::Use(None));
        assert_eq!(judge(&stamp("a", Some(359.0)), 0, h, "a", Some(1.0)), Verdict::Use(None));
        assert_eq!(judge(&stamp("a", Some(10.0)), 0, h, "a", Some(26.0)), Verdict::Turned(16.0));
        assert_eq!(judge(&stamp("a", Some(10.0)), 0, h, "a", None), Verdict::Use(Some(Doubt::RotatorUnknown)));
    }

    #[test]
    fn the_corrections_accept_a_small_error_and_reject_a_turned_picture() {
        let es = [Vec2::new(3.0, 0.0), Vec2::new(0.0, -3.0), Vec2::new(-6.0, 3.0), Vec2::new(2.0, 2.0)];
        for (deg, rejected) in [(0.0, false), (16.0, false), (-25.0, false), (60.0, true), (90.0, true), (180.0, true)] {
            let mut c = Check::new(Doubt::Rebooted);
            let last = es.iter().map(|e| c.correction(*e, turn(*e, deg))).last().unwrap();
            assert_eq!(matches!(last, Judgement::Rejected { .. }), rejected, "{deg}: {last:?}");
            assert_eq!(matches!(last, Judgement::Verified { .. }), !rejected, "{deg}: {last:?}");
        }
    }

    #[test]
    fn small_moves_weak_answers_and_one_bad_reading_decide_nothing() {
        let mut c = Check::new(Doubt::Rebooted);
        for _ in 0..10 {
            assert_eq!(c.correction(Vec2::new(2.0, 0.0), Vec2::new(-2.0, 0.0)), Judgement::Pending);
            assert_eq!(c.correction(Vec2::new(8.0, 0.0), Vec2::new(0.0, 1.0)), Judgement::Pending);
        }
        let e = Vec2::new(8.0, 0.0);
        assert_eq!(c.correction(e, turn(e, 170.0)), Judgement::Pending);
        assert_eq!(c.correction(e, e), Judgement::Pending);
        assert!(!matches!(c.correction(e, e), Judgement::Rejected { .. }));
    }
}
