//! Whether an eclipse of the Sun is possible, from the ephemeris: the Sun and Moon's separation as the observer sees it, and how much of the
//! Sun the Moon would cover if the ephemeris were exact.
//!
//! The Sun comes from VSOP87 and the Moon from ELP2000-82B (`ephemeris`, a fraction of an arcsecond each), seen from the observer on the WGS84
//! ellipsoid, the parallax of both included. The Moon moves about 0.55 arcsecond a second against the Sun, so what is left of the error in the contact
//! times is the inputs: the clock (UTC to a second), the site (a kilometre is 0.5 arcsecond at the Moon, one second), the lunar radius (the limb has
//! mountains and valleys: the radius of the mean limb is a convention, NASA uses two) and the Sun's (959.63 arcseconds at 1 AU). The measured
//! differences against NASA's published Dallas contact times of 2024 and Besselian elements are in `docs/reference/eclipse-accuracy.md`; before (the
//! Sun from Meeus chapter 25, the Moon from the 60 terms of chapter 47, a spherical Earth, no Sun parallax) they were 40 to 66 seconds.

use crate::bodies::{self, MOON_K};
use crate::ephemeris;
use crate::solar;

/// How far the Sun to Moon separation may be wrong (degrees) before the "possible" gate refuses: much more than the ephemeris' own error (a fraction of an
/// arcsecond), because a site typed in 100 km off or a clock two minutes out each move it by about 0.015 degree, and a false "no eclipse" warning in a
/// real one is worse than a loose gate.
pub const EPHEMERIS_ERROR_DEG: f64 = 0.1;

/// How well `next_eclipse` finds the contact times when the clock, the site and the lunar radius are right (seconds): see the accuracy table.
pub const CONTACT_ACCURACY_S: f64 = 3.0;

/// The ratio of the Moon's radius to the Earth's for the inner contacts (totality or the ring): NASA's "umbral" k of 0.272281, the radius of the lunar
/// limb through its valleys; the mean k of the IAU (0.2725076, `MOON_K`) is for the outer contacts, the magnitude and the obscuration.
pub const MOON_K_INNER: f64 = 0.272281;

/// The Sun's angular radius at 1 AU in arcseconds.
const SUN_RADIUS_1AU_ARCSEC: f64 = 959.63;
const AU_KM: f64 = 149_597_870.7;
const EARTH_EQUATORIAL_RADIUS_KM: f64 = 6378.137;

/// Which ephemeris a forecast uses: the precise one, or the one before it for a regression comparison.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// VSOP87 and ELP2000-82B, the observer on the ellipsoid, the Sun's parallax in.
    Precise,
    /// Meeus chapter 25 (Sun, geocentric) and chapter 47 (Moon), a spherical Earth: 40 to 66 seconds late at Dallas in 2024.
    Meeus,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Forecast {
    /// The Sun to Moon separation seen from the observer (degrees).
    pub separation_deg: f64,
    pub sun_radius_deg: f64,
    pub moon_radius_deg: f64,
    /// The Moon's radius for the inner contacts (degrees), the smaller radius of its limb valleys (`MOON_K_INNER`).
    pub moon_inner_radius_deg: f64,
    /// The fraction of the Sun's diameter the Moon covers (0 when apart), as the ephemeris has it.
    pub magnitude: f64,
    /// The fraction of the Sun's disc the Moon covers, as the ephemeris has it.
    pub obscuration: f64,
    /// An eclipse can be going on: the discs touch or are within the ephemeris' error of touching.
    pub possible: bool,
}

/// Day of the year (1 = January 1) of a Unix time, UTC.
pub fn day_of_year(unix_secs: f64) -> u32 {
    let z = (unix_secs / 86400.0).floor() as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // days since March 1
    let y = yoe + era * 400 + if doy >= 306 { 1 } else { 0 };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let jan_feb = if leap { 60 } else { 59 };
    (if doy >= 306 { doy - 306 + 1 } else { doy + jan_feb + 1 }) as u32
}

