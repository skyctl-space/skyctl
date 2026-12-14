//! The Moon's position to about 10 arcseconds: the principal periodic terms of Meeus, "Astronomical Algorithms" (2nd ed.), chapter 47 (tables 47.A and
//! 47.B, truncated from ELP-2000/82), with the additive terms, the eccentricity factor and the nutation in longitude. It replaces the 0.3 degree series
//! of an earlier version for the eclipse forecast and for pointing at the Moon.
//!
//! The coefficients are published data of the lunar theory; this code is written from the book's formulas and checked against the book's worked
//! example 47.a (12 April 1992, 0h TD: longitude 133.162655, latitude -3.229126, distance 368409.7 km).

use std::f64::consts::PI;

/// Table 47.A: multiples of D, M, M', F, then the sums for longitude (0.000001 degree) and distance (0.001 km).
const LR: [(i8, i8, i8, i8, f64, f64); 60] = [
    (0, 0, 1, 0, 6288774.0, -20905355.0),
    (2, 0, -1, 0, 1274027.0, -3699111.0),
    (2, 0, 0, 0, 658314.0, -2955968.0),
    (0, 0, 2, 0, 213618.0, -569925.0),
    (0, 1, 0, 0, -185116.0, 48888.0),
    (0, 0, 0, 2, -114332.0, -3149.0),
    (2, 0, -2, 0, 58793.0, 246158.0),
    (2, -1, -1, 0, 57066.0, -152138.0),
    (2, 0, 1, 0, 53322.0, -170733.0),
    (2, -1, 0, 0, 45758.0, -204586.0),
    (0, 1, -1, 0, -40923.0, -129620.0),
    (1, 0, 0, 0, -34720.0, 108743.0),
    (0, 1, 1, 0, -30383.0, 104755.0),
    (2, 0, 0, -2, 15327.0, 10321.0),
    (0, 0, 1, 2, -12528.0, 0.0),
    (0, 0, 1, -2, 10980.0, 79661.0),
    (4, 0, -1, 0, 10675.0, -34782.0),
    (0, 0, 3, 0, 10034.0, -23210.0),
    (4, 0, -2, 0, 8548.0, -21636.0),
    (2, 1, -1, 0, -7888.0, 24208.0),
    (2, 1, 0, 0, -6766.0, 30824.0),
    (1, 0, -1, 0, -5163.0, -8379.0),
    (1, 1, 0, 0, 4987.0, -16675.0),
    (2, -1, 1, 0, 4036.0, -12831.0),
    (2, 0, 2, 0, 3994.0, -10445.0),
    (4, 0, 0, 0, 3861.0, -11650.0),
    (2, 0, -3, 0, 3665.0, 14403.0),
    (0, 1, -2, 0, -2689.0, -7003.0),
    (2, 0, -1, 2, -2602.0, 0.0),
    (2, -1, -2, 0, 2390.0, 10056.0),
    (1, 0, 1, 0, -2348.0, 6322.0),
    (2, -2, 0, 0, 2236.0, -9884.0),
    (0, 1, 2, 0, -2120.0, 5751.0),
    (0, 2, 0, 0, -2069.0, 0.0),
    (2, -2, -1, 0, 2048.0, -4950.0),
    (2, 0, 1, -2, -1773.0, 4130.0),
    (2, 0, 0, 2, -1595.0, 0.0),
    (4, -1, -1, 0, 1215.0, -3958.0),
    (0, 0, 2, 2, -1110.0, 0.0),
    (3, 0, -1, 0, -892.0, 3258.0),
    (2, 1, 1, 0, -810.0, 2616.0),
    (4, -1, -2, 0, 759.0, -1897.0),
    (0, 2, -1, 0, -713.0, -2117.0),
    (2, 2, -1, 0, -700.0, 2354.0),
    (2, 1, -2, 0, 691.0, 0.0),
    (2, -1, 0, -2, 596.0, 0.0),
    (4, 0, 1, 0, 549.0, -1423.0),
    (0, 0, 4, 0, 537.0, -1117.0),
    (4, -1, 0, 0, 520.0, -1571.0),
    (1, 0, -2, 0, -487.0, -1739.0),
    (2, 1, 0, -2, -399.0, 0.0),
    (0, 0, 2, -2, -381.0, -4421.0),
    (1, 1, 1, 0, 351.0, 0.0),
    (3, 0, -2, 0, -340.0, 0.0),
    (4, 0, -3, 0, 330.0, 0.0),
    (2, -1, 2, 0, 327.0, 0.0),
    (0, 2, 1, 0, -323.0, 1165.0),
    (1, 1, -1, 0, 299.0, 0.0),
    (2, 0, 3, 0, 294.0, 0.0),
    (2, 0, -1, -2, 0.0, 8752.0),
];

