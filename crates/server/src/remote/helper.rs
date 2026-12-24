//! Tailscale on the box, driven by the app (ADR 0069, P6.S3.3): install it, let the service account drive it, sign in, serve, stop serving, sign out.
//!
//! Two kinds of command, kept apart on purpose:
//! - what needs root (adding Tailscale's signed apt source, installing the package, `tailscale set --operator=<account>` and a check that it stuck, and the FIRST sign-in,
//!   `tailscale up --operator=<account>`) is done by `packaging/skyctl-remote`, which systemd starts as the template unit
//!   `skyctl-remote@tailscale-install.service`, `...-operator.service` or `...-signin.service`; the package's polkit rule lets the service account start
//!   those three instances and nothing else, and the helper takes only those three verbs;
//! - the rest (`serve`, `logout`, the reads) is run by the app itself as the operator, without root.
//!
//! The operator preference belongs to a tailscaled profile and `tailscale login` always makes a new profile, so a login run by the app would lose it (and
//! on a signed-in box it signs the node out): the app signs in only through the `signin` unit, and only while `BackendState` is `NeedsLogin` (issue #576).
//!
//! `funnel` is NEVER called: a funnel found on is reported as a warning in the answer. The box never installs or signs in without the person's tap
//! (every action here is a `POST` of the Settings page, role admin, tag `security`), and `install` and `login` are refused while a recording runs.
//! A box without internet, a system the helper is not pinned for, or a missing polkit rule answers with the commands to copy instead.
//!
//! Every external program is found on a `PATH` carried by `Env`, so the tests put a stand-in `tailscale` and `systemctl` in a folder of their own.
//! Never run with a real Tailscale or a real apt install. `serve --bg` persisting across a reboot is UNVERIFIED (the app also applies it again at
//! start when it is missing, `reapply_serve_if_missing`).

use serde_json::{json, Value};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const INSTALL_UNIT: &str = "skyctl-remote@tailscale-install.service";
pub const OPERATOR_UNIT: &str = "skyctl-remote@tailscale-operator.service";
pub const SIGNIN_UNIT: &str = "skyctl-remote@tailscale-signin.service";
/// The loopback listener `tailscale serve` points at (`SKYCTL_REMOTE_BIND`, default `127.0.0.1:8081`).
pub const DEFAULT_REMOTE_BIND: &str = "127.0.0.1:8081";
const MARKER: &str = "remote-tailscale.json";

/// The address `tailscale serve` forwards to: the remote listener's, and only a loopback one (anything else falls back to the default).
pub fn serve_target() -> String {
    let bind = std::env::var("SKYCTL_REMOTE_BIND").ok().and_then(|b| b.parse::<std::net::SocketAddr>().ok()).filter(|a| a.ip().is_loopback());
    format!("http://{}", bind.map(|a| a.to_string()).unwrap_or_else(|| DEFAULT_REMOTE_BIND.to_string()))
}

/// Where programs are looked for (`None`: the process's own `PATH`).
#[derive(Clone, Debug, Default)]
pub struct Env {
    path: Option<OsString>,
}

/// What a finished program left.
#[derive(Debug, Default)]
pub struct Ran {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
    pub started: bool,
    pub timed_out: bool,
}

impl Ran {
    pub fn ok(&self) -> bool {
        self.started && !self.timed_out && self.code == Some(0)
    }
    /// stdout and stderr together, trimmed.
    pub fn text(&self) -> String {
        format!("{}\n{}", self.out.trim(), self.err.trim()).trim().to_string()
    }
}

impl Env {
    pub fn system() -> Env {
        Env { path: None }
    }
    #[cfg(test)]
    pub fn with_path(dir: &Path) -> Env {
        Env { path: Some(dir.as_os_str().to_os_string()) }
    }
    fn paths(&self) -> Vec<PathBuf> {
        match &self.path {
            Some(p) => std::env::split_paths(p).collect(),
            None => std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default(),
        }
    }
    /// Off on Windows: no program is found, so remote access reports itself as not available.
    #[cfg(not(unix))]
    pub fn find(&self, _prog: &str) -> Option<PathBuf> {
        let _ = self.paths();
        None
    }
    /// The first executable of that name on the path.
    #[cfg(unix)]
    pub fn find(&self, prog: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        self.paths().into_iter().map(|d| d.join(prog)).find(|f| f.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false))
    }
    /// Runs a program to its end, or kills it at the deadline.
    pub fn run(&self, prog: &str, args: &[&str], limit: Duration) -> Ran {
        let Some(bin) = self.find(prog) else { return Ran::default() };
        let child = Command::new(bin).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let Ok(mut child) = child else { return Ran::default() };
        let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let t_out = std::thread::spawn(move || { let mut s = String::new(); let _ = so.read_to_string(&mut s); s });
        let t_err = std::thread::spawn(move || { let mut s = String::new(); let _ = se.read_to_string(&mut s); s });
        let deadline = Instant::now() + limit;
        let (mut code, mut timed_out) = (None, false);
        loop {
            match child.try_wait() {
                Ok(Some(s)) => { code = s.code(); break }
                Ok(None) if Instant::now() >= deadline => { let _ = child.kill(); let _ = child.wait(); timed_out = true; break }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        Ran { code, out: t_out.join().unwrap_or_default(), err: t_err.join().unwrap_or_default(), started: true, timed_out }
    }
    fn tailscale(&self, args: &[&str], limit: Duration) -> Ran {
        self.run("tailscale", args, limit)
    }
}

// ---- reading Tailscale ---------------------------------------------------------------------------------------------------------------

/// What `tailscale status --json` says, as far as these actions need.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub installed: bool,
    /// `BackendState`: `NeedsLogin`, `Running`, `Stopped`, `Starting`, `NoState`, `NeedsMachineAuth`; `Unreachable` when `tailscaled` does not answer.
    pub backend: String,
    /// The machine's name on the tailnet, without the final dot (empty before sign-in).
    pub dns_name: String,
    pub auth_url: Option<String>,
    /// Whether the tailnet has HTTPS certificates on (`CertDomains` is not empty).
    pub https: bool,
}

