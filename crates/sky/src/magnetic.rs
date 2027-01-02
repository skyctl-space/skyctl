//! The magnetic declination at a site: how far compass north is from true north, from the World Magnetic Model (WMM2025, NOAA/NCEI and the British
//! Geological Survey, public domain). Our own implementation of the model's published spherical harmonic series; the coefficient file
//! (`data/WMM2025.COF`) and its 100 test values (`data/WMM2025_TestValues.txt`) are NOAA's, unchanged. Pure: no I/O, no clock (the caller gives the time).
//!
//! The declination is the angle from true north to magnetic north, positive when magnetic north (where a compass points) is EAST of true north; then
//! true north lies that many degrees WEST of the compass needle (see [`Declination::describe`]).
//! It is for a rough polar alignment with a hand compass and never drives a mount.

/// The coefficient file of the model in use (NOAA's `WMM.COF` of WMM2025, epoch 2025.0).
const COF: &str = include_str!("../data/WMM2025.COF");
/// The model's epoch and the end of its five years (decimal years). The coefficients are valid from `EPOCH` to `VALID_TO`.
pub const EPOCH: f64 = 2025.0;
pub const VALID_TO: f64 = 2030.0;
/// A year before the coefficients expire (they are replaced in late 2029, ahead of the 2030 epoch): a test fails from here on, as a reminder to refresh
/// `data/WMM2025.COF` and the test values (NOAA publishes the next model in December of the year before its epoch).
pub const REFRESH_BY_YEAR: f64 = 2028.9;

const A_KM: f64 = 6378.137;
const F: f64 = 1.0 / 298.257223563;
/// The model's reference radius of the Earth, km.
const RE_KM: f64 = 6371.2;
const NMAX: usize = 12;

#[derive(Clone, Copy, Default)]
struct Coef { g: f64, h: f64, gd: f64, hd: f64 }

/// The field of the model at a place and time, in nT: north, east and down in the local geodetic frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field { pub x: f64, pub y: f64, pub z: f64 }

impl Field {
    /// Declination, degrees, east of true north positive.
    pub fn declination_deg(&self) -> f64 { self.y.atan2(self.x).to_degrees() }
    /// Horizontal intensity, nT.
    pub fn horizontal(&self) -> f64 { self.x.hypot(self.y) }
    /// Inclination (dip), degrees, down positive.
    pub fn inclination_deg(&self) -> f64 { self.z.atan2(self.horizontal()).to_degrees() }
}

fn coefficients() -> &'static [[Coef; NMAX + 1]; NMAX + 1] {
    static C: std::sync::OnceLock<[[Coef; NMAX + 1]; NMAX + 1]> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        let mut c = [[Coef::default(); NMAX + 1]; NMAX + 1];
        for line in COF.lines().skip(1) {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 6 { continue; } // the "9999..." end lines
            let (Ok(n), Ok(m)) = (f[0].parse::<usize>(), f[1].parse::<usize>()) else { continue };
            let v: Vec<f64> = f[2..6].iter().map(|s| s.parse().unwrap_or(0.0)).collect();
            if n <= NMAX && m <= n { c[n][m] = Coef { g: v[0], h: v[1], gd: v[2], hd: v[3] }; }
        }
        c
    })
}

/// Days since 1970-01-01 of January 1st of a year (proleptic Gregorian).
fn jan1_days(y: i64) -> f64 {
    let leaps = |yy: i64| yy / 4 - yy / 100 + yy / 400;
    (365 * (y - 1970) + leaps(y - 1) - leaps(1969)) as f64
}

/// A Unix time (UTC seconds) as a decimal year.
pub fn decimal_year(unix_secs: f64) -> f64 {
    let days = unix_secs / 86400.0;
    let mut y = 1970 + (days / 365.2425).floor() as i64;
    while jan1_days(y) > days { y -= 1; }
    while jan1_days(y + 1) <= days { y += 1; }
    y as f64 + (days - jan1_days(y)) / (jan1_days(y + 1) - jan1_days(y))
}

