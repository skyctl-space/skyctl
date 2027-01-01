//! Mars' face toward the Earth now, for the live-picture overlay (design note `docs/project/live-overlay-design-2026-12-31.md`, 2.3 and step 5 of 7.8): the
//! central meridian (the longitude in the middle of the disc), the tilt of the pole toward or away from us, the position angle of the axis on the sky and
//! how much of the disc is lit.
//!
//! **Theory.** The rotation of Mars from the report of the IAU Working Group on Cartographic Coordinates and Rotational Elements, 2009 edition (Archinal et
//! al., Celestial Mechanics and Dynamical Astronomy 109, 101, 2011; the set JPL Horizons uses for Mars: the 2015 set moves the pole by 1.5 degrees and the
//! test below prefers the 2009 one), the pole and the prime meridian without the small periodic terms: the same kind of element as Jupiter's and Saturn's poles
//! in this crate, in place of Meeus chapter 42 (the book is not at hand). The sub-Earth point is taken from the direction to Mars with the light time of the Mars-Earth distance; the phase angle from the
//! triangle Sun, Earth, Mars with the distance to Mars from its apparent radius and the Earth-Sun distance from the first-order orbit of `skyctl_tracking::solar`.
//! The planets' places are the Go to model's (`bodies`, a few arcminutes), which moves nothing here by more than 0.1 degree.
//!
//! **Accuracy** (`tests/mars.rs`, against JPL Horizons' sub-observer longitude and latitude, north-pole angle, illuminated fraction, 60 instants 2024 to
//! 2035): see the test's printout. Good enough to say which side of Mars is toward the camera to a few degrees, never to measure it.
//!
//! Longitudes are the planetographic WEST ones a Mars observer uses (the value the classical charts call the central meridian, omega); the latitude is
//! the geometric one (the globe's oblateness, 0.6 percent, moves it by under 0.3 degree).

use crate::apparent::Epoch;
use crate::galilean::position_angle_deg;
use crate::time::jd_tt;
use skyctl_tracking::bodies::{angular_radius_arcsec, equatorial, Body};
use skyctl_tracking::solar::{angular_radius_arcsec as sun_radius_arcsec, angular_separation_deg, sun_equatorial};

/// Mars' equatorial radius, km (the IAU value).
pub const RADIUS_KM: f64 = 3396.19;
const AU_KM: f64 = 149_597_870.7;
const C_KM_S: f64 = 299_792.458;

/// Mars' north pole (IAU 2009), J2000, degrees, at `t` Julian centuries from J2000.
pub fn pole_j2000(t: f64) -> (f64, f64) {
    (317.68143 - 0.1061 * t, 52.88650 - 0.0609 * t)
}

/// The prime meridian's angle `W` (IAU 2009), degrees, `d` days from J2000.
fn prime_meridian_deg(d: f64) -> f64 {
    (176.630 + 350.89198226 * d).rem_euclid(360.0)
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Mars {
    /// The longitude in the middle of the disc (planetographic, west positive), degrees 0 to 360.
    pub cm_west_deg: f64,
    /// The latitude in the middle of the disc: how far Mars' north pole is tipped toward the Earth (negative: away), degrees.
    pub tilt_deg: f64,
    /// Position angle of the north pole on the sky (north through east), degrees.
    pub pole_pa_deg: f64,
    /// The Sun-Mars-Earth angle, degrees, and the lit fraction of the disc, 0 to 1.
    pub phase_deg: f64,
    pub illuminated: f64,
}

/// Mars at a Unix time (UTC).
pub fn now(unix: f64) -> Mars {
    let ep = Epoch::new(unix);
    let (ra_date, dec_date) = equatorial(Body::Mars, unix, 0.0, 0.0);
    // the J2000 direction whose apparent place of date is Mars' (a nearly rigid rotation: two corrections)
    let (mut a, mut d) = (ra_date, dec_date);
    for _ in 0..3 {
        let (ra, de) = ep.apparent(a, d);
        a += (ra_date - ra + 12.0).rem_euclid(24.0) - 12.0;
        d += dec_date - de;
    }
    let (ra_r, dec_r) = ((a * 15.0).to_radians(), d.to_radians());
    let u = [dec_r.cos() * ra_r.cos(), dec_r.cos() * ra_r.sin(), dec_r.sin()]; // Earth to Mars
    let dist_km = RADIUS_KM / (angular_radius_arcsec(Body::Mars, unix) / 3600.0).to_radians().tan();
    let t = (jd_tt(unix) - 2451545.0) / 36525.0;
    let dd = jd_tt(unix) - 2451545.0 - dist_km / C_KM_S / 86400.0;
    let (a0, d0) = pole_j2000(t);
    let (a0, d0) = (a0.to_radians(), d0.to_radians());
    let z = [d0.cos() * a0.cos(), d0.cos() * a0.sin(), d0.sin()];
    let xn = [-a0.sin(), a0.cos(), 0.0];
    let yn = [z[1] * xn[2] - z[2] * xn[1], z[2] * xn[0] - z[0] * xn[2], z[0] * xn[1] - z[1] * xn[0]];
    let e = [-u[0], -u[1], -u[2]]; // Mars to Earth
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let (ex, ey, ez) = (dot(e, xn), dot(e, yn), dot(e, z));
    let w = prime_meridian_deg(dd).to_radians();
    let (bx, by) = (w.cos() * ex + w.sin() * ey, -w.sin() * ex + w.cos() * ey);
    let lon_east = by.atan2(bx).to_degrees();
    // the pole's position angle about Mars' apparent place
    let (pa_h, pd) = ep.apparent(pole_j2000(t).0 / 15.0, pole_j2000(t).1);
    let pole_pa_deg = position_angle_deg(ra_date * 15.0, dec_date, pa_h * 15.0, pd);
    // the phase: the triangle Sun, Earth, Mars
    let (sra, sdec) = sun_equatorial(unix);
    let elong = angular_separation_deg(sra, sdec, ra_date, dec_date).to_radians();
    let doy = ((unix / 86400.0).rem_euclid(365.2422) + 1.0).floor() as u32;
    let r_e = 959.63 / sun_radius_arcsec(doy);
    let delta = dist_km / AU_KM;
    let r = (delta * delta + r_e * r_e - 2.0 * delta * r_e * elong.cos()).sqrt();
    let cos_i = ((r * r + delta * delta - r_e * r_e) / (2.0 * r * delta)).clamp(-1.0, 1.0);
    Mars { cm_west_deg: (-lon_east).rem_euclid(360.0), tilt_deg: ez.clamp(-1.0, 1.0).asin().to_degrees(), pole_pa_deg, phase_deg: cos_i.acos().to_degrees(), illuminated: (1.0 + cos_i) / 2.0 }
}