pub fn status(env: &Env) -> Snapshot {
    if env.find("tailscale").is_none() {
        return Snapshot::default();
    }
    let r = env.tailscale(&["status", "--json"], Duration::from_secs(10));
    let v: Value = serde_json::from_str(r.out.trim()).unwrap_or(Value::Null);
    if v.is_null() {
        return Snapshot { installed: true, backend: "Unreachable".into(), ..Default::default() };
    }
    Snapshot {
        installed: true,
        backend: v["BackendState"].as_str().unwrap_or("NoState").to_string(),
        dns_name: v["Self"]["DNSName"].as_str().unwrap_or("").trim_end_matches('.').to_string(),
        auth_url: v["AuthURL"].as_str().filter(|u| !u.is_empty()).map(str::to_string),
        https: v["CertDomains"].as_array().is_some_and(|a| !a.is_empty()),
    }
}

/// Whether `tailscale serve` has anything set up, and whether any of it is a funnel (open to the internet).
pub fn serve_state(env: &Env) -> (bool, bool) {
    let r = env.tailscale(&["serve", "status", "--json"], Duration::from_secs(10));
    let v: Value = serde_json::from_str(r.out.trim()).unwrap_or(Value::Null);
    let serving = v["Web"].as_object().is_some_and(|m| !m.is_empty()) || v["TCP"].as_object().is_some_and(|m| !m.is_empty());
    let funnel = v["AllowFunnel"].as_object().is_some_and(|m| m.values().any(|b| b.as_bool() == Some(true)));
    (serving, funnel)
}

// ---- the actions ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Login,
    Serve,
    Unserve,
    Logout,
}

impl Action {
    pub fn parse(s: &str) -> Option<Action> {
        Some(match s {
            "install" => Action::Install,
            "login" => Action::Login,
            "serve" => Action::Serve,
            "unserve" => Action::Unserve,
            "logout" => Action::Logout,
            _ => return None,
        })
    }
}

/// A refusal or a failure: the status code, the message key and its parameters, and the commands a person may copy instead.
#[derive(Debug)]
pub struct Failure {
    pub status: u16,
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
    pub commands: Vec<String>,
}

fn fail(status: u16, key: &'static str) -> Failure {
    Failure { status, key, params: vec![], commands: vec![] }
}

/// The commands to copy when the app cannot install: Tailscale's own script, and the permission the app needs afterwards.
pub fn manual_commands(account: &str) -> Vec<String> {
    vec!["curl -fsSL https://tailscale.com/install.sh | sh".to_string(), format!("sudo tailscale up --operator={account}")]
}

/// The account the app runs as (what `--operator` must name).
fn account(env: &Env) -> String {
    let r = env.run("id", &["-un"], Duration::from_secs(5));
    let n = r.out.trim().to_string();
    if r.ok() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') { n } else { "skyctl".to_string() }
}

/// Starts a unit of the helper and waits for it (`systemctl start` of a one-shot unit returns when it ends). `Err` carries the helper's exit code when
/// systemd kept it, and what systemctl said.
fn start_unit(env: &Env, unit: &str, limit: Duration) -> Result<(), (Option<i32>, String)> {
    let r = env.run("systemctl", &["start", unit], limit);
    if r.ok() {
        return Ok(());
    }
    let code = env.run("systemctl", &["show", "-p", "ExecMainStatus", "--value", unit], Duration::from_secs(5)).out.trim().parse::<i32>().ok().filter(|c| *c != 0);
    Err((code, r.text()))
}

fn install_failure(env: &Env, code: Option<i32>, said: &str) -> Failure {
    let (status, key) = match code {
        Some(65) => (422, "error.remote.install_unsupported_system"),
        Some(66) => (502, "error.remote.install_no_internet"),
        Some(67) => (502, "error.remote.install_apt_refused"),
        _ => (503, "error.remote.install_helper_unavailable"),
    };
    log::warn!("tailscale install failed (helper exit {code:?}): {said}");
    Failure { status, key, params: vec![], commands: manual_commands(&account(env)) }
}

/// A `tailscale` call that needs the operator permission: if it is refused for lack of it, the helper's `operator` unit is started once and the call is made again.
fn tailscale_as_operator(env: &Env, args: &[&str], limit: Duration) -> Ran {
    let denied = |r: &Ran| {
        let t = r.text().to_ascii_lowercase();
        !r.ok() && (t.contains("--operator") || t.contains("access denied") || t.contains("permission denied") || t.contains("prefs write access"))
    };
    let r = env.tailscale(args, limit);
    if denied(&r) && start_unit(env, OPERATOR_UNIT, Duration::from_secs(60)).is_ok() {
        return env.tailscale(args, limit);
    }
    r
}

