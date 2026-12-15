//! The pure part of the search after a flip (ADR 0047, addendum 2026-12-15, issue #553): which places to look at and in what order, when a level
//! of light counts as the first sight of the target, and when the search must stop. The engine only calls these: it owns the mount, the camera and
//! the clock, this module owns the decisions, so they are tested without either.
//!
//! Units: degrees on the sky (RA already times cos dec), offsets from the place the flip aimed at.

use std::time::Duration;

/// A look whose frame mean is this many times the dark floor (the level of the first look) has seen light: the first light of the disc or its glow
/// (2026-12-15: the level rose to 1.2, 1.6 and 2.5 times the floor in the last looks, minutes before the owner found the Sun).
pub const SIGHT_RATIO: f64 = 1.5;
/// The search never plans more looks than this, whatever the size of the disc: each look is about 11 s, and the outer time limit (`FLIP_SEARCH_TOTAL_S`) is 10 minutes.
pub const MAX_LOOKS: usize = 60;
/// The frame and the disc when the engine does not know them (the 2026-12-15 flip: a 0.43 by 0.32 degree frame, a Sun of 0.27 degrees radius).
pub const FALLBACK_FRAME_DEG: (f64, f64) = (0.43, 0.32);
pub const FALLBACK_DISC_RADIUS_DEG: f64 = 0.27;
/// A look is planned to touch the disc this much of the way (a margin: the disc's limb must be in the frame with a few pixels to spare).
const MARGIN: f64 = 0.9;

/// What a look can see: the frame and the disc, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub frame_deg: (f64, f64),
    pub disc_radius_deg: f64,
}

impl Geometry {
    /// From what the engine knows, each part falling back to the 2026-12-15 values when it is not known.
    pub fn new(frame_deg: Option<(f64, f64)>, disc_radius_deg: Option<f64>) -> Geometry {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        Geometry {
            frame_deg: frame_deg.filter(|f| ok(f.0) && ok(f.1)).unwrap_or(FALLBACK_FRAME_DEG),
            disc_radius_deg: disc_radius_deg.filter(|r| ok(*r)).unwrap_or(FALLBACK_DISC_RADIUS_DEG),
        }
    }

    /// How far from the middle of the frame the centre of the disc can be and a look still sees its limb: the disc's radius and the frame's half
    /// short side (the picture's orientation on the sky is not known here, so the short side is taken).
    pub fn reach_deg(&self) -> f64 {
        self.disc_radius_deg + self.frame_deg.0.min(self.frame_deg.1) / 2.0
    }

    /// The distance between looks along an axis: every place on it is within the reach of one look.
    pub fn axis_step_deg(&self, radius_deg: f64) -> f64 {
        (2.0 * self.reach_deg() * MARGIN).max(radius_deg * 0.2)
    }

    /// The distance between looks of the grid that covers the rest of the circle (the worst place is the middle of a cell, a half diagonal away).
    pub fn grid_step_deg(&self, radius_deg: f64) -> f64 {
        // `radius * 0.23` keeps the grid under `MAX_LOOKS` for a disc too small to help (a planet)
        (std::f64::consts::SQRT_2 * self.reach_deg() * MARGIN).max(radius_deg * 0.23)
    }
}

/// The places to look at, in order: `priors` (candidates for the error, the first looks), then the four axes outward, then the grid in the circle,
/// nearest first. `radius_deg` is the limit. A place within half a grid step of one already in the list is left out. At most `MAX_LOOKS`.
/// The tail (everything after the axes) is what `reorder_toward` reorders when light is seen.
pub fn plan(g: &Geometry, radius_deg: f64, priors: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let grid = g.grid_step_deg(radius_deg);
    let axis = g.axis_step_deg(radius_deg);
    let mut v: Vec<(f64, f64)> = Vec::new();
    let near = |v: &[(f64, f64)], p: (f64, f64)| v.iter().any(|q| ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt() < grid * 0.5);
    let mut add = |v: &mut Vec<(f64, f64)>, p: (f64, f64)| {
        if (p.0 * p.0 + p.1 * p.1).sqrt() <= radius_deg + 1e-9 && (p.0 * p.0 + p.1 * p.1).sqrt() >= grid * 0.5 && !near(v, p) { v.push(p); }
    };
    for p in priors { add(&mut v, *p); }
    let mut k = 1.0;
    while k * axis <= radius_deg + 1e-9 {
        let r = k * axis;
        for p in [(r, 0.0), (0.0, r), (-r, 0.0), (0.0, -r)] { add(&mut v, p); }
        k += 1.0;
    }
    let n = (radius_deg / grid).floor() as i32;
    let mut rest: Vec<(f64, f64)> = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            let p = (i as f64 * grid, j as f64 * grid);
            if i != 0 || j != 0 { rest.push(p); }
        }
    }
    let ang = |p: &(f64, f64)| (p.1.atan2(p.0) + std::f64::consts::TAU) % std::f64::consts::TAU;
    rest.sort_by(|a, b| (a.0.hypot(a.1)).partial_cmp(&b.0.hypot(b.1)).unwrap().then(ang(a).partial_cmp(&ang(b)).unwrap()));
    for p in rest { add(&mut v, p); }
    v.truncate(MAX_LOOKS);
    v
}

