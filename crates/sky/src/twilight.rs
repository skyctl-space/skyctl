//! Twilight, the night and the dark window.
//!
//! The Sun comes from `skyctl_tracking::solar::sun_equatorial` (geocentric apparent place; its parallax, 8.8 arcseconds, is ignored). The altitude is
//! geometric: sunrise and sunset use -0.833 degree (34 arcminutes of refraction and the 16 arcminute semidiameter), the twilights use -6, -12 and -18
//! degrees of the Sun's centre as the almanacs do.

use crate::events::{crossings, Crossing, Visibility};
use crate::horizon::Site;
use crate::target::Target;

pub const SUNRISE_DEG: f64 = -0.833;
pub const CIVIL_DEG: f64 = -6.0;
pub const NAUTICAL_DEG: f64 = -12.0;
pub const ASTRONOMICAL_DEG: f64 = -18.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Twilight {
    /// The Sun's upper limb on the horizon (-0.833 degree).
    Sunset,
    Civil,
    Nautical,
    Astronomical,
}

impl Twilight {
    pub const ALL: [Twilight; 4] = [
        Twilight::Sunset,
        Twilight::Civil,
        Twilight::Nautical,
        Twilight::Astronomical,
    ];

    pub fn limit_deg(self) -> f64 {
        match self {
            Twilight::Sunset => SUNRISE_DEG,
            Twilight::Civil => CIVIL_DEG,
            Twilight::Nautical => NAUTICAL_DEG,
            Twilight::Astronomical => ASTRONOMICAL_DEG,
        }
    }
}

/// The Sun against one altitude limit over the 24 hours from `t0`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SunLimit {
    /// `AlwaysAbove`: the Sun never goes below the limit (at -18 degrees: "no astronomical night", the polar summer);
    /// `NeverRises`: it never gets above it (at -0.833: the polar night).
    pub visibility: Visibility,
    /// The first downward crossing (dusk, if `t0` is the local noon), Unix seconds.
    pub down: Option<f64>,
    /// The first upward crossing (dawn).
    pub up: Option<f64>,
}

/// The Sun's altitude in degrees (geometric, geocentric place).
pub fn sun_altitude(site: Site, unix: f64) -> f64 {
    Target::Sun.sampler(site, unix).altitude(unix)
}

/// When the Sun crosses `limit_deg` in the 24 hours from `t0`. Start `t0` at the local noon (`time::local_noon`) to get the dusk and the dawn of
/// the night that follows.
pub fn sun_limit(site: Site, t0: f64, limit_deg: f64) -> SunLimit {
    const STEP: f64 = 300.0;
    let s = Target::Sun.sampler(site, t0);
    let t1 = t0 + 86400.0;
    let n = (86400.0 / STEP) as usize;
    let (lo, hi) = (0..=n)
        .map(|i| s.altitude(t0 + i as f64 * STEP))
        .fold((f64::MAX, f64::MIN), |(l, h), a| (l.min(a), h.max(a)));
    let visibility = if lo > limit_deg {
        Visibility::AlwaysAbove
    } else if hi < limit_deg {
        Visibility::NeverRises
    } else {
        Visibility::Crosses
    };
    let cs = crossings(|t| s.altitude(t) - limit_deg, t0, t1, STEP);
    SunLimit {
        visibility,
        down: cs.iter().find(|c| !c.rising).map(|c| c.t),
        up: cs.iter().find(|c| c.rising).map(|c| c.t),
    }
}

/// The four limits at once, in the order of [`Twilight::ALL`].
pub fn twilights(site: Site, t0: f64) -> [(Twilight, SunLimit); 4] {
    Twilight::ALL.map(|w| (w, sun_limit(site, t0, w.limit_deg())))
}

/// A stretch of time, Unix seconds, `start < end`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Interval {
    pub start: f64,
    pub end: f64,
}

impl Interval {
    pub fn seconds(&self) -> f64 {
        self.end - self.start
    }
}

/// The intervals in `[t0, t1]` where `g(t) > 0`, on a grid of `step` seconds, edges refined to 10 ms.
pub fn intervals_where_positive(
    g: impl Fn(f64) -> f64,
    t0: f64,
    t1: f64,
    step: f64,
) -> Vec<Interval> {
    let cs: Vec<Crossing> = crossings(&g, t0, t1, step);
    let mut out = Vec::new();
    let mut open = if g(t0) > 0.0 { Some(t0) } else { None };
    for c in cs {
        if c.rising {
            open = Some(c.t);
        } else if let Some(s) = open.take() {
            out.push(Interval { start: s, end: c.t });
        }
    }
    if let Some(s) = open {
        if t1 > s {
            out.push(Interval { start: s, end: t1 });
        }
    }
    out
}

/// The intervals in `[t0, t1]` where the Sun is below `sun_limit_deg` (the night; -18 for the astronomical one). Empty in a polar summer: that is
/// "no astronomical night". Compute it ONCE for a night and pass it to [`object_windows`] for every object.
pub fn sun_dark_intervals(site: Site, t0: f64, t1: f64, sun_limit_deg: f64) -> Vec<Interval> {
    let s = Target::Sun.sampler(site, t0);
    intervals_where_positive(|t| sun_limit_deg - s.altitude(t), t0, t1, 300.0)
}

/// The parts of `within` where the object is above `limit_deg`.
pub fn object_windows(
    target: Target,
    site: Site,
    within: &[Interval],
    limit_deg: f64,
) -> Vec<Interval> {
    let mut out = Vec::new();
    for iv in within {
        let s = target.sampler(site, 0.5 * (iv.start + iv.end));
        out.extend(intervals_where_positive(
            |t| s.altitude(t) - limit_deg,
            iv.start,
            iv.end,
            120.0,
        ));
    }
    out
}

/// The dark window: the time in `[t0, t1]` when the Sun is below `sun_limit_deg` (-18 for a dark sky) AND the object is above `object_limit_deg`.
/// More than one interval is possible (an object that sets and rises again in a long winter night); none means there is no such time.
pub fn dark_windows(
    target: Target,
    site: Site,
    t0: f64,
    t1: f64,
    object_limit_deg: f64,
    sun_limit_deg: f64,
) -> Vec<Interval> {
    object_windows(
        target,
        site,
        &sun_dark_intervals(site, t0, t1, sun_limit_deg),
        object_limit_deg,
    )
}