fn last_line(r: &Ran) -> String {
    let t = r.text();
    let l = t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no answer").trim().to_string();
    l.chars().take(300).collect()
}

fn tailscale_failed(r: &Ran) -> Failure {
    Failure { status: 502, key: "error.remote.tailscale_failed", params: vec![("e", last_line(r))], commands: vec![] }
}

fn marker_write(dir: &Path, serve: bool) {
    let _ = std::fs::write(dir.join(MARKER), json!({ "serve": serve }).to_string());
}

fn marker_wants_serve(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(MARKER)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|v| v["serve"] == true)
}

/// Does one action. `recording`: a recording is running (`install` and `login` are refused). `state_dir`: where the "serve is wanted" note is kept.
pub fn act(env: &Env, action: Action, recording: bool, state_dir: &Path) -> Result<Value, Failure> {
    match action {
        Action::Install => {
            if recording {
                return Err(fail(409, "error.remote.refused_while_recording"));
            }
            if env.find("tailscale").is_none() {
                log::info!("remote access: installing Tailscale (the person asked)");
                if let Err((code, said)) = start_unit(env, INSTALL_UNIT, Duration::from_secs(900)) {
                    return Err(install_failure(env, code, &said));
                }
                if env.find("tailscale").is_none() {
                    return Err(install_failure(env, None, "the helper ended and tailscale is still not there"));
                }
            }
            // the app drives Tailscale without root from here on
            if let Err((code, said)) = start_unit(env, OPERATOR_UNIT, Duration::from_secs(60)) {
                log::warn!("tailscale operator permission failed (helper exit {code:?}): {said}");
                return Err(Failure { status: 502, key: "error.remote.operator_failed", params: vec![], commands: vec![format!("sudo tailscale set --operator={}", account(env))] });
            }
            Ok(json!({ "installed": true, "state": status(env).backend }))
        }
        Action::Login => {
            if recording {
                return Err(fail(409, "error.remote.refused_while_recording"));
            }
            let s = status(env);
            if !s.installed {
                return Err(fail(409, "error.remote.not_installed"));
            }
            if s.backend == "Running" {
                return Ok(json!({ "auth_url": null, "state": "Running" }));
            }
            // never sign a node out: a login on anything but a signed-out node would (a double press, a second tab, a script)
            if s.backend != "NeedsLogin" {
                return Err(signin_refused(&s.backend));
            }
            login(env).map(|u| json!({ "auth_url": u, "state": "NeedsLogin" }))
        }
        Action::Serve => {
            let s = status(env);
            if !s.installed {
                return Err(fail(409, "error.remote.not_installed"));
            }
            if s.backend != "Running" {
                return Err(fail(409, "error.remote.not_signed_in"));
            }
            if !s.https {
                return Err(fail(409, "error.remote.https_off"));
            }
            let target = serve_target();
            let r = tailscale_as_operator(env, &["serve", "--bg", "--https=443", &target], Duration::from_secs(30));
            if !r.ok() {
                let t = r.text().to_ascii_lowercase();
                if t.contains("https") && (t.contains("not enabled") || t.contains("certificate")) {
                    return Err(fail(409, "error.remote.https_off"));
                }
                return Err(tailscale_failed(&r));
            }
            marker_write(state_dir, true);
            Ok(serving_answer(env, &s.dns_name))
        }
        Action::Unserve => {
            let r = tailscale_as_operator(env, &["serve", "--https=443", "off"], Duration::from_secs(30));
            if !r.ok() {
                return Err(tailscale_failed(&r));
            }
            marker_write(state_dir, false);
            let (serving, funnel) = serve_state(env);
            Ok(json!({ "serving": serving, "funnel": funnel, "warnings": warnings(funnel) }))
        }
        Action::Logout => {
            if status(env).backend == "NeedsLogin" {
                return Ok(json!({ "state": "NeedsLogin" }));
            }
            let r = tailscale_as_operator(env, &["logout"], Duration::from_secs(30));
            if !r.ok() {
                return Err(tailscale_failed(&r));
            }
            marker_write(state_dir, false);
            Ok(json!({ "state": status(env).backend }))
        }
    }
}

fn warnings(funnel: bool) -> Vec<Value> {
    if funnel {
        vec![json!({ "key": "notice.remote.funnel_on", "params": {}, "text": crate::msg::keyed("notice.remote.funnel_on", &[]) })]
    } else {
        vec![]
    }
}

fn serving_answer(env: &Env, dns_name: &str) -> Value {
    let (serving, funnel) = serve_state(env);
    json!({ "serving": serving, "url": if dns_name.is_empty() { Value::Null } else { json!(format!("https://{dns_name}")) }, "funnel": funnel, "warnings": warnings(funnel) })
}

fn signin_refused(state: &str) -> Failure {
    Failure { status: 409, key: "error.remote.signin_refused", params: vec![("state", state.to_string())], commands: vec![] }
}

/// What systemd says of a unit: `activating` while a one-shot unit runs, `inactive` or `failed` after.
fn unit_state(env: &Env, unit: &str) -> String {
    env.run("systemctl", &["show", "-p", "ActiveState", "--value", unit], Duration::from_secs(5)).out.trim().to_string()
}

