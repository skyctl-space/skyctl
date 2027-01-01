//! The routes of the sky store (milestone I7; ADR 0070): the person's own objects and observation lists, under `/api/sky`.
//!
//! | route | tag |
//! |---|---|
//! | `GET /api/sky/user-objects`, `GET /api/sky/lists`, `GET /api/sky/lists/{uuid}` | `read` (memory only: no disk, no side effect; `?tonight=true` adds each item's row for a night, in the sky's pool: `skytonight.rs`) |
//! | `POST /api/sky/user-objects`, `PUT` and `DELETE /api/sky/user-objects/{uuid}` | `settings`, `If-Match` required |
//! | `POST /api/sky/lists`, `PUT` and `DELETE /api/sky/lists/{uuid}` | `settings`, `If-Match` on `PUT` (unless `force`) and `DELETE` |
//!
//! **No route here moves the mount** (R5), takes a list to do anything but keep it, or reads a file a request names: an id in a path is parsed as a
//! UUID first and looked up in memory. A body is JSON, 1 MiB at most (a route layer, whatever the content type says). The store's work is a blocking
//! write behind one lock, run on the blocking pool; it never touches the engine and does no sky maths.

use crate::api::{error_body, AppState};
use crate::skystore::{self as store, ListIn, ObjectIn, StoreError, UserObject};
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::catalogue::Object;
use std::collections::HashMap;
use std::sync::Arc;

/// A person's object as the sky's search and object routes see it.
pub fn as_sky_object(u: &UserObject) -> Object {
    let kind: &'static str = store::KINDS.iter().find(|k| **k == u.kind).copied().unwrap_or("other");
    let mut o = skyctl_sky::catalogue::user_object(u.id.clone(), u.name.clone(), u.ra_deg / 15.0, u.dec_deg, kind, u.mag);
    o.major_arcmin = u.size_arcmin;
    o
}

pub fn as_sky_objects(v: &[UserObject]) -> Vec<Object> {
    v.iter().map(as_sky_object).collect()
}

fn keyed(status: StatusCode, key: &str, params: &[(&str, String)]) -> Response {
    (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response()
}

fn etag(mut r: Response, rev: u64) -> Response {
    if let Ok(v) = HeaderValue::from_str(&format!("\"{rev}\"")) {
        r.headers_mut().insert(header::ETAG, v);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// `If-Match: "7"` (or `7`, or `W/"7"`): the revision the client read. `*` is not accepted: it would turn the check off.
fn if_match(h: &HeaderMap) -> Result<Option<u64>, Response> {
    let Some(v) = h.get(header::IF_MATCH) else { return Ok(None) };
    let s = v.to_str().unwrap_or("").trim();
    let s = s.strip_prefix("W/").unwrap_or(s).trim_matches('"');
    s.parse::<u64>().map(Some).map_err(|_| keyed(StatusCode::BAD_REQUEST, "error.sky.bad_if_match", &[]))
}

fn json_body(b: &Bytes) -> Result<Value, Response> {
    if b.len() > store::MAX_BODY_BYTES {
        return Err(keyed(StatusCode::PAYLOAD_TOO_LARGE, "error.sky.body_too_big", &[]));
    }
    serde_json::from_slice::<Value>(b).ok().filter(|v| v.is_object()).ok_or_else(|| keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]))
}

fn typed<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, Response> {
    serde_json::from_value(v.clone()).map_err(|_| keyed(StatusCode::BAD_REQUEST, "error.sky.bad_json", &[]))
}

/// The answer to a store error. `current` is the document a client that lost a race should see.
fn failed(e: StoreError, current: Option<(Value, u64)>) -> Response {
    match e {
        StoreError::Bad(k, p) => keyed(StatusCode::BAD_REQUEST, k, &p.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>()),
        StoreError::NotFound => keyed(StatusCode::NOT_FOUND, "error.sky.no_such_item", &[]),
        StoreError::NeedsIfMatch => keyed(StatusCode::PRECONDITION_REQUIRED, "error.sky.needs_if_match", &[]),
        StoreError::Exists => keyed(StatusCode::CONFLICT, "error.sky.exists", &[]),
        StoreError::ReadOnly => keyed(StatusCode::CONFLICT, "error.sky.read_only", &[]),
        StoreError::Stale => {
            let mut b = error_body(&crate::msg::keyed("error.sky.stale", &[]));
            let rev = current.as_ref().map(|c| c.1);
            if let Some((doc, _)) = current {
                b["current"] = doc;
            }
            let r = (StatusCode::CONFLICT, Json(b)).into_response();
            match rev {
                Some(rev) => etag(r, rev),
                None => r,
            }
        }
        StoreError::RateLimited => {
            let mut r = keyed(StatusCode::TOO_MANY_REQUESTS, "error.sky.writes_busy", &[]);
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            r
        }
        StoreError::TooBig(k, p) => keyed(StatusCode::PAYLOAD_TOO_LARGE, k, &p.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>()),
        StoreError::Io(_) => keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.store_failed", &[]),
    }
}

async fn blocking<T: Send + 'static>(s: &Arc<store::SkyStore>, f: impl FnOnce(&store::SkyStore) -> T + Send + 'static) -> Option<T> {
    let s = s.clone();
    tokio::task::spawn_blocking(move || f(&s)).await.ok()
}

