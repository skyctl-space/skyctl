//! `POST /api/mount/goto` (ADR 0070, milestone I2): the body Go to that has always been there, plus `object_id`, `coords`, `check_only` and the
//! one-use near-Sun ticket. The server is the authority: an id is resolved HERE, from the catalogue, and any coordinate sent beside it is ignored (R1);
//! the Sun guard and the ticket are the engine's (`engine/goto_point.rs`); this file only reads the request, resolves it and sends one command.

use crate::api::{error_body, AppState};
use crate::engine::goto_point::{GotoReq, GotoWhat};
use crate::engine::Command;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use skyctl_tracking::bodies::Body;
use std::time::Duration;

#[derive(Deserialize, Default)]
pub struct GotoBody {
    /// "sun" (the default) or a body id: moon, mercury, venus, mars, jupiter, saturn, uranus, neptune.
    pub target: Option<String>,
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub allow_unsynced_clock: bool,
    /// Planets, the Moon and points only: the Sun is never approached below the horizon.
    #[serde(default)]
    pub allow_below_horizon: bool,
    /// `dso:`, `star:`, `body:` of the bundled catalogue (`user:<uuid>` is a person's own object, read from the sky store). The server finds the position itself.
    pub object_id: Option<String>,
    /// Only with `object_id`: go this many arcminutes east of the object (toward increasing right ascension) and north of it (the Frame screen's
    /// centre). Applied to the server's own position before the Sun guard and the limits.
    pub offset_east_arcmin: Option<f64>,
    pub offset_north_arcmin: Option<f64>,
    /// A mosaic panel of the run's own (ADR 0092): never read from a request.
    #[serde(skip)]
    pub panel: Option<crate::mosaic::PanelPoint>,
    /// A point, J2000: only for "Go to this point".
    pub coords: Option<Coords>,
    /// The same point as flat fields (J2000).
    pub ra_hours: Option<f64>,
    pub dec_deg: Option<f64>,
    pub name: Option<String>,
    #[serde(default)]
    pub check_only: bool,
    #[serde(default)]
    pub allow_near_sun: bool,
    pub near_sun_ticket: Option<String>,
}

#[derive(Deserialize)]
pub struct Coords {
    pub ra_hours: f64,
    pub dec_deg: f64,
    pub epoch: Option<String>,
}

