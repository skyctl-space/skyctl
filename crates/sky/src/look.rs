//! Where to look, in words a person can use by eye: one of the sixteen compass points and the height above the horizon in fists (a fist at arm's length
//! covers about 10 degrees). Pure: a function of an azimuth and an altitude (degrees, azimuth from north through east, the convention of this crate).
//! The sentence is the interface's (ADR 0053): the server sends the facts (`compass`, `fists`, `level`) and the page picks the words by key.
//!
//! Idea credit: the MIT-licensed project roofless shows a similar sentence; this is our own code (no code or data copied).

/// The sixteen points, from north clockwise. The words are `look.dir.<point>` in the interface's catalog.
pub const COMPASS: [&str; 16] = ["n", "nne", "ne", "ene", "e", "ese", "se", "sse", "s", "ssw", "sw", "wsw", "w", "wnw", "nw", "nnw"];

/// Degrees one fist covers at arm's length.
pub const FIST_DEG: f64 = 10.0;

/// Where the object is relative to the horizon, as the sentence needs to tell it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Level {
    /// Under the horizon (altitude below zero): the page says when and where it rises.
    Below,
    /// Above the horizon but under one fist (under 10 degrees): "under one fist" (trees and roofs).
    Low,
    /// One to eight fists: "about N fists up".
    Above,
    /// 80 degrees or more: "nearly overhead".
    Overhead,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Below => "below",
            Level::Low => "low",
            Level::Above => "above",
            Level::Overhead => "overhead",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// One of [`COMPASS`].
    pub compass: &'static str,
    /// The altitude in whole fists, 1 to 8 for `Above` (at least one), 0 for the other levels. The degrees are the page's to show under it.
    pub fists: u8,
    pub level: Level,
}

/// The compass point of an azimuth (any angle: it is wrapped); each point owns the 22.5 degrees around its direction.
pub fn compass_point(az_deg: f64) -> &'static str {
    let a = az_deg.rem_euclid(360.0);
    COMPASS[(((a + 11.25) / 22.5).floor() as usize) % 16]
}

/// The altitude in fists, rounded to the nearest whole fist and never under one (the page says "under one fist" by the level), at most 8.
pub fn fists(alt_deg: f64) -> u8 {
    (alt_deg / FIST_DEG).round().clamp(1.0, 8.0) as u8
}

/// Altitude from which an object is "nearly overhead".
pub const OVERHEAD_DEG: f64 = 80.0;

/// The words' facts for an altitude and an azimuth.
pub fn look(alt_deg: f64, az_deg: f64) -> Look {
    let level = if alt_deg.is_nan() || alt_deg < 0.0 {
        Level::Below
    } else if alt_deg >= OVERHEAD_DEG {
        Level::Overhead
    } else if alt_deg < FIST_DEG {
        Level::Low
    } else {
        Level::Above
    };
    Look { compass: compass_point(if az_deg.is_nan() { 0.0 } else { az_deg }), fists: if level == Level::Above { fists(alt_deg) } else { 0 }, level }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sixteen_points_own_22_5_degrees_each() {
        for (az, p) in [(0.0, "n"), (11.2, "n"), (11.3, "nne"), (22.5, "nne"), (45.0, "ne"), (67.5, "ene"), (90.0, "e"), (112.5, "ese"), (135.0, "se"), (157.5, "sse"), (180.0, "s"), (202.5, "ssw"), (225.0, "sw"), (247.5, "wsw"), (270.0, "w"), (292.5, "wnw"), (315.0, "nw"), (337.5, "nnw"), (348.7, "nnw"), (348.8, "n"), (359.9, "n")] {
            assert_eq!(compass_point(az), p, "{az}");
        }
        assert_eq!(compass_point(-90.0), "w");
        assert_eq!(compass_point(450.0), "e");
        assert_eq!(compass_point(f64::NAN), "n");
        assert_eq!(COMPASS.len(), 16);
    }

    #[test]
    fn the_height_is_in_fists_of_ten_degrees() {
        assert_eq!(look(30.0, 112.5), Look { compass: "ese", fists: 3, level: Level::Above });
        assert_eq!(look(34.9, 135.0).fists, 3);
        assert_eq!(look(35.0, 135.0).fists, 4);
        assert_eq!(look(10.0, 0.0), Look { compass: "n", fists: 1, level: Level::Above }, "one fist is the least a sentence says");
        assert_eq!(look(9.9, 0.0), Look { compass: "n", fists: 0, level: Level::Low });
        assert_eq!(look(0.0, 90.0).level, Level::Low);
        assert_eq!(look(-0.1, 90.0).level, Level::Below);
        assert_eq!(look(-40.0, 90.0).fists, 0);
        assert_eq!(look(79.9, 0.0), Look { compass: "n", fists: 8, level: Level::Above });
        assert_eq!(look(80.0, 0.0).level, Level::Overhead);
        assert_eq!(look(90.0, 123.0).level, Level::Overhead);
        assert_eq!(Level::Overhead.word(), "overhead");
    }
}
