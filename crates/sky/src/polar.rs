//! The pure pieces of the three-point polar alignment that the screen and the routes share ([polar-alignment.md](../../../docs/project/deep-sky/polar-alignment.md)):
//! the refraction of the design, how well two screws can be told apart, the bullseye's sizes and rings, and the check of a planned turn about the
//! right-ascension axis (meridian, limits, Sun) that runs BEFORE any mount moves. No I/O, no clock of its own.
//!
//! The axis from three solved pictures and the live screw solve are in `crates/server/src/polar.rs` (they need the solver's coordinate conversion).
//! The horizon frame is x north, y east, z up.

use crate::horizon::{alt_az, hour_angle_deg, wrap180, Site};
use crate::separation::separation_deg;

/// The refraction in arcminutes at a TRUE altitude in degrees: Saemundsson's formula `R = 1.02 / tan(h + 10.3 / (h + 5.11))`, J. Meeus, Astronomical
/// Algorithms, chapter 16, at 1010 mbar and 10 degrees C. Zero below -1 degree (the formula is not meant for it).
pub fn refraction_arcmin(true_alt_deg: f64) -> f64 {
    if !true_alt_deg.is_finite() || true_alt_deg < -1.0 { return 0.0; }
    1.02 / (true_alt_deg + 10.3 / (true_alt_deg + 5.11)).to_radians().tan()
}

/// How well the two screws can be told apart from a picture whose apparent direction is `v` (horizon frame): the north component of the direction.
/// Looking due east or west it is 0 (the azimuth and the altitude screw move the picture the same way); the live solve needs at least `MIN_SCREW_CONDITION`.
pub fn screw_condition(v: [f64; 3]) -> f64 {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n == 0.0 || !n.is_finite() { 0.0 } else { (v[0] / n).abs() }
}

/// The smallest `screw_condition` the live solve accepts.
pub const MIN_SCREW_CONDITION: f64 = 0.3;

/// The bullseye's position, arcminutes ON THE SKY: x is the azimuth error times the cosine of the latitude (east positive, as the person faces the
/// visible pole), y the altitude error (up positive), and the distance of the dot from the centre is `total` (computed from the vectors by the caller, never
/// from x and y: for a large error they are not the legs of the total). `alt_error_arcmin` is positive when the axis is too high, `az_error_arcmin`
/// positive when it points too far east, the way `PolarError` of the server says it with the sign turned (it speaks of the move to make).
pub fn bullseye_xy(alt_error_arcmin: f64, az_error_arcmin: f64, latitude_deg: f64) -> (f64, f64) {
    (az_error_arcmin * latitude_deg.to_radians().cos(), alt_error_arcmin)
}

/// The scales of the outer ring, arcminutes, from the largest: 10, 5, 2, 1 degrees, 30, 20, 10, 5, 2, 1 arcminutes, 30 arcseconds.
pub const RING_SCALES_ARCMIN: [f64; 11] = [600.0, 300.0, 120.0, 60.0, 30.0, 20.0, 10.0, 5.0, 2.0, 1.0, 0.5];

/// The outer ring for an error of `total_arcmin`: the smallest scale that is at least 1.25 times the error, so the dot is never at the rim; with the scale
/// `previous` already on screen it zooms IN only when the error is under 90 percent of what the next smaller scale needs, so it does not flicker.
/// Above the largest scale the dot is drawn on the rim (the screen shows the number); the result is then the largest scale.
pub fn ring_scale(total_arcmin: f64, previous: Option<f64>) -> f64 {
    let total = if total_arcmin.is_finite() { total_arcmin.max(0.0) } else { RING_SCALES_ARCMIN[0] };
    let fits = |s: f64| s >= 1.25 * total;
    let fresh = RING_SCALES_ARCMIN.iter().rev().copied().find(|s| fits(*s)).unwrap_or(RING_SCALES_ARCMIN[0]);
    let Some(prev) = previous.filter(|p| RING_SCALES_ARCMIN.contains(p)) else { return fresh };
    if fresh >= prev { return fresh; } // zoom out at once: the dot would leave the rings
    // zoom in only when the error is under 90 percent of what the next smaller scale needs
    let next_smaller = RING_SCALES_ARCMIN.iter().rev().copied().filter(|s| *s < prev).fold(f64::NAN, |a, s| if a.is_nan() || s > a { s } else { a });
    if next_smaller.is_nan() || total < 0.9 * (next_smaller / 1.25) { fresh } else { prev }
}

