//! The sky limits of a plan's target (maximum altitude, the Moon's illumination, "only with the Moon down") and the box's custom horizon (the lowest
//! altitude per azimuth: trees, a roof). One place says when a target is closed, for the dry run, the run and the sky's routes. Everything is off
//! unless it was set. Arithmetic only: nothing here touches a device.

use crate::api::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use skyctl_sky::events::{crossings, STANDARD_HORIZON_DEG};
use skyctl_sky::target::Target;
use skyctl_sky::twilight::Interval;
use skyctl_sky::Site;
use skyctl_tracking::bodies::Body;
use std::path::Path;

/// The most points a horizon may have.
pub const MAX_POINTS: usize = 72;
/// The highest altitude a horizon point may name.
pub const MAX_HORIZON_ALT: f64 = 89.0;
const KEY: &str = "custom_horizon";
/// The grid the edges of the windows are found on (and bisected from), seconds.
const STEP_S: f64 = 300.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Point {
    /// Azimuth, degrees: north 0, east 90.
    pub az_deg: f64,
    /// The lowest altitude at that azimuth, degrees.
    pub alt_deg: f64,
    /// What stands there (*trees*, *roof*): the page says it; the judging does not read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The longest name of a stretch, in characters.
const NAME_MAX: usize = 24;

/// The custom horizon: points sorted by azimuth, straight lines between neighbours, wrapping through north. Empty: none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Horizon {
    points: Vec<Point>,
}

impl Horizon {
    pub fn new(mut points: Vec<Point>) -> Option<Horizon> {
        if points.len() > MAX_POINTS || points.iter().any(|p| !(p.az_deg >= 0.0 && p.az_deg < 360.0 && p.alt_deg >= 0.0 && p.alt_deg <= MAX_HORIZON_ALT)) {
            return None;
        }
        for p in &mut points {
            p.name = p.name.take().map(|n| skyctl_core::clean_text(&n, skyctl_core::TextLimit { chars: NAME_MAX, bytes: 4 * NAME_MAX })).filter(|n| !n.is_empty());
        }
        points.sort_by(|a, b| a.az_deg.total_cmp(&b.az_deg));
        if points.windows(2).any(|w| w[0].az_deg == w[1].az_deg) {
            return None;
        }
        Some(Horizon { points })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The lowest altitude at an azimuth; `None` without a horizon.
    pub fn alt_at(&self, az_deg: f64) -> Option<f64> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        let az = az_deg.rem_euclid(360.0);
        let i = self.points.partition_point(|p| p.az_deg <= az);
        let (a, b) = if i == 0 || i == self.points.len() { (last, first) } else { (&self.points[i - 1], &self.points[i]) };
        let span = (b.az_deg - a.az_deg).rem_euclid(360.0);
        if span == 0.0 {
            return Some(a.alt_deg);
        }
        Some(a.alt_deg + (b.alt_deg - a.alt_deg) * ((az - a.az_deg).rem_euclid(360.0) / span))
    }

    /// For the keys of cached answers: empty without a horizon.
    pub fn key(&self) -> String {
        self.points.iter().map(|p| format!("{}:{}", p.az_deg, p.alt_deg)).collect::<Vec<_>>().join(";")
    }
}

/// The horizon the box has stored (none when nothing or something unreadable is there).
pub fn read(config: &Path) -> Horizon {
    crate::config::read(config).get(KEY).and_then(|v| serde_json::from_value::<Vec<Point>>(v.clone()).ok()).and_then(Horizon::new).unwrap_or_default()
}

/// What a target's own limits are (the minimum altitude is the caller's: it was there before and is judged where it always was).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rules {
    /// Degrees between the Moon and the target, at least.
    pub moon_min_sep_deg: Option<f64>,
    /// Percent of the Moon's disc lit, at most, while the Moon is up.
    pub moon_max_illumination_pct: Option<f64>,
    pub moon_down_only: bool,
    pub max_alt_deg: Option<f64>,
}

