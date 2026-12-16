//! Angular separation, and the distance of an object from the Sun and the Moon (the Sun guard).

use crate::horizon::Site;
use crate::target::Target;
use skyctl_tracking::bodies::Body;

/// The angle between two places (RA in hours, Dec in degrees) in degrees, 0 to 180, accurate at any size (the arc tangent form, not the arc cosine,
/// which loses everything under about 0.01 degree).
pub fn separation_deg(ra1_hours: f64, dec1_deg: f64, ra2_hours: f64, dec2_deg: f64) -> f64 {
    let (a1, d1, a2, d2) = (
        (ra1_hours * 15.0).to_radians(),
        dec1_deg.to_radians(),
        (ra2_hours * 15.0).to_radians(),
        dec2_deg.to_radians(),
    );
    let dra = a2 - a1;
    let y = ((d2.cos() * dra.sin()).powi(2)
        + (d1.cos() * d2.sin() - d1.sin() * d2.cos() * dra.cos()).powi(2))
    .sqrt();
    let x = d1.sin() * d2.sin() + d1.cos() * d2.cos() * dra.cos();
    y.atan2(x).to_degrees()
}

/// The separation of an object from the Sun at `unix`, degrees, both as apparent places of date (the Sun's from `skyctl-tracking`).
pub fn sun_separation_deg(target: Target, site: Site, unix: f64) -> f64 {
    let (ra, dec) = target.apparent(site, unix);
    let (sra, sdec) = Target::Sun.apparent(site, unix);
    separation_deg(ra, dec, sra, sdec)
}

/// The separation of an object from the Moon (topocentric, as the observer sees it) at `unix`, degrees.
pub fn moon_separation_deg(target: Target, site: Site, unix: f64) -> f64 {
    let (ra, dec) = target.apparent(site, unix);
    let (mra, mdec) = Target::Body(Body::Moon).apparent(site, unix);
    separation_deg(ra, dec, mra, mdec)
}