fn refuse(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

/// The names that may be sent: cleaned and capped (T1).
fn clean_name(n: &str) -> Option<String> {
    let c = skyctl_core::clean_text(n, skyctl_core::TextLimit::NAME);
    (!c.is_empty()).then_some(c)
}

fn valid_point(ra: f64, dec: f64) -> bool {
    ra.is_finite() && dec.is_finite() && (0.0..24.0).contains(&ra) && (-90.0..=90.0).contains(&dec)
}

/// What an id is: a position of the catalogue or a body.
pub(crate) enum Found {
    /// `own`: a person's object (words "your own coordinates", R6).
    Point { ra: f64, dec: f64, name: String, own: bool },
    Body(String),
}

pub(crate) async fn resolve_id(st: &AppState, id: &str) -> Result<Found, Response> {
    let scheme = id.split(':').next().unwrap_or("");
    if id.chars().count() > 128 || !id.contains(':') || !["dso", "star", "body", "user"].contains(&scheme) {
        return Err(refuse(StatusCode::BAD_REQUEST, "error.sky.bad_id", &[]));
    }
    // a person's own object: the server's own store, in memory, by a uuid it parsed (never a path); the position is the stored one (R1), and the Sun
    // guard of the engine judges it like any other point (R2)
    if scheme == "user" {
        return match st.opts.sky.store.user_object(id) {
            Some(o) => Ok(Found::Point { ra: o.ra_deg / 15.0, dec: o.dec_deg, name: o.name, own: true }),
            None => Err(refuse(StatusCode::NOT_FOUND, "error.sky.no_such_object", &[])),
        };
    }
    let sky = st.opts.sky.clone();
    let id2 = id.to_string();
    let r = sky
        .run(format!("goto|{id}"), Duration::from_secs(3600), false, move |sky| {
            let cat = sky.catalogue()?;
            let o = cat.get(&id2).ok_or(crate::skyapi::SkyError::NotFound)?;
            Ok(match (o.ra_hours, o.dec_deg) {
                (Some(ra), Some(dec)) => json!({ "ra": ra, "dec": dec, "name": o.name }),
                _ => json!({ "body": o.name }),
            })
        })
        .await;
    match r {
        Ok(v) => {
            if let Some(b) = v.get("body").and_then(|b| b.as_str()) {
                if b == "Sun" { return Ok(Found::Body("sun".into())) }
                return match Body::ALL.into_iter().find(|x| x.name() == b) {
                    Some(x) => Ok(Found::Body(x.id().to_string())),
                    None => Err(refuse(StatusCode::NOT_FOUND, "error.sky.no_such_object", &[])),
                };
            }
            match (v["ra"].as_f64(), v["dec"].as_f64()) {
                (Some(ra), Some(dec)) => Ok(Found::Point { ra, dec, name: v["name"].as_str().unwrap_or("").to_string(), own: false }),
                _ => Err(refuse(StatusCode::NOT_FOUND, "error.sky.no_such_object", &[])),
            }
        }
        Err(e) => Err(crate::skyapi::respond_public(Err(e))),
    }
}

/// Go to MOVES the mount (and then switches tracking on at the target's rate): explicit confirmation required, except for `check_only`, which moves nothing.
pub async fn goto(State(st): State<AppState>, body: Option<Json<GotoBody>>) -> Response {
    let b = body.map(|b| b.0).unwrap_or_default();
    if !b.confirm && !b.check_only {
        return refuse(StatusCode::BAD_REQUEST, "error.goto.needs_confirm", &[]);
    }
    let flat = match (b.ra_hours, b.dec_deg) {
        (Some(ra), Some(dec)) => Some((ra, dec)),
        (None, None) => None,
        _ => return refuse(StatusCode::BAD_REQUEST, "error.goto.bad_coords", &[]),
    };
    let point = match (&b.coords, flat) {
        (Some(_), Some(_)) => return refuse(StatusCode::BAD_REQUEST, "error.goto.one_target", &[]),
        (Some(c), None) => {
            if c.epoch.as_deref().is_some_and(|e| !e.eq_ignore_ascii_case("j2000")) { return refuse(StatusCode::BAD_REQUEST, "error.goto.bad_coords", &[]) }
            Some((c.ra_hours, c.dec_deg))
        }
        (None, f) => f,
    };
    if point.is_some_and(|(ra, dec)| !valid_point(ra, dec)) {
        return refuse(StatusCode::BAD_REQUEST, "error.goto.bad_coords", &[]);
    }
    let offset = crate::aim::Offset { panel: b.panel, ..crate::aim::Offset::new(b.offset_east_arcmin, b.offset_north_arcmin) };
    if !offset.is_valid() {
        return refuse(StatusCode::BAD_REQUEST, "error.goto.bad_offset", &[]);
    }
    if !offset.is_zero() && b.object_id.is_none() {
        return refuse(StatusCode::BAD_REQUEST, "error.goto.offset_needs_object", &[]);
    }
    let mut own_object: Option<String> = None;
    let mut cards = Vec::new();
    let what = match (&b.target, &b.object_id, point) {
        (t, None, None) => GotoWhat::Body(t.clone().unwrap_or_else(|| "sun".into())),
        (None, Some(id), p) => match resolve_id(&st, id).await {
            // R1: the server's own position; a coordinate beside the id is only compared, never used
            Ok(Found::Point { ra, dec, name, own }) => {
                own_object = own.then(|| name.clone());
                if let Some((pra, pdec)) = p {
                    if skyctl_tracking::solar::angular_separation_deg(pra, pdec, ra, dec) * 60.0 > 1.0 {
                        return refuse(StatusCode::BAD_REQUEST, "error.goto.coords_differ", &[]);
                    }
                }
                // the framed centre: what the guard and the limits of the engine judge
                let (ra, dec) = offset.apply(ra, dec);
                // a panel says which it is, so the frames' OBJECT does too, and the FITS says more (ADR 0092)
                let name = match offset.panel {
                    Some(p) => {
                        cards = p.cards(&name, ra, dec);
                        format!("{name} {}", p.label())
                    }
                    None => name.clone(),
                };
                GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: clean_name(&name), user: own }
            }
            // a body moves and is followed by name: it has no framed centre
            Ok(Found::Body(_)) if !offset.is_zero() => return refuse(StatusCode::BAD_REQUEST, "error.goto.offset_needs_object", &[]),
            Ok(Found::Body(t)) => GotoWhat::Body(t),
            Err(r) => return r,
        },
        (None, None, Some((ra, dec))) => GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: b.name.as_deref().and_then(clean_name), user: true },
        _ => return refuse(StatusCode::BAD_REQUEST, "error.goto.one_target", &[]),
    };
    let req = GotoReq { what, check_only: b.check_only, allow_unsynced_clock: b.allow_unsynced_clock, allow_below_horizon: b.allow_below_horizon, allow_near_sun: b.allow_near_sun, ticket: b.near_sun_ticket, cards };
    match st.engine.call(Command::MountGotoSky(Box::new(req))).await {
        Ok(mut v) => {
            // R6: the confirmation says it is the person's own object, and whether the name is a catalogue's too (the catalogue's outranks it in the search)
            if let (Some(name), true) = (own_object, b.check_only) {
                let n2 = name.clone();
                let copies = st.opts.sky.run(format!("goto-copies|{name}"), Duration::from_secs(60), false, move |sky| Ok(json!(sky.catalogue().map(|c| c.has_name(&n2)).unwrap_or(false)))).await;
                v["own_object"] = json!(true);
                v["copies_catalogue"] = json!(copies.map(|c| c.as_bool().unwrap_or(false)).unwrap_or(false));
            }
            Json(v).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{router, Options};
    use axum::body::Body;
    use std::sync::Arc;
    use tower::ServiceExt;

    struct Rig {
        app: axum::Router,
        h: crate::engine::Handle,
        dir: std::path::PathBuf,
        sky_store: Arc<crate::skystore::SkyStore>,
    }

    fn rig(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-gotoapi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(crate::skystore::SkyStore::memory().unlimited()));
        let sky_store = sky.store.clone();
        let opts = crate::api::Options { sky, ..Default::default() };
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, h, dir, sky_store }
    }

    async fn post(app: &axum::Router, body: Value) -> (StatusCode, Value) {
        let r = app.clone().oneshot(axum::http::Request::post("/api/mount/goto").header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1_000_000).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    /// The name of a Go to reaches the status (to every client, many times a second), the journal, the events and the FITS `OBJECT`: it is cleaned
    /// and held to 120 characters, and a name that is nothing after cleaning is no name.
    #[test]
    fn a_goto_name_is_cleaned_and_capped() {
        let long = format!("Field\u{202e}\u{7}\n{}", "x".repeat(500));
        let n = clean_name(&long).unwrap();
        assert_eq!(n.chars().count(), 120, "{n}");
        assert!(n.starts_with("Field ") && !n.chars().any(|c| c.is_control() || c == '\u{202e}'), "{n:?}");
        assert_eq!(clean_name("  \u{202e}\t\r\n "), None);
        assert_eq!(clean_name("M 31").as_deref(), Some("M 31"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_server_resolves_an_id_and_ignores_the_coordinates_beside_it() {
        let r = rig("resolve");
        r.h.call(Command::SetSite { latitude: 51.5, longitude: 0.0 }).await.unwrap();
        let now = chrono::Utc::now().timestamp() as f64;
        // M 31 (the pack's NGC 224): the answer is the pack's place carried to now, whatever else the request says
        let (s, v) = post(&r.app, json!({ "object_id": "dso:M 31", "check_only": true })).await;
        assert_eq!(s, StatusCode::OK, "the catalogue finds a designation as it finds an id: {v}");
        let (s, v) = post(&r.app, json!({ "object_id": "dso:NGC 224", "check_only": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let (ra, dec) = skyctl_sky::apparent::apparent_place(10.6847 / 15.0, 41.2687, now);
        assert!((v["ra_hours"].as_f64().unwrap() - ra).abs() < 0.001 && (v["dec_deg"].as_f64().unwrap() - dec).abs() < 0.01, "{v}");
        // coordinates that differ by more than an arcminute are refused, never used; ones that agree change nothing
        let (s, v) = post(&r.app, json!({ "object_id": "dso:NGC 224", "coords": { "ra_hours": 6.0, "dec_deg": 10.0 }, "check_only": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.goto.coords_differ")), "{v}");
        let (s, _) = post(&r.app, json!({ "object_id": "dso:NGC 224", "ra_hours": 10.6847 / 15.0, "dec_deg": 41.2687, "check_only": true })).await;
        assert_eq!(s, StatusCode::OK);
        // an id that is not there, and the ones that are not objects
        let (s, v) = post(&r.app, json!({ "object_id": "dso:Nope", "check_only": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.sky.no_such_object")));
        let (s, v) = post(&r.app, json!({ "object_id": "user:5b0c1111-2222-4333-8444-555566667777", "check_only": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.sky.no_such_object")), "a user id that is not in the store");
        let (s, v) = post(&r.app, json!({ "object_id": "user:../../etc/passwd", "check_only": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.sky.no_such_object")));
        let (s, v) = post(&r.app, json!({ "object_id": "xyz:1", "check_only": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.bad_id")));
        // a body of the catalogue goes the body way
        let (s, v) = post(&r.app, json!({ "object_id": "body:Moon", "check_only": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(v["separation_sun_deg"].is_number());
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_request_is_checked_and_the_old_shapes_still_work() {
        let r = rig("shapes");
        r.h.call(Command::SetSite { latitude: 51.5, longitude: 0.0 }).await.unwrap();
        // no confirmation, no check: refused with a key
        let (s, v) = post(&r.app, json!({ "target": "moon" })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.goto.needs_confirm")));
        // two ways to name the target
        for b in [json!({ "target": "moon", "object_id": "body:Moon", "confirm": true }), json!({ "object_id": "dso:NGC 224", "ra_hours": 1.0, "dec_deg": 1.0, "coords": { "ra_hours": 1.0, "dec_deg": 1.0 }, "confirm": true }), json!({ "target": "moon", "ra_hours": 1.0, "dec_deg": 1.0, "confirm": true })] {
            let (s, v) = post(&r.app, b.clone()).await;
            assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.goto.one_target")), "{b}");
        }
        // a point that is not on the sky
        for c in [json!({ "ra_hours": 25.0, "dec_deg": 0.0 }), json!({ "ra_hours": 1.0, "dec_deg": 91.0 }), json!({ "ra_hours": 1.0, "dec_deg": 0.0, "epoch": "jnow" })] {
            let (s, v) = post(&r.app, json!({ "coords": c, "check_only": true })).await;
            assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.goto.bad_coords")), "{c}");
        }
        // the shape that has always worked reaches the engine: with no mount the refusal is the engine's, with its key
        let (s, v) = post(&r.app, json!({ "target": "sun", "confirm": true, "allow_unsynced_clock": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.no_mount_connected")), "{v}");
        let (s, v) = post(&r.app, json!({ "confirm": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.no_mount_connected")), "{v}");
        // a check of typed coordinates says what it is: the server's numbers, and why it would not go
        let (s, v) = post(&r.app, json!({ "coords": { "ra_hours": 1.5, "dec_deg": 30.0, "epoch": "j2000" }, "name": "My\u{202e} field\u{7}", "check_only": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!((v["would"].clone(), v["reason_key"].clone()), (json!("refuse"), json!("error.no_mount_connected")), "{v}");
        assert!(v["alt_deg"].is_number() && v["separation_sun_deg"].is_number() && v["ra_hours"].is_number());
        let _ = (Options::default(), std::fs::remove_dir_all(&r.dir));
    }

    /// A mount that fails the test on any move and counts what it was asked.
    struct Tripwire {
        moves: Arc<std::sync::atomic::AtomicUsize>,
        inner: crate::stopwatch::test_support::Stubborn,
    }

    impl skyctl_core::Mount for Tripwire {
        fn info(&self) -> String { self.inner.info() }
        fn can_sync(&self) -> bool { false }
        fn equatorial(&mut self) -> skyctl_core::Result<Option<(f64, f64)>> { self.inner.equatorial() }
        fn set_site_time(&mut self, st: &skyctl_core::SiteTime) -> skyctl_core::Result<()> { self.inner.set_site_time(st) }
        fn state(&mut self) -> skyctl_core::Result<skyctl_core::MountState> { self.inner.state() }
        fn set_tracking(&mut self, _e: bool) -> skyctl_core::Result<()> { Ok(()) }
        fn set_tracking_rate(&mut self, _r: skyctl_core::TrackingRate) -> skyctl_core::Result<()> { Ok(()) }
        fn tracking_rate(&mut self) -> skyctl_core::Result<Option<skyctl_core::TrackingRate>> { Ok(None) }
        fn guide(&mut self, _a: skyctl_core::RadPerSec, _b: skyctl_core::RadPerSec) -> skyctl_core::Result<()> { Ok(()) }
        fn slew(&mut self, axis: skyctl_core::Axis, speed: skyctl_core::SlewSpeed) -> skyctl_core::Result<()> {
            if !speed.is_zero() {
                self.moves.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                return Err(skyctl_core::Error::Mount("a test mount that must not move".into()));
            }
            self.inner.slew(axis, speed)
        }
        fn goto_equatorial(&mut self, _ra: f64, _dec: f64) -> skyctl_core::Result<()> {
            self.moves.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err(skyctl_core::Error::Mount("a test mount that must not move".into()))
        }
        fn pulse_guide(&mut self, _a: i32, _b: i32, _r: skyctl_core::RadPerSec) -> skyctl_core::Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
        fn slewing_speed_supported(&self, _s: skyctl_core::RadPerSec) -> bool { true }
        fn stop(&mut self) -> skyctl_core::Result<()> { self.inner.stop() }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_user_id_is_resolved_from_the_store_and_a_check_never_moves_the_mount() {
        crate::engine::goto_point::guard_for_test(15.0); // the engine below guards the Sun as a real box does
        let r = rig("user");
        let store = r.sky_store.clone();
        let moves = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let driver = format!("tripwire-{}", std::process::id());
        crate::stopwatch::test_support::put(&driver, Box::new(Tripwire { moves: moves.clone(), inner: crate::stopwatch::test_support::Stubborn(Default::default()) }));
        // noon by the Sun at latitude 20: the Sun is up
        let now = chrono::Utc::now().timestamp() as f64;
        let lon = (((12.0 - now % 86400.0 / 3600.0) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
        r.h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
        r.h.call(Command::ConnectMount { driver, device: None }).await.unwrap();
        let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now);
        let mk = |name: &str, ra_h: f64, dec: f64| {
            let inp = crate::skystore::ObjectIn { name: Some(name.into()), ra_deg: Some((ra_h * 15.0).rem_euclid(360.0)), dec_deg: Some(dec), ..Default::default() };
            let rev = store.objects_rev();
            store.create_object(&inp, Some(rev)).unwrap().0
        };
        let near = mk("Near the Sun", sra, (sdec + 5.0).min(85.0));
        let far = mk("M 31", sra + 12.0, 20.0);
        // the stored position is the one used, whatever else the request says (R1): coordinates that differ are refused
        let (s, v) = post(&r.app, json!({ "object_id": far.id, "coords": { "ra_hours": 3.0, "dec_deg": -50.0 }, "check_only": true })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.goto.coords_differ")), "{v}");
        let (s, v) = post(&r.app, json!({ "object_id": far.id, "check_only": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!((v["ra_hours"].as_f64().unwrap() - far.ra_deg / 15.0).abs() < 0.1, "the server's own number: {v}");
        // the person's own object is said to be so, and a name that is a catalogue's is marked (R6)
        assert_eq!((v["own_object"].clone(), v["copies_catalogue"].clone()), (json!(true), json!(true)), "{v}");
        // the Sun guard covers it: refused with a one-use ticket, and nothing moved
        let (s, v) = post(&r.app, json!({ "object_id": near.id, "check_only": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["would"], "refuse", "{v}");
        assert!(v["near_sun"]["ticket"].is_string() && v["copies_catalogue"] == json!(false), "{v}");
        let (s, v) = post(&r.app, json!({ "object_id": near.id, "confirm": true })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "a real Go to near the Sun is refused without the ticket: {v}");
        let (s, v) = post(&r.app, json!({ "object_id": near.id, "confirm": true, "allow_near_sun": true, "near_sun_ticket": "forged" })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        // the framed centre: the server's position plus the offset, and the guard judges THAT point. 20 degrees from the Sun as an object, 10 as framed
        let side = mk("Beside the Sun", sra, sdec + 20.0);
        let (s, plain) = post(&r.app, json!({ "object_id": side.id, "check_only": true })).await;
        assert_eq!((s, plain["would"].clone()), (StatusCode::OK, json!("go")), "{plain}");
        let (s, v) = post(&r.app, json!({ "object_id": side.id, "offset_north_arcmin": -600.0, "check_only": true })).await;
        assert_eq!((s, v["would"].clone(), v["kind"].clone()), (StatusCode::OK, json!("refuse"), json!("sun")), "{v}");
        assert!((v["dec_deg"].as_f64().unwrap() - plain["dec_deg"].as_f64().unwrap() + 10.0).abs() < 0.05, "{v} {plain}");
        let (s, v) = post(&r.app, json!({ "object_id": side.id, "offset_north_arcmin": -600.0, "confirm": true })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        // east is more right ascension, by 1 / cos(dec) of it
        let (_, v) = post(&r.app, json!({ "object_id": far.id, "offset_east_arcmin": 120.0, "check_only": true })).await;
        let (_, base) = post(&r.app, json!({ "object_id": far.id, "check_only": true })).await;
        let moved = (v["ra_hours"].as_f64().unwrap() - base["ra_hours"].as_f64().unwrap()).rem_euclid(24.0);
        assert!((moved - 2.0 / 15.0 / 20f64.to_radians().cos()).abs() < 0.002, "{moved}: {v} {base}");
        // only with an object that has a place, and only within 600 arcminutes
        for (body, key) in [
            (json!({ "coords": { "ra_hours": 1.0, "dec_deg": 1.0 }, "offset_east_arcmin": 5.0, "check_only": true }), "error.goto.offset_needs_object"),
            (json!({ "target": "moon", "offset_north_arcmin": 5.0, "check_only": true }), "error.goto.offset_needs_object"),
            (json!({ "object_id": "body:Moon", "offset_north_arcmin": 5.0, "check_only": true }), "error.goto.offset_needs_object"),
            (json!({ "object_id": far.id, "offset_north_arcmin": 601.0, "check_only": true }), "error.goto.bad_offset"),
        ] {
            let (s, v) = post(&r.app, body.clone()).await;
            assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!(key)), "{body}: {v}");
        }
        // a deleted object is gone for the Go to too
        let rev = store.objects_rev();
        store.delete_object(&near.id, Some(rev)).unwrap();
        let (s, _) = post(&r.app, json!({ "object_id": near.id, "check_only": true })).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        assert_eq!(moves.load(std::sync::atomic::Ordering::SeqCst), 0, "nothing asked the mount to move");
        assert!(r.h.status.borrow().goto.is_none());
        let _ = std::fs::remove_dir_all(&r.dir);
    }
}