// ---- the check of a planned turn ----

/// Which way the RA axis is turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { West, East }

/// The planned turn: from where the mount is, about the RA axis only, the declination left alone.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub site: Site,
    /// The mount's position (apparent, of date): right ascension in hours, declination in degrees, at `at_unix`.
    pub ra_hours: f64,
    pub dec_deg: f64,
    pub at_unix: f64,
    pub direction: Direction,
    /// The whole turn, degrees (the first point is where the mount is).
    pub total_deg: f64,
    /// Which side of the meridian the tube is on when within `MERIDIAN_BAND_DEG` of it, by the person's word: `Some(Direction::West)` for the west side
    /// (positive hour angle). None: the person has not said.
    pub tube_side: Option<Direction>,
    /// The mount is at home (counterweight down), or the person says so: needed with a declination above `NEAR_POLE_DEG`.
    pub counterweight_down: bool,
}

/// The limits of the active optical setup, as numbers (the server fills them from its mount limits): lowest altitude and hour angle range in hours.
#[derive(Clone, Copy, Debug, Default)]
pub struct TurnLimits {
    pub min_altitude_deg: Option<f64>,
    pub ha_min_hours: Option<f64>,
    pub ha_max_hours: Option<f64>,
}

/// The Sun for the guard: its apparent place at the time of the turn.
#[derive(Clone, Copy, Debug)]
pub struct SunNow { pub ra_hours: f64, pub dec_deg: f64, pub altitude_deg: f64 }

/// Within this many degrees of the meridian the hour angle does not say which side the tube is on; the person does.
pub const MERIDIAN_BAND_DEG: f64 = 5.0;
/// Above this declination the hour angle says nothing about the axis.
pub const NEAR_POLE_DEG: f64 = 75.0;
/// The most a turn from home near the pole may be, degrees.
pub const NEAR_POLE_MAX_TURN_DEG: f64 = 80.0;
/// The Sun is refused when it is above this altitude and a point of the arc is within `SUN_GUARD_DEG` of it.
pub const SUN_UP_DEG: f64 = -1.0;
pub const SUN_GUARD_DEG: f64 = 15.0;
/// The turn is sampled every this many degrees.
pub const SAMPLE_DEG: f64 = 1.0;

/// Why a turn is refused: a key of the `polar` family and what to say in it.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnRefusal {
    pub key: &'static str,
    /// The angle of the turn at which it breaks (degrees from the start), where it applies.
    pub at_deg: Option<f64>,
    pub value: Option<f64>,
}

