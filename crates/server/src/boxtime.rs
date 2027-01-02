//! The box's time zone and clock, set from the phone (setup track, slice 1, S1.3; ADR 0060).
//!
//! A box on a mini PC or a Pi that has never been told its zone shows file and folder names in the wrong local time (ADR 0031), and one with
//! no clock battery and no network starts at a wrong date. The wizard offers the phone's zone and, only when the box is not synchronised,
//! the phone's time. Both go to `org.freedesktop.timedate1` (systemd's timedated) over the system D-Bus, behind the [`Timedate`] trait so
//! the rules are tested with a fake. The service user needs polkit's `org.freedesktop.timedate1.set-timezone`, `.set-time` and `.set-ntp` (the package writes them: `50-skyctl-time.rules`)
//! (see `docs/reference/api.md`, "Time zone and clock"); without them the answer is a 403 with the reason.
//!
//! Rules: a zone changes only when the system lists it and no recording runs (names are local); the clock is set only when the system says
//! it is NOT synchronised, and never while a recording, a sequence, the tracker or the guider runs (the Sun model reads the clock).
//! Not yet run against a real timedated.

use crate::api::{error_body, AppState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

/// What the box needs from systemd's timedated. The real one talks D-Bus; tests use a fake.
pub trait Timedate: Send + Sync {
    /// The zone names the system lists (`ListTimezones`).
    fn timezones(&self) -> Result<Vec<String>, String>;
    /// Whether the clock is synchronised to a time server (`NTPSynchronized`).
    fn ntp_synchronized(&self) -> Result<bool, String>;
    fn set_timezone(&self, tz: &str) -> Result<(), String>;
    /// Sets the clock to this many microseconds since the epoch (`SetTime`, absolute).
    fn set_time_usec(&self, usec: i64) -> Result<(), String>;
    /// Whether automatic time synchronisation is switched on (the `NTP` property: the user's switch, not whether a server answered).
    fn ntp_enabled(&self) -> Result<bool, String>;
    /// Switches automatic time synchronisation on or off (`SetNTP`, not interactive).
    fn set_ntp(&self, on: bool) -> Result<(), String>;
}

/// The real timedated, over the system bus.
pub struct Timedated;

const DEST: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";

fn proxy() -> Result<zbus::blocking::Proxy<'static>, String> {
    let conn = zbus::blocking::Connection::system().map_err(|e| format!("no system bus: {e}"))?;
    zbus::blocking::Proxy::new(&conn, DEST, PATH, DEST).map_err(|e| format!("timedated: {e}"))
}

impl Timedate for Timedated {
    fn timezones(&self) -> Result<Vec<String>, String> {
        proxy()?.call("ListTimezones", &()).map_err(|e| e.to_string())
    }
    fn ntp_synchronized(&self) -> Result<bool, String> {
        proxy()?.get_property("NTPSynchronized").map_err(|e| e.to_string())
    }
    fn set_timezone(&self, tz: &str) -> Result<(), String> {
        proxy()?.call::<_, _, ()>("SetTimezone", &(tz, false)).map_err(|e| e.to_string())
    }
    fn set_time_usec(&self, usec: i64) -> Result<(), String> {
        proxy()?.call::<_, _, ()>("SetTime", &(usec, false, false)).map_err(|e| e.to_string())
    }
    fn ntp_enabled(&self) -> Result<bool, String> {
        proxy()?.get_property::<bool>("NTP").map_err(|e| e.to_string())
    }
    fn set_ntp(&self, on: bool) -> Result<(), String> {
        proxy()?.call::<_, _, ()>("SetNTP", &(on, false)).map_err(|e| e.to_string())
    }
}

/// What is running that forbids a change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Busy {
    /// A recording, a sequence or flats (the capture is not idle).
    pub recording: bool,
    /// The tracker or the guider runs.
    pub tracking_or_guiding: bool,
}

impl Busy {
    pub fn from_status(s: &crate::status::Status) -> Busy {
        Busy {
            recording: s.capture.state != "idle" || s.capture.plan.is_some(),
            tracking_or_guiding: s.tracking.is_some() || s.guiding.state != "off",
        }
    }
}

/// A refusal: the HTTP status, the catalog key and its parameters.
#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
}

fn refuse(status: u16, key: &'static str) -> Refusal {
    Refusal { status, key, params: vec![] }
}

