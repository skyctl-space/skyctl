//! The phase of the Moon: how much of its disc is lit and whether it is growing. Pure: a function of a Unix time (UTC). The Moon's place is the one of
//! `skyctl-tracking` (ELP2000-82B), the Sun's longitude comes from the Sun's apparent place of that crate: no second model.
//!
//! Meeus chapter 48: the phase angle `i` from `tan i = R sin(psi) / (Delta - R cos(psi))` (`psi` the geocentric elongation, `R` the Earth-Sun and `Delta` the
//! Earth-Moon distance) and the lit fraction `k = (1 + cos i) / 2`. Good to a thousandth of the disc, which is far under what a person judges by eye.

use skyctl_tracking::lunar::geocentric;
use skyctl_tracking::solar::sun_equatorial;

/// One astronomical unit in kilometres.
const AU_KM: f64 = 149_597_870.7;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MoonPhase {
    /// The lit fraction of the disc, 0 (new) to 1 (full).
    pub illuminated: f64,
    /// The Moon's elongation from the Sun in degrees, 0 to 180 (geocentric).
    pub elongation_deg: f64,
    /// The Moon's eastward angle from the Sun along the ecliptic, 0 to 360: 0 new, 90 first quarter, 180 full, 270 last quarter.
    pub age_deg: f64,
    /// Growing (between new and full).
    pub waxing: bool,
}

impl MoonPhase {
    /// The word of the phase: `new`, `waxing_crescent`, `first_quarter`, `waxing_gibbous`, `full`, `waning_gibbous`, `last_quarter`, `waning_crescent`.
    pub fn name(&self) -> &'static str {
        let a = self.age_deg;
        let near = |c: f64| (a - c).abs() < 5.0 || (a - c).abs() > 355.0;
        if near(0.0) {
            "new"
        } else if near(90.0) {
            "first_quarter"
        } else if near(180.0) {
            "full"
        } else if near(270.0) {
            "last_quarter"
        } else if a < 90.0 {
            "waxing_crescent"
        } else if a < 180.0 {
            "waxing_gibbous"
        } else if a < 270.0 {
            "waning_gibbous"
        } else {
            "waning_crescent"
        }
    }
}

pub fn moon_phase(unix: f64) -> MoonPhase {
    let (mlon, mlat, dist_km) = geocentric(unix);
    // the Sun's ecliptic longitude from its apparent place of date (the obliquity of date, to a hundredth of a degree)
    let (sra, sdec) = sun_equatorial(unix);
    let t = (unix / 86400.0 + 2440587.5 - 2451545.0) / 36525.0;
    let eps = (23.4392911 - 0.0130042 * t).to_radians();
    let (ra, dec) = ((sra * 15.0).to_radians(), sdec.to_radians());
    let slon = (ra.sin() * eps.cos() + dec.tan() * eps.sin()).atan2(ra.cos()).to_degrees().rem_euclid(360.0);
    let age = (mlon - slon).rem_euclid(360.0);
    let psi = (mlat.to_radians().cos() * (age.to_radians()).cos()).clamp(-1.0, 1.0).acos();
    let r = AU_KM;
    let i = (r * psi.sin()).atan2(dist_km - r * psi.cos());
    MoonPhase { illuminated: (1.0 + i.cos()) / 2.0, elongation_deg: psi.to_degrees(), age_deg: age, waxing: age < 180.0 }
}