fn refusal(key: &'static str, at: Option<f64>, value: Option<f64>) -> TurnRefusal { TurnRefusal { key, at_deg: at, value } }

/// Judges a planned turn BEFORE anything moves. The rules of the design: never toward the meridian (the side from the hour angle, or the person's word
/// within 5 degrees of it); near the pole only from home and at most 80 degrees; every sampled point above the lowest altitude and inside the hour
/// angle range; no point within 15 degrees of the Sun while it is up. `margin_deg` widens every limit by the error of the mount's own reading (5
/// degrees until a measurement exists).
pub fn check_turn(t: &Turn, limits: &TurnLimits, sun: Option<SunNow>, margin_deg: f64) -> Result<(), TurnRefusal> { check_turn_covered(t, limits, sun, margin_deg, false) }

/// `check_turn` for a turn over ground the run has just been over (a way back along the arc it came by): the rules about the side of the meridian and about
/// the start near the pole are the rules for NEW ground and are not asked again; the angle, the limits, the horizon and the Sun are (the Sun and the
/// horizon move).
pub fn check_turn_covered(t: &Turn, limits: &TurnLimits, sun: Option<SunNow>, margin_deg: f64, covered: bool) -> Result<(), TurnRefusal> {
    if !(t.total_deg.is_finite() && t.total_deg > 0.0 && t.total_deg <= 180.0) { return Err(refusal("polar.turn.bad_angle", None, Some(t.total_deg))); }
    if !(t.ra_hours.is_finite() && t.dec_deg.is_finite() && t.dec_deg.abs() <= 90.0) { return Err(refusal("polar.turn.bad_position", None, None)); }
    let sign = if t.direction == Direction::West { 1.0 } else { -1.0 };
    let ha0 = hour_angle_deg(t.ra_hours, t.at_unix, t.site);
    if covered {
    } else if t.dec_deg.abs() > NEAR_POLE_DEG {
        if !t.counterweight_down { return Err(refusal("polar.turn.near_pole_not_home", None, Some(t.dec_deg))); }
        if t.total_deg > NEAR_POLE_MAX_TURN_DEG { return Err(refusal("polar.turn.near_pole_too_far", None, Some(NEAR_POLE_MAX_TURN_DEG))); }
    } else {
        // the side of the tube: the hour angle's sign, or the person's word inside the band around the meridian
        let side = if ha0.abs() <= MERIDIAN_BAND_DEG + margin_deg.max(0.0) {
            match t.tube_side { Some(s) => if s == Direction::West { 1.0 } else { -1.0 }, None => return Err(refusal("polar.turn.say_the_side", None, Some(ha0))) }
        } else { ha0.signum() };
        // away from the meridian on that side: west of it only by turning west, east of it only by turning east
        if sign * side < 0.0 { return Err(refusal("polar.turn.toward_the_meridian", Some(0.0), Some(ha0))); }
    }
    let n = (t.total_deg / SAMPLE_DEG).ceil() as usize;
    for i in 0..=n {
        let turned = (i as f64 * SAMPLE_DEG).min(t.total_deg);
        let ra = (t.ra_hours - sign * turned / 15.0).rem_euclid(24.0); // turning west lowers the right ascension of the place the tube points at
        let ha = wrap180(ha0 + sign * turned);
        let (alt, _) = alt_az(ra, t.dec_deg, t.at_unix, t.site);
        if let Some(min) = limits.min_altitude_deg { if alt < min + margin_deg { return Err(refusal("polar.turn.too_low", Some(turned), Some(alt))); } }
        if let Some(a) = limits.ha_min_hours { if ha / 15.0 < a + margin_deg / 15.0 { return Err(refusal("polar.turn.hour_angle_limit", Some(turned), Some(ha / 15.0))); } }
        if let Some(b) = limits.ha_max_hours { if ha / 15.0 > b - margin_deg / 15.0 { return Err(refusal("polar.turn.hour_angle_limit", Some(turned), Some(ha / 15.0))); } }
        if let Some(s) = sun { if s.altitude_deg > SUN_UP_DEG {
            let d = separation_deg(ra, t.dec_deg, s.ra_hours, s.dec_deg);
            if d < SUN_GUARD_DEG { return Err(refusal("polar.turn.sun", Some(turned), Some(d))); }
        } }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: Site = Site { lat_deg: 41.0, lon_east_deg: -3.0 };
    const T0: f64 = 1_797_000_000.0;

    /// A position at a given hour angle (degrees) and declination at T0.
    fn at_ha(ha_deg: f64, dec: f64) -> (f64, f64) {
        ((crate::time::gast_deg(T0) + SITE.lon_east_deg - ha_deg).rem_euclid(360.0) / 15.0, dec)
    }
    fn turn(ha: f64, dec: f64, dir: Direction, total: f64) -> Turn {
        let (ra, dec) = at_ha(ha, dec);
        Turn { site: SITE, ra_hours: ra, dec_deg: dec, at_unix: T0, direction: dir, total_deg: total, tube_side: None, counterweight_down: false }
    }

    #[test]
    fn a_way_back_over_covered_ground_is_not_asked_the_rules_for_new_ground() {
        // east of the meridian, turning west (toward it): refused as new ground, allowed as the way back; the limits and the Sun are still asked
        let t = turn(-40.0, 20.0, Direction::West, 20.0);
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.toward_the_meridian");
        assert_eq!(check_turn_covered(&t, &TurnLimits::default(), None, 0.0, true), Ok(()));
        let low = TurnLimits { ha_max_hours: Some(-2.0), ..Default::default() };
        assert_eq!(check_turn_covered(&t, &low, None, 0.0, true).unwrap_err().key, "polar.turn.hour_angle_limit");
        // near the pole the way back needs no home (it is where the run came from)
        let near = turn(-40.0, 88.0, Direction::East, 20.0);
        assert_eq!(check_turn(&near, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.near_pole_not_home");
        assert_eq!(check_turn_covered(&near, &TurnLimits::default(), None, 0.0, true), Ok(()));
    }

    #[test]
    fn refraction_has_the_known_values() {
        // Meeus: about 28.9' at the horizon (the formula's own value), 1.0' at 45 degrees (1.01), 0.0 near the zenith
        assert!((refraction_arcmin(0.0) - 28.98).abs() < 0.05, "{}", refraction_arcmin(0.0));
        assert!((refraction_arcmin(45.0) - 1.01).abs() < 0.02, "{}", refraction_arcmin(45.0));
        assert!((refraction_arcmin(10.0) - 5.4).abs() < 0.1, "{}", refraction_arcmin(10.0));
        assert!(refraction_arcmin(89.0) < 0.05);
        assert_eq!(refraction_arcmin(-5.0), 0.0);
        assert_eq!(refraction_arcmin(f64::NAN), 0.0);
        let mut last = f64::MAX;
        for h in 0..90 { let r = refraction_arcmin(h as f64); assert!(r < last, "falls with altitude"); last = r; }
    }

    #[test]
    fn the_screws_are_told_apart_only_with_a_north_south_component() {
        assert!((screw_condition([1.0, 0.0, 0.0]) - 1.0).abs() < 1e-12, "due north");
        assert!((screw_condition([-1.0, 0.0, 0.0]) - 1.0).abs() < 1e-12, "due south");
        assert!(screw_condition([0.0, 1.0, 0.0]) < 1e-12, "due east");
        assert!(screw_condition([0.0, 0.0, 1.0]) < 1e-12, "the zenith");
        assert_eq!(screw_condition([0.0, 0.0, 0.0]), 0.0);
        assert!(screw_condition([0.2, 0.9, 0.3]) < MIN_SCREW_CONDITION);
        assert!(screw_condition([2.0, 0.0, 2.0]) > MIN_SCREW_CONDITION, "not a unit vector: normalised");
    }

    #[test]
    fn the_bullseye_is_in_sky_angles() {
        let (x, y) = bullseye_xy(10.0, 20.0, 60.0);
        assert!((x - 10.0).abs() < 1e-9 && (y - 10.0).abs() < 1e-12);
        let (x, _) = bullseye_xy(0.0, -30.0, 0.0);
        assert!((x + 30.0).abs() < 1e-12, "at the equator the azimuth is the sky angle");
    }

    #[test]
    fn the_rings_pick_the_smallest_scale_with_room() {
        assert_eq!(ring_scale(0.0, None), 0.5);
        assert_eq!(ring_scale(0.4, None), 0.5, "0.4 x 1.25 = 0.5 fits 0.5");
        assert_eq!(ring_scale(3.0, None), 5.0);
        assert_eq!(ring_scale(4.1, None), 10.0, "4.1 x 1.25 > 5");
        assert_eq!(ring_scale(95.0, None), 120.0);
        assert_eq!(ring_scale(700.0, None), 600.0, "beyond the largest ring the dot is on the rim");
        assert_eq!(ring_scale(f64::NAN, None), 600.0);
    }

    #[test]
    fn the_rings_do_not_flicker() {
        // on the 10 arcminute ring: 3.9 would fit 5, but zooming in waits until the error is under 90 percent of the 5 ring's room (3.6)
        assert_eq!(ring_scale(3.9, Some(10.0)), 10.0);
        assert_eq!(ring_scale(3.5, Some(10.0)), 5.0);
        // zooming out is at once
        assert_eq!(ring_scale(9.0, Some(5.0)), 20.0, "9 x 1.25 = 11.25");
        // a stale previous that is not a scale is ignored
        assert_eq!(ring_scale(3.9, Some(7.0)), 5.0);
        // a long walk down and back up settles to the same scale from the same error
        let mut s = None;
        for e in [500.0, 200.0, 90.0, 40.0, 15.0, 6.0, 3.0, 1.5, 0.8, 0.3] { s = Some(ring_scale(e, s)); }
        assert_eq!(s, Some(0.5));
    }

    #[test]
    fn a_turn_away_from_the_meridian_is_fine() {
        // east of the meridian (negative hour angle, tube east): turning east goes away from the meridian
        assert_eq!(check_turn(&turn(-40.0, 20.0, Direction::East, 30.0), &TurnLimits::default(), None, 0.0), Ok(()));
        // west of it: turning west
        assert_eq!(check_turn(&turn(40.0, 20.0, Direction::West, 30.0), &TurnLimits::default(), None, 0.0), Ok(()));
    }

    #[test]
    fn a_turn_toward_the_meridian_is_refused() {
        let r = check_turn(&turn(-40.0, 20.0, Direction::West, 30.0), &TurnLimits::default(), None, 0.0).unwrap_err();
        assert_eq!(r.key, "polar.turn.toward_the_meridian");
        let r = check_turn(&turn(40.0, 20.0, Direction::East, 30.0), &TurnLimits::default(), None, 0.0).unwrap_err();
        assert_eq!(r.key, "polar.turn.toward_the_meridian");
    }

    #[test]
    fn near_the_meridian_the_person_says_which_side() {
        let mut t = turn(2.0, 20.0, Direction::West, 30.0);
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.say_the_side");
        t.tube_side = Some(Direction::West);
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0), Ok(()));
        t.direction = Direction::East; // the tube is west and it would come back over the meridian
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.toward_the_meridian");
    }

    #[test]
    fn the_margin_widens_the_band_around_the_meridian() {
        // 7 degrees from the meridian is outside the 5 degree band, but a 5 degree margin (the mount's reading may be that wrong) puts it inside
        let t = turn(-7.0, 20.0, Direction::East, 30.0);
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0), Ok(()));
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 5.0).unwrap_err().key, "polar.turn.say_the_side");
    }

    #[test]
    fn near_the_pole_needs_home_and_a_short_turn() {
        let mut t = turn(-40.0, 80.0, Direction::East, 60.0);
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.near_pole_not_home");
        t.counterweight_down = true;
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0), Ok(()));
        t.total_deg = 90.0;
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.near_pole_too_far");
    }

    #[test]
    fn the_limits_are_judged_along_the_whole_turn() {
        // the altitude falls as the point goes east and low: find where it breaks, and see it is not at the start
        let t = turn(-30.0, 0.0, Direction::East, 60.0);
        let lim = TurnLimits { min_altitude_deg: Some(30.0), ..Default::default() };
        let r = check_turn(&t, &lim, None, 0.0).unwrap_err();
        assert_eq!(r.key, "polar.turn.too_low");
        assert!(r.at_deg.unwrap() > 0.0 && r.at_deg.unwrap() < 60.0, "{:?}", r);
        // the hour angle range: east to -4 h only
        let lim = TurnLimits { ha_min_hours: Some(-4.0), ..Default::default() };
        let r = check_turn(&t, &lim, None, 0.0).unwrap_err();
        assert_eq!(r.key, "polar.turn.hour_angle_limit");
        assert!((r.at_deg.unwrap() - 30.0).abs() <= 1.0, "-30 degrees plus 30 reaches -4 h: {:?}", r);
        // the same turn with room is fine
        let lim = TurnLimits { min_altitude_deg: Some(0.0), ha_min_hours: Some(-8.0), ha_max_hours: Some(8.0) };
        assert_eq!(check_turn(&t, &lim, None, 0.0), Ok(()));
        // a margin makes the same limit break sooner
        let lim = TurnLimits { ha_min_hours: Some(-4.0), ..Default::default() };
        let (a, b) = (check_turn(&t, &lim, None, 0.0).unwrap_err(), check_turn(&t, &lim, None, 5.0).unwrap_err());
        assert!(b.at_deg.unwrap() < a.at_deg.unwrap());
    }

    #[test]
    fn the_sun_is_refused_when_up_and_near_any_point() {
        let t = turn(-40.0, 20.0, Direction::East, 30.0);
        // a Sun at the place the arc ends (20 degrees east of the start along the turn), up
        let (ra_end, dec) = { let (ra, d) = at_ha(-70.0, 20.0); (ra, d) };
        let sun = SunNow { ra_hours: ra_end, dec_deg: dec, altitude_deg: 30.0 };
        let r = check_turn(&t, &TurnLimits::default(), Some(sun), 0.0).unwrap_err();
        assert_eq!(r.key, "polar.turn.sun");
        assert!(r.value.unwrap() < SUN_GUARD_DEG);
        // the same Sun below the horizon: no guard
        assert_eq!(check_turn(&t, &TurnLimits::default(), Some(SunNow { altitude_deg: -10.0, ..sun }), 0.0), Ok(()));
        // a Sun up but far away
        let far = SunNow { ra_hours: at_ha(80.0, 20.0).0, dec_deg: 20.0, altitude_deg: 30.0 };
        assert_eq!(check_turn(&t, &TurnLimits::default(), Some(far), 0.0), Ok(()));
    }

    #[test]
    fn nonsense_is_refused() {
        for total in [0.0, -5.0, 200.0, f64::NAN] {
            assert_eq!(check_turn(&turn(-40.0, 20.0, Direction::East, total), &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.bad_angle");
        }
        let mut t = turn(-40.0, 20.0, Direction::East, 30.0);
        t.dec_deg = 95.0;
        assert_eq!(check_turn(&t, &TurnLimits::default(), None, 0.0).unwrap_err().key, "polar.turn.bad_position");
    }
}

// ---- the turn itself: speed, time, stop ----

/// The sidereal rate in degrees of turn per second (360.9856 degrees a day).
pub const SIDEREAL_DEG_PER_S: f64 = 360.985_647_366_29 / 86400.0;
/// The fastest speed the box turns the right-ascension axis at, in times the sidereal rate: a thread that hangs must not leave a mount running at 720x.
pub const MAX_TURN_SPEED_X: f64 = 256.0;

/// The speed of the turn: the fastest of the mount's `speeds_x` (times sidereal) that is at most [`MAX_TURN_SPEED_X`] and that the mount supports. `None`
/// when there is none (the box does not turn that mount; the person turns it by hand).
pub fn choose_turn_speed(speeds_x: &[f64], supported: impl Fn(f64) -> bool) -> Option<f64> {
    speeds_x.iter().copied().filter(|s| s.is_finite() && *s > 0.0 && *s <= MAX_TURN_SPEED_X && supported(*s)).max_by(|a, b| a.total_cmp(b))
}

/// What the engine needs to run one turn of the axis.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct TurnPlan {
    pub speed_x: f64,
    pub planned_deg: f64,
    /// How long the turn takes at that speed.
    pub expected_s: f64,
    /// The turn is stopped by us and fails after this long: twice the expected time plus 10 seconds.
    pub time_cap_s: f64,
    /// Our stop is sent when the turned angle reaches `planned_deg - stop_short_deg`.
    pub stop_short_deg: f64,
}

