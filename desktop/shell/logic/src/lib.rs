//! What the shell reads from the server's answers, and the one judgement it makes: may the server be stopped now?
//!
//! It fails closed: an answer that cannot be read is "busy". Every status field read here is checked against
//! `docs/reference/openapi.json` by a test, so that a renamed field cannot silently turn "busy" into "idle".

use serde_json::Value;

pub mod updates;

/// Why the server is to be stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The person chose Quit: a recording, a write, a run, a flip and anything that moves the mount by itself refuse it.
    Quit,
    /// An update would be installed: the same, and also not while tracking or guiding.
    Update,
}

/// The top-level `Status` fields this module reads.
pub const STATUS_FIELDS: &[&str] = &[
    "engine_stalled_s", "capture", "after_burst", "flip", "flip_ask", "flip_help", "auto_flip", "goto", "plan_run", "filter_plan", "hand_run",
    "recentre", "star_focus", "live_stack", "polar", "tracking", "guiding", "guide",
];

fn text<'a>(s: &'a Value, path: &str) -> Option<&'a str> {
    s.pointer(path).and_then(Value::as_str)
}

fn present(s: &Value, key: &str) -> bool {
    s.get(key).is_some_and(|v| !v.is_null())
}

/// Why not now: a short code (the web page and the server translate it) and the words in English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy {
    pub code: &'static str,
    pub text: &'static str,
}

const fn b(code: &'static str, text: &'static str) -> Option<Busy> {
    Some(Busy { code, text })
}

/// `None` when the server is idle enough for `why`; otherwise the reason, as a code and in words for the person. The server reads the same list for its
/// own Updates page (ADR 0098, decision 3): one judgement for the shell and for the box.
pub fn busy_why(status: &Value, why: Stop) -> Option<Busy> {
    let Some(capture) = text(status, "/capture/state") else { return b("unreadable", "SkyCtl's state cannot be read") };
    if present(status, "engine_stalled_s") {
        return b("stalled", "SkyCtl is not answering (a device call has not returned)");
    }
    let number = |p: &str| status.pointer(p).and_then(Value::as_f64).unwrap_or(0.0);
    let flag = |p: &str| status.pointer(p).and_then(Value::as_bool).unwrap_or(false);
    if capture != "idle" {
        return b("recording", "a recording or calibration is running");
    }
    if number("/capture/buffer_queued") > 0.0 {
        return b("writing", "a recording is still being written to the drive");
    }
    if flag("/capture/paused") || present(&status["capture"], "resume_pending") {
        return b("paused", "a recording is paused or about to start again");
    }
    if number("/after_burst/stacking") > 0.0 {
        return b("stacking", "stacking is running");
    }
    let run_over = |st: &str| matches!(st, "done" | "ended" | "stopped" | "failed");
    if text(status, "/plan_run/state").is_some_and(|st| !run_over(st))
        || text(status, "/filter_plan/phase") == Some("running")
        || text(status, "/hand_run/state") == Some("running")
    {
        return b("run", "a run is in progress");
    }
    if present(status, "flip") || present(status, "flip_ask") || present(status, "flip_help") || text(status, "/auto_flip/stage") == Some("flipping") || flag("/auto_flip/resume_pending") {
        return b("flip", "a meridian flip is in progress");
    }
    if present(status, "goto") {
        return b("goto", "the mount is moving (Go to)");
    }
    if text(status, "/recentre/phase") == Some("running") || text(status, "/star_focus/phase") == Some("running") {
        return b("sweep", "a centring or focusing sweep is running");
    }
    if text(status, "/live_stack/state") == Some("running") {
        return b("live_stack", "a live stack is running");
    }
    if text(status, "/polar/state").is_some_and(|st| !matches!(st, "done" | "stopped" | "failed")) {
        return b("polar", "polar alignment is running");
    }
    if why == Stop::Update {
        if present(status, "tracking") || text(status, "/guiding/state").is_some_and(|st| st != "off") {
            return b("tracking", "tracking or guiding is on");
        }
        if text(status, "/guide/state").is_some_and(|st| st != "idle") {
            return b("star_guider", "the star guider is on");
        }
    }
    None
}

/// `None` when the server is idle enough for `why`; otherwise the reason, in words for the person.
pub fn busy(status: &Value, why: Stop) -> Option<&'static str> {
    busy_why(status, why).map(|b| b.text)
}

