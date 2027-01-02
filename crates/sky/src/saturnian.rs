//! Saturn's five brighter moons (Tethys, Dione, Rhea, Titan, Iapetus) beside its disc, for the live-picture overlay (design note
//! `docs/project/live-overlay-design-2026-12-31.md`, 2.3 and step 4 of 7.8), and the tilt and position angle of the rings.
//!
//! **Theory: not Meeus chapter 46.** The book's series are not at hand, so this is our own mean-element model, fitted to data and checked against it:
//! each moon is a Kepler orbit around Saturn's equator frame (IAU 2015 pole) with a mean motion, an eccentricity, and a node and a periapsis that precess
//! linearly, 9 numbers a moon. The numbers are a least-squares fit (`tools/fit_saturn_moons.py`) to the geometric positions of the JPL satellite ephemeris
//! sat441l as published by JPL Horizons, 2024 to 2036 daily (JPL Horizons, NASA/JPL, public domain). The ephemeris is not shipped and not read at run time;
//! only the fitted constants below are ours. See `NOTICE.md`.
//!
//! **Accuracy** (`tests/saturnian.rs`, against Horizons' offsets on the sky, 48 instants 2026 to 2033): see the test's printout; inside the fit window the
//! worst error is 0.02 Saturn radii for Tethys, Dione, Rhea and Titan and 0.15 for Iapetus (its orbit is the most perturbed), a fraction of a pixel to a few
//! pixels on a planetary camera. The error grows only slowly outside it (0.05 and 0.21 Saturn radii at worst from 2020 to 2040): the route answers nothing for
//! Saturn outside [`VALID_FROM`] and [`VALID_TO`] (a chip says so) rather than a name in the wrong place.
//!
//! **Geometry.** A moon's place at `t` is its orbit at `t` minus the light time from Saturn (the Earth sees it as it was), taken to the sky with Saturn's J2000
//! direction and distance from the Go to model (`skyctl_tracking::bodies`, a few arcminutes: that moves an offset by under 0.001 radius), then to the
//! apparent place of date by the same code as every catalogue object (`apparent.rs`), so that "east" and "north" are those of the picture's frame.
//! Offsets are in Saturn's EQUATORIAL radius (60,268 km), like the disc the tracker fits.
//!
//! Left out: the moons' eclipses by Saturn's shadow (rare away from the equinoxes), and their passage behind the rings, so a moon can be named "behind the
//! disc" or "in front" but not "behind the rings"; Mimas and Enceladus (too close to the rings for a planetary picture); Hyperion and Phoebe (too faint).

use crate::apparent::Epoch;
use crate::galilean::{position_angle_deg, Seen};
use crate::time::jd_tt;
use skyctl_tracking::bodies::{angular_radius_arcsec, equatorial, Body};

/// The moons in order from Saturn: their IAU names (proper names, the same in every language).
pub const NAMES: [&str; 5] = ["Tethys", "Dione", "Rhea", "Titan", "Iapetus"];

/// Saturn's equatorial radius, km.
pub const RADIUS_KM: f64 = 60268.0;
/// The outer edge of the A ring, in Saturn's equatorial radii (136,775 km).
pub const RING_OUTER_RADII: f64 = 2.27;
/// Saturn's polar radius over its equatorial radius (54,364 / 60,268).
pub const POLAR_RATIO: f64 = 0.90205;
/// The range the route trusts, Unix seconds: the fit window (2024 to 2036) and four years on each side, where the test measures Tethys, Dione, Rhea and
/// Titan within 0.05 Saturn radii and Iapetus within 0.25.
pub const VALID_FROM: f64 = 1_577_836_800.0; // 2020-01-01
pub const VALID_TO: f64 = 2_208_988_800.0; // 2040-01-01
const C_KM_S: f64 = 299_792.458;

