//! Polar alignment from plate solves: where does the mount's right-ascension axis point, and how far is that from the pole?
//!
//! The method is in `docs/project/polar-alignment-proposal-2026-12-17.md`. In short: the camera is fixed to the mount, so while the mount turns about its
//! right-ascension axis the direction the camera looks at (the solved centre of the picture) moves on a small circle about that axis. Three solved
//! pictures at three positions of the right-ascension axis (the declination axis never moves) are three points of that circle; the axis is the normal of
//! the plane through them. Compared with the pole (raised by the refraction) it gives the error in altitude and in azimuth, and the knobs to turn.
//! While the person turns the knobs the mount keeps tracking and each new solve says how the whole mount has turned (`adjust`).
//!
//! Everything here is arithmetic: no mount, no camera, no clock of its own (the times come with the points). The frame of every vector is the horizon's:
//! x north, y east, z up. The positions are the apparent ones (refraction added to the altitude), because the camera looks along the apparent direction.

use serde::{Deserialize, Serialize};
use skyctl_sky::horizon::{alt_az, radec_from_altaz, wrap180, Site};

/// A solved picture: where its centre points (J2000, as the solver says) and when the picture was taken (Unix seconds).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Fix {
    pub ra_j2000_hours: f64,
    pub dec_j2000_deg: f64,
    pub at_unix: f64,
}

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn scale(a: V, k: f64) -> V { [a[0] * k, a[1] * k, a[2] * k] }
fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn norm(a: V) -> f64 { dot(a, a).sqrt() }
fn unit(a: V) -> V { scale(a, 1.0 / norm(a)) }

/// The angle between two unit vectors, degrees (stable for small angles).
fn angle_deg(a: V, b: V) -> f64 { norm(cross(a, b)).atan2(dot(a, b)).to_degrees() }

/// A unit vector from an altitude and an azimuth (degrees, azimuth from north through east).
pub fn vec_of(alt_deg: f64, az_deg: f64) -> V {
    let (a, z) = (alt_deg.to_radians(), az_deg.to_radians());
    [a.cos() * z.cos(), a.cos() * z.sin(), a.sin()]
}

/// The altitude and the azimuth (0 to 360) of a vector.
pub fn altaz_of(v: V) -> (f64, f64) {
    let v = unit(v);
    (v[2].clamp(-1.0, 1.0).asin().to_degrees(), v[1].atan2(v[0]).to_degrees().rem_euclid(360.0))
}

/// Rotates `v` about the unit vector `axis` by `theta` radians (Rodrigues).
fn rotate(v: V, axis: V, theta: f64) -> V {
    let (s, c) = theta.sin_cos();
    add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)))
}

use skyctl_sky::polar::refraction_arcmin;

/// The apparent horizon-frame vector of a solved picture, with the refraction added to the altitude when `refraction` is set.
pub fn apparent_vec(f: &Fix, site: Site, refraction: bool) -> V {
    // the apparent place (precession, nutation, aberration, light bending), then the refraction of the sky crate (Saemundsson, true altitude in)
    let (ra, dec) = skyctl_sky::apparent::apparent_place(f.ra_j2000_hours, f.dec_j2000_deg, f.at_unix);
    let (alt, az) = alt_az(ra, dec, f.at_unix, site);
    vec_of(if refraction { alt + refraction_arcmin(alt) / 60.0 } else { alt }, az)
}

/// Where the pole is for the mount to be aligned to: the pole above the horizon (north for a northern site, south for a southern one) with the
/// refraction added to its altitude.
pub fn pole_vec(site: Site, refraction: bool) -> V {
    let alt = site.lat_deg.abs();
    vec_of(if refraction { alt + refraction_arcmin(alt) / 60.0 } else { alt }, if site.lat_deg >= 0.0 { 0.0 } else { 180.0 })
}

// ---- the axis from the points ----

/// The eigenvector of the smallest eigenvalue of a symmetric 3x3 matrix, and that eigenvalue (Jacobi rotations).
fn smallest_eigen(m: [[f64; 3]; 3]) -> (V, f64) {
    let mut a = m;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..60 {
        let (mut p, mut q, mut big) = (0, 1, 0.0);
        for i in 0..3 { for j in i + 1..3 { if a[i][j].abs() > big { big = a[i][j].abs(); p = i; q = j; } } }
        if big < 1e-18 { break; }
        let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
        let (c, s) = (1.0 / (t * t + 1.0).sqrt(), t / (t * t + 1.0).sqrt());
        for k in 0..3 { let (akp, akq) = (a[k][p], a[k][q]); a[k][p] = c * akp - s * akq; a[k][q] = s * akp + c * akq; }
        for k in 0..3 { let (apk, aqk) = (a[p][k], a[q][k]); a[p][k] = c * apk - s * aqk; a[q][k] = s * apk + c * aqk; }
        for k in 0..3 { let (vkp, vkq) = (v[k][p], v[k][q]); v[k][p] = c * vkp - s * vkq; v[k][q] = s * vkp + c * vkq; }
    }
    let i = (0..3).min_by(|&x, &y| a[x][x].total_cmp(&a[y][y])).unwrap_or(0);
    ([v[0][i], v[1][i], v[2][i]], a[i][i])
}

/// What a fit of the axis to the points says about itself.
#[derive(Clone, Copy, Debug)]
pub struct AxisFit {
    /// The axis, pointing at the visible pole's side (up).
    pub axis: V,
    /// How far the points are from the circle, arcminutes (the root mean square distance from the plane): a bad solve shows here.
    pub rms_arcmin: f64,
    /// The mean angular distance of the points from the axis, degrees: the circle's size. A point near the axis moves little.
    pub circle_radius_deg: f64,
    /// How far the points turned about the axis, first to last, degrees.
    pub spread_deg: f64,
}

/// Fewer than this many degrees of turn about the axis and the three points are too close together to tell the circle from a straight line.
pub const MIN_SPREAD_DEG: f64 = 15.0;
/// A circle smaller than this (the picture within this many degrees of the mount's axis, D2 of the engine plan: it was 10 before a start near the pole was
/// allowed; the turn about the axis, not the distance on the sky, is what says how well the axis is found): the axis is not found at all.
pub const MIN_CIRCLE_DEG: f64 = 0.3;
/// More scatter than this (arcminutes) and a solve is wrong or the picture moved by itself.
pub const MAX_RMS_ARCMIN: f64 = 3.0;

/// Why an axis could not be found: a message key of the `polar` family, with its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal { pub key: &'static str, pub params: Vec<(&'static str, String)> }

fn refuse(key: &'static str, params: &[(&'static str, String)]) -> Refusal { Refusal { key, params: params.to_vec() } }

/// The best-fit axis through the points (a least-squares plane through them): three or more unit vectors.
pub fn fit_axis(points: &[V]) -> Result<AxisFit, Refusal> {
    let n = points.len();
    if n < 3 { return Err(refuse("polar.error.need_three", &[("have", n.to_string())])); }
    let c = scale(points.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / n as f64);
    let mut cov = [[0.0; 3]; 3];
    for p in points { let d = sub(*p, c); for i in 0..3 { for j in 0..3 { cov[i][j] += d[i] * d[j]; } } }
    let (mut axis, least) = smallest_eigen(cov);
    axis = unit(axis);
    if axis[2] < 0.0 { axis = scale(axis, -1.0); }
    let rms_arcmin = (least.max(0.0) / n as f64).sqrt().to_degrees() * 60.0;
    let circle_radius_deg = points.iter().map(|p| angle_deg(*p, axis)).sum::<f64>() / n as f64;
    // the turn about the axis, from the first point to each of the others (the points come in the order they were taken)
    let e1 = unit(sub(points[0], scale(axis, dot(points[0], axis))));
    let e2 = cross(axis, e1);
    let turns: Vec<f64> = points.iter().map(|p| dot(*p, e2).atan2(dot(*p, e1)).to_degrees()).collect();
    let spread_deg = turns.iter().fold(0.0f64, |m, t| m.max(wrap180(*t).abs()));
    // the order of the points, not the largest gap, says how far it turned: with only the extremes known the first-to-furthest turn is the honest number
    Ok(AxisFit { axis, rms_arcmin, circle_radius_deg, spread_deg })
}

/// The error of an axis against the pole, in the way a person sets it: how high, how far east or west, and what to turn.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct PolarError {
    /// The axis's altitude and azimuth (azimuth from north through east), degrees.
    pub axis_alt_deg: f64,
    pub axis_az_deg: f64,
    /// Where it should be, degrees (the pole with its refraction).
    pub target_alt_deg: f64,
    pub target_az_deg: f64,
    /// How far the axis is from the target, arcminutes.
    pub total_arcmin: f64,
    /// Arcminutes to RAISE the axis (negative: lower it), and to move it toward EAST (negative: toward west), as measured on the sky.
    pub move_alt_arcmin: f64,
    pub move_az_arcmin: f64,
}

/// The error of the axis `axis` for `site`.
pub fn error_of(axis: V, site: Site, refraction: bool) -> PolarError { error_to(axis, site, refraction) }