/// The field at a geodetic latitude and east longitude (degrees), height above the ellipsoid (km), at a decimal year. None outside the model's five years
/// or for a non-finite input.
pub fn field(lat_deg: f64, lon_east_deg: f64, height_km: f64, year: f64) -> Option<Field> {
    if ![lat_deg, lon_east_deg, height_km, year].iter().all(|v| v.is_finite()) || !(EPOCH..=VALID_TO).contains(&year) { return None; }
    let lat = lat_deg.clamp(-89.999, 89.999).to_radians(); // the series is singular on the pole itself
    let lon = lon_east_deg.to_radians();
    // geodetic to geocentric
    let e2 = F * (2.0 - F);
    let rc = A_KM / (1.0 - e2 * lat.sin().powi(2)).sqrt();
    let p = (rc + height_km) * lat.cos();
    let zc = (rc * (1.0 - e2) + height_km) * lat.sin();
    let r = p.hypot(zc);
    let lat_gc = (zc / r).asin();
    let (ct, st) = ((std::f64::consts::FRAC_PI_2 - lat_gc).cos(), (std::f64::consts::FRAC_PI_2 - lat_gc).sin()); // colatitude
    let dt = year - EPOCH;
    let c = coefficients();
    // Schmidt semi-normalised associated Legendre functions of cos(colatitude) and their derivatives in colatitude
    let mut pp = [[0.0f64; NMAX + 1]; NMAX + 1];
    let mut dp = [[0.0f64; NMAX + 1]; NMAX + 1];
    pp[0][0] = 1.0;
    for n in 1..=NMAX {
        for m in 0..=n {
            if n == m {
                if n == 1 { pp[1][1] = st; dp[1][1] = ct; }
                else {
                    let k = ((2 * n - 1) as f64 / (2 * n) as f64).sqrt();
                    pp[n][n] = k * st * pp[n - 1][n - 1];
                    dp[n][n] = k * (st * dp[n - 1][n - 1] + ct * pp[n - 1][n - 1]);
                }
            } else {
                let (nn, mm) = (n as f64, m as f64);
                let den = (nn * nn - mm * mm).sqrt();
                let a = (2.0 * nn - 1.0) / den;
                let b = (((nn - 1.0) * (nn - 1.0) - mm * mm).max(0.0)).sqrt() / den;
                let (p2, d2) = if n >= 2 && m <= n - 2 { (pp[n - 2][m], dp[n - 2][m]) } else { (0.0, 0.0) };
                pp[n][m] = a * ct * pp[n - 1][m] - b * p2;
                dp[n][m] = a * (ct * dp[n - 1][m] - st * pp[n - 1][m]) - b * d2;
            }
        }
    }
    let (mut br, mut bt, mut bp) = (0.0, 0.0, 0.0);
    for n in 1..=NMAX {
        let ar = (RE_KM / r).powi(n as i32 + 2);
        for m in 0..=n {
            let k = c[n][m];
            let (g, h) = (k.g + dt * k.gd, k.h + dt * k.hd);
            let mf = m as f64;
            let (cm, sm) = ((mf * lon).cos(), (mf * lon).sin());
            br += (n as f64 + 1.0) * ar * (g * cm + h * sm) * pp[n][m];
            bt -= ar * (g * cm + h * sm) * dp[n][m];
            bp += ar * mf * (g * sm - h * cm) * pp[n][m] / st;
        }
    }
    // geocentric north, east, down, then rotated to the geodetic frame
    let (xg, yg, zg) = (-bt, bp, -br);
    let psi = lat_gc - lat;
    Some(Field { x: xg * psi.cos() - zg * psi.sin(), y: yg, z: xg * psi.sin() + zg * psi.cos() })
}

/// The magnetic declination at the surface, degrees, east positive; None outside the model's years.
pub fn declination_deg(lat_deg: f64, lon_east_deg: f64, unix_secs: f64) -> Option<f64> {
    field(lat_deg, lon_east_deg, 0.0, decimal_year(unix_secs)).map(|f| f.declination_deg())
}

/// What the page says: the size and the direction, rounded to a tenth of a degree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Declination {
    /// East positive, rounded to 0.1.
    pub deg: f64,
}