/// a (km), e, inclination to Saturn's equator, node, node rate (rad/day), periapsis argument, its rate, mean anomaly at J2000, mean motion (rad/day).
/// Fitted, `tools/fit_saturn_moons.py`.
const ELEMENTS: [[f64; 9]; 5] = [
    [294673.11514430237, 2.4320462521543557e-05, 0.01905644654399003, 4.534251796713021, -0.0034530223050819758, -3.358447022471719, 0.0031968405544991843, -4.104625663189561, 3.32855946737841],
    [377415.1552147527, 0.002198085172123784, 0.0005011830226920162, -13.259579805469205, -0.001518890260662736, -2.0517371904730854, 0.0030084043130857987, 18.400040045203404, 2.2942280152326937],
    [527067.6738525211, 0.00106187929694641, 0.005383739993916057, 0.3258509213562303, -0.0005274990559796024, 2.6204551453933074, 0.0006014419377826386, -2.0357721092171226, 1.3907797517581963],
    [1221865.0939252651, 0.02867529340251463, 0.007463165457863457, -2.034567892183373, 1.3071240746583848e-05, 11.890191802927356, 1.060214962359059e-05, -9.723587035645252, 0.39401889598682427],
    [3560855.2192324293, 0.028459316181597527, 0.27740606068408874, 4.41684027171598, 9.96267298868861e-08, -0.21483953188580474, 5.37631248910716e-06, -2.629750684797427, 0.07919643112043283],
];

/// Saturn's north pole (IAU Working Group on Cartographic Coordinates and Rotational Elements, 2015), J2000, degrees, at `t` Julian centuries from J2000.
pub fn pole_j2000(t: f64) -> (f64, f64) {
    (40.589 - 0.036 * t, 83.537 - 0.004 * t)
}

fn kepler(m: f64, e: f64) -> f64 {
    let m = m.rem_euclid(std::f64::consts::TAU);
    let mut ea = m + e * m.sin();
    for _ in 0..8 {
        ea -= (ea - e * ea.sin() - m) / (1.0 - e * ea.cos());
    }
    ea
}

/// A moon's vector from Saturn in Saturn's equator frame (x toward the node of the equator on the ICRF equator, z the pole), km, `d` days from J2000.
fn orbit(el: &[f64; 9], d: f64) -> [f64; 3] {
    let [a, e, inc, node0, nodedot, w0, wdot, m0, n] = *el;
    let (node, w) = (node0 + nodedot * d, w0 + wdot * d);
    let ea = kepler(m0 + n * d, e);
    let (xo, yo) = (a * (ea.cos() - e), a * (1.0 - e * e).sqrt() * ea.sin());
    let (cw, sw, cn, sn, ci, si) = (w.cos(), w.sin(), node.cos(), node.sin(), inc.cos(), inc.sin());
    [(cn * cw - sn * sw * ci) * xo + (-cn * sw - sn * cw * ci) * yo, (sn * cw + cn * sw * ci) * xo + (-sn * sw + cn * cw * ci) * yo, sw * si * xo + cw * si * yo]
}

/// The equator frame's axes in J2000 equatorial coordinates (x, y, z), for the pole at `t` centuries.
fn axes(t: f64) -> [[f64; 3]; 3] {
    let (a0, d0) = (pole_j2000(t).0.to_radians(), pole_j2000(t).1.to_radians());
    let z = [d0.cos() * a0.cos(), d0.cos() * a0.sin(), d0.sin()];
    let x = [-a0.sin(), a0.cos(), 0.0];
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    [x, y, z]
}

/// One moon beside Saturn, in Saturn's equatorial radii.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Moon {
    /// East and north on the sky (of date).
    pub east: f64,
    pub north: f64,
    /// Toward the viewer: positive is nearer the Earth than Saturn's centre.
    pub depth: f64,
}

/// Saturn and its moons at one instant.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Saturnian {
    pub moons: [Moon; 5],
    /// Position angle of Saturn's north pole on the sky (north through east), degrees: the rings' axis.
    pub pole_pa_deg: f64,
    /// The Earth's height over the rings' plane (the tilt of the rings toward us), degrees, positive when the north face is seen.
    pub ring_b_deg: f64,
}

/// The J2000 (RA hours, Dec degrees) whose apparent place of date is the given one (two corrections of a nearly rigid rotation).
fn to_j2000(ep: &Epoch, ra_h: f64, dec: f64) -> (f64, f64) {
    let (mut a, mut d) = (ra_h, dec);
    for _ in 0..3 {
        let (ra, de) = ep.apparent(a, d);
        a += (ra_h - ra + 12.0).rem_euclid(24.0) - 12.0;
        d += dec - de;
    }
    (a, d)
}