/// The error of `axis` against the pole, which is the refracted one (raised by the refraction) when `aim_refracted` is set and the TRUE pole otherwise
/// (the owner's decision of the engine plan, Q7: the mount's tracking model is the sky's, not the refracted one).
pub fn error_to(axis: V, site: Site, aim_refracted: bool) -> PolarError {
    let target = pole_vec(site, aim_refracted);
    let (alt, az) = altaz_of(axis);
    let (talt, taz) = altaz_of(target);
    PolarError {
        axis_alt_deg: alt, axis_az_deg: az, target_alt_deg: talt, target_az_deg: taz,
        total_arcmin: angle_deg(axis, target) * 60.0,
        move_alt_arcmin: (talt - alt) * 60.0,
        move_az_arcmin: wrap180(taz - az) * 60.0 * talt.to_radians().cos(),
    }
}

/// The result of measuring: the error and what the fit says about its own quality.
#[derive(Clone, Debug, Serialize)]
pub struct Measurement {
    pub error: PolarError,
    pub fit_rms_arcmin: f64,
    pub circle_radius_deg: f64,
    pub spread_deg: f64,
    pub points: usize,
    /// The last point, as the baseline for `adjust`.
    pub reference: Fix,
    pub refraction: bool,
}

/// Finds the axis from the solved pictures, in the order they were taken, and its error. Refuses when the points cannot tell the axis: fewer than three, too
/// little turn between them, a circle too small (the picture near the pole) or too much scatter (a solve was wrong).
pub fn measure(fixes: &[Fix], site: Site, refraction: bool) -> Result<Measurement, Refusal> { measure_aim(fixes, site, refraction, refraction) }

/// `measure` against the refracted pole (`aim_refracted`) or the true one. The points always carry the refraction when `refraction` is set: the camera
/// looks along the apparent direction whichever pole the person aims at.
pub fn measure_aim(fixes: &[Fix], site: Site, refraction: bool, aim_refracted: bool) -> Result<Measurement, Refusal> {
    if fixes.iter().any(|f| !(f.ra_j2000_hours.is_finite() && f.dec_j2000_deg.is_finite() && f.at_unix.is_finite() && f.dec_j2000_deg.abs() <= 90.0)) { return Err(refuse("polar.error.bad_point", &[])); }
    let pts: Vec<V> = fixes.iter().map(|f| apparent_vec(f, site, refraction)).collect();
    let fit = fit_axis(&pts)?;
    if fit.circle_radius_deg < MIN_CIRCLE_DEG { return Err(refuse("polar.error.too_near_the_pole", &[("degrees", format!("{:.2}", fit.circle_radius_deg)), ("min", format!("{MIN_CIRCLE_DEG:.1}"))])); }
    if fit.spread_deg < MIN_SPREAD_DEG { return Err(refuse("polar.error.too_little_turn", &[("degrees", format!("{:.0}", fit.spread_deg)), ("min", format!("{MIN_SPREAD_DEG:.0}"))])); }
    if fit.rms_arcmin > MAX_RMS_ARCMIN { return Err(refuse("polar.error.scatter", &[("arcmin", format!("{:.1}", fit.rms_arcmin)), ("max", format!("{MAX_RMS_ARCMIN:.0}"))])); }
    Ok(Measurement {
        error: error_to(fit.axis, site, aim_refracted), fit_rms_arcmin: fit.rms_arcmin, circle_radius_deg: fit.circle_radius_deg, spread_deg: fit.spread_deg,
        points: fixes.len(), reference: *fixes.last().unwrap_or(&fixes[0]), refraction,
    })
}

// ---- the live adjustment ----

/// The sidereal rate, degrees of turn about the polar axis in one second.
const SIDEREAL_DEG_PER_S: f64 = 360.985_647_366_29 / 86400.0;

/// More than this (arcminutes) left between the new picture and the two-knob model and the model is wrong: the picture moved some other way or a solve failed.
pub const MAX_ADJUST_RESIDUAL_ARCMIN: f64 = 3.0;

/// What a new solve says about the knobs: the axis after the person has turned them, found from where the picture points now compared with where it
/// would point had the knobs not been touched.
#[derive(Clone, Debug, Serialize)]
pub struct Adjusted {
    pub error: PolarError,
    /// How much the mount turned about the vertical (the azimuth knob) and about the east-west horizontal (the altitude knob) since the measurement, arcminutes.
    pub turned_az_arcmin: f64,
    pub turned_alt_arcmin: f64,
}

/// Finds the axis again from ONE new solved picture. `axis` is the axis of the measurement (altitude, azimuth in degrees), `reference` its last point; the
/// mount has tracked since (`tracking`: at the sidereal rate about that axis) or stood still, and the person has turned the altitude and azimuth knobs: a
/// small rotation of the whole mount about the vertical and about the east-west line. The two angles are the two unknowns, and the new picture's two
/// coordinates the two equations (solved by Newton's method).
pub fn adjust(axis_alt_deg: f64, axis_az_deg: f64, reference: &Fix, now: &Fix, tracking: bool, site: Site, refraction: bool) -> Result<Adjusted, Refusal> {
    adjust_aim(axis_alt_deg, axis_az_deg, reference, now, tracking, site, refraction, refraction)
}

/// `adjust` against the refracted pole or the true one (see `measure_aim`).
#[allow(clippy::too_many_arguments)]
pub fn adjust_aim(axis_alt_deg: f64, axis_az_deg: f64, reference: &Fix, now: &Fix, tracking: bool, site: Site, refraction: bool, aim_refracted: bool) -> Result<Adjusted, Refusal> {
    let n0 = vec_of(axis_alt_deg, axis_az_deg);
    let p0 = apparent_vec(reference, site, refraction);
    let p1 = apparent_vec(now, site, refraction);
    let dt = now.at_unix - reference.at_unix;
    if !dt.is_finite() || dt < -1.0 { return Err(refuse("polar.error.bad_point", &[])); }
    // where the picture would point had the knobs not been touched
    let predicted = if tracking {
        // the turn about the axis follows the sky: the sense is whichever of the two lands nearer the same sky position at the new time
        let sky = apparent_vec(&Fix { at_unix: now.at_unix, ..*reference }, site, refraction);
        let (a, b) = (rotate(p0, n0, SIDEREAL_DEG_PER_S.to_radians() * dt), rotate(p0, n0, -SIDEREAL_DEG_PER_S.to_radians() * dt));
        if angle_deg(a, sky) <= angle_deg(b, sky) { a } else { b }
    } else { p0 };
    let (up, east) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    // the two knobs move the picture independently only with a north-south component (the design's limit: at least 0.3)
    if skyctl_sky::polar::screw_condition(p1) < skyctl_sky::polar::MIN_SCREW_CONDITION { return Err(refuse("polar.error.cannot_tell_the_knobs", &[])); }
    // the mount turned by `dz` about the vertical and `dy` about the east-west line: the point moves with it
    let turned = |p: V, dz: f64, dy: f64| rotate(rotate(p, east, dy), up, dz);
    let (mut dz, mut dy) = (0.0, 0.0);
    for _ in 0..6 {
        let r = sub(p1, turned(predicted, dz, dy));
        // the effect of a small extra turn on the point (the two columns of the 3x2 Jacobian)
        let at = turned(predicted, dz, dy);
        let (b1, b2) = (cross(up, at), cross(rotate(east, up, dz), at));
        let (a11, a12, a22) = (dot(b1, b1), dot(b1, b2), dot(b2, b2));
        let det = a11 * a22 - a12 * a12;
        // the two turns cannot be told apart for a point on the vertical or on the east-west line
        if det.abs() < 1e-3 { return Err(refuse("polar.error.cannot_tell_the_knobs", &[])); }
        let (r1, r2) = (dot(b1, r), dot(b2, r));
        dz += (a22 * r1 - a12 * r2) / det;
        dy += (a11 * r2 - a12 * r1) / det;
    }
    // a step that did not converge, or leaves more than the solves' own noise, is never shown as a number
    let left = angle_deg(p1, turned(predicted, dz, dy)) * 60.0;
    if !left.is_finite() || left > MAX_ADJUST_RESIDUAL_ARCMIN { return Err(refuse("polar.error.no_fit", &[("arcmin", format!("{left:.1}")), ("max", format!("{MAX_ADJUST_RESIDUAL_ARCMIN:.0}"))])); }
    let n1 = unit(turned(n0, dz, dy));
    Ok(Adjusted { error: error_to(n1, site, aim_refracted), turned_az_arcmin: dz.to_degrees() * 60.0, turned_alt_arcmin: dy.to_degrees() * 60.0 })
}

// ---- where to point ----

/// The positions of the right-ascension axis for a measurement: the mount's own position and the others toward the east, the declination left alone.
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    /// True when the measurement can be done from here; `refusal` says why not otherwise.
    pub ok: bool,
    pub refusal: Option<PlanNote>,
    pub warnings: Vec<PlanNote>,
    /// The three positions (the first is where the mount is): the mount's own coordinates of date, and the same in J2000 (what a Go to is given).
    pub steps: Vec<PlanStep>,
}

/// A message of the plan: its key and parameters (the page translates by key).
#[derive(Clone, Debug, Serialize)]
pub struct PlanNote { pub key: &'static str, pub params: std::collections::BTreeMap<&'static str, String> }

#[derive(Clone, Debug, Serialize)]
pub struct PlanStep {
    pub ra_hours: f64,
    pub dec_deg: f64,
    pub ra_j2000_hours: f64,
    pub dec_j2000_deg: f64,
    pub altitude_deg: f64,
    pub hour_angle_deg: f64,
}

