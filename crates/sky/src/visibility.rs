//! "Tonight" for one object: where it is now, when it rises, crosses the meridian and sets at the person's limit, how it stands against the dark, and how
//! far it is from the Sun and the Moon. Pure: a function of a target, a site, a time and a limit; the numbers are the ones of `events`, `twilight`,
//! `separation` and `curve` (proven against ERFA, see the crate's README).
//!
//! **The night.** The window is the 24 hours from a local noon: the night that is in progress, or, once the Sun is up in the morning or the afternoon,
//! the next one ([`night_start`]). So the page's "tonight" never shows a night that is over.

use crate::curve::altitude_curve;
use crate::events::{rise_transit_set, Events, Visibility, DEFAULT_LIMIT_DEG};
use crate::horizon::Site;
use crate::separation::{moon_separation_deg, sun_separation_deg};
use crate::target::Target;
use crate::time::local_noon;
use crate::twilight::{dark_windows, sun_altitude, sun_limit, Interval, SunLimit, ASTRONOMICAL_DEG, SUNRISE_DEG};

/// The most points of the altitude curve a caller may ask for.
pub const MAX_CURVE_POINTS: usize = 97;

/// The start (a local noon, Unix seconds) of the night "tonight" means at `unix`: the night in progress, or the next one once the night is over: after
/// the local midnight with the Sun above the astronomical limit (-18 degrees: no dark is left, so every target would read "skipped"), and before the
/// evening (the afternoon). The ended night stays reachable by naming its evening.
pub fn night_start(site: Site, unix: f64) -> f64 {
    let mut t0 = local_noon(unix, site.lon_east_deg);
    if t0 > unix {
        t0 -= 86400.0;
    }
    // after the local midnight, with the Sun above the astronomical limit: the dark of this night is over, the next one is meant
    if unix - t0 >= 43200.0 && sun_altitude(site, unix) > ASTRONOMICAL_DEG {
        t0 += 86400.0;
    }
    t0
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The window, the 24 hours from this local noon.
    pub window_start: f64,
    pub unix: f64,
    pub limit_deg: f64,
    pub alt_deg: f64,
    pub az_deg: f64,
    pub events: Events,
    /// The Sun against -18 degrees in the window (`AlwaysAbove`: no astronomical night).
    pub astronomical: SunLimit,
    /// The Sun against the horizon (sunset and sunrise).
    pub sun: SunLimit,
    /// When the object is above the limit and the Sun below -18.
    pub dark: Vec<Interval>,
    pub sun_alt_deg: f64,
    pub sun_separation_deg: f64,
    pub moon_separation_deg: f64,
    /// (Unix seconds, altitude) across the night: sunset to sunrise, or the whole window in a polar summer or winter.
    pub curve: Vec<(f64, f64)>,
}

/// The report for `target` at `unix`. `curve_points` is clamped to 2..=[`MAX_CURVE_POINTS`].
pub fn report(target: Target, site: Site, unix: f64, limit_deg: f64, curve_points: usize) -> Report {
    let t0 = night_start(site, unix);
    let t1 = t0 + 86400.0;
    let events = rise_transit_set(target, site, t0, limit_deg);
    let astronomical = sun_limit(site, t0, ASTRONOMICAL_DEG);
    let sun = sun_limit(site, t0, SUNRISE_DEG);
    let dark = dark_windows(target, site, t0, t1, limit_deg, ASTRONOMICAL_DEG);
    let (alt_deg, az_deg) = target.alt_az(site, unix);
    // the curve covers the night between sunset and the next sunrise when both exist, else the window
    let (c0, c1) = match (sun.down, sun.up) {
        (Some(d), Some(u)) if u > d => (d, u),
        (Some(d), None) => (d, t1),
        (None, Some(u)) => (t0, u),
        _ => (t0, t1),
    };
    let curve = altitude_curve(target, site, c0, c1, curve_points.clamp(2, MAX_CURVE_POINTS));
    Report {
        window_start: t0,
        unix,
        limit_deg,
        alt_deg,
        az_deg,
        events,
        astronomical,
        sun,
        dark,
        sun_alt_deg: sun_altitude(site, unix),
        sun_separation_deg: sun_separation_deg(target, site, unix),
        moon_separation_deg: moon_separation_deg(target, site, unix),
        curve,
    }
}

/// The word for how the object stands against the limit (`crosses`, `always_above`, `never_rises`).
pub fn state_word(v: Visibility) -> &'static str {
    match v {
        Visibility::Crosses => "crosses",
        Visibility::AlwaysAbove => "always_above",
        Visibility::NeverRises => "never_rises",
    }
}

/// The limit the page starts with.
pub const DEFAULT_LIMIT: f64 = DEFAULT_LIMIT_DEG;