/// Saturn and its moons at a Unix time (UTC).
pub fn positions(unix: f64) -> Saturnian {
    let ep = Epoch::new(unix);
    let (ra_date, dec_date) = equatorial(Body::Saturn, unix, 0.0, 0.0);
    let (ra0, dec0) = to_j2000(&ep, ra_date, dec_date);
    let dist_km = RADIUS_KM / (angular_radius_arcsec(Body::Saturn, unix) / 3600.0).to_radians().tan();
    let (ra_r, dec_r) = ((ra0 * 15.0).to_radians(), dec0.to_radians());
    let u = [dec_r.cos() * ra_r.cos(), dec_r.cos() * ra_r.sin(), dec_r.sin()]; // Earth to Saturn
    let tau_days = dist_km / C_KM_S / 86400.0;
    let d = jd_tt(unix) - 2451545.0 - tau_days;
    let t = (jd_tt(unix) - 2451545.0) / 36525.0;
    let ax = axes(t);
    let (sat_ra, sat_dec) = ep.apparent(ra0, dec0);
    let (sra, sde) = ((sat_ra * 15.0).to_radians(), sat_dec.to_radians());
    let moons = std::array::from_fn(|i| {
        let v = orbit(&ELEMENTS[i], d);
        let r: [f64; 3] = std::array::from_fn(|k| v[0] * ax[0][k] + v[1] * ax[1][k] + v[2] * ax[2][k]);
        let p: [f64; 3] = std::array::from_fn(|k| u[k] * dist_km + r[k]);
        let n = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        let (pra, pdec) = (p[1].atan2(p[0]).to_degrees().rem_euclid(360.0) / 15.0, (p[2] / n).asin().to_degrees());
        let (mra, mde) = ep.apparent(pra, pdec);
        let (mra, mde) = ((mra * 15.0).to_radians(), mde.to_radians());
        // gnomonic offsets about Saturn's apparent place
        let da = mra - sra;
        let c = sde.sin() * mde.sin() + sde.cos() * mde.cos() * da.cos();
        let xi = mde.cos() * da.sin() / c;
        let eta = (sde.cos() * mde.sin() - sde.sin() * mde.cos() * da.cos()) / c;
        let scale = dist_km / RADIUS_KM;
        let depth = -(r[0] * u[0] + r[1] * u[1] + r[2] * u[2]) / RADIUS_KM;
        Moon { east: xi * scale, north: eta * scale, depth }
    });
    let (pa0, pd0) = pole_j2000(t);
    let (pa_h, pd) = ep.apparent(pa0 / 15.0, pd0);
    let pole_pa_deg = position_angle_deg(sat_ra * 15.0, sat_dec, pa_h * 15.0, pd);
    let sin_b = -(u[0] * ax[2][0] + u[1] * ax[2][1] + u[2] * ax[2][2]);
    Saturnian { moons, pole_pa_deg, ring_b_deg: sin_b.clamp(-1.0, 1.0).asin().to_degrees() }
}

/// What the Earth sees of moon `i`: beside the disc (`Clear`), in front of it (`Transit`) or hidden by it (`Behind`).
pub fn seen(s: &Saturnian, i: usize) -> Seen {
    let m = s.moons[i];
    let (sp, cp) = (s.pole_pa_deg.to_radians().sin(), s.pole_pa_deg.to_radians().cos());
    let (x, y) = (m.east * cp - m.north * sp, m.east * sp + m.north * cp); // along the equator, along the projected axis
    if x * x + (y / POLAR_RATIO).powi(2) < 1.0 {
        if m.depth > 0.0 { Seen::Transit } else { Seen::Behind }
    } else {
        Seen::Clear
    }
}

/// Whether the model is good for this instant (the fit window plus the margin the test measured).
pub fn in_range(unix: f64) -> bool {
    (VALID_FROM..=VALID_TO).contains(&unix)
}