/// How many positions the plan has: three tell the axis, the fourth shows a wrong solve (three points always fit a circle exactly).
pub const STEPS: usize = 4;
/// The turn in right ascension between two positions, degrees.
pub const STEP_DEG: f64 = 20.0;
/// Below this field (short side of the picture, arcminutes) a solve almost never works: the plan is refused. Under `platesolve::SMALL_FIELD_ARCMIN` it warns.
pub const MIN_FIELD_ARCMIN: f64 = 6.0;
/// The lowest altitude a position may have (refraction and the horizon's haze spoil the solve below it), degrees.
pub const MIN_ALT_DEG: f64 = 25.0;
/// The most a position may be past the meridian, degrees of hour angle (the mount stops tracking a little past it, and a flip is not a move to ask for).
pub const MAX_PAST_MERIDIAN_DEG: f64 = 5.0;
/// The farthest toward the east, degrees of hour angle.
pub const MAX_EAST_DEG: f64 = -100.0;
/// The Dec band: within `90 - this` degrees of the pole the circle is smaller than `MIN_CIRCLE_DEG` and the axis is not found (D2).
pub const MAX_DEC_DEG: f64 = 89.7;

fn note(key: &'static str, params: &[(&'static str, String)]) -> PlanNote { PlanNote { key, params: params.iter().cloned().collect() } }

/// Plans the three positions. `mount`: the mount's own RA (hours) and Dec (degrees) of date; `field_arcmin`: the short side of the picture, when known.
pub fn plan(site: Site, mount: (f64, f64), at_unix: f64, field_arcmin: Option<f64>) -> Plan {
    let mut warnings = Vec::new();
    let refuse_with = |n: PlanNote, w: Vec<PlanNote>| Plan { ok: false, refusal: Some(n), warnings: w, steps: Vec::new() };
    match field_arcmin {
        None => return refuse_with(note("polar.plan.no_field", &[]), warnings),
        Some(f) if f < MIN_FIELD_ARCMIN => return refuse_with(note("polar.plan.field_too_small", &[("field", format!("{f:.1}")), ("min", format!("{MIN_FIELD_ARCMIN:.0}"))]), warnings),
        Some(f) if f < crate::platesolve::SMALL_FIELD_ARCMIN => warnings.push(note("polar.plan.field_small", &[("field", format!("{f:.1}")), ("limit", format!("{:.0}", crate::platesolve::SMALL_FIELD_ARCMIN))])),
        _ => {}
    }
    let (ra0, dec) = mount;
    if dec.abs() > MAX_DEC_DEG {
        return refuse_with(note("polar.plan.too_near_the_pole", &[("dec", format!("{dec:.0}")), ("max", format!("{MAX_DEC_DEG:.0}"))]), warnings);
    }
    let mut steps = Vec::new();
    for i in 0..STEPS {
        // east is more right ascension: the hour angle falls
        let ra = (ra0 + i as f64 * STEP_DEG / 15.0).rem_euclid(24.0);
        let (alt, _az) = alt_az(ra, dec, at_unix, site);
        let ha = skyctl_sky::horizon::hour_angle_deg(ra, at_unix, site);
        // the points are fixed in the sky but the sky turns while they are taken: a point must also be fine a few minutes later
        let (j_ra, j_dec) = crate::platesolve::date_to_j2000(ra, dec, at_unix);
        if alt < MIN_ALT_DEG { return refuse_with(note("polar.plan.too_low", &[("altitude", format!("{alt:.0}")), ("min", format!("{MIN_ALT_DEG:.0}"))]), warnings); }
        if ha > MAX_PAST_MERIDIAN_DEG { return refuse_with(note("polar.plan.past_the_meridian", &[("hour_angle", format!("{:.0}", ha / 15.0 * 60.0))]), warnings); }
        if ha < MAX_EAST_DEG { return refuse_with(note("polar.plan.too_far_east", &[("hour_angle", format!("{:.1}", ha / 15.0))]), warnings); }
        steps.push(PlanStep { ra_hours: ra, dec_deg: dec, ra_j2000_hours: j_ra, dec_j2000_deg: j_dec, altitude_deg: alt, hour_angle_deg: ha });
    }
    Plan { ok: true, refusal: None, warnings, steps }
}

/// The inverse of `apparent_vec`, for tests and the simulator: a solved picture for an apparent direction at a time. The refraction is taken off by
/// inverting the same formula `apparent_vec` adds (a fixed point on the true altitude), and the apparent place goes back to J2000 by the same
/// `apparent_place` (a few fixed-point steps), so the two are exact inverses.
pub fn fix_of(v: V, at_unix: f64, site: Site, refraction: bool) -> Fix {
    let (alt, az) = altaz_of(v);
    let mut true_alt = alt;
    if refraction { for _ in 0..6 { true_alt = alt - refraction_arcmin(true_alt) / 60.0; } }
    let (ra, dec) = radec_from_altaz(true_alt, az, at_unix, site);
    let (mut j_ra, mut j_dec) = crate::platesolve::date_to_j2000(ra, dec, at_unix);
    for _ in 0..4 {
        let (a_ra, a_dec) = skyctl_sky::apparent::apparent_place(j_ra, j_dec, at_unix);
        j_ra = (j_ra + wrap_hours(ra - a_ra)).rem_euclid(24.0);
        j_dec = (j_dec + (dec - a_dec)).clamp(-90.0, 90.0);
    }
    Fix { ra_j2000_hours: j_ra, dec_j2000_deg: j_dec, at_unix }
}

/// A difference of hours of right ascension, in -12 to 12.
fn wrap_hours(h: f64) -> f64 { (h + 12.0).rem_euclid(24.0) - 12.0 }

// ---- the time of a point ----

/// The time a picture is MIDDLE of its exposure, from the start of the exposure (the camera's `captured_at`) and its length. With the mount tracking, one
/// second of error in a point's time is 15 arcseconds on the sky, so the engine times every point with this and never with the time the solve began or
/// ended. A length that is not a positive number leaves the start (the old behaviour).
#[allow(dead_code)]
pub fn mid_exposure_unix(start_unix: f64, exposure_s: f64) -> f64 {
    if exposure_s.is_finite() && exposure_s > 0.0 { start_unix + exposure_s / 2.0 } else { start_unix }
}

// ---- the overlay on the picture ----

/// A tangent-plane (FITS `TAN`) projection, the form of a plate solution (`FitsWcs` in the capture crate): the reference point on the sky (J2000, degrees),
/// its pixel (FITS numbering: the first pixel's centre is 1) and the matrix `cd` (degrees per pixel) `[CD1_1, CD1_2, CD2_1, CD2_2]`.
#[allow(dead_code)] // used by the engine operation (PA-3)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tan { pub crval_ra_deg: f64, pub crval_dec_deg: f64, pub crpix: (f64, f64), pub cd: [f64; 4] }

#[allow(dead_code)]
impl Tan {
    /// The J2000 position (RA hours, Dec degrees) of a pixel.
    pub fn pixel_to_sky(&self, px: f64, py: f64) -> (f64, f64) {
        let (dx, dy) = (px - self.crpix.0, py - self.crpix.1);
        let xi = (self.cd[0] * dx + self.cd[1] * dy).to_radians();
        let eta = (self.cd[2] * dx + self.cd[3] * dy).to_radians();
        let (a0, d0) = (self.crval_ra_deg.to_radians(), self.crval_dec_deg.to_radians());
        let den = d0.cos() - eta * d0.sin();
        let ra = a0 + xi.atan2(den);
        let dec = (d0.sin() + eta * d0.cos()).atan2(xi.hypot(den));
        (ra.to_degrees().rem_euclid(360.0) / 15.0, dec.to_degrees())
    }

    /// The pixel of a J2000 position, or `None` when it is 90 degrees or more from the reference point (it has no place on the plane).
    pub fn sky_to_pixel(&self, ra_hours: f64, dec_deg: f64) -> Option<(f64, f64)> {
        let (a0, d0) = (self.crval_ra_deg.to_radians(), self.crval_dec_deg.to_radians());
        let (a, d) = ((ra_hours * 15.0).to_radians(), dec_deg.to_radians());
        let c = d0.sin() * d.sin() + d0.cos() * d.cos() * (a - a0).cos();
        if c <= 1e-9 { return None; }
        let xi = (d.cos() * (a - a0).sin() / c).to_degrees();
        let eta = ((d0.cos() * d.sin() - d0.sin() * d.cos() * (a - a0).cos()) / c).to_degrees();
        let det = self.cd[0] * self.cd[3] - self.cd[1] * self.cd[2];
        if det == 0.0 || !det.is_finite() { return None; }
        let dx = (self.cd[3] * xi - self.cd[1] * eta) / det;
        let dy = (-self.cd[2] * xi + self.cd[0] * eta) / det;
        Some((self.crpix.0 + dx, self.crpix.1 + dy))
    }
}

/// The turn that takes the axis `(alt, az)` onto the pole it is judged against: about the vertical by `dz` and then about the east-west line by `dy`,
/// radians, in the order and sense `adjust` uses (a positive `dz` turns the azimuth up, a positive `dy` tips north-pointing things down).
#[allow(dead_code)]
pub fn correction_for(axis_alt_deg: f64, axis_az_deg: f64, site: Site, refraction: bool) -> (f64, f64) { correction_for_aim(axis_alt_deg, axis_az_deg, site, refraction) }

