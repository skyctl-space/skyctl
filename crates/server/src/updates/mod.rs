pub mod backend;
pub mod copies;
pub mod desktop;
pub mod history;
pub mod install;
pub mod notes;
pub mod routes;
pub mod version;

use backend::{Backend, Refreshed};
use history::{Check, History};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use version::{Ver, FLOOR};

/// How long after a look that found the network a daily look waits, and after one that did not (a field with no internet is looked at again sooner, quietly).
const EVERY_ONLINE_S: i64 = 24 * 3600;
const EVERY_OFFLINE_S: i64 = 3600;

pub struct Updates {
    /// the version this server is (`None`: a local build, which the page says is not installed from the repository)
    current: Mutex<Option<Ver>>,
    /// the text of the version in the status bar (`1.0.0-beta4`, or a local build's)
    shown: Mutex<String>,
    notes_dir: PathBuf,
    /// release notes of versions this box does not have yet, fetched when online
    notes_cache: Option<PathBuf>,
    desktop: Option<&'static str>,
    history: Mutex<History>,
    backend: Arc<dyn Backend>,
    sim: Option<Arc<backend::Sim>>,
    /// the versions the repository listed the last time apt was asked
    known: Mutex<Vec<Ver>>,
    checking: AtomicBool,
    /// the state folder (what a settings copy is compared with)
    state_dir: Option<PathBuf>,
    /// an install call of this process is running
    installing: AtomicBool,
    /// how this process's install ended when the helper refused it before it wrote any progress: `(id, code)`
    install_err: Mutex<Option<(String, String)>>,
    held_cache: Mutex<Option<(std::time::Instant, bool)>>,
    /// whether the computer's clock was set by a time server (a box with no clock battery starts on its image's date: no date is recorded until it is)
    clock_synced: Box<dyn Fn() -> bool + Send + Sync>,
    started_at: std::time::Instant,
}

impl Default for Updates {
    fn default() -> Self {
        Updates::new(&crate::status::build_version(), None, PathBuf::from("/nonexistent/skyctl-release-notes"), None, Arc::new(backend::Absent), None)
    }
}

/// A local build says `1.0.0-beta4 (local abc1234)` or `+dev`: never installed from the repository, so it has no version of its own.
fn running_of(version_text: &str) -> Option<Ver> {
    if version_text.contains("local") || version_text.contains('+') { None } else { Ver::parse(version_text) }
}

fn now_utc() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// A time server set the clock (`timedatectl`); where there is no such thing (a Mac, a test) the clock is taken as right.
fn system_clock_synced() -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    crate::runrec::boot_now().ntp_synced
}

