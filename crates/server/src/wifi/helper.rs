//! The real way to the root helper: one request file, one `systemctl start`, one answer file (ADR 0081, decision 3).
//!
//! 1. the request (`{"v":1,"verb":..., ...fields}`) is written into `/run/skyctl-wifi/request.json` (0600; the folder is the service account's, made by
//!    `tmpfiles.d`), by a temporary name and a rename;
//! 2. `systemctl start skyctl-wifi@<verb>.service` runs the helper to its end (a one-shot unit); the account may start the app's verbs and nothing else;
//! 3. the helper writes `answer.json` (0600, ours) whether it did the work, refused it or failed: it is read and removed at once.
//!
//! One call at a time (the helper takes a lock of its own too). The request file is removed after every call, so a password never stays on disk
//! when a unit could not be started. Nothing here is logged but the verb and how it ended: never the request, never the answer.

use super::read::{read_status, Now};
use super::{Backend, HelperFail, Unavailable, WifiStatus};
use crate::remote::helper::Env;
use serde_json::{json, Value};
use skyctl_wifi_helper::model::APP_VERBS;
use skyctl_wifi_helper::sys::Paths;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

const HELPER: &str = "usr/lib/skyctl/skyctl-wifi-helper";

pub struct Real {
    root: PathBuf,
    env: Env,
    lock: Mutex<()>,
    now: fn() -> Now,
}

impl Real {
    /// The helper of this machine, or the reason there is none.
    pub fn detect() -> Box<dyn Backend> {
        Self::detect_at(PathBuf::from("/"), Env::system(), Now::system)
    }

    #[cfg(test)]
    pub fn detect_for_tests(root: PathBuf, env: Env) -> Box<dyn Backend> {
        Self::detect_at(root, env, || Now { boot_id: "b".into(), mono_ms: 0 })
    }

    fn detect_at(root: PathBuf, env: Env, now: fn() -> Now) -> Box<dyn Backend> {
        let r = Real::at(root, env, now);
        // Only a missing helper is settled for good (the package is not installed). A missing request folder is looked at again at every call
        // (`unavailable`), because it can appear after the app started: deciding once at start left Wi-Fi "not available" until a restart.
        match r.unavailable() {
            Some(why @ Unavailable::NoHelper) => Box::new(super::Absent(why)),
            _ => Box::new(r),
        }
    }

    pub fn at(root: PathBuf, env: Env, now: fn() -> Now) -> Real {
        Real { root, env, lock: Mutex::new(()), now }
    }

    fn paths(&self) -> Paths {
        Paths { root: self.root.clone() }
    }

    /// How long a verb may take: the helper waits for the network to come up (apply, hotspot) and for a scan; the unit's own limit is 300 s.
    fn limit(verb: &str) -> Duration {
        Duration::from_secs(match verb {
            "status" | "plan" | "reveal" | "confirm" | "revert" | "hotspot-off" | "hotspot-extend" | "unblock" | "country" => 60,
            "scan" => 60,
            _ => 150,
        })
    }
}

/// The last non-empty line of what systemctl said, short, for a log line and for the `detail` of a failure that has no answer. systemctl never sees
/// the request (it is a file), so nothing a person typed can be in it.
fn last_line(text: &str) -> String {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no output").trim().chars().take(200).collect()
}

#[cfg(not(unix))]
fn write_request(_dir: &Path, _text: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Windows manages this computer's network"))
}

#[cfg(unix)]
fn write_request(dir: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = dir.join("request.json.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all().ok();
    }
    std::fs::rename(&tmp, dir.join("request.json"))
}

impl Backend for Real {
    fn name(&self) -> &'static str {
        "helper"
    }

    fn unavailable(&self) -> Option<Unavailable> {
        if !self.root.join(HELPER).is_file() {
            return Some(Unavailable::NoHelper);
        }
        if !self.paths().run_dir().is_dir() {
            return Some(Unavailable::NoRunDir);
        }
        None
    }

    fn call(&self, verb: &str, body: Value) -> Result<Value, HelperFail> {
        // only the app's own verbs: the polkit rule would refuse another, and no caller-made name ever reaches a unit name
        let Some(verb) = APP_VERBS.iter().find(|v| **v == verb).copied() else {
            return Err(HelperFail::new("not_a_verb", "not a verb of the Wi-Fi helper"));
        };
        if let Some(why) = self.unavailable() {
            return Err(HelperFail::new(if why == Unavailable::NoHelper { "helper_unavailable" } else { "no_request_dir" }, "the Wi-Fi helper cannot be reached on this computer"));
        }
        let Value::Object(mut req) = body else {
            return Err(HelperFail::new("invalid", "the request is not an object"));
        };
        req.insert("v".into(), json!(1));
        req.insert("verb".into(), json!(verb));
        let text = Value::Object(req).to_string();

        let _one_at_a_time = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.paths().run_dir();
        let answer_file = dir.join("answer.json");
        let _ = std::fs::remove_file(&answer_file);
        let wrote = write_request(&dir, &text);
        drop(text);
        if let Err(e) = wrote {
            let _ = std::fs::remove_file(dir.join("request.json"));
            let _ = std::fs::remove_file(dir.join("request.json.tmp"));
            log::warn!("wifi: the request for {verb} could not be written: {e}");
            return Err(HelperFail::new("helper_unavailable", "the request folder cannot be written"));
        }
        let unit = format!("skyctl-wifi@{verb}.service");
        let ran = self.env.run("systemctl", &["start", &unit], Self::limit(verb));
        // never left on disk, whatever happened (the helper deletes it when it runs)
        let _ = std::fs::remove_file(dir.join("request.json"));
        let answer = std::fs::read_to_string(&answer_file);
        let _ = std::fs::remove_file(&answer_file);

        let Ok(answer) = answer else {
            let (code, detail) = if !ran.started {
                ("helper_unavailable", "systemctl could not be run".to_string())
            } else if ran.timed_out {
                ("timed_out", "the helper did not finish in time".to_string())
            } else {
                ("no_answer", last_line(&ran.text()))
            };
            log::warn!("wifi: {verb}: {code}: {detail}");
            return Err(HelperFail::new(code, detail));
        };
        let v: Value = serde_json::from_str(&answer).map_err(|_| HelperFail::new("no_answer", "the helper's answer could not be read"))?;
        if v["ok"] == true {
            log::info!("wifi: {verb} done");
            return Ok(v);
        }
        let e = &v["error"];
        let fail = HelperFail {
            code: e["code"].as_str().unwrap_or("helper_failed").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect(),
            detail: e["detail"].as_str().unwrap_or("").chars().take(300).collect(),
            field: e["field"].as_str().map(|f| f.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.')).take(60).collect()),
        };
        log::info!("wifi: {verb} refused: {}", fail.code);
        Err(fail)
    }

    fn view(&self) -> Option<WifiStatus> {
        Some(read_status(&self.paths(), &(self.now)()))
    }
}