/// The fraction of a disc of radius `rs` covered by a disc of radius `rm` whose centre is `d` away (all in one unit).
pub fn overlap_fraction(d: f64, rs: f64, rm: f64) -> f64 {
    if d >= rs + rm { return 0.0; }
    if d <= (rm - rs).abs() { return if rm >= rs { 1.0 } else { (rm * rm) / (rs * rs) }; }
    let a = rs * rs * ((d * d + rs * rs - rm * rm) / (2.0 * d * rs)).clamp(-1.0, 1.0).acos();
    let b = rm * rm * ((d * d + rm * rm - rs * rs) / (2.0 * d * rm)).clamp(-1.0, 1.0).acos();
    let c = 0.5 * ((-d + rs + rm) * (d + rs - rm) * (d - rs + rm) * (d + rs + rm)).max(0.0).sqrt();
    ((a + b - c) / (std::f64::consts::PI * rs * rs)).clamp(0.0, 1.0)
}

/// The forecast for an observer at `latitude_deg`, `longitude_east_deg` at `unix_secs` (sea level). The engine asks for it with every frame and the
/// answer moves by half an arcsecond in a second, so the answer for the whole second is kept (`next_eclipse` solves the contacts with `forecast_with`,
/// which is exact in time).
pub fn forecast(unix_secs: f64, latitude_deg: f64, longitude_east_deg: f64) -> Forecast {
    thread_local! { static LAST: std::cell::Cell<Option<(i64, u64, u64, Forecast)>> = const { std::cell::Cell::new(None) }; }
    let second = unix_secs.floor() as i64;
    let (la, lo) = (latitude_deg.to_bits(), longitude_east_deg.to_bits());
    LAST.with(|c| match c.get() {
        Some((s, a, b, f)) if s == second && a == la && b == lo => f,
        _ => {
            let f = forecast_with(Model::Precise, second as f64 + 0.5, latitude_deg, longitude_east_deg);
            c.set(Some((second, la, lo, f)));
            f
        }
    })
}

/// The forecast with a chosen ephemeris (`Model::Meeus` is the one before VSOP87 and ELP2000-82B, for comparison).
pub fn forecast_with(model: Model, unix_secs: f64, latitude_deg: f64, longitude_east_deg: f64) -> Forecast {
    let (sep, rs, rm, rm_inner) = match model {
        Model::Precise => {
            let a = ephemeris::apparent(unix_secs);
            let obs = ephemeris::observer(latitude_deg, longitude_east_deg, 0.0, a.gast);
            let sun = [a.sun[0] - obs[0], a.sun[1] - obs[1], a.sun[2] - obs[2]];
            let moon = [a.moon[0] - obs[0], a.moon[1] - obs[1], a.moon[2] - obs[2]];
            let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let rs = SUN_RADIUS_1AU_ARCSEC / (norm(sun) / AU_KM) / 3600.0;
            let moon_radius = |k: f64| (k * EARTH_EQUATORIAL_RADIUS_KM / norm(moon)).asin().to_degrees();
            (ephemeris::separation_deg(sun, moon), rs, moon_radius(MOON_K), moon_radius(MOON_K_INNER))
        }
        Model::Meeus => {
            let (sra, sdec) = solar::sun_equatorial_meeus25(unix_secs);
            let (mra, mdec, dist) = bodies::moon_topocentric_meeus47(unix_secs, latitude_deg, longitude_east_deg);
            let sep = solar::angular_separation_deg(sra, sdec, mra, mdec);
            let rs = solar::angular_radius_arcsec(day_of_year(unix_secs)) / 3600.0;
            let moon_radius = |k: f64| (k / dist).asin().to_degrees();
            (sep, rs, moon_radius(MOON_K), moon_radius(MOON_K_INNER))
        }
    };
    Forecast {
        separation_deg: sep,
        sun_radius_deg: rs,
        moon_radius_deg: rm,
        moon_inner_radius_deg: rm_inner,
        magnitude: ((rs + rm - sep) / (2.0 * rs)).max(0.0),
        obscuration: overlap_fraction(sep, rs, rm),
        possible: sep < rs + rm + EPHEMERIS_ERROR_DEG,
    }
}

