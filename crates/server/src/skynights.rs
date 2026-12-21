//! `GET /api/sky/night` (the Tonight timeline of the Plan workspace, docs/project/deep-sky/plan-workspace.md and panels.md `ds.tonight`): the facts of ONE night
//! that need no catalogue: the Sun's four twilights, the dark window, the Moon's phase and the stretches of the night it is up. The same maths as
//! `GET /api/sky/tonight` and the plan's check use (`skyctl_sky::twilight`, `night_start`, `moon_phase`); this route exists because that route answers only
//! with the sky pack installed and the timeline does not need it (dusk, dawn and the Moon are the same with or without the pack).
//!
//! Worked out in the sky's own pool like the other sky routes (`429`, the cache, `503` while a recording runs for what is not cached). Every time is
//! `{t, t_local}`: Unix seconds and the box's local `HH:MM` (the page never guesses the box's zone). No side effect; nothing here touches the engine thread,
//! a camera or the mount.

use crate::api::AppState;
use crate::plannight::{local_hhmm, Zone};
use crate::skyapi::{respond, Params, Sky};
use crate::skytonight::{night_t0, parse_date, place, site_key};
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::events::STANDARD_HORIZON_DEG;
use skyctl_sky::twilight::{object_windows, sun_dark_intervals, twilights, Interval, SunLimit, Twilight, ASTRONOMICAL_DEG};
use skyctl_sky::visibility::state_word;
use skyctl_sky::{moon_phase, Site};
use skyctl_tracking::bodies::Body;
use skyctl_sky::Target;
use std::collections::HashMap;
use std::time::Duration;

/// A night's answer never changes: it is kept until the cache needs the place.
const FOREVER: Duration = Duration::from_secs(u64::MAX / 4);

/// A moment as the API shows it.
fn at(z: &dyn Zone, t: f64) -> Value {
    json!({ "t": t.round() as i64, "t_local": local_hhmm(z, t) })
}

fn span(z: &dyn Zone, i: &Interval) -> Value {
    json!({ "start": at(z, i.start), "end": at(z, i.end) })
}

fn limit(z: &dyn Zone, l: &SunLimit) -> Value {
    json!({ "state": state_word(l.visibility), "dusk": l.down.map(|t| at(z, t)), "dawn": l.up.map(|t| at(z, t)) })
}

/// The night that starts at `t0` (a local mean solar noon), in `z`'s local times.
pub fn night_facts(site: Site, t0: f64, z: &dyn Zone) -> Value {
    let t1 = t0 + 86400.0;
    let mut twi = serde_json::Map::new();
    for (w, l) in twilights(site, t0) {
        let name = match w {
            Twilight::Sunset => "sunset",
            Twilight::Civil => "civil",
            Twilight::Nautical => "nautical",
            Twilight::Astronomical => "astronomical",
        };
        twi.insert(name.into(), limit(z, &l));
    }
    let dark = sun_dark_intervals(site, t0, t1, ASTRONOMICAL_DEG);
    let moon_up = object_windows(Target::Body(Body::Moon), site, &[Interval { start: t0, end: t1 }], STANDARD_HORIZON_DEG);
    // the phase at the middle of the night, as `GET /api/sky/tonight` says it
    let mid = t0 + 43200.0;
    let ph = moon_phase(mid);
    let (y, m, d, ..) = skyctl_sky::time::civil_from_unix(t0 + site.lon_east_deg / 15.0 * 3600.0);
    json!({
        "site": { "lat_deg": site.lat_deg, "lon_deg": site.lon_east_deg },
        "date": format!("{y:04}-{m:02}-{d:02}"),
        "window": { "start": at(z, t0), "end": at(z, t1) },
        "twilight": twi,
        "dark": dark.iter().map(|i| span(z, i)).collect::<Vec<_>>(),
        "moon": {
            "illuminated": (ph.illuminated * 1000.0).round() / 1000.0, "phase": ph.name(), "waxing": ph.waxing,
            "up": moon_up.iter().map(|i| span(z, i)).collect::<Vec<_>>(),
        },
    })
}