/// The looks of `tail` nearest to where light was seen first. `evidence`: (place, excess), the excess being the level over the floor in units of the
/// floor; the place the light is nearest to is the excess-weighted mean of them (the quadrant where the level rose most). No evidence leaves the order alone.
pub fn reorder_toward(tail: &mut [(f64, f64)], evidence: &[((f64, f64), f64)]) {
    let total: f64 = evidence.iter().map(|e| e.1.max(0.0)).sum();
    if !(total > 0.0) { return; }
    let c = (evidence.iter().map(|e| e.0 .0 * e.1.max(0.0)).sum::<f64>() / total, evidence.iter().map(|e| e.0 .1 * e.1.max(0.0)).sum::<f64>() / total);
    tail.sort_by(|a, b| ((a.0 - c.0).hypot(a.1 - c.1)).partial_cmp(&((b.0 - c.0).hypot(b.1 - c.1))).unwrap());
}

/// The looks to add after a sighting that the tracker did not hold (a sliver of the limb is light, but not an arc to fit): four looks half a reach
/// from the one that saw it, along the axes, so one of them has the disc well inside the frame. A place within a third of a reach of a look already
/// made or planned, or outside the radius, is left out.
pub fn refine(reach_deg: f64, at: (f64, f64), planned: &[(f64, f64)], radius_deg: f64) -> Vec<(f64, f64)> {
    let h = reach_deg / 2.0;
    let mut v: Vec<(f64, f64)> = Vec::new();
    for p in [(at.0 + h, at.1), (at.0, at.1 + h), (at.0 - h, at.1), (at.0, at.1 - h)] {
        let far = |q: &(f64, f64)| (q.0 - p.0).hypot(q.1 - p.1) >= reach_deg / 3.0;
        if p.0.hypot(p.1) <= radius_deg + 1e-9 && planned.iter().all(far) && v.iter().all(far) { v.push(p); }
    }
    v
}

/// Whether a look's level (the highest frame mean while the mount waited there) is the first light of the target over the dark floor.
pub fn sighted(level: f64, floor: f64) -> bool {
    level.is_finite() && floor.is_finite() && level > SIGHT_RATIO * floor.max(1e-6)
}

/// The excess of a level over the floor, in units of the floor.
pub fn excess(level: f64, floor: f64) -> f64 {
    (level / floor.max(1e-6) - 1.0).max(0.0)
}

/// How many looks the time left pays for, from the time the looks so far took (`done` of them, the outer limit `total`): None until two looks are
/// known. The plan is cut to it, so a slow mount ends the search by "N of M looks" and not by the clock in the middle of a look.
pub fn affordable_looks(total: Duration, elapsed: Duration, done: usize) -> Option<usize> {
    if done < 2 || elapsed.is_zero() { return None; }
    Some((total.as_secs_f64() / (elapsed.as_secs_f64() / done as f64)).floor() as usize)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    /// The whole search took longer than its limit.
    Total,
    /// The target had been sighted and the picture then stayed dark for the dark limit: a cloud.
    Cloud,
}

/// Whether the search must stop now. A dark picture alone is the normal state of a search before the first sighting, so it never stops one: the
/// dark limit applies only once the target was sighted (a cloud covers it), counted from when the picture went dark.
pub fn stop_reason(elapsed: Duration, total_limit: Duration, ever_sighted: bool, dark_for: Option<Duration>, dark_limit: Duration) -> Option<Stop> {
    if elapsed >= total_limit { Some(Stop::Total) }
    else if ever_sighted && dark_for.is_some_and(|d| d >= dark_limit) { Some(Stop::Cloud) }
    else { None }
}