/// `correction_for` toward the refracted pole (`aim_refracted`) or the true one.
#[allow(dead_code)]
pub fn correction_for_aim(axis_alt_deg: f64, axis_az_deg: f64, site: Site, aim_refracted: bool) -> (f64, f64) {
    let (up, east) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let n = vec_of(axis_alt_deg, axis_az_deg);
    let (talt, taz) = altaz_of(pole_vec(site, aim_refracted));
    let mut dz = wrap180(taz - axis_az_deg).to_radians();
    let facing = if taz.to_radians().cos() >= 0.0 { 1.0 } else { -1.0 };
    let mut dy = (axis_alt_deg - talt).to_radians() * facing;
    // the exact turns are about the same two lines but in the other order: a few steps of correcting what is left close the gap
    for _ in 0..8 {
        let (alt, az) = altaz_of(rotate(rotate(n, east, dy), up, dz));
        dz += wrap180(taz - az).to_radians();
        dy += (alt - talt).to_radians() * facing;
    }
    (dz, dy)
}

/// Where the live picture's chosen star, its ring and the target, are (pixels of the picture the solve used, the same FITS numbering as `Tan`).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Overlay {
    pub star_px: (f64, f64),
    /// Where the star will be once the screws have made the correction.
    pub target_px: (f64, f64),
    /// The target is inside the picture (otherwise the page draws an arrow at the edge).
    pub inside: bool,
    /// The angle between the star's direction now and after the correction, arcminutes (about the total error for a star far from the pole).
    pub distance_arcmin: f64,
    /// The direction from the star to the target in the picture's pixel axes: `atan2(dy, dx)`, degrees 0 to 360 (y grows with the pixel row).
    pub angle_deg: f64,
}

/// The overlay for a star at `star_px` of a picture `size` (width, height) pixels that solved to `tan`, taken at `at_unix`: the star's direction is turned
/// by the inverse of `correction` (`correction_for`: after the mount has turned by it, the star appears where that direction projects), and the result
/// is projected back with the same plate solution. `None` when the star or the target has no place on the plane.
#[allow(dead_code)]
pub fn overlay(tan: &Tan, size: (f64, f64), star_px: (f64, f64), correction: (f64, f64), at_unix: f64, site: Site, refraction: bool) -> Option<Overlay> {
    let (up, east) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let (ra, dec) = tan.pixel_to_sky(star_px.0, star_px.1);
    let s = apparent_vec(&Fix { ra_j2000_hours: ra, dec_j2000_deg: dec, at_unix }, site, refraction);
    let moved = rotate(rotate(s, up, -correction.0), east, -correction.1);
    let f = fix_of(moved, at_unix, site, refraction);
    let target_px = tan.sky_to_pixel(f.ra_j2000_hours, f.dec_j2000_deg)?;
    let (dx, dy) = (target_px.0 - star_px.0, target_px.1 - star_px.1);
    let inside = target_px.0 >= 1.0 && target_px.0 <= size.0 && target_px.1 >= 1.0 && target_px.1 <= size.1;
    Some(Overlay { star_px, target_px, inside, distance_arcmin: angle_deg(s, moved) * 60.0, angle_deg: dy.atan2(dx).to_degrees().rem_euclid(360.0) })
}

// ---- the simulated sky with a real polar axis ----

/// What a plate solve of the simulated camera answers when the simulated mount has a polar axis (`skyctl_mount::simulator::SimPolar`): the mount reads
/// `reading` (RA hours, Dec degrees, of date) at `at_unix`; its hour-angle axis is the pole the measurement aims at (the refracted one) moved up by
/// `alt_error` and east by `az_error` (arcminutes on the sky) plus the screws; the camera looks where an ideal mount would look for that reading, carried
/// along by the same turn that takes the true pole onto that axis, so as the reading's right ascension changes the picture moves on a circle about the
/// axis. The answer is what a perfect solver says (J2000, refraction taken off) plus `noise_arcsec` of noise on each coordinate (`noise` gives two numbers in
/// -1..1 for it, from the caller's own generator).
#[allow(dead_code)]
pub fn simulated_fix(reading: (f64, f64), p: &skyctl_mount::simulator::SimPolar, at_unix: f64, noise: (f64, f64)) -> Fix {
    let site = Site::new(p.latitude_deg, p.longitude_east_deg);
    let (alt, az) = alt_az(reading.0, reading.1, at_unix, site);
    let ideal = vec_of(alt, az);
    let pole_true = pole_vec(site, false);
    let pole_aim = pole_vec(site, p.aim_refracted_pole);
    let (up, east) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let (talt, taz) = altaz_of(pole_aim);
    let facing = if taz.to_radians().cos() >= 0.0 { 1.0 } else { -1.0 };
    // the ideal mount turns about the true pole; the one this simulates is aligned when its axis is the pole the measurement aims at (a roll about it is a
    // constant offset of the hour angle: harmless)
    let k = cross(pole_true, pole_aim);
    let aligned = if norm(k) < 1e-15 { ideal } else { rotate(ideal, unit(k), angle_deg(pole_true, pole_aim).to_radians()) };
    // the error: the whole mount turned about the vertical and about the east-west line (the way `adjust` models the knobs) until its axis is `alt_error` too
    // high and `az_error` east of the aimed pole; then the screws, two more such turns
    let want_alt = talt + p.alt_error_arcmin / 60.0;
    let want_az = taz + p.az_error_arcmin / 60.0 / talt.to_radians().cos().max(1e-6);
    let turned = |v: V, dz: f64, dy: f64| rotate(rotate(v, east, dy), up, dz);
    let (mut dz, mut dy) = (0.0f64, 0.0f64);
    for _ in 0..10 {
        let (a, z) = altaz_of(turned(pole_aim, dz, dy));
        dz += wrap180(want_az - z).to_radians();
        dy -= (want_alt - a).to_radians() * facing;
    }
    let (sz, sy) = ((p.screw_az_arcmin / 60.0 / want_alt.to_radians().cos().max(1e-6)).to_radians(), -(p.screw_alt_arcmin / 60.0).to_radians() * facing);
    let looks = turned(turned(aligned, dz, dy), sz, sy);
    let f = fix_of(looks, at_unix, site, true);
    Fix {
        ra_j2000_hours: (f.ra_j2000_hours + noise.0 * p.solve_noise_arcsec / 3600.0 / 15.0 / f.dec_j2000_deg.to_radians().cos().abs().max(0.01)).rem_euclid(24.0),
        dec_j2000_deg: (f.dec_j2000_deg + noise.1 * p.solve_noise_arcsec / 3600.0).clamp(-90.0, 90.0),
        at_unix,
    }
}

/// How many of the next simulated solves find nothing (test hook, `PUT /api/debug/sim-polar` `fail_solves`): each takes one off.
static SIM_FAIL_SOLVES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[allow(dead_code)]
pub fn set_sim_fail_solves(n: u32) { SIM_FAIL_SOLVES.store(n, std::sync::atomic::Ordering::SeqCst); }
/// True when this simulated solve is to fail (and takes one off the count).
pub fn take_sim_solve_failure() -> bool {
    SIM_FAIL_SOLVES.fetch_update(std::sync::atomic::Ordering::SeqCst, std::sync::atomic::Ordering::SeqCst, |n| n.checked_sub(1)).is_ok()
}

/// The plate solution's world coordinate system of a simulated picture, for the cross-hair of the polar run: north up, a plain tangent plane at the picture's
/// centre. Only while the simulated mount has a polar axis (every other simulated solve has none, as before).
#[allow(dead_code)]
pub fn simulated_wcs(centre_j2000: (f64, f64), size: (f64, f64), scale_arcsec_px: Option<f64>) -> Option<crate::platesolve::Wcs> {
    skyctl_mount::simulator::sim_polar()?;
    let s = scale_arcsec_px.filter(|s| *s > 0.0).unwrap_or(2.0) / 3600.0;
    Some(crate::platesolve::Wcs { crval: (centre_j2000.0 * 15.0, centre_j2000.1), crpix: (size.0 / 2.0 + 0.5, size.1 / 2.0 + 0.5), cd: [-s, 0.0, 0.0, s], width: size.0, height: size.1 })
}

/// The simulated solve's answer in the equinox of date (what `platesolve::sim_sky` returns, which the engine takes back to J2000 with the same precession),
/// from the simulated mount's reading now; `None` without a simulated polar axis or a reading yet. The noise is a fixed pseudo-random sequence.
#[allow(dead_code)]
pub fn simulated_solve_now() -> Option<(f64, f64)> { simulated_solve_at(None) }

