//! The OpenAPI 3.1 description of the HTTP API, served by the Pi itself (`GET /api/openapi.json`, browsable at `/api/docs`) so that a script, a
//! monitoring page or an agent can discover what the recorder offers and read its state without a person reading `docs/reference/api.md`.
//!
//! **One source of truth, two halves.** The shape of the one object everyone reads, `Status`, comes from the Rust types themselves (`schemars`, the
//! doc comments become the descriptions), so it cannot drift. The routes come from `data/api-routes.json` (method, path, safety tag, summary,
//! description), and the test below fails when the router has a route the file does not list, or the file lists one the router does not have, and when
//! the committed copy `docs/reference/openapi.json` is out of date. Request bodies are described in words (the description says what to send): the
//! handlers' bodies are plain structs without a schema of their own.
//!
//! **Safety tags**, so a harness can allow some and ask a person about the rest: `read` (never changes anything), `debug` (read-only diagnostics, or
//! writes a debug snapshot), `settings` (changes a configuration that can be changed back, and interrupts nothing), `session` (starts, stops or interrupts
//! something: a recording, tracking, a connection, the drive), `moves` (moves the mount or the focuser, changes where the mount believes it points, or
//! switches the cooler), `destructive` (deletes files or arms a power-off), `test` (hooks for the simulators only), `security` (passwords, devices,
//! tokens, pairing, the audit log: only an admin may call them, ADR 0065).
//!
//! **Roles** (ADR 0065): the tag is also the authorisation table. `skyctl_access::roles::min_role` maps each tag to the lowest role that may
//! call the route (`device` for every tag but `security`, which is `admin`); an optional `"public": true` marks the few routes that need no
//! credential (sign-in, pairing, `GET /api/hello`). The document carries both as `x-skyctl-role` and `x-skyctl-public`, and a route whose tag
//! resolves to no role fails the build (a test below), so a route cannot be added without one.

use serde_json::{json, Map, Value};

const ROUTES: &str = include_str!("../data/api-routes.json");
pub const DOCS_PAGE: &str = include_str!("../data/api-docs.html");

/// The safety tags and what each promises.
const TAGS: [(&str, &str); 8] = [
    ("read", "Never changes anything."),
    ("debug", "Read-only diagnostics (or writes a debug snapshot into the logs)."),
    ("settings", "Changes a configuration that can be changed back, and interrupts nothing (a profile, an optical setup, the site, a buffer size)."),
    ("session", "Starts, stops or interrupts something: a recording, tracking, a connection, the camera or the drive. A person may want to be asked."),
    ("moves", "Moves the mount or the focuser, changes where the mount believes it points (a sync), or switches the camera's cooler: ask a person first unless they are watching."),
    ("destructive", "Deletes files or arms a power-off of the Pi: always ask a person."),
    ("test", "Hooks for the simulators only (they refuse on real equipment)."),
    ("security", "Passwords, sign-in, devices, tokens, pairing and the audit log. Only an admin (signed in with the password) may call them, except the few `public` ones: always ask a person."),
];

#[derive(serde::Deserialize)]
struct Route {
    method: String,
    path: String,
    tag: String,
    summary: String,
    description: String,
    /// Needs no credential (sign-in, pairing, hello): the access middleware lets it through (ADR 0065).
    #[serde(default)]
    public: bool,
    /// The route asks for a higher role than its tag does (`admin` for a read of data an ordinary device must not see, ADR 0069).
    #[serde(default)]
    min_role: Option<String>,
    /// Which right of a key made for another box's page reaches this route (`watch`, ADR 0093). Absent: no such key does.
    #[serde(default)]
    remote: Option<String>,
}

/// What the access middleware needs of a route: where it is, its tag and whether it is public. The role is `skyctl_access::roles::min_role(tag)`.
#[derive(Clone, Debug)]
pub struct RouteInfo {
    pub method: String,
    pub path: String,
    pub tag: String,
    pub public: bool,
    pub min_role: Option<String>,
    pub remote: Option<String>,
}

pub fn route_table() -> Vec<RouteInfo> {
    routes().into_iter().map(|r| RouteInfo { method: r.method, path: r.path, tag: r.tag, public: r.public, min_role: r.min_role, remote: r.remote }).collect()
}

/// The lowest role that may call a route: its tag's, or the higher one the route names.
fn role_of(r: &Route) -> &'static str {
    let tag = skyctl_access::roles::min_role(&r.tag);
    let own = r.min_role.as_deref().and_then(skyctl_access::roles::Role::parse);
    match (tag, own) {
        (Some(t), Some(o)) => t.max(o).as_str(),
        (Some(t), None) => t.as_str(),
        (None, _) => "none",
    }
}

