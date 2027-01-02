//! `GET /api/sky/tonight` and `GET /api/sky/lists/{uuid}?tonight=true` (milestone I4 of the sky integration plan; ADR 0070, ADR 0072): what is worth
//! observing for the box's site on one night, and the same row data for the items of an observation list.
//!
//! Everything is worked out in the sky's own pool (`Sky::run`: the same `429`, the same cache and the same recording rule as the other sky routes) and
//! none of it touches the engine thread, a camera or the mount. The answer is a function of the site (rounded to 0.01 degree), the night, the parameters,
//! the pack version and the revision of the list and of the person's objects, and nothing else: the same inputs give the same bytes (the order of every
//! list is total: ties end at the id). The clock is read once, to pick "tonight" when no `date` is given.
//!
//! **The night** is the 24 hours from a local mean solar noon (`skyctl_sky::visibility::night_start`): the night in progress, or the next one once the
//! Sun is up. `date=YYYY-MM-DD` names the evening it starts on.
//!
//! **A row** (`hours_above`): the time in the night, in astronomical darkness (Sun below -18 degrees), that the object is above `min_alt_deg`.
//! `rise`, `transit` and `set` are at that same altitude limit for an object of the catalogue and at the horizon for the Sun, the Moon and the planets.
//! `best_time` is the moment of greatest altitude within the dark time. `warning` is a key (`sky.tonight.too_low`: never above the limit in the dark;
//! `sky.tonight.moon_near`: the Moon is up and within 30 degrees of the object at its best time) or null.
//!
//! **The ranking** of the general list: whole half hours of darkness above the limit, discounted for the Moon ([`moon_penalty`]: a bright Moon that is up
//! pushes down what is near it, and galaxies and reflection or dark nebulae more than clusters, and those more than emission nebulae, planetary nebulae and
//! supernova remnants, which a narrowband filter saves) first (more is better; with no Moon it is the half hours alone), then the brighter, then the higher at its
//! best, then the larger, then the id. A list's items keep the list's order. An object with no magnitude (a dark cloud of Lynds' catalogue, an RCW emission
//! region) comes after those that have one within its half-hour block and is ranked by its height and then its size, never by a brightness it does not
//! have; a `max_mag` limit leaves such objects out (they have no magnitude to compare). **Once each:** an object that carries a Caldwell number another
//! catalogue object has as its own designation (NGC 869 and NGC 884 are the Double Cluster, "C 14") is left out of the general list, the Caldwell object
//! stands for them.
//!
//! **Never trust a list.** An item is a reference: `dso:`, `star:` and `body:` resolve through the catalogue (a reference that does not is marked
//! `resolved: false`, never guessed), `user:` through the store's memory by a parsed UUID, and its stored position is the only position used.

use crate::api::AppState;
use crate::limits::Horizon;
use crate::skyapi::{bad, body_target, now_unix, r3, recording, respond, secs, Params, Sky, SkyError};
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::catalogue::{Catalogue, Object, Source, BODIES};
use skyctl_sky::events::{rise_transit_set, Events, Visibility, STANDARD_HORIZON_DEG};
use skyctl_sky::separation::moon_separation_deg;
use skyctl_sky::target::Target;
use skyctl_sky::time::{civil_from_unix, local_noon, unix_from_civil};
use skyctl_sky::twilight::{object_windows, sun_dark_intervals, twilights, Interval, SunLimit, Twilight, ASTRONOMICAL_DEG, SUNRISE_DEG};
use skyctl_sky::visibility::{night_start, state_word};
use skyctl_sky::{moon_phase, Site};
use skyctl_tracking::bodies::Body;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// The defaults and the bounds of the parameters.
pub const DEFAULT_MIN_ALT: f64 = 30.0;
pub const DEFAULT_MIN_HOURS: f64 = 2.0;
pub const DEFAULT_LIMIT: usize = 50;
pub const MAX_LIMIT: usize = 200;
/// The Moon this close (degrees) to an object, and above the horizon, is a warning.
pub const MOON_NEAR_DEG: f64 = 30.0;
const MAX_TYPES: usize = 16;
/// A night's answer never changes: it is kept until the cache needs the place.
const FOREVER: Duration = Duration::from_secs(u64::MAX / 4);
const STEP: f64 = 300.0;

pub const WARN_TOO_LOW: &str = "sky.tonight.too_low";
pub const WARN_MOON_NEAR: &str = "sky.tonight.moon_near";

/// What a request asked, checked.
#[derive(Clone, Debug)]
struct Ask {
    min_alt: f64,
    min_hours: f64,
    types: Vec<String>,
    max_mag: Option<f64>,
    limit: usize,
    offset: usize,
    date: Option<(i64, i64, i64)>,
    /// The site's sky (#1391): not set ranks exactly as before the setting existed.
    sky: skyctl_sky::darkness::Sky,
}

fn parse_ask(p: &Params, now: f64) -> Result<Ask, SkyError> {
    let min_alt = p.num("min_alt_deg", 0.0, 89.0)?.unwrap_or(DEFAULT_MIN_ALT);
    let min_hours = p.num("min_hours", 0.0, 24.0)?.unwrap_or(DEFAULT_MIN_HOURS);
    let max_mag = p.num("max_mag", -30.0, 40.0)?;
    let limit = match p.0.get("limit") {
        None => DEFAULT_LIMIT,
        Some(s) => match s.trim().parse::<usize>() {
            Ok(n) if (1..=MAX_LIMIT).contains(&n) => n,
            _ => return Err(bad("error.sky.bad_limit", &[("max", MAX_LIMIT.to_string())])),
        },
    };
    let offset = match p.0.get("offset") {
        None => 0,
        Some(s) => match s.trim().parse::<usize>() {
            Ok(n) if n <= crate::skystore::MAX_ITEMS => n,
            _ => return Err(bad("error.sky.bad_number", &[("name", "offset".into()), ("min", "0".into()), ("max", crate::skystore::MAX_ITEMS.to_string())])),
        },
    };
    let mut types: Vec<String> = Vec::new();
    if let Some(s) = p.0.get("types") {
        for w in s.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            if w.len() > 32 || !w.chars().all(|c| c.is_ascii_lowercase() || c == '_') || types.len() >= MAX_TYPES {
                return Err(bad("error.sky.bad_types", &[("max", MAX_TYPES.to_string())]));
            }
            if !types.iter().any(|t| t == w) {
                types.push(w.to_string());
            }
        }
        types.sort();
    }
    let date = match p.0.get("date") {
        None => None,
        Some(s) => Some(parse_date(s, now).ok_or_else(|| bad("error.sky.bad_date", &[]))?),
    };
    Ok(Ask { min_alt, min_hours, types, max_mag, limit, offset, date, sky: Default::default() })
}

/// `YYYY-MM-DD`, a real day within 100 years of now.
pub(crate) fn parse_date(s: &str, now: f64) -> Option<(i64, i64, i64)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (s[0..4].parse().ok()?, s[5..7].parse().ok()?, s[8..10].parse().ok()?);
    let u = unix_from_civil(y, m, d, 12, 0, 0.0);
    let (y2, m2, d2, ..) = civil_from_unix(u);
    // a day that is not on the calendar (the 31st of April) comes back as another day
    let century = 100.0 * 365.25 * 86400.0;
    ((y2, m2, d2) == (y, m, d) && (u - now).abs() <= century).then_some((y, m, d))
}