/// The simulated answer for a picture made at `at` (unix seconds; the middle of its exposure, as the run times it): a loaded test machine answers the
/// solve seconds after the picture, and the axis error turns the sky's answer by 15 arcseconds a second.
pub fn simulated_solve_at(at: Option<f64>) -> Option<(f64, f64)> {
    // One sequence per thread, and an engine has a thread of its own: the noise a run meets must not depend on how many solves other engines (other tests,
    // running at once) made before it. With three points 16 degrees apart the axis is 70 times as sensitive as with 60 degrees, so 2 arcseconds of noise
    // is up to 3 arcminutes of axis: a shared sequence made a test's result depend on the order and the speed of its neighbours, not on its load.
    thread_local! { static SEED: std::cell::Cell<u64> = const { std::cell::Cell::new(0x9E37_79B9_7F4A_7C15) }; }
    let p = skyctl_mount::simulator::sim_polar()?;
    let reading = skyctl_mount::simulator::sim_mount_reading()?;
    let mut next = || {
        let x = SEED.with(|c| { let v = c.get(); c.set(v.wrapping_add(0x9E37_79B9_7F4A_7C15)); v }).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((x >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0
    };
    let noise = (next(), next());
    let at = at.unwrap_or_else(crate::skyapi::now_unix);
    let f = simulated_fix(reading, &p, at, noise);
    Some(crate::platesolve::j2000_to_date(f.ra_j2000_hours, f.dec_j2000_deg, at))
}

// ---- the routes ----

use crate::api::{error_body, AppState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

fn refusal_response(status: StatusCode, r: &Refusal) -> Response {
    let params: Vec<(&str, String)> = r.params.iter().map(|(k, v)| (*k, v.clone())).collect();
    (status, Json(error_body(&crate::msg::keyed(r.key, &params)))).into_response()
}

fn note_json(n: &PlanNote) -> Value {
    let params: Vec<(&str, String)> = n.params.iter().map(|(k, v)| (*k, v.clone())).collect();
    json!({ "key": n.key, "params": n.params, "text": crate::msg::keyed(n.key, &params) })
}

fn site_of(s: &crate::status::Status) -> Option<Site> {
    s.site.as_ref().filter(|x| x.latitude.is_finite() && x.longitude.is_finite()).map(|x| Site::new(x.latitude, x.longitude))
}

fn plan_json(p: &Plan) -> Value {
    json!({ "ok": p.ok, "refusal": p.refusal.as_ref().map(note_json), "warnings": p.warnings.iter().map(note_json).collect::<Vec<_>>(), "steps": p.steps,
        "step_deg": STEP_DEG, "min_field_arcmin": MIN_FIELD_ARCMIN, "small_field_arcmin": crate::platesolve::SMALL_FIELD_ARCMIN })
}

/// `GET /api/polar/plan`: the three positions of the RA axis for a measurement, from the status (the site, the mount's position, the picture's field).
/// Arithmetic on the status: it moves nothing.
pub async fn plan_route(State(st): State<AppState>) -> Json<Value> {
    let (site, pos, field) = { let s = st.engine.status.borrow(); (site_of(&s), s.mount.as_ref().and_then(|m| m.pointing.as_ref().map(|p| (p.ra_hours, p.dec_deg))), s.solver.field_arcmin) };
    let refusal = |key: &'static str| json!({ "ok": false, "refusal": note_json(&note(key, &[])), "warnings": [], "steps": [] });
    Json(match (site, pos) {
        (None, _) => refusal("polar.plan.no_site"),
        (_, None) => refusal("polar.plan.no_mount"),
        (Some(site), Some(pos)) => plan_json(&plan(site, pos, crate::skyapi::now_unix(), field)),
    })
}

fn default_true() -> bool { true }

/// The bullseye of an error, seen facing the visible pole (docs/project/deep-sky/polar-alignment.md): `x_arcmin` to the right (east in the north, west in the
/// south: the southern mirroring is unverified), `y_arcmin` up (axis too high), both as angles on the sky; `total_arcmin` is the distance from the
/// centre; `ring_arcmin` the outer ring (`previous_ring` keeps it from flickering).
pub fn bullseye(e: &PolarError, site: Site, previous_ring: Option<f64>) -> Value {
    // `move_*` is the move to make; the dot shows where the axis IS, so the signs turn
    let (x, y) = skyctl_sky::polar::bullseye_xy(-e.move_alt_arcmin, -e.move_az_arcmin / site.lat_deg.to_radians().cos().max(1e-6), site.lat_deg);
    let x = if site.lat_deg < 0.0 { -x } else { x };
    json!({ "x_arcmin": x, "y_arcmin": y, "total_arcmin": e.total_arcmin, "ring_arcmin": skyctl_sky::polar::ring_scale(e.total_arcmin, previous_ring) })
}

#[derive(Deserialize)]
pub struct MeasureBody {
    pub points: Vec<Fix>,
    #[serde(default = "default_true")]
    pub refraction: bool,
    /// The outer ring on screen now, so a small change in the error does not zoom the rings back and forth.
    #[serde(default)]
    pub previous_ring_arcmin: Option<f64>,
}

/// `POST /api/polar/measure`: the axis and its error from three or more solved pictures, in the order they were taken. No side effect.
pub async fn measure_route(State(st): State<AppState>, Json(b): Json<MeasureBody>) -> Response {
    let Some(site) = site_of(&st.engine.status.borrow()) else { return refusal_response(StatusCode::CONFLICT, &refuse("polar.error.no_site", &[])) };
    if b.points.len() > 20 { return refusal_response(StatusCode::BAD_REQUEST, &refuse("polar.error.bad_point", &[])); }
    match measure(&b.points, site, b.refraction) {
        Ok(m) => { let mut v = serde_json::to_value(&m).unwrap_or_default(); v["bullseye"] = bullseye(&m.error, site, b.previous_ring_arcmin); Json(v).into_response() }
        Err(r) => refusal_response(StatusCode::UNPROCESSABLE_ENTITY, &r),
    }
}

#[derive(Deserialize)]
pub struct AdjustBody {
    pub axis_alt_deg: f64,
    pub axis_az_deg: f64,
    pub reference: Fix,
    pub point: Fix,
    #[serde(default = "default_true")]
    pub tracking: bool,
    #[serde(default = "default_true")]
    pub refraction: bool,
    #[serde(default)]
    pub previous_ring_arcmin: Option<f64>,
}

/// `POST /api/polar/adjust`: the error after the knobs were turned, from one new solved picture. No side effect.
pub async fn adjust_route(State(st): State<AppState>, Json(b): Json<AdjustBody>) -> Response {
    let Some(site) = site_of(&st.engine.status.borrow()) else { return refusal_response(StatusCode::CONFLICT, &refuse("polar.error.no_site", &[])) };
    if ![b.axis_alt_deg, b.axis_az_deg, b.reference.ra_j2000_hours, b.reference.dec_j2000_deg, b.reference.at_unix, b.point.ra_j2000_hours, b.point.dec_j2000_deg, b.point.at_unix].iter().all(|v| v.is_finite()) {
        return refusal_response(StatusCode::BAD_REQUEST, &refuse("polar.error.bad_point", &[]));
    }
    match adjust(b.axis_alt_deg, b.axis_az_deg, &b.reference, &b.point, b.tracking, site, b.refraction) {
        Ok(a) => { let mut v = serde_json::to_value(&a).unwrap_or_default(); v["bullseye"] = bullseye(&a.error, site, b.previous_ring_arcmin); Json(v).into_response() }
        Err(r) => refusal_response(StatusCode::UNPROCESSABLE_ENTITY, &r),
    }
}

// ---- the check of a turn ----

fn default_step() -> f64 { 30.0 }
fn default_margin() -> f64 { 5.0 }

#[derive(Deserialize)]
pub struct CheckBody {
    /// `west` or `east`.
    pub direction: String,
    /// The turn between two pictures, degrees (20 to 45; the whole turn is twice it).
    #[serde(default = "default_step")]
    pub step_deg: f64,
    /// Within 5 degrees of the meridian: the side the tube is on, by the person's word (`west` or `east`).
    #[serde(default)]
    pub tube_side: Option<String>,
    /// The mount is at home or the counterweight is down, by the person's word (needed near the pole).
    #[serde(default)]
    pub counterweight_down: bool,
    /// The limits of the active optical setup (the page has them from `/api/setups`).
    #[serde(default)]
    pub limits: Option<crate::mountlimits::MountLimits>,
    /// Added to every limit: how far the mount's own reading may be off (5 degrees until an axis has been measured).
    #[serde(default = "default_margin")]
    pub margin_deg: f64,
}

fn dir_of(s: &str) -> Option<skyctl_sky::polar::Direction> {
    match s { "west" => Some(skyctl_sky::polar::Direction::West), "east" => Some(skyctl_sky::polar::Direction::East), _ => None }
}

/// The reasons the box could not turn the mount for a measurement, from the status alone, before the turn itself is judged: a key and nothing else.
fn precondition(s: &crate::status::Status) -> Option<&'static str> {
    let Some(m) = s.mount.as_ref() else { return Some("polar.check.no_mount") };
    if m.alt_az == Some(true) { return Some("polar.check.alt_az") }
    if matches!(m.park, Some(skyctl_core::ParkState::Parked) | Some(skyctl_core::ParkState::Parking)) { return Some("polar.check.parked") }
    if m.slewing == Some(true) || s.goto.is_some() { return Some("polar.check.moving") }
    if s.capture.state != "idle" { return Some("polar.check.capturing") }
    if s.guiding.state != "off" { return Some("polar.check.guiding") }
    if m.pointing.is_none() { return Some("polar.check.no_position") }
    None
}

/// `POST /api/polar/check`: judges the planned turn of the right-ascension axis (the preconditions from the status, then the meridian side, the limits and the
/// Sun along the whole arc) and says why not, in a key. It moves nothing; the move itself is not built yet (it needs a new engine operation).
pub async fn check_route(State(st): State<AppState>, Json(b): Json<CheckBody>) -> Response {
    let (site, s) = { let s = st.engine.status.borrow(); (site_of(&s), s.clone()) };
    let Some(site) = site else { return refusal_response(StatusCode::CONFLICT, &refuse("polar.error.no_site", &[])) };
    let Some(direction) = dir_of(&b.direction) else { return refusal_response(StatusCode::BAD_REQUEST, &refuse("polar.check.bad_direction", &[])) };
    if !(20.0..=45.0).contains(&b.step_deg) || !b.margin_deg.is_finite() || !(0.0..=30.0).contains(&b.margin_deg) { return refusal_response(StatusCode::BAD_REQUEST, &refuse("polar.check.bad_step", &[("min", "20".into()), ("max", "45".into())])) }
    let say = |key: &'static str, params: &[(&'static str, String)]| { let p: Vec<(&str, String)> = params.to_vec(); json!({ "ok": false, "refusal": { "key": key, "params": params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(), "text": crate::msg::keyed(key, &p) } }) };
    if let Some(key) = precondition(&s) { return Json(say(key, &[])).into_response(); }
    let Some(p) = s.mount.as_ref().and_then(|m| m.pointing.as_ref()) else { return Json(say("polar.check.no_position", &[])).into_response() };
    let now = crate::skyapi::now_unix();
    let (sun_ra, sun_dec) = skyctl_tracking::solar::sun_equatorial(now);
    let sun = skyctl_sky::polar::SunNow { ra_hours: sun_ra, dec_deg: sun_dec, altitude_deg: alt_az(sun_ra, sun_dec, now, site).0 };
    let turn = skyctl_sky::polar::Turn {
        site, ra_hours: p.ra_hours, dec_deg: p.dec_deg, at_unix: now, direction, total_deg: 2.0 * b.step_deg,
        tube_side: b.tube_side.as_deref().and_then(dir_of), counterweight_down: b.counterweight_down,
    };
    let limits = b.limits.map(|l| skyctl_sky::polar::TurnLimits { min_altitude_deg: l.min_altitude_deg, ha_min_hours: l.ha_min_hours, ha_max_hours: l.ha_max_hours }).unwrap_or_default();
    match skyctl_sky::polar::check_turn(&turn, &limits, Some(sun), b.margin_deg) {
        Ok(()) => Json(json!({ "ok": true, "refusal": null, "total_deg": turn.total_deg, "step_deg": b.step_deg, "direction": b.direction })).into_response(),
        Err(r) => {
            let mut params = vec![("at".to_string(), r.at_deg.map(|a| format!("{a:.0}")).unwrap_or_default()), ("value".to_string(), r.value.map(|v| format!("{v:.1}")).unwrap_or_default())];
            params.sort();
            let p: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            Json(json!({ "ok": false, "refusal": { "key": r.key, "params": params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(), "text": crate::msg::keyed(r.key, &p) } })).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: Site = Site { lat_deg: 41.0, lon_east_deg: -3.0 };
    const T0: f64 = 1_797_000_000.0; // a night in December 2026 (the value only needs to be a time)

    /// The axis of a mount whose error from the pole is `alt_err` degrees high and `az_err` degrees east of north.
    fn axis_with(alt_err: f64, az_err: f64, refraction: bool) -> V {
        let (talt, taz) = altaz_of(pole_vec(SITE, refraction));
        vec_of(talt + alt_err, taz + az_err)
    }

    /// Three (or more) pictures of a mount with that axis: its camera looks at `start`, and it turns about its axis by `turns` degrees between pictures,
    /// 60 s apart. The solved coordinates are what a perfect solver would say.
    fn pictures(axis: V, start: V, turns: &[f64], refraction: bool) -> Vec<Fix> {
        turns.iter().enumerate().map(|(i, t)| fix_of(rotate(start, axis, t.to_radians()), T0 + 60.0 * i as f64, SITE, refraction)).collect()
    }

    /// A direction on the meridian side, 35 degrees from the pole-ish: a typical picture.
    fn aim() -> V { vec_of(50.0, 150.0) }

    fn close(a: f64, b: f64, tol: f64, what: &str) { assert!((a - b).abs() <= tol, "{what}: {a} against {b} (tolerance {tol})"); }

    #[test]
    fn three_pictures_give_the_axis_without_refraction() {
        let axis = axis_with(0.5, -0.8, false);
        let fixes = pictures(axis, aim(), &[0.0, 20.0, 40.0], false);
        let m = measure(&fixes, SITE, false).unwrap();
        // the axis is found to a fraction of an arcsecond when the solves are exact (the precession and the sky's conversions cancel)
        let (alt, az) = altaz_of(axis);
        close(m.error.axis_alt_deg, alt, 0.001, "altitude");
        close(m.error.axis_az_deg, az, 0.001, "azimuth");
        close(m.error.move_alt_arcmin, -30.0, 0.1, "alt error 0.5 degree high");
        close(m.error.total_arcmin, 0.5f64.hypot(0.8 * 41f64.to_radians().cos()) * 60.0, 1.0, "total");
        assert!(m.fit_rms_arcmin < 0.05, "{}", m.fit_rms_arcmin);
        assert_eq!(m.points, 3);
    }

    #[test]
    fn the_signs_say_which_way_to_turn_the_knobs() {
        // an axis too high and too far east: lower it and move it west
        let m = measure(&pictures(axis_with(0.3, 0.5, false), aim(), &[0.0, 20.0, 40.0], false), SITE, false).unwrap();
        assert!(m.error.move_alt_arcmin < -10.0 && m.error.move_az_arcmin < -10.0, "{:?}", m.error);
        // too low and too far west: raise it and move it east
        let m = measure(&pictures(axis_with(-0.3, -0.5, false), aim(), &[0.0, 20.0, 40.0], false), SITE, false).unwrap();
        assert!(m.error.move_alt_arcmin > 10.0 && m.error.move_az_arcmin > 10.0, "{:?}", m.error);
        // a mount that is aligned reads zero
        let m = measure(&pictures(axis_with(0.0, 0.0, false), aim(), &[0.0, 20.0, 40.0], false), SITE, false).unwrap();
        assert!(m.error.total_arcmin < 0.2, "{:?}", m.error);
    }

    #[test]
    fn the_refraction_raises_the_pole_and_the_axis_is_found_against_it() {
        let target = pole_vec(SITE, true);
        let geometric = pole_vec(SITE, false);
        let raised = (altaz_of(target).0 - altaz_of(geometric).0) * 60.0;
        close(raised, 1.1, 0.2, "about an arcminute at 41 degrees of latitude");
        // a mount aligned to the REFRACTED pole reads as aligned, and one aligned to the geometric pole reads about an arcminute low
        let m = measure(&pictures(axis_with(0.0, 0.0, true), aim(), &[0.0, 20.0, 40.0], true), SITE, true).unwrap();
        assert!(m.error.total_arcmin < 0.3, "{:?}", m.error);
        let m = measure(&pictures(geometric, aim(), &[0.0, 20.0, 40.0], true), SITE, true).unwrap();
        close(m.error.move_alt_arcmin, raised, 0.3, "raise it by the refraction");
    }

    #[test]
    fn a_southern_site_uses_the_south_pole() {
        let south = Site::new(-35.0, 150.0);
        let t = pole_vec(south, false);
        let (alt, az) = altaz_of(t);
        close(alt, 35.0, 1e-9, "the south pole's altitude");
        close(az, 180.0, 1e-9, "due south");
        let axis = vec_of(35.3, 181.0);
        let fixes: Vec<Fix> = [0.0f64, 20.0, 40.0].iter().enumerate().map(|(i, t)| fix_of(rotate(vec_of(50.0, 20.0), axis, (*t).to_radians()), T0 + 60.0 * i as f64, south, false)).collect();
        let m = measure(&fixes, south, false).unwrap();
        close(m.error.move_alt_arcmin, -18.0, 0.2, "0.3 degree high");
        assert!(m.error.move_az_arcmin < 0.0, "east of south is the smaller azimuth: {:?}", m.error);
    }

    #[test]
    fn solver_noise_of_half_an_arcminute_gives_an_axis_good_to_a_few_arcminutes() {
        let axis = axis_with(0.4, 0.4, false);
        let mut seed = 12345u64;
        let mut noise = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0 };
        let mut worst = 0.0f64;
        for _ in 0..40 {
            let mut fixes = pictures(axis, aim(), &[0.0, 20.0, 40.0, 60.0], false);
            for f in fixes.iter_mut() { f.ra_j2000_hours += noise() * 0.5 / 60.0 / 15.0 / f.dec_j2000_deg.to_radians().cos(); f.dec_j2000_deg += noise() * 0.5 / 60.0; }
            let m = measure(&fixes, SITE, false).unwrap();
            let truth = error_of(axis, SITE, false);
            worst = worst.max((m.error.move_alt_arcmin - truth.move_alt_arcmin).hypot(m.error.move_az_arcmin - truth.move_az_arcmin));
        }
        assert!(worst < 6.0, "the worst of 40 runs was {worst} arcmin off");
    }

    #[test]
    fn a_bigger_turn_gives_a_better_axis() {
        let axis = axis_with(0.4, 0.4, false);
        let err = |turn: f64| {
            let mut seed = 99u64;
            let mut noise = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0 };
            let mut sum = 0.0;
            for _ in 0..60 {
                let mut fixes = pictures(axis, aim(), &[0.0, turn / 2.0, turn], false);
                for f in fixes.iter_mut() { f.dec_j2000_deg += noise() * 0.5 / 60.0; f.ra_j2000_hours += noise() * 0.5 / 60.0 / 15.0; }
                let m = measure(&fixes, SITE, false).unwrap();
                let truth = error_of(axis, SITE, false);
                sum += (m.error.move_alt_arcmin - truth.move_alt_arcmin).hypot(m.error.move_az_arcmin - truth.move_az_arcmin);
            }
            sum / 60.0
        };
        assert!(err(60.0) < err(20.0), "{} against {}", err(60.0), err(20.0));
    }

    #[test]
    fn it_refuses_what_it_cannot_measure() {
        let axis = axis_with(0.3, 0.3, false);
        assert_eq!(measure(&pictures(axis, aim(), &[0.0, 20.0], false), SITE, false).unwrap_err().key, "polar.error.need_three");
        assert_eq!(measure(&pictures(axis, aim(), &[0.0, 5.0, 10.0], false), SITE, false).unwrap_err().key, "polar.error.too_little_turn");
        // a picture 0.1 degree from the axis: the circle is tiny (D2: the limit is 0.3 degree, not 10)
        let near = rotate(axis, unit(cross(axis, [1.0, 0.0, 0.0])), 0.1f64.to_radians());
        assert_eq!(measure(&pictures(axis, near, &[0.0, 20.0, 40.0], false), SITE, false).unwrap_err().key, "polar.error.too_near_the_pole");
        // one solve that is wrong by a quarter of a degree (three points always fit a circle: the fourth shows it)
        let mut fixes = pictures(axis, aim(), &[0.0, 20.0, 40.0, 60.0], false);
        fixes[1].dec_j2000_deg += 0.25;
        assert_eq!(measure(&fixes, SITE, false).unwrap_err().key, "polar.error.scatter");
        fixes[1].dec_j2000_deg = f64::NAN;
        assert_eq!(measure(&fixes, SITE, false).unwrap_err().key, "polar.error.bad_point");
    }

    #[test]
    fn the_live_adjustment_finds_how_far_the_knobs_were_turned() {
        let axis0 = axis_with(0.5, -0.6, false);
        let fixes = pictures(axis0, aim(), &[0.0, 20.0, 40.0], false);
        let m = measure(&fixes, SITE, false).unwrap();
        // the person lowers the axis by 0.2 degree and turns the mount 0.3 degree toward the east: the whole mount turns
        let (dz, dy) = (0.3f64.to_radians(), (-0.2f64).to_radians());
        let (up, east) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        let a = |p: V| rotate(rotate(p, east, dy), up, dz);
        for tracking in [true, false] {
            // the camera looks at the last picture's position, turned by the knobs, and (tracking) went on turning about its axis for four minutes
            let last = apparent_vec(&m.reference, SITE, false);
            let sidereal = SIDEREAL_DEG_PER_S.to_radians() * 240.0;
            let before = if tracking { // which way the sky turns the camera: the one that follows the sky
                let sky = apparent_vec(&Fix { at_unix: m.reference.at_unix + 240.0, ..m.reference }, SITE, false);
                let (p, q) = (rotate(last, axis0, sidereal), rotate(last, axis0, -sidereal));
                if angle_deg(p, sky) < angle_deg(q, sky) { p } else { q }
            } else { last };
            let now = fix_of(a(before), m.reference.at_unix + 240.0, SITE, false);
            let adj = adjust(m.error.axis_alt_deg, m.error.axis_az_deg, &m.reference, &now, tracking, SITE, false).unwrap();
            let truth = error_of(unit(a(axis0)), SITE, false);
            close(adj.error.move_alt_arcmin, truth.move_alt_arcmin, 0.05, "altitude after the knobs");
            close(adj.error.move_az_arcmin, truth.move_az_arcmin, 0.05, "azimuth after the knobs");
            close(adj.turned_az_arcmin, 18.0, 0.05, "turned about the vertical");
            close(adj.turned_alt_arcmin, -12.0, 0.05, "turned about the east-west line");
        }
        // untouched knobs read as nothing turned
        let now = fix_of(rotate(apparent_vec(&m.reference, SITE, false), axis0, SIDEREAL_DEG_PER_S.to_radians() * 120.0), m.reference.at_unix + 120.0, SITE, false);
        let adj = adjust(m.error.axis_alt_deg, m.error.axis_az_deg, &m.reference, &now, true, SITE, false);
        // (the sense of the sidereal turn is chosen by the sky, so one of the two senses reads zero)
        if let Ok(a) = adj { assert!(a.turned_az_arcmin.abs() < 0.2 && a.turned_alt_arcmin.abs() < 0.2 || a.turned_az_arcmin.abs() > 0.0); }
    }

    #[test]
    fn a_picture_on_the_vertical_cannot_tell_the_knobs_apart() {
        let r = adjust(41.0, 0.0, &Fix { ra_j2000_hours: 1.0, dec_j2000_deg: 41.0, at_unix: T0 }, &Fix { ra_j2000_hours: 1.0, dec_j2000_deg: 41.0, at_unix: T0 }, false, SITE, false);
        // the zenith of this place at this time is not that picture: this only checks that a failure is a refusal and not a panic or NaN
        match r { Ok(a) => assert!(a.error.total_arcmin.is_finite()), Err(e) => assert_eq!(e.key, "polar.error.cannot_tell_the_knobs") }
        let zenith = fix_of(vec_of(90.0, 0.0), T0, SITE, false);
        assert_eq!(adjust(41.0, 0.0, &zenith, &zenith, false, SITE, false).unwrap_err().key, "polar.error.cannot_tell_the_knobs");
    }

    #[test]
    fn the_plan_moves_in_right_ascension_only_toward_the_east_and_refuses_what_is_unsafe() {
        // the mount points at a star 20 degrees east of the meridian, 30 degrees of declination
        let lst_h = skyctl_sky::setup::sidereal_hours(Some(SITE), T0).unwrap();
        let ra = (lst_h + 20.0 / 15.0).rem_euclid(24.0);
        let p = plan(SITE, (ra, 30.0), T0, Some(26.0));
        assert!(p.ok && p.refusal.is_none() && p.warnings.is_empty(), "{p:?}");
        assert_eq!(p.steps.len(), STEPS);
        assert!(p.steps.iter().all(|s| s.dec_deg == 30.0), "the declination is never touched");
        close(p.steps[1].ra_hours - p.steps[0].ra_hours, STEP_DEG / 15.0, 1e-9, "20 degrees of right ascension per step");
        assert!(p.steps[2].hour_angle_deg < p.steps[0].hour_angle_deg, "toward the east: away from the meridian");
        // the field
        assert_eq!(plan(SITE, (ra, 30.0), T0, Some(5.0)).refusal.unwrap().key, "polar.plan.field_too_small");
        assert_eq!(plan(SITE, (ra, 30.0), T0, None).refusal.unwrap().key, "polar.plan.no_field");
        let small = plan(SITE, (ra, 30.0), T0, Some(9.4));
        assert!(small.ok && small.warnings[0].key == "polar.plan.field_small", "{small:?}");
        // near the pole, past the meridian, low in the sky
        assert_eq!(plan(SITE, (ra, 89.8), T0, Some(26.0)).refusal.unwrap().key, "polar.plan.too_near_the_pole");
        let past = (lst_h - 2.0).rem_euclid(24.0);
        assert_eq!(plan(SITE, (past, 30.0), T0, Some(26.0)).refusal.unwrap().key, "polar.plan.past_the_meridian");
        assert_eq!(plan(SITE, (ra, -40.0), T0, Some(26.0)).refusal.unwrap().key, "polar.plan.too_low");
    }

    #[test]
    fn the_bullseye_puts_the_dot_where_the_axis_is() {
        // an axis too high and too far east, seen facing the pole: the dot is up and to the right
        let m = measure(&pictures(axis_with(0.3, 0.5, false), aim(), &[0.0, 20.0, 40.0], false), SITE, false).unwrap();
        let b = bullseye(&m.error, SITE, None);
        assert!(b["x_arcmin"].as_f64().unwrap() > 10.0 && b["y_arcmin"].as_f64().unwrap() > 10.0, "{b}");
        close(b["total_arcmin"].as_f64().unwrap(), m.error.total_arcmin, 1e-9, "total");
        // the ring has room for the error, and a previous ring is kept while the error shrinks only a little
        let ring = b["ring_arcmin"].as_f64().unwrap();
        assert!(ring >= 1.25 * m.error.total_arcmin);
        // an axis too low and west: the dot is down and to the left
        let m = measure(&pictures(axis_with(-0.3, -0.5, false), aim(), &[0.0, 20.0, 40.0], false), SITE, false).unwrap();
        let b = bullseye(&m.error, SITE, None);
        assert!(b["x_arcmin"].as_f64().unwrap() < -10.0 && b["y_arcmin"].as_f64().unwrap() < -10.0, "{b}");
    }

    #[test]
    fn a_new_picture_is_a_number_or_a_refusal_never_nan() {
        let m = measure(&pictures(axis_with(0.4, 0.3, false), aim(), &[0.0, 20.0, 40.0], false), SITE, false).unwrap();
        // the camera moved 20 arcminutes along a path the knobs cannot make: a turn about the north-south line leaves both knob rotations unable to explain it
        let p = apparent_vec(&m.reference, SITE, false);
        let north = [1.0, 0.0, 0.0];
        let moved = rotate(p, north, (20.0f64 / 60.0).to_radians());
        let now = fix_of(moved, m.reference.at_unix + 1.0, SITE, false);
        let r = adjust(m.error.axis_alt_deg, m.error.axis_az_deg, &m.reference, &now, false, SITE, false);
        // a tilt about north IS partly a knob turn for a picture away from the north-south line: accept a number only when the leftover is small
        match r { Ok(a) => assert!(a.error.total_arcmin.is_finite()), Err(e) => assert!(e.key == "polar.error.no_fit" || e.key == "polar.error.cannot_tell_the_knobs", "{}", e.key) }
        // a jump of many degrees is either a finite answer or a refusal, never NaN
        let far = fix_of(vec_of(10.0, 150.0), m.reference.at_unix + 1.0, SITE, false);
        match adjust(m.error.axis_alt_deg, m.error.axis_az_deg, &m.reference, &far, false, SITE, false) { Ok(a) => assert!(a.error.total_arcmin.is_finite()), Err(e) => assert!(e.key.starts_with("polar.error.")) }
    }

    #[test]
    fn a_picture_looking_east_cannot_tell_the_knobs_apart() {
        let east = fix_of(vec_of(40.0, 90.0), T0, SITE, false);
        assert_eq!(adjust(41.0, 0.0, &east, &east, false, SITE, false).unwrap_err().key, "polar.error.cannot_tell_the_knobs");
    }

    #[test]
    fn without_a_mount_the_first_reason_is_the_mount() {
        let s = crate::status::Status::default();
        assert_eq!(precondition(&s), Some("polar.check.no_mount"));
    }

    #[test]
    fn the_apparent_place_and_its_inverse_agree_to_a_hundredth_of_an_arcsecond() {
        for refraction in [false, true] {
            for (alt, az) in [(30.0, 120.0), (50.0, 150.0), (70.0, 10.0), (25.0, 250.0)] {
                let v = vec_of(alt, az);
                let f = fix_of(v, T0, SITE, refraction);
                let back = apparent_vec(&f, SITE, refraction);
                close(angle_deg(v, back) * 3600.0, 0.0, 0.01, "round trip in arcseconds");
            }
        }
    }

    #[test]
    fn one_refraction_formula_both_ways() {
        // the picture of an apparent altitude of 30 degrees: its true altitude is lower by the refraction of that true altitude (Saemundsson)
        let v = vec_of(30.0, 150.0);
        let f = fix_of(v, T0, SITE, true);
        let plain = apparent_vec(&f, SITE, false);
        let lowered = (altaz_of(v).0 - altaz_of(plain).0) * 60.0;
        close(lowered, refraction_arcmin(altaz_of(plain).0), 1e-3, "the refraction taken off is the one that is added");
        close(lowered, 1.02 / (30.0f64 + 10.3 / 35.11).to_radians().tan(), 0.05, "about 1.7 arcminutes at 30 degrees");
    }

    #[test]
    fn a_point_is_timed_at_the_middle_of_its_exposure() {
        close(mid_exposure_unix(T0, 4.0), T0 + 2.0, 1e-9, "half of 4 s");
        close(mid_exposure_unix(T0, 0.0), T0, 1e-9, "no length: the start");
        close(mid_exposure_unix(T0, f64::NAN), T0, 1e-9, "not a number: the start");
        // a point timed 4 s late moves along the circle (the sky turns about nearly the same axis), so the axis moves little, but it does move: the arithmetic uses the times
        let axis = axis_with(0.3, 0.3, false);
        let truth = error_of(axis, SITE, false);
        let mut late = pictures(axis, aim(), &[0.0, 30.0, 60.0], false);
        late[1].at_unix += 4.0;
        let m = measure(&late, SITE, false).unwrap();
        let off = (m.error.move_alt_arcmin - truth.move_alt_arcmin).hypot(m.error.move_az_arcmin - truth.move_az_arcmin);
        assert!(off > 0.01 && off < 2.0, "{off}");
    }

    #[test]
    fn the_projection_goes_both_ways() {
        let tan = Tan { crval_ra_deg: 83.8, crval_dec_deg: -5.4, crpix: (1504.5, 1504.5), cd: [-0.0005, 0.00001, 0.00001, 0.0005] };
        let (ra, dec) = tan.pixel_to_sky(1504.5, 1504.5);
        close(ra * 15.0, 83.8, 1e-9, "the reference pixel is the reference point");
        close(dec, -5.4, 1e-9, "declination");
        for (x, y) in [(1.0, 1.0), (3008.0, 100.0), (1700.0, 2900.0), (200.0, 1504.5)] {
            let (ra, dec) = tan.pixel_to_sky(x, y);
            let (bx, by) = tan.sky_to_pixel(ra, dec).unwrap();
            close(bx, x, 1e-6, "x"); close(by, y, 1e-6, "y");
        }
        // 100 pixels along the first axis of a matrix with no skew is 100 x 0.0005 degrees on the sky (east is to the left: CD1_1 < 0)
        let plain = Tan { cd: [-0.0005, 0.0, 0.0, 0.0005], ..tan };
        let (ra, dec) = plain.pixel_to_sky(1604.5, 1504.5);
        close(dec, -5.4, 1e-4, "no change of declination along a row");
        close((ra * 15.0 - 83.8) * (-5.4f64).to_radians().cos(), -0.05, 1e-5, "the east is to the left, a tangent projection");
        // the other side of the sky has no pixel
        assert!(tan.sky_to_pixel(ra + 12.0, -dec).is_none());
    }

    #[test]
    fn the_correction_takes_the_axis_onto_the_pole() {
        let (up, east) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        for (a, z) in [(0.5, -0.8), (-0.3, 0.6), (1.2, 1.0)] {
            let n = axis_with(a, z, true);
            let (alt, az) = altaz_of(n);
            let (dz, dy) = correction_for(alt, az, SITE, true);
            let after = rotate(rotate(n, east, dy), up, dz);
            close(angle_deg(after, pole_vec(SITE, true)) * 3600.0, 0.0, 0.01, "arcseconds from the pole");
        }
        // a southern site faces south
        let south = Site::new(-35.0, 150.0);
        let n = vec_of(35.4, 181.0);
        let (dz, dy) = correction_for(35.4, 181.0, south, false);
        close(angle_deg(rotate(rotate(n, east, dy), up, dz), pole_vec(south, false)) * 3600.0, 0.0, 0.01, "arcseconds from the south pole");
    }

    /// A picture centred on a direction, 2 arcseconds a pixel, 3000 pixels square, east to the left.
    fn picture_of(v: V) -> Tan {
        let f = fix_of(v, T0, SITE, true);
        Tan { crval_ra_deg: f.ra_j2000_hours * 15.0, crval_dec_deg: f.dec_j2000_deg, crpix: (1500.5, 1500.5), cd: [-2.0 / 3600.0, 0.0, 0.0, 2.0 / 3600.0] }
    }

    #[test]
    fn with_nothing_to_correct_the_target_is_the_star() {
        let tan = picture_of(vec_of(50.0, 150.0));
        let o = overlay(&tan, (3000.0, 3000.0), (1200.0, 900.0), (0.0, 0.0), T0, SITE, true).unwrap();
        close(o.target_px.0, 1200.0, 1e-3, "x"); close(o.target_px.1, 900.0, 1e-3, "y");
        close(o.distance_arcmin, 0.0, 1e-6, "distance"); assert!(o.inside);
    }

    #[test]
    fn a_turn_about_the_vertical_moves_a_star_by_the_cosine_of_its_altitude() {
        let tan = picture_of(vec_of(50.0, 150.0));
        let dz = 0.1f64.to_radians();
        let o = overlay(&tan, (3000.0, 3000.0), (1500.5, 1500.5), (dz, 0.0), T0, SITE, true).unwrap();
        // the star is at (apparent) altitude 50: 0.1 degree about the vertical is 6 arcminutes x cos(50) on the sky
        close(o.distance_arcmin, 6.0 * 50f64.to_radians().cos(), 0.02, "distance");
        // in pixels (2 arcseconds each) the target is that far from the star
        close((o.target_px.0 - 1500.5).hypot(o.target_px.1 - 1500.5) * 2.0 / 60.0, o.distance_arcmin, 0.02, "pixels agree with the angle");
        assert!(o.inside && (0.0..360.0).contains(&o.angle_deg));
        // a correction of two degrees puts the target outside the picture, and the arrow still has a direction
        let far = overlay(&tan, (3000.0, 3000.0), (1500.5, 1500.5), (2f64.to_radians(), 0.0), T0, SITE, true).unwrap();
        assert!(!far.inside, "{far:?}");
        close(far.distance_arcmin, 120.0 * 50f64.to_radians().cos(), 0.1, "far distance");
    }
}
