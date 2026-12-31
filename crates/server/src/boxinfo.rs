//! The box's name, mode and first-run setup step (ADR 0060, ADR 0061), kept in the settings key `box`.
//!
//! This module is the one writer of `box`: `{name, mode, setup: {step, done_at}}`. `box_id` stays where it is (the engine writes it at start).
//! Everything here is on the HTTP side: the engine is not touched, and the status carries the result (`status.box`, `status.setup`) through
//! [`stamp`], called where the HTTP side already completes the status (`status_now` and the status socket).
//!
//! * A missing `box` key is a new box (step `name`, mode `solar`, the default name) unless the settings file has any other key besides
//!   `box_id`: then it is an existing box, and [`migrate`] (run once at start, before the engine) writes it as `done`, so it never sees the wizard.
//! * The step moves only forward, or to `done`. `password` and `phone` are reserved for the security slice and are not reachable yet.
//! * `mode` is `solar` or `deepsky`. Deep sky is offered only while [`deepsky_offered`] says so (the one place that reads `SKYCTL_DEEPSKY`); otherwise asking
//!   for it is answered with `error.box.mode_not_supported_yet`, and a box that already is a deep-sky box keeps that stored, works as a solar box, and says so
//!   (`status.box.unavailable_mode`).

use crate::api::{error_body, AppState};
use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{Ipv4Addr, ToSocketAddrs};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The settings key.
pub const KEY: &str = "box";
/// The version of the identity API (`GET /api/hello`).
pub const API_VERSION: u32 = 1;
/// A name is 1 to this many characters.
pub const NAME_MAX: usize = 40;
/// The modes that are always offered.
pub const MODES: [&str; 1] = ["solar"];
/// The deep-sky mode: offered while [`deepsky_offered`] is true.
pub const MODE_DEEPSKY: &str = "deepsky";
/// The setup steps in order. `password` and `phone` are reserved for the security slice.
pub const STEPS: [&str; 6] = ["name", "mode", "location", "password", "phone", "done"];
/// The steps slice 1 goes through (`location` is followed by `done`).
const ACTIVE_STEPS: [&str; 4] = ["name", "mode", "location", "done"];

#[derive(Clone, Serialize, PartialEq, Debug, schemars::JsonSchema)]
pub struct BoxStatus {
    /// The computer id (`b_...`), public by design.
    pub id: String,
    /// The name people read (the page title, the header, Settings > Computer).
    pub name: String,
    /// What kind of imaging the computer is for, and so which screen it opens (`solar`, `deepsky`).
    pub mode: String,
    /// The stored mode, when this box cannot offer it: `mode` is then `solar`. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub unavailable_mode: Option<String>,
}

#[derive(Clone, Serialize, PartialEq, Debug, schemars::JsonSchema)]
pub struct SetupStatus {
    /// The next step of the first-run setup to show (`name`, `mode`, `location`, `done`): where the computer says the setup stands, the same for every client.
    pub step: String,
}

/// What the settings file holds under `box`, with the defaults of a box that has never been set up.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct BoxSettings {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub setup: SetupSettings,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct SetupSettings {
    #[serde(default = "first_step")]
    pub step: String,
    /// When the setup was finished (UTC, RFC 3339), else null.
    #[serde(default)]
    pub done_at: Option<String>,
}

fn default_mode() -> String { MODES[0].to_string() }
fn first_step() -> String { STEPS[0].to_string() }

impl Default for SetupSettings {
    fn default() -> Self { SetupSettings { step: first_step(), done_at: None } }
}
impl Default for BoxSettings {
    fn default() -> Self { BoxSettings { name: None, mode: default_mode(), setup: SetupSettings::default() } }
}

/// An error answer: the HTTP status and the message key with its parameters (the text comes from the catalog).
#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
}