/// The candidates for the error to start the search from, as offsets from the aim, the first two being the first looks (ADR 0047, addendum).
///
/// Which sign the flip's error has is not known yet: on 2026-12-12 the Sun landed at (west minus east) = (-0.47, +1.62) from where the east side's
/// offset sent the mount, and the east offset then was (+0.21, -1.09): the Sun's offset from the aim is the other side's offset taken away
/// (`-east`, when the new side's offset is nothing) or mirrored (`-2 * east`, when the new side's offset is the east one's opposite). Both are
/// candidates; the data of the first real flips say which one is right. A search that found the target before (`last_found`: its offset from the
/// aim, for this side) is the first candidate: it is the nearest thing to a measurement.
pub fn priors(other_side_offset: Option<(f64, f64)>, last_found: Option<(f64, f64)>) -> Vec<(f64, f64)> {
    let mut v = Vec::new();
    if let Some(f) = last_found { v.push(f); }
    if let Some(o) = other_side_offset {
        v.push((-o.0, -o.1));
        v.push((-2.0 * o.0, -2.0 * o.1));
    }
    v.truncate(2);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Geometry { Geometry::new(Some((0.43, 0.32)), Some(0.27)) }

    /// The looks the old grid (0.35 degree steps, nearest first) needed to touch a disc `err` away: its position in `pointing::search_offsets` plus the
    /// first look, the target itself (the flip's slew).
    fn old_looks(g: &Geometry, err: (f64, f64)) -> usize {
        let v = crate::pointing::search_offsets(crate::pointing::SEARCH_STEP_DEG, crate::pointing::SEARCH_RADIUS_DEG);
        v.iter().position(|p| (p.0 - err.0).hypot(p.1 - err.1) <= g.reach_deg()).map_or(usize::MAX, |i| i + 1)
    }

    fn new_looks(g: &Geometry, err: (f64, f64), priors: &[(f64, f64)]) -> usize {
        plan(g, crate::pointing::SEARCH_RADIUS_DEG, priors).iter().position(|p| (p.0 - err.0).hypot(p.1 - err.1) <= g.reach_deg()).map_or(usize::MAX, |i| i + 1)
    }

    #[test]
    fn the_steps_come_from_the_frame_and_the_disc_not_from_a_constant() {
        let g = real();
        assert!((g.reach_deg() - 0.43).abs() < 1e-9);
        assert!((g.axis_step_deg(1.8) - 0.774).abs() < 1e-3);
        let small = Geometry::new(Some((0.43, 0.32)), Some(0.1));
        assert!(small.axis_step_deg(1.8) < g.axis_step_deg(1.8), "a smaller disc is a closer step");
        let unknown = Geometry::new(None, None);
        assert_eq!(unknown, real(), "unknown frame and disc fall back to the 2026-12-15 values");
        assert_eq!(Geometry::new(Some((f64::NAN, 1.0)), Some(-1.0)), real());
    }

    #[test]
    fn the_plan_goes_out_along_the_four_axes_first_and_stays_inside_the_radius() {
        let g = real();
        let p = plan(&g, 1.8, &[]);
        let s = g.axis_step_deg(1.8);
        assert_eq!(&p[..4], &[(s, 0.0), (0.0, s), (-s, 0.0), (0.0, -s)]);
        assert!(p.len() <= MAX_LOOKS);
        assert!(p.iter().all(|q| q.0.hypot(q.1) <= 1.8 + 1e-9));
        assert!(p.iter().all(|q| q.0.hypot(q.1) >= g.grid_step_deg(1.8) * 0.5 - 1e-9), "the aim itself is not a look: the flip's slew was one");
        // no two looks closer than half a grid step
        for (i, a) in p.iter().enumerate() { for b in &p[i + 1..] { assert!((a.0 - b.0).hypot(a.1 - b.1) >= g.grid_step_deg(1.8) * 0.5 - 1e-9); } }
        assert!(p.len() < 88, "fewer looks than the old grid's 88: {}", p.len());
    }

    #[test]
    fn a_disc_too_small_to_help_still_gives_a_bounded_plan() {
        let planet = Geometry::new(Some((0.43, 0.32)), Some(0.003));
        assert!(plan(&planet, 1.8, &[]).len() <= MAX_LOOKS);
    }

    #[test]
    fn the_priors_are_the_first_looks_and_dedupe_with_the_axes() {
        let g = real();
        let p = plan(&g, 1.8, &[(-0.21, 1.09), (-0.42, 2.18)]);
        assert_eq!(p[0], (-0.21, 1.09));
        assert!(p.iter().all(|q| q.0.hypot(q.1) <= 1.8 + 1e-9), "the second prior (2.2 degrees out) is outside the radius and dropped");
        assert_eq!(p[1], (g.axis_step_deg(1.8), 0.0));
    }

    #[test]
    fn the_priors_say_which_candidates_come_first() {
        let east = (0.21, -1.09);
        assert_eq!(priors(Some(east), None), vec![(-0.21, 1.09), (-0.42, 2.18)]);
        assert_eq!(priors(Some(east), Some((0.1, 0.2))), vec![(0.1, 0.2), (-0.21, 1.09)]);
        assert_eq!(priors(None, None), Vec::<(f64, f64)>::new());
    }

    #[test]
    fn an_error_of_1_1_degrees_is_found_in_fewer_looks_than_the_old_spiral_needed() {
        let g = real();
        let (mut old_sum, mut new_sum) = (0, 0);
        for k in 0..16 {
            let a = k as f64 * std::f64::consts::TAU / 16.0;
            let err = (1.1 * a.cos(), 1.1 * a.sin());
            let (o, n) = (old_looks(&g, err), new_looks(&g, err, &[]));
            assert!(n < usize::MAX, "the plan reaches an error of 1.1 degrees at angle {k}");
            old_sum += o;
            new_sum += n;
        }
        assert!(new_sum < old_sum, "new {new_sum} looks in all, old {old_sum}");
    }

    #[test]
    fn a_good_prior_finds_the_error_at_once_and_the_owners_real_one_costs_fewer_looks_than_the_old_spiral() {
        let g = real();
        let east = (0.21, -1.09);
        let pri = priors(Some(east), None);
        // the Sun is where the other side's offset taken away says (within a quarter of a degree): the first look
        assert_eq!(new_looks(&g, (-0.21 + 0.2, 1.09 - 0.2), &pri), 1);
        // 2026-12-12, west minus east: not either candidate (0.57 degrees from the first), so the axes and the grid find it
        let err = (-0.47, 1.62);
        let (n, o) = (new_looks(&g, err, &pri), old_looks(&g, err));
        assert!(n < o, "new {n}, old {o}");
    }

    #[test]
    fn light_over_one_and_a_half_times_the_floor_is_a_sighting() {
        assert!(!sighted(0.0030, 0.0030));
        assert!(!sighted(0.0037, 0.0030), "1.2 times");
        assert!(sighted(0.0049, 0.0030), "1.6 times (2026-12-15, 17:38:40)");
        assert!(sighted(0.0075, 0.0030));
        assert!(!sighted(f64::NAN, 0.003));
        assert!((excess(0.0045, 0.0030) - 0.5).abs() < 1e-9);
        assert_eq!(excess(0.001, 0.003), 0.0);
    }

    #[test]
    fn the_rest_of_the_looks_go_toward_where_the_level_rose_most() {
        let g = real();
        let mut p = plan(&g, 1.8, &[]);
        let s = g.axis_step_deg(1.8);
        // light at the look west (-s, 0) and a little at the look north
        let ev = [((-s, 0.0), 1.0), ((0.0, s), 0.2)];
        reorder_toward(&mut p[4..], &ev);
        let c = (-s * 1.0 / 1.2, s * 0.2 / 1.2);
        let d = |q: &(f64, f64)| (q.0 - c.0).hypot(q.1 - c.1);
        assert!(p[4..].windows(2).all(|w| d(&w[0]) <= d(&w[1]) + 1e-9));
        assert!(p[4].0 < 0.0, "the first look after it is on the west side: {:?}", p[4]);
        let mut same = plan(&g, 1.8, &[]);
        reorder_toward(&mut same, &[]);
        assert_eq!(same, plan(&g, 1.8, &[]), "no evidence leaves the order");
    }

    #[test]
    fn a_sighting_adds_four_close_looks_inside_the_radius_and_not_where_one_is_planned() {
        let g = real();
        let r = refine(g.reach_deg(), (0.0, -1.24), &[], 1.8);
        assert_eq!(r.len(), 4, "{r:?}");
        assert!(refine(g.reach_deg(), (1.7, 0.0), &[], 1.8).len() < 4, "none past the radius");
        assert!(r.iter().all(|p| (p.0).hypot(p.1 + 1.24) <= g.reach_deg() / 2.0 + 1e-9));
        assert!(refine(g.reach_deg(), (0.0, -1.24), &r, 1.8).is_empty(), "nothing twice");
    }

    #[test]
    fn a_dark_picture_never_stops_a_search_that_has_not_sighted_the_target() {
        let (tot, dark) = (Duration::from_secs(600), Duration::from_secs(180));
        assert_eq!(stop_reason(Duration::from_secs(300), tot, false, Some(Duration::from_secs(300)), dark), None);
        assert_eq!(stop_reason(Duration::from_secs(300), tot, true, Some(Duration::from_secs(179)), dark), None);
        assert_eq!(stop_reason(Duration::from_secs(300), tot, true, Some(Duration::from_secs(180)), dark), Some(Stop::Cloud));
        assert_eq!(stop_reason(Duration::from_secs(300), tot, true, None, dark), None, "lit again");
        assert_eq!(stop_reason(Duration::from_secs(600), tot, false, None, dark), Some(Stop::Total));
    }

    #[test]
    fn the_budget_is_the_looks_the_time_pays_for() {
        assert_eq!(affordable_looks(Duration::from_secs(600), Duration::from_secs(22), 1), None);
        assert_eq!(affordable_looks(Duration::from_secs(600), Duration::from_secs(22), 2), Some(54));
        assert_eq!(affordable_looks(Duration::from_secs(600), Duration::from_secs(60), 2), Some(20));
    }
}