/// The first sign-in: the helper's `signin` unit runs `tailscale up --operator=<account>` as root (the operator is kept only if it is set in the same
/// command, issue #576) and waits for the person; the link is read from `tailscale status`. If the unit cannot be started at all (a package whose
/// polkit rule does not know it), the old way is used.
fn login(env: &Env) -> Result<String, Failure> {
    let running = |env: &Env| matches!(unit_state(env, SIGNIN_UNIT).as_str(), "activating" | "active");
    // a sign-in is waiting already (a double press, a second tab): its link, and nothing is started
    if running(env) {
        if let Some(u) = status(env).auth_url {
            return Ok(u);
        }
    }
    if !env.run("systemctl", &["start", "--no-block", SIGNIN_UNIT], Duration::from_secs(20)).ok() {
        return login_by_command(env);
    }
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        if let Some(u) = status(env).auth_url {
            return Ok(u);
        }
        if !running(env) {
            // ended without a link: what the helper said
            let code = env.run("systemctl", &["show", "-p", "ExecMainStatus", "--value", SIGNIN_UNIT], Duration::from_secs(5)).out.trim().parse::<i32>().ok();
            log::warn!("tailscale sign-in ended without a link (helper exit {code:?})");
            return Err(match code {
                Some(69) => signin_refused(&status(env).backend),
                Some(70) => fail(502, "error.remote.operator_failed"),
                _ => fail(504, "error.remote.login_no_link"),
            });
        }
        if Instant::now() >= deadline {
            return Err(fail(504, "error.remote.login_no_link"));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// `tailscale login` run by the app (the old way, only when the helper's sign-in unit cannot be started): returns the link the person opens (on any
/// device) to sign in. The command waits for the sign-in to finish, so it is left running (and ended after a quarter of an hour at the latest).
fn login_by_command(env: &Env) -> Result<String, Failure> {
    let first = login_once(env);
    match first {
        Ok(u) => Ok(u),
        Err(Some(r)) => {
            // refused for lack of the operator permission: ask the helper once, then try again
            let t = r.text().to_ascii_lowercase();
            if (t.contains("--operator") || t.contains("access denied") || t.contains("permission denied")) && start_unit(env, OPERATOR_UNIT, Duration::from_secs(60)).is_ok() {
                if let Ok(u) = login_once(env) {
                    return Ok(u);
                }
            }
            // `status --json` may carry the link already (a login started earlier)
            status(env).auth_url.ok_or_else(|| tailscale_failed(&r))
        }
        Err(None) => status(env).auth_url.ok_or_else(|| fail(504, "error.remote.login_no_link")),
    }
}

/// `Err(Some(ran))`: the command ended without a link; `Err(None)`: no link within 25 seconds.
fn login_once(env: &Env) -> Result<String, Option<Ran>> {
    let Some(bin) = env.find("tailscale") else { return Err(None) };
    let Ok(mut child) = Command::new(bin).arg("login").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else { return Err(None) };
    let (tx, rx) = std::sync::mpsc::channel::<(bool, String)>();
    for (is_err, pipe) in [(false, child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>)), (true, child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>))] {
        let Some(pipe) = pipe else { continue };
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if tx.send((is_err, line)).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut seen = Ran { started: true, ..Default::default() };
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left.min(Duration::from_millis(200))) {
            Ok((is_err, line)) => {
                if let Some(u) = link_in(&line) {
                    reap_later(child);
                    return Ok(u);
                }
                let into = if is_err { &mut seen.err } else { &mut seen.out };
                into.push_str(&line);
                into.push('\n');
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(s)) = child.try_wait() {
                    // ended: what is left in the channel was read above; no link came
                    while let Ok((is_err, line)) = rx.try_recv() {
                        if let Some(u) = link_in(&line) { return Ok(u) }
                        let into = if is_err { &mut seen.err } else { &mut seen.out };
                        into.push_str(&line);
                        into.push('\n');
                    }
                    seen.code = s.code();
                    return Err(Some(seen));
                }
                if Instant::now() >= deadline {
                    reap_later(child);
                    return Err(None);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let s = child.wait().ok();
                seen.code = s.and_then(|s| s.code());
                return Err(Some(seen));
            }
        }
    }
}

/// The sign-in link in a line of `tailscale login`'s output: the first `https://` word.
fn link_in(line: &str) -> Option<String> {
    line.split_whitespace().find(|w| w.starts_with("https://")).map(|w| w.trim_end_matches(['.', ',']).to_string())
}

/// Leaves `tailscale login` waiting for the person to finish signing in; ends it after 15 minutes if they never do.
fn reap_later(mut child: std::process::Child) {
    std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(900);
        loop {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => return,
                Ok(None) if Instant::now() >= end => { let _ = child.kill(); let _ = child.wait(); return }
                Ok(None) => std::thread::sleep(Duration::from_millis(500)),
            }
        }
    });
}

/// At the start of the app: if the person turned serving on and Tailscale lost it (it may not survive a reboot: unverified), apply it again.
/// Returns whether it did. Never needed when Tailscale is absent, signed out, or the person turned serving off.
pub fn reapply_serve_if_missing(env: &Env, state_dir: &Path) -> bool {
    if !marker_wants_serve(state_dir) {
        return false;
    }
    let s = status(env);
    if !(s.installed && s.backend == "Running" && s.https) || serve_state(env).0 {
        return false;
    }
    let target = serve_target();
    let r = tailscale_as_operator(env, &["serve", "--bg", "--https=443", &target], Duration::from_secs(30));
    log::info!("remote access: serving was lost and is applied again ({})", if r.ok() { "ok".to_string() } else { last_line(&r) });
    r.ok()
}