fn age_s(at: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(at).ok().map(|t| (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds())
}

/// Why a look could not start.
#[derive(Debug, PartialEq)]
pub enum CheckRefused {
    /// this computer has no update helper
    Unavailable,
    /// one is running
    Busy,
}

impl Updates {
    pub fn new(version_text: &str, history_file: Option<PathBuf>, notes_dir: PathBuf, desktop: Option<&'static str>, backend: Arc<dyn Backend>, sim: Option<Arc<backend::Sim>>) -> Updates {
        // a local build says `1.0.0-beta4 (local abc1234)`: never installed from the repository, so no version of its own
        let current = running_of(version_text);
        let notes_cache = history_file.as_ref().and_then(|f| f.parent()).map(|d| d.join("notes"));
        Updates { current: Mutex::new(current), shown: Mutex::new(version_text.to_string()), notes_dir, notes_cache, desktop, history: Mutex::new(History::open(history_file)), backend, sim, known: Mutex::new(Vec::new()), checking: AtomicBool::new(false), state_dir: None, installing: AtomicBool::new(false), install_err: Mutex::new(None), held_cache: Mutex::new(None), clock_synced: Box::new(|| true), started_at: std::time::Instant::now() }
    }

    /// The one the server opens: `<state>/updates/history.json`, the notes of the package (`SKYCTL_RELEASE_NOTES_DIR` overrides the folder), and the helper of
    /// this computer (`SKYCTL_UPDATE_SIM=1`: the stand-in for the browser tests).
    pub fn open(state_dir: &Path, desktop: Option<&'static str>) -> Updates {
        let notes = std::env::var_os("SKYCTL_RELEASE_NOTES_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(notes::DEFAULT_DIR));
        let (backend, sim): (Arc<dyn Backend>, Option<Arc<backend::Sim>>) = if std::env::var("SKYCTL_UPDATE_SIM").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
            let s = Arc::new(backend::Sim::new());
            (s.clone(), Some(s))
        } else if let Some(system) = desktop {
            (Arc::new(desktop::Desktop::detect(state_dir, system)), None)
        } else {
            (Arc::from(backend::Real::detect()), None)
        };
        let mut u = Updates::new(&crate::status::build_version(), Some(state_dir.join("updates").join("history.json")), notes, desktop, backend, sim);
        u.state_dir = Some(state_dir.to_path_buf());
        u.clock_synced = Box::new(system_clock_synced);
        u.started();
        u.refresh_known();
        u
    }

    pub(super) fn cur(&self) -> Option<Ver> {
        *self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn shown(&self) -> String {
        self.shown.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The browser tests' stand-in for a box installed from a package: the running version is what the test says (only with `SKYCTL_UPDATE_SIM=1`).
    pub fn sim_running(&self, version: &str) {
        if self.sim.is_none() {
            return;
        }
        let v = Ver::parse(version);
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = v;
        *self.shown.lock().unwrap_or_else(|e| e.into_inner()) = version.to_string();
    }

    fn started(&self) {
        if let Some(c) = &self.cur() {
            self.hist().started(c, &now_utc(), (self.clock_synced)());
        }
    }

    /// Writes the dates that waited for a right clock, once it is right.
    fn settle_clock(&self) {
        if (self.clock_synced)() {
            self.hist().settle_clock(&now_utc(), self.started_at.elapsed().as_secs());
        }
    }

    fn hist(&self) -> std::sync::MutexGuard<'_, History> {
        self.history.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads what apt knows (no root, no network).
    pub fn refresh_known(&self) {
        let v = self.backend.versions();
        *self.known.lock().unwrap_or_else(|e| e.into_inner()) = v;
    }

    pub fn sim(&self) -> Option<&Arc<backend::Sim>> {
        self.sim.as_ref()
    }

    /// Counts the time the server runs as this version (a minute at a time) and, once a day, looks for updates by itself when the switch is on.
    pub fn spawn_tasks(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
            every.tick().await;
            let mut minute = 0u64;
            loop {
                every.tick().await;
                minute += 1;
                if let Some(c) = &me.cur() {
                    me.hist().add_seconds(c, 60);
                }
                me.observe_install();
                me.settle_clock();
                // the first look two minutes after the start, then every ten minutes it asks whether one is due
                if (minute == 2 || minute % 10 == 0) && me.look_due() {
                    let _ = me.start_check();
                }
            }
        });
    }

    /// A look is due: the switch is on, nothing is running, and the last one is old enough (a failed or offline one sooner).
    pub fn look_due(&self) -> bool {
        if self.cur().is_none() || !self.backend.available() || self.checking.load(Ordering::SeqCst) {
            return false;
        }
        let h = self.hist();
        if !h.data.look_daily {
            return false;
        }
        match &h.data.check {
            None => true,
            Some(c) => age_s(&c.at).map_or(true, |a| a >= if c.result == "online" { EVERY_ONLINE_S } else { EVERY_OFFLINE_S }),
        }
    }

    /// Starts a look in the background. Offline is a normal answer, not a failure.
    pub fn start_check(self: &Arc<Self>) -> Result<(), CheckRefused> {
        if !self.backend.available() {
            return Err(CheckRefused::Unavailable);
        }
        if self.checking.swap(true, Ordering::SeqCst) {
            return Err(CheckRefused::Busy);
        }
        let me = self.clone();
        let work = move || {
            me.check_now();
            me.checking.store(false, Ordering::SeqCst);
        };
        match tokio::runtime::Handle::try_current() {
            Ok(h) => {
                h.spawn_blocking(work);
            }
            Err(_) => {
                std::thread::spawn(work);
            }
        }
        Ok(())
    }

    /// The look itself (blocking): ask the helper, record how it went, read what apt now lists and fetch the note of a newer version.
    pub fn check_now(&self) {
        let (result, error) = match self.backend.refresh() {
            Ok(Refreshed::Online) => ("online", None),
            Ok(Refreshed::Offline) => ("offline", None),
            Err(f) => {
                log::warn!("updates: the look failed: {} ({})", f.code, f.detail);
                ("failed", Some(f.code))
            }
        };
        self.hist().set_check(Check { at: now_utc(), result: result.to_string(), error });
        self.refresh_known();
        if result == "online" {
            if let Some(l) = self.latest() {
                self.cache_notes(&l);
            }
        }
    }

    fn cache_notes(&self, v: &Ver) {
        let Some(dir) = &self.notes_cache else { return };
        if notes::read(&self.notes_dir, v).is_some() || notes::read(dir, v).is_some() {
            return;
        }
        if let Some(text) = self.backend.fetch_notes(v) {
            if text.len() <= 256 * 1024 {
                let _ = std::fs::create_dir_all(dir);
                let _ = std::fs::write(dir.join(format!("v{v}.md")), text);
            }
        }
    }

    fn notes_of(&self, v: &Ver) -> notes::Notes {
        notes::read(&self.notes_dir, v).or_else(|| self.notes_cache.as_deref().and_then(|d| notes::read(d, v))).unwrap_or_default()
    }

    /// The newest version the repository lists that is newer than the running one.
    pub fn latest(&self) -> Option<Ver> {
        let cur = self.cur()?;
        self.known.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().filter(|v| *v > cur).max()
    }

    /// The browser tests' reset: the simulated repository is empty and online again, and the box has never looked.
    pub fn sim_reset(&self) {
        if let Some(s) = &self.sim {
            *s.s.lock().unwrap_or_else(|e| e.into_inner()) = backend::Sim::new().s.into_inner().unwrap_or_else(|e| e.into_inner());
            let real = crate::status::build_version();
            *self.current.lock().unwrap_or_else(|e| e.into_inner()) = running_of(&real);
            *self.shown.lock().unwrap_or_else(|e| e.into_inner()) = real;
        }
        self.hist().forget_check();
        *self.install_err.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.forget_held();
        self.refresh_known();
    }

    pub fn set_look_daily(&self, on: bool) {
        self.hist().set_look_daily(on);
    }

    /// The versions the page lists: the notes of the package and the history from the floor on, and the running one. Newest first.
    pub fn listed(&self) -> Vec<Ver> {
        let h = self.hist();
        self.listed_raw(&h)
    }

    pub(super) fn listed_raw(&self, h: &History) -> Vec<Ver> {
        let known: Vec<Ver> = self.known.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut v: Vec<Ver> = notes::list(&self.notes_dir).into_iter().chain(h.versions()).chain(known).filter(|v| *v >= FLOOR).chain(self.cur()).collect();
        v.sort();
        v.dedup();
        v.reverse();
        v
    }

    pub fn view(&self) -> Value {
        self.observe_install();
        let kept = self.kept_versions();
        let versions: Vec<Value> = self
            .listed()
            .iter()
            .map(|v| {
                let e = self.hist().entry(v);
                let n = self.notes_of(v);
                let older = self.cur().is_some_and(|c| *v < c);
                json!({
                    "version": v.to_string(), "running": Some(*v) == self.cur(), "good": e.good, "note": e.note,
                    "first_seen": e.first_seen, "left": e.left, "hours": (e.seconds as f64 / 360.0).round() / 10.0, "starts": e.starts,
                    "in_short": n.in_short, "before": n.before,
                    "installable": Some(*v) != self.cur() && self.installable(v), "kept": kept.contains(v),
                    "failed": e.failed.as_ref().map(|f| json!({"at": f.at, "reason": f.reason, "went_back": f.went_back})),
                    "undo": if older { self.undo_of(v) } else { None },
                })
            })
            .collect();
        let (look_daily, check) = {
            let h = self.hist();
            (h.data.look_daily, h.data.check.clone())
        };
        let latest = self.latest();
        let available = latest.is_some();
        let state = if self.cur().is_none() {
            "local"
        } else if available {
            "available"
        } else if check.is_some() {
            "up_to_date"
        } else {
            "unknown"
        };
        let latest_notes = latest.map(|l| {
            let n = self.notes_of(&l);
            json!({"version": l.to_string(), "in_short": n.in_short, "before": n.before})
        });
        let pin_at = self.hist().data.pinned_at.clone();
        let held = self.cur().is_some() && self.held();
        json!({
            "version": self.shown(), "local_build": self.cur().is_none(), "platform": self.desktop.unwrap_or("linux"),
            "floor": FLOOR.to_string(), "state": state, "versions": versions,
            "can_install": self.cur().is_some() && self.backend.can_install(),
            "install": self.install_view(),
            "pin": {"on": held, "at": if held { pin_at } else { None }},
            "go_back": self.go_back_target().map(|v| v.to_string()),
            "check": {
                "can": self.cur().is_some() && self.backend.available(), "backend": self.backend.name(),
                "state": if self.checking.load(Ordering::SeqCst) { "checking" } else { "idle" },
                "last_at": check.as_ref().map(|c| c.at.clone()), "last_result": check.as_ref().map(|c| c.result.clone()), "last_error": check.as_ref().and_then(|c| c.error.clone()),
                "auto": look_daily, "latest": latest.map(|l| l.to_string()), "available": available, "latest_notes": latest_notes,
            },
        })
    }

    /// `Err(())`: not a version the page lists.
    pub fn set(&self, version: &str, note: Option<&str>, good: Option<bool>) -> Result<(), ()> {
        let v = Ver::parse(version).filter(|v| version == v.to_string()).ok_or(())?;
        if !self.listed().contains(&v) {
            return Err(());
        }
        self.hist().edit(&v, |e| {
            if let Some(n) = note {
                e.note = skyctl_core::clean_text(n, skyctl_core::TextLimit::NOTE);
            }
            if let Some(g) = good {
                e.good = g;
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-upd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_list_starts_at_the_floor_and_has_the_running_version() {
        let d = dir("list");
        for v in ["1.0.0-beta4", "1.0.0-beta5", "1.0.1"] {
            std::fs::write(d.join(format!("v{v}.md")), "## In short\n\nx\n").unwrap();
        }
        let u = Updates::new("1.0.1", None, d.clone(), None, Arc::new(backend::Absent), None);
        let l: Vec<String> = u.listed().iter().map(|v| v.to_string()).collect();
        assert_eq!(l, ["1.0.1", "1.0.0-beta5"]);
        // a running version below the floor is still listed (it can carry a note)
        let u = Updates::new("1.0.0-beta4", None, d.clone(), None, Arc::new(backend::Absent), None);
        assert_eq!(u.listed().len(), 3);
        assert!(u.view()["versions"].as_array().unwrap().iter().any(|v| v["version"] == "1.0.0-beta4" && v["running"] == true));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_local_build_has_no_version_of_its_own() {
        let u = Updates::new("1.0.0-beta4 (local abc1234)", None, PathBuf::from("/nonexistent"), None, Arc::new(backend::Absent), None);
        assert!(u.view()["local_build"] == true && u.listed().is_empty());
    }

    #[test]
    fn notes_and_good_are_kept_across_a_restart_and_only_for_listed_versions() {
        let d = dir("keep");
        let f = d.join("updates").join("history.json");
        let u = Updates::new("1.0.1", Some(f.clone()), d.clone(), None, Arc::new(backend::Absent), None);
        u.started();
        u.set("1.0.1", Some("  flip   fine\u{200b} "), Some(true)).unwrap();
        assert_eq!(u.set("1.0.2", Some("x"), None), Err(()));
        assert_eq!(u.set("1.0.1; rm", Some("x"), None), Err(()));
        assert_eq!(u.set("1.0.01", Some("x"), None), Err(()));
        let again = Updates::new("1.0.1", Some(f), d.clone(), None, Arc::new(backend::Absent), None);
        again.started();
        let v = again.view();
        let e = &v["versions"][0];
        assert_eq!((e["note"].as_str(), e["good"].as_bool(), e["starts"].as_u64()), (Some("flip fine"), Some(true), Some(2)));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_new_version_leaves_the_old_one() {
        let d = dir("left");
        let f = d.join("h.json");
        Updates::new("1.0.0-beta5", Some(f.clone()), d.clone(), None, Arc::new(backend::Absent), None).started();
        let u = Updates::new("1.0.1", Some(f), d.clone(), None, Arc::new(backend::Absent), None);
        u.started();
        let v = u.view();
        let old = v["versions"].as_array().unwrap().iter().find(|x| x["version"] == "1.0.0-beta5").unwrap();
        assert!(old["left"].is_string() && old["first_seen"].is_string());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_first_run_on_an_unset_clock_gets_its_date_when_the_clock_is_right() {
        let d = dir("clock");
        let f = d.join("h.json");
        let mut u = Updates::new("1.0.0-beta5", Some(f), d.clone(), None, Arc::new(backend::Absent), None);
        u.clock_synced = Box::new(|| false);
        u.started();
        let first = |u: &Updates| u.view()["versions"][0]["first_seen"].clone();
        assert!(first(&u).is_null(), "no date from an unset clock");
        u.settle_clock();
        assert!(first(&u).is_null(), "still not right");
        u.hist().data.versions.get_mut("1.0.0-beta5").unwrap().seconds = 7200;
        u.clock_synced = Box::new(|| true);
        u.settle_clock();
        let got = first(&u);
        let t = chrono::DateTime::parse_from_rfc3339(got.as_str().expect("a date after the sync")).unwrap();
        let back = (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds();
        assert!((7199..=7210).contains(&back), "the version has run two hours: {back}");
        std::fs::remove_dir_all(d).ok();
    }

    fn sim_box(name: &str, version: &str) -> (Arc<Updates>, Arc<backend::Sim>, PathBuf) {
        let d = dir(name);
        let sim = Arc::new(backend::Sim::new());
        let u = Arc::new(Updates::new(version, Some(d.join("updates").join("history.json")), d.join("notes"), None, sim.clone(), Some(sim.clone())));
        (u, sim, d)
    }

    #[test]
    fn a_look_finds_a_newer_version_and_remembers_when_it_looked() {
        let (u, sim, d) = sim_box("look", "1.0.1");
        assert_eq!(u.view()["state"], "unknown");
        sim.set(&json!({"versions": ["1.0.0", "1.0.1", "1.0.2"], "notes": {"1.0.2": "## In short\n\nThe flip is steadier.\n\n## Before you update\n\nStop tracking first.\n"}}));
        u.check_now();
        let v = u.view();
        assert_eq!((v["state"].as_str(), v["check"]["latest"].as_str(), v["check"]["last_result"].as_str()), (Some("available"), Some("1.0.2"), Some("online")));
        assert_eq!(v["check"]["latest_notes"]["in_short"], "The flip is steadier.");
        assert_eq!(v["check"]["latest_notes"]["before"], "Stop tracking first.");
        // when the newest version is the running one the box is up to date
        sim.set(&json!({"versions": ["1.0.1"]}));
        u.check_now();
        assert_eq!(u.view()["state"], "up_to_date");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn offline_is_quiet_and_keeps_what_the_box_knew() {
        let (u, sim, d) = sim_box("offline", "1.0.1");
        sim.set(&json!({"versions": ["1.0.1", "1.0.2"]}));
        u.check_now();
        sim.set(&json!({"online": false}));
        u.check_now();
        let v = u.view();
        // what apt knew at the last look is still offered, and the look says offline, not failed
        assert_eq!((v["check"]["last_result"].as_str(), v["check"]["last_error"].is_null(), v["check"]["latest"].as_str()), (Some("offline"), true, Some("1.0.2")));
        sim.set(&json!({"online": true, "fail": "bad_signature"}));
        u.check_now();
        let v = u.view();
        assert_eq!((v["check"]["last_result"].as_str(), v["check"]["last_error"].as_str()), (Some("failed"), Some("bad_signature")));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_daily_look_is_due_by_the_switch_and_the_age_of_the_last_one() {
        let (u, _sim, d) = sim_box("due", "1.0.1");
        assert!(u.look_due(), "never looked: due");
        u.check_now();
        assert!(!u.look_due(), "looked a moment ago");
        u.hist().set_check(Check { at: "2020-01-01T00:00:00Z".into(), result: "online".into(), error: None });
        assert!(u.look_due(), "a look from long ago is due");
        u.set_look_daily(false);
        assert!(!u.look_due(), "the switch is off");
        assert_eq!(u.view()["check"]["auto"], false);
        // an offline look is repeated sooner than an online one
        u.set_look_daily(true);
        let two_h = (chrono::Utc::now() - chrono::Duration::hours(2)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        u.hist().set_check(Check { at: two_h.clone(), result: "online".into(), error: None });
        assert!(!u.look_due());
        u.hist().set_check(Check { at: two_h, result: "offline".into(), error: None });
        assert!(u.look_due());
        // a local build is never looked for
        let local = Updates::new("1.0.1 (local abc)", None, d.clone(), None, Arc::new(backend::Sim::new()), None);
        assert!(!local.look_due());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_second_look_while_one_runs_is_refused_and_a_box_without_the_helper_cannot_look() {
        let (u, _sim, d) = sim_box("busy", "1.0.1");
        u.checking.store(true, Ordering::SeqCst);
        assert_eq!(u.start_check(), Err(CheckRefused::Busy));
        let none = Arc::new(Updates::default());
        assert_eq!(none.start_check(), Err(CheckRefused::Unavailable));
        assert_eq!(none.view()["check"]["can"], false);
        std::fs::remove_dir_all(d).ok();
    }

    fn until(what: &str, mut f: impl FnMut() -> bool) {
        let t = std::time::Instant::now();
        while !f() {
            assert!(t.elapsed() < std::time::Duration::from_secs(10), "waited for {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn sim_pkg(name: &str, running: &str, versions: &[&str]) -> (Arc<Updates>, Arc<backend::Sim>, PathBuf) {
        let (u, sim, d) = sim_box(name, running);
        sim.set(&json!({"versions": versions}));
        u.refresh_known();
        (u, sim, d)
    }

    fn asked(sim: &backend::Sim) -> Vec<Value> {
        sim.s.lock().unwrap().asked.clone()
    }

    #[test]
    fn an_update_goes_to_the_helper_and_holds_the_lock_until_it_ends() {
        use install::Refused;
        let (u, sim, d) = sim_pkg("inst", "1.0.1", &["1.0.0", "1.0.1", "1.0.2"]);
        let id = u.begin_install("update", "1.0.2", None, None).expect("accepted");
        until("the helper was asked", || !asked(&sim).is_empty());
        assert_eq!(asked(&sim)[0]["version"], "1.0.2");
        assert_eq!(asked(&sim)[0]["mode"], "update");
        until("the call ended", || !u.installing.load(Ordering::SeqCst));
        // the helper's progress says it is installing: the lock holds, a second install is refused, and the page shows the phase
        assert!(u.lock_active());
        assert_eq!(u.begin_install("update", "1.0.2", None, None), Err(Refused::Already));
        let v = u.view();
        assert_eq!((v["install"]["phase"].as_str(), v["install"]["to"].as_str()), (Some("installing"), Some("1.0.2")));
        // the new version did not come up: the old one is back; the lock is gone, the version is marked, once
        sim.set(&json!({"progress": {"v": 1, "id": id, "mode": "update", "phase": "ended", "result": "went_back", "reason": "no_answer", "from": "1.0.1", "to": "1.0.2", "ended_at": "20270112T214000Z", "back_ok": true}}));
        assert!(!u.lock_active());
        let v = u.view();
        let row = v["versions"].as_array().unwrap().iter().find(|r| r["version"] == "1.0.2").unwrap();
        assert_eq!((row["failed"]["reason"].as_str(), row["failed"]["went_back"].as_bool()), (Some("no_answer"), Some(true)));
        assert_eq!(row["failed"]["at"], "2027-01-12T21:40:00Z");
        // dismissing it clears the notice and keeps the line in the history
        u.dismiss_install();
        assert!(u.view()["install"].is_null());
        assert!(u.view()["versions"].as_array().unwrap().iter().any(|r| r["version"] == "1.0.2" && r["failed"].is_object()));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn nothing_is_sent_that_the_rules_do_not_allow() {
        use install::Refused::*;
        let (u, sim, d) = sim_pkg("rules", "1.0.1", &["0.31.0", "1.0.0-beta4", "1.0.0-beta5", "1.0.0", "1.0.1", "1.0.2"]);
        assert_eq!(u.begin_install("update", "1.0.2", None, Some("a recording or calibration is running".into())), Err(Busy("a recording or calibration is running".into())));
        assert_eq!(u.begin_install("update", "1.0.0", None, None), Err(Direction));
        assert_eq!(u.begin_install("update", "1.0.1", None, None), Err(Direction));
        assert_eq!(u.begin_install("go_back", "1.0.2", Some("keep"), None), Err(Direction));
        // below the first version that has the page: only from a terminal
        assert_eq!(u.begin_install("go_back", "1.0.0-beta4", Some("keep"), None), Err(BelowFloor));
        assert_eq!(u.begin_install("update", "9.9.9", None, None), Err(UnknownVersion));
        assert_eq!(u.begin_install("update", "1.0.2; rm -rf /", None, None), Err(UnknownVersion));
        assert_eq!(u.begin_install("update", "1.0.2-1", None, None), Err(UnknownVersion), "only the page's own spelling");
        // pinned: nothing installs or goes back
        u.set_pin(true, None).unwrap();
        assert!(u.view()["pin"]["on"].as_bool().unwrap());
        assert_eq!(u.begin_install("update", "1.0.2", None, None), Err(Pinned));
        assert_eq!(u.begin_install("go_back", "1.0.0", Some("copy"), None), Err(Pinned));
        u.set_pin(false, None).unwrap();
        assert!(!u.view()["pin"]["on"].as_bool().unwrap());
        // pinning is refused while something runs
        assert!(matches!(u.set_pin(true, Some("a run is in progress".into())), Err(install::PinRefused::Refused(Busy(_)))));
        assert!(asked(&sim).iter().all(|a| a["verb"] != "install"), "{:?}", asked(&sim));
        // a local build and a box with no helper cannot install at all
        let local = Arc::new(Updates::new("1.0.1 (local abc)", None, d.clone(), None, Arc::new(backend::Sim::new()), None));
        assert_eq!(local.begin_install("update", "1.0.2", None, None), Err(Unavailable));
        let none = Arc::new(Updates::new("1.0.1", None, d.clone(), None, Arc::new(backend::Absent), None));
        assert_eq!(none.begin_install("update", "1.0.2", None, None), Err(Unavailable));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn going_back_names_the_newest_good_version_else_the_one_before_and_says_what_the_settings_undo() {
        let (u, sim, d) = sim_pkg("back", "1.0.3", &["1.0.0", "1.0.1", "1.0.2", "1.0.3"]);
        for v in ["1.0.0", "1.0.1", "1.0.2"] {
            std::fs::create_dir_all(d.join("notes")).unwrap(); std::fs::write(d.join("notes").join(format!("v{v}.md")), "## In short\n\nx\n").unwrap();
        }
        // nothing marked good: the one before
        assert_eq!(u.go_back_target().map(|v| v.to_string()), Some("1.0.2".into()));
        // the newest good one wins over the nearest
        u.hist().edit(&Ver::parse("1.0.1").unwrap(), |e| e.good = true);
        assert_eq!(u.go_back_target().map(|v| v.to_string()), Some("1.0.1".into()));
        // what the copy of 1.0.2 undoes, against the files of the state folder
        let state = d.join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("skyctl.json"), r#"{"box":{"mode":"deepsky"}}"#).unwrap();
        let mut u2 = Updates::new("1.0.3", None, d.join("notes"), None, sim.clone(), Some(sim.clone()));
        u2.state_dir = Some(state.clone());
        let u2 = Arc::new(u2);
        sim.set(&json!({"copies": {"v": 1, "kept": ["1.0.2"], "copies": [{"name": "1.0.2-a", "version": "1.0.2", "taken_at": "20270110T000000Z", "files": {"skyctl.json": {"size": 1, "sha256": "old", "sections": {"box": "h"}}}}]}}));
        u2.refresh_known();
        let undo = u2.undo_of(&Ver::parse("1.0.2").unwrap()).unwrap();
        assert_eq!((undo["files"].clone(), undo["sections"].clone()), (json!(["skyctl.json"]), json!(["box"])));
        assert!(u2.undo_of(&Ver::parse("1.0.1").unwrap()).is_none(), "no copy was taken when 1.0.1 was left");
        // a kept installer makes a version installable with no network
        assert!(u2.installable(&Ver::parse("1.0.2").unwrap()));
        std::fs::remove_dir_all(d).ok();
    }
}

/// While an update is being installed, starting a recording, a run or a Go to is refused (ADR 0098, decision 3). The lock is held from the press until the new
/// version answers (or the old one is back), also across the restart: the new process reads the helper's progress file.
pub async fn lock_layer(axum::extract::State(u): axum::extract::State<Arc<Updates>>, req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    use axum::http::Method;
    const STARTS: &[&str] = &[
        "/api/capture/single", "/api/capture/sequence", "/api/capture/bursts", "/api/capture/lanes", "/api/capture/flats", "/api/capture/darks", "/api/capture/flat-darks",
        "/api/capture/prominence", "/api/capture/last-exposure", "/api/run", "/api/night/plan", "/api/night/recentre", "/api/night/autofocus", "/api/mount/goto",
        "/api/mount/goto-sun", "/api/mount/slew", "/api/mount/flip", "/api/mount/unpark", "/api/mount/home", "/api/mount/search-home",
    ];
    if req.method() == Method::POST && STARTS.contains(&req.uri().path()) && u.lock_active() {
        return crate::access_http::deny(axum::http::StatusCode::CONFLICT, "error.updates.locked", &[]);
    }
    next.run(req).await
}
