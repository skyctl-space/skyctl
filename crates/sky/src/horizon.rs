//! The observer's horizon: hour angle, altitude and azimuth (geometric, no refraction).

use crate::time::gast_deg;

/// An observer. Latitude in degrees (north positive), longitude in degrees EAST positive (a site in the Americas has a negative longitude).
/// Height is not used (a stellar altitude does not depend on it, the Sun's and the Moon's parallax from a mountain top is below an arcsecond).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Site {
    pub lat_deg: f64,
    pub lon_east_deg: f64,
}

impl Site {
    pub fn new(lat_deg: f64, lon_east_deg: f64) -> Site {
        Site {
            lat_deg,
            lon_east_deg,
        }
    }
}

/// Wrap an angle in degrees to [-180, 180).
pub fn wrap180(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

/// Local hour angle in degrees, -180 to 180 (positive west of the meridian: the object has transited) of an apparent right ascension in hours.
pub fn hour_angle_deg(ra_apparent_hours: f64, unix: f64, site: Site) -> f64 {
    wrap180(gast_deg(unix) + site.lon_east_deg - ra_apparent_hours * 15.0)
}

/// Altitude and azimuth in degrees (azimuth from north through east, 0 to 360) of an apparent place of date (RA in hours, Dec in degrees). Geometric:
/// no refraction (it is 34 arcminutes at the horizon, 1 arcminute at 45 degrees altitude).
pub fn alt_az(ra_apparent_hours: f64, dec_apparent_deg: f64, unix: f64, site: Site) -> (f64, f64) {
    let ha = hour_angle_deg(ra_apparent_hours, unix, site).to_radians();
    let (lat, dec) = (site.lat_deg.to_radians(), dec_apparent_deg.to_radians());
    let alt = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos())
        .clamp(-1.0, 1.0)
        .asin();
    let az =
        (-ha.sin() * dec.cos()).atan2(dec.sin() * lat.cos() - dec.cos() * lat.sin() * ha.cos());
    (alt.to_degrees(), az.to_degrees().rem_euclid(360.0))
}

/// Altitude only, in degrees.
pub fn altitude(ra_apparent_hours: f64, dec_apparent_deg: f64, unix: f64, site: Site) -> f64 {
    let ha = hour_angle_deg(ra_apparent_hours, unix, site).to_radians();
    let (lat, dec) = (site.lat_deg.to_radians(), dec_apparent_deg.to_radians());
    (lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

/// The inverse: the apparent place (RA hours, Dec degrees) at an altitude and azimuth.
pub fn radec_from_altaz(alt_deg: f64, az_deg: f64, unix: f64, site: Site) -> (f64, f64) {
    let (alt, az, lat) = (
        alt_deg.to_radians(),
        az_deg.to_radians(),
        site.lat_deg.to_radians(),
    );
    let dec = (lat.sin() * alt.sin() + lat.cos() * alt.cos() * az.cos())
        .clamp(-1.0, 1.0)
        .asin();
    let ha =
        (-az.sin() * alt.cos()).atan2(alt.sin() * lat.cos() - alt.cos() * lat.sin() * az.cos());
    let ra = (gast_deg(unix) + site.lon_east_deg - ha.to_degrees()).rem_euclid(360.0) / 15.0;
    (ra, dec.to_degrees())
}