// ---- POST /api/remote/tailscale/:action -------------------------------------------------------------------------------------------------

use crate::api::AppState;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

fn refuse(f: Failure) -> Response {
    // (the key is a variable here, so the answer is made by hand: `render` for the English, the key and parameters next to it, as `error_body` does)
    let params: Vec<(&str, String)> = f.params.iter().map(|(k, v)| (*k, v.clone())).collect();
    let mut body = json!({ "error": crate::msg::render(f.key, &params), "key": f.key, "params": params.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<String, Value>>() });
    if !f.commands.is_empty() {
        body["commands"] = json!(f.commands);
    }
    (StatusCode::from_u16(f.status).unwrap_or(StatusCode::BAD_GATEWAY), Json(body)).into_response()
}

/// `install`, `login` (answers `{auth_url}`), `serve`, `unserve`, `logout`. Admin only (tag `security`), by the person's tap in Settings; `install` and
/// `login` are refused while a recording runs. A failed install answers with the commands to copy (`commands`).
pub async fn tailscale_action(State(st): State<AppState>, UrlPath(action): UrlPath<String>) -> Response {
    let Some(a) = Action::parse(&action) else {
        return refuse(Failure { status: 400, key: "error.remote.unknown_action", params: vec![("action", action.chars().take(40).collect())], commands: vec![] });
    };
    let recording = st.engine.status.borrow().capture.state != "idle";
    let dir = st.storage.config_file().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    match tokio::task::spawn_blocking(move || act(&Env::system(), a, recording, &dir)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(f)) => refuse(f),
        Err(e) => refuse(Failure { status: 500, key: "error.remote.tailscale_failed", params: vec![("e", e.to_string())], commands: vec![] }),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A folder with a stand-in `tailscale` and `systemctl`. What the stand-ins answer is in files next to them (`status.json`, `serve.json`,
    /// `serve.rc`, `login.txt`, `denied`, `start-<unit>.rc`, `execstatus`); every call is appended to `calls.log`.
    struct Fake {
        dir: PathBuf,
    }

    const TAILSCALE: &str = r#"#!/bin/sh
D="$(cd "$(dirname "$0")" && pwd)"
echo "tailscale $*" >> "$D/calls.log"
case "$1 $2" in
  "status --json") cat "$D/status.json" ;;
  "serve status") cat "$D/serve.json" 2>/dev/null || echo '{}' ;;
  "login "*|"login") if [ -f "$D/denied" ] && [ ! -f "$D/operator-set" ]; then echo "Access denied: checkprefs access denied; use 'sudo tailscale up' or 'tailscale set --operator=\$USER'" >&2; exit 1; fi
                     cat "$D/login.txt" >&2; sleep 1 ;;
  "serve --bg"|"serve --https=443") if [ -f "$D/denied" ] && [ ! -f "$D/operator-set" ]; then echo "Access denied: --operator" >&2; exit 1; fi
                     if [ -f "$D/serve.rc" ]; then cat "$D/serve.err" >&2; exit "$(cat "$D/serve.rc")"; fi
                     if [ "$3" = off ]; then rm -f "$D/serve.json"; exit 0; fi
                     [ -f "$D/serve.json" ] || echo '{"Web":{"box.tail1234.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8081"}}}}}' > "$D/serve.json" ;;
  "logout "|"logout") echo "Logged out." ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

    const SYSTEMCTL: &str = r#"#!/bin/sh
D="$(cd "$(dirname "$0")" && pwd)"
echo "systemctl $*" >> "$D/calls.log"
case "$1" in
  start) [ "$2" = "--no-block" ] && shift; rc=0; [ -f "$D/start-$2.rc" ] && rc=$(cat "$D/start-$2.rc")
         if [ "$rc" = 0 ]; then
           case "$2" in
             *install*) [ -f "$D/tailscale.proto" ] && cp "$D/tailscale.proto" "$D/tailscale" && chmod +x "$D/tailscale" ;;
             *operator*) touch "$D/operator-set" ;;
             *signin*) touch "$D/operator-set"; echo activating > "$D/active"
                       if [ -f "$D/signin-ends" ]; then echo inactive > "$D/active"; cp "$D/signin-ends" "$D/execstatus"
                       else sed 's|"AuthURL":""|"AuthURL":"https://login.tailscale.com/a/0123456789ab"|' "$D/status.json" > "$D/status.tmp" && mv "$D/status.tmp" "$D/status.json"; fi ;;
           esac
         else echo "Job for $2 failed." >&2; fi
         exit "$rc" ;;
  show) case "$*" in *ActiveState*) cat "$D/active" 2>/dev/null || echo inactive ;; *) cat "$D/execstatus" 2>/dev/null || echo 1 ;; esac ;;
  *) exit 1 ;;