/// A device error from timedated: a polkit denial is a 403 (the packaging rule is missing), the rest a 502.
/// The raw D-Bus text goes to the log only: it is English jargon of systemd's, not something to show a person.
fn bus_error(e: String) -> Refusal {
    let denied = e.contains("AccessDenied") || e.to_lowercase().contains("not authorized");
    log::warn!("the system's time service refused or did not answer (denied: {denied}): {e}");
    Refusal {
        status: if denied { 403 } else { 502 },
        key: if denied { "error.box.time_denied" } else { "error.box.time_unavailable" },
        params: vec![],
    }
}

/// A zone name's shape: what an IANA name can contain, so nothing odd reaches the bus before the list is consulted.
fn plausible_zone(tz: &str) -> bool {
    !tz.is_empty() && tz.len() <= 64 && !tz.contains("..") && tz.chars().all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c))
}

/// `PUT /api/box/timezone {tz}`: the zone must be one the system lists, and no recording may run.
pub fn set_timezone(td: &dyn Timedate, busy: Busy, tz: &str) -> Result<String, Refusal> {
    let unknown = || Refusal { status: 400, key: "error.box.timezone_unknown", params: vec![("tz", tz.chars().take(64).collect())] };
    if !plausible_zone(tz) {
        return Err(unknown());
    }
    if busy.recording {
        return Err(refuse(409, "error.box.timezone_while_recording"));
    }
    if !td.timezones().map_err(bus_error)?.iter().any(|z| z == tz) {
        return Err(unknown());
    }
    td.set_timezone(tz).map_err(bus_error)?;
    Ok(tz.to_string())
}

/// The earliest and latest moment a phone's clock may claim: 2024-01-01 and 2100-01-01 UTC. A phone with a wrong date is not a better clock.
const MIN_UNIX_MS: i64 = 1_704_067_200_000;
const MAX_UNIX_MS: i64 = 4_102_444_800_000;

/// `PUT /api/box/clock {unix_ms}`: only when the system is not synchronised, and nothing may be running.
pub fn set_clock(td: &dyn Timedate, busy: Busy, unix_ms: i64) -> Result<i64, Refusal> {
    if !(MIN_UNIX_MS..MAX_UNIX_MS).contains(&unix_ms) {
        return Err(refuse(400, "error.box.clock_invalid"));
    }
    if busy.recording || busy.tracking_or_guiding {
        return Err(refuse(409, "error.box.clock_busy"));
    }
    if td.ntp_synchronized().map_err(bus_error)? {
        return Err(refuse(409, "error.box.clock_synchronised"));
    }
    // timedated refuses SetTime while automatic synchronisation is on, and a box with no network has it on with no server to reach. So: switch it
    // off, set the time, switch it on again (it then syncs by itself once a network is there), and switch it on again even when SetTime failed.
    // A box that had it off keeps it off: that was the person's choice.
    let was_on = td.ntp_enabled().map_err(bus_error)?;
    if was_on {
        td.set_ntp(false).map_err(bus_error)?;
    }
    let set = td.set_time_usec(unix_ms.saturating_mul(1000));
    if was_on {
        if let Err(e) = td.set_ntp(true) {
            log::error!("automatic time synchronisation could not be switched on again: {e}");
            // the time is set but the box would never sync: say so rather than leave it quietly off
            return Err(match set {
                Err(first) => bus_error(first),
                Ok(()) => refuse(502, "error.box.clock_ntp_not_restored"),
            });
        }
    }
    set.map_err(bus_error)?;
    Ok(unix_ms)
}

fn timedate() -> Arc<dyn Timedate> {
    #[cfg(test)]
    if let Some(t) = TEST_TD.lock().unwrap().clone() {
        return t;
    }
    Arc::new(Timedated)
}

#[cfg(test)]
static TEST_TD: std::sync::Mutex<Option<Arc<dyn Timedate>>> = std::sync::Mutex::new(None);

fn refusal_response(r: Refusal) -> Response {
    let text = crate::msg::keyed(r.key, &r.params.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>());
    (StatusCode::from_u16(r.status).unwrap_or(StatusCode::BAD_REQUEST), Json(error_body(&text))).into_response()
}

fn bad_body(e: axum::extract::rejection::JsonRejection) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": e.body_text() }))).into_response()
}