/// Plans a turn of `deg` degrees at `speed_x`. The first turn stops short by what the mount covers in one second; the next ones by the overshoot measured on the
/// turn before (`last_overshoot_deg`), never more than a tenth of the turn.
pub fn plan_turn(speed_x: f64, deg: f64, last_overshoot_deg: Option<f64>) -> Option<TurnPlan> {
    if !(speed_x.is_finite() && speed_x > 0.0 && deg.is_finite() && deg > 0.0) { return None; }
    let rate = speed_x * SIDEREAL_DEG_PER_S;
    let expected_s = deg / rate;
    let short = last_overshoot_deg.filter(|o| o.is_finite() && *o >= 0.0).unwrap_or(rate);
    Some(TurnPlan { speed_x, planned_deg: deg, expected_s, time_cap_s: 2.0 * expected_s + 10.0, stop_short_deg: short.min(deg / 10.0) })
}

impl TurnPlan {
    /// The turned angle at which our stop is sent.
    pub fn stop_at_deg(&self) -> f64 { self.planned_deg - self.stop_short_deg }
}

#[cfg(test)]
mod turn_tests {
    use super::*;

    #[test]
    fn the_speed_is_the_fastest_that_is_at_most_256_and_supported() {
        // a ZWO AM3 offers 60x and 720x: 60
        assert_eq!(choose_turn_speed(&[1.0, 2.0, 60.0, 720.0], |_| true), Some(60.0));
        assert_eq!(choose_turn_speed(&[16.0, 64.0, 256.0, 800.0], |_| true), Some(256.0));
        assert_eq!(choose_turn_speed(&[48.0, 400.0], |s| s != 48.0), None);
        assert_eq!(choose_turn_speed(&[128.0, 256.0], |s| s < 200.0), Some(128.0));
        assert_eq!(choose_turn_speed(&[], |_| true), None);
        assert_eq!(choose_turn_speed(&[f64::NAN, 0.0, -4.0], |_| true), None);
    }

