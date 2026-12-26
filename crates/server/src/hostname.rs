//! The box's network host name (ADR 0063, P6.S1.8): a unique default, offered, never imposed.
//!
//! Every Pi image ships with the same host name, so two boxes (or a box and any other Pi) answer to the same `.local` name. The person may
//! accept `skyctl-<4 characters of the box id>` as the network name too. The rename goes through `org.freedesktop.hostname1` (systemd-hostnamed)
//! on the system bus; the package ships a polkit rule that lets the service account do `set-static-hostname` and `set-hostname` and nothing else.
//! A host name the person chose is NEVER renamed by the app: only a stock default (`STOCK_NAMES`) or a name another host on the network
//! already holds (avahi answers with `-2` after a conflict) is offered, and the rename is refused for anything else.
//!
//! Not yet run on a real Pi.

/// Host names that images ship with: the person did not choose these.
pub const STOCK_NAMES: [&str; 9] = ["raspberrypi", "raspberry", "debian", "ubuntu", "localhost", "orangepi", "armbian", "rpi", "pi"];

/// A host name as a DNS label: lower case letters, digits and hyphens, 1 to 63 characters, no hyphen at either end.
pub fn valid(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The unique default: `skyctl-` and the first 4 letters or digits of the box id after its `b_` prefix.
pub fn default_for(box_id: &str) -> String {
    let tail = box_id.strip_prefix("b_").unwrap_or(box_id);
    let short: String = tail.chars().filter(|c| c.is_ascii_alphanumeric()).take(4).collect::<String>().to_ascii_lowercase();
    if short.is_empty() { "skyctl".to_string() } else { format!("skyctl-{short}") }
}

/// Is it a name the person did not choose?
pub fn is_stock(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    STOCK_NAMES.contains(&n.as_str())
}

/// Whether the rename may be offered (and done): the current name is a stock default, or the name avahi holds is not the host name's own
/// (another host on the network answered to it first, and avahi added `-2`).
pub fn may_offer(current: &str, mdns_held: Option<&str>) -> bool {
    if is_stock(current) {
        return true;
    }
    match mdns_held {
        Some(held) => held.trim_end_matches('.').to_ascii_lowercase() != format!("{}.local", current.to_ascii_lowercase()),
        None => false,
    }
}

/// Whether Settings, Box can rename this computer now (what the Remote access page's advice depends on, #734): the same rule as the rename itself.
pub fn offered_now() -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        return false; // renamed in Windows or macOS itself (`unsupported.rs`)
    }
    match crate::boxinfo::hostname() {
        Some(h) => may_offer(&h, crate::announce::mdns_name().as_deref()),
        None => false,
    }
}

/// The host name, as systemd-hostnamed has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    pub static_name: String,
    pub transient: String,
}

impl Names {
    /// The name that counts: the static one, or the transient one when none is written.
    pub fn current(&self) -> &str {
        if self.static_name.is_empty() { &self.transient } else { &self.static_name }
    }
}

/// systemd-hostnamed, as the rename needs it.
pub trait Backend {
    fn get(&self) -> Result<Names, String>;
    /// Sets the static name (`/etc/hostname`) and the transient one (the running system's).
    fn set(&self, name: &str) -> Result<(), String>;
}

/// Why a rename did not happen.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Invalid,
    /// The person chose the current name: not ours to change.
    NotOurs,
    Failed(String),
}

/// Renames the host to `wanted` when that is allowed; the name now held when it already is `wanted`.
pub fn rename(b: &dyn Backend, wanted: &str, mdns_held: Option<&str>) -> Result<String, Refused> {
    if !valid(wanted) {
        return Err(Refused::Invalid);
    }
    let names = b.get().map_err(Refused::Failed)?;
    if names.current() == wanted {
        return Ok(wanted.to_string());
    }
    if !may_offer(names.current(), mdns_held) {
        return Err(Refused::NotOurs);
    }
    b.set(wanted).map_err(Refused::Failed)?;
    Ok(wanted.to_string())
}

// ---- systemd-hostnamed over D-Bus -----------------------------------------------------------------------------------------------------

/// The real thing.
pub struct Hostname1;

fn proxy(c: &zbus::blocking::Connection) -> Result<zbus::blocking::Proxy<'_>, String> {
    zbus::blocking::Proxy::new(c, "org.freedesktop.hostname1", "/org/freedesktop/hostname1", "org.freedesktop.hostname1").map_err(|e| e.to_string())
}

impl Backend for Hostname1 {
    fn get(&self) -> Result<Names, String> {
        let c = zbus::blocking::Connection::system().map_err(|e| e.to_string())?;
        let p = proxy(&c)?;
        let static_name: String = p.get_property("StaticHostname").map_err(|e| e.to_string())?;
        let transient: String = p.get_property("Hostname").map_err(|e| e.to_string())?;
        Ok(Names { static_name, transient })
    }