impl Declination {
    pub fn new(deg: f64) -> Declination { Declination { deg: (deg * 10.0).round() / 10.0 } }
    /// The size and the side of true north seen from a compass's north: an east declination puts true north WEST of the needle, a west one EAST of it.
    pub fn describe(&self) -> (f64, &'static str) { (self.deg.abs(), if self.deg >= 0.0 { "west" } else { "east" }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_VALUES: &str = include_str!("../data/WMM2025_TestValues.txt");

    /// A Unix time for a decimal year of the test file (they are all in 2025 and 2027.5..., so the calendar conversion is checked at the same time).
    fn year_to_unix(year: f64) -> f64 {
        let y = year.floor() as i64;
        let days_in = |yy: i64| if (yy % 4 == 0 && yy % 100 != 0) || yy % 400 == 0 { 366.0 } else { 365.0 };
        let mut d = 0.0;
        for yy in 1970..y { d += days_in(yy); }
        (d + (year - y as f64) * days_in(y)) * 86400.0
    }

    #[test]
    fn the_decimal_year_of_a_time_is_the_calendar_one() {
        assert!((decimal_year(year_to_unix(2025.0)) - 2025.0).abs() < 1e-9);
        assert!((decimal_year(year_to_unix(2026.5)) - 2026.5).abs() < 1e-6);
        // 2027-01-01 00:00 UTC
        assert!((decimal_year(1_798_761_600.0) - 2027.0).abs() < 1e-9);
        // a leap year: 2028-07-01 is day 182 of 366
        assert!((decimal_year(year_to_unix(2028.0) + 182.0 * 86400.0) - (2028.0 + 182.0 / 366.0)).abs() < 1e-9);
    }

    #[test]
    fn every_noaa_test_value_is_reproduced() {
        let mut n = 0;
        for line in TEST_VALUES.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let f: Vec<f64> = line.split_whitespace().map(|s| s.parse().unwrap()).collect();
            let (year, alt, lat, lon) = (f[0], f[1], f[2], f[3]);
            let got = field(lat, lon, alt, year).unwrap();
            let want_decl = f[4];
            let mut dd = got.declination_deg() - want_decl;
            if dd > 180.0 { dd -= 360.0 } else if dd < -180.0 { dd += 360.0 }
            assert!(dd.abs() < 0.01, "declination at ({lat}, {lon}), {alt} km, {year}: got {} want {want_decl}", got.declination_deg());
            assert!((got.inclination_deg() - f[5]).abs() < 0.01, "inclination at ({lat}, {lon}): got {} want {}", got.inclination_deg(), f[5]);
            assert!((got.x - f[7]).abs() < 1.0 && (got.y - f[8]).abs() < 1.0 && (got.z - f[9]).abs() < 1.0, "X, Y, Z at ({lat}, {lon}): got {got:?} want {} {} {}", f[7], f[8], f[9]);
            n += 1;
        }
        assert_eq!(n, 100, "the test file has 100 values");
    }

    #[test]
    fn outside_the_model_years_there_is_no_answer() {
        assert!(field(40.0, -100.0, 0.0, 2024.9).is_none());
        assert!(field(40.0, -100.0, 0.0, 2030.1).is_none());
        assert!(field(f64::NAN, 0.0, 0.0, 2026.0).is_none());
        assert!(declination_deg(40.0, -100.0, year_to_unix(2026.0)).is_some());
    }

    #[test]
    fn the_poles_do_not_divide_by_zero() {
        for lat in [90.0, -90.0] {
            let d = declination_deg(lat, 10.0, year_to_unix(2026.0)).unwrap();
            assert!(d.is_finite());
        }
    }

    #[test]
    fn the_words_follow_the_sign() {
        assert_eq!(Declination::new(12.34).describe(), (12.3, "west"));
        assert_eq!(Declination::new(-5.04).describe(), (5.0, "east"));
        assert_eq!(Declination::new(0.0).describe().0, 0.0);
    }

    /// The coefficients are valid for five years, and NOAA publishes the next model in the December before its epoch. From a year before the end this
    /// test fails, on purpose: refresh `data/WMM2025.COF` and `data/WMM2025_TestValues.txt` from
    /// <https://www.ncei.noaa.gov/products/world-magnetic-model>, change `EPOCH`, `VALID_TO` and the file names, then NOTICE.md.
    #[test]
    fn the_coefficients_are_refreshed_a_year_before_they_expire() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        assert!(decimal_year(now) < REFRESH_BY_YEAR, "the World Magnetic Model coefficients expire at {VALID_TO}: time to take the next model from NOAA (see this test's comment)");
    }
}