/// Table 47.B: multiples of D, M, M', F, then the sum for latitude (0.000001 degree).
const B: [(i8, i8, i8, i8, f64); 60] = [
    (0, 0, 0, 1, 5128122.0),
    (0, 0, 1, 1, 280602.0),
    (0, 0, 1, -1, 277693.0),
    (2, 0, 0, -1, 173237.0),
    (2, 0, -1, 1, 55413.0),
    (2, 0, -1, -1, 46271.0),
    (2, 0, 0, 1, 32573.0),
    (0, 0, 2, 1, 17198.0),
    (2, 0, 1, -1, 9266.0),
    (0, 0, 2, -1, 8822.0),
    (2, -1, 0, -1, 8216.0),
    (2, 0, -2, -1, 4324.0),
    (2, 0, 1, 1, 4200.0),
    (2, 1, 0, -1, -3359.0),
    (2, -1, -1, 1, 2463.0),
    (2, -1, 0, 1, 2211.0),
    (2, -1, -1, -1, 2065.0),
    (0, 1, -1, -1, -1870.0),
    (4, 0, -1, -1, 1828.0),
    (0, 1, 0, 1, -1794.0),
    (0, 0, 0, 3, -1749.0),
    (0, 1, -1, 1, -1565.0),
    (1, 0, 0, 1, -1491.0),
    (0, 1, 1, 1, -1475.0),
    (0, 1, 1, -1, -1410.0),
    (0, 1, 0, -1, -1344.0),
    (1, 0, 0, -1, -1335.0),
    (0, 0, 3, 1, 1107.0),
    (4, 0, 0, -1, 1021.0),
    (4, 0, -1, 1, 833.0),
    (0, 0, 1, -3, 777.0),
    (4, 0, -2, 1, 671.0),
    (2, 0, 0, -3, 607.0),
    (2, 0, 2, -1, 596.0),
    (2, -1, 1, -1, 491.0),
    (2, 0, -2, 1, -451.0),
    (0, 0, 3, -1, 439.0),
    (2, 0, 2, 1, 422.0),
    (2, 0, -3, -1, 421.0),
    (2, 1, -1, 1, -366.0),
    (2, 1, 0, 1, -351.0),
    (4, 0, 0, 1, 331.0),
    (2, -1, 1, 1, 315.0),
    (2, -2, 0, -1, 302.0),
    (0, 0, 1, 3, -283.0),
    (2, 1, 1, -1, -229.0),
    (1, 1, 0, -1, 223.0),
    (1, 1, 0, 1, 223.0),
    (0, 1, -2, -1, -220.0),
    (2, 1, -1, -1, -220.0),
    (1, 0, 1, 1, -185.0),
    (2, -1, -2, -1, 181.0),
    (0, 1, 2, 1, -177.0),
    (4, 0, -2, -1, 176.0),
    (4, -1, -1, -1, 166.0),
    (1, 0, 1, -1, -164.0),
    (4, 0, 1, -1, 132.0),
    (1, 0, -1, -1, -119.0),
    (4, -1, 0, -1, 115.0),
    (2, -2, 0, 1, 107.0),
];

fn rad(deg: f64) -> f64 { (deg.rem_euclid(360.0)) * PI / 180.0 }

