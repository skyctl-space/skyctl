//! Time: Julian dates, the civil calendar and sidereal time.
//!
//! The time argument everywhere in this crate is a Unix time in seconds, UTC, leap seconds not counted (POSIX), as in `skyctl-tracking`. UT1 is taken
//! equal to UTC (the difference is at most 0.9 s, which is 13.5 arcseconds of Earth rotation, 0.004 degree: below the 0.01 degree budget). TT is
//! UTC + 32.184 s + (TAI - UTC), from `skyctl_tracking::ephemeris::tt_minus_utc`.

use crate::nutation::nutation;

/// Julian date (UTC) of a Unix time.
pub fn jd_utc(unix: f64) -> f64 {
    unix / 86400.0 + 2440587.5
}

/// Julian date in TT of a Unix time (UTC).
pub fn jd_tt(unix: f64) -> f64 {
    jd_utc(unix) + skyctl_tracking::ephemeris::tt_minus_utc(unix) / 86400.0
}

/// Julian centuries of TT from J2000.0.
pub fn centuries_tt(unix: f64) -> f64 {
    (jd_tt(unix) - 2451545.0) / 36525.0
}

/// Greenwich mean sidereal time in degrees, 0 to 360 (IAU 2006: the Earth rotation angle plus the precession polynomial; UT1 = UTC).
pub fn gmst_deg(unix: f64) -> f64 {
    let du = unix / 86400.0 + 2440587.5 - 2451545.0;
    let t = centuries_tt(unix);
    let era_turns = du.fract() + 0.7790572732640 + 0.00273781191135448 * du;
    let poly_arcsec = 0.014506
        + t * (4612.156534
            + t * (1.3915817 + t * (-0.00000044 + t * (-0.000029956 + t * -0.0000000368))));
    (era_turns.rem_euclid(1.0) * 360.0 + poly_arcsec / 3600.0).rem_euclid(360.0)
}

/// Greenwich apparent sidereal time in degrees, 0 to 360: the mean time plus the equation of the equinoxes (nutation in longitude times the cosine of
/// the true obliquity, and the two complementary terms of the IAU 2000 model). This is the angle that goes with a right ascension of date.
pub fn gast_deg(unix: f64) -> f64 {
    let t = centuries_tt(unix);
    let n = nutation(t);
    let om = (125.04452 - 1934.136261 * t).to_radians();
    let eqeq_arcsec = n.dpsi_arcsec * n.true_obliquity(t).cos()
        + 0.00264 * om.sin()
        + 0.000063 * (2.0 * om).sin();
    (gmst_deg(unix) + eqeq_arcsec / 3600.0).rem_euclid(360.0)
}

/// Local apparent sidereal time in hours, 0 to 24, for an east longitude in degrees.
pub fn last_hours(unix: f64, lon_east_deg: f64) -> f64 {
    ((gast_deg(unix) + lon_east_deg) / 15.0).rem_euclid(24.0)
}

/// Unix time (UTC, POSIX) of a civil date and time (proleptic Gregorian). `second` may have a fraction.
pub fn unix_from_civil(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: f64,
) -> f64 {
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    (days * 86400 + hour * 3600 + minute * 60) as f64 + second
}

/// The civil date and time of a Unix time: (year, month, day, hour, minute, second).
pub fn civil_from_unix(unix: f64) -> (i64, i64, i64, i64, i64, f64) {
    let days = (unix / 86400.0).floor() as i64;
    let rem = unix - days as f64 * 86400.0;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let hour = (rem / 3600.0).floor();
    let minute = ((rem - hour * 3600.0) / 60.0).floor();
    (
        year,
        month,
        day,
        hour as i64,
        minute as i64,
        rem - hour * 3600.0 - minute * 60.0,
    )
}

/// The Unix time of local mean solar noon of the UTC date that contains `unix`, for an east longitude: the natural start of a "night" window (the
/// dusk and the dawn of the night that follows are both inside the 24 hours after it).
pub fn local_noon(unix: f64, lon_east_deg: f64) -> f64 {
    let day = (unix / 86400.0).floor();
    day * 86400.0 + 43200.0 - lon_east_deg / 15.0 * 3600.0
}
