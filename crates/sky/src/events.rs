//! Rise, transit and set at an altitude limit, for a fixed object (closed form) and for the Sun, the Moon and the planets (sampled and refined).
//!
//! The window is always the 24 hours from `t0`. Each of rise, transit and set is the FIRST one in the window, or `None`. A fixed object has all
//! three in any 24 hours (its day is 23 h 56 m) unless it never reaches the limit; the Moon rises about 50 minutes later every day, so on one day
//! of the month it has no rise (or no set) in a given window. Times are Unix seconds (UTC).

use crate::apparent::Epoch;
use crate::horizon::Site;
use crate::target::{Sampler, Target};

/// The conventional limit for a rise or a set of a star or a planet: 34 arcminutes of refraction and 0 of semidiameter, in degrees (negative: below
/// the geometric horizon). The Sun's is -0.833 (refraction plus its 16 arcminute semidiameter), see `twilight::SUNRISE_DEG`.
pub const STANDARD_HORIZON_DEG: f64 = -0.57;

/// The default limit of a planned session: an object under 30 degrees is in the thick of the air (the user sets it).
pub const DEFAULT_LIMIT_DEG: f64 = 30.0;

/// Sidereal rate in degrees per second of time.
const SIDEREAL_DEG_PER_S: f64 = 360.985_647_366_29 / 86400.0;

/// What the object does over the window with respect to the limit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// It crosses the limit (a rise and a set, at least one of them within the window).
    Crosses,
    /// It stays above the limit the whole window: circumpolar for that limit (for the Sun: the polar day, or "no astronomical night").
    AlwaysAbove,
    /// It stays below the limit the whole window: never rises at that limit (for the Sun at -18 degrees: the night never gets dark in winter at the pole).
    NeverRises,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Events {
    pub visibility: Visibility,
    pub rise: Option<f64>,
    pub transit: Option<f64>,
    pub set: Option<f64>,
    /// The altitude at the transit, degrees (geometric).
    pub transit_altitude_deg: Option<f64>,
}

/// Rise, transit and set of `target` at `limit_deg` in the 24 hours from `t0`.
pub fn rise_transit_set(target: Target, site: Site, t0: f64, limit_deg: f64) -> Events {
    match target {
        Target::Fixed {
            ra_j2000_hours,
            dec_j2000_deg,
        } => fixed_events(ra_j2000_hours, dec_j2000_deg, site, t0, limit_deg),
        _ => sampled_events(&target.sampler(site, t0), t0, limit_deg),
    }
}

/// Solve `hour angle = target_ha_deg` for the time, from `t_from` on (the first time at or after it).
fn solve_ha(ra_hours: f64, target_ha_deg: f64, t_from: f64, site: Site) -> f64 {
    let mut t = t_from;
    for i in 0..4 {
        let ha = crate::horizon::hour_angle_deg(ra_hours, t, site);
        let mut d = (target_ha_deg - ha).rem_euclid(360.0);
        if i > 0 && d > 180.0 {
            d -= 360.0;
        }
        t += d / SIDEREAL_DEG_PER_S;
    }
    t
}

