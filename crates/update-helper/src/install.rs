//! `install`, `pin`, `unpin` and `boot-check` (ADR 0098, decisions 6 to 8).
//!
//! An install, in order: validate; copy the settings of the version being left; keep that version's installers; write what is pending; (going back with
//! the old settings: stop the app and put the copy back); `apt-get install` the targets (a kept installer when there is one, else the signed repository);
//! wait for the new version to answer `/api/hello` with its own version and stay up 60 seconds, all within 4 minutes; if it does not, put the previous
//! set back (kept installers first), the settings with it, and write what happened. Each step is written to the progress file the app shows; the end to
//! `last.json`. A power cut in the middle leaves `pending.json`: `boot-check` finishes the job.

use crate::error::{HelperError, Result};
use crate::keep;
use crate::model::{Request, Target};
use crate::pkgs::{self, app_of_deb};
use crate::settings;
use crate::sys::{Ctx, Lock};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Plan {
    pub id: String,
    pub mode: String,
    pub from: Vec<(String, String)>,
    pub to: Vec<(String, String)>,
    pub copy: Option<String>,
    pub restore: Option<settings::CopyInfo>,
}

fn app_version(set: &[(String, String)]) -> String {
    set.iter().find(|(p, _)| p == "skyctl").map(|(_, v)| v.clone()).unwrap_or_default()
}

fn set_json(set: &[(String, String)]) -> Value {
    Value::Array(set.iter().map(|(p, v)| json!({"package": p, "version": v})).collect())
}

fn app_uid(ctx: &Ctx) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    ctx.owner.or_else(|| std::fs::metadata(ctx.paths.app_state()).ok().map(|m| m.uid()))
}

/// The progress file (the app reads it while it runs, and after it came back) and, at the end, `last.json`.
struct Progress<'a> {
    ctx: &'a Ctx<'a>,
    body: serde_json::Map<String, Value>,
}

impl<'a> Progress<'a> {
    fn new(ctx: &'a Ctx<'a>, plan: &Plan) -> Progress<'a> {
        let mut body = serde_json::Map::new();
        body.insert("v".into(), json!(1));
        body.insert("id".into(), json!(plan.id));
        body.insert("mode".into(), json!(plan.mode));
        body.insert("from".into(), json!(app_of_deb(&app_version(&plan.from))));
        body.insert("to".into(), json!(app_of_deb(&app_version(&plan.to))));
        body.insert("started_at".into(), json!(settings::stamp()));
        let mut p = Progress { ctx, body };
        p.phase("starting");
        p
    }
    fn set(&mut self, k: &str, v: Value) {
        self.body.insert(k.into(), v);
    }
    fn write(&self) {
        let text = Value::Object(self.body.clone()).to_string();
        let _ = crate::sys::write_atomic_owned(&self.ctx.paths.progress(), &text, 0o600, app_uid(self.ctx));
    }
    fn phase(&mut self, phase: &str) {
        self.body.insert("phase".into(), json!(phase));
        self.body.insert("updated_at".into(), json!(settings::stamp()));
        self.ctx.say(&format!("phase: {phase}"));
        self.write();
    }
    /// The end: `done`, `went_back` or `failed`, with the reason.
    fn end(&mut self, result: &str, reason: Option<&str>, lines: Vec<String>) {
        self.body.insert("phase".into(), json!("ended"));
        self.body.insert("result".into(), json!(result));
        if let Some(r) = reason {
            self.body.insert("reason".into(), json!(r));
        }
        if !lines.is_empty() {
            self.body.insert("journal".into(), json!(lines));
        }
        self.body.insert("ended_at".into(), json!(settings::stamp()));
        self.write();
        let text = Value::Object(self.body.clone()).to_string();
        let _ = crate::sys::write_atomic_owned(&self.ctx.paths.last(), &text, 0o600, app_uid(self.ctx));
        let _ = std::fs::remove_file(self.ctx.paths.pending());
    }
}