fn routes() -> Vec<Route> {
    serde_json::from_str(ROUTES).expect("data/api-routes.json is valid")
}

/// `/api/datasheet/:kind` and `/files/*path` in the router's syntax become `{kind}` and `{path}`; the names of the parameters in order.
fn openapi_path(p: &str) -> (String, Vec<String>) {
    let mut names = vec![];
    let out: Vec<String> = p.split('/').map(|seg| {
        if let Some(n) = seg.strip_prefix(':').or_else(|| seg.strip_prefix('*')) {
            names.push(n.to_string());
            format!("{{{n}}}")
        } else { seg.to_string() }
    }).collect();
    (out.join("/"), names)
}

fn operation_id(method: &str, path: &str) -> String {
    let mut s = method.to_lowercase();
    for c in path.chars() {
        s.push(if c.is_ascii_alphanumeric() { c } else { '_' });
    }
    s.split('_').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("_")
}

/// The content type an operation answers with, when it is not JSON.
fn special_response(path: &str) -> Option<(&'static str, &'static str)> {
    match path {
        "/stream.mjpg" => Some(("multipart/x-mixed-replace", "The live preview as MJPEG frames.")),
        "/snapshot.jpg" | "/guide.jpg" | "/api/stack/thumb/*path" => Some(("image/jpeg", "A JPEG picture.")),
        "/files/*path" | "/api/files/archive" => Some(("application/octet-stream", "The file (or an archive of the files).")),
        _ => None,
    }
}