/// One eclipse as seen from a place: when it starts, how deep it gets and when it ends (Unix seconds, UTC).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Circumstances {
    /// `partial`, `total` (the Moon covers the Sun) or `annular` (a ring is left).
    pub kind: &'static str,
    /// First contact: the Moon's disc touches the Sun's.
    pub c1: f64,
    /// Second and third contact: totality (or the ring) begins and ends. None for a partial eclipse.
    pub c2: Option<f64>,
    pub max: f64,
    pub c3: Option<f64>,
    /// Fourth contact: the last touch.
    pub c4: f64,
    pub max_magnitude: f64,
    pub max_obscuration: f64,
    /// The Sun's height above the horizon at the middle, degrees (geometric, no refraction).
    pub sun_altitude_deg: f64,
}

impl Circumstances {
    /// Seconds of totality (or of the ring), when there is any.
    pub fn totality_s(&self) -> Option<f64> {
        self.c2.zip(self.c3).map(|(a, b)| b - a)
    }
}

/// The next eclipse of the Sun at a place within `days` of `from_unix` that is above the horizon at its middle, with its contact times, or None.
/// The contact times are good to about `CONTACT_ACCURACY_S` when the clock, the site and the lunar radius are right (see above).
pub fn next_eclipse(from_unix: f64, days: f64, latitude_deg: f64, longitude_east_deg: f64) -> Option<Circumstances> {
    next_eclipse_with(Model::Precise, from_unix, days, latitude_deg, longitude_east_deg)
}

