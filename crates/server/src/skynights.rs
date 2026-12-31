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
use crate::skyapi::{bad, respond, Params, Sky, SkyError};
use crate::skytonight::{night_t0, parse_date, place, site_key};
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::events::STANDARD_HORIZON_DEG;
use skyctl_sky::twilight::{object_windows, sun_dark_intervals, twilights, Interval, SunLimit, Twilight, ASTRONOMICAL_DEG};
use skyctl_sky::visibility::state_word;
use skyctl_sky::separation::separation_deg;
use skyctl_sky::time::{civil_from_unix, local_noon, unix_from_civil};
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
    night_facts_with(site, t0, z, None)
}

/// The altitude of a body every 10 minutes from `t0` for 24 hours, 145 values to a tenth of a degree.
const SAMPLE_STEP_S: f64 = 600.0;
fn altitudes(t0: f64, f: impl Fn(f64) -> f64) -> Vec<f64> {
    (0..=144).map(|i| (f(t0 + f64::from(i) * SAMPLE_STEP_S) * 10.0).round() / 10.0).collect()
}

/// `night_facts` and, with a `target`, the altitude samples of that target too (`samples.target`).
pub fn night_facts_with(site: Site, t0: f64, z: &dyn Zone, target: Option<Target>) -> Value {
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
    let (y, m, d, ..) = civil_from_unix(t0 + site.lon_east_deg / 15.0 * 3600.0);
    let moon_t = Target::Body(Body::Moon);
    let mut samples = json!({
        "start": t0.round() as i64, "step_s": SAMPLE_STEP_S as i64,
        "sun": altitudes(t0, |t| skyctl_sky::twilight::sun_altitude(site, t)),
        "moon": altitudes(t0, |t| moon_t.alt_az(site, t).0),
    });
    if let Some(tg) = target {
        samples["target"] = json!(altitudes(t0, |t| tg.alt_az(site, t).0));
    }
    json!({
        "site": { "lat_deg": site.lat_deg, "lon_deg": site.lon_east_deg },
        "date": format!("{y:04}-{m:02}-{d:02}"),
        "samples": samples,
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
            Some(s) => Some(parse_date(s, now).ok_or_else(|| bad("error.sky.bad_date", &[]))?),
        };
        // a target's samples: its J2000 place, both or neither
        let tg = match (p.num("ra_hours", 0.0, 24.0)?, p.num("dec_deg", -90.0, 90.0)?) {
            (Some(ra), Some(dec)) => Some(Target::fixed(ra, dec)),
            (None, None) => None,
            _ => return Err(bad("error.sky.bad_number", &[("name", "ra_hours and dec_deg together".into()), ("min", "-".into()), ("max", "-".into())])),
        };
        Ok((date, place(&p, &st)?, tg))
    })();
    let (date, site, tg) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let Some(site) = site else {
        return Json(json!({ "site": null, "reason_key": "error.sky.no_site", "dark": [] })).into_response();
    };
    let t0 = night_t0(site, date, now);
    let tkey = tg.map_or("-".to_string(), |t| format!("{t:?}"));
    let key = format!("night|{}|{}|{tkey}", site_key(Some(site)), (t0 / 60.0).round() as i64);
    let rec = crate::skyapi::recording(&st);
    let r = Sky::run(&sky, key, FOREVER, rec, move |_| Ok(night_facts_with(site, t0, &chrono::Local, tg))).await;
    respond(r, pack)
}

// ------------------------------------------------------------------ the month

/// The Moon's bucket (seconds) the plan's own moon rule uses (`plannight.rs`): the separation is judged once in ten minutes.
const MOON_BUCKET_S: f64 = 600.0;
/// The grid the hours of a target are counted on inside its windows.
const STEP_S: f64 = 300.0;

/// What the month needs of one plan target: where it is and the plan's own limits for it.
#[derive(Clone, Debug, PartialEq)]
pub struct MonthTarget {
    pub id: String,
    pub name: String,
    pub number: usize,
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub min_alt_deg: f64,
    pub moon_min_sep_deg: Option<f64>,
    pub max_alt_deg: Option<f64>,
    pub moon_max_illumination_pct: Option<f64>,
    pub moon_down_only: bool,
}

/// The civil dates `(y, m, d)` of the evenings of a month.
fn evenings(y: i64, m: i64) -> Vec<(i64, i64, i64)> {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let first = unix_from_civil(y, m, 1, 12, 0, 0.0);
    let days = ((unix_from_civil(ny, nm, 1, 12, 0, 0.0) - first) / 86400.0).round() as i64;
    (1..=days).map(|d| (y, m, d)).collect()
}

