//! Collimation: which screw to turn, which way and how much.
//!
//! The app never sees the screws. Each one is *learned* on the person's own rig: its **vector** is the move of the shadow (in per cent of the disc's
//! radius, in picture directions) that a quarter turn clockwise causes. The next turn is the projection of the offset on a screw's vector; every turn
//! is checked against what was predicted, which refines the vector, and two misses in a row say "teach again" (design: docs/project/collimation-aid-design-2026-12-28.md, section 4).
//! All of it is pure.

use serde::{Deserialize, Serialize};

pub const LETTERS: [char; 3] = ['A', 'B', 'C'];
/// The most a step turns a screw, in quarter turns: one quarter turn (decision 4).
pub const MAX_QUARTERS: f64 = 1.0;
/// The turns the page can ask for, in quarter turns: a quarter, an eighth, a sixteenth of a turn (owner, 2026-12-28), picked from the learned sensitivity.
pub const TURN_STEPS: [f64; 3] = [1.0, 0.5, 0.25];
pub const EIGHTH: f64 = 0.5;
/// A turn that moved the shadow less than this many times the noise is not trusted.
pub const TRUST_NOISE: f64 = 3.0;
/// The share of a predicted move that a turn may miss by and still agree.
pub const AGREE: f64 = 0.5;
/// The share within which a turn counts as "as learned" in the badge.
pub const GOOD: f64 = 0.25;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Newtonian, Sct, Refractor, Maksutov, /** Ritchey-Chretien: both mirrors may be adjustable, so no screw is named: measure only (owner, 2026-12-28) */ Rc, Other }

impl Kind {
    /// The tuning per type of telescope, in one place so the owner's design decisions (a Newtonian's target offset not 0 %, finer final turns) change a number, not the flow.
    /// The goal offset in per cent of the disc radius, the smallest step of a turn and the largest one, both in quarter turns.
    pub fn goal_pct(self) -> f64 { crate::collim::GOAL_PCT }
    pub fn max_turn(self) -> f64 { MAX_QUARTERS }
    /// The allowed turn nearest to `t` quarter turns (sign kept), or 0 when it is under half the finest one.
    pub fn snap_turn(self, t: f64) -> f64 {
        let a = t.abs();
        if a < TURN_STEPS[2] / 2.0 { return 0.0 }
        let best = TURN_STEPS.iter().copied().min_by(|x, y| (x - a).abs().total_cmp(&(y - a).abs())).unwrap_or(1.0);
        best * t.signum()
    }
    /// A Newtonian is judged on the average of the inside and outside of focus (its secondary is offset on purpose, so one side never reads 0), and taught and corrected on one side.
    pub fn two_side(self) -> bool { self == Kind::Newtonian }
    /// The goal for the offset of the average of both sides (pixels' share of the radius): near zero.
    pub fn two_side_goal_pct(self) -> f64 { 1.0 }
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s { "newtonian" => Kind::Newtonian, "sct" => Kind::Sct, "refractor" => Kind::Refractor, "maksutov" => Kind::Maksutov, "rc" => Kind::Rc, "other" => Kind::Other, _ => return None })
    }
    /// Newtonians and SCTs have the three screws the aid teaches; the rest are measure only (decision 7).
    pub fn has_screws(self) -> bool { matches!(self, Kind::Newtonian | Kind::Sct) }
    /// An SCT's secondary is only ever tightened (decision 3).
    pub fn tighten_only(self) -> bool { self == Kind::Sct }
    /// How many screws are taught before it goes live: two on a Newtonian (C is predicted), three on an SCT.
    pub fn taught(self) -> usize { if self == Kind::Sct { 3 } else { 2 } }
}

type V = (f64, f64);

