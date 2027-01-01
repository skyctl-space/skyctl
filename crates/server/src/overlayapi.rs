//! `GET /api/overlay`: what to name on the live picture (design note `docs/project/live-overlay-design-2026-12-31.md`). For the planet profile: the body in
//! the picture and, for Jupiter, its four moons (Meeus chapter 44) with their states (clear, in front, behind, in Jupiter's shadow), their shadows on the
//! disc and the next event's end.
//!
//! **Display only.** It reads the status (the profile, the mount's pointing, the planets' places, the rotator and the last plate solve) and the settings file
//! (the last Go to's planet); it sends no command and touches no device. Nothing that moves the mount, places a mask or judges a frame reads it, and it is
//! never in a recording, the stream or a Snap: the page turns its offsets into pixels from the tracker's disc (`status.sun`, the one model of the disc).
//! It answers during a recording (it is the page's layer and cannot reach the file), and it is cheap (7 microseconds for the four moons): it runs in the
//! handler, not on the sky pool, whose queue a recording closes.
//!
//! Which body: the person's pick (`body=`), else the planet of the last Go to, else the planet within 2 degrees of where the mount points, else none (a chip
//! asks the person). The orientation: the query (`top_pa_deg`, `mirrored`: the person's answer), else the rotator's sky angle, else the last plate solve, else
//! north up, said so (`orientation.source` `assumed`, `orientation.known` false): the page dims the moons and says "north assumed".

use crate::api::{error_body, AppState};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::galilean::{pole_pa_deg, positions, seen, sky_offset, Seen, NAMES};
use skyctl_sky::{mars, moonview, saturnian};
use skyctl_sky::overlay::Orientation;
use skyctl_sky::setup::AngleSource;
use skyctl_tracking::bodies::Body;
use std::collections::HashMap;

/// A planet counts as "what the mount points at" within this many degrees.
const POINTING_DEG: f64 = 2.0;
/// How far ahead the end of a transit or a shadow is looked for, seconds, and the step of the search.
const EVENT_HORIZON_S: f64 = 6.0 * 3600.0;
const EVENT_STEP_S: f64 = 120.0;

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// `(seen, has a shadow on the disc)` of moon `i` at `t`.
fn state_at(t: f64, i: usize) -> (Seen, bool) {
    let g = positions(t);
    let (s, sh) = seen(&g, i);
    (s, sh.is_some())
}

/// When, after `t`, moon `i` stops being in the state `now_in` (a transit or a shadow on the disc), to about a minute: a step search, then a bisection.
fn ends_at(t: f64, i: usize, in_state: impl Fn(f64) -> bool) -> Option<f64> {
    let mut a = t;
    let mut b = t + EVENT_STEP_S;
    while b <= t + EVENT_HORIZON_S {
        if !in_state(b) {
            for _ in 0..7 {
                let m = (a + b) / 2.0;
                if in_state(m) { a = m } else { b = m }
            }
            let _ = i;
            return Some(b);
        }
        a = b;
        b += EVENT_STEP_S;
    }
    None
}