fn refuse(status: u16, key: &'static str) -> Refusal { Refusal { status, key, params: vec![] } }

/// What `PUT /api/box` may change; any subset.
#[derive(Deserialize, Default, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub name: Option<String>,
    pub mode: Option<String>,
    pub setup: Option<SetupUpdate>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SetupUpdate {
    pub step: String,
}

// ---------------------------------------------------------------- validation

/// A character that must never be in a name: a control (a new line, a tab, an escape), a line or paragraph separator, a bidirectional override
/// and a zero-width character (they make a name that looks like another, or break a line of the log, the page title and the discovery record).
fn forbidden_char(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// The trimmed name, or the refusal: 1 to [`NAME_MAX`] characters, no control or invisible characters.
pub fn validate_name(raw: &str) -> Result<String, Refusal> {
    if raw.chars().any(forbidden_char) {
        return Err(refuse(400, "error.box.name_characters"));
    }
    let name = raw.trim();
    if name.is_empty() {
        return Err(refuse(400, "error.box.name_empty"));
    }
    if name.chars().count() > NAME_MAX {
        return Err(Refusal { status: 400, key: "error.box.name_too_long", params: vec![("max", NAME_MAX.to_string())] });
    }
    Ok(name.to_string())
}

/// The mode to store, or the refusal (`deepsky` while it is not offered; anything else is unknown).
pub fn validate_mode(mode: &str, offered: bool) -> Result<String, Refusal> {
    if MODES.contains(&mode) || (offered && mode == MODE_DEEPSKY) {
        Ok(mode.to_string())
    } else if mode == MODE_DEEPSKY {
        Err(refuse(400, "error.box.mode_not_supported_yet"))
    } else {
        Err(Refusal { status: 400, key: "error.box.mode_unknown", params: vec![("mode", mode.chars().take(40).collect())] })
    }
}

/// May the setup move from `current` to `target`? Forward, or to `done`; the same step is allowed (nothing changes); `done` is final; the
/// reserved steps are not reachable until the security slice exists.
pub fn check_step(current: &str, target: &str) -> Result<(), Refusal> {
    let Some(to) = STEPS.iter().position(|s| *s == target) else {
        return Err(Refusal { status: 400, key: "error.box.setup_step_unknown", params: vec![("step", target.chars().take(40).collect())] });
    };
    if !ACTIVE_STEPS.contains(&target) {
        return Err(refuse(400, "error.box.setup_step_reserved"));
    }
    let from = STEPS.iter().position(|s| *s == current).unwrap_or(0);
    if to < from {
        return Err(refuse(400, "error.box.setup_step_backward"));
    }
    Ok(())
}

// ---------------------------------------------------------------- the host name and the default name

/// `SKYCTL_HOSTNAME` names the computer instead of the system's own name: the screenshot runs set it (`skybox`), so no committed picture shows
/// the name of the machine it was made on.
fn overridden(env: Option<&str>) -> Option<String> {
    env.map(str::trim).filter(|h| !h.is_empty()).map(String::from)
}

/// The system's host name (`raspberrypi`, `skybox-2`), `None` when it cannot be read.
pub fn hostname() -> Option<String> {
    static H: OnceLock<Option<String>> = OnceLock::new();
    H.get_or_init(|| {
        if let Some(h) = overridden(std::env::var("SKYCTL_HOSTNAME").ok().as_deref()) {
            return Some(h);
        }
        let from_files = ["/proc/sys/kernel/hostname", "/etc/hostname"].iter().find_map(|p| std::fs::read_to_string(p).ok());
        let text = from_files.or_else(|| std::process::Command::new("hostname").output().ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()));
        text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
    })
    .clone()
}

/// The name a box has until its owner chooses one: the host name, or `skyctl-<4 characters of the box id>` when the host name says nothing
/// (`raspberrypi`, `localhost`, none). The same two inputs always give the same name.
pub fn default_name(hostname: Option<&str>, box_id: &str) -> String {
    let host = hostname.map(str::trim).filter(|h| !h.is_empty() && !h.eq_ignore_ascii_case("raspberrypi") && !h.eq_ignore_ascii_case("localhost"));
    if let Some(h) = host {
        if let Ok(n) = validate_name(h) {
            return n;
        }
    }
    let short: String = box_id.trim_start_matches("b_").chars().filter(char::is_ascii_alphanumeric).take(4).collect::<String>().to_lowercase();
    if short.is_empty() { "skyctl".to_string() } else { format!("skyctl-{short}") }
}

// ---------------------------------------------------------------- the settings file

/// Serialises read-modify-write cycles of the `box` key (this module is its one writer).
static LOCK: Mutex<()> = Mutex::new(());

/// The `box` settings of a file; a missing or unreadable key is the defaults of a new box.
pub fn load(file: &Path) -> BoxSettings {
    let mut b: BoxSettings = crate::config::read(file).get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    // a stored deep-sky mode is kept even while it is not offered: see [`effective_mode`]
    if !MODES.contains(&b.mode.as_str()) && b.mode != MODE_DEEPSKY {
        b.mode = default_mode();
    }
    if !STEPS.contains(&b.setup.step.as_str()) {
        b.setup.step = first_step();
    }
    b
}

fn store(file: &Path, b: &BoxSettings) -> Result<(), String> {
    crate::config::set(file, KEY, serde_json::to_value(b).unwrap_or_default())
}

fn now_rfc3339() -> String { chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true) }

/// The settings key of the scope's id.
const SCOPE_ID: &str = "scope_id";