/// The document. `Status` is the schema of `GET /api/status` and of what the WebSocket pushes.
pub fn document() -> Value {
    let mut schemas = Map::new();
    let root = schemars::schema_for!(crate::status::Status);
    let mut status = serde_json::to_value(&root.schema).unwrap_or(Value::Null);
    let mut defs = serde_json::to_value(&root.definitions).unwrap_or(Value::Null);
    // schemars writes draft-07 references; OpenAPI 3.1 keeps its schemas under components
    let fix = |v: &mut Value| {
        let text = v.to_string().replace("#/definitions/", "#/components/schemas/");
        *v = serde_json::from_str(&text).unwrap_or(Value::Null);
    };
    fix(&mut status);
    fix(&mut defs);
    if let Some(d) = defs.as_object() { for (k, v) in d { schemas.insert(k.clone(), v.clone()); } }
    schemas.insert("Status".into(), status);
    schemas.insert("Error".into(), json!({ "type": "object", "properties": { "error": { "type": "string", "description": "What was refused, and why." } }, "required": ["error"] }));

    let mut paths = Map::new();
    for r in routes() {
        let (path, params) = openapi_path(&r.path);
        let method = r.method.to_lowercase();
        let ok: Value = if r.path == "/api/status" {
            json!({ "description": "The whole state.", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Status" } } } })
        } else if r.path == "/api/ws" {
            json!({ "description": "Not JSON: a WebSocket upgrade; the server then pushes the `Status` object (see GET /api/status) as a JSON text message on every change, at most about 7 a second." })
        } else if let Some((ct, d)) = special_response(&r.path) {
            json!({ "description": d, "content": { ct: { "schema": { "type": "string", "format": "binary" } } } })
        } else if r.path == "/api/openapi.json" {
            json!({ "description": "This document.", "content": { "application/json": { "schema": { "type": "object" } } } })
        } else if r.path == "/api/docs" {
            json!({ "description": "A browsable page.", "content": { "text/html": { "schema": { "type": "string" } } } })
        } else {
            json!({ "description": "JSON; the description says what it holds.", "content": { "application/json": { "schema": {} } } })
        };
        let mut op = json!({
            "operationId": operation_id(&r.method, &r.path),
            "summary": r.summary,
            "description": r.description,
            "tags": [r.tag],
            "x-safety": r.tag,
            "x-skyctl-role": role_of(&r),
            "x-skyctl-public": r.public,
            "responses": { "200": ok, "400": { "description": "Refused: the reason is in `error`.", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Error" } } } } },
        });
        if !params.is_empty() {
            op["parameters"] = Value::Array(params.iter().map(|n| json!({ "name": n, "in": "path", "required": true, "schema": { "type": "string" } })).collect());
        }
        if matches!(method.as_str(), "post" | "put") {
            op["requestBody"] = json!({ "required": false, "description": "A JSON object; the description of the operation says which fields it takes.", "content": { "application/json": { "schema": { "type": "object" } } } });
        }
        paths.entry(path).or_insert_with(|| json!({})).as_object_mut().unwrap().insert(method, op);
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "SkyCtl API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "The recorder, mount, tracker and guider of a SkyCtl Pi. JSON over HTTP; errors are 400 {\"error\": \"...\"}. The web page uses only this API. \
                This is an access-controlled LAN service, not an internet service: set a password (on a plain http page it is not encrypted: use a network you trust) before giving anything outside your network access to it. \
                Every operation carries a safety tag (`x-safety`, the first of its `tags`): an agent may call `read`, `debug` and `test` (simulators only) freely and must ask the owner first for `settings`, `session`, `security`, `moves` and `destructive`. \
                Every operation also names the lowest role that may call it (`x-skyctl-role`: `device` or `admin`) and whether it needs no credential (`x-skyctl-public`). \
                The state an agent reads most is `GET /api/status` (schema `Status`).",
        },
        "servers": [{ "url": "/" }],
        "security": [{ "bearer": [] }, { "cookie": [] }, { "basic": [] }],
        "tags": TAGS.iter().map(|(n, d)| json!({ "name": n, "description": d })).collect::<Vec<_>>(),
        "paths": paths,
        "components": {
            "securitySchemes": {
                "bearer": { "type": "http", "scheme": "bearer", "description": "A token made by an admin (Settings, Security, Tokens): `Authorization: Bearer sk_d_...`. Role `device`. For scripts and the MCP server." },
                "cookie": { "type": "apiKey", "in": "cookie", "name": "skyctl_session", "description": "The session cookie set by `POST /api/auth/login` or by pairing a device." },
                "basic": { "type": "http", "scheme": "basic", "description": "Only when a password is set: any user name, the password (admin). Still accepted for one more release after sessions came in, never asked for; sign in or use a token instead." },
            },
            "schemas": schemas,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every `.route("path", get(..).post(..))` in the router, one per line.
    fn router_routes() -> BTreeSet<(String, String)> {
        let src = include_str!("api.rs");
        let mut out = BTreeSet::new();
        for line in src.lines() {
            let Some(i) = line.find(".route(\"") else { continue };
            let rest = &line[i + 8..];
            let Some(end) = rest.find('"') else { continue };
            let path = rest[..end].to_string();
            let after = &rest[end..];
            for m in ["get", "post", "put", "delete", "patch"] {
                let mut from = 0;
                while let Some(k) = after[from..].find(&format!("{m}(")) {
                    let at = from + k;
                    let before = after[..at].chars().last().unwrap_or(' ');
                    if !before.is_ascii_alphanumeric() && before != '_' { out.insert((m.to_uppercase(), path.clone())); }
                    from = at + m.len() + 1;
                }
            }
        }
        out
    }

    #[test]
    fn every_route_of_the_router_is_in_the_table_and_the_other_way_round() {
        let table: BTreeSet<(String, String)> = routes().into_iter().map(|r| (r.method, r.path)).collect();
        let router = router_routes();
        let missing: Vec<_> = router.difference(&table).collect();
        let stale: Vec<_> = table.difference(&router).collect();
        assert!(missing.is_empty(), "routes in api.rs that crates/server/data/api-routes.json does not describe (add them, with a safety tag): {missing:?}");
        assert!(stale.is_empty(), "entries of api-routes.json with no route in api.rs: {stale:?}");
        assert!(router.len() > 100, "the parser found only {} routes", router.len());
    }

    /// ADR 0070, rule R5: no route moves the mount from a list. A route that can move something (tag `moves`) takes no list, object store
    /// or sky store in its path, and a route of the sky is never tagged `moves`; a Go to carries its target in the request, one press, one move.
    #[test]
    fn no_route_that_moves_takes_a_list() {
        for r in routes() {
            let p = r.path.to_ascii_lowercase();
            if r.tag == "moves" {
                assert!(!p.contains("list") && !p.contains("/sky/") && !p.contains("playlist") && !p.contains("queue"), "{} {} moves something and names a list or the sky store (ADR 0070, R5)", r.method, r.path);
            }
            if p.starts_with("/api/sky/") {
                assert!(r.tag != "moves", "{} {} is a sky route tagged moves: a sky route never moves the mount, the Go to is POST /api/mount/goto (ADR 0070)", r.method, r.path);
            }
        }
    }

    #[test]
    fn the_table_is_well_formed_and_dangerous_things_are_not_called_safe() {
        let known: Vec<&str> = TAGS.iter().map(|t| t.0).collect();
        for r in routes() {
            assert!(known.contains(&r.tag.as_str()), "{} {} has the unknown tag {}", r.method, r.path, r.tag);
            assert!(!r.summary.trim().is_empty() && r.summary.len() <= 160, "{} {}: the summary is empty or too long", r.method, r.path);
            assert!(r.description.len() >= r.summary.len().min(10));
            // reading is never anything but read or debug, and a GET never moves anything
            if r.method == "GET" { assert!(matches!(r.tag.as_str(), "read" | "debug" | "security"), "GET {} is tagged {}", r.path, r.tag); }
            if r.path.starts_with("/api/debug/sim-") { assert_eq!(r.tag, "test", "{}", r.path); }
            // every route resolves to a role (ADR 0065): a tag that is not in the table would leave the route open or shut by accident
            assert!(skyctl_access::roles::min_role(&r.tag).is_some(), "{} {} has the tag {} which resolves to no role", r.method, r.path, r.tag);
            // a public route is never one that changes the machine
            if let Some(m) = &r.min_role { assert!(skyctl_access::roles::Role::parse(m).is_some(), "{} {} has the unknown min_role {m}", r.method, r.path); }
            if r.public { assert!(matches!(r.tag.as_str(), "read" | "security"), "public {} {} is tagged {}", r.method, r.path, r.tag); }
        }
        // the tags of the openapi and of the role table are the same list
        let mut a: Vec<&str> = TAGS.iter().map(|t| t.0).collect();
        let mut b: Vec<&str> = skyctl_access::roles::TAGS.to_vec();
        a.sort();
        b.sort();
        assert_eq!(a, b);
        let by = |m: &str, p: &str| routes().into_iter().find(|r| r.method == m && r.path == p).map(|r| r.tag);
        for (m, p, t) in [("POST", "/api/mount/slew", "moves"), ("POST", "/api/mount/goto", "moves"), ("POST", "/api/mount/sync", "moves"), ("PUT", "/api/camera/cooler", "moves"), ("POST", "/api/capture/stop", "session"), ("POST", "/api/storage/eject", "session"), ("PUT", "/api/camera/control", "session"), ("PUT", "/api/site", "settings"), ("PUT", "/api/optics", "settings"), ("POST", "/api/files/delete", "destructive"), ("PUT", "/api/power-off-when-done", "destructive"), ("GET", "/api/status", "read"), ("GET", "/api/debug/events", "debug")] {
            assert_eq!(by(m, p).as_deref(), Some(t), "{m} {p}");
        }
    }

    #[test]
    fn the_document_has_the_status_schema_the_paths_and_the_safety_tags() {
        let d = document();
        assert_eq!(d["openapi"], "3.1.0");
        let status = &d["components"]["schemas"]["Status"];
        assert_eq!(status["type"], "object");
        let props = status["properties"].as_object().expect("Status has properties");
        for k in ["version", "capture", "mount", "camera", "guiding", "tracking", "error", "notices"] {
            assert!(props.contains_key(k), "Status has no {k}");
        }
        // the references resolve inside the document, and none is left pointing at draft-07's definitions
        let text = d.to_string();
        assert!(!text.contains("#/definitions/"));
        for cap in text.split("\"$ref\":\"#/components/schemas/").skip(1) {
            let name = cap.split('"').next().unwrap();
            assert!(d["components"]["schemas"].get(name).is_some(), "the schema {name} is referenced and not defined");
        }
        let op = &d["paths"]["/api/mount/slew"]["post"];
        assert_eq!(op["x-safety"], "moves");
        assert!(op["requestBody"].is_object());
        assert_eq!(d["paths"]["/api/datasheet/{kind}"]["get"]["parameters"][0]["name"], "kind");
        assert_eq!(d["paths"]["/files/{path}"]["get"]["parameters"][0]["in"], "path");
        assert_eq!(operation_id("GET", "/api/files/list"), "get_api_files_list");
        // an operation id is unique
        let ids: Vec<String> = routes().iter().map(|r| operation_id(&r.method, &r.path)).collect();
        let set: BTreeSet<&String> = ids.iter().collect();
        assert_eq!(ids.len(), set.len(), "operation ids repeat");
    }

    /// The committed copy for people and tools that read the repository: `UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi` writes it. The version
    /// is the release's and is left out of the comparison.
    #[test]
    fn the_committed_copy_is_the_generated_document() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference/openapi.json");
        let mut gen = document();
        if std::env::var("UPDATE_OPENAPI").is_ok() {
            std::fs::write(&path, serde_json::to_string_pretty(&gen).unwrap() + "\n").unwrap();
            return;
        }
        let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("docs/reference/openapi.json exists: UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi")).unwrap();
        let (mut a, mut b) = (gen.take(), on_disk);
        a["info"]["version"] = Value::Null;
        b["info"]["version"] = Value::Null;
        assert!(a == b, "docs/reference/openapi.json is out of date: run  UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi");
    }
}
