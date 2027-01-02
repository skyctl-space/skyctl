//! The offset between the guide camera and the main camera of one optical setup (issue #1334).
//!
//! A guide scope screwed on a tube cannot be lined up exactly with it, so where the main camera looks is a fixed little distance from where the guide
//! camera's frame is centred. Measured once (a bright star centred in the main camera, the guide camera's frame solved at that moment), the
//! difference corrects a plate solve made through the guide scope (wide field, it keeps its focus, it solves almost anywhere) into the place the main
//! camera looks at, with little or no search. Measure again only when the guide scope is moved or remounted. Pure: no mount, no camera, no clock.
//!
//! The offset is kept as arcminutes on the sky, east and north of the guide frame's centre, as seen with the mount on the pier side where it was
//! measured. The two scopes turn together, so after a meridian flip the same offset points the other way: it is turned by 180 degrees (both signs
//! change) for the other side.

use serde::{Deserialize, Serialize};

/// The largest offset believed (arcminutes per axis): a guide scope is aligned to within a degree or two, never five.
pub const MAX_ARCMIN: f64 = 300.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GuideOffset {
    /// Where the main camera's centre is from the guide frame's centre, arcminutes, positive to the east of it.
    pub east_arcmin: f64,
    /// And positive to the north of it.
    pub north_arcmin: f64,
    /// The pier side of the mount when it was measured (`east` or `west`, from the hour angle); none when it was not said, and then it is applied as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// When it was measured (Unix seconds, UTC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_unix: Option<u64>,
}

impl GuideOffset {
    /// Checks the numbers and the side; rounds to a hundredth of an arcminute.
    pub fn validate(mut self) -> Result<Self, String> {
        if !self.east_arcmin.is_finite() || !self.north_arcmin.is_finite() {
            return Err("the offset must be two numbers".into());
        }
        if self.east_arcmin.abs() > MAX_ARCMIN || self.north_arcmin.abs() > MAX_ARCMIN {
            return Err(format!("the offset is at most {MAX_ARCMIN:.0} arcminutes on each axis"));
        }
        if let Some(s) = &self.side {
            if s != "east" && s != "west" { return Err("side must be east or west".into()); }
        }
        let r = |v: f64| (v * 100.0).round() / 100.0;
        self.east_arcmin = r(self.east_arcmin);
        self.north_arcmin = r(self.north_arcmin);
        Ok(self)
    }

    /// The offset as seen from `side`: turned by 180 degrees when it is the other side than the one it was measured on (or when either is not known, as it is).
    pub fn for_side(&self, side: Option<&str>) -> (f64, f64) {
        match (self.side.as_deref(), side) {
            (Some(a), Some(b)) if a != b => (-self.east_arcmin, -self.north_arcmin),
            _ => (self.east_arcmin, self.north_arcmin),
        }
    }
}

/// The offset measured from two places on the sky, RA in hours and Dec in degrees, the same equinox: the centre of the guide camera's frame (its plate
/// solve) and the place the main camera looks at (a solve of its picture, or the star centred in it).
pub fn measure(guide: (f64, f64), main: (f64, f64), side: Option<String>, now_unix: Option<u64>) -> Result<GuideOffset, String> {
    for v in [guide.0, guide.1, main.0, main.1] {
        if !v.is_finite() { return Err("the positions must be numbers".into()); }
    }
    if !(-90.0..=90.0).contains(&guide.1) || !(-90.0..=90.0).contains(&main.1) { return Err("a declination is between -90 and 90 degrees".into()); }
    let mut dra = (main.0 - guide.0) * 15.0; // degrees of RA
    if dra > 180.0 { dra -= 360.0 } else if dra < -180.0 { dra += 360.0 }
    let cos = ((guide.1 + main.1) / 2.0).to_radians().cos();
    GuideOffset { east_arcmin: dra * cos * 60.0, north_arcmin: (main.1 - guide.1) * 60.0, side, measured_unix: now_unix }.validate()
}

/// Where the main camera looks when the guide camera's frame is centred at `guide` (RA hours, Dec degrees), for the mount on `side`. The offset is small, so
/// the flat-sky step is exact to a few arcseconds; the answer keeps RA in 0 to 24 and Dec within the poles (a guide frame centred beyond one is clamped).
pub fn correct(offset: &GuideOffset, guide: (f64, f64), side: Option<&str>) -> (f64, f64) {
    let (e, n) = offset.for_side(side);
    let dec = (guide.1 + n / 60.0).clamp(-90.0, 90.0);
    let cos = ((guide.1 + dec) / 2.0).to_radians().cos().abs().max(0.01);
    let ra = (guide.0 + e / 60.0 / cos / 15.0).rem_euclid(24.0);
    (ra, dec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measuring_then_correcting_returns_the_main_camera_place() {
        // the contributor's numbers of 2026-12-28: Saturn centred in the main camera was 15.2 arcmin west and 27.6 north of the guide frame's centre
        let guide = (22.0, -12.0);
        let cos = (-12.0f64).to_radians().cos();
        let main = (guide.0 - 15.2 / 60.0 / cos / 15.0, guide.1 + 27.6 / 60.0);
        let o = measure(guide, main, Some("west".into()), Some(1)).unwrap();
        assert!((o.east_arcmin + 15.2).abs() < 0.05 && (o.north_arcmin - 27.6).abs() < 0.01, "{o:?}");
        // the next morning a planet elsewhere in the sky: the solve through the guide scope, corrected, is where the main camera looks
        let there = (5.5, 22.0);
        let (ra, dec) = correct(&o, there, Some("west"));
        let back = measure(there, (ra, dec), None, None).unwrap();
        assert!((back.east_arcmin - o.east_arcmin).abs() < 0.2 && (back.north_arcmin - o.north_arcmin).abs() < 0.02);
    }

    #[test]
    fn the_other_side_of_the_pier_turns_it_round() {
        let o = GuideOffset { east_arcmin: 10.0, north_arcmin: -4.0, side: Some("east".into()), measured_unix: None };
        assert_eq!(o.for_side(Some("east")), (10.0, -4.0));
        assert_eq!(o.for_side(Some("west")), (-10.0, 4.0));
        assert_eq!(o.for_side(None), (10.0, -4.0));
        let unsided = GuideOffset { side: None, ..o.clone() };
        assert_eq!(unsided.for_side(Some("west")), (10.0, -4.0));
    }

    #[test]
    fn it_wraps_at_the_ends_of_right_ascension_and_refuses_nonsense() {
        let o = GuideOffset { east_arcmin: 30.0, north_arcmin: 0.0, side: None, measured_unix: None };
        let (ra, _) = correct(&o, (23.99, 0.0), None);
        assert!(ra < 0.1 && ra >= 0.0, "{ra}");
        let m = measure((23.99, 10.0), (0.01, 10.0), None, None).unwrap();
        assert!(m.east_arcmin > 0.0 && m.east_arcmin < 20.0, "a small step east across 0h: {m:?}");
        assert!(GuideOffset { east_arcmin: 301.0, ..o.clone() }.validate().is_err());
        assert!(GuideOffset { east_arcmin: f64::NAN, ..o.clone() }.validate().is_err());
        assert!(GuideOffset { side: Some("up".into()), ..o.clone() }.validate().is_err());
        assert!(measure((1.0, 95.0), (1.0, 0.0), None, None).is_err());
        let (_, dec) = correct(&GuideOffset { north_arcmin: 200.0, ..o }, (3.0, 89.0), None);
        assert!(dec <= 90.0);
    }
}