fn read_plan_request(ctx: &Ctx, req: &Request) -> Result<Plan> {
    let mode = req.mode.clone().ok_or_else(|| HelperError::invalid("mode", "missing"))?;
    if mode != "update" && mode != "go_back" {
        return Err(HelperError::invalid("mode", "not update or go_back"));
    }
    if req.targets.is_empty() || !req.targets.iter().any(|t| t.package == "skyctl") {
        return Err(HelperError::invalid("targets", "the app is not among the targets"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for Target { package, version } in &req.targets {
        if !seen.insert(package.clone()) {
            return Err(HelperError::invalid("targets", "a package twice"));
        }
        if !pkgs::is_package(package) {
            return Err(HelperError::invalid("package", "not a package of SkyCtl"));
        }
        if !pkgs::is_version(version) {
            return Err(HelperError::invalid("version", "not a version"));
        }
        // a version must be one the signed index lists, or the version of an installer kept (and still matching its recorded hash)
        if keep::kept_path(&ctx.paths, package, version).is_none() {
            pkgs::check_target(ctx, package, version)?;
        }
    }
    for g in &req.good {
        if !pkgs::is_version(g) {
            return Err(HelperError::invalid("good", "not a version"));
        }
    }
    match (mode.as_str(), req.restore.as_deref()) {
        ("update", None) | ("go_back", Some("copy" | "keep")) => {}
        ("go_back", None) => return Err(HelperError::invalid("restore", "going back says which settings: copy or keep")),
        _ => return Err(HelperError::invalid("restore", "not allowed here")),
    }
    let from = pkgs::installed(ctx);
    let cur = app_version(&from);
    if cur.is_empty() {
        return Err(HelperError::new("not_installed", "the app is not installed from a package"));
    }
    let to_app = req.targets.iter().find(|t| t.package == "skyctl").map(|t| t.version.clone()).unwrap_or_default();
    if to_app == cur {
        return Err(HelperError::new("same_version", "that version is already installed"));
    }
    let restore = if req.restore.as_deref() == Some("copy") { settings::newest_of(&ctx.paths, &app_of_deb(&to_app)).or_else(|| settings::newest_of(&ctx.paths, &to_app)) } else { None };
    Ok(Plan {
        id: req.id.clone().unwrap_or_else(|| "install".into()),
        mode,
        from,
        to: req.targets.iter().map(|t| (t.package.clone(), t.version.clone())).collect(),
        copy: None,
        restore,
    })
}

/// `apt-get install` of a set: kept installers where they exist and still match, the repository's `package=version` otherwise.
fn apt_install(ctx: &Ctx, set: &[(String, String)], allow_downgrades: bool) -> Result<()> {
    let mut args: Vec<String> = vec!["install".into(), "-y".into(), "--no-remove".into(), "-o".into(), "Dpkg::Options::=--force-confold".into(), "-o".into(), "Acquire::Retries=1".into(), "-o".into(), "Acquire::http::Timeout=30".into(), "-o".into(), "Acquire::https::Timeout=30".into()];
    if allow_downgrades {
        args.push("--allow-downgrades".into());
    }
    for (p, v) in set {
        match keep::kept_path(&ctx.paths, p, v) {
            Some(path) => args.push(path.to_string_lossy().to_string()),
            None => args.push(format!("{p}={v}")),
        }
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let o = ctx.runner.run("apt-get", &refs, Duration::from_secs(25 * 60));
    if o.ok() {
        return Ok(());
    }
    let t = o.text();
    if t.contains("Packages need to be removed but remove is disabled") || t.contains("remove is disabled") {
        return Err(HelperError::new("needs_removal", "apt would have to remove packages: that version cannot be installed over this set"));
    }
    if t.contains("Temporary failure resolving") || t.contains("Could not resolve") || t.contains("Failed to fetch") || o.timed_out {
        return Err(HelperError::new("offline", "the packages could not be downloaded"));
    }
    Err(HelperError::new("apt_failed", "apt-get install failed"))
}

#[derive(Debug, PartialEq)]
pub enum Health {
    Good,
    /// the new version did not answer in time
    NoAnswer,
    /// it answered and then stopped answering
    Unstable,
    /// its unit stopped or restarted
    Crashed,
}

impl Health {
    fn reason(&self) -> &'static str {
        match self {
            Health::Good => "good",
            Health::NoAnswer => "no_answer",
            Health::Unstable => "unstable",
            Health::Crashed => "crashed",
        }
    }
}

/// The check (decision 6 step 5): the version asked for answers `/api/hello`, and then stays up for `timing.stable`, its unit active and not restarted; all of it
/// within `timing.answer` of the call.
pub fn wait_healthy(ctx: &Ctx, expect_app_version: &str) -> Health {
    let p = ctx.probe;
    let start = p.now();
    let deadline = start + ctx.timing.answer;
    let want = app_of_deb(expect_app_version);
    loop {
        if p.hello_version().as_deref() == Some(want.as_str()) {
            break;
        }
        if p.now() >= deadline {
            return Health::NoAnswer;
        }
        p.sleep(ctx.timing.poll);
    }
    let (active, restarts0) = p.unit(ctx.runner);
    if !active {
        return Health::Crashed;
    }
    let up_since = p.now();
    while p.now() < up_since + ctx.timing.stable {
        if p.now() >= deadline {
            // the answer came too late to prove 60 seconds inside the window
            return Health::NoAnswer;
        }
        p.sleep(ctx.timing.poll);
        let (active, restarts) = p.unit(ctx.runner);
        if !active || restarts != restarts0 {
            return Health::Crashed;
        }
        if p.hello_version().as_deref() != Some(want.as_str()) {
            return Health::Unstable;
        }
    }
    Health::Good
}

fn journal_lines(ctx: &Ctx) -> Vec<String> {
    let o = ctx.runner.run("journalctl", &["-u", "skyctl.service", "-n", "30", "--no-pager", "-o", "cat"], Duration::from_secs(15));
    o.stdout.lines().rev().take(30).map(|l| l.chars().take(300).collect()).collect::<Vec<_>>().into_iter().rev().collect()
}

fn stop_app(ctx: &Ctx) {
    let _ = ctx.runner.run("systemctl", &["stop", "skyctl.service"], Duration::from_secs(200));
}

fn restart_app(ctx: &Ctx) {
    let _ = ctx.runner.run("systemctl", &["restart", "skyctl.service"], Duration::from_secs(200));
}

/// The way back after a failed check: previous set (kept installers first), the settings copy taken at the start, the app started, and a short wait to say
/// whether the old one answers. Returns whether it does.
fn way_back(ctx: &Ctx, plan: &Plan, progress: &mut Progress) -> bool {
    progress.phase("reverting");
    stop_app(ctx);
    if let Some(name) = &plan.copy {
        if let Some(c) = settings::list(&ctx.paths).into_iter().find(|c| &c.name == name) {
            if let Err(e) = settings::restore(ctx, &c) {
                ctx.say(&format!("the settings copy could not be put back: {e}"));
            }
        }
    }
    let mut ok = apt_install(ctx, &plan.from, true).is_ok();
    if !ok {
        // dpkg may have been stopped half way: finish it, then once more
        let _ = ctx.runner.run("dpkg", &["--configure", "-a"], Duration::from_secs(600));
        ok = apt_install(ctx, &plan.from, true).is_ok();
    }
    restart_app(ctx);
    ok && wait_healthy(ctx, &app_version(&plan.from)) == Health::Good
}

pub fn install(ctx: &Ctx, req: Option<&Request>) -> Result<Value> {
    let req = req.ok_or_else(|| HelperError::new("no_request", "there is no request"))?;
    let _one = Lock::take(&ctx.paths)?;
    let mut plan = read_plan_request(ctx, req)?;
    let mut progress = Progress::new(ctx, &plan);
    (|| -> Result<Value> {
        // 1. the settings, named after the version being left
        progress.phase("settings");
        let cur = app_of_deb(&app_version(&plan.from));
        plan.copy = Some(settings::take_copy(ctx, &cur)?);
        // 2. the installers of the set that is running (never fatal)
        progress.phase("keeping");
        let _ = keep::keep_set(ctx, &plan.from);
        let _ = keep::prune(ctx, &req.good);
        let _ = settings::write_index(ctx);
        let pending = json!({"v": 1, "id": plan.id, "mode": plan.mode, "from": set_json(&plan.from), "to": set_json(&plan.to), "copy": plan.copy, "started_at": settings::stamp()});
        crate::sys::write_atomic_owned(&ctx.paths.pending(), &pending.to_string(), 0o600, None)?;
        // going back with the old settings: the app is stopped while they are put back, so it never writes over them
        if let Some(c) = &plan.restore {
            progress.phase("restoring");
            stop_app(ctx);
            settings::restore(ctx, c)?;
        }
        // 3. download and install
        progress.phase("installing");
        let allow_down = plan.mode == "go_back";
        match apt_install(ctx, &plan.to, allow_down) {
            Ok(()) => {}
            Err(e) => {
                // apt stopped before or during the unpacking: the old set is what is there, or dpkg is half done
                let _ = ctx.runner.run("dpkg", &["--configure", "-a"], Duration::from_secs(600));
                let back = if plan.restore.is_some() || pkgs::installed(ctx) != plan.from {
                    way_back(ctx, &plan, &mut progress)
                } else {
                    if plan.restore.is_some() {
                        restart_app(ctx);
                    }
                    true
                };
                progress.end("failed", Some(e.code), Vec::new());
                let _ = back;
                return Err(e);
            }
        }
        // 4. the check
        progress.phase("checking");
        let h = wait_healthy(ctx, &app_version(&plan.to));
        if h == Health::Good {
            let _ = keep::prune(ctx, &req.good);
            let _ = settings::write_index(ctx);
            progress.end("done", None, Vec::new());
            return Ok(json!({"ok": true, "result": "done"}));
        }
        let lines = journal_lines(ctx);
        let back_ok = way_back(ctx, &plan, &mut progress);
        progress.set("back_ok", json!(back_ok));
        progress.end(if back_ok { "went_back" } else { "failed" }, Some(h.reason()), lines);
        Ok(json!({"ok": true, "result": if back_ok { "went_back" } else { "failed" }, "reason": h.reason()}))
    })()
}

/// `pin` and `unpin`: `apt-mark hold` or `unhold` for the SkyCtl packages that are installed.
pub fn pin(ctx: &Ctx, req: Option<&Request>, hold: bool) -> Result<Value> {
    req.ok_or_else(|| HelperError::new("no_request", "there is no request"))?;
    let _one = Lock::take(&ctx.paths)?;
    let names: Vec<String> = pkgs::installed(ctx).into_iter().map(|(p, _)| p).collect();
    if names.is_empty() {
        return Err(HelperError::new("not_installed", "the app is not installed from a package"));
    }
    let mut args: Vec<&str> = vec![if hold { "hold" } else { "unhold" }];
    args.extend(names.iter().map(String::as_str));
    let o = ctx.runner.run("apt-mark", &args, Duration::from_secs(60));
    if !o.ok() {
        return Err(HelperError::new("apt_failed", "apt-mark failed"));
    }
    ctx.say(&format!("{} {} packages", if hold { "held" } else { "released" }, names.len()));
    Ok(json!({"ok": true, "result": if hold { "pinned" } else { "unpinned" }, "packages": names}))
}

/// At boot: an install that a power cut stopped (`pending.json`). Finish dpkg, give the new set the same check, and put the old one back if it fails.
pub fn boot_check(ctx: &Ctx) -> Result<Value> {
    let Ok(text) = std::fs::read_to_string(ctx.paths.pending()) else { return Ok(json!({"ok": true, "result": "nothing_pending"})) };
    let _one = Lock::take(&ctx.paths)?;
    let v: Value = serde_json::from_str(&text).map_err(|_| HelperError::new("io", "pending.json is not readable"))?;
    let set = |k: &str| -> Vec<(String, String)> {
        v[k].as_array().map(|a| a.iter().filter_map(|e| Some((e["package"].as_str()?.to_string(), e["version"].as_str()?.to_string()))).filter(|(p, ver)| pkgs::is_package(p) && pkgs::is_version(ver)).collect()).unwrap_or_default()
    };
    let plan = Plan { id: v["id"].as_str().unwrap_or("boot").to_string(), mode: v["mode"].as_str().unwrap_or("update").to_string(), from: set("from"), to: set("to"), copy: v["copy"].as_str().filter(|c| !c.contains('/')).map(str::to_string), restore: None };
    if plan.from.is_empty() || plan.to.is_empty() {
        let _ = std::fs::remove_file(ctx.paths.pending());
        return Ok(json!({"ok": true, "result": "nothing_pending"}));
    }
    let mut progress = Progress::new(ctx, &plan);
    progress.phase("resuming");
    let _ = ctx.runner.run("dpkg", &["--configure", "-a"], Duration::from_secs(600));
    progress.phase("checking");
    let installed = pkgs::installed(ctx);
    let now_app = app_version(&installed);
    // which set is there: the target's (check it) or the old one (the power went before the unpacking: nothing was changed)
    if now_app == app_version(&plan.from) {
        progress.end("failed", Some("power_cut"), Vec::new());
        return Ok(json!({"ok": true, "result": "failed", "reason": "power_cut"}));
    }
    let h = wait_healthy(ctx, &app_version(&plan.to));
    if h == Health::Good {
        progress.end("done", None, Vec::new());
        return Ok(json!({"ok": true, "result": "done"}));
    }
    let lines = journal_lines(ctx);
    let back_ok = way_back(ctx, &plan, &mut progress);
    progress.set("back_ok", json!(back_ok));
    progress.end(if back_ok { "went_back" } else { "failed" }, Some(h.reason()), lines);
    Ok(json!({"ok": true, "result": if back_ok { "went_back" } else { "failed" }, "reason": h.reason()}))
}