    fn set(&self, name: &str) -> Result<(), String> {
        let c = zbus::blocking::Connection::system().map_err(|e| e.to_string())?;
        let p = proxy(&c)?;
        // interactive = false: without the polkit rule the call is refused at once instead of waiting for a person
        p.call::<_, _, ()>("SetStaticHostname", &(name, false)).map_err(|e| format!("SetStaticHostname: {e}"))?;
        p.call::<_, _, ()>("SetHostname", &(name, false)).map_err(|e| format!("SetHostname: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        names: RefCell<Names>,
        fail: bool,
    }
    impl Fake {
        fn host(n: &str) -> Fake {
            Fake { names: RefCell::new(Names { static_name: n.into(), transient: n.into() }), fail: false }
        }
    }
    impl Backend for Fake {
        fn get(&self) -> Result<Names, String> {
            Ok(self.names.borrow().clone())
        }
        fn set(&self, name: &str) -> Result<(), String> {
            if self.fail {
                return Err("Access denied".into());
            }
            *self.names.borrow_mut() = Names { static_name: name.into(), transient: name.into() };
            Ok(())
        }
    }

    #[test]
    fn a_host_name_is_a_dns_label() {
        for ok in ["a", "skyctl-1a2b", "garden-scope", "a1", &"a".repeat(63)] {
            assert!(valid(ok), "{ok}");
        }
        for bad in ["", "-a", "a-", "Garden", "a b", "a_b", "é", "a.b", &"a".repeat(64)] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn the_default_is_skyctl_and_four_characters_of_the_id() {
        assert_eq!(default_for("b_1A2b3c4d5e"), "skyctl-1a2b");
        assert_eq!(default_for("b_"), "skyctl");
        assert!(valid(&default_for("b_9f8e7d6c")));
    }

    #[test]
    fn only_a_stock_name_or_a_conflict_is_offered() {
        assert!(may_offer("raspberrypi", None));
        assert!(may_offer("Debian", None));
        assert!(!may_offer("astropi", None), "a name the person chose is theirs");
        assert!(!may_offer("astropi", Some("astropi.local")));
        assert!(may_offer("astropi", Some("astropi-2.local")), "avahi had to rename the machine: another host holds the name");
    }

    #[test]
    fn a_stock_name_is_renamed_and_a_chosen_one_is_not() {
        let f = Fake::host("raspberrypi");
        assert_eq!(rename(&f, "skyctl-1a2b", None), Ok("skyctl-1a2b".into()));
        assert_eq!(f.names.borrow().static_name, "skyctl-1a2b");
        // already that name: nothing to do, and no check of whose it is
        assert_eq!(rename(&f, "skyctl-1a2b", None), Ok("skyctl-1a2b".into()));
        // now it is a name nobody chose for us? it is not stock: refused
        assert_eq!(rename(&f, "other", None), Err(Refused::NotOurs));
        let mine = Fake::host("astropi");
        assert_eq!(rename(&mine, "skyctl-1a2b", Some("astropi.local")), Err(Refused::NotOurs));
        assert_eq!(mine.names.borrow().static_name, "astropi", "nothing was written");
    }

    #[test]
    fn a_bad_name_or_a_refusing_system_is_reported() {
        let f = Fake::host("raspberrypi");
        assert_eq!(rename(&f, "Bad Name", None), Err(Refused::Invalid));
        let denied = Fake { names: RefCell::new(Names { static_name: "raspberrypi".into(), transient: "raspberrypi".into() }), fail: true };
        assert_eq!(rename(&denied, "skyctl-1a2b", None), Err(Refused::Failed("Access denied".into())));
    }
}

// ---- PUT /api/box/hostname ----------------------------------------------------------------------------------------------------------

use crate::api::{error_body, AppState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
pub struct RenameBody {
    /// The new host name; left out, the unique default (`skyctl-` and 4 characters of the box id).
    hostname: Option<String>,
}

/// Renames the box on the network (`{hostname?}`, a DNS label): only with the person's tap, never during a recording, and never a name the
/// person chose (only a stock default or a conflict is renamed). Answer `{hostname, mdns_name}`; the page reloads at the new name.
pub async fn put(State(st): State<AppState>, Json(b): Json<RenameBody>) -> Response {
    let box_id = crate::config::read(st.storage.config_file()).get("box_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let wanted = b.hostname.map(|h| h.trim().to_ascii_lowercase()).unwrap_or_else(|| default_for(&box_id));
    let bad = |status: StatusCode, text: String| (status, Json(error_body(&text))).into_response();
    if !valid(&wanted) {
        return bad(StatusCode::BAD_REQUEST, crate::msg::keyed("error.hostname_is_a_dns_label", &[]));
    }
    if st.engine.status.borrow().capture.state != "idle" {
        return bad(StatusCode::CONFLICT, crate::msg::keyed("error.a_recording_is_running", &[]));
    }
    let held = crate::announce::mdns_name();
    let w = wanted.clone();
    let done = tokio::task::spawn_blocking(move || rename(&Hostname1, &w, held.as_deref())).await.unwrap_or_else(|e| Err(Refused::Failed(e.to_string())));
    match done {
        Ok(h) => {
            // avahi follows the host name by itself; the announcer publishes again so the page reads the name it holds
            crate::announce::update_with(|i| i.hostname = h.clone());
            log::info!("the host name is now {h}");
            Json(json!({ "hostname": h, "mdns_name": format!("{h}.local") })).into_response()
        }
        Err(Refused::Invalid) => bad(StatusCode::BAD_REQUEST, crate::msg::keyed("error.hostname_is_a_dns_label", &[])),
        Err(Refused::NotOurs) => bad(StatusCode::CONFLICT, crate::msg::keyed("error.hostname_was_chosen_by_you", &[])),
        Err(Refused::Failed(e)) => bad(StatusCode::INTERNAL_SERVER_ERROR, crate::msg::keyed("error.hostname_not_changed", &[("e", e)])),
    }
}

#[cfg(test)]
mod api_tests {
    use axum::body::Body;
    use tower::ServiceExt;

    #[tokio::test]
    async fn a_bad_name_is_a_400_with_a_key_before_anything_is_touched() {
        let dir = std::env::temp_dir().join(format!("rf-hostname-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(crate::api::AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        let r = app.oneshot(axum::http::Request::put("/api/box/hostname").header("content-type", "application/json").body(Body::from(r#"{"hostname":"Not A Name"}"#)).unwrap()).await.unwrap();
        assert_eq!(r.status(), 400);
        let v: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 100_000).await.unwrap()).unwrap();
        assert_eq!(v["key"], "error.hostname_is_a_dns_label");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