/// `GET /api/overlay?t=&body=&top_pa_deg=&mirrored=`
pub async fn overlay(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let now = crate::skyapi::now_unix();
    let t = q.get("t").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && (v - now).abs() < 3.2e9).unwrap_or(now);
    let asked_pa = q.get("top_pa_deg").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let mirrored = q.get("mirrored").is_some_and(|v| v == "1" || v == "true");
    let asked_body = match q.get("body").map(|b| b.as_str()) {
        None | Some("") => None,
        Some(b) => match Body::from_id(b).filter(|b| *b != Body::Moon) {
            Some(b) => Some(b),
            None => return (StatusCode::BAD_REQUEST, Json(error_body(&crate::msg::keyed("error.overlay.bad_body", &[])))).into_response(),
        },
    };
    let (profile, angle, pointing, planets, cal) = {
        let s = st.engine.status.borrow();
        let planets: Vec<(Body, f64, f64)> = s.sky_targets.iter().filter_map(|x| Body::from_id(x.id).filter(|b| *b != Body::Moon).map(|b| (b, x.ra_hours, x.dec_deg))).collect();
        (s.profile, crate::skyapi::angle_of(&s), s.mount.as_ref().and_then(|m| m.pointing.as_ref()).map(|p| (p.ra_hours, p.dec_deg)), planets, s.picture_axes.clone())
    };
    // the engine says only where east and north point on the picture; the angle and the parity are the sky's maths, done here
    struct CalView { top_pa_deg: f64, mirrored: bool, north_deg: f64, side: Option<&'static str>, unchecked: bool }
    let cal = cal.and_then(|a| {
        let o = Orientation::from_axes(a.east, a.north)?;
        Some(CalView { top_pa_deg: o.top_pa_deg, mirrored: o.mirrored, north_deg: o.north_deg(), side: a.side, unchecked: a.unchecked })
    });
    let mut chips: Vec<Value> = Vec::new();
    // Where north is, best source first (design 2.2): the guiding calibration of the side of the pier (angle AND parity, it follows a flip), the
    // rotator's sky angle, the last plate solve, then the person's one-time answer (`top_pa_deg`, `mirrored`). The rotator and the solve say nothing
    // about parity: it is the calibration's when there is one, else the person's `mirrored`. Nothing is ever guessed: with none of them, north is
    // assumed up and said so.
    let (top_pa, is_mirrored, source, known) = match (&cal, angle, asked_pa) {
        (Some(c), _, _) => (c.top_pa_deg, c.mirrored, "calibration", true),
        (None, AngleSource::Rotator(a), _) => (a, mirrored, "rotator", true),
        (None, AngleSource::Solve(a), _) => (a, mirrored, "solve", true),
        (None, AngleSource::None, Some(a)) => (a, mirrored, "person", true),
        (None, AngleSource::None, None) => (0.0, mirrored, "assumed", false),
    };
    let o = Orientation { top_pa_deg: top_pa, mirrored: is_mirrored };
    let mut orientation = json!({ "top_pa_deg": r2(top_pa), "mirrored": is_mirrored, "north_deg": r2(o.north_deg()), "source": source, "known": known });
    if let Some(c) = &cal {
        orientation["side"] = json!(c.side);
        // a restored calibration may be for a camera that was turned since: say so, the names stay
        if c.unchecked { chips.push(json!({ "key": "north_unchecked" })); }
        // a rotator that disagrees with the calibration by more than 10 degrees: one of them is stale, and every name would be turned
        if let AngleSource::Rotator(a) = angle {
            let rot_north = if c.mirrored { (-a).rem_euclid(360.0) } else { a };
            let d = (rot_north - c.north_deg + 540.0).rem_euclid(360.0) - 180.0;
            if d.abs() > 10.0 { chips.push(json!({ "key": "north_disagrees" })); }
        }
    }
    if profile == "moon" {
        // The Moon's features (design 2.3): placed on the disc in Moon radii, east and north on the sky, from the Moon's libration and the Sun. A wrong name is worse than
        // none (design 2.2): until the picture's orientation is known (a calibration, a rotator, a solve or the person's answer) there are no names and the chip asks.
        let (lib, feats) = moonview::visible(t);
        let mut features: Vec<Value> = Vec::new();
        if known {
            for (rank, (p, near)) in feats.iter().enumerate() {
                features.push(json!({
                    "name": p.feature.name, "kind": p.feature.kind, "diameter_km": p.feature.diameter_km,
                    "east_radii": r3(p.east), "north_radii": r3(p.north), "state": if *near { "terminator" } else { "lit" },
                    "region": moonview::is_region(p.feature.kind), "sun_alt_deg": r2(p.sun_alt_deg), "rank": rank,
                }));
            }
        } else {
            chips.push(json!({ "key": "north_needed" }));
        }
        return Json(json!({
            "t": t.floor() as i64, "body": "moon", "body_source": "profile", "profile": profile, "orientation": orientation, "moons": [], "events": [], "features": features, "chips": chips,
            "libration": { "l_deg": r2(lib.l_deg), "b_deg": r2(lib.b_deg), "pa_deg": r2(lib.pa_deg) },
            "theory": "Meeus, Astronomical Algorithms, chapter 53 (optical libration, the axis); features: IAU Gazetteer of Planetary Nomenclature (USGS), public domain",
        }))
        .into_response();
    }
    if profile != "planet" {
        chips.push(json!({ "key": "not_planet" }));
        return Json(json!({ "t": t.floor() as i64, "body": Value::Null, "body_source": Value::Null, "profile": profile, "orientation": orientation, "moons": [], "chips": chips })).into_response();
    }
    // which planet
    let from_goto = crate::config::read(st.storage.config_file()).get("planet_target").and_then(|v| v.as_str()).and_then(Body::from_id).filter(|b| *b != Body::Moon);
    let from_pointing = pointing.and_then(|(ra, dec)| {
        planets.iter().map(|&(b, pra, pdec)| (b, skyctl_tracking::solar::angular_separation_deg(ra, dec, pra, pdec))).filter(|(_, d)| *d <= POINTING_DEG).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(b, _)| b)
    });
    let (body, body_source) = match (asked_body, from_goto, from_pointing) {
        (Some(b), _, _) => (Some(b), "person"),
        (None, Some(b), _) => (Some(b), "goto"),
        (None, None, Some(b)) => (Some(b), "pointing"),
        _ => (None, "none"),
    };
    let mut moons: Vec<Value> = Vec::new();
    let mut events: Vec<Value> = Vec::new();
    let mut pole = Value::Null;
    let mut rings = Value::Null;
    let mut mars_face = Value::Null;
    match body {
        None => chips.push(json!({ "key": "pick_body" })),
        Some(Body::Jupiter) => {
            if !known {
                chips.push(json!({ "key": "north_assumed" }));
            }
            let g = positions(t);
            let pa = pole_pa_deg(t);
            pole = json!(r2(pa));
            for i in 0..4 {
                let (state, shadow) = seen(&g, i);
                let m = g.earth[i];
                let (e, n) = sky_offset(m.x, m.y, pa);
                let sh = shadow.map(|(sx, sy)| sky_offset(sx, sy, pa));
                moons.push(json!({
                    "name": NAMES[i], "state": state.word(), "east_radii": r2(e), "north_radii": r2(n),
                    "shadow": sh.map(|(se, sn)| json!({ "east_radii": r2(se), "north_radii": r2(sn) })),
                }));
                // the end of a transit and of a shadow on the disc, "about" (the theory is good to about a minute for Io, twenty for Callisto)
                if state == Seen::Transit {
                    if let Some(end) = ends_at(t, i, |x| state_at(x, i).0 == Seen::Transit) {
                        events.push(json!({ "kind": "transit", "moon": NAMES[i], "ends_unix": end.round() as i64 }));
                    }
                }
                if shadow.is_some() {
                    if let Some(end) = ends_at(t, i, |x| state_at(x, i).1) {
                        events.push(json!({ "kind": "shadow", "moon": NAMES[i], "ends_unix": end.round() as i64 }));
                    }
                }
            }
        }
        Some(Body::Saturn) => {
            if !saturnian::in_range(t) {
                // the fitted elements are good for 2020 to 2040: outside it a name would be in the wrong place
                chips.push(json!({ "key": "out_of_range" }));
            } else {
                if !known {
                    chips.push(json!({ "key": "north_assumed" }));
                }
                let s = saturnian::positions(t);
                pole = json!(r2(s.pole_pa_deg));
                for i in 0..5 {
                    let m = s.moons[i];
                    moons.push(json!({ "name": saturnian::NAMES[i], "state": saturnian::seen(&s, i).word(), "east_radii": r2(m.east), "north_radii": r2(m.north), "shadow": Value::Null }));
                }
                rings = json!({ "b_deg": r2(s.ring_b_deg), "pole_pa_deg": r2(s.pole_pa_deg), "outer_radii": saturnian::RING_OUTER_RADII });
            }
        }
        Some(Body::Mars) => {
            if !known {
                chips.push(json!({ "key": "north_assumed" }));
            }
            let m = mars::now(t);
            mars_face = json!({ "cm_west_deg": r2(m.cm_west_deg), "tilt_deg": r2(m.tilt_deg), "pole_pa_deg": r2(m.pole_pa_deg), "illuminated_pct": r2(m.illuminated * 100.0), "phase_deg": r2(m.phase_deg) });
        }
        Some(b) => chips.push(json!({ "key": "no_names_yet", "body": b.id() })),
    }
    Json(json!({
        "t": t.floor() as i64,
        "body": body.map(|b| b.id()),
        "body_source": body_source,
        "profile": profile,
        "orientation": orientation,
        "pole_pa_deg": pole,
        "rings": rings,
        "mars": mars_face,
        "moons": moons,
        "events": events,
        "chips": chips,
        "theory": match body { Some(Body::Saturn) => "Mean elements fitted to the JPL satellite ephemeris sat441l (Horizons), 2020 to 2040: 0.05 (Tethys) to 0.2 (Iapetus) Saturn radii", Some(Body::Mars) => "IAU 2009 rotational elements of Mars (central meridian to 0.2 degree)", _ => "Meeus, Astronomical Algorithms, chapter 44 (low accuracy): about 0.01 (Io) to 0.14 (Callisto) Jupiter radii" },
    }))
    .into_response()
}

/// The simulated planet scene's moons (`skyctl_core::sim::set_planet_moons_source`): each visible moon's place in the planet's radii on the SCREEN of the
/// simulated picture (north up, east on the left), so that the browser tests can check where the names land. A moon in front of the disc, behind it or
/// in Jupiter's shadow is not drawn (it is not visible on a real picture either).
pub fn simulated_moons(unix: f64) -> Vec<(f64, f64)> {
    let g = positions(unix);
    let pa = pole_pa_deg(unix);
    (0..4)
        .filter(|&i| seen(&g, i).0 == Seen::Clear)
        .map(|i| {
            let (e, n) = sky_offset(g.earth[i].x, g.earth[i].y, pa);
            (-e, -n)
        })
        .collect()
}
