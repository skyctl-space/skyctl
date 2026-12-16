//! The apparent place of date of a star or deep-sky object: J2000 right ascension and declination to the true equator and equinox of date.
//!
//! What is in: the frame bias and the precession of IAU 2006 (Fukushima-Williams angles), the nutation of IAU 1980 (63 terms, `nutation`), the light
//! deflection by the Sun (0.5 arcsecond at 1 degree from the Sun, 4 milliarcseconds at 90 degrees) and the annual aberration (the Earth's velocity
//! from the VSOP87 series of `skyctl-tracking`, in the relativistic form).
//!
//! What is left out, and how large it is:
//! - **Light deflection by the planets and the Moon**: under a milliarcsecond except for a ray grazing Jupiter.
//! - **Proper motion and parallax**: none for deep-sky objects; the fastest stars move under 10 arcseconds a year (the pack may carry them later).
//! - **The Sun's own motion round the barycentre** in the aberration (the Earth's heliocentric velocity is used): up to 11 milliarcseconds.
//! - **The 1980 theory against 2000A**: up to about 30 milliarcseconds.
//! - **Diurnal aberration** (0.32 arcsecond at the equator) and **refraction**: not applied; altitudes are geometric.
//!
//! The reference test (`tests/accuracy.rs`) measures the residual.

use crate::nutation::{mean_obliquity_arcsec, nutation};
use crate::time::{centuries_tt, jd_tt};

type Mat = [[f64; 3]; 3];

const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;
/// The speed of light in astronomical units a day.
const C_AU_DAY: f64 = 173.144_632_684_669_3;
/// Twice the Sun's gravitational radius over the astronomical unit (the small term of the aberration in SOFA's formulation).
const SRS: f64 = 1.974_125_743_36e-8;

fn rx(phi: f64, r: &Mat) -> Mat {
    let (s, c) = phi.sin_cos();
    let m = [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]];
    mul(&m, r)
}

fn rz(psi: f64, r: &Mat) -> Mat {
    let (s, c) = psi.sin_cos();
    let m = [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]];
    mul(&m, r)
}

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

fn poly5(t: f64, c: [f64; 6]) -> f64 {
    c[0] + t * (c[1] + t * (c[2] + t * (c[3] + t * (c[4] + t * c[5]))))
}

/// The state of the sky at one instant that every object shares: build it once, then place as many objects as you like.
#[derive(Copy, Clone, Debug)]
pub struct Epoch {
    unix: f64,
    /// Rotation from the mean equator and equinox of J2000 (GCRS) to the true equator and equinox of date.
    bpn: Mat,
    /// The Earth's velocity over the speed of light, in the J2000 equatorial frame.
    v: [f64; 3],
    bm1: f64,
    s_au: f64,
    /// The unit vector from the Sun to the Earth (J2000 equatorial), for the light deflection.
    e_sun: [f64; 3],
}