fn dot(a: V, b: V) -> f64 { a.0 * b.0 + a.1 * b.1 }
fn len(a: V) -> f64 { a.0.hypot(a.1) }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Learning {
    pub kind: Kind,
    /// The shadow's move per quarter turn clockwise, per screw (A, B, C), in per cent of the disc's radius.
    pub vectors: [Option<[f64; 2]>; 3],
    /// C of a Newtonian before its first use: minus (A + B), not yet seen.
    pub predicted: [bool; 3],
    /// How much turning each vector stands on (quarter turns, absolute).
    pub weight: [f64; 3],
    /// Turns checked per screw.
    pub turns: [u32; 3],
    /// Misses in a row per screw.
    pub misses: [u8; 3],
    /// How far off the last checked turns were, as a share of what was expected (newest last, at most 6).
    pub recent: Vec<f64>,
    /// Turns in a row that went the other way.
    pub against: u8,
    /// When it was learned, unix seconds.
    pub learned_unix: Option<f64>,
}

impl Learning {
    pub fn new(kind: Kind) -> Learning {
        Learning { kind, vectors: [None; 3], predicted: [false; 3], weight: [0.0; 3], turns: [0; 3], misses: [0; 3], recent: vec![], against: 0, learned_unix: None }
    }

    pub fn vector(&self, i: usize) -> Option<V> { self.vectors[i].map(|v| (v[0], v[1])) }

    /// How many screws have a vector (a predicted one counts).
    pub fn known(&self) -> usize { self.vectors.iter().filter(|v| v.is_some()).count() }

    /// Enough is known to say the next turn: A and B on a Newtonian (C follows), all three on an SCT.
    pub fn ready(&self) -> bool {
        if self.kind.tighten_only() { self.known() == 3 } else { self.vectors[0].is_some() && self.vectors[1].is_some() }
    }

    /// The screw that comes next to teach (A, then B, then on an SCT C), or None when the teaching is done.
    pub fn next_to_teach(&self) -> Option<usize> {
        (0..self.kind.taught()).find(|&i| self.vectors[i].is_none() || self.predicted[i])
    }

    /// Learns one screw from the offset before and after a turn of `quarters` (signed) and the noise of the readings. A turn that moved the shadow
    /// less than three times the noise is not trusted: `Err(moved)` says how far it did move, and the person is asked for a half turn.
    pub fn learn(&mut self, screw: usize, quarters: f64, before: V, after: V, noise: f64) -> Result<V, f64> {
        let d = (after.0 - before.0, after.1 - before.1);
        let moved = len(d);
        if moved < TRUST_NOISE * noise.max(0.1) { return Err(moved) }
        let v = (d.0 / quarters, d.1 / quarters);
        self.vectors[screw] = Some([v.0, v.1]);
        self.predicted[screw] = false;
        self.weight[screw] = quarters.abs();
        self.misses[screw] = 0;
        self.turns[screw] = 0;
        // C of a Newtonian follows from A and B: turning all three equally moves the mirror along its axis, which changes the focus and not the tilt
        if self.kind == Kind::Newtonian && screw < 2 && self.vectors[0].is_some() && self.vectors[1].is_some() && (self.vectors[2].is_none() || self.predicted[2]) {
            let (a, b) = (self.vector(0).unwrap(), self.vector(1).unwrap());
            self.vectors[2] = Some([-(a.0 + b.0), -(a.1 + b.1)]);
            self.predicted[2] = true;
            self.weight[2] = 0.0;
        }
        Ok(v)
    }

    /// The vectors turned by `deg` degrees (clockwise on the picture): a rotator moved, or the camera was turned by a known angle.
    pub fn rotate(&mut self, deg: f64) {
        let (s, c) = deg.to_radians().sin_cos();
        for v in self.vectors.iter_mut().flatten() { let (x, y) = (v[0], v[1]); v[0] = x * c - y * s; v[1] = x * s + y * c; }
    }

    /// The other side of focus turns the picture round: every vector points the other way.
    pub fn flip(&mut self) {
        for v in self.vectors.iter_mut().flatten() { v[0] = -v[0]; v[1] = -v[1]; }
    }