/// The id of the scope (one mount and everything on it, ADR 0093) this box is the master of: made once and kept in the settings. A box by
/// itself is a scope of one head.
pub fn scope_id(file: &Path) -> String {
    static MADE: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(id) = made.get(file) {
        return id.clone();
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let id = match crate::config::read(file).get(SCOPE_ID).and_then(|v| v.as_str()) {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => {
            let id = crate::journal::new_id("s_");
            if let Err(e) = crate::config::set(file, SCOPE_ID, serde_json::json!(id)) {
                log::warn!("{e}");
            }
            id
        }
    };
    made.insert(file.to_path_buf(), id.clone());
    id
}

/// `scope` of `hello` and the glance: `{id, name, role}`. The name is the rig's (the optical setup in use), else the box's.
pub fn scope(file: &Path, box_id: &str) -> serde_json::Value {
    let name = crate::rig::setup_name(file).unwrap_or_else(|| effective_name(&load(file), box_id));
    serde_json::json!({ "id": scope_id(file), "name": name, "role": "standalone" })
}

/// The migration rule (ADR 0060): a settings file that has any key besides `box_id` and no `box` key is an existing box, and counts as done.
/// It keeps the host name as its name where that names it (else the name is derived from the box id when read). Run once at start, BEFORE
/// the engine starts. An empty or missing file, or one with only `box_id`, is a new box and is left as it is. Returns whether it wrote.
pub fn migrate(file: &Path) -> bool {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let m = crate::config::read(file);
    if m.contains_key(KEY) || m.keys().all(|k| k == "box_id" || k == SCOPE_ID) {
        return false;
    }
    let host = hostname();
    let name = host.as_deref().filter(|h| default_name(Some(h), "") != "skyctl").map(|h| default_name(Some(h), ""));
    let b = BoxSettings { name, mode: default_mode(), setup: SetupSettings { step: "done".into(), done_at: Some(now_rfc3339()) } };
    match store(file, &b) {
        Ok(()) => {
            log::info!("an existing computer: the first-run setup counts as done");
            true
        }
        Err(e) => {
            log::warn!("{e}");
            false
        }
    }
}

/// The mode the box works as, and the stored one it cannot offer.
pub fn effective_mode(stored: &str, offered: bool) -> (String, Option<String>) {
    if stored == MODE_DEEPSKY && !offered { (default_mode(), Some(stored.to_string())) } else { (stored.to_string(), None) }
}

/// Validates an update against what is stored and writes it, all or nothing. `recording`: a recording is running (a mode change is refused).
pub fn apply(file: &Path, u: &Update, recording: bool) -> Result<BoxSettings, Refusal> {
    apply_offering(file, u, recording, deepsky_offered())
}

fn apply_offering(file: &Path, u: &Update, recording: bool, offered: bool) -> Result<BoxSettings, Refusal> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = load(file);
    if let Some(n) = &u.name {
        b.name = Some(validate_name(n)?);
    }
    if let Some(m) = &u.mode {
        let m = validate_mode(m, offered)?;
        if m != b.mode {
            if recording {
                return Err(refuse(409, "error.box.mode_change_while_recording"));
            }
            b.mode = m;
        }
    }
    if let Some(s) = &u.setup {
        check_step(&b.setup.step, &s.step)?;
        if s.step != b.setup.step {
            b.setup.step = s.step.clone();
            if s.step == "done" {
                b.setup.done_at = Some(now_rfc3339());
            }
        }
    }
    store(file, &b).map_err(|e| {
        log::warn!("{e}");
        refuse(500, "error.box.cannot_save")
    })?;
    forget(file);
    Ok(b)
}

// ---------------------------------------------------------------- reading it for the status

type Cache = Mutex<HashMap<PathBuf, (Instant, BoxSettings)>>;
fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn forget(file: &Path) {
    if let Ok(mut c) = cache().lock() {
        c.remove(file);
    }
}

/// [`load`], read from the file at most once a second (a status goes out several times a second to each client); a write through [`apply`] shows at once.
fn load_cached(file: &Path) -> BoxSettings {
    if let Ok(c) = cache().lock() {
        if let Some((at, b)) = c.get(file) {
            if at.elapsed() < Duration::from_secs(1) {
                return b.clone();
            }
        }
    }
    let b = load(file);
    if let Ok(mut c) = cache().lock() {
        c.insert(file.to_path_buf(), (Instant::now(), b.clone()));
    }
    b
}

/// The name shown: the stored one, else the default.
pub fn effective_name(b: &BoxSettings, box_id: &str) -> String {
    b.name.clone().unwrap_or_else(|| default_name(hostname().as_deref(), box_id))
}

/// `SKYCTL_DEEPSKY=1` switches the deep-sky screen on for review. Any other value, or none, leaves it off.
fn deepsky_flag(value: Option<&str>) -> bool { value == Some("1") }

/// Whether Deep sky is a mode this box offers. The only reader of `SKYCTL_DEEPSKY`, which holds the mode back until it ships: shipping it is `true` here.
pub fn deepsky_offered() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| deepsky_flag(std::env::var("SKYCTL_DEEPSKY").ok().as_deref()))
}

/// Puts `box` and `setup` on a status (the HTTP side completes the status, as it does `server_tz`; the engine does not know them).
pub fn stamp(s: &mut crate::status::Status, file: &Path, box_id: &str) {
    let b = load_cached(file);
    let offered = deepsky_offered();
    let (mode, unavailable_mode) = effective_mode(&b.mode, offered);
    s.box_info = Some(BoxStatus { id: box_id.to_string(), name: effective_name(&b, box_id), mode, unavailable_mode });
    s.setup = Some(SetupStatus { step: b.setup.step });
    s.deepsky = offered.then_some(true);
}

static PORTS: OnceLock<Vec<u16>> = OnceLock::new();
/// The ports the server answers on, set once at start from the listener.
pub fn set_ports(ports: Vec<u16>) {
    let _ = PORTS.set(ports);
}
fn ports() -> Vec<u16> { PORTS.get().cloned().unwrap_or_default() }

// ---------------------------------------------------------------- routes

fn refusal_response(r: Refusal) -> Response {
    let text = crate::msg::keyed(r.key, &r.params.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>());
    (StatusCode::from_u16(r.status).unwrap_or(StatusCode::BAD_REQUEST), Json(error_body(&text))).into_response()
}