/// Why a target is closed at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Closed {
    /// Higher than its maximum altitude.
    High { alt_deg: f64, max_deg: f64 },
    /// Under the custom horizon.
    Horizon { alt_deg: f64, az_deg: f64 },
    MoonNear { sep_deg: f64 },
    MoonBright { pct: f64, max_pct: f64 },
    MoonUp,
}

impl Closed {
    /// The word of the reason, as the dry run's keys and the journal say it.
    pub fn word(&self) -> &'static str {
        match self {
            Closed::High { .. } => "high",
            Closed::Horizon { .. } => "horizon",
            Closed::MoonNear { .. } => "moon",
            Closed::MoonBright { .. } => "moon_bright",
            Closed::MoonUp => "moon_up",
        }
    }
}

pub fn moon_up(site: Site, unix: f64) -> bool {
    Target::Body(Body::Moon).alt_az(site, unix).0 > STANDARD_HORIZON_DEG
}

/// Where the target is against its maximum altitude and the horizon.
pub fn place_closed(rules: &Rules, horizon: &Horizon, target: Target, site: Site, unix: f64) -> Option<Closed> {
    if rules.max_alt_deg.is_none() && horizon.is_empty() {
        return None;
    }
    let (alt, az) = target.alt_az(site, unix);
    if let Some(max) = rules.max_alt_deg.filter(|m| alt > *m) {
        return Some(Closed::High { alt_deg: alt, max_deg: max });
    }
    horizon.alt_at(az).filter(|floor| alt < *floor).map(|_| Closed::Horizon { alt_deg: alt, az_deg: az })
}

/// What the Moon closes.
pub fn moon_closed(rules: &Rules, target: Target, site: Site, unix: f64) -> Option<Closed> {
    if let Some(min) = rules.moon_min_sep_deg {
        let sep = skyctl_sky::separation::moon_separation_deg(target, site, unix);
        if sep < min {
            return Some(Closed::MoonNear { sep_deg: sep });
        }
    }
    if rules.moon_down_only && moon_up(site, unix) {
        return Some(Closed::MoonUp);
    }
    if let Some(max) = rules.moon_max_illumination_pct {
        let pct = skyctl_sky::moon_phase(unix).illuminated * 100.0;
        if pct > max && moon_up(site, unix) {
            return Some(Closed::MoonBright { pct, max_pct: max });
        }
    }
    None
}

/// The first limit that closes the target, if one does.
pub fn closed(rules: &Rules, horizon: &Horizon, target: Target, site: Site, unix: f64) -> Option<Closed> {
    place_closed(rules, horizon, target, site, unix).or_else(|| moon_closed(rules, target, site, unix))
}

/// The parts of `windows` where the target is over the horizon (and under `max_alt_deg`).
pub fn clear_windows(horizon: &Horizon, max_alt_deg: Option<f64>, target: Target, site: Site, windows: Vec<Interval>) -> Vec<Interval> {
    if (horizon.is_empty() && max_alt_deg.is_none()) || windows.is_empty() {
        return windows;
    }
    let mid = 0.5 * (windows[0].start + windows[windows.len() - 1].end);
    let sampler = target.sampler(site, mid);
    let margin = |t: f64| {
        let (alt, az) = sampler.alt_az(t);
        let floor = horizon.alt_at(az).map_or(f64::MAX, |f| alt - f);
        let ceil = max_alt_deg.map_or(f64::MAX, |m| m - alt);
        floor.min(ceil)
    };
    let mut out = Vec::new();
    for w in windows {
        let mut from = (margin(w.start) >= 0.0).then_some(w.start);
        for c in crossings(margin, w.start, w.end, STEP_S) {
            if c.rising {
                from = Some(c.t);
            } else if let Some(a) = from.take() {
                out.push(Interval { start: a, end: c.t });
            }
        }
        if let Some(a) = from {
            out.push(Interval { start: a, end: w.end });
        }
    }
    out
}