    /// The next turn for an offset: the one screw whose turn leaves the least, at most a quarter turn, rounded to a quarter, an eighth or a sixteenth of a turn, never loosening on an SCT.
    pub fn next_turn(&self, offset: V) -> Option<Turn> {
        let now = len(offset);
        let mut best: Option<Turn> = None;
        for i in 0..3 {
            let Some(v) = self.vector(i) else { continue };
            let vv = dot(v, v);
            if vv < 1e-9 { continue }
            let mut t = -dot(offset, v) / vv;
            if self.kind.tighten_only() && t < 0.0 { continue }
            t = t.clamp(-self.kind.max_turn(), self.kind.max_turn());
            t = self.kind.snap_turn(t);
            if t == 0.0 { continue }
            let left = (offset.0 + t * v.0, offset.1 + t * v.1);
            let l = len(left);
            if l >= now { continue }
            if best.as_ref().map_or(true, |b| l < b.expect_pct) {
                best = Some(Turn { screw: i, quarters: t, from_pct: now, expect_pct: l, predicted_move: (t * v.0, t * v.1) });
            }
        }
        best
    }

    /// Checks a turn that was made: what the shadow did against what was predicted. Refines the vector, counts misses, flips the learning after two
    /// turns in a row that went the other way.
    pub fn check(&mut self, turn: &Turn, before: V, after: V, noise: f64) -> Checked {
        let actual = (after.0 - before.0, after.1 - before.1);
        let pred = turn.predicted_move;
        let (la, lp) = (len(actual), len(pred));
        let rel = len((actual.0 - pred.0, actual.1 - pred.1)) / lp.max(1e-6);
        let tiny = len((actual.0 - pred.0, actual.1 - pred.1)) <= TRUST_NOISE * noise.max(0.1);
        let agreed = rel <= AGREE || tiny;
        let i = turn.screw;
        let opposite = dot(actual, pred) < 0.0 && la > TRUST_NOISE * noise.max(0.1) && lp > TRUST_NOISE * noise.max(0.1);
        self.against = if opposite { self.against + 1 } else { 0 };
        let mut flipped = false;
        let first_use = self.predicted[i];
        if self.against >= 2 && self.kind.two_side() {
            // a Newtonian's shadow moves differently on the two sides of focus, so "the vectors just flip" does not hold (owner, 2026-12-28): two turns the other way are two misses
            self.against = 0;
            self.misses[i] = 2;
        } else if self.against >= 2 {
            self.flip();
            self.against = 0;
            self.misses = [0; 3];
            flipped = true;
        } else if first_use {
            // C was a prediction: now it has been seen
            if !agreed || la > 0.0 {
                self.vectors[i] = Some([actual.0 / turn.quarters, actual.1 / turn.quarters]);
            }
            self.predicted[i] = false;
            self.weight[i] = turn.quarters.abs();
        } else if opposite {
            // a turn that went the other way says nothing about the size: wait to see if the next one does too
        } else if let Some(v) = self.vector(i) {
            let w = self.weight[i];
            let k = turn.quarters.signum();
            // a running average of what each turn showed, weighted by its size
            let nv = ((v.0 * w + actual.0 * k) / (w + turn.quarters.abs()), (v.1 * w + actual.1 * k) / (w + turn.quarters.abs()));
            self.vectors[i] = Some([nv.0, nv.1]);
            self.weight[i] = w + turn.quarters.abs();
        }
        if !flipped {
            self.turns[i] += 1;
            if self.misses[i] < 2 || agreed { self.misses[i] = if agreed { 0 } else { self.misses[i].saturating_add(1) }; }
            self.recent.push(rel);
            if self.recent.len() > 6 { self.recent.remove(0); }
        }
        Checked { agreed, rel, expected_pct: turn.expect_pct, flipped, first_use, teach_again: (!flipped && self.misses[i] >= 2).then_some(i) }
    }