/// The closed form: the apparent place at the middle of the window (it drifts by under 0.2 arcsecond in 12 hours, 0.01 s of time), then the hour angle
/// of the limit, `cos H0 = (sin h0 - sin(lat) sin(dec)) / (cos(lat) cos(dec))`, and the sidereal clock.
pub fn fixed_events(
    ra_j2000_hours: f64,
    dec_j2000_deg: f64,
    site: Site,
    t0: f64,
    limit_deg: f64,
) -> Events {
    let (ra, dec) = Epoch::new(t0 + 43200.0).apparent(ra_j2000_hours, dec_j2000_deg);
    let transit = solve_ha(ra, 0.0, t0, site);
    let (lat, d, h0) = (
        site.lat_deg.to_radians(),
        dec.to_radians(),
        limit_deg.to_radians(),
    );
    let num = h0.sin() - lat.sin() * d.sin();
    let den = lat.cos() * d.cos();
    // at the pole of the sky or the Earth the denominator is zero: the altitude is the declination (or its opposite) all day
    let visibility = if den < 1e-12 {
        if num > 0.0 {
            Visibility::NeverRises
        } else {
            Visibility::AlwaysAbove
        }
    } else {
        let x = num / den;
        if x >= 1.0 {
            Visibility::NeverRises
        } else if x <= -1.0 {
            Visibility::AlwaysAbove
        } else {
            Visibility::Crosses
        }
    };
    let transit_alt = 90.0 - (site.lat_deg - dec).abs();
    let (rise, set) = if visibility == Visibility::Crosses {
        let h = (num / den).acos().to_degrees();
        (
            Some(solve_ha(ra, -h, t0, site)),
            Some(solve_ha(ra, h, t0, site)),
        )
    } else {
        (None, None)
    };
    Events {
        visibility,
        rise,
        transit: Some(transit),
        set,
        transit_altitude_deg: Some(transit_alt),
    }
}

/// Bisect a sign change of `f` between `a` and `b` to about 10 milliseconds.
pub(crate) fn bisect(f: &impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let fa_pos = f(a) > 0.0;
    for _ in 0..40 {
        if b - a < 0.01 {
            break;
        }
        let m = 0.5 * (a + b);
        if (f(m) > 0.0) == fa_pos {
            a = m;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

/// One zero crossing of a function of time.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Crossing {
    pub t: f64,
    /// The function goes from negative to positive.
    pub rising: bool,
}

/// All the zero crossings of `f` in `[t0, t1]`, found on a grid of `step` seconds and refined by bisection (a pair of crossings closer than `step`
/// is missed: pick a step the function cannot do that in).
pub fn crossings(f: impl Fn(f64) -> f64, t0: f64, t1: f64, step: f64) -> Vec<Crossing> {
    let n = ((t1 - t0) / step).ceil().max(1.0) as usize;
    let mut out = Vec::new();
    let mut ta = t0;
    let mut fa = f(ta);
    for i in 1..=n {
        let tb = (t0 + i as f64 * step).min(t1);
        let fb = f(tb);
        if (fa < 0.0) != (fb < 0.0) && fa != fb {
            out.push(Crossing {
                t: bisect(&f, ta, tb),
                rising: fb >= 0.0,
            });
        }
        ta = tb;
        fa = fb;
    }
    out
}

fn sampled_events(s: &Sampler, t0: f64, limit_deg: f64) -> Events {
    const STEP: f64 = 300.0;
    let t1 = t0 + 86400.0;
    let n = ((t1 - t0) / STEP) as usize;
    let alts: Vec<f64> = (0..=n).map(|i| s.altitude(t0 + i as f64 * STEP)).collect();
    let (lo, hi) = alts
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), &a| (l.min(a), h.max(a)));
    let visibility = if lo > limit_deg {
        Visibility::AlwaysAbove
    } else if hi < limit_deg {
        Visibility::NeverRises
    } else {
        Visibility::Crosses
    };
    let cs = crossings(|t| s.altitude(t) - limit_deg, t0, t1, STEP);
    let rise = cs.iter().find(|c| c.rising).map(|c| c.t);
    let set = cs.iter().find(|c| !c.rising).map(|c| c.t);
    // the transit: the hour angle goes from negative to positive (not through the +-180 wrap)
    let mut transit = None;
    let mut ta = t0;
    let mut ha_a = s.hour_angle(ta);
    for i in 1..=n {
        let tb = t0 + i as f64 * STEP;
        let ha_b = s.hour_angle(tb);
        if ha_a < 0.0 && ha_b >= 0.0 && ha_b - ha_a < 90.0 {
            transit = Some(bisect(&|t| s.hour_angle(t), ta, tb));
            break;
        }
        ta = tb;
        ha_a = ha_b;
    }
    let transit_altitude_deg = transit.map(|t| s.altitude(t));
    Events {
        visibility,
        rise,
        transit,
        set,
        transit_altitude_deg,
    }
}
