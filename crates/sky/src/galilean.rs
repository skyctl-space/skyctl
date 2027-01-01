//! Jupiter's four Galilean moons for the live-picture overlay (SPIKE, design note `docs/project/live-overlay-design-2026-12-31.md`): where each is
//! beside Jupiter's disc as seen from the Earth, whether it is in front of the disc (a transit), behind it, or in Jupiter's shadow, and where its own
//! shadow falls on the disc.
//!
//! **Theory.** Meeus, "Astronomical Algorithms" (2nd ed.), chapter 44, the "low-accuracy method": mean longitudes of the moons with the main
//! perturbations, Jupiter's and the Earth's positions from short series, light time, and the Earth's jovicentric declination `DE`. Written from the
//! published formulas, not from anyone's program. The same series seen from the Sun (no phase angle `psi`, the Sun's declination `DS`, the light time
//! Sun-Jupiter) gives where the Sun sees each moon: its shadow on the disc, and its eclipse in Jupiter's shadow.
//!
//! **Accuracy** (`tests/galilean.rs`, against JPL Horizons' satellite offsets, 2026 to 2028, 40 cases): Io 0.014, Europa 0.08, Ganymede 0.06, Callisto
//! 0.14 Jupiter radii at worst, i.e. 0.3 to 3 arcseconds at opposition: a label is placed within a pixel or two on a planetary camera
//! (0.1 to 0.3 arcsecond a pixel), a transit's start within about 1 minute (Io), 6 to 7 (Europa, Ganymede), 20 (Callisto). Good enough to NAME what is on the
//! picture, never to measure it. A better theory (Lieske's E5, Meeus 44's second method, or the IMCCE's L1/L2) can replace `positions` behind the
//! same types if the owner wants transit times to the minute.
//!
//! **Frame.** `x` along Jupiter's equator, positive to the WEST (Meeus' convention), `y` along the projected rotation axis, positive to Jupiter's north,
//! `z` toward the viewer, all in Jupiter's EQUATORIAL radius (71,492 km). To turn `x`, `y` into a direction on the sky, use `sky_offset` with the
//! position angle of Jupiter's north pole (`pole_pa_deg`).

use crate::time::jd_tt;
use skyctl_tracking::bodies::{equatorial, Body};

/// The moons in order from Jupiter: their IAU names (proper names, the same in every language).
pub const NAMES: [&str; 4] = ["Io", "Europa", "Ganymede", "Callisto"];

/// Jupiter's polar radius over its equatorial radius (66,854 / 71,492 km).
pub const POLAR_RATIO: f64 = 0.93513;

/// One moon, in Jupiter equatorial radii (see the module's frame).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Moon {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// The four moons as seen from the Earth and from the Sun at one instant.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Galilean {
    pub earth: [Moon; 4],
    pub sun: [Moon; 4],
    /// The phase angle: Sun-Jupiter-Earth, degrees, signed (Meeus' `psi`): 0 at opposition and conjunction, at most about 11.
    pub psi_deg: f64,
    /// The Earth's and the Sun's jovicentric declinations, degrees.
    pub de_deg: f64,
    pub ds_deg: f64,
}

fn sind(d: f64) -> f64 {
    d.to_radians().sin()
}
fn cosd(d: f64) -> f64 {
    d.to_radians().cos()
}

/// Where the four moons are at a Unix time (UTC).
pub fn positions(unix: f64) -> Galilean {
    let d = jd_tt(unix) - 2451545.0;
    let v = 172.74 + 0.00111588 * d;
    let m = 357.529 + 0.9856003 * d;
    let n = 20.020 + 0.0830853 * d + 0.329 * sind(v);
    let j = 66.115 + 0.9025179 * d - 0.329 * sind(v);
    let a = 1.915 * sind(m) + 0.020 * sind(2.0 * m);
    let b = 5.555 * sind(n) + 0.168 * sind(2.0 * n);
    let k = j + a - b;
    let r_earth = 1.00014 - 0.01671 * cosd(m) - 0.00014 * cosd(2.0 * m);
    let r = 5.20872 - 0.25208 * cosd(n) - 0.00611 * cosd(2.0 * n);
    let delta = (r * r + r_earth * r_earth - 2.0 * r * r_earth * cosd(k)).sqrt();
    let psi = (r_earth / delta * sind(k)).asin().to_degrees();
    let lambda = 34.35 + 0.083091 * d + 0.329 * sind(v) + b;
    let ds = 3.12 * sind(lambda + 42.8);
    let de = ds - 2.22 * sind(psi) * cosd(lambda + 22.0) - 1.30 * (r - delta) / delta * sind(lambda - 100.5);
    // light time in days: 173 AU a day; from Jupiter to the Earth for the Earth's view, to the Sun for the Sun's
    let view = |light_au: f64, turn: f64, dec: f64| -> [Moon; 4] {
        let dd = d - light_au / 173.0;
        let mut u = [
            163.8069 + 203.4058646 * dd + turn - b,
            358.4140 + 101.2916335 * dd + turn - b,
            5.7176 + 50.2345180 * dd + turn - b,
            224.8092 + 21.4879800 * dd + turn - b,
        ];
        let g = 331.18 + 50.310482 * dd;
        let h = 87.45 + 21.569231 * dd;
        let (u12, u23) = (u[0] - u[1], u[1] - u[2]);
        let rr = [5.9057 - 0.0244 * cosd(2.0 * u12), 9.3966 - 0.0882 * cosd(2.0 * u23), 14.9883 - 0.0216 * cosd(g), 26.3627 - 0.1939 * cosd(h)];
        u[0] += 0.473 * sind(2.0 * u12);
        u[1] += 1.065 * sind(2.0 * u23);
        u[2] += 0.165 * sind(g);
        u[3] += 0.843 * sind(h);
        std::array::from_fn(|i| Moon { x: rr[i] * sind(u[i]), y: -rr[i] * cosd(u[i]) * sind(dec), z: rr[i] * cosd(u[i]) })
    };
    Galilean { earth: view(delta, psi, de), sun: view(r, 0.0, ds), psi_deg: psi, de_deg: de, ds_deg: ds }
}