/// The start of the night to work out: the evening of `date`, else the night in progress or the next.
pub(crate) fn night_t0(site: Site, date: Option<(i64, i64, i64)>, now: f64) -> f64 {
    match date {
        Some((y, m, d)) => local_noon(unix_from_civil(y, m, d, 12, 0, 0.0), site.lon_east_deg),
        None => night_start(site, now),
    }
}

/// The place of the request: the box's, or `lat` and `lon` together. `None` without any (the answer then says so, it is not an error).
pub(crate) fn place(p: &Params, st: &AppState) -> Result<Option<Site>, SkyError> {
    let given = p.0.contains_key("lat") || p.0.contains_key("lon");
    match p.site(st) {
        Ok(s) => Ok(Some(s)),
        Err(SkyError::NoSite) if !given => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn site_key(s: Option<Site>) -> String {
    s.map_or("-".to_string(), |s| format!("{:.2},{:.2}", s.lat_deg, s.lon_east_deg))
}

fn mag_key(m: Option<f64>) -> String {
    m.map_or("-".to_string(), |m| format!("{m}"))
}

// ------------------------------------------------------------------ the Moon

/// How much a lit sky costs an object of this kind: little where a narrowband filter cuts the moonlight, all of it for faint continuum light.
fn moon_sensitivity(kind: &str) -> f64 {
    match kind {
        "emission_nebula" | "planetary_nebula" | "supernova_remnant" | "cluster_nebula" => 0.3,
        "open_cluster" | "globular_cluster" | "star_group" | "star" => 0.5,
        "nebula" | "nova" | "other" => 0.7,
        _ => 1.0,
    }
}

/// How much of an object's dark hours the Moon takes away, 0 to 0.9: the lit fraction (0 when the Moon is down at the object's best time) times the kind's
/// sensitivity times the distance (all of it within 30 degrees, down to 0.4 of it from 150 degrees on: a full Moon brightens the whole sky).
pub fn moon_penalty(illuminated: f64, moon_up: bool, separation_deg: f64, kind: &str) -> f64 {
    if !moon_up {
        return 0.0;
    }
    let near = ((150.0 - separation_deg) / 120.0).clamp(0.0, 1.0);
    0.9 * illuminated.clamp(0.0, 1.0) * moon_sensitivity(kind) * (0.4 + 0.6 * near)
}

/// The first key of the ranking: the whole half hours above the limit in the dark, less the Moon's share, in whole half hours.
fn ranked_half_hours(hours: f64, penalty: f64) -> f64 {
    ((hours * 2.0).floor() * (1.0 - penalty)).round()
}

// ------------------------------------------------------------------ the maths of one row

/// What is worked out for one target before anything costs a second look at the Moon.
struct Core {
    events: Events,
    windows: Vec<Interval>,
    hours: f64,
    /// (time, altitude) of the greatest altitude within the dark windows.
    best: Option<(f64, f64)>,
}

/// A sidereal day in seconds: a fixed object's up-time repeats at this interval.
const SIDEREAL_DAY: f64 = 86164.0905;

/// The dark intervals during which a FIXED object is above the limit its `events` were made for, from the closed form (the rise, the transit and the set)
/// instead of a sample every two minutes: the same edges to the second, and the catalogue is thousands of objects on a Pi.
fn fixed_windows(events: &Events, dark: &[Interval]) -> Vec<Interval> {
    match (events.visibility, events.rise, events.transit, events.set) {
        (Visibility::NeverRises, ..) => Vec::new(),
        (Visibility::AlwaysAbove, ..) => dark.to_vec(),
        (_, Some(rise), Some(tr), Some(set)) => {
            // it is up for the time from a rise to the next set (the first of each in the window may come in either order)
            let half = (set - rise).rem_euclid(SIDEREAL_DAY) / 2.0;
            let mut out = Vec::new();
            for k in [-1.0, 0.0, 1.0] {
                let (a, b) = (tr + k * SIDEREAL_DAY - half, tr + k * SIDEREAL_DAY + half);
                for iv in dark {
                    let (s, e) = (iv.start.max(a), iv.end.min(b));
                    if e > s {
                        out.push(Interval { start: s, end: e });
                    }
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// The windows of the night where the target is above `min_alt` in the dark, and where it is highest in them.
fn core(target: Target, site: Site, t0: f64, dark: &[Interval], min_alt: f64, event_limit: f64, horizon: &Horizon) -> Core {
    let events = rise_transit_set(target, site, t0, event_limit);
    let windows = match target {
        Target::Fixed { .. } if event_limit == min_alt => fixed_windows(&events, dark),
        _ => object_windows(target, site, dark, min_alt),
    };
    let windows = crate::limits::clear_windows(horizon, None, target, site, windows);
    // (the sum of nothing is -0.0)
    let hours = windows.iter().map(|i| i.seconds()).sum::<f64>() / 3600.0 + 0.0;
    let best = match (windows.first(), windows.last()) {
        (Some(a), Some(b)) => {
            let s = target.sampler(site, 0.5 * (a.start + b.end));
            let mut cands: Vec<f64> = Vec::new();
            for iv in &windows {
                let n = ((iv.end - iv.start) / STEP).ceil().max(1.0) as usize;
                cands.extend((0..=n).map(|k| (iv.start + k as f64 * STEP).min(iv.end)));
                if let Some(tr) = events.transit.filter(|tr| *tr >= iv.start && *tr <= iv.end) {
                    cands.push(tr);
                }
            }
            // the earliest of equal altitudes, so the answer does not depend on the order the candidates were made in
            cands.sort_by(f64::total_cmp);
            cands.into_iter().map(|t| (t, s.altitude(t))).fold(None, |best: Option<(f64, f64)>, c| match best {
                Some(b) if b.1 >= c.1 => Some(b),
                _ => Some(c),
            })
        }
        _ => None,
    };
    Core { events, windows, hours, best }
}

/// The text-free facts about one target, as a row. `moon`: whether the Moon's distance and warning are wanted (the Sun's and the Moon's own are not).
fn row_json(id: &str, name: &str, kind: &str, mag: Option<f64>, target: Target, site: Site, t0: f64, c: &Core, min_hours: f64, moon: bool) -> Value {
    let t_ref = c.best.map_or(t0 + 43200.0, |b| b.0);
    let (moon_sep, moon_up) = if moon {
        let m = Target::Body(Body::Moon);
        (Some(moon_separation_deg(target, site, t_ref)), m.alt_az(site, t_ref).0 > 0.0)
    } else {
        (None, false)
    };
    let warning = if !moon {
        None
    } else if c.hours <= 0.0 {
        Some(WARN_TOO_LOW)
    } else if moon_sep.is_some_and(|s| s < MOON_NEAR_DEG) && moon_up {
        Some(WARN_MOON_NEAR)
    } else {
        None
    };
    json!({
        "id": id, "name": name, "kind": kind, "mag": mag,
        "state": state_word(c.events.visibility),
        "rise": c.events.rise.map(secs), "transit": c.events.transit.map(secs), "set": c.events.set.map(secs),
        "transit_alt_deg": c.events.transit_altitude_deg.map(r3),
        "best_time": c.best.map(|b| secs(b.0)),
        "max_alt_deg": c.best.map(|b| r3(b.1)).or(c.events.transit_altitude_deg.map(r3)),
        "hours_above": (c.hours * 100.0).round() / 100.0,
        "meets": c.hours > 0.0 && c.hours >= min_hours,
        "windows": c.windows.iter().map(|i| json!({ "start": secs(i.start), "end": secs(i.end) })).collect::<Vec<_>>(),
        "moon_separation_deg": moon_sep.map(r3),
        "warning": warning,
    })
}

fn sun_limit_json(l: &SunLimit) -> Value {
    json!({ "state": state_word(l.visibility), "dusk": l.down.map(secs), "dawn": l.up.map(secs) })
}

/// What is the same for every row: the night, its twilights, the Moon's phase and the Sun, the Moon and the planets.
fn night_json(site: Site, t0: f64, dark: &[Interval], min_alt: f64, min_hours: f64, horizon: &Horizon) -> Value {
    let mut twi = serde_json::Map::new();
    for (w, l) in twilights(site, t0) {
        let name = match w {
            Twilight::Sunset => "sunset",
            Twilight::Civil => "civil",
            Twilight::Nautical => "nautical",
            Twilight::Astronomical => "astronomical",
        };
        twi.insert(name.into(), sun_limit_json(&l));
    }
    // the phase at the middle of the night (the local midnight)
    let mid = t0 + 43200.0;
    let ph = moon_phase(mid);
    let mut bodies = Vec::new();
    for name in BODIES {
        let Some(target) = body_target(name) else { continue };
        let is_sun = name == "Sun";
        let limit = if is_sun { SUNRISE_DEG } else { STANDARD_HORIZON_DEG };
        let c = if is_sun {
            Core { events: rise_transit_set(target, site, t0, limit), windows: Vec::new(), hours: 0.0, best: None }
        } else {
            core(target, site, t0, dark, min_alt, limit, horizon)
        };
        let kind = if is_sun { "sun" } else if name == "Moon" { "moon" } else { "planet" };
        let mut r = row_json(&format!("body:{name}"), name, kind, None, target, site, t0, &c, min_hours, !is_sun && name != "Moon");
        r["horizon_deg"] = json!(limit);
        bodies.push(r);
    }
    let (y, m, d, ..) = civil_from_unix(t0 + site.lon_east_deg / 15.0 * 3600.0);
    json!({
        "date": format!("{y:04}-{m:02}-{d:02}"),
        "window": { "start": secs(t0), "end": secs(t0 + 86400.0) },
        "twilight": twi,
        "dark": dark.iter().map(|i| json!({ "start": secs(i.start), "end": secs(i.end) })).collect::<Vec<_>>(),
        "moon": {
            "illuminated": (ph.illuminated * 1000.0).round() / 1000.0, "phase": ph.name(), "waxing": ph.waxing,
            "age_deg": r3(ph.age_deg), "elongation_deg": r3(ph.elongation_deg), "at": secs(mid),
        },
        "bodies": bodies,
    })
}

/// The ids of a group or a kind: an object passes when `types` is empty and it is a deep-sky object, or when it names its group or its kind.
fn wanted(o: &Object, types: &[String]) -> bool {
    if types.is_empty() {
        return o.group() == "dso";
    }
    types.iter().any(|t| t == o.group() || t == o.kind)
}

/// The place of an object of the catalogue or of the person (never a body).
fn target_of(o: &Object) -> Option<Target> {
    match (o.ra_hours, o.dec_deg) {
        (Some(ra), Some(dec)) => Some(Target::fixed(ra, dec)),
        _ => None,
    }
}

fn pack_json(cat: Option<&Catalogue>) -> Value {
    cat.map_or(Value::Null, |c| json!({ "state": "ready", "version": c.pack_version }))
}

// ------------------------------------------------------------------ the general list

fn tonight_answer(sky: &Sky, site: Site, t0: f64, a: &Ask, horizon: &Horizon) -> Result<Value, SkyError> {
    let cat = sky.catalogue()?;
    let users = crate::skystoreapi::as_sky_objects(&sky.store.objects().1);
    let dark = sun_dark_intervals(site, t0, t0 + 86400.0, ASTRONOMICAL_DEG);
    // the cheap reject: an object that never gets as high as the limit anywhere in the night has a declination too far from the latitude
    let reach = |dec: f64| 90.0 - (site.lat_deg - dec).abs() >= a.min_alt;
    let mut found: Vec<(Core, &Object, Target)> = Vec::new();
    for o in cat.iter().chain(users.iter()) {
        if !wanted(o, &a.types) || a.max_mag.is_some_and(|m| o.mag.is_none_or(|v| v > m)) {
            continue;
        }
        if o.source == Source::Catalogue && cat.caldwell_twin(o).is_some() {
            continue;
        }
        let (Some(target), Some(dec)) = (target_of(o), o.dec_deg) else { continue };
        if !reach(dec) {
            continue;
        }
        let c = core(target, site, t0, &dark, a.min_alt, a.min_alt, horizon);
        if c.hours > 0.0 && c.hours >= a.min_hours {
            found.push((c, o, target));
        }
    }
    let illuminated = moon_phase(t0 + 43200.0).illuminated;
    let moon = Target::Body(Body::Moon);
    let mut found: Vec<(f64, Core, &Object, Target, f64)> = found
        .into_iter()
        .map(|(c, o, target)| {
            let t = c.best.map_or(t0 + 43200.0, |b| b.0);
            let penalty = moon_penalty(illuminated, moon.alt_az(site, t).0 > 0.0, moon_separation_deg(target, site, t), o.kind);
            // the sky's own discount (#1391): zero, and the Moon's penalty untouched to the bit, when the darkness is not set
            let lp = skyctl_sky::darkness::penalty(a.sky, moon_sensitivity(o.kind), o.mag, o.major_arcmin, o.minor_arcmin);
            let penalty = skyctl_sky::darkness::combine(penalty, lp);
            (ranked_half_hours(c.hours, penalty), c, o, target, lp)
        })
        .collect();
    found.sort_by(|a, b| {
        let (x, y) = ((&a.1, a.2), (&b.1, b.2));
        b.0.total_cmp(&a.0)
            .then_with(|| x.1.mag.unwrap_or(99.0).total_cmp(&y.1.mag.unwrap_or(99.0)))
            .then_with(|| y.0.best.map_or(-99.0, |b| b.1).total_cmp(&x.0.best.map_or(-99.0, |b| b.1)))
            .then_with(|| y.1.major_arcmin.unwrap_or(0.0).total_cmp(&x.1.major_arcmin.unwrap_or(0.0)))
            .then_with(|| x.1.id.cmp(&y.1.id))
    });
    let total = found.len();
    let objects: Vec<Value> = found
        .iter()
        .skip(a.offset)
        .take(a.limit)
        .map(|(_, c, o, target, lp)| {
            let mut r = row_json(&o.id, &o.name, o.kind, o.mag, *target, site, t0, c, a.min_hours, true);
            // only when the sky is set (#1391), so that an answer without it is the answer there always was: how much the sky takes off this object, 0 to 1
            if a.sky.is_set() {
                r["sky_penalty"] = json!((lp * 100.0).round() / 100.0);
            }
            r["source"] = json!(if o.source == Source::User { "user" } else { "catalogue" });
            r["ra_hours"] = json!(o.ra_hours.map(|v| (v * 1e6).round() / 1e6));
            r["dec_deg"] = json!(o.dec_deg.map(|v| (v * 1e5).round() / 1e5));
            r["constellation"] = json!(o.constellation);
            r
        })
        .collect();
    let mut out = night_json(site, t0, &dark, a.min_alt, a.min_hours, horizon);
    out["site"] = json!({ "lat_deg": site.lat_deg, "lon_deg": site.lon_east_deg });
    out["params"] = params_json(a);
    out["total"] = json!(total);
    out["objects"] = json!(objects);
    out["pack"] = pack_json(Some(&cat));
    Ok(out)
}

fn params_json(a: &Ask) -> Value {
    let mut v = json!({ "min_alt_deg": a.min_alt, "min_hours": a.min_hours, "types": a.types, "max_mag": a.max_mag, "limit": a.limit, "offset": a.offset });
    // only when set, so that an answer without it is the answer there always was
    if a.sky.is_set() {
        v["sky"] = json!({ "level": a.sky.level.word(), "sqm": a.sky.sqm, "sky_mag_arcsec2": a.sky.sky_mag() });
    }
    v
}

/// The answer when there is no site: 200, not an error (a page shows its empty state from the key).
fn no_site() -> Response {
    Json(json!({ "site": null, "reason_key": "error.sky.no_site", "objects": [], "bodies": [], "total": 0 })).into_response()
}

/// `GET /api/sky/tonight?date=&min_alt_deg=&min_hours=&types=&max_mag=&limit=&offset=&list=&lat=&lon=`
pub async fn tonight(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = now_unix();
    let parsed = (|| {
        let a = parse_ask(&p, now)?;
        let list = match p.0.get("list") {
            None => None,
            Some(l) => {
                let u = crate::skystore::parse_uuid(l).ok_or(SkyError::NotFound)?;
                Some(u)
            }
        };
        Ok((a, list, place(&p, &st)?))
    })();
    let (mut a, list, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    // the site's sky: the box's setting, or `darkness=` (and `sqm=`) to see what another sky would do
    a.sky = crate::skycoming::read_darkness(st.storage.config_file());
    if let Some(w) = p.0.get("darkness") {
        match skyctl_sky::darkness::Darkness::from_word(w) {
            Some(l) => a.sky = skyctl_sky::darkness::Sky { level: l, sqm: None },
            None => return respond(Err(bad("error.sky.bad_darkness", &[])), pack),
        }
    }
    match p.num("sqm", 15.0, 23.0) {
        Ok(Some(v)) => a.sky.sqm = Some(v),
        Ok(None) => {}
        Err(e) => return respond(Err(e), pack),
    }
    let Some(site) = site else { return no_site() };
    let sky_key = if a.sky.is_set() { format!("{}:{:?}", a.sky.level.word(), a.sky.sqm) } else { "-".to_string() };
    let t0 = night_t0(site, a.date, now);
    let pack_version = match sky.pack_info() {
        v if v["state"] == "ready" => v["version"].as_str().unwrap_or("").to_string(),
        _ => "-".to_string(),
    };
    let night = (t0 / 60.0).round() as i64;
    let horizon = st.opts.night.horizon();
    let rec = recording(&st);
    let r = match list {
        None => {
            let key = format!("tonight|{}|{night}|{}|{}|{}|{}|{}|{}|{}|{pack_version}|u{}|{}|{sky_key}", site_key(Some(site)), a.min_alt, a.min_hours, a.types.join(","), mag_key(a.max_mag), a.limit, a.offset, "-", sky.store.objects_rev(), horizon.key());
            let a2 = a.clone();
            sky.run(key, FOREVER, rec, move |sky| tonight_answer(sky, site, t0, &a2, &horizon)).await
        }
        Some(uuid) => {
            let Some(rev) = sky.store.list_rev(&uuid) else { return respond(Err(SkyError::NotFound), pack) };
            let key = format!("tonight|{}|{night}|{}|{}|{}|{}|{}|{}|{uuid}.{rev}|{pack_version}|u{}|{}", site_key(Some(site)), a.min_alt, a.min_hours, "-", "-", a.limit, a.offset, sky.store.objects_rev(), horizon.key());
            let a2 = a.clone();
            sky.run(key, FOREVER, rec, move |sky| list_answer(sky, site, t0, &a2, &uuid, &horizon)).await
        }
    };
    respond(r, pack)
}

// ------------------------------------------------------------------ a list's items

/// The row data of the items of a list, from `a.offset` for at most `a.limit`, in the list's order, and the night they are for.
fn list_rows(sky: &Sky, site: Site, t0: f64, a: &Ask, uuid: &str, horizon: &Horizon) -> Result<(crate::skystore::List, Vec<Value>, Value, Option<Arc<Catalogue>>), SkyError> {
    let list = sky.store.list(uuid).ok_or(SkyError::NotFound)?;
    let dark = sun_dark_intervals(site, t0, t0 + 86400.0, ASTRONOMICAL_DEG);
    // the catalogue is needed only for a reference that is in it; a box without the pack still answers the rest
    let needs_pack = list.items.iter().skip(a.offset).take(a.limit).any(|i| i.reference.starts_with("dso:") || i.reference.starts_with("star:"));
    let cat = match sky.catalogue() {
        Ok(c) => Some(c),
        Err(e) if needs_pack => return Err(e),
        Err(_) => None,
    };
    let rows = list
        .items
        .iter()
        .skip(a.offset)
        .take(a.limit)
        .map(|item| {
            let r = item.reference.as_str();
            let resolved: Option<(String, String, &'static str, Option<f64>, Target, bool)> = if let Some(name) = r.strip_prefix("body:") {
                BODIES.contains(&name).then(|| body_target(name)).flatten().map(|t| (r.to_string(), name.to_string(), if name == "Sun" { "sun" } else if name == "Moon" { "moon" } else { "planet" }, None, t, true))
            } else if r.starts_with("user:") {
                sky.store.user_object(r).and_then(|u| {
                    let o = crate::skystoreapi::as_sky_object(&u);
                    target_of(&o).map(|t| (o.id.clone(), o.name.clone(), o.kind, o.mag, t, false))
                })
            } else {
                cat.as_ref().and_then(|c| c.get(r)).and_then(|o| target_of(o).map(|t| (o.id.clone(), o.name.clone(), o.kind, o.mag, t, false)))
            };
            match resolved {
                Some((id, name, kind, mag, target, body)) => {
                    let limit = match (body, name.as_str()) {
                        (true, "Sun") => SUNRISE_DEG,
                        (true, _) => STANDARD_HORIZON_DEG,
                        _ => a.min_alt,
                    };
                    let c = if name == "Sun" && body {
                        Core { events: rise_transit_set(target, site, t0, limit), windows: Vec::new(), hours: 0.0, best: None }
                    } else {
                        core(target, site, t0, &dark, a.min_alt, limit, horizon)
                    };
                    let mut row = row_json(&id, &name, kind, mag, target, site, t0, &c, a.min_hours, !(body && (name == "Sun" || name == "Moon")));
                    row["ref"] = json!(r);
                    row["resolved"] = json!(true);
                    row["note"] = json!(item.note);
                    row
                }
                None => json!({ "ref": r, "note": item.note, "resolved": false, "id": r, "warning": Value::Null, "meets": false }),
            }
        })
        .collect();
    let mut night = night_json(site, t0, &dark, a.min_alt, a.min_hours, horizon);
    night["site"] = json!({ "lat_deg": site.lat_deg, "lon_deg": site.lon_east_deg });
    night["params"] = params_json(a);
    Ok((list, rows, night, cat))
}

/// `GET /api/sky/tonight?list=<uuid>`: the items of a list, each with its row.
fn list_answer(sky: &Sky, site: Site, t0: f64, a: &Ask, uuid: &str, horizon: &Horizon) -> Result<Value, SkyError> {
    let (list, rows, mut night, cat) = list_rows(sky, site, t0, a, uuid, horizon)?;
    night["list"] = json!({ "id": list.id, "name": list.name, "rev": list.rev, "count": list.items.len(), "next": list.next });
    night["total"] = json!(list.items.len());
    night["items"] = json!(rows);
    night["pack"] = pack_json(cat.as_deref());
    Ok(night)
}

/// `GET /api/sky/lists/{uuid}?tonight=true`: the list as it is stored, each item with a `tonight` row, and the night they are for. Without a site the
/// list is answered with `tonight: null` and the reason.
pub async fn list_with_tonight(st: &AppState, uuid: String, q: HashMap<String, String>, list: crate::skystore::List) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = now_unix();
    let parsed = (|| {
        let mut a = parse_ask(&p, now)?;
        // the whole list unless the caller pages it
        if !p.0.contains_key("limit") {
            a.limit = crate::skystore::MAX_ITEMS;
        }
        Ok((a, place(&p, st)?))
    })();
    let (a, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let mut doc = serde_json::to_value(&list).unwrap_or(Value::Null);
    let Some(site) = site else {
        doc["tonight"] = Value::Null;
        doc["reason_key"] = json!("error.sky.no_site");
        return Json(doc).into_response();
    };
    let t0 = night_t0(site, a.date, now);
    let pack_version = match sky.pack_info() {
        v if v["state"] == "ready" => v["version"].as_str().unwrap_or("").to_string(),
        _ => "-".to_string(),
    };
    let horizon = st.opts.night.horizon();
    let key = format!("listrows|{}|{}|{}|{}|{}|{}|{uuid}.{}|{pack_version}|u{}|{}", site_key(Some(site)), (t0 / 60.0).round() as i64, a.min_alt, a.min_hours, a.limit.min(crate::skystore::MAX_ITEMS), a.offset, list.rev, sky.store.objects_rev(), horizon.key());
    let u = uuid.clone();
    let r = sky
        .run(key, FOREVER, recording(st), move |sky| {
            let (l, rows, night, cat) = list_rows(sky, site, t0, &a, &u, &horizon)?;
            let mut doc = serde_json::to_value(&l).map_err(|_| SkyError::Failed)?;
            // each item keeps its place and gets its row; an item the window left out has none
            if let Some(items) = doc["items"].as_array_mut() {
                for (i, row) in rows.into_iter().enumerate() {
                    if let Some(item) = items.get_mut(a.offset + i) {
                        item["tonight"] = row;
                    }
                }
            }
            let mut night = night;
            night.as_object_mut().map(|m| m.remove("bodies"));
            doc["tonight"] = night;
            doc["pack"] = pack_json(cat.as_deref());
            Ok(doc)
        })
        .await;
    respond(r, pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header;
    use std::sync::Mutex;
    use crate::api::{router, Options};
    use crate::skyapi::SkyPool;
    use axum::body::Body;
    use axum::http::StatusCode;
    use std::path::PathBuf;
    use std::time::Instant;
    use tower::ServiceExt;

    struct Rig {
        app: axum::Router,
        sky: Arc<Sky>,
        dir: PathBuf,
    }

    fn rig_with(name: &str, pool: SkyPool) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-skytonight-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pack_dir = dir.join("pack");
        skyctl_sky::testpack::write_test_pack(&pack_dir).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(Sky::with_pool(vec![pack_dir], pool));
        let opts = Options { sky: sky.clone(), ..Default::default() };
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, sky, dir }
    }

    fn rig(name: &str) -> Rig {
        rig_with(name, SkyPool::new(2, 8))
    }

    async fn get(app: &axum::Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
        let r = app.clone().oneshot(axum::http::Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
        let (st, hd) = (r.status(), r.headers().clone());
        let b = axum::body::to_bytes(r.into_body(), 8_000_000).await.unwrap();
        (st, hd, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    fn near(a: i64, b: f64, tol_s: f64, what: &str) {
        assert!((a as f64 - b).abs() <= tol_s, "{what}: {a} is {:.0} s from {b}", a as f64 - b);
    }

    fn day(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> f64 {
        unix_from_civil(y, m, d, h, mi, s as f64)
    }

    #[test]
    fn a_bright_moon_costs_near_and_broadband_targets_most() {
        let p = |illum, up, sep, kind| moon_penalty(illum, up, sep, kind);
        assert_eq!(p(1.0, false, 10.0, "galaxy"), 0.0, "a Moon that is down costs nothing");
        assert_eq!(p(0.0, true, 10.0, "galaxy"), 0.0, "nor does a new one");
        assert!(p(1.0, true, 30.0, "galaxy") > p(1.0, true, 150.0, "galaxy"), "near costs more than far");
        assert!(p(1.0, true, 90.0, "galaxy") > p(1.0, true, 90.0, "open_cluster") && p(1.0, true, 90.0, "open_cluster") > p(1.0, true, 90.0, "emission_nebula"));
        assert!(p(1.0, true, 0.0, "galaxy") <= 0.9 && p(1.0, true, 180.0, "galaxy") > 0.0, "a full Moon brightens the whole sky and never removes everything");
        assert_eq!((ranked_half_hours(8.2, 0.0), ranked_half_hours(8.2, 0.5)), (16.0, 8.0), "with no Moon the key is the half hours, as before");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn under_a_full_moon_a_target_far_from_it_ranks_above_one_beside_it() {
        let r = rig("moonrank");
        let site = Site::new(40.0, 0.0);
        let t0 = night_t0(site, Some((2024, 12, 15)), 0.0);
        let (ra, dec) = Target::Body(skyctl_tracking::bodies::Body::Moon).apparent(site, t0 + 43200.0);
        let add = |name: &str, ra_deg: f64, dec_deg: f64, mag: f64, i| r.sky.store.create_object(&crate::skystore::ObjectIn { name: Some(name.into()), ra_deg: Some(ra_deg), dec_deg: Some(dec_deg), mag: Some(mag), ..Default::default() }, Some(i)).unwrap().0;
        // the same whole half hours of dark for both, and the one beside the Moon is the brighter: without the Moon's say it would come first
        add("Beside", ra * 15.0, dec, 5.0, 0);
        add("Away", (ra * 15.0 + 315.0) % 360.0, 60.0, 9.0, 1);
        let order = |v: &Value| v["objects"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let (s, _, full) = get(&r.app, "/api/sky/tonight?lat=40&lon=0&date=2024-12-15&types=user&min_hours=1").await;
        assert_eq!(s, StatusCode::OK, "{full}");
        let halves: Vec<f64> = full["objects"].as_array().unwrap().iter().map(|o| (o["hours_above"].as_f64().unwrap() * 2.0).floor()).collect();
        assert!(halves[0] <= halves[1] + 1.0, "the far one is not first for its hours: {full}");
        assert_eq!(order(&full), ["Away", "Beside"], "{full}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn without_a_site_it_answers_200_with_a_reason() {
        let r = rig("nosite");
        let (s, _, v) = get(&r.app, "/api/sky/tonight").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!((v["site"].clone(), v["reason_key"].clone(), v["objects"].clone()), (Value::Null, json!("error.sky.no_site"), json!([])), "{v}");
        // a place given in the request is a site
        let (s, _, v) = get(&r.app, "/api/sky/tonight?lat=40&lon=-100&date=2026-10-15").await;
        assert_eq!(s, StatusCode::OK);
        assert!(v["site"]["lat_deg"] == json!(40.0) && v["reason_key"].is_null(), "{v}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// Hand-computed: at the equator on the 20th of March 2024 (the equinox is 03:06 UTC) the Sun's declination is 0, so the hour angle of the Sun's
    /// upper limb at -0.833 degree is acos(sin(-0.833)) = 90.833 degrees = 6 h 3 m 20 s either side of the transit. The equation of time is -7 m 25 s,
    /// so the transit is at 12:07:25 UTC on the Greenwich meridian: sunset 18:10:45, and the next sunrise 06:03:55 (the equation of time is 15 s
    /// smaller a day later). Tolerance two minutes. Twilights: the Sun at -18 degrees is 18 + 0.833 degrees further, 1 h 12 m more at this latitude.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_sun_rises_transits_and_sets_where_a_hand_computation_puts_it() {
        let r = rig("sun");
        let (s, _, v) = get(&r.app, "/api/sky/tonight?lat=0&lon=0&date=2024-03-20").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["date"], json!("2024-03-20"));
        assert_eq!(v["window"]["start"], json!(day(2024, 3, 20, 12, 0, 0) as i64));
        let sun = v["bodies"].as_array().unwrap().iter().find(|b| b["id"] == "body:Sun").unwrap();
        near(sun["transit"].as_i64().unwrap(), day(2024, 3, 20, 12, 7, 25), 120.0, "solar transit");
        near(sun["set"].as_i64().unwrap(), day(2024, 3, 20, 18, 10, 45), 120.0, "sunset");
        near(sun["rise"].as_i64().unwrap(), day(2024, 3, 21, 6, 3, 55), 120.0, "sunrise");
        assert!((sun["transit_alt_deg"].as_f64().unwrap() - 90.0).abs() < 0.3, "{sun}");
        // the twilights: dusk at sunset, then 72 minutes of astronomical twilight less the sunset's own 3 minutes
        let tw = &v["twilight"];
        near(tw["sunset"]["dusk"].as_i64().unwrap(), day(2024, 3, 20, 18, 10, 45), 120.0, "sunset in the twilight block");
        near(tw["astronomical"]["dusk"].as_i64().unwrap(), day(2024, 3, 20, 19, 20, 0), 240.0, "astronomical dusk");
        assert!(tw["civil"]["dusk"].as_i64() < tw["nautical"]["dusk"].as_i64() && tw["nautical"]["dusk"].as_i64() < tw["astronomical"]["dusk"].as_i64(), "{tw}");
        assert_eq!(v["dark"].as_array().unwrap().len(), 1, "one dark night: {}", v["dark"]);
        // the Moon of that night: 22 days old (the full Moon was the 25th: it was waxing, three days from full is gibbous, 0.9 lit or so)
        assert_eq!(v["moon"]["waxing"], json!(true), "{}", v["moon"]);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A star of the catalogue on the meridian: at the equator a point with right ascension `a` crosses the meridian when the local sidereal time is `a`.
    /// The sidereal time at 0 h UT on 2024-03-20 from the published formula (Meeus 12.3): 6.697374558 + 0.06570982441908 D hours, D the days since J2000.0
    /// at 0 h (JD 2460389.5, D = 8844.5). M 42 is at 5.5881 h in J2000 and about 71 s more in the equinox of 2024.22 (precession 2.95 s a year in right
    /// ascension at its declination, for 24.2 years). Tolerance 30 s.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_object_transits_when_the_sidereal_time_is_its_right_ascension() {
        let r = rig("transit");
        let (s, _, v) = get(&r.app, "/api/sky/tonight?lat=0&lon=0&date=2024-03-20&min_hours=0.5&min_alt_deg=20&limit=200").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let m42 = v["objects"].as_array().unwrap().iter().find(|o| o["id"] == "dso:NGC 1976").unwrap_or_else(|| panic!("M 42 is up in the dark: {v}"));
        let d0 = 2460389.5 - 2451545.0;
        let gmst0_h = (6.697374558_f64 + 0.06570982441908 * d0).rem_euclid(24.0);
        let ra_h: f64 = 83.8221 / 15.0 + 71.5 / 3600.0;
        let ut_h = ((ra_h - gmst0_h).rem_euclid(24.0)) / 1.00273790935;
        near(m42["transit"].as_i64().unwrap(), day(2024, 3, 20, 0, 0, 0) + ut_h * 3600.0, 30.0, "M 42 transit");
        // at the equator the object reaches 90 - |dec| (dec -5.39 degrees)
        assert!((m42["transit_alt_deg"].as_f64().unwrap() - (90.0 - 5.3911)).abs() < 0.05, "{m42}");
        // with the limit at 20 degrees it rises and sets at the hour angle acos(sin 20 / cos 5.39) = 70.0 degrees: 4 h 40 m either side of the transit
        let tr = m42["transit"].as_i64().unwrap() as f64;
        let ha = (20f64.to_radians().sin() / 5.3911f64.to_radians().cos()).acos().to_degrees();
        let half = ha / 15.0 * 3600.0 / 1.00273790935;
        near(m42["set"].as_i64().unwrap(), tr + half, 30.0, "M 42 set at 20 degrees");
        // the best time is in the dark, the hours are the part of the night above the limit after the Sun is under -18 degrees
        let dark_start = v["dark"][0]["start"].as_i64().unwrap();
        let best = m42["best_time"].as_i64().unwrap();
        assert!(best >= dark_start && (best - dark_start) <= 1, "it was past the transit when the dark began, so the best time is that moment: {m42}");
        let hours = m42["hours_above"].as_f64().unwrap();
        let expect = (tr + half - dark_start as f64) / 3600.0;
        assert!((hours - expect).abs() < 0.02, "{hours} against {expect}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_list_is_ranked_filtered_and_bounded_and_the_same_inputs_give_the_same_answer() {
        let r = rig("rank");
        let q = "/api/sky/tonight?lat=40&lon=-100&date=2026-10-10&min_hours=0.5"; // a new Moon: the ranking is by the hours alone
        let (s, _, a) = get(&r.app, q).await;
        assert_eq!(s, StatusCode::OK, "{a}");
        let (_, _, b) = get(&r.app, q).await;
        assert_eq!(a, b, "the same inputs, the same answer");
        // the same again with the cache emptied by a different pack-less key: ask through a second router sharing nothing
        let r2 = rig("rank2");
        let (_, _, c) = get(&r2.app, q).await;
        assert_eq!(a, c, "and not by the cache's grace");
        let objs = a["objects"].as_array().unwrap();
        assert!(!objs.is_empty() && a["total"].as_u64().unwrap() as usize == objs.len(), "{a}");
        // deep-sky objects only by default
        assert!(objs.iter().all(|o| o["id"].as_str().unwrap().starts_with("dso:")), "{a}");
        // every row has what the page needs and is above the limit for at least the hours asked
        for o in objs {
            assert!(o["hours_above"].as_f64().unwrap() >= 0.5 && o["meets"] == true, "{o}");
            assert!(o["max_alt_deg"].as_f64().unwrap() >= 30.0 - 0.01, "{o}");
        }
        // ranked: whole half hours, then the brighter
        let key = |o: &Value| ((o["hours_above"].as_f64().unwrap() * 2.0).floor(), o["mag"].as_f64().unwrap_or(99.0));
        for w in objs.windows(2) {
            let (x, y) = (key(&w[0]), key(&w[1]));
            assert!(x.0 > y.0 || (x.0 == y.0 && x.1 <= y.1), "ranked: {} then {}", w[0]["id"], w[1]["id"]);
        }
        // limit and offset
        let (_, _, one) = get(&r.app, &format!("{q}&limit=1")).await;
        assert_eq!(one["objects"].as_array().unwrap().len(), 1);
        assert_eq!(one["objects"][0], objs[0]);
        assert_eq!(one["total"], a["total"]);
        let (_, _, two) = get(&r.app, &format!("{q}&limit=1&offset=1")).await;
        assert_eq!(two["objects"][0], objs[1]);
        // a brighter magnitude limit drops the fainter
        let (_, _, bright) = get(&r.app, &format!("{q}&max_mag=3.5")).await;
        assert!(bright["objects"].as_array().unwrap().iter().all(|o| o["mag"].as_f64().unwrap() <= 3.5), "{bright}");
        // the stars on request, a kind word too
        let (_, _, stars) = get(&r.app, &format!("{q}&types=star")).await;
        let ids: Vec<&str> = stars["objects"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"star:91262") && ids.iter().all(|i| i.starts_with("star:")), "{stars}");
        let (_, _, gal) = get(&r.app, &format!("{q}&types=galaxy")).await;
        assert!(gal["objects"].as_array().unwrap().iter().all(|o| o["kind"] == "galaxy"), "{gal}");
        // a minimum altitude nothing reaches
        let (_, _, none) = get(&r.app, "/api/sky/tonight?lat=40&lon=-100&date=2026-10-15&min_alt_deg=89&min_hours=1").await;
        assert_eq!((none["total"].clone(), none["objects"].clone()), (json!(0), json!([])), "{none}");
        // the inputs are checked
        for bad_q in ["min_alt_deg=95", "min_hours=-1", "limit=0", "limit=201", "limit=x", "types=GALAXY", "date=2024-02-31", "date=2024-2-3", "date=1800-01-01", "max_mag=nan", "lat=100"] {
            let (s, _, v) = get(&r.app, &format!("/api/sky/tonight?lon=1&{bad_q}")).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{bad_q}: {v}");
            assert!(v["key"].as_str().is_some_and(|k| k.starts_with("error.sky.")), "{bad_q}: {v}");
        }
        let _ = std::fs::remove_dir_all(&r.dir);
        let _ = std::fs::remove_dir_all(&r2.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_double_cluster_is_listed_once_and_objects_with_no_magnitude_rank_by_height_then_size() {
        let r = rig("nomag");
        let q = "/api/sky/tonight?lat=0&lon=0&date=2026-01-15&min_alt_deg=20&min_hours=0.5&limit=200";
        let (s, _, a) = get(&r.app, q).await;
        assert_eq!(s, StatusCode::OK, "{a}");
        let objs = a["objects"].as_array().unwrap();
        let ids: Vec<&str> = objs.iter().map(|o| o["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"dso:C 14"), "the Caldwell object stands for the cluster: {ids:?}");
        assert!(!ids.contains(&"dso:NGC 869") && !ids.contains(&"dso:NGC 884"), "once, not three times: {ids:?}");
        // the cards still open the two clusters (Tonight leaves them out of its list, nothing more)
        let (s, _, c) = get(&r.app, "/api/sky/objects/dso:NGC%20869").await;
        assert_eq!(s, StatusCode::OK, "{c}");
        // an object with no magnitude comes after those with one in its block, and among themselves by height, then size
        assert!(ids.contains(&"dso:LDN 1622") && ids.contains(&"dso:RCW 38"), "{ids:?}");
        let key = |o: &Value| ((o["hours_above"].as_f64().unwrap() * 2.0).floor(), o["mag"].as_f64().unwrap_or(99.0));
        for w in objs.windows(2) {
            let (x, y) = (key(&w[0]), key(&w[1]));
            assert!(x.0 > y.0 || (x.0 == y.0 && x.1 <= y.1), "ranked: {} then {}", w[0]["id"], w[1]["id"]);
            if x == y && w[0]["mag"].is_null() {
                assert!(w[0]["max_alt_deg"].as_f64() >= w[1]["max_alt_deg"].as_f64(), "no magnitude: higher first, {} then {}", w[0]["id"], w[1]["id"]);
            }
        }
        // a magnitude limit leaves them out: they have none to compare
        let (_, _, bright) = get(&r.app, &format!("{q}&max_mag=12")).await;
        assert!(bright["objects"].as_array().unwrap().iter().all(|o| !o["mag"].is_null()), "{bright}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    fn make_list(sky: &Sky, items: &[&str]) -> String {
        let inp = crate::skystore::ListIn {
            name: Some("Tonight".into()),
            items: Some(items.iter().map(|r| crate::skystore::ItemIn { reference: Some(r.to_string()), note: Some(format!("note {r}")) }).collect()),
            ..Default::default()
        };
        sky.store.create_list(&inp).unwrap().id
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_list_is_evaluated_item_by_item_and_what_it_cannot_resolve_is_said() {
        let r = rig("list");
        // an object of the person's at the place of Polaris and one that never gets up (dec -80 at latitude 40), and a reference that names nothing
        let polar = r.sky.store.create_object(&crate::skystore::ObjectIn { name: Some("Home".into()), ra_deg: Some(37.95), dec_deg: Some(89.26), ..Default::default() }, Some(0)).unwrap().0;
        let south = r.sky.store.create_object(&crate::skystore::ObjectIn { name: Some("Far south".into()), ra_deg: Some(100.0), dec_deg: Some(-80.0), ..Default::default() }, Some(1)).unwrap().0;
        let list = make_list(&r.sky, &["dso:NGC 224", "body:Moon", &polar.id, &south.id, "dso:Nothing 1", "user:00000000-0000-4000-8000-000000000000"]);
        let q = format!("/api/sky/tonight?lat=40&lon=-100&date=2026-10-15&list={list}");
        let (s, _, v) = get(&r.app, &q).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(v["objects"].is_null() && v["list"]["count"] == 6 && v["list"]["name"] == "Tonight", "{v}");
        let items = v["items"].as_array().unwrap();
        let refs: Vec<&str> = items.iter().map(|i| i["ref"].as_str().unwrap()).collect();
        assert_eq!(refs[0], "dso:NGC 224");
        assert_eq!(items.len(), 6, "the list's own order, every item");
        let resolved: Vec<bool> = items.iter().map(|i| i["resolved"].as_bool().unwrap()).collect();
        assert_eq!(resolved, [true, true, true, true, false, false], "{items:?}");
        let m31 = &items[0];
        assert_eq!(m31["note"], json!("note dso:NGC 224"));
        assert!(m31["hours_above"].as_f64().unwrap() > 2.0 && m31["rise"].is_i64() && m31["transit"].is_i64() && m31["set"].is_i64() && m31["best_time"].is_i64(), "{m31}");
        assert!(m31["max_alt_deg"].as_f64().unwrap() > 60.0, "M 31 passes high at latitude 40: {m31}");
        // a list gives rows for items that do not meet the limit (a page shows them greyed with the reason), the object that never rises is `too_low`
        assert_eq!((items[3]["hours_above"].clone(), items[3]["warning"].clone(), items[3]["meets"].clone()), (json!(0.0), json!("sky.tonight.too_low"), json!(false)), "{}", items[3]);
        // Polaris' place is above 30 degrees all night at 40 degrees north: the whole dark time
        let dark_h: f64 = v["dark"].as_array().unwrap().iter().map(|i| (i["end"].as_i64().unwrap() - i["start"].as_i64().unwrap()) as f64 / 3600.0).sum();
        assert!(dark_h > 8.0 && (items[2]["hours_above"].as_f64().unwrap() - dark_h).abs() < 0.02, "{dark_h} {}", items[2]);
        assert_eq!(items[2]["state"], json!("always_above"));
        // an unresolved item says so and nothing else
        assert_eq!(items[4]["warning"], Value::Null);
        assert!(items[4]["hours_above"].is_null() && items[4]["rise"].is_null(), "{}", items[4]);
        // the Moon is a body: rise and set at the horizon, no Moon distance of its own
        assert!(items[1]["moon_separation_deg"].is_null() && items[1]["id"] == "body:Moon", "{}", items[1]);
        // an unknown list is a 404, the list alone does not depend on the pack
        let (s, _, _) = get(&r.app, "/api/sky/tonight?lat=40&lon=-100&list=00000000-0000-4000-8000-000000000001").await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _, _) = get(&r.app, "/api/sky/tonight?lat=40&lon=-100&list=../../etc/passwd").await;
        assert_eq!(s, StatusCode::NOT_FOUND);

        // the list route with ?tonight=true: the document as it is stored, each item with its row, the ETag the list's
        let (s, hd, w) = get(&r.app, &format!("/api/sky/lists/{list}?tonight=true&lat=40&lon=-100&date=2026-10-15")).await;
        assert_eq!(s, StatusCode::OK, "{w}");
        assert_eq!(hd.get(header::ETAG).and_then(|h| h.to_str().ok()), Some("\"1\""));
        let wi = w["items"].as_array().unwrap();
        assert_eq!(wi.len(), 6);
        for (i, it) in wi.iter().enumerate() {
            assert_eq!(it["ref"], items[i]["ref"]);
            assert_eq!(it["tonight"]["hours_above"], items[i]["hours_above"], "item {i}");
            assert_eq!(it["tonight"]["resolved"], items[i]["resolved"]);
        }
        assert!(w["tonight"]["twilight"].is_object() && w["tonight"]["moon"]["illuminated"].is_f64() && w["tonight"]["bodies"].is_null(), "{}", w["tonight"]);
        // without ?tonight the document is the plain one
        let (_, _, plain) = get(&r.app, &format!("/api/sky/lists/{list}")).await;
        assert!(plain["tonight"].is_null() && plain["items"][0]["tonight"].is_null());
        // without a site: the list, tonight null, the reason
        let (s, _, ns) = get(&r.app, &format!("/api/sky/lists/{list}?tonight=true")).await;
        assert_eq!(s, StatusCode::OK);
        assert!(ns["tonight"].is_null() && ns["reason_key"] == "error.sky.no_site" && ns["items"].as_array().unwrap().len() == 6, "{ns}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// The full Moon of 15 December 2024 is up all night; an object of the person's put where the Moon is at midnight is warned about, one on the other
    /// side of the sky is not.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_object_close_to_the_moon_is_warned_about() {
        let r = rig("moonwarn");
        let site = Site::new(40.0, 0.0);
        let t0 = night_t0(site, Some((2024, 12, 15)), 0.0);
        let (ra, dec) = Target::Body(skyctl_tracking::bodies::Body::Moon).apparent(site, t0 + 43200.0);
        let close = r.sky.store.create_object(&crate::skystore::ObjectIn { name: Some("Next to the Moon".into()), ra_deg: Some(ra * 15.0), dec_deg: Some(dec), ..Default::default() }, Some(0)).unwrap().0;
        let far = r.sky.store.create_object(&crate::skystore::ObjectIn { name: Some("Away".into()), ra_deg: Some((ra * 15.0 + 120.0) % 360.0), dec_deg: Some(60.0), ..Default::default() }, Some(1)).unwrap().0;
        let list = make_list(&r.sky, &[&close.id, &far.id]);
        let (s, _, v) = get(&r.app, &format!("/api/sky/tonight?lat=40&lon=0&date=2024-12-15&list={list}")).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        // the evening after the full Moon (09:02 UTC): 0.99 lit and already waning
        assert!(v["moon"]["illuminated"].as_f64().unwrap() > 0.97 && v["moon"]["waxing"] == false, "{}", v["moon"]);
        let it = v["items"].as_array().unwrap();
        assert!(it[0]["moon_separation_deg"].as_f64().unwrap() < 30.0, "{}", it[0]);
        assert_eq!(it[0]["warning"], json!(WARN_MOON_NEAR), "{}", it[0]);
        assert!(it[1]["moon_separation_deg"].as_f64().unwrap() > 30.0 && it[1]["warning"].is_null(), "{}", it[1]);
        // the person's objects join the ranked list when `types` says so
        let (_, _, u) = get(&r.app, "/api/sky/tonight?lat=40&lon=0&date=2024-12-15&types=user&min_hours=1").await;
        let names: Vec<&str> = u["objects"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"Next to the Moon") && u["objects"][0]["source"] == "user", "{u}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_pool_refuses_when_full_and_the_answer_is_kept_by_the_list_revision() {
        let r = rig_with("busy", SkyPool::new(1, 1));
        let list = make_list(&r.sky, &["dso:NGC 224"]);
        let q = format!("/api/sky/tonight?lat=40&lon=-100&date=2026-10-15&list={list}");
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let rx = Arc::new(Mutex::new(rx));
        let mut held = Vec::new();
        for i in 0..2 {
            let rx = rx.clone();
            held.push(r.sky.pool.submit(move || { let _ = rx.lock().unwrap().recv(); }).unwrap());
            if i == 0 {
                let t0 = Instant::now();
                while r.sky.pool.running() != 1 {
                    assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        }
        let (s, hd, v) = get(&r.app, &q).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::TOO_MANY_REQUESTS, json!("error.sky.busy")), "{v}");
        assert!(hd.contains_key(header::RETRY_AFTER));
        for _ in 0..2 {
            tx.send(()).unwrap();
        }
        for h in held {
            h.await.unwrap();
        }
        let t0 = Instant::now();
        let first = loop {
            let (s, _, v) = get(&r.app, &q).await;
            if s == StatusCode::OK {
                break v;
            }
            assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
            assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        assert_eq!(first["items"].as_array().unwrap().len(), 1);
        // a changed list is a new key: the new item is in the next answer, not the cached one
        let inp = crate::skystore::ListIn {
            name: Some("Tonight".into()),
            items: Some(["dso:NGC 224", "dso:NGC 221"].iter().map(|r| crate::skystore::ItemIn { reference: Some(r.to_string()), note: None }).collect()),
            force: true,
            ..Default::default()
        };
        r.sky.store.update_list(&list, &inp, None).unwrap();
        let t0 = Instant::now();
        loop {
            let (s, _, v) = get(&r.app, &q).await;
            if s == StatusCode::OK {
                assert_eq!(v["items"].as_array().unwrap().len(), 2, "{v}");
                break;
            }
            assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
