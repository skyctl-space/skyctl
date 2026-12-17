//! Forbidden mount positions of an optical setup (issue #430). A train can hit its mount or catch its cables in some positions, and each train
//! does it differently, so the limits are kept in the setup: a lowest altitude and an allowed range of hour angle (east of the meridian is
//! negative). The server judges a Go to against them, the target and the way there; nothing here touches a mount.
//!
//! The way there is a straight line in (hour angle, declination), the two axes of an equatorial mount turning together by the shorter way round,
//! sampled 24 times. That is a model of the slew, not what a controller does (a Sky-Watcher or an OnStep may order its axes otherwise), so a path
//! that passes is not a promise and a path that fails is a refusal on the model's word; the hardware checklist says what a real mount can show.

use serde::{Deserialize, Serialize};

/// How many places along the slew are looked at (besides both ends).
const PATH_STEPS: usize = 24;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MountLimits {
    /// The telescope may not point lower than this (degrees; below the horizon is allowed here, the horizon rule of a Go to is separate).
    #[serde(default)]
    pub min_altitude_deg: Option<f64>,
    /// The allowed hour angle, from and to (hours, -12 to 12, east negative). Both or none.
    #[serde(default)]
    pub ha_min_hours: Option<f64>,
    #[serde(default)]
    pub ha_max_hours: Option<f64>,
}

impl MountLimits {
    pub fn is_empty(&self) -> bool { self.min_altitude_deg.is_none() && self.ha_min_hours.is_none() && self.ha_max_hours.is_none() }

    /// The ranges, or the reason they are wrong. An empty set of limits is none.
    pub fn validate(self) -> Result<Option<Self>, String> {
        if let Some(a) = self.min_altitude_deg {
            if !a.is_finite() || !(-30.0..=85.0).contains(&a) { return Err("the lowest altitude must be between -30 and 85 degrees".into()); }
        }
        match (self.ha_min_hours, self.ha_max_hours) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                if !a.is_finite() || !b.is_finite() || !(-12.0..=12.0).contains(&a) || !(-12.0..=12.0).contains(&b) || a >= b {
                    return Err("the allowed hour angle must run from a smaller to a larger number, both between -12 and 12 hours".into());
                }
            }
            _ => return Err("give both ends of the allowed hour angle, or neither".into()),
        }
        Ok(if self.is_empty() { None } else { Some(self) })
    }
}

/// What a limit said no to.
#[derive(Clone, Debug, PartialEq)]
pub struct Violation {
    /// `"altitude"` or `"hour_angle"`.
    pub what: &'static str,
    /// At the target (`true`) or somewhere on the way (`false`).
    pub at_target: bool,
    /// The altitude (degrees) or the hour angle (hours) that broke it, and the limit it broke.
    pub value: f64,
    pub limit_from: f64,
    pub limit_to: f64,
}

fn wrap12(h: f64) -> f64 {
    let h = h.rem_euclid(24.0);
    if h > 12.0 { h - 24.0 } else { h }
}

fn altitude_deg(ha_hours: f64, dec_deg: f64, lat_deg: f64) -> f64 {
    let (ha, dec, lat) = ((ha_hours * 15.0).to_radians(), dec_deg.to_radians(), lat_deg.to_radians());
    (lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos()).clamp(-1.0, 1.0).asin().to_degrees()
}

/// Is a position `(hour angle in hours, declination)` allowed?
fn place(l: &MountLimits, ha: f64, dec: f64, lat: f64, at_target: bool) -> Result<(), Violation> {
    if let Some(min) = l.min_altitude_deg {
        let alt = altitude_deg(ha, dec, lat);
        if alt < min { return Err(Violation { what: "altitude", at_target, value: alt, limit_from: min, limit_to: min }); }
    }
    if let (Some(a), Some(b)) = (l.ha_min_hours, l.ha_max_hours) {
        if ha < a || ha > b { return Err(Violation { what: "hour_angle", at_target, value: ha, limit_from: a, limit_to: b }); }
    }
    Ok(())
}