/// Geocentric ecliptic longitude and latitude (degrees, mean equinox of date, no nutation) and distance (km) of the Moon at the Julian ephemeris
/// day `jde` (dynamical time).
pub fn ecliptic_at_jde(jde: f64) -> (f64, f64, f64) {
    let t = (jde - 2451545.0) / 36525.0;
    let lp = 218.3164477 + (481267.88123421 + (-0.0015786 + (1.0 / 538841.0 - t / 65194000.0) * t) * t) * t;
    let d = 297.8501921 + (445267.1114034 + (-0.0018819 + (1.0 / 545868.0 - t / 113065000.0) * t) * t) * t;
    let m = 357.5291092 + (35999.0502909 + (-0.0001536 + t / 24490000.0) * t) * t;
    let mp = 134.9633964 + (477198.8675055 + (0.0087414 + (1.0 / 69699.9 + t / 14712000.0) * t) * t) * t;
    let f = 93.2720950 + (483202.0175233 + (-0.0036539 + (-1.0 / 3526000.0 + t / 863310000.0) * t) * t) * t;
    let a1 = rad(119.75 + 131.849 * t);
    let a2 = rad(53.09 + 479264.290 * t);
    let a3 = rad(313.45 + 481266.484 * t);
    let e = 1.0 + (-0.002516 - 0.0000074 * t) * t;
    let (dr, mr, mpr, fr, lpr) = (rad(d), rad(m), rad(mp), rad(f), rad(lp));
    let ef = |mult: i8| match mult.abs() { 1 => e, 2 => e * e, _ => 1.0 };
    let (mut sl, mut sr, mut sb) = (0.0, 0.0, 0.0);
    for &(cd, cm, cmp, cf, l, r) in LR.iter() {
        let arg = cd as f64 * dr + cm as f64 * mr + cmp as f64 * mpr + cf as f64 * fr;
        sl += l * ef(cm) * arg.sin();
        sr += r * ef(cm) * arg.cos();
    }
    for &(cd, cm, cmp, cf, bb) in B.iter() {
        let arg = cd as f64 * dr + cm as f64 * mr + cmp as f64 * mpr + cf as f64 * fr;
        sb += bb * ef(cm) * arg.sin();
    }
    sl += 3958.0 * a1.sin() + 1962.0 * (lpr - fr).sin() + 318.0 * a2.sin();
    sb += -2235.0 * lpr.sin() + 382.0 * a3.sin() + 175.0 * (a1 - fr).sin() + 175.0 * (a1 + fr).sin() + 127.0 * (lpr - mpr).sin() - 115.0 * (lpr + mpr).sin();
    ((lp + sl / 1.0e6).rem_euclid(360.0), sb / 1.0e6, 385000.56 + sr / 1.0e3)
}

/// TD minus UT in seconds for a date given as a decimal year (Espenak and Meeus' polynomial for 2005 to 2050; about 69 s in 2026, good to a few seconds).
pub fn delta_t_seconds(year: f64) -> f64 {
    let t = year - 2000.0;
    62.92 + 0.32217 * t + 0.005589 * t * t
}

/// The Moon at a Unix time (UTC): apparent geocentric ecliptic longitude (true equinox of date), latitude (degrees) and distance (km), from ELP2000-82B
/// (`ephemeris`, a fraction of an arcsecond). The 10 arcsecond series of this file is `geocentric_meeus47`.
pub fn geocentric(unix_secs: f64) -> (f64, f64, f64) {
    let a = crate::ephemeris::apparent(unix_secs);
    let t = (unix_secs / 86400.0 + 2440587.5 + crate::ephemeris::tt_minus_utc(unix_secs) / 86400.0 - 2451545.0) / 36525.0;
    let eps = crate::ephemeris::true_obliquity(t);
    let [x, y, z] = a.moon;
    let (ye, ze) = (y * eps.cos() + z * eps.sin(), -y * eps.sin() + z * eps.cos());
    (ye.atan2(x).to_degrees().rem_euclid(360.0), ze.atan2(x.hypot(ye)).to_degrees(), (x * x + y * y + z * z).sqrt())
}

/// The Moon from the 60 principal terms of Meeus chapter 47, apparent longitude (the main nutation term added), latitude and distance. About 10
/// arcseconds; kept for the regression comparison against `geocentric` and nothing else.
pub fn geocentric_meeus47(unix_secs: f64) -> (f64, f64, f64) {
    let jd = unix_secs / 86400.0 + 2440587.5;
    let year = 2000.0 + (jd - 2451545.0) / 365.25;
    let jde = jd + delta_t_seconds(year) / 86400.0;
    let (lon, lat, dist) = ecliptic_at_jde(jde);
    let t = (jde - 2451545.0) / 36525.0;
    let omega = rad(125.04 - 1934.136 * t);
    ((lon - 0.00478 * omega.sin()).rem_euclid(360.0), lat, dist)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeus_example_47a_is_reproduced() {
        // 1992 April 12, 0h TD
        let (lon, lat, dist) = ecliptic_at_jde(2448724.5);
        assert!((lon - 133.162655).abs() < 2e-5, "longitude {lon}");
        assert!((lat - (-3.229126)).abs() < 2e-5, "latitude {lat}");
        assert!((dist - 368409.7).abs() < 0.2, "distance {dist}");
    }

    #[test]
    fn delta_t_is_about_a_minute_in_the_2020s() {
        let dt = delta_t_seconds(2026.9);
        assert!((60.0..80.0).contains(&dt), "{dt}");
    }
}
