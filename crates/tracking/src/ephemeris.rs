//! The Sun and the Moon to a fraction of an arcsecond: VSOP87 (Bretagnon and Francou 1988) for the Earth and ELP2000-82B (Chapront-Touze and Chapront
//! 1983, 1988) for the Moon, both truncated, then the apparent place for an observer: light time, aberration, precession, nutation, parallax.
//!
//! Where the numbers come from, the licence and the error budget are in `crates/tracking/data/README.md`; the two data files are rebuilt from the authors'
//! full series by `scripts/gen-ephemeris-data.py`. The code here is written from the published formulas (the authors' notices, Meeus' "Astronomical
//! Algorithms" chapters 21, 22, 11 and 12), not from anyone's program.
//!
//! What this is for: contact times of an eclipse to a second or so (the Moon moves about 0.55 arcsecond a second against the Sun), and a Sun and Moon
//! the guider, the mask and the pointing can trust to a fraction of an arcsecond. Time is TT = UTC + 32.184 s + (TAI - UTC); the observer's sidereal
//! angle takes UT1 = UTC (the error is at most 0.9 s of rotation, 0.2 arcsecond of parallax at the Moon).

use std::sync::OnceLock;

const AU_KM: f64 = 149_597_870.7;
const C_KM_S: f64 = 299_792.458;
const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;
const TAU: f64 = std::f64::consts::TAU;

type Vec3 = [f64; 3];

/// A rotation (row-major) applied to a vector.
type Mat = [[f64; 3]; 3];

fn mul_mat(a: &Mat, b: &Mat) -> Mat {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 { for j in 0..3 { r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum(); } }
    r
}

fn apply(m: &Mat, v: Vec3) -> Vec3 {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// Rotation of the coordinate axes about x by `a` (a vector's components in the turned axes).
fn rot_x(a: f64) -> Mat { let (s, c) = a.sin_cos(); [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]] }
fn rot_y(a: f64) -> Mat { let (s, c) = a.sin_cos(); [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]] }
fn rot_z(a: f64) -> Mat { let (s, c) = a.sin_cos(); [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]] }

fn norm(v: Vec3) -> f64 { (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() }

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The series

struct Vsop {
    /// Per coordinate (X, Y, Z of the Earth, heliocentric, ecliptic and equinox J2000, AU): (power of T, A, B, C), the term A T^p cos(B + C T), T in Julian millennia.
    xyz: [Vec<(i32, f64, f64, f64)>; 3],
}

struct LinTerm { amp: f64, tpow: i32, phase: f64, m: [i8; 13] }

struct Elp {
    /// Main problem per coordinate (longitude, latitude, distance): amplitude (arcsecond, arcsecond, km) and the multipliers of D, l', l, F.
    main: [Vec<(f64, [i8; 4])>; 3],
    /// The other series, with arguments linear in T.
    lin: [Vec<LinTerm>; 3],
}

fn vsop() -> &'static Vsop {
    static V: OnceLock<Vsop> = OnceLock::new();
    V.get_or_init(|| {
        let mut xyz: [Vec<(i32, f64, f64, f64)>; 3] = [vec![], vec![], vec![]];
        for line in include_str!("../data/vsop87a_earth.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let t: Vec<&str> = line.split_whitespace().collect();
            let var: usize = t[0].parse().expect("vsop variable");
            xyz[var - 1].push((t[1].parse().expect("power"), t[2].parse().expect("a"), t[3].parse().expect("b"), t[4].parse().expect("c")));
        }
        Vsop { xyz }
    })
}

fn elp() -> &'static Elp {
    static E: OnceLock<Elp> = OnceLock::new();
    E.get_or_init(|| {
        let mut e = Elp { main: [vec![], vec![], vec![]], lin: [vec![], vec![], vec![]] };
        for line in include_str!("../data/elp2000_82b.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let t: Vec<&str> = line.split_whitespace().collect();
            let coord: usize = t[1].parse().expect("coordinate");
            if t[0] == "M" {
                let mut m = [0i8; 4];
                for (i, v) in t[3..7].iter().enumerate() { m[i] = v.parse().expect("multiplier"); }
                e.main[coord].push((t[2].parse().expect("amplitude"), m));
            } else {
                let mut m = [0i8; 13];
                for (i, v) in t[5..18].iter().enumerate() { m[i] = v.parse().expect("multiplier"); }
                e.lin[coord].push(LinTerm { tpow: t[2].parse().expect("power"), amp: t[3].parse().expect("amplitude"), phase: t[4].parse::<f64>().expect("phase").to_radians(), m });
            }
        }
        e
    })
}

