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
    /// `dso:`, `star:`, `body:` of the bundled catalogue (`user:` ids belong to the sky store). The server finds the position itself.
    pub object_id: Option<String>,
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
enum Found {
    Point { ra: f64, dec: f64, name: String },
    Body(String),
}

async fn resolve_id(st: &AppState, id: &str) -> Result<Found, Response> {
    let scheme = id.split(':').next().unwrap_or("");
    if id.chars().count() > 128 || !id.contains(':') || !["dso", "star", "body", "user"].contains(&scheme) {
        return Err(refuse(StatusCode::BAD_REQUEST, "error.sky.bad_id", &[]));
    }
    // a person's own objects are the sky store's (milestone I7): until then no such id exists
    if scheme == "user" {
        return Err(refuse(StatusCode::NOT_FOUND, "error.sky.no_such_object", &[]));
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
                (Some(ra), Some(dec)) => Ok(Found::Point { ra, dec, name: v["name"].as_str().unwrap_or("").to_string() }),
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
    let what = match (&b.target, &b.object_id, point) {
        (t, None, None) => GotoWhat::Body(t.clone().unwrap_or_else(|| "sun".into())),
        (None, Some(id), p) => match resolve_id(&st, id).await {
            // R1: the server's own position; a coordinate beside the id is only compared, never used
            Ok(Found::Point { ra, dec, name }) => {
                if let Some((pra, pdec)) = p {
                    if skyctl_tracking::solar::angular_separation_deg(pra, pdec, ra, dec) * 60.0 > 1.0 {
                        return refuse(StatusCode::BAD_REQUEST, "error.goto.coords_differ", &[]);
                    }
                }
                GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: clean_name(&name), user: false }
            }
            Ok(Found::Body(t)) => GotoWhat::Body(t),
            Err(r) => return r,
        },
        (None, None, Some((ra, dec))) => GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: b.name.as_deref().and_then(clean_name), user: true },
        _ => return refuse(StatusCode::BAD_REQUEST, "error.goto.one_target", &[]),
    };
    let req = GotoReq { what, check_only: b.check_only, allow_unsynced_clock: b.allow_unsynced_clock, allow_below_horizon: b.allow_below_horizon, allow_near_sun: b.allow_near_sun, ticket: b.near_sun_ticket };
    match st.engine.call(Command::MountGotoSky(Box::new(req))).await {
        Ok(v) => Json(v).into_response(),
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
    }

    fn rig(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-gotoapi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)));
        let opts = crate::api::Options { sky, ..Default::default() };
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, h, dir }
    }

    async fn post(app: &axum::Router, body: Value) -> (StatusCode, Value) {
        let r = app.clone().oneshot(axum::http::Request::post("/api/mount/goto").header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1_000_000).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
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
}