/// The month `y`-`m`: for every evening the dark time, the Moon's phase and how long the Moon is up in the dark; and, for the plan's targets, the dark time
/// each is above its minimum altitude (`hours`) and the part of it the plan's own Moon rule allows (`usable`: the Moon farther than the target's
/// `moon_min_sep_deg`, judged in ten minute buckets as the dry run does; with no such rule it is `hours`). `best` is the three evenings with the most usable
/// time of each target, the less lit Moon first on a tie, then the earlier evening.
pub fn month_facts(site: Site, y: i64, m: i64, targets: &[MonthTarget], horizon: &crate::limits::Horizon) -> Value {
    let moon = Target::Body(Body::Moon);
    let mut nights = Vec::new();
    // per target, per evening: (hours, usable hours)
    let mut per: Vec<Vec<(f64, f64)>> = vec![Vec::new(); targets.len()];
    let mut lit: Vec<f64> = Vec::new();
    let days = evenings(y, m);
    for &(yy, mm, dd) in &days {
        let t0 = local_noon(unix_from_civil(yy, mm, dd, 12, 0, 0.0), site.lon_east_deg);
        let dark = sun_dark_intervals(site, t0, t0 + 86400.0, ASTRONOMICAL_DEG);
        let dark_s: f64 = dark.iter().map(Interval::seconds).sum();
        let moon_s: f64 = object_windows(moon, site, &dark, STANDARD_HORIZON_DEG).iter().map(Interval::seconds).sum();
        let ph = moon_phase(t0 + 43200.0);
        lit.push(ph.illuminated);
        nights.push(json!({ "date": format!("{yy:04}-{mm:02}-{dd:02}"), "dark_s": dark_s.round() as i64, "moon_up_dark_s": moon_s.round() as i64, "moon_illuminated": (ph.illuminated * 1000.0).round() / 1000.0 }));
        // the Moon's place once for every bucket of this night's dark, shared by the targets
        let mut moon_at: std::collections::HashMap<i64, (f64, f64)> = std::collections::HashMap::new();
        for (k, tg) in targets.iter().enumerate() {
            let target = Target::fixed(tg.ra_deg / 15.0, tg.dec_deg);
            let windows = crate::limits::clear_windows(horizon, tg.max_alt_deg, target, site, object_windows(target, site, &dark, tg.min_alt_deg));
            let hours: f64 = windows.iter().map(Interval::seconds).sum::<f64>() / 3600.0;
            let rules = crate::limits::Rules { moon_min_sep_deg: None, moon_max_illumination_pct: tg.moon_max_illumination_pct, moon_down_only: tg.moon_down_only, max_alt_deg: None };
            let usable = match tg.moon_min_sep_deg {
                None if tg.moon_max_illumination_pct.is_none() && !tg.moon_down_only => hours,
                min => {
                    let s = target.sampler(site, t0 + 43200.0);
                    let mut ok = 0.0;
                    for w in &windows {
                        let n = ((w.end - w.start) / STEP_S).ceil().max(1.0) as usize;
                        for i in 0..n {
                            let (a, b) = (w.start + i as f64 * STEP_S, (w.start + (i + 1) as f64 * STEP_S).min(w.end));
                            let bucket = (a / MOON_BUCKET_S).floor() as i64;
                            let (mra, mdec) = *moon_at.entry(bucket).or_insert_with(|| moon.apparent(site, bucket as f64 * MOON_BUCKET_S));
                            let (ra, dec) = s.radec(a);
                            if min.is_none_or(|min| separation_deg(ra, dec, mra, mdec) >= min) && crate::limits::moon_closed(&rules, target, site, bucket as f64 * MOON_BUCKET_S).is_none() {
                                ok += b - a;
                            }
                        }
                    }
                    ok / 3600.0
                }
            };
            per[k].push(((hours * 100.0).round() / 100.0, (usable * 100.0).round() / 100.0));
        }
    }
    let rows: Vec<Value> = targets
        .iter()
        .enumerate()
        .map(|(k, tg)| {
            let mut order: Vec<usize> = (0..days.len()).filter(|&i| per[k][i].1 > 0.0).collect();
            order.sort_by(|&a, &b| per[k][b].1.total_cmp(&per[k][a].1).then(lit[a].total_cmp(&lit[b])).then(a.cmp(&b)));
            let best: Vec<Value> = order.iter().take(3).map(|&i| nights[i]["date"].clone()).collect();
            json!({
                "id": tg.id, "name": tg.name, "number": tg.number, "min_alt_deg": tg.min_alt_deg, "moon_min_sep_deg": tg.moon_min_sep_deg,
                "hours": per[k].iter().map(|x| x.0).collect::<Vec<_>>(), "usable": per[k].iter().map(|x| x.1).collect::<Vec<_>>(), "best": best,
            })
        })
        .collect();
    json!({ "site": { "lat_deg": site.lat_deg, "lon_deg": site.lon_east_deg }, "month": format!("{y:04}-{m:02}"), "nights": nights, "targets": rows })
}