esac
"#;

    fn put(path: &Path, text: &str, exec: bool) {
        std::fs::write(path, text).unwrap();
        if exec {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    impl Fake {
        fn new(name: &str, installed: bool, status: &str) -> Fake {
            let dir = std::env::temp_dir().join(format!("skyctl-remote-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            put(&dir.join("systemctl"), SYSTEMCTL, true);
            put(&dir.join("id"), "#!/bin/sh\necho skyctl\n", true);
            put(&dir.join(if installed { "tailscale" } else { "tailscale.proto" }), TAILSCALE, true);
            put(&dir.join("status.json"), status, false);
            put(&dir.join("login.txt"), "\nTo authenticate, visit:\n\n\thttps://login.tailscale.com/a/0123456789ab\n", false);
            Fake { dir }
        }
        fn env(&self) -> Env {
            Env::with_path(&self.dir)
        }
        fn set(&self, file: &str, text: &str) {
            put(&self.dir.join(file), text, false);
        }
        fn calls(&self) -> String {
            std::fs::read_to_string(self.dir.join("calls.log")).unwrap_or_default()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const RUNNING: &str = r#"{"BackendState":"Running","AuthURL":"","Self":{"DNSName":"box.tail1234.ts.net.","TailscaleIPs":["100.64.0.7"]},"CertDomains":["box.tail1234.ts.net"]}"#;
    const RUNNING_NO_CERTS: &str = r#"{"BackendState":"Running","AuthURL":"","Self":{"DNSName":"box.tail1234.ts.net."},"CertDomains":null}"#;
    const NEEDS_LOGIN: &str = r#"{"BackendState":"NeedsLogin","AuthURL":"","Self":{"DNSName":""},"CertDomains":null}"#;
    const STOPPED: &str = r#"{"BackendState":"Stopped","AuthURL":"","Self":{"DNSName":"box.tail1234.ts.net."},"CertDomains":["box.tail1234.ts.net"]}"#;

    fn state_dir(f: &Fake) -> PathBuf {
        let d = f.dir.join("state");
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn status_reads_the_four_states_and_a_missing_binary() {
        let f = Fake::new("status", true, RUNNING);
        let s = status(&f.env());
        assert_eq!((s.installed, s.backend.as_str(), s.dns_name.as_str(), s.https), (true, "Running", "box.tail1234.ts.net", true));
        f.set("status.json", RUNNING_NO_CERTS);
        assert!(!status(&f.env()).https, "no CertDomains: no HTTPS");
        f.set("status.json", NEEDS_LOGIN);
        assert_eq!(status(&f.env()).backend, "NeedsLogin");
        f.set("status.json", STOPPED);
        assert_eq!(status(&f.env()).backend, "Stopped");
        f.set("status.json", "not json at all");
        assert_eq!(status(&f.env()).backend, "Unreachable", "tailscaled does not answer");
        let none = Fake::new("status-none", false, RUNNING);
        assert_eq!(status(&none.env()), Snapshot::default(), "not installed");
    }

    #[test]
    fn serve_is_applied_with_the_pinned_syntax_and_a_funnel_is_only_a_warning() {
        let f = Fake::new("serve", true, RUNNING);
        let d = state_dir(&f);
        let v = act(&f.env(), Action::Serve, false, &d).unwrap();
        assert_eq!(v["serving"], true);
        assert_eq!(v["url"], "https://box.tail1234.ts.net");
        assert_eq!(v["funnel"], false);
        assert!(f.calls().contains("tailscale serve --bg --https=443 http://127.0.0.1:8081"), "{}", f.calls());
        assert!(marker_wants_serve(&d));
        // a funnel found on: reported, and the app never calls `funnel`
        f.set("serve.json", r#"{"Web":{"box.tail1234.ts.net:443":{}},"AllowFunnel":{"box.tail1234.ts.net:443":true}}"#);
        let v = act(&f.env(), Action::Serve, false, &d).unwrap();
        assert_eq!(v["funnel"], true);
        assert_eq!(v["warnings"][0]["key"], "notice.remote.funnel_on");
        assert!(!f.calls().contains("funnel"), "the app never calls funnel: {}", f.calls());
    }

    #[test]
    fn serve_needs_a_signed_in_tailnet_with_https() {
        let f = Fake::new("serve-refused", true, NEEDS_LOGIN);
        let d = state_dir(&f);
        assert_eq!(act(&f.env(), Action::Serve, false, &d).unwrap_err().key, "error.remote.not_signed_in");
        f.set("status.json", STOPPED);
        assert_eq!(act(&f.env(), Action::Serve, false, &d).unwrap_err().key, "error.remote.not_signed_in", "Stopped is not serving either");
        f.set("status.json", RUNNING_NO_CERTS);
        let e = act(&f.env(), Action::Serve, false, &d).unwrap_err();
        assert_eq!((e.status, e.key), (409, "error.remote.https_off"));
        assert!(!f.calls().contains("serve --bg"), "nothing was applied: {}", f.calls());
        // Tailscale itself says HTTPS is off
        f.set("status.json", RUNNING);
        f.set("serve.rc", "1");
        f.set("serve.err", "Serve is not enabled on your tailnet. HTTPS certificates are not enabled.");
        assert_eq!(act(&f.env(), Action::Serve, false, &d).unwrap_err().key, "error.remote.https_off");
        f.set("serve.err", "something else broke");
        let e = act(&f.env(), Action::Serve, false, &d).unwrap_err();
        assert_eq!(e.key, "error.remote.tailscale_failed");
        assert_eq!(e.params[0].1, "something else broke");
        let not = Fake::new("serve-none", false, RUNNING);
        assert_eq!(act(&not.env(), Action::Serve, false, &d).unwrap_err().key, "error.remote.not_installed");
    }

    #[test]
    fn login_answers_the_link_and_is_refused_while_recording() {
        let f = Fake::new("login", true, NEEDS_LOGIN);
        let d = state_dir(&f);
        assert_eq!(act(&f.env(), Action::Login, true, &d).unwrap_err().key, "error.remote.refused_while_recording");
        assert!(!f.calls().contains(SIGNIN_UNIT), "refused before anything ran: {}", f.calls());
        let v = act(&f.env(), Action::Login, false, &d).unwrap();
        assert_eq!(v["auth_url"], "https://login.tailscale.com/a/0123456789ab");
        // the sign-in is the helper's unit (the operator is set in the same command), never `tailscale login` run by the app
        let calls = f.calls();
        assert!(calls.contains(&format!("systemctl start --no-block {SIGNIN_UNIT}")), "{calls}");
        assert!(!calls.contains("tailscale login"), "{calls}");
        // a second press while the sign-in waits gives the same link and starts nothing
        let v = act(&f.env(), Action::Login, false, &d).unwrap();
        assert_eq!(v["auth_url"], "https://login.tailscale.com/a/0123456789ab");
        assert_eq!(f.calls().matches("systemctl start").count(), 1);
        // already signed in: nothing at all
        f.set("status.json", RUNNING);
        let v = act(&f.env(), Action::Login, false, &d).unwrap();
        assert!(v["auth_url"].is_null());
        assert_eq!(f.calls().matches("systemctl start").count(), 1);
    }

    #[test]
    fn login_is_refused_unless_the_box_is_signed_out_so_it_can_never_sign_a_node_out() {
        for (name, status) in [("stopped", STOPPED), ("starting", r#"{"BackendState":"Starting","AuthURL":""}"#), ("unreachable", "not json")] {
            let f = Fake::new(&format!("login-refused-{name}"), true, status);
            let e = act(&f.env(), Action::Login, false, &state_dir(&f)).unwrap_err();
            assert_eq!((e.status, e.key), (409, "error.remote.signin_refused"), "{name}");
            let calls = f.calls();
            assert!(!calls.contains("systemctl start") && !calls.contains("tailscale login") && !calls.contains("tailscale up"), "{name}: {calls}");
        }
    }

    #[test]
    fn a_sign_in_the_helper_refuses_or_that_ends_without_a_link_says_why() {
        // the helper found the box signed in (exit 69): refused, in the page's words
        let f = Fake::new("login-69", true, NEEDS_LOGIN);
        f.set("signin-ends", "69");
        let e = act(&f.env(), Action::Login, false, &state_dir(&f)).unwrap_err();
        assert_eq!(e.key, "error.remote.signin_refused");
        // Tailscale did not keep the operator (exit 70)
        let g = Fake::new("login-70", true, NEEDS_LOGIN);
        g.set("signin-ends", "70");
        assert_eq!(act(&g.env(), Action::Login, false, &state_dir(&g)).unwrap_err().key, "error.remote.operator_failed");
        // another end: no link
        let h = Fake::new("login-66", true, NEEDS_LOGIN);
        h.set("signin-ends", "66");
        assert_eq!(act(&h.env(), Action::Login, false, &state_dir(&h)).unwrap_err().key, "error.remote.login_no_link");
    }

    #[test]
    fn login_by_the_old_way_only_when_the_sign_in_unit_cannot_be_started() {
        let f = Fake::new("login-old", true, NEEDS_LOGIN);
        let d = state_dir(&f);
        f.set("start-skyctl-remote@tailscale-signin.service.rc", "1");
        let v = act(&f.env(), Action::Login, false, &d).unwrap();
        assert_eq!(v["auth_url"], "https://login.tailscale.com/a/0123456789ab");
        assert!(f.calls().contains("tailscale login"));
        // that path still asks the helper once for the operator permission when it is refused, and is one failure when the helper cannot help
        let g = Fake::new("login-old-denied", true, NEEDS_LOGIN);
        g.set("start-skyctl-remote@tailscale-signin.service.rc", "1");
        g.set("denied", "1");
        g.set("start-skyctl-remote@tailscale-operator.service.rc", "1");
        let e = act(&g.env(), Action::Login, false, &state_dir(&g)).unwrap_err();
        assert_eq!(e.key, "error.remote.tailscale_failed");
        assert_eq!(g.calls().matches(&format!("systemctl start {OPERATOR_UNIT}")).count(), 1);
    }

    #[test]
    fn unserve_and_logout_and_the_note_of_what_the_person_wanted() {
        let f = Fake::new("unserve", true, RUNNING);
        let d = state_dir(&f);
        act(&f.env(), Action::Serve, false, &d).unwrap();
        assert!(marker_wants_serve(&d));
        std::fs::remove_file(f.dir.join("serve.json")).unwrap();
        let v = act(&f.env(), Action::Unserve, false, &d).unwrap();
        assert_eq!(v["serving"], false);
        assert!(f.calls().contains("tailscale serve --https=443 off"));
        assert!(!marker_wants_serve(&d));
        act(&f.env(), Action::Serve, false, &d).unwrap();
        let v = act(&f.env(), Action::Logout, true, &d).unwrap(); // a logout is allowed while recording: it does not touch the camera or the mount
        assert!(v["state"].is_string());
        assert!(f.calls().contains("tailscale logout"));
        assert!(!marker_wants_serve(&d), "a logout ends the wish to serve");
        // signed out already: nothing is run
        let g = Fake::new("logout-twice", true, NEEDS_LOGIN);
        act(&g.env(), Action::Logout, false, &state_dir(&g)).unwrap();
        assert!(!g.calls().contains("tailscale logout"));
    }

    #[test]
    fn serving_that_was_lost_is_applied_again_only_when_it_was_wanted() {
        let f = Fake::new("reapply", true, RUNNING);
        let d = state_dir(&f);
        assert!(!reapply_serve_if_missing(&f.env(), &d), "never asked for");
        marker_write(&d, true);
        assert!(reapply_serve_if_missing(&f.env(), &d), "wanted and missing");
        assert!(!reapply_serve_if_missing(&f.env(), &d), "there now: nothing to do");
        std::fs::remove_file(f.dir.join("serve.json")).unwrap();
        f.set("status.json", NEEDS_LOGIN);
        assert!(!reapply_serve_if_missing(&f.env(), &d), "signed out: nothing to serve");
        f.set("status.json", STOPPED);
        assert!(!reapply_serve_if_missing(&f.env(), &d));
    }

    #[test]
    fn install_runs_the_helper_then_the_operator_and_refuses_while_recording() {
        let f = Fake::new("install", false, RUNNING);
        let d = state_dir(&f);
        assert_eq!(act(&f.env(), Action::Install, true, &d).unwrap_err().key, "error.remote.refused_while_recording");
        assert!(f.calls().is_empty(), "refused before any command: {}", f.calls());
        let v = act(&f.env(), Action::Install, false, &d).unwrap();
        assert_eq!(v["installed"], true);
        let calls = f.calls();
        let i = calls.find(INSTALL_UNIT).expect("the install unit was started");
        let o = calls.find(OPERATOR_UNIT).expect("the operator unit was started");
        assert!(i < o, "install first: {calls}");
        // already installed: only the permission is made sure of, no install
        let g = Fake::new("install-again", true, RUNNING);
        act(&g.env(), Action::Install, false, &state_dir(&g)).unwrap();
        assert!(!g.calls().contains(INSTALL_UNIT));
    }

    #[test]
    fn a_refused_install_answers_with_the_commands_to_copy() {
        for (code, key, status) in [("65", "error.remote.install_unsupported_system", 422), ("66", "error.remote.install_no_internet", 502), ("67", "error.remote.install_apt_refused", 502), ("1", "error.remote.install_helper_unavailable", 503)] {
            let f = Fake::new(&format!("refused{code}"), false, RUNNING);
            f.set(&format!("start-{INSTALL_UNIT}.rc"), "1");
            f.set("execstatus", code);
            let e = act(&f.env(), Action::Install, false, &state_dir(&f)).unwrap_err();
            assert_eq!((e.key, e.status), (key, status), "helper exit {code}");
            assert!(e.commands.iter().any(|c| c.contains("tailscale.com/install.sh")), "{:?}", e.commands);
            assert!(e.commands.iter().any(|c| c == "sudo tailscale up --operator=skyctl"), "{:?}", e.commands);
            assert!(!f.calls().contains(OPERATOR_UNIT), "no operator after a failed install");
        }
        // no systemctl at all (a container, a Mac): the same answer, not a panic
        let f = Fake::new("no-systemctl", false, RUNNING);
        std::fs::remove_file(f.dir.join("systemctl")).unwrap();
        assert_eq!(act(&f.env(), Action::Install, false, &state_dir(&f)).unwrap_err().key, "error.remote.install_helper_unavailable");
        // the install ended well but the program is not there
        let f = Fake::new("install-nothing", false, RUNNING);
        std::fs::remove_file(f.dir.join("tailscale.proto")).unwrap();
        assert_eq!(act(&f.env(), Action::Install, false, &state_dir(&f)).unwrap_err().key, "error.remote.install_helper_unavailable");
    }

    #[test]
    fn the_serve_target_is_always_a_loopback_address() {
        // (the environment is not touched: the parsing is the point)
        assert!(serve_target().starts_with("http://127.0.0.1:") || serve_target().starts_with("http://[::1]:"), "{}", serve_target());
    }

    #[test]
    fn the_sign_in_link_is_found_in_the_words_of_tailscale() {
        assert_eq!(link_in("\thttps://login.tailscale.com/a/abc123"), Some("https://login.tailscale.com/a/abc123".into()));
        assert_eq!(link_in("To authenticate, visit:"), None);
        assert_eq!(link_in("visit https://login.tailscale.com/a/x."), Some("https://login.tailscale.com/a/x".into()));
    }

    #[tokio::test]
    async fn an_unknown_action_is_a_400_with_a_key() {
        use axum::body::Body;
        use tower::ServiceExt;
        let dir = std::env::temp_dir().join(format!("skyctl-remote-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = crate::api::router(crate::api::AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        for bad in ["funnel", "up", "serve%20x", "Install"] {
            let r = app.clone().oneshot(axum::http::Request::post(format!("/api/remote/tailscale/{bad}")).header("content-type", "application/json").body(Body::from("{}")).unwrap()).await.unwrap();
            assert_eq!(r.status(), 400, "{bad}");
            let v: Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 100_000).await.unwrap()).unwrap();
            assert_eq!(v["key"], "error.remote.unknown_action");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