// ---------------------------------------------------------------- the addresses on Windows

/// The addresses to offer, the one the computer reaches the network through first: `route`, then Windows' own hotspot address
/// (192.168.137.1, when it is on) from what the computer's name resolves to; with no route, every private address it resolves to.
fn order_ips(route: Option<Ipv4Addr>, resolved: &[Ipv4Addr]) -> Vec<Ipv4Addr> {
    let route = route.filter(|a| !a.is_loopback());
    let mut out: Vec<Ipv4Addr> = route.into_iter().collect();
    for a in resolved {
        let hotspot = a.octets() == [192, 168, 137, 1];
        if (hotspot || (route.is_none() && a.is_private())) && !out.contains(a) {
            out.push(*a);
        }
    }
    out
}

/// This computer's addresses on the local network. For Windows, where a phone is told a number first: it may not find a `.local` name.
fn lan_ips() -> Vec<Ipv4Addr> {
    let resolved: Vec<Ipv4Addr> = hostname()
        .and_then(|h| (h.as_str(), 0u16).to_socket_addrs().ok())
        .map(|all| all.filter_map(|a| if let std::net::IpAddr::V4(v4) = a.ip() { Some(v4) } else { None }).collect())
        .unwrap_or_default();
    order_ips(crate::sitehandshake::local_ip(), &resolved)
}

/// The port to tell a person: 8080 when the box answers there (what the Windows guide says), else the first one.
fn told_port(ports: &[u16]) -> u16 {
    if ports.contains(&8080) { 8080 } else { ports.first().copied().unwrap_or(8080) }
}

fn lan_urls(ips: &[Ipv4Addr], port: u16) -> Vec<String> {
    ips.iter().map(|ip| if port == 80 { format!("http://{ip}/") } else { format!("http://{ip}:{port}/") }).collect()
}

/// Is a `Host` header this computer talking to itself (the Windows app's own window)?
pub fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(v6) = host.strip_prefix('[') { v6.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    name.eq_ignore_ascii_case("localhost") || name.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
}

/// The `host:port` a second device can use, when the request came from this computer itself; `None` off the network.
pub fn lan_host() -> Option<String> {
    let port = told_port(&ports());
    lan_ips().first().map(|ip| format!("{ip}:{port}"))
}

/// The numbers and then the computer's `.local` name, which Windows answers to by itself (seen from a computer; phones are untested). The
/// numbers come first: whatever takes one address takes a number. No name without a network.
fn with_name(mut urls: Vec<String>, host: Option<&str>, port: u16) -> Vec<String> {
    if let (Some(h), false) = (host, urls.is_empty()) {
        urls.push(if port == 80 { format!("http://{h}.local/") } else { format!("http://{h}.local:{port}/") });
    }
    urls
}

/// The addresses to type on a phone or tablet, on Windows: the same list the setup shows.
pub fn phone_urls() -> Vec<String> {
    let port = told_port(&ports());
    with_name(lan_urls(&lan_ips(), port), hostname().as_deref(), port)
}

fn full(st: &AppState, b: &BoxSettings) -> Value {
    let id = st.engine.journal.box_id();
    let host = hostname();
    let ports = ports();
    let addresses: Vec<String> = if st.opts.desktop().is_some() {
        phone_urls()
    } else {
        host.iter().flat_map(|h| ports.iter().map(move |p| if *p == 80 { format!("http://{h}.local/") } else { format!("http://{h}.local:{p}/") })).collect()
    };
    json!({
        "box_id": id,
        "name": effective_name(b, id),
        "mode": effective_mode(&b.mode, deepsky_offered()).0,
        "setup": { "step": b.setup.step, "done_at": b.setup.done_at },
        "hostname": host,
        "addresses": addresses,
        "ports": ports,
        "version": crate::status::build_version(),
    })
}

/// `GET /api/hello`: what a client needs before it signs in (no secret, no site, no serial number, no address). Open to any page.
pub async fn hello(State(st): State<AppState>) -> Response {
    let b = load(st.storage.config_file());
    let id = st.engine.journal.box_id();
    let mut body = json!({
        "box_id": id,
        "name": effective_name(&b, id),
        "version": crate::status::build_version(),
        "api": API_VERSION,
        "mode": effective_mode(&b.mode, deepsky_offered()).0,
        "setup": b.setup.step,
        "auth": st.access.auth_word(),
        "ports": ports(),
    });
    // the sign-in sheet has no status to read, and its words about a lost password differ on Windows and macOS
    if let Some(system) = st.opts.desktop() {
        body["platform"] = json!(system);
    }
    // ADR 0093 and its addendum of 2026-12-31: always there (older pages read `fleet: true`)
    body["fleet"] = json!(true);
    body["scope"] = scope(st.storage.config_file(), id);
    let mut r = Json(body).into_response();
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r
}

/// `GET /api/box`: the box's identity and setup state.
pub async fn get_box(State(st): State<AppState>) -> Response {
    Json(full(&st, &load(st.storage.config_file()))).into_response()
}