/// Whether a `GET /api/hello` answer is SkyCtl's.
pub fn is_skyctl(hello: &Value) -> bool {
    hello.get("box_id").and_then(Value::as_str).is_some() && hello.get("api").is_some() && hello.get("version").and_then(Value::as_str).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn idle() -> Value {
        json!({"capture": {"state": "idle", "buffer_queued": 0, "paused": false}, "after_burst": {"stacking": 0}, "flip": null, "goto": null,
            "engine_stalled_s": null, "guiding": {"state": "off"}, "tracking": null, "auto_flip": {"stage": "off", "resume_pending": false}})
    }

    fn with(key: &str, v: Value) -> Value {
        let mut s = idle();
        s[key] = v;
        s
    }

    #[test]
    fn an_idle_server_may_be_stopped() {
        assert_eq!(busy(&idle(), Stop::Quit), None);
        assert_eq!(busy(&idle(), Stop::Update), None);
        assert_eq!(busy(&with("plan_run", json!({"state": "done"})), Stop::Update), None);
        assert_eq!(busy(&with("filter_plan", json!({"phase": "stopped"})), Stop::Update), None);
        assert_eq!(busy(&with("polar", json!({"state": "done"})), Stop::Update), None);
        assert_eq!(busy(&with("guide", json!({"state": "idle"})), Stop::Update), None);
    }

    #[test]
    fn each_kind_of_work_refuses_both() {
        for s in [
            with("capture", json!({"state": "sequence"})),
            with("capture", json!({"state": "single"})),
            with("capture", json!({"state": "flats"})),
            with("capture", json!({"state": "idle", "buffer_queued": 3})),
            with("capture", json!({"state": "idle", "paused": true})),
            with("capture", json!({"state": "idle", "resume_pending": {"in_s": 3}})),
            with("after_burst", json!({"stacking": 1})),
            with("plan_run", json!({"state": "waiting"})),
            with("plan_run", json!({"state": "paused"})),
            with("filter_plan", json!({"phase": "running"})),
            with("hand_run", json!({"state": "running"})),
            with("flip", json!({"phase": "slewing"})),
            with("flip_help", json!({"reason": "cloud_wait"})),
            with("auto_flip", json!({"stage": "flipping"})),
            with("goto", json!({"phase": "slewing"})),
            with("recentre", json!({"phase": "running"})),
            with("star_focus", json!({"phase": "running"})),
            with("live_stack", json!({"state": "running"})),
            with("polar", json!({"state": "adjusting"})),
            with("engine_stalled_s", json!(12.0)),
        ] {
            assert!(busy(&s, Stop::Quit).is_some(), "{s}");
            assert!(busy(&s, Stop::Update).is_some(), "{s}");
        }
    }

    #[test]
    fn tracking_and_guiding_hold_an_update_but_not_quit() {
        for s in [with("tracking", json!({"mode": "disc"})), with("guiding", json!({"state": "guiding"})), with("guide", json!({"state": "guiding"}))] {
            assert_eq!(busy(&s, Stop::Quit), None, "{s}");
            assert!(busy(&s, Stop::Update).is_some(), "{s}");
        }
    }

    #[test]
    fn an_unreadable_answer_is_busy() {
        for s in [Value::Null, json!({}), json!({"error": "sign in"}), json!({"capture": {}})] {
            assert!(busy(&s, Stop::Quit).is_some(), "{s}");
        }
    }

    #[test]
    fn hello_is_recognised() {
        assert!(is_skyctl(&json!({"box_id": "a", "api": 1, "version": "0.33.1"})));
        assert!(!is_skyctl(&json!({"version": "1"})));
    }

    #[test]
    fn every_field_read_is_in_the_api_description() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/reference/openapi.json");
        let api: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let schemas = &api["components"]["schemas"];
        for f in STATUS_FIELDS {
            assert!(schemas["Status"]["properties"].get(f).is_some(), "Status.{f} is gone: update busy()");
        }
        // followed from `Status` through its `$ref`, as two types of the server share a name
        for (top, field) in [
            ("capture", "state"), ("capture", "buffer_queued"), ("capture", "paused"), ("capture", "resume_pending"), ("after_burst", "stacking"),
            ("plan_run", "state"), ("filter_plan", "phase"), ("hand_run", "state"), ("auto_flip", "stage"), ("auto_flip", "resume_pending"),
            ("recentre", "phase"), ("star_focus", "phase"), ("live_stack", "state"), ("guiding", "state"), ("guide", "state"),
        ] {
            let schema = schemas["Status"]["properties"][top].to_string();
            let name = schema.split("#/components/schemas/").nth(1).and_then(|s| s.split('"').next()).unwrap_or_else(|| panic!("Status.{top} has no type"));
            assert!(schemas[name]["properties"].get(field).is_some(), "{name}.{field} is gone: update busy()");
        }
    }
}

/// The updater installs what is GREATER, as SemVer, than what runs (tauri-plugin-updater's default; the shell sets no comparator of its own).
#[cfg(test)]
mod version_order {
    use semver::Version;

    fn v(s: &str) -> Version { Version::parse(s).unwrap() }

    #[test]
    fn a_beta_and_then_the_final_release_are_each_offered() {
        let order = ["0.37.0", "1.0.0-alpha1", "1.0.0-beta1", "1.0.0-beta2", "1.0.0-beta9", "1.0.0-rc1", "1.0.0", "1.0.1-beta1"];
        for (i, running) in order.iter().enumerate() {
            for offered in &order[i + 1..] {
                assert!(v(offered) > v(running), "{offered} is offered to {running}");
            }
        }
    }

    #[test]
    fn why_there_is_no_tenth_beta() {
        // scripts/version.py refuses it
        assert!(v("1.0.0-beta10") < v("1.0.0-beta2"));
    }
}
