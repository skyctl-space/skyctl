//! The sky's own facts that need no catalogue and no pack, for the planner (issues #1388 to #1391 of 2026-12-31, mockups in
//! docs/project/mockups-sky-ideas-2026-12-31/):
//!
//! - `GET /api/sky/events?from=&days=&kinds=&lat=&lon=`: what is coming (`skyctl_sky::coming`: Moon phases, oppositions, conjunctions, greatest
//!   elongations, eight meteor showers, eclipses), eight weeks by default, worked out offline. With a site each event says how high its body is there
//!   (`alt_deg`) and a solar eclipse says how it looks from there (`here`, the tracker's own `next_eclipse`: #141, nothing duplicated).
//! - `GET /api/sky/moon?t=&window_deg=&limit=`: the Moon's colongitude and the features on the terminator (`skyctl_sky::moonterm`).
//! - `GET`/`PUT /api/sky/darkness`: the site's sky darkness (box-level, kept in the settings file with the site), read by Tonight's ranking.
//!
//! Text-free like the rest of the sky routes: kinds, ids and numbers; the page puts the words by key (ADR 0053). The first two are worked out in the
//! sky's own pool (`429`, the cache, `503` while a video recording runs for what is not cached); neither touches the engine, a camera or the mount.

use crate::api::AppState;
use crate::plannight::{local_hhmm, Zone};
use crate::skyapi::{bad, respond, Params, Sky, SkyError};
use crate::skytonight::{place, site_key};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use skyctl_sky::coming::{coming, Event, Kind};
use skyctl_sky::darkness::{Darkness, Sky as DarkSky};
use skyctl_sky::moonterm::{near_terminator, terminator, WINDOW_DEG};
use skyctl_sky::{moon_phase, Site};
use skyctl_tracking::bodies::Body;
use std::collections::HashMap;
use std::time::Duration;