/// `PUT /api/box`: `{name?, mode?, setup?: {step}}`, any subset, all or nothing. Answers like `GET /api/box`.
pub async fn put_box(State(st): State<AppState>, body: Result<Json<Update>, axum::extract::rejection::JsonRejection>) -> Response {
    let Json(u) = match body {
        Ok(j) => j,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e.body_text() }))).into_response(),
    };
    let recording = st.engine.status_now().capture.state != "idle";
    match apply(st.storage.config_file(), &u, recording) {
        Ok(b) => Json(full(&st, &b)).into_response(),
        Err(r) => refusal_response(r),
    }
}

/// `POST /api/debug/sim-box-setup` (test routes only, ADR 0057): puts the box back in a given setup state, backward too, which the real route refuses.
/// `{step}` (default `name`) and, for a step other than `done`, the name is forgotten as on a new box. For the browser tests.
pub async fn sim_box_setup(State(st): State<AppState>, Json(b): Json<Value>) -> Response {
    let step = b.get("step").and_then(Value::as_str).unwrap_or("name").to_string();
    if !ACTIVE_STEPS.contains(&step.as_str()) {
        return refusal_response(refuse(400, "error.box.setup_step_reserved"));
    }
    let file = st.storage.config_file();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load(file);
    // the stored mode as given, offered or not: how a test makes a deep-sky box on a server that does not offer the mode
    if let Some(m) = b.get("mode").and_then(Value::as_str) {
        s.mode = m.to_string();
    }
    s.setup = SetupSettings { step: step.clone(), done_at: if step == "done" { Some(now_rfc3339()) } else { None } };
    if step != "done" {
        s.name = None;
    }
    if let Err(e) = store(file, &s) {
        log::warn!("{e}");
        return refusal_response(refuse(500, "error.box.cannot_save"));
    }
    forget(file);
    Json(full(&st, &s)).into_response()
}

#[cfg(test)]
mod windows_address_tests {
    use super::*;