/// `next_eclipse` with a chosen ephemeris (`Model::Meeus` for the comparison with the one before).
pub fn next_eclipse_with(model: Model, from_unix: f64, days: f64, latitude_deg: f64, longitude_east_deg: f64) -> Option<Circumstances> {
    let f = |t: f64| forecast_with(model, t, latitude_deg, longitude_east_deg);
    let end = from_unix + days * 86400.0;
    let mut t = from_unix;
    while t < end {
        // far from the Sun the cheap series is enough (its 0.01 degree error is far inside the margins below), and the search is mostly far
        let far = forecast_with(Model::Meeus, t, latitude_deg, longitude_east_deg);
        let reach = far.sun_radius_deg + far.moon_radius_deg;
        if far.separation_deg > reach + 0.3 {
            // the Moon gains at most 0.7 degree an hour on the Sun: jump over the time it cannot have arrived
            t += ((far.separation_deg - reach - 0.2) / 0.7 * 3600.0).max(600.0);
            continue;
        }
        let now = f(t);
        let reach = now.sun_radius_deg + now.moon_radius_deg;
        if now.separation_deg > reach + 0.2 {
            t += ((now.separation_deg - reach - 0.1) / 0.7 * 3600.0).max(600.0);
            continue;
        }
        // near the Sun: the closest approach within the next few hours (the separation is V shaped there)
        let (mut lo, mut hi) = (t - 3.0 * 3600.0, t + 4.0 * 3600.0);
        for _ in 0..60 {
            let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if f(m1).separation_deg < f(m2).separation_deg { hi = m2 } else { lo = m1 }
        }
        let tm = 0.5 * (lo + hi);
        let at_max = f(tm);
        let (rs, rm) = (at_max.sun_radius_deg, at_max.moon_radius_deg);
        let (alt, _) = {
            let (ra, dec) = solar::sun_equatorial(tm);
            solar::alt_az(ra, dec, tm, latitude_deg, longitude_east_deg)
        };
        if at_max.separation_deg >= rs + rm || alt <= 0.0 {
            t = tm + 6.0 * 3600.0; // no eclipse here, or the Sun is down at its middle
            continue;
        }
        // the times the separation crosses a radius sum (contacts 1 and 4) or a radius difference (2 and 3)
        let crossing = |from: f64, to: f64, inner: bool| -> f64 {
            let g = |t: f64| { let x = f(t); x.separation_deg - if inner { (x.moon_inner_radius_deg - x.sun_radius_deg).abs() } else { x.sun_radius_deg + x.moon_radius_deg } };
            let (mut a, mut b) = (from, to); // g(a) and g(b) have opposite signs
            let ga = g(a);
            for _ in 0..50 {
                let m = 0.5 * (a + b);
                if (g(m) > 0.0) == (ga > 0.0) { a = m } else { b = m }
            }
            0.5 * (a + b)
        };
        let c1 = crossing(tm - 5.0 * 3600.0, tm, false);
        let c4 = crossing(tm, tm + 5.0 * 3600.0, false);
        let (rm_inner, inner) = (at_max.moon_inner_radius_deg, (at_max.moon_inner_radius_deg - rs).abs());
        let (kind, c2, c3) = if at_max.separation_deg < inner {
            (if rm_inner >= rs { "total" } else { "annular" }, Some(crossing(c1, tm, true)), Some(crossing(tm, c4, true)))
        } else {
            ("partial", None, None)
        };
        return Some(Circumstances { kind, c1, c2, max: tm, c3, c4, max_magnitude: at_max.magnitude, max_obscuration: at_max.obscuration, sun_altitude_deg: alt });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unix seconds of a UTC date and time.
    fn unix(y: i64, m: i64, d: i64, h: f64) -> f64 {
        let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
        let era = y2.div_euclid(400);
        let yoe = y2.rem_euclid(400);
        let doy = (153 * m2 + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        ((era * 146097 + doe - 719468) as f64) * 86400.0 + h * 3600.0
    }

    /// Published contact times for Dallas (32.777 N, 96.797 W) on 2024-04-08, in CDT = UTC - 5: partial begins 12:23:18, totality 13:40:43 to 13:44:34
    /// with the middle at 13:42:39, partial ends 15:02:41 (NASA's, whole seconds, from a Delta T of 70.6 s where the real TT - UT1 was about 69.2).
    const DALLAS_2024: [(f64, f64, f64, &str); 5] = [(17.0, 23.0, 18.0, "c1"), (18.0, 40.0, 43.0, "c2"), (18.0, 42.0, 39.0, "max"), (18.0, 44.0, 34.0, "c3"), (20.0, 2.0, 41.0, "c4")];

    fn dallas_errors(model: Model) -> Vec<(f64, &'static str)> {
        let c = next_eclipse_with(model, unix(2024, 3, 1, 0.0), 60.0, 32.777, -96.797).expect("an eclipse");
        let got = [c.c1, c.c2.unwrap(), c.max, c.c3.unwrap(), c.c4];
        DALLAS_2024.iter().zip(got).map(|(&(h, m, sec, name), g)| (g - (unix(2024, 4, 8, 0.0) + h * 3600.0 + m * 60.0 + sec), name)).collect()
    }

    #[test]
    fn the_contact_times_at_dallas_in_2024_are_within_two_seconds_of_the_published_ones() {
        for (err, name) in dallas_errors(Model::Precise) {
            eprintln!("{name}: {err:+.1} s from the published time");
            assert!(err.abs() < 2.5, "{name} is {err:+.1} s from the published time");
        }
        let c = next_eclipse(unix(2024, 3, 1, 0.0), 60.0, 32.777, -96.797).unwrap();
        assert_eq!(c.kind, "total");
        let tot = c.totality_s().unwrap();
        eprintln!("totality {tot:.1} s (published 231 s)");
        assert!((tot - 231.0).abs() < 2.5, "totality {tot} s");
    }

    /// What this replaced: the Sun from Meeus chapter 25 and the Moon from the 60 terms of chapter 47 put every Dallas contact 40 to 66 seconds late.
    #[test]
    fn the_old_series_were_tens_of_seconds_late_at_dallas() {
        for (err, name) in dallas_errors(Model::Meeus) {
            eprintln!("old model, {name}: {err:+.1} s");
            assert!(err > 25.0 && err < 80.0, "{name}: {err:+.1} s");
        }
    }

    /// NASA's greatest eclipse of 2027 Aug 2 (https://eclipse.gsfc.nasa.gov/SEbeselm/SEbeselm2001/SE2027Aug02Tbeselm.html): 25 30.3 N 33 11.0 E, central duration
    /// 6 min 22.6 s, at 10:07:49.4 TDT (NASA's 10:06:37.7 UT uses their predicted Delta T of 71.7 s; the clock time is TT - 69.184 s = 10:06:40.2 UTC). This
    /// replaces the "10:07:50 UT" of the issue, which is the TDT.
    #[test]
    fn the_2027_august_total_eclipse_is_found_where_and_when_nasa_puts_its_greatest_point() {
        let c = next_eclipse(unix(2027, 7, 1, 0.0), 60.0, 25.0 + 30.3 / 60.0, 33.0 + 11.0 / 60.0).expect("an eclipse");
        let want = unix(2027, 8, 2, 10.0) + 6.0 * 60.0 + 40.2;
        eprintln!("2027 Aug 2: {} {:.1} s, middle {:+.1} s from 10:06:40.2 UTC", c.kind, c.totality_s().unwrap_or(0.0), c.max - want);
        assert_eq!(c.kind, "total");
        assert!((c.totality_s().unwrap() - 382.6).abs() < 2.5, "totality {:?} s, published 382.6", c.totality_s());
        assert!((c.max - want).abs() < 3.0, "middle {:+.1} s from NASA's greatest eclipse", c.max - want);
    }

    /// NASA's greatest eclipse of the annular eclipse of 2027 Feb 6 (https://eclipse.gsfc.nasa.gov/SEbeselm/SEbeselm2001/SE2027Feb06Abeselm.html): 31 18.2 S
    /// 48 28.1 W, central duration 7 min 50.9 s, 16:00:47.3 TDT = 15:59:38.1 UTC (NASA's 15:59:35.7 UT is for their Delta T of 71.6 s).
    #[test]
    fn the_2027_february_annular_eclipse_is_found_where_and_when_nasa_puts_its_greatest_point() {
        let c = next_eclipse(unix(2027, 1, 1, 0.0), 60.0, -(31.0 + 18.2 / 60.0), -(48.0 + 28.1 / 60.0)).expect("an eclipse");
        let want = unix(2027, 2, 6, 15.0) + 59.0 * 60.0 + 38.1;
        eprintln!("2027 Feb 6: {} {:.1} s, middle {:+.1} s from 15:59:38.1 UTC", c.kind, c.totality_s().unwrap_or(0.0), c.max - want);
        assert_eq!(c.kind, "annular");
        assert!((c.totality_s().unwrap() - 470.9).abs() < 3.0, "ring lasts {:?} s, published 470.9", c.totality_s());
        assert!((c.max - want).abs() < 3.0, "middle {:+.1} s from NASA's greatest eclipse", c.max - want);
    }

    #[test]
    fn no_eclipse_is_found_where_there_is_none_and_the_search_is_quick() {
        // London on 2024-04-08 is outside the path (a partial eclipse is not visible there: the Moon's shadow misses it by far)
        assert!(next_eclipse(unix(2024, 4, 1, 0.0), 14.0, 51.5, -0.1).is_none());
        let t0 = std::time::Instant::now();
        let c = next_eclipse(unix(2026, 12, 1, 0.0), 400.0, 40.0, -3.7);
        assert!(t0.elapsed().as_secs_f64() < 2.0, "a year of search took {:?}", t0.elapsed());
        eprintln!("next from mid-latitude Spain: {:?}", c.map(|c| (c.kind, c.max_obscuration)));
    }

    #[test]
    fn the_day_of_the_year_is_right_across_a_leap_year() {
        assert_eq!(day_of_year(unix(2027, 1, 1, 12.0)), 1);
        assert_eq!(day_of_year(unix(2027, 2, 28, 0.0)), 59);
        assert_eq!(day_of_year(unix(2027, 3, 1, 0.0)), 60);
        assert_eq!(day_of_year(unix(2028, 3, 1, 0.0)), 61);
        assert_eq!(day_of_year(unix(2027, 8, 2, 10.0)), 214);
        assert_eq!(day_of_year(unix(2026, 12, 31, 23.0)), 365);
        assert_eq!(day_of_year(unix(2028, 12, 31, 23.0)), 366);
    }

    #[test]
    fn two_discs_cover_each_other_by_the_lens_between_them() {
        assert_eq!(overlap_fraction(10.0, 1.0, 1.0), 0.0);
        assert_eq!(overlap_fraction(0.0, 1.0, 1.1), 1.0);
        assert!((overlap_fraction(0.0, 1.0, 0.5) - 0.25).abs() < 1e-9);
        // two equal discs a radius apart overlap by 39.1 percent of one
        assert!((overlap_fraction(1.0, 1.0, 1.0) - 0.3910).abs() < 1e-3);
    }

    /// NASA/Espenak's circumstances of the total eclipse of 2024 April 8 (https://eclipse.gsfc.nasa.gov/SEbeselm/SEbeselm2001/SE2024Apr08Tbeselm.html):
    /// greatest eclipse at 18:18:29.0 TDT = 18:17:19.8 UTC at 25 17.2 N 104 08.3 W (the Sun 69.8 degrees up), where the Moon's disc is centred on the
    /// Sun's (gamma 0.3431) and the magnitude is 1.0566, the ratio of the Moon's umbral radius (k 0.272281) to the Sun's.
    #[test]
    fn the_precise_series_finds_the_greatest_eclipse_of_2024_where_and_when_nasa_says() {
        let t0 = unix(2024, 4, 8, 18.0) + 17.0 * 60.0 + 19.8;
        let (lat, lon) = (25.0 + 17.2 / 60.0, -(104.0 + 8.3 / 60.0));
        let f = forecast(t0, lat, lon);
        eprintln!("at greatest eclipse: separation {:.5} deg, sun {:.4}, moon {:.4}, inner ratio {:.4}", f.separation_deg, f.sun_radius_deg, f.moon_radius_deg, f.moon_inner_radius_deg / f.sun_radius_deg);
        // the discs are concentric to 3.6 arcseconds (the published position is only to 0.1 arcminute)
        assert!(f.separation_deg < 0.001, "{f:?}");
        let ratio = f.moon_inner_radius_deg / f.sun_radius_deg;
        assert!((ratio - 1.0566).abs() < 0.0004, "diameter ratio {ratio}");
        let mut best = (f64::MAX, 0.0);
        for k in -30..=30 {
            let t = t0 + k as f64;
            let d = forecast(t, lat, lon).separation_deg;
            if d < best.0 { best = (d, k as f64); }
        }
        eprintln!("closest approach {:.5} deg at {:+} s from the published time", best.0, best.1);
        assert!(best.1.abs() <= 3.0, "closest approach {:+} s from NASA's time", best.1);
    }

    #[test]
    fn the_ephemeris_says_an_eclipse_is_possible_at_the_great_american_eclipse_and_not_at_a_full_moon() {
        // 2024-04-08 totality crossed Texas about 18:40 UTC; a few degrees of error in the series are fine for a gate
        let f = forecast(unix(2024, 4, 8, 18.7), 32.8, -96.8);
        assert!(f.possible && f.separation_deg < 0.8, "{f:?}");
        assert!(f.obscuration > 0.5, "{f:?}");
        // a full Moon (2024-04-24) is on the other side of the sky
        let f = forecast(unix(2024, 4, 24, 23.8), 32.8, -96.8);
        assert!(!f.possible && f.separation_deg > 150.0, "{f:?}");
        // and an ordinary new Moon a month later passes a few degrees from the Sun
        let f = forecast(unix(2024, 5, 8, 3.0), 32.8, -96.8);
        assert!(!f.possible, "{f:?}");
    }
}