const FOREVER: Duration = Duration::from_secs(u64::MAX / 4);
const DEFAULT_DAYS: f64 = 56.0;
const MAX_DAYS: f64 = 366.0;

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn event_json(e: &Event, site: Option<Site>, z: &dyn Zone, now_from: f64, days: f64) -> Value {
    let mut m = Map::new();
    m.insert("t".into(), json!(e.t.round() as i64));
    m.insert("t_local".into(), json!(local_hhmm(z, e.t)));
    m.insert("kind".into(), json!(e.kind.word()));
    for (k, v) in [("body", e.body), ("other", e.other), ("phase", e.phase), ("name", e.name)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(v) = e.value {
        m.insert("value".into(), json!(r2(v)));
    }
    if let Some(v) = e.zhr {
        m.insert("zhr".into(), json!(v));
    }
    if let Some(v) = e.moon_illuminated {
        m.insert("moon_illuminated".into(), json!(v));
    }
    if let Some(site) = site {
        // how high the body of the event is from here: the page dims what is under the horizon, with its reason
        let body = match e.kind {
            Kind::SolarEclipse => None,
            Kind::LunarEclipse | Kind::MoonPhase | Kind::MoonConjunction => Some(Body::Moon),
            _ => e.body.and_then(Body::from_id),
        };
        if let Some(b) = body {
            let (_, _, alt, _) = skyctl_tracking::bodies::altitude_azimuth(b, e.t, site.lat_deg, site.lon_east_deg);
            m.insert("alt_deg".into(), json!(r2(alt)));
        }
        if e.kind == Kind::SolarEclipse {
            // the tracker's own answer for this place: the contacts, or nothing when the Sun is down or the path misses (#141)
            let _ = (now_from, days);
            let here = skyctl_tracking::eclipse::next_eclipse(e.t - 86400.0, 2.0, site.lat_deg, site.lon_east_deg).filter(|c| (c.max - e.t).abs() < 43200.0);
            m.insert(
                "here".into(),
                match here {
                    Some(c) => json!({ "visible": true, "kind": c.kind, "c1": c.c1.round() as i64, "max": c.max.round() as i64, "c4": c.c4.round() as i64, "magnitude": r2(c.max_magnitude), "obscuration": r2(c.max_obscuration), "sun_altitude_deg": r2(c.sun_altitude_deg) }),
                    None => json!({ "visible": false }),
                },
            );
        }
    }
    Value::Object(m)
}

/// `GET /api/sky/events?from=&days=&kinds=&lat=&lon=`
pub async fn events(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = crate::skyapi::now_unix();
    const CENTURY: f64 = 100.0 * 365.25 * 86400.0;
    let parsed = (|| {
        let from = p.num("from", now - CENTURY, now + CENTURY).map_err(|_| bad("error.sky.bad_time", &[]))?.unwrap_or(now);
        let days = p.num("days", 1.0, MAX_DAYS)?.unwrap_or(DEFAULT_DAYS).floor();
        let mut kinds: Vec<Kind> = Vec::new();
        if let Some(s) = p.0.get("kinds") {
            for w in s.split(',').map(str::trim).filter(|w| !w.is_empty()) {
                let k = Kind::from_word(w).ok_or_else(|| bad("error.sky.bad_kinds", &[]))?;
                if !kinds.contains(&k) {
                    kinds.push(k);
                }
            }
        }
        Ok((from, days, kinds, place(&p, &st)?))
    })();
    let (from, days, kinds, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    // kept to the hour: the same hour is the same answer, and an event minutes ago is still in the list
    let from_q = (from / 3600.0).floor() * 3600.0;
    let kinds_key = kinds.iter().map(|k| k.word()).collect::<Vec<_>>().join(",");
    let key = format!("events|{}|{days}|{kinds_key}|{}", from_q as i64, site_key(site));
    let rec = crate::skyapi::recording(&st);
    let r = Sky::run(&sky, key, FOREVER, rec, move |_| {
        let z = chrono::Local;
        let list: Vec<Value> = coming(from_q, days)
            .iter()
            .filter(|e| kinds.is_empty() || kinds.contains(&e.kind))
            .map(|e| event_json(e, site, &z, from_q, days))
            .collect();
        Ok(json!({
            "from": from_q as i64, "days": days as i64,
            "site": site.map(|s| json!({ "lat_deg": s.lat_deg, "lon_deg": s.lon_east_deg })),
            "events": list,
        }))
    })
    .await;
    respond(r, pack)
}

/// `GET /api/sky/moon?t=&window_deg=&limit=`
pub async fn moon(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = crate::skyapi::now_unix();
    let parsed = (|| {
        let t = p.time(now)?.unwrap_or(now);
        let window = p.num("window_deg", 1.0, 30.0)?.unwrap_or(WINDOW_DEG);
        let limit = p.num("limit", 1.0, 60.0)?.unwrap_or(12.0).floor() as usize;
        Ok((t, window, limit))
    })();
    let (t, window, limit) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let tq = (t / 60.0).floor() * 60.0;
    let key = format!("moon|{}|{window}|{limit}", tq as i64);
    let rec = crate::skyapi::recording(&st);
    let r = Sky::run(&sky, key, FOREVER, rec, move |_| {
        let term = terminator(tq);
        let ph = moon_phase(tq);
        let features: Vec<Value> = near_terminator(term.subsolar_lon_deg, window, limit)
            .iter()
            .map(|n| json!({
                "name": n.feature.name, "kind": n.feature.kind, "lat_deg": n.feature.lat_deg, "lon_deg": n.feature.lon_deg, "diameter_km": n.feature.diameter_km,
                "sun_alt_deg": r2(n.sun_alt_deg), "rising": n.rising, "past_line_deg": r2(n.past_line_deg), "best": n.best(),
            }))
            .collect();
        Ok(json!({
            "t": tq as i64,
            "colongitude_deg": r2(term.colongitude_deg), "subsolar_lon_deg": r2(term.subsolar_lon_deg), "subearth_lon_deg": r2(term.subearth_lon_deg),
            "terminator": if ph.waxing { "sunrise" } else { "sunset" },
            "moon": { "illuminated": (ph.illuminated * 1000.0).round() / 1000.0, "phase": ph.name(), "waxing": ph.waxing },
            "window_deg": window, "features": features,
            "source": skyctl_sky::moonterm::SOURCE,
        }))
    })
    .await;
    respond(r, pack)
}

// ------------------------------------------------------------------ the sky's darkness

const DARKNESS_KEY: &str = "sky_darkness";
const SQM_MIN: f64 = 15.0;
const SQM_MAX: f64 = 23.0;

/// The darkness the box has stored: not set when nothing, or something unreadable, is there.
pub fn read_darkness(config: &std::path::Path) -> DarkSky {
    let v = crate::config::read(config);
    let Some(d) = v.get(DARKNESS_KEY) else { return DarkSky::default() };
    let level = d.get("level").and_then(Value::as_str).and_then(Darkness::from_word).unwrap_or_default();
    let sqm = d.get("sqm").and_then(Value::as_f64).filter(|s| s.is_finite() && (SQM_MIN..=SQM_MAX).contains(s));
    DarkSky { level, sqm }
}

fn darkness_json(s: &DarkSky) -> Value {
    json!({
        "level": s.level.word(), "sqm": s.sqm, "sky_mag_arcsec2": s.sky_mag(), "set": s.is_set(),
        "levels": Darkness::ALL.iter().map(|d| json!({ "id": d.word(), "sky_mag_arcsec2": d.sky_mag_arcsec2(), "bortle": d.bortle(), "naked_eye_limit_mag": d.naked_eye_limit_mag() })).collect::<Vec<_>>(),
        "sqm_range": [SQM_MIN, SQM_MAX],
    })
}

/// `GET /api/sky/darkness`
pub async fn darkness_get(State(st): State<AppState>) -> Response {
    Json(darkness_json(&read_darkness(st.storage.config_file()))).into_response()
}

/// `PUT /api/sky/darkness` `{level, sqm?}`: `level` is `unknown` (not set), `city`, `suburb`, `rural` or `dark`; `sqm` (15 to 23, or null) is a meter's reading and replaces the level's.
pub async fn darkness_put(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let refuse = |key: &str| (StatusCode::BAD_REQUEST, Json(crate::api::error_body(&crate::msg::keyed(key, &[("min", SQM_MIN.to_string()), ("max", SQM_MAX.to_string())])))).into_response();
    let Some(level) = body.get("level").and_then(Value::as_str).and_then(Darkness::from_word) else { return refuse("error.sky.bad_darkness") };
    let sqm = match body.get("sqm") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_f64().filter(|s| s.is_finite() && (SQM_MIN..=SQM_MAX).contains(s)) {
            Some(s) => Some((s * 100.0).round() / 100.0),
            None => return refuse("error.sky.bad_sqm"),
        },
    };
    let value = if level == Darkness::Unknown && sqm.is_none() { Value::Null } else { json!({ "level": level.word(), "sqm": sqm }) };
    if let Err(e) = crate::config::set(st.storage.config_file(), DARKNESS_KEY, value) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(crate::api::error_body(&e))).into_response();
    }
    Json(darkness_json(&DarkSky { level, sqm })).into_response()
}