fn answer(h: &Horizon) -> Response {
    Json(json!({ "points": h.points(), "max_points": MAX_POINTS })).into_response()
}

/// `GET /api/horizon`
pub async fn get(State(st): State<AppState>) -> Response {
    answer(&st.opts.night.horizon())
}

/// `PUT /api/horizon` `{points: [{az_deg, alt_deg}]}`; an empty list removes it.
pub async fn put(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let horizon = body.get("points").and_then(|p| serde_json::from_value::<Vec<Point>>(p.clone()).ok()).and_then(Horizon::new);
    let Some(horizon) = horizon else {
        return (StatusCode::BAD_REQUEST, Json(crate::api::error_body(&crate::msg::keyed("error.horizon.invalid", &[("max", MAX_POINTS.to_string())])))).into_response();
    };
    let value = if horizon.is_empty() { Value::Null } else { json!(horizon.points()) };
    if let Err(e) = crate::config::set(st.storage.config_file(), KEY, value) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(crate::api::error_body(&e))).into_response();
    }
    st.opts.night.set_horizon(horizon.clone());
    answer(&horizon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(p: &[(f64, f64)]) -> Horizon {
        Horizon::new(p.iter().map(|(a, b)| Point { az_deg: *a, alt_deg: *b, name: None }).collect()).unwrap()
    }

    #[test]
    fn the_horizon_runs_straight_between_its_points_and_through_north() {
        let z = h(&[(90.0, 20.0), (270.0, 40.0), (350.0, 10.0)]);
        assert_eq!(z.alt_at(90.0), Some(20.0));
        assert_eq!(z.alt_at(180.0), Some(30.0));
        assert_eq!(z.alt_at(40.0), Some(15.0), "half way from 350 to 90, through north");
        assert_eq!(z.alt_at(400.0), z.alt_at(40.0));
        assert_eq!(h(&[(10.0, 25.0)]).alt_at(200.0), Some(25.0), "one point is flat");
        assert_eq!(Horizon::default().alt_at(10.0), None);
    }

    #[test]
    fn a_bad_horizon_is_refused() {
        for p in [vec![(360.0, 1.0)], vec![(-1.0, 1.0)], vec![(1.0, 90.0)], vec![(1.0, -1.0)], vec![(1.0, 2.0), (1.0, 3.0)], vec![(1.0, f64::NAN)]] {
            assert!(Horizon::new(p.iter().map(|(a, b)| Point { az_deg: *a, alt_deg: *b, name: None }).collect()).is_none(), "{p:?}");
        }
        assert!(Horizon::new((0..73).map(|i| Point { az_deg: f64::from(i), alt_deg: 1.0, name: None }).collect()).is_none());
    }

    #[test]
    fn windows_lose_what_the_horizon_and_the_maximum_altitude_close() {
        let site = Site::new(45.0, 0.0);
        let target = Target::fixed(6.0, 20.0);
        let t0 = skyctl_sky::time::unix_from_civil(2026, 12, 21, 18, 0, 0.0);
        let all = vec![Interval { start: t0, end: t0 + 12.0 * 3600.0 }];
        assert_eq!(clear_windows(&Horizon::default(), None, target, site, all.clone()), all);
        for (horizon, max) in [(h(&[(0.0, 30.0)]), None), (Horizon::default(), Some(40.0))] {
            let w = clear_windows(&horizon, max, target, site, all.clone());
            assert!(!w.is_empty());
            let rules = Rules { max_alt_deg: max, ..Default::default() };
            for k in 0..144 {
                let t = t0 + f64::from(k) * 300.0 + 7.0;
                let open = place_closed(&rules, &horizon, target, site, t).is_none();
                let inside = w.iter().any(|i| t > i.start && t < i.end);
                let near = w.iter().any(|i| (t - i.start).abs() < 2.0 || (t - i.end).abs() < 2.0);
                assert!(near || open == inside, "{t}");
            }
        }
    }
}