/// Judges a slew from `from` (hour angle in hours, declination in degrees; none when the mount's position is not known now) to `to`.
/// The target is judged first, then the way (the straight line described at the top).
pub fn check_slew(l: &MountLimits, from: Option<(f64, f64)>, to: (f64, f64), latitude_deg: f64) -> Result<(), Violation> {
    let to = (wrap12(to.0), to.1);
    place(l, to.0, to.1, latitude_deg, true)?;
    if let Some((fha, fdec)) = from {
        let fha = wrap12(fha);
        let dha = wrap12(to.0 - fha); // the shorter way round
        for i in 0..=PATH_STEPS {
            let t = i as f64 / PATH_STEPS as f64;
            place(l, wrap12(fha + dha * t), fdec + (to.1 - fdec) * t, latitude_deg, false)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alt_limit(a: f64) -> MountLimits { MountLimits { min_altitude_deg: Some(a), ..Default::default() } }
    fn ha_limit(a: f64, b: f64) -> MountLimits { MountLimits { ha_min_hours: Some(a), ha_max_hours: Some(b), ..Default::default() } }

    #[test]
    fn validation_catches_wrong_ranges_and_an_empty_set_is_none() {
        assert_eq!(MountLimits::default().validate(), Ok(None));
        assert!(alt_limit(95.0).validate().is_err());
        assert!(alt_limit(f64::NAN).validate().is_err());
        assert!(MountLimits { ha_min_hours: Some(-3.0), ..Default::default() }.validate().is_err(), "one end only");
        assert!(ha_limit(3.0, -3.0).validate().is_err());
        assert!(ha_limit(-13.0, 3.0).validate().is_err());
        assert_eq!(ha_limit(-5.0, 5.0).validate(), Ok(Some(ha_limit(-5.0, 5.0))));
        assert_eq!(alt_limit(10.0).validate(), Ok(Some(alt_limit(10.0))));
    }

    #[test]
    fn a_target_under_the_lowest_altitude_is_refused() {
        // latitude 40, on the meridian: dec 50 is overhead, dec -30 is 20 degrees up
        assert!(check_slew(&alt_limit(25.0), None, (0.0, 50.0), 40.0).is_ok());
        let v = check_slew(&alt_limit(25.0), None, (0.0, -30.0), 40.0).unwrap_err();
        assert!(v.what == "altitude" && v.at_target && (v.value - 20.0).abs() < 1e-6 && v.limit_from == 25.0, "{v:?}");
    }

    #[test]
    fn the_hour_angle_range_is_judged_for_the_target() {
        let l = ha_limit(-4.0, 6.0);
        assert!(check_slew(&l, None, (5.9, 20.0), 40.0).is_ok());
        let v = check_slew(&l, None, (6.1, 20.0), 40.0).unwrap_err();
        assert!(v.what == "hour_angle" && v.at_target, "{v:?}");
        assert!(check_slew(&l, None, (-4.1, 20.0), 40.0).is_err());
        assert!(check_slew(&l, None, (-12.0 + 0.5, 20.0), 40.0).is_err(), "-11.5 is east of the range");
        assert!(check_slew(&l, None, (24.0 - 3.0, 20.0), 40.0).is_ok(), "21 h is -3 h");
    }

    #[test]
    fn a_slew_through_a_forbidden_place_is_refused_though_both_ends_are_fine() {
        // dec 60 at latitude 40: HA +11 h and -11 h are the same height, and the shorter way between them goes through HA 12, lower still
        let (end, mid) = (altitude_deg(11.0, 60.0, 40.0), altitude_deg(12.0, 60.0, 40.0));
        assert!(mid < end, "{mid} {end}");
        let from = Some((11.0, 60.0));
        assert!(check_slew(&alt_limit(mid - 0.1), from, (-11.0, 60.0), 40.0).is_ok());
        let v = check_slew(&alt_limit((mid + end) / 2.0), from, (-11.0, 60.0), 40.0).unwrap_err();
        assert!(v.what == "altitude" && !v.at_target && v.value < v.limit_from, "{v:?}");
        // without a known position only the target is judged
        assert!(check_slew(&alt_limit((mid + end) / 2.0), None, (-11.0, 60.0), 40.0).is_ok());
    }
}