/// `GET /api/sky/night?date=&lat=&lon=`
pub async fn night(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = crate::skyapi::now_unix();
    let parsed = (|| {
        let date = match p.0.get("date") {
            None => None,
            Some(s) => Some(parse_date(s, now).ok_or_else(|| crate::skyapi::bad("error.sky.bad_date", &[]))?),
        };
        Ok((date, place(&p, &st)?))
    })();
    let (date, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let Some(site) = site else {
        return Json(json!({ "site": null, "reason_key": "error.sky.no_site", "dark": [] })).into_response();
    };
    let t0 = night_t0(site, date, now);
    let key = format!("night|{}|{}", site_key(Some(site)), (t0 / 60.0).round() as i64);
    let rec = crate::skyapi::recording(&st);
    let r = Sky::run(&sky, key, FOREVER, rec, move |_| Ok(night_facts(site, t0, &chrono::Local))).await;
    respond(r, pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plannight::FixedZone;
    use skyctl_sky::time::{local_noon, unix_from_civil};

    // a fictitious place and a fixed zone: nothing here is anybody's site
    const SITE: Site = Site { lat_deg: 47.0, lon_east_deg: 8.0 };

    fn night_of(y: i64, m: i64, d: i64) -> Value {
        night_facts(SITE, local_noon(unix_from_civil(y, m, d, 12, 0, 0.0), SITE.lon_east_deg), &FixedZone(3600))
    }

    fn t(v: &Value) -> i64 {
        v["t"].as_i64().unwrap()
    }

    #[test]
    fn the_twilights_come_in_order_and_the_dark_lies_inside_them() {
        let v = night_of(2026, 12, 21);
        let tw = &v["twilight"];
        let (s, c, n, a) = (t(&tw["sunset"]["dusk"]), t(&tw["civil"]["dusk"]), t(&tw["nautical"]["dusk"]), t(&tw["astronomical"]["dusk"]));
        assert!(s < c && c < n && n < a, "dusk in order: {tw}");
        let dawn = |k: &str| t(&tw[k]["dawn"]);
        assert!(dawn("astronomical") < dawn("nautical") && dawn("nautical") < dawn("civil") && dawn("civil") < dawn("sunset"), "dawn in order: {tw}");
        let dark = v["dark"].as_array().unwrap();
        assert_eq!(dark.len(), 1, "{v}");
        // the dark window is the astronomical dusk to the astronomical dawn, to the minute
        assert!((t(&dark[0]["start"]) - a).abs() <= 60 && (t(&dark[0]["end"]) - dawn("astronomical")).abs() <= 60, "{v}");
        // the times are local: a fixed zone of one hour east of UTC
        assert_eq!(dark[0]["start"]["t_local"].as_str().unwrap().len(), 5);
        assert_eq!(v["date"], json!("2026-12-21"));
    }

    #[test]
    fn the_moon_is_up_where_its_altitude_says_and_its_phase_matches_the_other_route() {
        let v = night_of(2026, 12, 21);
        let ill = v["moon"]["illuminated"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&ill), "{v}");
        let t0 = local_noon(unix_from_civil(2026, 12, 21, 12, 0, 0.0), SITE.lon_east_deg);
        let ph = moon_phase(t0 + 43200.0);
        assert_eq!(v["moon"]["phase"], json!(ph.name()));
        let up = v["moon"]["up"].as_array().unwrap();
        let moon = Target::Body(Body::Moon);
        for i in up {
            let mid = (t(&i["start"]) + t(&i["end"])) as f64 / 2.0;
            assert!(moon.alt_az(SITE, mid).0 > STANDARD_HORIZON_DEG, "up in the middle of {i}");
        }
        // and below the horizon just outside a span that does not touch the night's edges
        for i in up {
            let (a, b) = (t(&i["start"]) as f64, t(&i["end"]) as f64);
            if a > t0 + 600.0 {
                assert!(moon.alt_az(SITE, a - 600.0).0 < STANDARD_HORIZON_DEG + 0.5, "down before {i}");
            }
            if b < t0 + 86400.0 - 600.0 {
                assert!(moon.alt_az(SITE, b + 600.0).0 < STANDARD_HORIZON_DEG + 0.5, "down after {i}");
            }
        }
    }

    #[test]
    fn a_polar_summer_has_no_dark_and_a_polar_winter_has_a_whole_one() {
        let north = Site { lat_deg: 78.0, lon_east_deg: 15.0 };
        let summer = night_facts(north, local_noon(unix_from_civil(2026, 6, 21, 12, 0, 0.0), 15.0), &FixedZone(7200));
        assert_eq!(summer["dark"], json!([]), "{summer}");
        assert_eq!(summer["twilight"]["astronomical"]["state"], json!("always_above"), "{summer}");
        let winter = night_facts(north, local_noon(unix_from_civil(2026, 12, 21, 12, 0, 0.0), 15.0), &FixedZone(3600));
        assert!(!winter["dark"].as_array().unwrap().is_empty(), "{winter}");
        assert_eq!(winter["twilight"]["sunset"]["state"], json!("never_rises"), "{winter}");
        assert!(winter["twilight"]["sunset"]["dusk"].is_null(), "no sunset in the polar night: {winter}");
    }
}