fn broke() -> Response {
    keyed(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.store_failed", &[])
}

fn objects_doc(store: &store::SkyStore) -> (Value, u64) {
    let (rev, objects) = store.objects();
    (json!({ "rev": rev, "objects": objects, "limits": { "max_objects": store::MAX_OBJECTS }, "damaged": store.damaged().into_iter().filter(|d| d.file == "user-objects.json").collect::<Vec<_>>() }), rev)
}

fn list_doc(l: &store::List) -> Value {
    serde_json::to_value(l).unwrap_or(Value::Null)
}

// ------------------------------------------------------------------ user objects

pub async fn objects_get(State(st): State<AppState>) -> Response {
    let (doc, rev) = objects_doc(&st.opts.sky.store);
    etag(Json(doc).into_response(), rev)
}

pub async fn object_post(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Response {
    let (v, m) = match (json_body(&body), if_match(&h)) {
        (Ok(v), Ok(m)) => (v, m),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let inp: ObjectIn = match typed(&v) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let dropped = store::count_overrides(&v);
    let r = blocking(&st.opts.sky.store, move |s| (s.create_object(&inp, m), objects_doc(s))).await;
    match r {
        Some((Ok((o, rev)), _)) => etag((StatusCode::CREATED, Json(json!({ "object": o, "rev": rev, "dropped": dropped }))).into_response(), rev),
        Some((Err(e), (doc, rev))) => failed(e, Some((doc, rev))),
        None => broke(),
    }
}

/// `POST /api/sky/user-objects/copy` (Manage, issue 1368): another computer's page brings a custom object along with a target it adds to this
/// computer's night. The same body and limits as `POST /api/sky/user-objects`, no `If-Match`; asking twice makes one object.
pub async fn object_copy(State(st): State<AppState>, body: Bytes) -> Response {
    let v = match json_body(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let inp: ObjectIn = match typed(&v) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let dropped = store::count_overrides(&v);
    let r = blocking(&st.opts.sky.store, move |s| (s.copy_object(&inp), objects_doc(s))).await;
    match r {
        Some((Ok((o, rev, created)), _)) => etag((if created { StatusCode::CREATED } else { StatusCode::OK }, Json(json!({ "object": o, "rev": rev, "created": created, "dropped": dropped }))).into_response(), rev),
        Some((Err(e), (doc, rev))) => failed(e, Some((doc, rev))),
        None => broke(),
    }
}

pub async fn object_put(State(st): State<AppState>, Path(uuid): Path<String>, h: HeaderMap, body: Bytes) -> Response {
    let (v, m) = match (json_body(&body), if_match(&h)) {
        (Ok(v), Ok(m)) => (v, m),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let inp: ObjectIn = match typed(&v) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let dropped = store::count_overrides(&v);
    let r = blocking(&st.opts.sky.store, move |s| (s.update_object(&uuid, &inp, m), objects_doc(s))).await;
    match r {
        Some((Ok((o, rev)), _)) => etag(Json(json!({ "object": o, "rev": rev, "dropped": dropped })).into_response(), rev),
        Some((Err(e), (doc, rev))) => failed(e, Some((doc, rev))),
        None => broke(),
    }
}

/// Answers with the object it removed: the page's Undo posts it back with the same id.
pub async fn object_delete(State(st): State<AppState>, Path(uuid): Path<String>, h: HeaderMap) -> Response {
    let m = match if_match(&h) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let r = blocking(&st.opts.sky.store, move |s| (s.delete_object(&uuid, m), objects_doc(s))).await;
    match r {
        Some((Ok((o, rev)), _)) => etag(Json(json!({ "object": o, "rev": rev })).into_response(), rev),
        Some((Err(e), (doc, rev))) => failed(e, Some((doc, rev))),
        None => broke(),
    }
}

// ------------------------------------------------------------------ lists

pub async fn lists_get(State(st): State<AppState>) -> Response {
    let s = &st.opts.sky.store;
    Json(json!({
        "lists": s.lists(),
        "limits": { "max_lists": store::MAX_LISTS, "max_items": store::MAX_ITEMS },
        "damaged": s.damaged().into_iter().filter(|d| d.file != "user-objects.json").collect::<Vec<_>>(),
    }))
    .into_response()
}

pub async fn list_get(State(st): State<AppState>, Path(uuid): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    match st.opts.sky.store.list(&uuid) {
        // `?tonight=true`: each item with its row for a night (worked out in the sky's pool, the sky routes' 429, cache and recording rule)
        Some(l) if matches!(q.get("tonight").map(|v| v.as_str()), Some("true") | Some("1")) => {
            let rev = l.rev;
            etag(crate::skytonight::list_with_tonight(&st, uuid, q, l).await, rev)
        }
        Some(l) => etag(Json(list_doc(&l)).into_response(), l.rev),
        None => keyed(StatusCode::NOT_FOUND, "error.sky.no_such_item", &[]),
    }
}

pub async fn list_post(State(st): State<AppState>, body: Bytes) -> Response {
    let v = match json_body(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let inp: ListIn = match typed(&v) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let dropped = store::count_overrides(&v);
    match blocking(&st.opts.sky.store, move |s| s.create_list(&inp)).await {
        Some(Ok(l)) => {
            let mut d = list_doc(&l);
            d["dropped"] = json!(dropped);
            etag((StatusCode::CREATED, Json(d)).into_response(), l.rev)
        }
        Some(Err(e)) => failed(e, None),
        None => broke(),
    }
}

pub async fn list_put(State(st): State<AppState>, Path(uuid): Path<String>, h: HeaderMap, body: Bytes) -> Response {
    let (v, m) = match (json_body(&body), if_match(&h)) {
        (Ok(v), Ok(m)) => (v, m),
        (Err(r), _) | (_, Err(r)) => return r,
    };
    let inp: ListIn = match typed(&v) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let dropped = store::count_overrides(&v);
    let u2 = uuid.clone();
    match blocking(&st.opts.sky.store, move |s| (s.update_list(&uuid, &inp, m), s.list(&u2))).await {
        Some((Ok(l), _)) => {
            let mut d = list_doc(&l);
            d["dropped"] = json!(dropped);
            etag(Json(d).into_response(), l.rev)
        }
        Some((Err(e), cur)) => failed(e, cur.map(|l| (list_doc(&l), l.rev))),
        None => broke(),
    }
}

/// Answers with the list it removed (Undo posts it back with its id). The file goes: there is no trash folder.
pub async fn list_delete(State(st): State<AppState>, Path(uuid): Path<String>, h: HeaderMap) -> Response {
    let m = match if_match(&h) {
        Ok(m) => m,
        Err(r) => return r,
    };
    let u2 = uuid.clone();
    match blocking(&st.opts.sky.store, move |s| (s.delete_list(&uuid, m), s.list(&u2))).await {
        Some((Ok(l), _)) => Json(list_doc(&l)).into_response(),
        Some((Err(e), cur)) => failed(e, cur.map(|l| (list_doc(&l), l.rev))),
        None => broke(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::router;
    use axum::body::Body;
    use tower::ServiceExt;

    struct Rig {
        app: axum::Router,
        h: crate::engine::Handle,
        dir: std::path::PathBuf,
    }

    fn rig_with(name: &str, unlimited: bool) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-skystoreapi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        skyctl_sky::testpack::write_test_pack(&dir.join("pack")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let st = store::SkyStore::open(&dir.join("state").join("sky"));
        let sky = Arc::new(crate::skyapi::Sky::with_pool(vec![dir.join("pack")], crate::skyapi::SkyPool::new(2, 8)).with_store(if unlimited { st.unlimited() } else { st }));
        let opts = crate::api::Options { sky, ..Default::default() };
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, h, dir }
    }

    fn rig(name: &str) -> Rig {
        rig_with(name, true)
    }

    async fn call(app: &axum::Router, method: &str, uri: &str, ct: &str, if_match: Option<&str>, body: Vec<u8>) -> (StatusCode, HeaderMap, Value) {
        let mut rq = axum::http::Request::builder().method(method).uri(uri).header("content-type", ct);
        if let Some(m) = if_match {
            rq = rq.header("if-match", m);
        }
        let r = app.clone().oneshot(rq.body(Body::from(body)).unwrap()).await.unwrap();
        let (st, h) = (r.status(), r.headers().clone());
        let b = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
        (st, h, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    async fn send(app: &axum::Router, method: &str, uri: &str, if_match: Option<&str>, body: Value) -> (StatusCode, HeaderMap, Value) {
        call(app, method, uri, "application/json", if_match, body.to_string().into_bytes()).await
    }

    fn etag_of(h: &HeaderMap) -> String {
        h.get("etag").unwrap().to_str().unwrap().to_string()
    }

    fn files(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
        fn walk(p: &std::path::Path, base: &std::path::Path, v: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, base, v) } else { v.push((p.strip_prefix(base).unwrap().display().to_string(), std::fs::read(&p).unwrap_or_default())) }
            }
        }
        let mut v = Vec::new();
        walk(dir, dir, &mut v);
        // the rig's engine writes `capture.state` again every 10 s with the time in it: no route's doing, and a slow run crosses that
        v.retain(|(n, _)| n != "capture.state");
        v.sort();
        v
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn user_objects_are_made_changed_found_and_removed_with_a_revision() {
        let r = rig("objects");
        let (s, h, v) = send(&r.app, "GET", "/api/sky/user-objects", None, Value::Null).await;
        assert_eq!((s, etag_of(&h), v["objects"].as_array().unwrap().len()), (StatusCode::OK, "\"0\"".to_string(), 0));
        // a change without the revision is asked for it
        let (s, _, v) = send(&r.app, "POST", "/api/sky/user-objects", None, json!({ "name": "SN field", "ra_deg": 49.5, "dec_deg": 18.0 })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::PRECONDITION_REQUIRED, json!("error.sky.needs_if_match")), "{v}");
        let (s, h, v) = send(&r.app, "POST", "/api/sky/user-objects", Some("\"0\""), json!({ "name": "SN\u{202e} field", "ra_deg": 49.5, "dec_deg": 18.0, "kind": "galaxy", "allow_near_sun": true, "near_sun_ticket": "x" })).await;
        assert_eq!((s, etag_of(&h), v["dropped"].clone()), (StatusCode::CREATED, "\"1\"".to_string(), json!(2)), "{v}");
        let id = v["object"]["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("user:") && v["object"]["name"] == "SN field");
        let uuid = &id[5..];
        // the object route finds it by id, with tonight's visibility when the box has a site, and says it is the person's own
        r.h.call(crate::engine::Command::SetSite { latitude: 51.5, longitude: 0.0 }).await.unwrap();
        let (s, _, v) = send(&r.app, "GET", &format!("/api/sky/objects/{id}"), None, Value::Null).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!((v["object"]["source"].clone(), v["object"]["copies_catalogue"].clone(), v["object"]["id"].clone()), (json!("user"), json!(false), json!(id)));
        assert!((v["object"]["ra_hours"].as_f64().unwrap() - 49.5 / 15.0).abs() < 1e-5);
        assert!(v["visibility"]["now"]["alt_deg"].is_number(), "{v}");
        // the search finds it (kind=user), and a stale tab cannot change it
        let (_, _, v) = send(&r.app, "GET", "/api/sky/objects?q=sn%20field&kind=user", None, Value::Null).await;
        assert_eq!(v["objects"][0]["id"], json!(id), "{v}");
        let (s, h, v) = send(&r.app, "PUT", &format!("/api/sky/user-objects/{uuid}"), Some("\"0\""), json!({ "name": "late", "ra_deg": 1.0, "dec_deg": 1.0 })).await;
        assert_eq!((s, v["key"].clone(), etag_of(&h)), (StatusCode::CONFLICT, json!("error.sky.stale"), "\"1\"".to_string()), "{v}");
        assert_eq!(v["current"]["objects"][0]["name"], "SN field", "the answer carries the current set");
        let (s, h, v) = send(&r.app, "PUT", &format!("/api/sky/user-objects/{uuid}"), Some("\"1\""), json!({ "name": "SN field 2", "ra_deg": 50.0, "dec_deg": 18.0 })).await;
        assert_eq!((s, etag_of(&h)), (StatusCode::OK, "\"2\"".to_string()), "{v}");
        // the cache does not serve the old position
        let (_, _, v) = send(&r.app, "GET", &format!("/api/sky/objects/{id}"), None, Value::Null).await;
        assert!((v["object"]["ra_hours"].as_f64().unwrap() - 50.0 / 15.0).abs() < 1e-5, "{v}");
        // delete answers with the object; Undo posts it back with the same id
        let (s, _, v) = send(&r.app, "DELETE", &format!("/api/sky/user-objects/{uuid}"), Some("\"2\""), Value::Null).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let gone = v["object"].clone();
        let (s, _, v) = send(&r.app, "GET", &format!("/api/sky/objects/{id}"), None, Value::Null).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.sky.no_such_object")));
        let (s, _, v) = send(&r.app, "POST", "/api/sky/user-objects", Some("\"3\""), gone).await;
        assert_eq!((s, v["object"]["id"].clone()), (StatusCode::CREATED, json!(id)), "{v}");
        // a file survives a restart: the store opens the same folder again
        let again = store::SkyStore::open(&r.dir.join("state").join("sky"));
        assert_eq!(again.objects().1.len(), 1);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_catalogue_designation_outranks_a_copy_of_it_and_the_copy_is_marked() {
        let r = rig("rank");
        // the pack's M 31 is NGC 224; the person's own object has the same name, elsewhere
        let (s, _, _) = send(&r.app, "POST", "/api/sky/user-objects", Some("0"), json!({ "name": "M 31", "ra_deg": 10.0, "dec_deg": 10.0 })).await;
        assert_eq!(s, StatusCode::CREATED);
        let (_, _, v) = send(&r.app, "GET", "/api/sky/objects?q=m31", None, Value::Null).await;
        let objs = v["objects"].as_array().unwrap();
        assert!(objs.len() >= 2, "{v}");
        assert_eq!(objs[0]["id"], "dso:NGC 224", "the catalogue first (R7): {v}");
        let own = objs.iter().find(|o| o["source"] == "user").unwrap();
        assert_eq!(own["copies_catalogue"], true);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn lists_keep_their_order_and_notes_and_two_writers_never_lose_an_update() {
        let r = rig("lists");
        let (s, h, v) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "Autumn", "items": [ { "ref": "dso:M 31", "note": "first" }, { "ref": "body:Moon" }, { "ref": "star:32349", "note": "x\u{7}y" } ], "next": 1, "allow_below_horizon": true })).await;
        assert_eq!((s, etag_of(&h), v["dropped"].clone()), (StatusCode::CREATED, "\"1\"".to_string(), json!(1)), "{v}");
        let id = v["id"].as_str().unwrap().to_string();
        let (_, _, v) = send(&r.app, "GET", "/api/sky/lists", None, Value::Null).await;
        assert_eq!((v["lists"][0]["name"].clone(), v["lists"][0]["count"].clone()), (json!("Autumn"), json!(3)), "{v}");
        let (s, h, v) = send(&r.app, "GET", &format!("/api/sky/lists/{id}"), None, Value::Null).await;
        assert_eq!((s, etag_of(&h)), (StatusCode::OK, "\"1\"".to_string()));
        let refs: Vec<&str> = v["items"].as_array().unwrap().iter().map(|i| i["ref"].as_str().unwrap()).collect();
        assert_eq!(refs, ["dso:M 31", "body:Moon", "star:32349"]);
        assert_eq!(v["items"][2]["note"], "xy");
        assert!(!v.to_string().contains("allow_"), "no override is ever stored: {v}");
        // two tabs read revision 1; the first saves, the second gets 409 with the list as it is now
        let body = |name: &str| json!({ "name": name, "items": [ { "ref": "dso:M 31" } ] });
        let (s, h, _) = send(&r.app, "PUT", &format!("/api/sky/lists/{id}"), Some("\"1\""), body("tab one")).await;
        assert_eq!((s, etag_of(&h)), (StatusCode::OK, "\"2\"".to_string()));
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/sky/lists/{id}"), Some("\"1\""), body("tab two")).await;
        assert_eq!((s, v["key"].clone(), v["current"]["name"].clone()), (StatusCode::CONFLICT, json!("error.sky.stale"), json!("tab one")), "a_stale_if_match_is_a_409: {v}");
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/sky/lists/{id}"), None, body("tab two")).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::PRECONDITION_REQUIRED, json!("error.sky.needs_if_match")));
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/sky/lists/{id}"), Some("nonsense"), body("tab two")).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.bad_if_match")));
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/sky/lists/{id}"), Some("*"), body("tab two")).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.bad_if_match")));
        // "save mine over theirs"
        let mut mine = body("mine");
        mine["force"] = json!(true);
        let (s, _, v) = send(&r.app, "PUT", &format!("/api/sky/lists/{id}"), None, mine).await;
        assert_eq!((s, v["rev"].clone(), v["name"].clone()), (StatusCode::OK, json!(3), json!("mine")), "{v}");
        // delete needs the revision; it answers with the list and the file is gone; Undo keeps the id
        let (s, _, _) = send(&r.app, "DELETE", &format!("/api/sky/lists/{id}"), Some("\"2\""), Value::Null).await;
        assert_eq!(s, StatusCode::CONFLICT);
        let (s, _, v) = send(&r.app, "DELETE", &format!("/api/sky/lists/{id}"), Some("\"3\""), Value::Null).await;
        assert_eq!((s, v["name"].clone()), (StatusCode::OK, json!("mine")), "{v}");
        assert!(files(&r.dir.join("state")).iter().all(|(n, _)| !n.contains(&id)), "the file and its backup are gone");
        let (s, _, _) = send(&r.app, "GET", &format!("/api/sky/lists/{id}"), None, Value::Null).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _, v) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "id": id, "name": "mine", "items": [] })).await;
        assert_eq!((s, v["id"].clone()), (StatusCode::CREATED, json!(id)), "a_deleted_list_posted_back_keeps_its_id");
        let (s, _, v) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "id": id, "name": "twice" })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::CONFLICT, json!("error.sky.exists")));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_list_id_that_is_not_a_uuid_is_a_404_and_touches_no_file() {
        let r = rig("paths");
        send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "one" })).await;
        let before = files(&r.dir);
        for bad in ["..%2F..%2Fcfg.json", "not-a-uuid", "5b0c1111-2222-4333-8444-55556666777", "%2e%2e", "5b0c1111-2222-4333-8444-555566667777%2f..", "%00"] {
            for (m, b) in [("GET", Value::Null), ("PUT", json!({ "name": "x" })), ("DELETE", Value::Null)] {
                let (s, _, v) = send(&r.app, m, &format!("/api/sky/lists/{bad}"), Some("1"), b).await;
                assert!(s == StatusCode::NOT_FOUND || s == StatusCode::BAD_REQUEST, "{m} {bad}: {s} {v}");
                let (s, _, _) = send(&r.app, m, &format!("/api/sky/user-objects/{bad}"), Some("1"), json!({ "name": "x", "ra_deg": 1, "dec_deg": 1 })).await;
                assert!(s == StatusCode::NOT_FOUND || s == StatusCode::BAD_REQUEST || s == StatusCode::METHOD_NOT_ALLOWED, "{m} {bad}: {s}");
            }
            let (s, _, _) = send(&r.app, "GET", &format!("/api/sky/objects/user:{bad}"), None, Value::Null).await;
            assert!(s == StatusCode::NOT_FOUND || s == StatusCode::BAD_REQUEST, "{bad}: {s}");
        }
        assert_eq!(files(&r.dir), before, "no file was touched");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn every_sky_store_get_is_free_of_side_effects() {
        let r = rig("gets");
        send(&r.app, "POST", "/api/sky/user-objects", Some("0"), json!({ "name": "a", "ra_deg": 1.0, "dec_deg": 1.0 })).await;
        let (_, _, l) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "l", "items": [ { "ref": "dso:M 1" } ] })).await;
        let uri = format!("/api/sky/lists/{}", l["id"].as_str().unwrap());
        let before = files(&r.dir);
        for _ in 0..2 {
            for u in ["/api/sky/user-objects", "/api/sky/lists", uri.as_str()] {
                let (s, _, _) = send(&r.app, "GET", u, None, Value::Null).await;
                assert_eq!(s, StatusCode::OK);
            }
        }
        assert_eq!(files(&r.dir), before);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_body_over_the_cap_is_a_413_whatever_it_says_it_is() {
        let r = rig("big");
        let before = files(&r.dir);
        let big = vec![b' '; 1024 * 1024 + 10];
        for ct in ["application/json", "text/plain", "text/csv", "application/octet-stream"] {
            let (s, _, _) = call(&r.app, "POST", "/api/sky/lists", ct, None, big.clone()).await;
            assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "{ct}");
            let (s, _, _) = call(&r.app, "PUT", "/api/sky/lists/5b0c1111-2222-4333-8444-555566667777", ct, Some("1"), big.clone()).await;
            assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "{ct}");
        }
        let (s, _, v) = call(&r.app, "POST", "/api/sky/lists", "application/json", None, b"[1,2]".to_vec()).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.sky.bad_json")));
        let (s, _, _) = call(&r.app, "POST", "/api/sky/lists", "application/json", None, b"{\"name\": ".to_vec()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert_eq!(files(&r.dir), before);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_caps_of_lists_items_and_text_hold_through_the_routes() {
        let r = rig("caps");
        let items: Vec<Value> = (0..store::MAX_ITEMS + 1).map(|i| json!({ "ref": format!("star:{}", i + 1) })).collect();
        let (s, _, v) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "big", "items": items })).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::PAYLOAD_TOO_LARGE, json!("error.sky.too_many_items")), "{v}");
        let (s, _, v) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": "<img src=x onerror=alert(1)>\u{202e}".repeat(20), "items": [ { "ref": "dso:M 31", "note": "n".repeat(900) } ] })).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        assert_eq!((v["name"].as_str().unwrap().chars().count(), v["items"][0]["note"].as_str().unwrap().chars().count()), (120, 500));
        assert!(!v["name"].as_str().unwrap().contains('\u{202e}'));
        for bad in [json!({ "name": "x", "items": [ { "ref": "../../etc/passwd" } ] }), json!({ "name": "x", "items": [ { "ref": "dso:M 1" }, { "ref": "dso:M 1" } ] }), json!({ "name": "\u{200b}" }), json!({ "name": 5 }), json!({ "name": "x", "id": "../x" })] {
            let (s, _, v) = send(&r.app, "POST", "/api/sky/lists", None, bad.clone()).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}: {v}");
            assert!(v["key"].is_string(), "{v}");
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn writes_over_ten_a_second_get_429_with_retry_after() {
        let r = rig_with("rate", false);
        let mut codes = Vec::new();
        for i in 0..13 {
            let (s, h, _) = send(&r.app, "POST", "/api/sky/lists", None, json!({ "name": format!("l{i}") })).await;
            if s == StatusCode::TOO_MANY_REQUESTS {
                assert!(h.get("retry-after").is_some());
            }
            codes.push(s);
        }
        assert_eq!(codes.iter().filter(|c| **c == StatusCode::CREATED).count(), 10, "{codes:?}");
        assert_eq!(codes.iter().filter(|c| **c == StatusCode::TOO_MANY_REQUESTS).count(), 3);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_damaged_file_at_start_is_reported_by_the_route_and_the_box_still_answers() {
        let dir = std::env::temp_dir().join(format!("skyctl-skystoreapi-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sky_dir = dir.join("state").join("sky");
        std::fs::create_dir_all(sky_dir.join("lists")).unwrap();
        std::fs::write(sky_dir.join("lists").join("5b0c1111-2222-4333-8444-555566667777.json"), b"\xff\xfe not json").unwrap();
        std::fs::write(sky_dir.join("user-objects.json"), b"{").unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(crate::skyapi::Sky::default().with_store(store::SkyStore::open(&sky_dir)));
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: crate::api::Options { sky, ..Default::default() } }, dir.clone());
        let (s, _, v) = send(&app, "GET", "/api/sky/lists", None, Value::Null).await;
        assert_eq!((s, v["damaged"][0]["reason"].clone(), v["lists"].as_array().unwrap().len()), (StatusCode::OK, json!("unreadable"), 0), "{v}");
        let (s, _, v) = send(&app, "GET", "/api/sky/user-objects", None, Value::Null).await;
        assert_eq!((s, v["damaged"][0]["file"].clone()), (StatusCode::OK, json!("user-objects.json")), "{v}");
        let (s, _, _) = send(&app, "POST", "/api/sky/lists", None, json!({ "name": "still works" })).await;
        assert_eq!(s, StatusCode::CREATED);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_sky_store_route_is_tagged_moves_and_none_takes_the_mount() {
        for ri in crate::openapi::route_table() {
            if ri.path.starts_with("/api/sky/") {
                assert_ne!(ri.tag, "moves", "{} {}", ri.method, ri.path);
                assert_ne!(ri.tag, "control");
                if ri.method != "GET" {
                    assert_eq!(ri.tag, "settings", "{} {}", ri.method, ri.path);
                }
            }
        }
    }
}