impl Epoch {
    pub fn new(unix: f64) -> Epoch {
        let t = centuries_tt(unix);
        let n = nutation(t);
        // IAU 2006 precession, Fukushima-Williams angles (arcseconds), with the frame bias in the constants
        let gamb = poly5(
            t,
            [
                -0.052928,
                10.556378,
                0.4932044,
                -0.00031238,
                -2.788e-6,
                2.60e-8,
            ],
        ) * ARCSEC;
        let phib = poly5(
            t,
            [
                84381.412819,
                -46.811016,
                0.0511268,
                0.00053289,
                -4.40e-7,
                -1.76e-8,
            ],
        ) * ARCSEC;
        let psib = poly5(
            t,
            [
                -0.041775,
                5038.481484,
                1.5584175,
                -0.00018522,
                -2.6452e-5,
                -1.48e-8,
            ],
        ) * ARCSEC;
        let eps_a = mean_obliquity_arcsec(t);
        let psi = psib + n.dpsi_arcsec * ARCSEC;
        let eps = (eps_a + n.deps_arcsec) * ARCSEC;
        let mut r: Mat = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        r = rz(gamb, &r);
        r = rx(phib, &r);
        r = rz(-psi, &r);
        r = rx(-eps, &r);
        // the Earth's velocity: VSOP87 gives it in the dynamical ecliptic of J2000; turn it to the equator by the obliquity of J2000
        let (p, ev) = skyctl_tracking::ephemeris::earth_heliocentric(jd_tt(unix));
        let e0 = 84381.406 * ARCSEC;
        let (se, ce) = e0.sin_cos();
        let v = [
            ev[0] / C_AU_DAY,
            (ev[1] * ce - ev[2] * se) / C_AU_DAY,
            (ev[1] * se + ev[2] * ce) / C_AU_DAY,
        ];
        let bm1 = (1.0 - v.iter().map(|x| x * x).sum::<f64>()).sqrt();
        let s_au = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        let e_sun = [
            p[0] / s_au,
            (p[1] * ce - p[2] * se) / s_au,
            (p[1] * se + p[2] * ce) / s_au,
        ];
        Epoch {
            unix,
            bpn: r,
            v,
            bm1,
            s_au,
            e_sun,
        }
    }

    /// The Unix time this epoch was built for.
    pub fn unix(&self) -> f64 {
        self.unix
    }

    /// J2000 right ascension (hours) and declination (degrees) to the apparent place of date, true equator and equinox: (hours 0 to 24, degrees).
    pub fn apparent(&self, ra_j2000_hours: f64, dec_j2000_deg: f64) -> (f64, f64) {
        let (ra, dec) = (
            (ra_j2000_hours * 15.0).to_radians(),
            dec_j2000_deg.to_radians(),
        );
        let p = [dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin()];
        // light deflection by the Sun (the other bodies bend the light by under a milliarcsecond): 4 mas at 90 degrees, 0.5 arcsecond at 1 degree
        let e = self.e_sun;
        let qpe: f64 = (0..3).map(|i| p[i] * (p[i] + e[i])).sum();
        let w = SRS / self.s_au / qpe.max(1e-6);
        let eq = [
            e[1] * p[2] - e[2] * p[1],
            e[2] * p[0] - e[0] * p[2],
            e[0] * p[1] - e[1] * p[0],
        ]; // e x p
        let peq = [
            p[1] * eq[2] - p[2] * eq[1],
            p[2] * eq[0] - p[0] * eq[2],
            p[0] * eq[1] - p[1] * eq[0],
        ]; // p x (e x p)
        let p = [p[0] + w * peq[0], p[1] + w * peq[1], p[2] + w * peq[2]];
        // aberration, the form of the IAU's SOFA library (the relativistic formula of Klioner)
        let pdv: f64 = (0..3).map(|i| p[i] * self.v[i]).sum();
        let w1 = 1.0 + pdv / (1.0 + self.bm1);
        let w2 = SRS / self.s_au;
        let a: Vec<f64> = (0..3)
            .map(|i| p[i] * self.bm1 + w1 * self.v[i] + w2 * (self.v[i] - pdv * p[i]))
            .collect();
        let norm = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let a = [a[0] / norm, a[1] / norm, a[2] / norm];
        let q = [0, 1, 2]
            .map(|i| self.bpn[i][0] * a[0] + self.bpn[i][1] * a[1] + self.bpn[i][2] * a[2]);
        let ra = q[1].atan2(q[0]).to_degrees().rem_euclid(360.0) / 15.0;
        (ra, q[2].clamp(-1.0, 1.0).asin().to_degrees())
    }
}

/// The apparent place of date (RA in hours, Dec in degrees, true equator and equinox) of a J2000 position at `unix`. For many objects build an
/// [`Epoch`] once and call [`Epoch::apparent`].
pub fn apparent_place(ra_j2000_hours: f64, dec_j2000_deg: f64, unix: f64) -> (f64, f64) {
    Epoch::new(unix).apparent(ra_j2000_hours, dec_j2000_deg)
}