/// The Earth's heliocentric position (AU) and velocity (AU per day), dynamical ecliptic and equinox J2000, at `jde` (TT as a Julian day).
pub fn earth_heliocentric(jde: f64) -> (Vec3, Vec3) {
    let tm = (jde - 2451545.0) / 365250.0;
    let (mut p, mut v) = ([0.0; 3], [0.0; 3]);
    for k in 0..3 {
        for &(pw, a, b, c) in &vsop().xyz[k] {
            let arg = b + c * tm;
            let tp = tm.powi(pw);
            p[k] += a * tp * arg.cos();
            // d/dT of A T^p cos(B + C T)
            let dtp = if pw == 0 { 0.0 } else { pw as f64 * tm.powi(pw - 1) };
            v[k] += a * (dtp * arg.cos() - tp * c * arg.sin());
        }
        v[k] /= 365250.0; // per millennium to per day
    }
    (p, v)
}

/// The Moon's geocentric position (km), dynamical ecliptic and equinox J2000, at `jde` (TT).
pub fn moon_geocentric_ecliptic_j2000(jde: f64) -> Vec3 {
    let t = (jde - 2451545.0) / 36525.0;
    let secs = |s: f64| s * ARCSEC;
    let deg = |d: f64, m: f64, s: f64| (d + m / 60.0 + s / 3600.0).to_radians();
    // Mean longitudes of the Moon, its perigee and node, the Earth-Moon barycentre, the perihelion (value, then the coefficient of T, T^2, T^3, T^4), in radians.
    let w1 = [deg(218.0, 18.0, 59.95571), secs(1732559343.73604), secs(-5.8883), secs(0.6604e-2), secs(-0.3169e-4)];
    let w2 = [deg(83.0, 21.0, 11.67475), secs(14643420.2632), secs(-38.2776), secs(-0.45047e-1), secs(0.21301e-3)];
    let w3 = [deg(125.0, 2.0, 40.39816), secs(-6967919.3622), secs(6.3622), secs(0.7625e-2), secs(-0.3586e-4)];
    let ea = [deg(100.0, 27.0, 59.22059), secs(129597742.2758), secs(-0.0202), secs(0.9e-5), secs(0.15e-6)];
    let pe = [deg(102.0, 56.0, 14.42753), secs(1161.2283), secs(0.5327), secs(-0.138e-3), 0.0];
    // Delaunay's arguments D, l', l, F as polynomials in T
    let mut del = [[0.0f64; 5]; 4];
    for k in 0..5 {
        del[0][k] = w1[k] - ea[k] + if k == 0 { std::f64::consts::PI } else { 0.0 };
        del[1][k] = ea[k] - pe[k];
        del[2][k] = w1[k] - w2[k];
        del[3][k] = w1[k] - w3[k];
    }
    let poly = |c: &[f64; 5]| c[0] + t * (c[1] + t * (c[2] + t * (c[3] + t * c[4])));
    let d4: [f64; 4] = [0, 1, 2, 3].map(|i| poly(&del[i]).rem_euclid(TAU));
    // the planetary mean longitudes (Mercury to Neptune; the third is the Earth's) and zeta, linear in T
    let pl_c = [deg(252.0, 15.0, 3.25986), deg(181.0, 58.0, 47.28305), ea[0], deg(355.0, 25.0, 59.78866), deg(34.0, 21.0, 5.34212), deg(50.0, 4.0, 38.89694), deg(314.0, 3.0, 18.01841), deg(304.0, 20.0, 55.19575)];
    let pl_r = [538101628.68898, 210664136.43355, 129597742.2758, 68905077.59284, 10925660.42861, 4399609.65932, 1542481.19393, 786550.32074];
    let mut a13 = [0.0f64; 13];
    for i in 0..4 { a13[i] = (del[i][0] + del[i][1] * t).rem_euclid(TAU); }
    for i in 0..8 { a13[4 + i] = (pl_c[i] + secs(pl_r[i]) * t).rem_euclid(TAU); }
    a13[12] = (w1[0] + (w1[1] + secs(5029.0966)) * t).rem_euclid(TAU);
    let e = elp();
    let mut s = [0.0f64; 3];
    for c in 0..3 {
        for &(x, m) in &e.main[c] {
            let y: f64 = (0..4).map(|i| m[i] as f64 * d4[i]).sum::<f64>() + if c == 2 { std::f64::consts::FRAC_PI_2 } else { 0.0 };
            s[c] += x * y.sin();
        }
        for term in &e.lin[c] {
            let y: f64 = term.phase + (0..13).filter(|&i| term.m[i] != 0).map(|i| term.m[i] as f64 * a13[i]).sum::<f64>();
            s[c] += term.amp * t.powi(term.tpow) * y.sin();
        }
    }
    // the series gives the longitude, latitude and distance referred to the mean ecliptic of date and the equinox J2000; the matrix turns them to the ecliptic J2000
    let lon = s[0] * ARCSEC + poly(&w1);
    let lat = s[1] * ARCSEC;
    let dist = s[2] * 384747.9806448954 / 384747.9806743165;
    let (x1, x2, x3) = (dist * lat.cos() * lon.cos(), dist * lat.cos() * lon.sin(), dist * lat.sin());
    let p = (0.10180391e-4 + t * (0.47020439e-6 + t * (-0.5417367e-9 + t * (-0.2507948e-11 + t * 0.463486e-14)))) * t;
    let q = (-0.113469002e-3 + t * (0.12372674e-6 + t * (0.1265417e-8 + t * (-0.1371808e-11 + t * -0.320334e-14)))) * t;
    let ra = 2.0 * (1.0 - p * p - q * q).sqrt();
    [(1.0 - 2.0 * p * p) * x1 + 2.0 * p * q * x2 + p * ra * x3, 2.0 * p * q * x1 + (1.0 - 2.0 * q * q) * x2 - q * ra * x3, -p * ra * x1 + q * ra * x2 + (1.0 - 2.0 * p * p - 2.0 * q * q) * x3]
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Time and frames

/// TAI minus UTC in seconds from 1972 (the leap seconds), as of the last one on 2016-12-31. No leap second has been announced since; the IERS plans to
/// stop adding them by 2035, so for the years ahead this is 37 s.
fn tai_minus_utc(jd_utc: f64) -> f64 {
    // (Julian day of the first instant, TAI - UTC from then on)
    const STEPS: [(f64, f64); 28] = [
        (2441317.5, 10.0), (2441499.5, 11.0), (2441683.5, 12.0), (2442048.5, 13.0), (2442413.5, 14.0), (2442778.5, 15.0), (2443144.5, 16.0), (2443509.5, 17.0),
        (2443874.5, 18.0), (2444239.5, 19.0), (2444786.5, 20.0), (2445151.5, 21.0), (2445516.5, 22.0), (2446247.5, 23.0), (2447161.5, 24.0), (2447892.5, 25.0),
        (2448257.5, 26.0), (2448804.5, 27.0), (2449169.5, 28.0), (2449534.5, 29.0), (2450083.5, 30.0), (2450630.5, 31.0), (2451179.5, 32.0), (2453736.5, 33.0),
        (2454832.5, 34.0), (2456109.5, 35.0), (2457204.5, 36.0), (2457754.5, 37.0),
    ];
    STEPS.iter().rev().find(|(jd, _)| jd_utc >= *jd).map_or(10.0, |s| s.1)
}

/// TT minus UTC in seconds at a Unix time (UTC, the leap seconds not counted as Unix does): 69.184 s since 2017. Before 1972 the leap seconds did not
/// exist; the value of 1972 is returned (the app does not forecast eclipses of the past).
pub fn tt_minus_utc(unix_secs: f64) -> f64 {
    32.184 + tai_minus_utc(unix_secs / 86400.0 + 2440587.5)
}

/// Mean obliquity of the ecliptic (radians), IAU 1976, at `t` Julian centuries from J2000.
fn mean_obliquity(t: f64) -> f64 {
    (84381.448 - 46.8150 * t - 0.00059 * t * t + 0.001813 * t * t * t) * ARCSEC
}

/// True obliquity of the ecliptic (radians) at `t` Julian centuries from J2000: the mean one plus the nutation in obliquity.
pub fn true_obliquity(t: f64) -> f64 {
    mean_obliquity(t) + nutation(t).1
}

/// Nutation in longitude and obliquity (radians): the four largest terms of the 1980 theory (Meeus 22), good to 0.5 arcsecond in longitude and 0.1 in
/// obliquity. It shifts the Sun and the Moon alike, so it cancels in their separation; it matters only for the absolute right ascension and declination.
fn nutation(t: f64) -> (f64, f64) {
    let om = (125.04452 - 1934.136261 * t).to_radians();
    let ls = (280.4665 + 36000.7698 * t).to_radians();
    let lm = (218.3165 + 481267.8813 * t).to_radians();
    let dpsi = -17.20 * om.sin() - 1.32 * (2.0 * ls).sin() - 0.23 * (2.0 * lm).sin() + 0.21 * (2.0 * om).sin();
    let deps = 9.20 * om.cos() + 0.57 * (2.0 * ls).cos() + 0.10 * (2.0 * lm).cos() - 0.09 * (2.0 * om).cos();
    (dpsi * ARCSEC, deps * ARCSEC)
}

/// The dynamical ecliptic J2000 of VSOP87A and ELP2000-82B to the equatorial frame of J2000 (the rotation VSOP87's own notice gives).
const ECLIPTIC_TO_EQUATORIAL_J2000: Mat = [
    [1.000000000000, 0.000000440360, -0.000000190919],
    [-0.000000479966, 0.917482137087, -0.397776982902],
    [0.000000000000, 0.397776982902, 0.917482137087],
];

/// The matrix from the mean equator and equinox of J2000 to the true equator and equinox of date (precession of IAU 1976, then nutation), with the
/// equation of the equinoxes (radians) for the sidereal angle.
fn j2000_to_true_of_date(t: f64) -> (Mat, f64) {
    let zeta = (2306.2181 * t + 0.30188 * t * t + 0.017998 * t * t * t) * ARCSEC;
    let z = (2306.2181 * t + 1.09468 * t * t + 0.018203 * t * t * t) * ARCSEC;
    let theta = (2004.3109 * t - 0.42665 * t * t - 0.041833 * t * t * t) * ARCSEC;
    // axes turned by -zeta about z, then theta about y, then -z about z
    let prec = mul_mat(&rot_z(-z), &mul_mat(&rot_y(theta), &rot_z(-zeta)));
    let (dpsi, deps) = nutation(t);
    let eps = mean_obliquity(t);
    // nutation: into the ecliptic of date, turn by dpsi, back with the true obliquity
    let nut = mul_mat(&rot_x(-(eps + deps)), &mul_mat(&rot_z(-dpsi), &rot_x(eps)));
    (mul_mat(&nut, &prec), dpsi * eps.cos())
}

/// Greenwich mean sidereal time in radians for a Julian day UT (Meeus 12.4).
fn gmst(jd_ut: f64) -> f64 {
    let t = (jd_ut - 2451545.0) / 36525.0;
    (280.46061837 + 360.98564736629 * (jd_ut - 2451545.0) + 0.000387933 * t * t - t * t * t / 38710000.0).to_radians().rem_euclid(TAU)
}

/// The Sun and the Moon as seen from the Earth's centre at a moment, apparent (light time and aberration in), referred to the true equator and equinox of
/// date, in kilometres, plus the apparent sidereal angle of Greenwich for the observer.
#[derive(Copy, Clone, Debug)]
pub struct Apparent {
    pub sun: Vec3,
    pub moon: Vec3,
    pub gast: f64,
}

/// The apparent Sun and Moon at a Unix time (UTC).
pub fn apparent(unix_secs: f64) -> Apparent {
    let jd_utc = unix_secs / 86400.0 + 2440587.5;
    apparent_at(jd_utc + tt_minus_utc(unix_secs) / 86400.0, jd_utc)
}

/// The apparent Sun and Moon at a Julian day in TT (`jde`) with the Earth turned to the UT1 given as a Julian day (`jd_ut`).
pub fn apparent_at(jde: f64, jd_ut: f64) -> Apparent {
    let t = (jde - 2451545.0) / 36525.0;
    let (m, eqeq) = j2000_to_true_of_date(t);
    Apparent { sun: apply(&m, sun_j2000(jde)), moon: apply(&m, moon_j2000(jde)), gast: (gmst(jd_ut) + eqeq).rem_euclid(TAU) }
}

/// The apparent Sun in the mean equator and equinox of J2000 (km): opposite the Earth's heliocentric position, the astrometric direction plus the
/// observer's velocity over c being the aberrated one.
fn sun_j2000(jde: f64) -> Vec3 {
    let (e, ev) = earth_heliocentric(jde);
    let sun_ecl = [-e[0] * AU_KM, -e[1] * AU_KM, -e[2] * AU_KM];
    let sun_dist = norm(sun_ecl);
    let v_kms = ev.map(|x| x * AU_KM / 86400.0);
    let sun_eq = apply(&ECLIPTIC_TO_EQUATORIAL_J2000, sun_ecl);
    let v_eq = apply(&ECLIPTIC_TO_EQUATORIAL_J2000, v_kms);
    [0, 1, 2].map(|i| sun_eq[i] + sun_dist * v_eq[i] / C_KM_S)
}

/// The apparent Moon in the mean equator and equinox of J2000 (km): where it was one light time ago (the aberration of the Earth's own motion cancels
/// against the Earth's displacement in that time).
fn moon_j2000(jde: f64) -> Vec3 {
    let first = moon_geocentric_ecliptic_j2000(jde);
    let tau = norm(first) / C_KM_S / 86400.0; // 1.28 s; its own change over that time moves tau by microseconds
    apply(&ECLIPTIC_TO_EQUATORIAL_J2000, moon_geocentric_ecliptic_j2000(jde - tau))
}

/// The Besselian elements of an eclipse at an instant, as NASA tabulates them: the shadow axis' intersection with the fundamental plane (x east, y north,
/// in Earth equatorial radii), the declination of the axis `d` (degrees) and its hour angle `mu` at Greenwich (degrees). From the apparent Sun and Moon.
pub fn besselian(a: &Apparent) -> (f64, f64, f64, f64) {
    let diff = [a.sun[0] - a.moon[0], a.sun[1] - a.moon[1], a.sun[2] - a.moon[2]];
    let n = norm(diff);
    let z = diff.map(|x| x / n); // from the Moon to the Sun
    let (ra, dec) = (z[1].atan2(z[0]), z[2].asin());
    let east = [-ra.sin(), ra.cos(), 0.0];
    let north = [-dec.sin() * ra.cos(), -dec.sin() * ra.sin(), dec.cos()];
    let dot = |u: Vec3, v: Vec3| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let re = 6378.137;
    (dot(a.moon, east) / re, dot(a.moon, north) / re, dec.to_degrees(), (a.gast - ra).to_degrees().rem_euclid(360.0))
}

/// The observer's position in the same frame, kilometres from the Earth's centre, on the WGS84 ellipsoid at `height_m` metres above it, for the sidereal
/// angle `gast`. The app does not know the site's height (0 is sea level): a kilometre of height moves the contacts by under a second.
pub fn observer(latitude_deg: f64, longitude_east_deg: f64, height_m: f64, gast: f64) -> Vec3 {
    const A: f64 = 6378.137;
    const F: f64 = 1.0 / 298.257223563;
    let phi = latitude_deg.to_radians();
    let u = ((1.0 - F) * phi.tan()).atan();
    let h = height_m / 1000.0 / A;
    let (rho_s, rho_c) = ((1.0 - F) * u.sin() + h * phi.sin(), u.cos() + h * phi.cos());
    let ang = gast + longitude_east_deg.to_radians();
    [A * rho_c * ang.cos(), A * rho_c * ang.sin(), A * rho_s]
}

/// Right ascension in hours and declination in degrees of a vector.
pub fn radec(v: Vec3) -> (f64, f64) {
    (v[1].atan2(v[0]).to_degrees().rem_euclid(360.0) / 15.0, v[2].atan2((v[0] * v[0] + v[1] * v[1]).sqrt()).to_degrees())
}

/// The apparent Sun in the true equator and equinox of date, geocentric, kilometres, at a Unix time (UTC). Only the Sun is computed.
pub fn sun_apparent(unix_secs: f64) -> Vec3 {
    let jd_utc = unix_secs / 86400.0 + 2440587.5;
    let jde = jd_utc + tt_minus_utc(unix_secs) / 86400.0;
    apply(&j2000_to_true_of_date((jde - 2451545.0) / 36525.0).0, sun_j2000(jde))
}

/// The apparent geocentric Sun: right ascension (hours), declination (degrees), true equator and equinox of date. The app asks for it many times a
/// second (the status, the flip, the pointing) and it changes by 0.04 arcsecond in a second, so the answer of the last whole second is reused.
pub fn sun_radec(unix_secs: f64) -> (f64, f64) {
    thread_local! { static LAST: std::cell::Cell<(i64, (f64, f64))> = const { std::cell::Cell::new((i64::MIN, (0.0, 0.0))) }; }
    let second = unix_secs.floor() as i64;
    LAST.with(|c| {
        let (s, v) = c.get();
        if s == second { return v; }
        let v = radec(sun_apparent(second as f64));
        c.set((second, v));
        v
    })
}

/// The Sun's distance from the Earth's centre in kilometres.
pub fn sun_distance_km(unix_secs: f64) -> f64 {
    norm(sun_apparent(unix_secs))
}

/// The angle between two vectors in degrees.
pub fn separation_deg(a: Vec3, b: Vec3) -> f64 {
    let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    norm(c).atan2(a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Julian day (TT) to Unix seconds (UTC), for the app's own entry point.
    fn unix_of_tt(jde: f64) -> f64 {
        let unix_guess = (jde - 2440587.5) * 86400.0;
        unix_guess - tt_minus_utc(unix_guess)
    }

    fn angle_arcsec(a: Vec3, b: Vec3) -> f64 {
        separation_deg(a, b) * 3600.0
    }

    #[test]
    fn the_series_files_are_read() {
        assert!(vsop().xyz.iter().all(|v| v.len() > 20));
        assert!(elp().main.iter().all(|v| v.len() > 100));
        assert!(elp().lin.iter().all(|v| v.len() > 100));
    }

    #[test]
    fn leap_seconds_make_tt_minus_utc_69_184_seconds_since_2017() {
        let unix = |y: f64| (y - 1970.0) * 365.25 * 86400.0;
        assert!((tt_minus_utc(unix(2024.3)) - 69.184).abs() < 1e-9);
        assert!((tt_minus_utc(unix(2027.6)) - 69.184).abs() < 1e-9);
        assert!((tt_minus_utc(unix(2010.0)) - 66.184).abs() < 1e-9); // 34 s of TAI - UTC in 2010
        assert!((tt_minus_utc(unix(1995.0)) - 61.184).abs() < 1e-9); // 29 s in 1995
    }

    /// The authors' own check value of VSOP87A for the Earth at J2000.0 (file vsop87.chk): the truncated series is within 30 km (0.04 arcsecond).
    #[test]
    fn the_truncated_vsop87_reproduces_the_authors_check_value() {
        let (p, v) = earth_heliocentric(2451545.0);
        for (got, want) in p.iter().zip([-0.1771354586, 0.9672416237, -0.0000039000]) {
            assert!((got - want).abs() * AU_KM < 30.0, "position {p:?}");
        }
        for (got, want) in v.iter().zip([-0.0172076240, -0.0031587881, 0.0000001069]) {
            assert!((got - want).abs() < 1e-8, "velocity {v:?}"); // AU per day
        }
    }

    /// Geocentric Moon and heliocentric Earth from JPL's DE440 (public domain data, NAIF's de440s.bsp, read with the jplephem Python package), ICRS,
    /// kilometres, at Julian days in TT (the 1.7 ms between TDB and TT is 0.001 arcsecond of the Moon and is ignored).
    const DE440: [(f64, [f64; 3], [f64; 3]); 7] = [
        (2460000.5, [299660.4, 216607.3, 95695.2], [-135038228.0, 55704875.0, 24148357.0]),
        (2460298.9, [370200.7, 39128.5, 6835.5], [5402766.0, 134950760.0, 58499492.0]),
        (2460597.3, [314244.6, -163699.9, -93170.9], [139683899.0, 48171953.0, 20881280.0]),
        (2460895.7, [200910.3, -290113.3, -153443.8], [108301575.0, -97437433.0, -42237717.0]),
        (2461194.1, [42907.2, -357309.0, -187211.2], [-47623190.0, -132160762.0, -57288595.0]),
        (2461492.5, [-107974.4, -337737.2, -181649.6], [-148257837.0, -16002092.0, -6935223.0]),
        (2461790.9, [-252692.1, -252671.5, -146720.6], [-72371209.0, 117606907.0, 50980805.0]),
    ];

    #[test]
    fn the_moon_and_the_earth_agree_with_jpl_de440_to_a_fraction_of_an_arcsecond() {
        for (jd, moon, earth) in DE440 {
            let m = apply(&ECLIPTIC_TO_EQUATORIAL_J2000, moon_geocentric_ecliptic_j2000(jd));
            let e = apply(&ECLIPTIC_TO_EQUATORIAL_J2000, earth_heliocentric(jd).0.map(|x| x * AU_KM));
            let (dm, de) = (angle_arcsec(m, moon), angle_arcsec(e, earth));
            assert!(dm < 0.5, "Moon {dm} arcsec off at JD {jd}");
            assert!((norm(m) - norm(moon)).abs() < 0.5, "Moon distance {} km off at JD {jd}", norm(m) - norm(moon));
            assert!(de < 0.1, "Sun {de} arcsec off at JD {jd}");
            assert!((norm(e) - norm(earth)).abs() < 100.0, "Sun distance {} km off", norm(e) - norm(earth));
        }
    }

    /// NASA's published Besselian elements (Espenak, https://eclipse.gsfc.nasa.gov/SEbeselm/SEbeselm2001/SE2024Apr08Tbeselm.html and the pages of
    /// 2027 Feb 06 and 2027 Aug 02): polynomials in t, the hours since t0 (TT), then the instant and gamma of greatest eclipse.
    struct Elements { jd0: f64, x: [f64; 4], y: [f64; 4], d: [f64; 3], mu: [f64; 2], greatest_tt: f64, gamma: f64 }
    const ECLIPSES: [(&str, Elements); 3] = [
        ("2024 Apr 8 total", Elements { jd0: 2460408.5 + 18.0 / 24.0, x: [-0.318157, 0.5117105, 0.0000326, -0.0000085], y: [0.219747, 0.2709586, -0.0000594, -0.0000047], d: [7.58620, 0.014844, -0.000002], mu: [89.59122, 15.004084], greatest_tt: 2460409.262835, gamma: 0.3431 }),
        ("2027 Feb 6 annular", Elements { jd0: 2461442.5 + 16.0 / 24.0, x: [0.111743, 0.4664823, -0.0000325, -0.0000032], y: [-0.273277, 0.2031840, 0.0001025, -0.0000025], d: [-15.54794, 0.012383, 0.000004], mu: [56.49306, 15.000512], greatest_tt: 2461443.167214, gamma: -0.2952 }),
        ("2027 Aug 2 total", Elements { jd0: 2461619.5 + 10.0 / 24.0, x: [-0.019645, 0.5447105, -0.0000444, -0.0000091], y: [0.160063, -0.2111569, -0.0001217, 0.0000037], d: [17.76247, -0.010181, -0.000004], mu: [328.42249, 15.002093], greatest_tt: 2461619.922100, gamma: 0.1421 }),
    ];

    /// The Besselian elements from the two series against NASA's polynomials over the six hours they are fitted for. NASA's mu is the ephemeris hour angle
    /// (the Earth turned as at the TT instant, no Delta T). x and y are in Earth radii: 0.0001 is 0.64 km, 0.3 arcsecond at the Moon, 0.6 s of the shadow's motion.
    #[test]
    fn the_besselian_elements_match_nasas_for_the_three_eclipses_of_the_project() {
        for (name, e) in ECLIPSES.iter() {
            for h in [-2.5f64, -1.0, 0.0, 1.0, 2.5] {
                let jde = e.jd0 + h / 24.0;
                let (x, y, d, mu) = besselian(&apparent_at(jde, jde));
                let px = e.x[0] + h * (e.x[1] + h * (e.x[2] + h * e.x[3]));
                let py = e.y[0] + h * (e.y[1] + h * (e.y[2] + h * e.y[3]));
                let pd = e.d[0] + h * (e.d[1] + h * e.d[2]);
                let pmu = e.mu[0] + h * e.mu[1];
                assert!((x - px).abs() < 1.0e-4 && (y - py).abs() < 1.0e-4, "{name} t={h}: x off {:+.6}, y off {:+.6}", x - px, y - py);
                assert!((d - pd).abs() < 0.0003, "{name} t={h}: d off {:+.5} degrees", d - pd);
                assert!(((mu - pmu + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.0005, "{name} t={h}: mu off {:+.5} degrees", mu - pmu);
            }
        }
    }

    /// The instant and the gamma of greatest eclipse NASA lists (the closest the shadow axis passes to the Earth's centre).
    #[test]
    fn greatest_eclipse_comes_within_two_seconds_and_gamma_within_a_thousandth() {
        for (name, e) in ECLIPSES.iter() {
            let gamma_at = |jde: f64| { let (x, y, _, _) = besselian(&apparent_at(jde, jde)); (x * x + y * y).sqrt() };
            let (mut lo, mut hi) = (e.greatest_tt - 0.1, e.greatest_tt + 0.1);
            for _ in 0..80 {
                let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if gamma_at(m1) < gamma_at(m2) { hi = m2 } else { lo = m1 }
            }
            let jde = 0.5 * (lo + hi);
            assert!((jde - e.greatest_tt).abs() * 86400.0 < 2.0, "{name}: greatest eclipse {:+.1} s from NASA's instant", (jde - e.greatest_tt) * 86400.0);
            assert!((gamma_at(jde) - e.gamma.abs()).abs() < 0.001, "{name}: gamma {} against {}", gamma_at(jde), e.gamma);
        }
    }

    /// The Besselian elements from the series this replaced (Sun of Meeus 25, Moon of Meeus 47), for the accuracy table in the reference.
    fn old_apparent(jde: f64) -> Apparent {
        let unix = unix_of_tt(jde);
        let (ra, dec) = crate::solar::sun_equatorial_meeus25(unix);
        let (ra, dec) = (ra * 15.0f64.to_radians(), dec.to_radians());
        let sun = [ra.cos() * dec.cos() * AU_KM, ra.sin() * dec.cos() * AU_KM, dec.sin() * AU_KM];
        let (lon, lat, dist) = crate::lunar::geocentric_meeus47(unix);
        let eps = true_obliquity((jde - 2451545.0) / 36525.0);
        let (lo, la) = (lon.to_radians(), lat.to_radians());
        let (x, ye, ze) = (la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
        let moon = [x * dist, (ye * eps.cos() - ze * eps.sin()) * dist, (ye * eps.sin() + ze * eps.cos()) * dist];
        Apparent { sun, moon, gast: 0.0 }
    }

    #[test]
    fn the_old_series_were_several_times_further_from_nasas_elements_than_the_new_ones() {
        for (name, e) in ECLIPSES.iter() {
            let (mut wn, mut wo) = (0.0f64, 0.0f64);
            for h in [-2.5f64, -1.0, 0.0, 1.0, 2.5] {
                let jde = e.jd0 + h / 24.0;
                let px = e.x[0] + h * (e.x[1] + h * (e.x[2] + h * e.x[3]));
                let py = e.y[0] + h * (e.y[1] + h * (e.y[2] + h * e.y[3]));
                let (nx, ny, _, _) = besselian(&apparent_at(jde, jde));
                let (ox, oy, _, _) = besselian(&old_apparent(jde));
                let dn = ((nx - px).powi(2) + (ny - py).powi(2)).sqrt();
                let dold = ((ox - px).powi(2) + (oy - py).powi(2)).sqrt();
                wn = wn.max(dn); wo = wo.max(dold);
            }
            let rate = (e.x[1].powi(2) + e.y[1].powi(2)).sqrt();
            assert!(wo > 5.0 * wn && wo > 3.0e-4, "{name}: old {wo}, new {wn}");
            eprintln!("ACC {name}: new worst {:.6} Re = {:.2} arcsec = {:.2} s; old worst {:.6} Re = {:.1} arcsec = {:.1} s", wn, wn * 6378.137 / 384400.0 * 206265.0, wn / rate * 3600.0, wo, wo * 6378.137 / 384400.0 * 206265.0, wo / rate * 3600.0);
        }
    }

    /// Meeus, "Astronomical Algorithms", example 25.b (the Sun by VSOP87, 1992 October 13 at 0h TD): apparent right ascension 198.378178 degrees,
    /// declination -7.783871. Our nutation has 4 terms where the book has 63, so allow half an arcsecond.
    #[test]
    fn meeus_example_25b_the_sun_by_vsop87() {
        let (ra, dec) = radec(apparent_at(2448908.5, 2448908.5 - 59.0 / 86400.0).sun);
        assert!((ra * 15.0 - 198.378178).abs() * 3600.0 < 0.5, "ra {}", ra * 15.0);
        assert!((dec + 7.783871).abs() * 3600.0 < 0.5, "dec {dec}");
    }

    /// Meeus example 47.a (the Moon, 1992 April 12 at 0h TD): apparent right ascension 134.688470 degrees, declination +13.768368, distance 368409.7 km.
    /// The book's series has 60 terms (10 arcseconds), ours 2000: they agree to the book's own accuracy.
    #[test]
    fn meeus_example_47a_the_moon() {
        let a = apparent_at(2448724.5, 2448724.5 - 59.0 / 86400.0);
        let (ra, dec) = radec(a.moon);
        assert!((ra * 15.0 - 134.688470).abs() * 3600.0 < 5.0, "ra {}", ra * 15.0);
        assert!((dec - 13.768368).abs() * 3600.0 < 5.0, "dec {dec}");
        assert!((norm(a.moon) - 368409.7).abs() < 10.0, "distance {}", norm(a.moon));
    }

    /// Meeus example 12.a: mean sidereal time at Greenwich on 1987 April 10 at 0h UT is 13h10m46.3668s (197.693195 degrees).
    #[test]
    fn meeus_example_12a_sidereal_time() {
        assert!((gmst(2446895.5).to_degrees() - 197.693195).abs() < 1e-5);
    }

    /// Meeus example 11.a: Palomar (33 21 22 N, height 1706 m) has rho sin phi' = +0.546861 and rho cos phi' = +0.836339 Earth radii.
    #[test]
    fn meeus_example_11a_the_observer_on_the_ellipsoid() {
        let o = observer(33.0 + 21.0 / 60.0 + 22.0 / 3600.0, 0.0, 1706.0, 0.0);
        assert!((o[0] / 6378.137 - 0.836339).abs() < 2e-6 && (o[2] / 6378.137 - 0.546861).abs() < 2e-6, "{o:?}");
    }

    /// The app's own entry point, in UTC, lands on the same place as the TT one.
    #[test]
    fn the_unix_entry_point_agrees_with_the_tt_one() {
        let jde = 2460409.262835;
        let (a, b) = (apparent(unix_of_tt(jde)), apparent_at(jde, jde - 69.184 / 86400.0));
        assert!(angle_arcsec(a.moon, b.moon) < 1e-3 && angle_arcsec(a.sun, b.sun) < 1e-3);
        assert!((a.gast - b.gast).abs() < 1e-8);
    }

    /// The Sun's apparent place is far finer than the old chapter 25 formula, which was about 36 arcseconds off in 2024 (here: the two differ by that
    /// order, the new one being the one the Besselian elements above confirm).
    #[test]
    fn the_old_chapter_25_sun_was_tens_of_arcseconds_off() {
        let t = unix_of_tt(2460409.262835);
        let (nra, ndec) = radec(apparent(t).sun);
        let (ora, odec) = crate::solar::sun_equatorial_meeus25(t);
        let d = crate::solar::angular_separation_deg(nra, ndec, ora, odec) * 3600.0;
        assert!((10.0..60.0).contains(&d), "the old and the new Sun differ by {d} arcsec");
    }
}