/// What the Earth sees of one moon.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Beside the disc, lit.
    Clear,
    /// In front of the disc.
    Transit,
    /// Behind the disc (an occultation): not visible.
    Behind,
    /// In Jupiter's shadow (an eclipse): not visible, even though it may be beside the disc.
    Eclipsed,
}

impl Seen {
    pub fn word(self) -> &'static str {
        match self {
            Seen::Clear => "clear",
            Seen::Transit => "transit",
            Seen::Behind => "behind",
            Seen::Eclipsed => "eclipsed",
        }
    }
}

fn on_disc(x: f64, y: f64) -> bool {
    x * x + (y / POLAR_RATIO).powi(2) < 1.0
}

/// What the Earth sees of moon `i` (0 Io to 3 Callisto), and where its shadow falls on the disc as seen from the Earth (`x`, `y` as the moons), when it
/// falls on the side the Earth sees. The shadow is the umbra's centre: the Sun's view of the moon, taken onto the sphere and turned by the phase angle
/// (the flattening is applied to the test of being on the disc, not to the depth: an error under 0.03 radius near the limb).
pub fn seen(g: &Galilean, i: usize) -> (Seen, Option<(f64, f64)>) {
    let (e, s) = (g.earth[i], g.sun[i]);
    let state = if on_disc(s.x, s.y) && s.z < 0.0 {
        Seen::Eclipsed
    } else if on_disc(e.x, e.y) {
        if e.z > 0.0 { Seen::Transit } else { Seen::Behind }
    } else {
        Seen::Clear
    };
    let shadow = (on_disc(s.x, s.y) && s.z > 0.0)
        .then(|| {
            let depth = (1.0 - s.x * s.x - s.y * s.y).max(0.0).sqrt();
            let (sp, cp) = (g.psi_deg.to_radians().sin(), g.psi_deg.to_radians().cos());
            let (x, z) = (s.x * cp + depth * sp, depth * cp - s.x * sp);
            (z > 0.0).then_some((x, s.y))
        })
        .flatten();
    (state, shadow)
}

/// Jupiter's north pole (IAU Working Group on Cartographic Coordinates, 2015), J2000, degrees, at `t` Julian centuries (TT) from J2000.
fn pole_j2000(t: f64) -> (f64, f64) {
    (268.056595 - 0.006499 * t, 64.495303 + 0.002413 * t)
}

/// Position angle of Jupiter's north pole on the sky (from north through east, degrees, of date): the angle by which `sky_offset` turns the moons.
/// Jupiter's place is the Go to model's (`bodies`, a few arcminutes), which moves this angle by under 0.1 degree; the pole is taken to the equator of
/// date by the same apparent-place code as every catalogue object.
pub fn pole_pa_deg(unix: f64) -> f64 {
    let t = (jd_tt(unix) - 2451545.0) / 36525.0;
    let (a0, d0) = pole_j2000(t);
    let (pa_h, pd) = crate::apparent::apparent_place(a0 / 15.0, d0, unix);
    let (ja_h, jd) = equatorial(Body::Jupiter, unix, 0.0, 0.0);
    position_angle_deg(ja_h * 15.0, jd, pa_h * 15.0, pd)
}

/// Position angle (degrees, 0 to 360, north through east) of point 2 seen from point 1, both RA/Dec in degrees.
pub fn position_angle_deg(ra1: f64, dec1: f64, ra2: f64, dec2: f64) -> f64 {
    let da = (ra2 - ra1).to_radians();
    let (d1, d2) = (dec1.to_radians(), dec2.to_radians());
    (d2.cos() * da.sin()).atan2(d2.sin() * d1.cos() - d2.cos() * d1.sin() * da.cos()).to_degrees().rem_euclid(360.0)
}

/// A moon's `x` (west positive), `y` (Jupiter's north) turned onto the sky: `(east, north)` in the same unit, for the pole's position angle `pole_pa`.
pub fn sky_offset(x: f64, y: f64, pole_pa: f64) -> (f64, f64) {
    let (s, c) = (pole_pa.to_radians().sin(), pole_pa.to_radians().cos());
    (-x * c + y * s, x * s + y * c)
}