/// `YYYY-MM`, a real month within 100 years of now.
fn parse_month(s: &str, now: f64) -> Option<(i64, i64)> {
    let b = s.as_bytes();
    if b.len() != 7 || b[4] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m): (i64, i64) = (s[0..4].parse().ok()?, s[5..7].parse().ok()?);
    ((1..=12).contains(&m) && (unix_from_civil(y, m, 15, 12, 0, 0.0) - now).abs() <= 100.0 * 365.25 * 86400.0).then_some((y, m))
}

/// `GET /api/sky/month?month=YYYY-MM&plan=<uuid>&lat=&lon=`
pub async fn month(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = crate::skyapi::now_unix();
    let parsed = (|| {
        let month = match p.0.get("month") {
            None => None,
            Some(s) => Some(parse_month(s, now).ok_or_else(|| bad("error.sky.bad_month", &[]))?),
        };
        let plan = match p.0.get("plan") {
            None => None,
            Some(id) => Some(st.opts.plans.get(id).ok_or(SkyError::NotFound)?),
        };
        Ok((month, plan, place(&p, &st)?))
    })();
    let (month, plan, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let Some(site) = site else {
        return Json(json!({ "site": null, "reason_key": "error.sky.no_site", "nights": [], "targets": [] })).into_response();
    };
    // the month of the night in progress (or the next) when none is named
    let (y, m) = month.unwrap_or_else(|| {
        let t0 = night_t0(site, None, now);
        let (y, m, ..) = civil_from_unix(t0 + site.lon_east_deg / 15.0 * 3600.0);
        (y, m)
    });
    let targets: Vec<MonthTarget> = plan
        .as_ref()
        .map(|d| {
            d.form
                .targets
                .iter()
                .enumerate()
                .filter(|(_, t)| t.enabled)
                .map(|(i, t)| MonthTarget { id: t.id.clone(), name: t.object.name.clone(), number: i + 1, ra_deg: t.object.ra_deg, dec_deg: t.object.dec_deg, min_alt_deg: t.constraints.min_alt_deg.unwrap_or(0.0), moon_min_sep_deg: t.constraints.moon_min_sep_deg, max_alt_deg: t.constraints.max_alt_deg, moon_max_illumination_pct: t.constraints.moon_max_illumination_pct, moon_down_only: t.constraints.moon_down_only == Some(true) })
                .collect()
        })
        .unwrap_or_default();
    // the plan's id and revision are in the key: the same plan edited is a new answer
    let horizon = st.opts.night.horizon();
    let key = format!("month|{}|{y:04}-{m:02}|{}|{}", site_key(Some(site)), plan.as_ref().map_or("-".to_string(), |d| format!("{}.{}", d.id, d.rev)), horizon.key());
    let rec = crate::skyapi::recording(&st);
    let r = Sky::run(&sky, key, FOREVER, rec, move |_| Ok(month_facts(site, y, m, &targets, &horizon))).await;
    // the one thing that is not the month's: which evening is tonight (read now, never cached)
    let tonight = {
        let (ty, tm, td, ..) = civil_from_unix(night_t0(site, None, now) + site.lon_east_deg / 15.0 * 3600.0);
        format!("{ty:04}-{tm:02}-{td:02}")
    };
    respond(r.map(|v| { let mut o = (*v).clone(); o["tonight"] = json!(tonight); std::sync::Arc::new(o) }), pack)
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
    fn target(id: &str, ra_deg: f64, dec_deg: f64, min_alt: f64, moon: Option<f64>) -> MonthTarget {
        MonthTarget { id: id.into(), name: id.into(), number: 1, ra_deg, dec_deg, min_alt_deg: min_alt, moon_min_sep_deg: moon, max_alt_deg: None, moon_max_illumination_pct: None, moon_down_only: false }
    }

    #[test]
    fn a_month_has_a_night_a_day_and_the_moon_goes_through_its_phases() {
        let v = month_facts(SITE, 2026, 12, &[], &Default::default());
        let nights = v["nights"].as_array().unwrap();
        assert_eq!(nights.len(), 31, "{v}");
        assert_eq!(nights[0]["date"], json!("2026-12-01"));
        assert_eq!(nights[30]["date"], json!("2026-12-31"));
        let lit: Vec<f64> = nights.iter().map(|n| n["moon_illuminated"].as_f64().unwrap()).collect();
        // a month holds a new Moon and a full one
        assert!(lit.iter().cloned().fold(1.0, f64::min) < 0.1 && lit.iter().cloned().fold(0.0, f64::max) > 0.9, "{lit:?}");
        // the dark time is about the same from one night to the next and long in December
        for n in nights {
            let h = n["dark_s"].as_i64().unwrap() as f64 / 3600.0;
            assert!((8.0..=12.0).contains(&h), "{n}");
        }
        // February in a leap year
        assert_eq!(month_facts(SITE, 2028, 2, &[], &Default::default())["nights"].as_array().unwrap().len(), 29);
        assert_eq!(month_facts(SITE, 2027, 2, &[], &Default::default())["nights"].as_array().unwrap().len(), 28);
    }

    #[test]
    fn a_nights_numbers_are_the_same_as_the_single_night() {
        let v = month_facts(SITE, 2026, 12, &[], &Default::default());
        let one = night_of(2026, 12, 21);
        let n = &v["nights"][20];
        assert_eq!(n["date"], json!("2026-12-21"));
        let dark = &one["dark"][0];
        assert!((n["dark_s"].as_i64().unwrap() - (t(&dark["end"]) - t(&dark["start"]))).abs() <= 2, "{n} {dark}");
        assert_eq!(n["moon_illuminated"], one["moon"]["illuminated"]);
    }

    #[test]
    fn a_target_is_best_on_the_nights_it_is_up_longest_and_the_moon_rule_takes_time_away() {
        // M 42 (RA 83.8, Dec -5.4) in December at latitude 47: up the most of the night at its opposition in December, less in June
        let free = target("orion", 83.8, -5.4, 20.0, None);
        let strict = target("orion_moon", 83.8, -5.4, 20.0, Some(60.0));
        let v = month_facts(SITE, 2026, 12, &[free, strict], &Default::default());
        let (a, b) = (&v["targets"][0], &v["targets"][1]);
        let hours = |x: &Value, k: &str| x[k].as_array().unwrap().iter().map(|h| h.as_f64().unwrap()).collect::<Vec<_>>();
        assert!(hours(a, "hours").iter().all(|h| *h > 4.0), "{a}");
        // with no Moon rule usable is hours; with one it is never more, and less on some night
        assert_eq!(hours(a, "usable"), hours(a, "hours"));
        let (u, h) = (hours(b, "usable"), hours(b, "hours"));
        assert!(u.iter().zip(&h).all(|(u, h)| u <= h) && u.iter().zip(&h).any(|(u, h)| u < h), "{b}");
        // the best nights are three, the ones with the most usable time, the least lit Moon first on a tie
        let best = b["best"].as_array().unwrap();
        assert_eq!(best.len(), 3, "{b}");
        let dates: Vec<&str> = v["nights"].as_array().unwrap().iter().map(|n| n["date"].as_str().unwrap()).collect();
        let at = |d: &Value| dates.iter().position(|x| Some(*x) == d.as_str()).unwrap();
        let top = best.iter().map(|d| u[at(d)]).fold(0.0, f64::max);
        assert!(u.iter().all(|x| *x <= top + 1e-9), "{best:?} {u:?}");
        // the same inputs give the same answer
        assert_eq!(month_facts(SITE, 2026, 12, &[target("orion", 83.8, -5.4, 20.0, None), target("orion_moon", 83.8, -5.4, 20.0, Some(60.0))], &Default::default()), v);
    }

    #[test]
    fn a_target_that_never_rises_has_no_hours_and_no_best_night() {
        let v = month_facts(SITE, 2026, 12, &[target("south", 0.0, -80.0, 10.0, None)], &Default::default());
        let x = &v["targets"][0];
        assert!(x["hours"].as_array().unwrap().iter().all(|h| h.as_f64() == Some(0.0)), "{x}");
        assert_eq!(x["best"], json!([]));
    }

    #[test]
    fn the_month_and_the_dates_are_checked() {
        let now = unix_from_civil(2026, 12, 21, 12, 0, 0.0);
        assert_eq!(parse_month("2026-12", now), Some((2026, 12)));
        for bad in ["2026-13", "2026-00", "2026-1", "26-12-01", "2026/12", "abcd-ef", "2226-12", "1800-01"] {
            assert_eq!(parse_month(bad, now), None, "{bad}");
        }
    }
}