    #[test]
    fn the_route_comes_first_and_only_the_hotspot_is_added() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        let all = [ip("172.28.0.1"), ip("192.168.137.1"), ip("192.168.1.20")];
        assert_eq!(order_ips(Some(ip("192.168.1.20")), &all), vec![ip("192.168.1.20"), ip("192.168.137.1")]);
        assert_eq!(order_ips(None, &all), all.to_vec(), "no route: whatever it has");
        assert_eq!(order_ips(Some(ip("127.0.0.1")), &[ip("127.0.0.1")]), Vec::<Ipv4Addr>::new());
        assert_eq!(lan_urls(&[ip("192.168.1.20")], told_port(&[80, 8080])), vec!["http://192.168.1.20:8080/"]);
        assert_eq!(lan_urls(&[ip("192.168.1.20")], told_port(&[80])), vec!["http://192.168.1.20/"]);
    }

    #[test]
    fn the_name_follows_the_numbers_and_needs_a_network() {
        let number = "http://192.168.1.20:8080/".to_string();
        assert_eq!(with_name(vec![number.clone()], Some("scope"), 8080), vec![number.clone(), "http://scope.local:8080/".into()]);
        assert_eq!(with_name(vec![number.clone()], None, 8080), vec![number]);
        assert!(with_name(Vec::new(), Some("scope"), 8080).is_empty());
    }

    #[test]
    fn the_app_window_is_this_computer_itself() {
        for yes in ["localhost:8080", "127.0.0.1", "[::1]:8080"] {
            assert!(is_loopback_host(yes), "{yes}");
        }
        for no in ["192.168.1.20:8080", "scope.local", "[fe80::1]"] {
            assert!(!is_loopback_host(no), "{no}");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_named_host_name_wins_and_an_empty_one_does_not() {
        assert_eq!(super::overridden(Some(" skybox ")).as_deref(), Some("skybox"));
        assert_eq!(super::overridden(Some("  ")), None);
        assert_eq!(super::overridden(None), None);
    }

    #[test]
    fn the_deep_sky_flag_is_off_and_absent_from_the_status_unless_it_is_1() {
        for v in [None, Some(""), Some("0"), Some("true")] {
            assert!(!super::deepsky_flag(v), "{v:?}");
        }
        assert!(super::deepsky_flag(Some("1")));
        let off = serde_json::to_value(crate::status::Status::default()).unwrap();
        assert!(!off.as_object().unwrap().contains_key("deepsky"), "with the flag off the status is as before");
    }

    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-boxinfo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn upd(name: Option<&str>, mode: Option<&str>, step: Option<&str>) -> Update {
        Update { name: name.map(Into::into), mode: mode.map(Into::into), setup: step.map(|s| SetupUpdate { step: s.into() }) }
    }

    #[test]
    fn a_name_is_trimmed_and_one_to_forty_characters() {
        assert_eq!(validate_name("  Garden scope  ").unwrap(), "Garden scope");
        assert_eq!(validate_name("Télescope du jardin ☀").unwrap(), "Télescope du jardin ☀");
        assert_eq!(validate_name("").unwrap_err().key, "error.box.name_empty");
        assert_eq!(validate_name("   ").unwrap_err().key, "error.box.name_empty");
        assert_eq!(validate_name(&"a".repeat(40)).unwrap().len(), 40);
        let long = validate_name(&"a".repeat(41)).unwrap_err();
        assert_eq!((long.key, long.params), ("error.box.name_too_long", vec![("max", "40".to_string())]));
        // the limit counts characters, not bytes
        assert!(validate_name(&"é".repeat(40)).is_ok());
    }

    #[test]
    fn a_name_has_no_control_or_invisible_character() {
        for bad in ["a\nb", "a\tb", "a\u{0}b", "a\u{1b}[31m", "\nname", "name\r", "a\u{2028}b", "a\u{202E}b", "a\u{200B}b", "a\u{FEFF}"] {
            assert_eq!(validate_name(bad).unwrap_err().key, "error.box.name_characters", "{bad:?}");
        }
    }

    #[test]
    fn deep_sky_is_a_mode_only_while_it_is_offered() {
        for offered in [false, true] {
            assert_eq!(validate_mode("solar", offered).unwrap(), "solar");
            assert_eq!(validate_mode("lunar", offered).unwrap_err().key, "error.box.mode_unknown");
        }
        let d = validate_mode("deepsky", false).unwrap_err();
        assert_eq!((d.status, d.key), (400, "error.box.mode_not_supported_yet"));
        assert_eq!(validate_mode("deepsky", true).unwrap(), "deepsky");
    }

    #[test]
    fn a_deep_sky_box_keeps_its_mode_while_it_is_not_offered_and_works_as_solar() {
        let file = dir("deepsky-kept").join("cfg.json");
        assert_eq!(apply_offering(&file, &upd(None, Some("deepsky"), None), false, true).unwrap().mode, "deepsky");
        // started without the variable: stored as before, shown as solar with the reason; a rename does not lose it
        apply_offering(&file, &upd(Some("roof"), None, None), false, false).unwrap();
        assert_eq!(load(&file).mode, "deepsky");
        assert_eq!(effective_mode("deepsky", false), ("solar".to_string(), Some("deepsky".to_string())));
        assert_eq!(effective_mode("deepsky", true), ("deepsky".to_string(), None));
        // keeping solar is the person's own change; a recording refuses it like any mode change
        assert_eq!(apply_offering(&file, &upd(None, Some("solar"), None), true, false).unwrap_err().status, 409);
        assert_eq!(apply_offering(&file, &upd(None, Some("solar"), None), false, false).unwrap().mode, "solar");
    }

    #[test]
    fn the_setup_moves_forward_or_to_done_and_never_back() {
        // forward, skipping, and the same step
        for (a, b) in [("name", "mode"), ("name", "location"), ("mode", "location"), ("location", "done"), ("name", "done"), ("mode", "mode")] {
            assert!(check_step(a, b).is_ok(), "{a} to {b}");
        }
        // backward, and out of done
        for (a, b) in [("mode", "name"), ("location", "mode"), ("done", "location"), ("done", "name")] {
            assert_eq!(check_step(a, b).unwrap_err().key, "error.box.setup_step_backward", "{a} to {b}");
        }
        // reserved for the security slice, and not a step at all
        assert_eq!(check_step("location", "password").unwrap_err().key, "error.box.setup_step_reserved");
        assert_eq!(check_step("name", "phone").unwrap_err().key, "error.box.setup_step_reserved");
        assert_eq!(check_step("name", "wizard").unwrap_err().key, "error.box.setup_step_unknown");
    }

    #[test]
    fn the_default_name_is_the_host_name_or_made_from_the_box_id() {
        assert_eq!(default_name(Some("astropi-2"), "b_ab12cd34"), "astropi-2");
        assert_eq!(default_name(Some("raspberrypi"), "b_AB12cd34"), "skyctl-ab12");
        assert_eq!(default_name(Some("localhost"), "b_ab12cd34"), "skyctl-ab12");
        assert_eq!(default_name(None, "b_ab12cd34"), "skyctl-ab12");
        assert_eq!(default_name(Some(""), "b_ab12cd34"), "skyctl-ab12");
        assert_eq!(default_name(None, ""), "skyctl");
        assert_eq!(default_name(Some("a".repeat(60).as_str()), "b_ab12cd34"), "skyctl-ab12", "a host name that is not a valid name is not used");
    }

    #[test]
    fn a_new_box_starts_at_the_name_step_in_solar_mode() {
        let d = dir("new");
        let f = d.join("cfg.json");
        assert_eq!(load(&f), BoxSettings::default());
        assert_eq!((load(&f).setup.step.as_str(), load(&f).mode.as_str()), ("name", "solar"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn migration_an_empty_or_box_id_only_file_is_a_new_box() {
        let d = dir("mig-new");
        let f = d.join("cfg.json");
        assert!(!migrate(&f), "no file");
        assert!(!f.exists(), "a missing file is not created");
        std::fs::write(&f, "{}").unwrap();
        assert!(!migrate(&f));
        std::fs::write(&f, r#"{"box_id":"b_0123456789abcdef"}"#).unwrap();
        assert!(!migrate(&f));
        assert!(!crate::config::read(&f).contains_key(KEY));
        assert_eq!(load(&f).setup.step, "name");
        // an unreadable file is not an existing box either
        std::fs::write(&f, "not json").unwrap();
        assert!(!migrate(&f));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn migration_a_file_with_other_keys_and_no_box_key_is_an_existing_box_and_done() {
        let d = dir("mig-old");
        let f = d.join("cfg.json");
        // synthetic settings of a box that existed before the setup
        std::fs::write(&f, r#"{"box_id":"b_0123456789abcdef","data_dir":"/media/x/data","profile":"moon"}"#).unwrap();
        assert!(migrate(&f));
        let b = load(&f);
        assert_eq!((b.setup.step.as_str(), b.mode.as_str()), ("done", "solar"));
        assert!(b.setup.done_at.is_some());
        // the other keys are untouched
        let m = crate::config::read(&f);
        assert_eq!(m["data_dir"], "/media/x/data");
        assert_eq!(m["profile"], "moon");
        // a second start finds the key and leaves it alone
        let before = std::fs::read(&f).unwrap();
        assert!(!migrate(&f));
        assert_eq!(std::fs::read(&f).unwrap(), before);
        // one key besides box_id is enough, with no box_id at all
        std::fs::write(&f, r#"{"site":{"lat":1.0}}"#).unwrap();
        assert!(migrate(&f));
        assert_eq!(load(&f).setup.step, "done");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn migration_never_touches_a_file_that_already_has_a_box_key() {
        let d = dir("mig-box");
        let f = d.join("cfg.json");
        std::fs::write(&f, r#"{"data_dir":"/x","box":{"setup":{"step":"mode"}}}"#).unwrap();
        assert!(!migrate(&f));
        assert_eq!(load(&f).setup.step, "mode");
        // the seed of the browser tests
        std::fs::write(&f, r#"{"box":{"setup":{"step":"done"}}}"#).unwrap();
        assert_eq!((load(&f).setup.step.as_str(), load(&f).mode.as_str()), ("done", "solar"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_corrupt_stored_value_falls_back_to_the_defaults() {
        let d = dir("corrupt");
        let f = d.join("cfg.json");
        std::fs::write(&f, r#"{"box":{"mode":"lunar","setup":{"step":"nowhere"}}}"#).unwrap();
        let b = load(&f);
        assert_eq!((b.mode.as_str(), b.setup.step.as_str()), ("solar", "name"));
        std::fs::write(&f, r#"{"box":"a string"}"#).unwrap();
        assert_eq!(load(&f), BoxSettings::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_update_is_all_or_nothing_and_keeps_the_other_keys() {
        let d = dir("apply");
        let f = d.join("cfg.json");
        crate::config::set(&f, "data_dir", json!("/x")).unwrap();
        let b = apply(&f, &upd(Some(" Roof "), Some("solar"), Some("mode")), false).unwrap();
        assert_eq!((b.name.as_deref(), b.setup.step.as_str()), (Some("Roof"), "mode"));
        // one bad part refuses the whole update: the good name is not written
        let e = apply(&f, &upd(Some("Garden"), Some("deepsky"), None), false).unwrap_err();
        assert_eq!(e.key, "error.box.mode_not_supported_yet");
        let e = apply(&f, &upd(Some("Garden"), None, Some("name")), false).unwrap_err();
        assert_eq!(e.key, "error.box.setup_step_backward");
        assert_eq!(load(&f).name.as_deref(), Some("Roof"));
        assert_eq!(crate::config::read(&f)["data_dir"], "/x");
        // done sets the time, and stays done
        let b = apply(&f, &upd(None, None, Some("done")), false).unwrap();
        assert!(b.setup.done_at.is_some());
        assert!(apply(&f, &upd(None, None, Some("mode")), false).is_err());
        // an empty update changes nothing
        assert_eq!(apply(&f, &Update::default(), false).unwrap(), b);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_mode_change_is_refused_while_recording_but_the_same_mode_is_not_a_change() {
        let d = dir("rec");
        let f = d.join("cfg.json");
        assert!(apply(&f, &upd(None, Some("solar"), None), true).is_ok(), "the same mode while recording is no change");
        let e = apply(&f, &upd(Some("x"), None, None), true);
        assert!(e.is_ok(), "a rename is allowed while recording");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_status_carries_the_box_and_the_setup_and_a_write_shows_at_once() {
        let d = dir("stamp");
        let f = d.join("cfg.json");
        let mut s = crate::status::Status::default();
        stamp(&mut s, &f, "b_ab12cd34ef");
        let (b, su) = (s.box_info.clone().unwrap(), s.setup.clone().unwrap());
        assert_eq!((b.id.as_str(), b.mode.as_str(), su.step.as_str()), ("b_ab12cd34ef", "solar", "name"));
        apply(&f, &upd(Some("Roof"), None, Some("location")), false).unwrap();
        stamp(&mut s, &f, "b_ab12cd34ef");
        assert_eq!((s.box_info.unwrap().name.as_str(), s.setup.unwrap().step.as_str()), ("Roof", "location"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod route_tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    fn setup(name: &str, seed: Option<&str>) -> (PathBuf, axum::Router) {
        let dir = std::env::temp_dir().join(format!("skyctl-boxroute-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(s) = seed {
            std::fs::write(dir.join("cfg.json"), s).unwrap();
            migrate(&dir.join("cfg.json"));
        }
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        (dir, app)
    }

    async fn call(app: &axum::Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, axum::http::HeaderMap, Value) {
        let mut rq = axum::http::Request::builder().method(method).uri(path);
        let body = match body {
            Some(b) => {
                rq = rq.header("content-type", "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let r = app.clone().oneshot(rq.body(body).unwrap()).await.unwrap();
        let (st, hd) = (r.status(), r.headers().clone());
        let v = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1_000_000).await.unwrap()).unwrap_or(Value::Null);
        (st, hd, v)
    }

    #[tokio::test]
    async fn a_new_box_says_who_it_is_before_anyone_signs_in() {
        let (dir, app) = setup("hello", None);
        let (st, hd, v) = call(&app, "GET", "/api/hello", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(hd["access-control-allow-origin"], "*");
        assert!(v["box_id"].as_str().unwrap().starts_with("b_"));
        assert_eq!((v["mode"].as_str(), v["setup"].as_str(), v["auth"].as_str(), v["api"].as_u64()), (Some("solar"), Some("name"), Some("open"), Some(1)));
        assert!(!v["name"].as_str().unwrap().is_empty() && v["version"].is_string());
        // nothing private: exactly these keys
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 10, "{keys:?}");
        // the fleet is always there (ADR 0093, addendum of 2026-12-31): `fleet` and the scope's id, name and role, nothing else
        assert_eq!(v["fleet"], serde_json::json!(true));
        let mut scope: Vec<&String> = v["scope"].as_object().unwrap().keys().collect();
        scope.sort();
        assert_eq!(scope, ["id", "name", "role"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_name_mode_and_step_are_set_read_back_and_shown_in_the_status() {
        let (dir, app) = setup("put", None);
        let (st, _, v) = call(&app, "PUT", "/api/box", Some(json!({ "name": "  Roof scope ", "mode": "solar", "setup": { "step": "location" } }))).await;
        assert_eq!(st, StatusCode::OK, "{v}");
        assert_eq!((v["name"].as_str(), v["setup"]["step"].as_str()), (Some("Roof scope"), Some("location")));
        assert!(v["setup"]["done_at"].is_null());
        let (_, _, g) = call(&app, "GET", "/api/box", None).await;
        assert_eq!(g, v, "GET answers what PUT answered");
        let (_, _, s) = call(&app, "GET", "/api/status", None).await;
        assert_eq!((s["box"]["name"].as_str(), s["box"]["mode"].as_str(), s["setup"]["step"].as_str()), (Some("Roof scope"), Some("solar"), Some("location")));
        assert_eq!(s["box"]["id"], g["box_id"]);
        let (_, _, h) = call(&app, "GET", "/api/hello", None).await;
        assert_eq!((h["name"].as_str(), h["setup"].as_str()), (Some("Roof scope"), Some("location")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn refusals_carry_their_key_and_write_nothing() {
        let (dir, app) = setup("refuse", None);
        let (st, _, v) = call(&app, "PUT", "/api/box", Some(json!({ "name": "Garden", "mode": "deepsky" }))).await;
        assert_eq!((st, v["key"].as_str()), (StatusCode::BAD_REQUEST, Some("error.box.mode_not_supported_yet")));
        assert_eq!(v["error"], "this mode is not available yet");
        let (st, _, v) = call(&app, "PUT", "/api/box", Some(json!({ "name": "a\nb" }))).await;
        assert_eq!((st, v["key"].as_str()), (StatusCode::BAD_REQUEST, Some("error.box.name_characters")));
        let (_, _, v) = call(&app, "PUT", "/api/box", Some(json!({ "name": "x".repeat(41) }))).await;
        assert_eq!((v["key"].as_str(), v["params"]["max"].as_str()), (Some("error.box.name_too_long"), Some("40")));
        let (st, _, v) = call(&app, "PUT", "/api/box", Some(json!({ "setup": { "step": "password" } }))).await;
        assert_eq!((st, v["key"].as_str()), (StatusCode::BAD_REQUEST, Some("error.box.setup_step_reserved")));
        let (st, _, _) = call(&app, "PUT", "/api/box", Some(json!({ "nonsense": 1 }))).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "an unknown field is refused, not ignored");
        let (_, _, g) = call(&app, "GET", "/api/box", None).await;
        assert_eq!(g["setup"]["step"], "name");
        assert!(!crate::config::read(&dir.join("cfg.json")).contains_key(KEY), "nothing was written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn an_existing_box_is_done_from_its_first_status() {
        let (dir, app) = setup("existing", Some(r#"{"data_dir":"/media/x/data","profile":"moon"}"#));
        let (_, _, s) = call(&app, "GET", "/api/status", None).await;
        assert_eq!(s["setup"]["step"], "done");
        let (_, _, h) = call(&app, "GET", "/api/hello", None).await;
        assert_eq!(h["setup"], "done");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_key_this_module_refuses_with_is_in_the_catalog() {
        let src = include_str!("boxinfo.rs");
        let mut n = 0;
        for l in src.lines() {
            let mut rest = l;
            while let Some(i) = rest.find("\"error.box.") {
                let after = &rest[i + 1..];
                let key = &after[..after.find('"').unwrap()];
                if key != "error.box." {
                    assert_ne!(crate::msg::render(key, &[("max", "40".into()), ("mode", "x".into()), ("step", "x".into())]), key, "{key} is not in data/messages.en.json");
                    n += 1;
                }
                rest = &after[key.len() + 1..];
            }
        }
        assert!(n >= 10, "{n}");
    }
}