#[derive(Deserialize)]
pub struct TimezoneBody {
    tz: String,
}

#[derive(Deserialize)]
pub struct ClockBody {
    unix_ms: i64,
}

type Body<T> = Result<Json<T>, axum::extract::rejection::JsonRejection>;

/// `PUT /api/box/timezone`. Answers `{tz}`; `status.server_tz` follows within a minute (its name is cached).
pub async fn put_timezone(State(st): State<AppState>, body: Body<TimezoneBody>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let busy = Busy::from_status(&st.engine.status_now());
    match tokio::task::spawn_blocking(move || set_timezone(&*timedate(), busy, &b.tz)).await {
        Ok(Ok(tz)) => Json(json!({ "tz": tz })).into_response(),
        Ok(Err(r)) => refusal_response(r),
        Err(e) => refusal_response(bus_error(e.to_string())),
    }
}

/// `PUT /api/box/clock`.
pub async fn put_clock(State(st): State<AppState>, body: Body<ClockBody>) -> Response {
    let Json(b) = match body {
        Ok(j) => j,
        Err(e) => return bad_body(e),
    };
    let busy = Busy::from_status(&st.engine.status_now());
    match tokio::task::spawn_blocking(move || set_clock(&*timedate(), busy, b.unix_ms)).await {
        Ok(Ok(ms)) => Json(json!({ "unix_ms": ms })).into_response(),
        Ok(Err(r)) => refusal_response(r),
        Err(e) => refusal_response(bus_error(e.to_string())),
    }
}