    pub fn confidence(&self) -> Confidence {
        if self.known() == 0 { return Confidence::None }
        if self.misses.iter().any(|m| *m >= 2) { return Confidence::TeachAgain }
        if self.recent.is_empty() { return Confidence::Learned }
        let last: Vec<&f64> = self.recent.iter().rev().take(3).collect();
        if last.iter().all(|r| **r <= GOOD) { Confidence::Good } else { Confidence::Unsure }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Confidence { None, Learned, Good, Unsure, TeachAgain }

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Turn {
    pub screw: usize,
    /// In quarter turns, clockwise positive (clockwise as seen from the screw's head tightens).
    pub quarters: f64,
    pub from_pct: f64,
    pub expect_pct: f64,
    #[serde(skip)]
    pub predicted_move: (f64, f64),
}

impl Turn {
    pub fn clockwise(&self) -> bool { self.quarters > 0.0 }
    pub fn tighten(&self) -> bool { self.quarters > 0.0 }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Checked {
    pub agreed: bool,
    pub rel: f64,
    pub expected_pct: f64,
    pub flipped: bool,
    pub first_use: bool,
    pub teach_again: Option<usize>,
}

/// The direction a vector points, in words for a person looking at the picture ("right, a little down"). `key` names the base words so the screen
/// can translate them: one of `right`, `left`, `up`, `down`, and which second one if any, and whether it is "a little".
pub fn direction_words(v: V) -> (&'static str, Option<&'static str>) {
    let (x, y) = v;
    let main_h = x.abs() >= y.abs();
    let (a, b) = if main_h { (x, y) } else { (y, x) };
    let name = |h: bool, s: f64| if h { if s >= 0.0 { "right" } else { "left" } } else if s >= 0.0 { "down" } else { "up" };
    let first = name(main_h, a);
    let second = (b.abs() > 0.25 * a.abs()).then(|| name(!main_h, b));
    (first, second)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up rig: three screws at 120 degrees, each moving the shadow by `k` per cent per quarter turn, the picture turned by `rot` degrees and
    /// maybe mirrored. The screws' real vectors sum to about nothing, as three equal turns only move the mirror along its axis.
    fn rig(k: f64, rot: f64, mirror: bool) -> [V; 3] {
        let mut out = [(0.0, 0.0); 3];
        for (i, o) in out.iter_mut().enumerate() {
            let a = (rot + 120.0 * i as f64).to_radians();
            *o = (k * a.cos(), k * a.sin() * if mirror { -1.0 } else { 1.0 });
        }
        out
    }

    /// Turns screw `s` by `q` quarter turns in the made-up rig.
    fn turned(off: V, rig: &[V; 3], s: usize, q: f64) -> V { (off.0 + q * rig[s].0, off.1 + q * rig[s].1) }

    fn teach(kind: Kind, r: &[V; 3], start: V) -> (Learning, V) {
        let mut l = Learning::new(kind);
        let mut off = start;
        for s in 0..kind.taught() {
            let after = turned(off, r, s, 1.0);
            l.learn(s, 1.0, off, after, 0.2).unwrap();
            off = after;
        }
        (l, off)
    }

    #[test]
    fn two_screws_are_learned_and_the_third_is_predicted_on_a_newtonian() {
        let r = rig(3.0, 20.0, false);
        let (l, _) = teach(Kind::Newtonian, &r, (9.0, -4.0));
        assert!(l.ready() && l.predicted[2]);
        let c = l.vector(2).unwrap();
        assert!((c.0 - r[2].0).abs() < 1e-6 && (c.1 - r[2].1).abs() < 1e-6, "{c:?} vs {:?}", r[2]);
        assert!(l.next_to_teach().is_none());
    }

    #[test]
    fn an_sct_asks_for_all_three_screws() {
        let r = rig(4.0, 0.0, false);
        let mut l = Learning::new(Kind::Sct);
        let mut off = (5.0, 5.0);
        assert_eq!(l.next_to_teach(), Some(0));
        for s in 0..3 {
            assert!(!l.ready());
            let after = turned(off, &r, s, 1.0);
            l.learn(s, 1.0, off, after, 0.2).unwrap();
            off = after;
        }
        assert!(l.ready() && l.next_to_teach().is_none() && !l.predicted[2]);
    }

    #[test]
    fn a_turn_that_moved_less_than_three_times_the_noise_is_not_trusted() {
        let mut l = Learning::new(Kind::Newtonian);
        let moved = l.learn(0, 1.0, (4.0, 4.0), (4.2, 4.1), 0.3).unwrap_err();
        assert!(moved < 0.9);
        assert!(l.vector(0).is_none());
        // a half turn that does move it is learned per quarter turn
        let v = l.learn(0, 2.0, (4.0, 4.0), (5.8, 4.0), 0.3).unwrap();
        assert!((v.0 - 0.9).abs() < 1e-9);
    }

    #[test]
    fn the_next_turn_is_the_best_single_screw_capped_and_rounded_to_a_quarter_eighth_or_sixteenth() {
        let r = rig(3.0, 0.0, false);
        let (l, _) = teach(Kind::Newtonian, &r, (0.0, 0.0));
        for off in [(9.8, 0.0), (6.0, -3.0), (-2.0, 5.0), (1.2, 0.3), (-7.0, -7.0)] {
            let t = l.next_turn(off).expect("a turn");
            assert!(t.quarters.abs() <= 1.0 + 1e-9);
            assert!(TURN_STEPS.iter().any(|s| (s - t.quarters.abs()).abs() < 1e-9), "{}", t.quarters);
            assert!(t.expect_pct < t.from_pct, "{t:?}");
            // what it says it leaves is what the rig leaves
            let after = turned(off, &r, t.screw, t.quarters);
            assert!((len(after) - t.expect_pct).abs() < 1e-6);
        }
        // nothing to do when the best turn would not improve
        assert!(l.next_turn((0.1, 0.0)).is_none());
    }

    #[test]
    fn an_sct_is_only_ever_tightened() {
        for rot in [0.0, 70.0, 200.0, 310.0] {
            let r = rig(3.0, rot, false);
            let (l, _) = teach(Kind::Sct, &r, (0.0, 0.0));
            let mut off = (8.0, -6.0);
            for _ in 0..30 {
                let Some(t) = l.next_turn(off) else { break };
                assert!(t.quarters > 0.0, "loosened: {t:?}");
                off = turned(off, &r, t.screw, t.quarters);
            }
            assert!(len(off) < 3.5, "rot {rot}: {off:?}");
        }
    }

    #[test]
    fn a_closed_loop_on_a_turned_and_a_mirrored_camera_reaches_the_goal_in_a_bounded_number_of_turns() {
        for (rot, mirror) in [(0.0, false), (37.0, false), (143.0, true), (-80.0, true)] {
            let r = rig(3.2, rot, mirror);
            let (mut l, mut off) = teach(Kind::Newtonian, &r, (9.8, -2.0));
            let mut turns = 0;
            while len(off) >= 1.0 && turns < 12 {
                let Some(t) = l.next_turn(off) else { break };
                let after = turned(off, &r, t.screw, t.quarters);
                let c = l.check(&t, off, after, 0.2);
                assert!(c.agreed, "{rot}/{mirror}: {c:?}");
                off = after;
                turns += 1;
            }
            assert!(len(off) < 1.5, "{rot}/{mirror}: {off:?} after {turns}");
            assert!(turns <= 10);
            assert_eq!(l.confidence(), Confidence::Good);
        }
    }

    #[test]
    fn the_predicted_third_screw_is_replaced_by_what_it_really_did() {
        let mut r = rig(3.0, 0.0, false);
        let (mut l, off) = teach(Kind::Newtonian, &r, (6.0, 0.0));
        // the real C is not minus (A + B): a cell that is not symmetric
        r[2] = (r[2].0 + 2.5, r[2].1 - 1.5);
        let t = Turn { screw: 2, quarters: 1.0, from_pct: len(off), expect_pct: 0.0, predicted_move: l.vector(2).unwrap() };
        let after = turned(off, &r, 2, 1.0);
        let c = l.check(&t, off, after, 0.2);
        assert!(c.first_use && !c.agreed);
        let v = l.vector(2).unwrap();
        assert!((v.0 - r[2].0).abs() < 1e-9 && (v.1 - r[2].1).abs() < 1e-9);
        assert!(!l.predicted[2]);
    }

    #[test]
    fn two_misses_in_a_row_on_one_screw_say_teach_again() {
        let r = rig(3.0, 0.0, false);
        let (mut l, mut off) = teach(Kind::Newtonian, &r, (6.0, 2.0));
        l.recent.clear();
        let mut say = None;
        for _ in 0..2 {
            let mut t = l.next_turn(off).unwrap();
            t.screw = 0;
            t.quarters = 1.0;
            t.predicted_move = l.vector(0).unwrap();
            // the screw does something quite else: it only slips sideways
            let after = (off.0 + 0.3 * t.quarters, off.1 + 2.0 * t.quarters.abs());
            let c = l.check(&t, off, after, 0.2);
            say = c.teach_again.or(say);
            off = after;
        }
        assert!(say.is_some() || l.confidence() == Confidence::TeachAgain);
    }

    #[test]
    fn two_turns_that_both_went_the_other_way_flip_an_scts_learning_and_never_a_newtonians() {
        // a Newtonian: the two sides of focus do not mirror, so two misses ask to teach again
        let r = rig(3.0, 0.0, false);
        let (mut l, mut off) = teach(Kind::Newtonian, &r, (8.0, 0.0));
        let mut again = false;
        for _ in 0..2 {
            let t = l.next_turn(off).unwrap();
            let after = (off.0 - t.predicted_move.0, off.1 - t.predicted_move.1);
            let c = l.check(&t, off, after, 0.2);
            assert!(!c.flipped);
            again |= c.teach_again.is_some();
            off = after;
        }
        assert!(again || l.confidence() == Confidence::TeachAgain);
        let r = rig(3.0, 0.0, false);
        let (mut l, mut off) = teach(Kind::Sct, &r, (8.0, 0.0));
        let was = l.vector(0).unwrap();
        let mut flipped = false;
        for _ in 0..2 {
            let t = l.next_turn(off).unwrap();
            // the other side of focus: everything goes the other way
            let after = (off.0 - t.predicted_move.0, off.1 - t.predicted_move.1);
            flipped |= l.check(&t, off, after, 0.2).flipped;
            off = after;
        }
        assert!(flipped);
        let now = l.vector(0).unwrap();
        assert!((now.0 + was.0).abs() < 1e-9 && (now.1 + was.1).abs() < 1e-9);
    }

    #[test]
    fn a_rotated_camera_turns_the_vectors_and_the_directions_follow() {
        let r = rig(3.0, 0.0, false);
        let (mut l, _) = teach(Kind::Newtonian, &r, (0.0, 0.0));
        let a = l.vector(0).unwrap();
        l.rotate(90.0);
        let b = l.vector(0).unwrap();
        assert!((b.0 + a.1).abs() < 1e-9 && (b.1 - a.0).abs() < 1e-9);
        assert_eq!(direction_words((3.0, 0.5)), ("right", None));
        assert_eq!(direction_words((-3.0, 2.5)), ("left", Some("down")));
        assert_eq!(direction_words((0.2, -3.0)), ("up", None));
    }

    #[test]
    fn the_badge_follows_the_turns() {
        let r = rig(3.0, 0.0, false);
        let (mut l, mut off) = teach(Kind::Newtonian, &r, (9.0, 3.0));
        assert_eq!(l.confidence(), Confidence::Learned);
        let t = l.next_turn(off).unwrap();
        let after = turned(off, &r, t.screw, t.quarters);
        l.check(&t, off, after, 0.2);
        off = after;
        assert_eq!(l.confidence(), Confidence::Good);
        l.recent = vec![0.4, 0.3, 0.4];
        assert_eq!(l.confidence(), Confidence::Unsure);
        let _ = off;
    }
}
