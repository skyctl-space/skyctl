//! What the Updates page asks of the machine (ADR 0098): the root helper for what needs root, `apt-cache` for what does not, `curl` for the release notes of
//! a version this box does not have yet. [`Real`] is the box's own; [`Sim`] is a small stand-in for the browser tests (`SKYCTL_UPDATE_SIM=1`) that changes
//! nothing on the machine; [`Absent`] is a computer with no helper (a Mac, a Windows PC, a computer installed without the package, a local build).

use super::version::Ver;
use crate::remote::helper::Env;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// What went wrong asking the helper: `code` is the helper's (or ours: `helper_unavailable`, `no_answer`, `timed_out`).
#[derive(Clone, Debug, PartialEq)]
pub struct Fail {
    pub code: String,
    pub detail: String,
}

impl Fail {
    pub fn new(code: &str, detail: impl Into<String>) -> Fail {
        Fail { code: code.to_string(), detail: detail.into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refreshed {
    Online,
    Offline,
}

/// What an install asks of the helper: an update to a newer version, or going back to an older one (with the settings of that version, or today's).
#[derive(Clone, Debug, PartialEq)]
pub struct InstallRequest {
    pub id: String,
    /// `update` or `go_back`
    pub mode: &'static str,
    /// the running version, as the page writes it
    pub from: String,
    pub version: Ver,
    /// going back: `copy` or `keep`
    pub restore: Option<&'static str>,
    /// the versions the person marked good: their installers are kept
    pub good: Vec<Ver>,
}

pub trait Backend: Send + Sync {
    fn name(&self) -> &'static str;
    /// Can this computer look for updates (and, later, install them)?
    fn available(&self) -> bool;
    /// `apt-get update` for the SkyCtl source, through the helper.
    fn refresh(&self) -> Result<Refreshed, Fail>;
    /// The versions of the app the repository lists (what apt knows now, read without root).
    fn versions(&self) -> Vec<Ver>;
    /// The text of a version's release note (`notes/<version>.md` on the apt host), when it can be read.
    fn fetch_notes(&self, v: &Ver) -> Option<String>;
    /// Can this computer install and go back (the helper is there)?
    fn can_install(&self) -> bool {
        false
    }
    /// Asks the helper to install, and waits for it. On a real box the app is replaced while the helper works, so this call may never return: the end is
    /// read from [`Backend::progress`] by the new process.
    fn install(&self, _r: &InstallRequest) -> Result<(), Fail> {
        Err(Fail::new("helper_unavailable", "this computer has no update helper"))
    }
    /// `apt-mark hold` (true) or `unhold` of the SkyCtl packages.
    fn pin(&self, _on: bool) -> Result<(), Fail> {
        Err(Fail::new("helper_unavailable", "this computer has no update helper"))
    }
    /// Is the app held back by apt?
    fn held(&self) -> bool {
        false
    }
    /// What an install is doing, or how the last one ended (the helper's progress file, else its `last.json`).
    fn progress(&self) -> Option<Value> {
        None
    }
    /// The index of the settings copies and kept installers (`copies.json`): names, sizes and hashes, no contents.
    fn copies(&self) -> Value {
        Value::Null
    }
}

pub struct Absent;

impl Backend for Absent {
    fn name(&self) -> &'static str {
        "none"
    }
    fn available(&self) -> bool {
        false
    }
    fn refresh(&self) -> Result<Refreshed, Fail> {
        Err(Fail::new("helper_unavailable", "this computer has no update helper"))
    }
    fn versions(&self) -> Vec<Ver> {
        Vec::new()
    }
    fn fetch_notes(&self, _v: &Ver) -> Option<String> {
        None
    }
}

// ---- the real one ----------------------------------------------------------------------------------------------------------------------------

const HELPER: &str = "usr/lib/skyctl/skyctl-update-helper";
const NOTES_HOST: &str = "https://apt.skyctl.app/notes";

pub struct Real {
    root: PathBuf,
    env: Env,
    lock: Mutex<()>,
}

impl Real {
    /// The helper of this machine, or `Absent`.
    pub fn detect() -> Box<dyn Backend> {
        Self::detect_at(PathBuf::from("/"), Env::system())
    }

    pub fn detect_at(root: PathBuf, env: Env) -> Box<dyn Backend> {
        if cfg!(not(target_os = "linux")) && root == std::path::Path::new("/") {
            return Box::new(Absent);
        }
        if !root.join(HELPER).is_file() {
            return Box::new(Absent);
        }
        Box::new(Real { root, env, lock: Mutex::new(()) })
    }

    fn run_dir(&self) -> PathBuf {
        self.root.join("run/skyctl-update")
    }

    /// One request file, one `systemctl start`, one answer file (the same way as the Wi-Fi helper, `wifi/helper.rs`).
    fn call(&self, verb: &str, limit: Duration) -> Result<Value, Fail> {
        self.call_with(verb, json!({"v": 1, "verb": verb}), limit)
    }

    fn call_with(&self, verb: &str, body: Value, limit: Duration) -> Result<Value, Fail> {
        if !self.run_dir().is_dir() {
            return Err(Fail::new("no_request_dir", "the update helper's request folder is missing"));
        }
        let text = body.to_string();
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.run_dir();
        let answer_file = dir.join("answer.json");
        let _ = std::fs::remove_file(&answer_file);
        if write_request(&dir, &text).is_err() {
            let _ = std::fs::remove_file(dir.join("request.json"));
            let _ = std::fs::remove_file(dir.join("request.json.tmp"));
            return Err(Fail::new("helper_unavailable", "the request folder cannot be written"));
        }
        let unit = format!("skyctl-update@{verb}.service");
        let ran = self.env.run("systemctl", &["start", &unit], limit);
        let _ = std::fs::remove_file(dir.join("request.json"));
        let answer = std::fs::read_to_string(&answer_file);
        let _ = std::fs::remove_file(&answer_file);
        let Ok(answer) = answer else {
            return Err(if !ran.started {
                Fail::new("helper_unavailable", "systemctl could not be run")
            } else if ran.timed_out {
                Fail::new("timed_out", "the helper did not finish in time")
            } else {
                Fail::new("no_answer", ran.text().lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no output").trim().chars().take(200).collect::<String>())
            });
        };
        let v: Value = serde_json::from_str(&answer).map_err(|_| Fail::new("no_answer", "the helper's answer could not be read"))?;
        if v["ok"] == true {
            return Ok(v);
        }
        let e = &v["error"];
        Err(Fail { code: e["code"].as_str().unwrap_or("helper_failed").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect(), detail: e["detail"].as_str().unwrap_or("").chars().take(300).collect() })
    }
}

#[cfg(unix)]
fn write_request(dir: &std::path::Path, text: &str) -> std::io::Result<()> {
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

#[cfg(not(unix))]
fn write_request(_dir: &std::path::Path, _text: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Linux only"))
}

/// The versions `apt-cache madison skyctl` lists: `skyctl | 1.0.0~beta4-1 | https://apt.skyctl.app stable/main arm64 Packages`. The line of the installed
/// package (`/var/lib/dpkg/status`) is not an offer.
pub fn parse_madison(text: &str) -> Vec<Ver> {
    let mut v: Vec<Ver> = text
        .lines()
        .filter_map(|l| {
            let mut c = l.split('|').map(str::trim);
            let (name, ver, src) = (c.next()?, c.next()?, c.next()?);
            (name == "skyctl" && !src.starts_with("/var/lib/dpkg")).then(|| Ver::parse(ver)).flatten()
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

impl Backend for Real {
    fn name(&self) -> &'static str {
        "apt"
    }
    fn available(&self) -> bool {
        self.root.join(HELPER).is_file() && self.run_dir().is_dir()
    }
    fn refresh(&self) -> Result<Refreshed, Fail> {
        let v = self.call("refresh", Duration::from_secs(120))?;
        Ok(if v["result"] == "offline" { Refreshed::Offline } else { Refreshed::Online })
    }
    fn versions(&self) -> Vec<Ver> {
        let ran = self.env.run("apt-cache", &["madison", "skyctl"], Duration::from_secs(30));
        if ran.ok() { parse_madison(&ran.out) } else { Vec::new() }
    }
    fn can_install(&self) -> bool {
        self.available()
    }
    fn install(&self, r: &InstallRequest) -> Result<(), Fail> {
        let mut body = json!({"v": 1, "verb": "install", "id": r.id, "mode": r.mode, "targets": [{"package": "skyctl", "version": super::version::deb(&r.version)}],
            "good": r.good.iter().map(super::version::deb).collect::<Vec<_>>()});
        if let Some(x) = r.restore {
            body["restore"] = json!(x);
        }
        // an install downloads and unpacks several packages and waits for the new version: the limit is the unit's own (an hour)
        let v = self.call_with("install", body, Duration::from_secs(3600))?;
        match v["result"].as_str() {
            Some("went_back") | Some("failed") => Err(Fail::new(v["reason"].as_str().unwrap_or("failed"), "the new version did not come up")),
            _ => Ok(()),
        }
    }
    fn pin(&self, on: bool) -> Result<(), Fail> {
        let verb = if on { "pin" } else { "unpin" };
        self.call(verb, Duration::from_secs(120)).map(|_| ())
    }
    fn held(&self) -> bool {
        let ran = self.env.run("apt-mark", &["showhold"], Duration::from_secs(10));
        ran.ok() && ran.out.lines().any(|l| l.trim() == "skyctl")
    }
    fn progress(&self) -> Option<Value> {
        let read = |p: PathBuf| -> Option<Value> {
            let md = std::fs::symlink_metadata(&p).ok()?;
            if !md.is_file() || md.len() > 64 * 1024 {
                return None;
            }
            serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
        };
        read(self.run_dir().join("progress.json")).or_else(|| read(self.root.join("var/lib/skyctl-updates/last.json"))).filter(|v| v["v"] == 1)
    }
    fn copies(&self) -> Value {
        let p = self.root.join("var/lib/skyctl-updates/copies.json");
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_file() && m.len() <= 4 * 1024 * 1024 => std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }
    fn fetch_notes(&self, v: &Ver) -> Option<String> {
        let url = format!("{NOTES_HOST}/{v}.md");
        let ran = self.env.run("curl", &["--fail", "--silent", "--location", "--proto", "=https", "--max-time", "15", "--max-filesize", "262144", &url], Duration::from_secs(20));
        ran.ok().then_some(ran.out)
    }
}

// ---- the stand-in for the browser tests --------------------------------------------------------------------------------------------------------

/// `SKYCTL_UPDATE_SIM=1`: the repository is in memory; `POST /api/debug/sim-updates` (test routes only) says what it offers and whether it is reachable.
pub struct Sim {
    pub s: Mutex<SimState>,
}

#[derive(Clone, Debug)]
pub struct SimState {
    pub online: bool,
    pub versions: Vec<Ver>,
    pub notes: std::collections::BTreeMap<String, String>,
    /// what a refresh answers instead of working: a helper failure code
    pub fail: Option<String>,
    pub refreshes: u32,
    /// what an install shows: set by the test (`progress`), and by an install itself (phase `installing`)
    pub progress: Option<Value>,
    pub held: bool,
    pub copies: Value,
    /// every install and pin the page asked for, in order
    pub asked: Vec<Value>,
    /// an install or pin that fails with this helper code
    pub install_fail: Option<String>,
}

impl Sim {
    pub fn new() -> Sim {
        Sim { s: Mutex::new(SimState { online: true, versions: Vec::new(), notes: Default::default(), fail: None, refreshes: 0, progress: None, held: false, copies: Value::Null, asked: Vec::new(), install_fail: None }) }
    }
    pub fn set(&self, b: &Value) {
        let mut s = self.s.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(o) = b["online"].as_bool() {
            s.online = o;
        }
        if let Some(a) = b["versions"].as_array() {
            s.versions = a.iter().filter_map(|x| x.as_str()).filter_map(Ver::parse).collect();
        }
        if let Some(m) = b["notes"].as_object() {
            s.notes = m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
        }
        if b.get("fail").is_some() {
            s.fail = b["fail"].as_str().map(str::to_string);
        }
        if b.get("progress").is_some() {
            s.progress = b["progress"].is_object().then(|| b["progress"].clone());
        }
        if let Some(h) = b["held"].as_bool() {
            s.held = h;
        }
        if b.get("copies").is_some() {
            s.copies = b["copies"].clone();
        }
        if b.get("install_fail").is_some() {
            s.install_fail = b["install_fail"].as_str().map(str::to_string);
        }
    }
}

impl Default for Sim {
    fn default() -> Self {
        Sim::new()
    }
}

impl Backend for Sim {
    fn name(&self) -> &'static str {
        "sim"
    }
    fn available(&self) -> bool {
        true
    }
    fn refresh(&self) -> Result<Refreshed, Fail> {
        let mut s = self.s.lock().unwrap_or_else(|e| e.into_inner());
        s.refreshes += 1;
        if let Some(code) = s.fail.clone() {
            return Err(Fail::new(&code, "the simulated repository failed"));
        }
        Ok(if s.online { Refreshed::Online } else { Refreshed::Offline })
    }
    fn versions(&self) -> Vec<Ver> {
        self.s.lock().unwrap_or_else(|e| e.into_inner()).versions.clone()
    }
    fn can_install(&self) -> bool {
        true
    }
    fn install(&self, r: &InstallRequest) -> Result<(), Fail> {
        let mut s = self.s.lock().unwrap_or_else(|e| e.into_inner());
        s.asked.push(json!({"verb": "install", "mode": r.mode, "version": r.version.to_string(), "restore": r.restore, "good": r.good.iter().map(|v| v.to_string()).collect::<Vec<_>>()}));
        if let Some(code) = s.install_fail.clone() {
            return Err(Fail::new(&code, "the simulated helper refused"));
        }
        s.progress = Some(json!({"v": 1, "id": r.id, "mode": r.mode, "phase": "installing", "from": r.from, "to": r.version.to_string()}));
        Ok(())
    }
    fn pin(&self, on: bool) -> Result<(), Fail> {
        let mut s = self.s.lock().unwrap_or_else(|e| e.into_inner());
        s.asked.push(json!({"verb": if on { "pin" } else { "unpin" }}));
        if let Some(code) = s.install_fail.clone() {
            return Err(Fail::new(&code, "the simulated helper refused"));
        }
        s.held = on;
        Ok(())
    }
    fn held(&self) -> bool {
        self.s.lock().unwrap_or_else(|e| e.into_inner()).held
    }
    fn progress(&self) -> Option<Value> {
        self.s.lock().unwrap_or_else(|e| e.into_inner()).progress.clone()
    }
    fn copies(&self) -> Value {
        self.s.lock().unwrap_or_else(|e| e.into_inner()).copies.clone()
    }
    fn fetch_notes(&self, v: &Ver) -> Option<String> {
        let s = self.s.lock().unwrap_or_else(|e| e.into_inner());
        if !s.online {
            return None;
        }
        s.notes.get(&v.to_string()).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_madison_and_skips_the_installed_line() {
        let t = "   skyctl | 1.0.1-1 | https://apt.skyctl.app stable/main arm64 Packages\n   skyctl | 1.0.0~beta4-1 | https://apt.skyctl.app stable/main arm64 Packages\n   skyctl | 1.0.0~beta4-1 | /var/lib/dpkg/status\n   skyctl-driver-zwo | 1.42-1 | https://apt.skyctl.app stable/main arm64 Packages\n";
        let v: Vec<String> = parse_madison(t).iter().map(|v| v.to_string()).collect();
        assert_eq!(v, ["1.0.0-beta4", "1.0.1"]);
        assert!(parse_madison("E: no such package").is_empty());
    }
}