/// `GET /api/box/time`: the zone, the clock and whether it is synchronised, read now (`status.server_tz` and `status.clock` carry the same at their own pace).
pub async fn get_time(State(st): State<AppState>) -> Response {
    // Windows and macOS have no timedated: the status's own reading is all there is
    let live = if st.opts.desktop().is_some() { None } else { tokio::task::spawn_blocking(|| timedate().ntp_synchronized().ok()).await.ok().flatten() };
    let ntp = live.or(st.engine.status_now().clock.ntp_synchronized);
    let tz = crate::servertz::current();
    Json(json!({
        "tz": tz.as_ref().map(|t| t.name.clone()),
        "utc_offset_s": tz.as_ref().map(|t| t.utc_offset_s),
        "unix_ms": chrono::Utc::now().timestamp_millis(),
        "ntp_synchronized": ntp,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body as AxBody;
    use std::sync::Mutex;
    use tower::ServiceExt;

    #[derive(Default)]
    struct Fake {
        ntp: bool,
        fail: Option<String>,
        zone: Mutex<Option<String>>,
        time: Mutex<Option<i64>>,
        /// What the fake's NTP switch is now (starts on), and every change made to it, in order.
        ntp_on: Mutex<bool>,
        ntp_calls: Mutex<Vec<String>>,
        /// `SetTime` fails the way timedated does while automatic sync is on.
        refuse_time_while_ntp: bool,
        /// `SetNTP(true)` fails.
        fail_ntp_on: bool,
    }
    impl Timedate for Fake {
        fn timezones(&self) -> Result<Vec<String>, String> {
            Ok(vec!["Europe/Paris".into(), "America/Argentina/Buenos_Aires".into(), "UTC".into()])
        }
        fn ntp_synchronized(&self) -> Result<bool, String> {
            Ok(self.ntp)
        }
        fn set_timezone(&self, tz: &str) -> Result<(), String> {
            if let Some(e) = &self.fail {
                return Err(e.clone());
            }
            *self.zone.lock().unwrap() = Some(tz.into());
            Ok(())
        }
        fn set_time_usec(&self, usec: i64) -> Result<(), String> {
            if let Some(e) = &self.fail {
                return Err(e.clone());
            }
            if self.refuse_time_while_ntp && *self.ntp_on.lock().unwrap() {
                self.ntp_calls.lock().unwrap().push("set_time_refused".into());
                return Err("org.freedesktop.timedate1.AutomaticTimeSyncEnabled: Automatic time synchronization is enabled".into());
            }
            self.ntp_calls.lock().unwrap().push("set_time".into());
            *self.time.lock().unwrap() = Some(usec);
            Ok(())
        }
        fn ntp_enabled(&self) -> Result<bool, String> {
            Ok(*self.ntp_on.lock().unwrap())
        }
        fn set_ntp(&self, on: bool) -> Result<(), String> {
            if on && self.fail_ntp_on {
                return Err("SetNTP refused".into());
            }
            self.ntp_calls.lock().unwrap().push(format!("ntp_{on}"));
            *self.ntp_on.lock().unwrap() = on;
            Ok(())
        }
    }

    const IDLE: Busy = Busy { recording: false, tracking_or_guiding: false };
    const NOW_MS: i64 = 1_800_000_000_000;

    #[test]
    fn a_listed_zone_is_set_and_an_unlisted_or_odd_one_is_refused_before_the_bus() {
        let f = Fake::default();
        assert_eq!(set_timezone(&f, IDLE, "Europe/Paris").unwrap(), "Europe/Paris");
        assert_eq!(f.zone.lock().unwrap().as_deref(), Some("Europe/Paris"));
        for bad in ["Mars/Olympus", "../etc/passwd", "", "Europe/Paris; rm", "Europe Paris"] {
            let e = set_timezone(&f, IDLE, bad).unwrap_err();
            assert_eq!((e.status, e.key), (400, "error.box.timezone_unknown"), "{bad}");
        }
        assert_eq!(f.zone.lock().unwrap().as_deref(), Some("Europe/Paris"), "a refused zone changes nothing");
    }

    #[test]
    fn the_zone_does_not_change_while_a_recording_runs() {
        let f = Fake::default();
        let e = set_timezone(&f, Busy { recording: true, tracking_or_guiding: false }, "UTC").unwrap_err();
        assert_eq!((e.status, e.key), (409, "error.box.timezone_while_recording"));
        assert!(f.zone.lock().unwrap().is_none());
        // tracking alone does not forbid a zone change: only names (recordings) depend on it
        assert!(set_timezone(&f, Busy { recording: false, tracking_or_guiding: true }, "UTC").is_ok());
    }

    #[test]
    fn the_clock_is_set_only_when_the_box_is_not_synchronised() {
        let f = Fake::default();
        assert_eq!(set_clock(&f, IDLE, NOW_MS).unwrap(), NOW_MS);
        assert_eq!(*f.time.lock().unwrap(), Some(NOW_MS * 1000));
        let s = Fake { ntp: true, ..Default::default() };
        let e = set_clock(&s, IDLE, NOW_MS).unwrap_err();
        assert_eq!((e.status, e.key), (409, "error.box.clock_synchronised"));
        assert!(s.time.lock().unwrap().is_none());
    }

    fn fake_with_ntp_on() -> Fake {
        Fake { ntp_on: Mutex::new(true), refuse_time_while_ntp: true, ..Default::default() }
    }

    #[test]
    fn the_clock_is_set_with_automatic_sync_off_and_sync_is_switched_on_again() {
        let f = fake_with_ntp_on();
        assert_eq!(set_clock(&f, IDLE, NOW_MS).unwrap(), NOW_MS);
        assert_eq!(*f.ntp_calls.lock().unwrap(), ["ntp_false", "set_time", "ntp_true"]);
        assert_eq!(*f.time.lock().unwrap(), Some(NOW_MS * 1000));
        assert!(*f.ntp_on.lock().unwrap(), "sync is never left off");
    }

    #[test]
    fn sync_is_switched_on_again_even_when_setting_the_time_fails() {
        let f = Fake { fail: Some("no system bus".into()), ntp_on: Mutex::new(true), ..Default::default() };
        // `fail` also fails SetTime only (the switch itself answers), so the sequence reaches the restore
        let e = set_clock(&f, IDLE, NOW_MS).unwrap_err();
        assert_eq!(e.key, "error.box.time_unavailable");
        assert!(e.params.is_empty(), "the raw text never reaches the person");
        assert_eq!(*f.ntp_calls.lock().unwrap(), ["ntp_false", "ntp_true"]);
        assert!(*f.ntp_on.lock().unwrap());
    }

    #[test]
    fn a_box_that_had_sync_off_keeps_it_off_and_a_failed_restore_is_said() {
        let off = Fake::default();
        set_clock(&off, IDLE, NOW_MS).unwrap();
        assert_eq!(*off.ntp_calls.lock().unwrap(), ["set_time"], "the person's own choice is not touched");
        let stuck = Fake { fail_ntp_on: true, ..fake_with_ntp_on() };
        let e = set_clock(&stuck, IDLE, NOW_MS).unwrap_err();
        assert_eq!((e.status, e.key), (502, "error.box.clock_ntp_not_restored"));
        assert_eq!(*stuck.time.lock().unwrap(), Some(NOW_MS * 1000), "the time was set");
    }

    #[test]
    fn the_clock_is_never_set_while_anything_runs() {
        let f = Fake::default();
        for busy in [Busy { recording: true, tracking_or_guiding: false }, Busy { recording: false, tracking_or_guiding: true }] {
            let e = set_clock(&f, busy, NOW_MS).unwrap_err();
            assert_eq!((e.status, e.key), (409, "error.box.clock_busy"));
        }
        assert!(f.time.lock().unwrap().is_none());
    }

    #[test]
    fn an_absurd_time_is_refused() {
        let f = Fake::default();
        for ms in [0, -1, MIN_UNIX_MS - 1, MAX_UNIX_MS, i64::MAX] {
            assert_eq!(set_clock(&f, IDLE, ms).unwrap_err().key, "error.box.clock_invalid", "{ms}");
        }
    }

    #[test]
    fn a_polkit_denial_is_a_403_and_any_other_bus_trouble_a_502() {
        let denied = Fake { fail: Some("org.freedesktop.DBus.Error.AccessDenied: Not authorized".into()), ..Default::default() };
        assert_eq!(set_timezone(&denied, IDLE, "UTC").unwrap_err().status, 403);
        assert_eq!(set_clock(&denied, IDLE, NOW_MS).unwrap_err().key, "error.box.time_denied");
        let gone = Fake { fail: Some("no system bus".into()), ..Default::default() };
        let e = set_clock(&gone, IDLE, NOW_MS).unwrap_err();
        assert_eq!((e.status, e.key), (502, "error.box.time_unavailable"));
    }

    #[test]
    fn busy_reads_the_status() {
        let mut s = crate::status::Status::default();
        assert_eq!(Busy::from_status(&s), IDLE);
        s.capture.state = "sequence";
        assert!(Busy::from_status(&s).recording);
        s.capture.state = "idle";
        s.guiding.state = "guiding";
        assert!(Busy::from_status(&s).tracking_or_guiding);
    }

    #[test]
    fn every_refusal_key_is_in_the_catalog() {
        let cat = include_str!("../data/messages.en.json");
        for k in [
            "error.box.timezone_unknown",
            "error.box.timezone_while_recording",
            "error.box.clock_invalid",
            "error.box.clock_busy",
            "error.box.clock_synchronised",
            "error.box.time_denied",
            "error.box.time_unavailable",
            "error.box.clock_ntp_not_restored",
        ] {
            assert!(cat.contains(&format!("\"{k}\"")), "{k}");
        }
    }

    /// Through the router, with the fake behind the routes (the only test that sets the global fake).
    #[tokio::test]
    async fn the_routes_answer_with_the_key_and_the_set_values() {
        let dir = std::env::temp_dir().join(format!("sk-boxtime-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        let fake = Arc::new(Fake::default());
        *TEST_TD.lock().unwrap() = Some(fake.clone());
        let put = |path: &str, body: serde_json::Value| {
            let app = app.clone();
            let rq = axum::http::Request::put(path.to_string()).header("content-type", "application/json").body(AxBody::from(body.to_string())).unwrap();
            async move {
                let r = app.oneshot(rq).await.unwrap();
                let st = r.status();
                (st, serde_json::from_slice::<serde_json::Value>(&axum::body::to_bytes(r.into_body(), 100_000).await.unwrap()).unwrap_or_default())
            }
        };
        let (st, v) = put("/api/box/timezone", json!({ "tz": "Europe/Paris" })).await;
        assert_eq!((st, v["tz"].as_str()), (StatusCode::OK, Some("Europe/Paris")));
        let (st, v) = put("/api/box/timezone", json!({ "tz": "Nowhere/Land" })).await;
        assert_eq!((st, v["key"].as_str()), (StatusCode::BAD_REQUEST, Some("error.box.timezone_unknown")));
        let (st, v) = put("/api/box/clock", json!({ "unix_ms": NOW_MS })).await;
        assert_eq!((st, v["unix_ms"].as_i64()), (StatusCode::OK, Some(NOW_MS)));
        let (st, _) = put("/api/box/clock", json!({ "when": 1 })).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        *TEST_TD.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