    #[test]
    fn thirty_degrees_takes_the_time_of_each_mount() {
        for (speed, seconds) in [(60.0, 119.7), (256.0, 28.05), (48.0, 149.6), (128.0, 56.1)] {
            let p = plan_turn(speed, 30.0, None).unwrap();
            assert!((p.expected_s - seconds).abs() < 0.1, "{speed}x: {}", p.expected_s);
            assert!((p.time_cap_s - (2.0 * p.expected_s + 10.0)).abs() < 1e-9);
        }
        // the design's number for an AM3: a cap of about 250 seconds
        assert!((plan_turn(60.0, 30.0, None).unwrap().time_cap_s - 249.4).abs() < 0.2);
    }

    #[test]
    fn the_stop_is_sent_short_by_a_second_of_travel_then_by_the_overshoot() {
        let p = plan_turn(60.0, 30.0, None).unwrap();
        assert!((p.stop_short_deg - 60.0 * SIDEREAL_DEG_PER_S).abs() < 1e-12);
        assert!((p.stop_at_deg() - (30.0 - 0.2507)).abs() < 1e-3);
        let q = plan_turn(60.0, 30.0, Some(0.4)).unwrap();
        assert!((q.stop_at_deg() - 29.6).abs() < 1e-12);
        // a wild overshoot reading cannot swallow the turn
        assert!((plan_turn(60.0, 30.0, Some(25.0)).unwrap().stop_at_deg() - 27.0).abs() < 1e-12);
        assert!(plan_turn(0.0, 30.0, None).is_none() && plan_turn(60.0, f64::NAN, None).is_none());
    }
}
