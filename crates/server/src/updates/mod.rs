//! Updates, going back, pin and notes (ADR 0098). This slice: the history and the notes (what the box knows about each version it ran, the person's note and
//! *Marked good*), the list of versions the page shows with the release notes, and the two routes. Looking for updates and installing come with the next slices.

pub mod history;
pub mod notes;
pub mod routes;
pub mod version;

use history::History;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use version::{Ver, FLOOR};

pub struct Updates {
    /// the version this server is (`None`: a local build, which the page says is not installed from the repository)
    current: Option<Ver>,
    /// the text of the version in the status bar (`1.0.0-beta4`, or a local build's)
    shown: String,
    notes_dir: PathBuf,
    desktop: Option<&'static str>,
    history: Mutex<History>,
}

impl Default for Updates {
    fn default() -> Self {
        Updates::new(&crate::status::build_version(), None, PathBuf::from("/nonexistent/skyctl-release-notes"), None)
    }
}

fn now_utc() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl Updates {
    pub fn new(version_text: &str, history_file: Option<PathBuf>, notes_dir: PathBuf, desktop: Option<&'static str>) -> Updates {
        // a local build says `1.0.0-beta4 (local abc1234)`: never installed from the repository, so no version of its own
        let current = if version_text.contains("local") || version_text.contains('+') { None } else { Ver::parse(version_text) };
        Updates { current, shown: version_text.to_string(), notes_dir, desktop, history: Mutex::new(History::open(history_file)) }
    }

    /// The one the server opens: `<state>/updates/history.json`, the notes of the package (`SKYCTL_RELEASE_NOTES_DIR` overrides the folder).
    pub fn open(state_dir: &Path, desktop: Option<&'static str>) -> Updates {
        let notes = std::env::var_os("SKYCTL_RELEASE_NOTES_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(notes::DEFAULT_DIR));
        let u = Updates::new(&crate::status::build_version(), Some(state_dir.join("updates").join("history.json")), notes, desktop);
        u.started();
        u
    }

    fn started(&self) {
        if let Some(c) = &self.current {
            self.history.lock().unwrap_or_else(|e| e.into_inner()).started(c, &now_utc());
        }
    }

    /// Counts the time the server runs as this version: a minute at a time, from a task.
    pub fn spawn_clock(self: &std::sync::Arc<Self>) {
        let me = self.clone();
        let Some(_) = me.current else { return };
        tokio::spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
            every.tick().await;
            loop {
                every.tick().await;
                if let Some(c) = &me.current {
                    me.history.lock().unwrap_or_else(|e| e.into_inner()).add_seconds(c, 60);
                }
            }
        });
    }

    /// The versions the page lists: the notes of the package and the history from the floor on, and the running one. Newest first.
    pub fn listed(&self) -> Vec<Ver> {
        let h = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<Ver> = notes::list(&self.notes_dir).into_iter().chain(h.versions()).filter(|v| *v >= FLOOR).chain(self.current).collect();
        v.sort();
        v.dedup();
        v.reverse();
        v
    }

    pub fn view(&self) -> Value {
        let versions: Vec<Value> = self
            .listed()
            .iter()
            .map(|v| {
                let e = self.history.lock().unwrap_or_else(|e| e.into_inner()).entry(v);
                let n = notes::read(&self.notes_dir, v).unwrap_or_default();
                json!({
                    "version": v.to_string(), "running": Some(*v) == self.current, "good": e.good, "note": e.note,
                    "first_seen": e.first_seen, "left": e.left, "hours": (e.seconds as f64 / 360.0).round() / 10.0, "starts": e.starts,
                    "in_short": n.in_short, "before": n.before,
                })
            })
            .collect();
        json!({
            "version": self.shown, "local_build": self.current.is_none(), "platform": self.desktop.unwrap_or("linux"),
            "floor": FLOOR.to_string(), "versions": versions,
        })
    }

    /// `Err(())`: not a version the page lists.
    pub fn set(&self, version: &str, note: Option<&str>, good: Option<bool>) -> Result<(), ()> {
        let v = Ver::parse(version).filter(|v| version == v.to_string()).ok_or(())?;
        if !self.listed().contains(&v) {
            return Err(());
        }
        self.history.lock().unwrap_or_else(|e| e.into_inner()).edit(&v, |e| {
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
        let u = Updates::new("1.0.1", None, d.clone(), None);
        let l: Vec<String> = u.listed().iter().map(|v| v.to_string()).collect();
        assert_eq!(l, ["1.0.1", "1.0.0-beta5"]);
        // a running version below the floor is still listed (it can carry a note)
        let u = Updates::new("1.0.0-beta4", None, d.clone(), None);
        assert_eq!(u.listed().len(), 3);
        assert!(u.view()["versions"].as_array().unwrap().iter().any(|v| v["version"] == "1.0.0-beta4" && v["running"] == true));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_local_build_has_no_version_of_its_own() {
        let u = Updates::new("1.0.0-beta4 (local abc1234)", None, PathBuf::from("/nonexistent"), None);
        assert!(u.view()["local_build"] == true && u.listed().is_empty());
    }

    #[test]
    fn notes_and_good_are_kept_across_a_restart_and_only_for_listed_versions() {
        let d = dir("keep");
        let f = d.join("updates").join("history.json");
        let u = Updates::new("1.0.1", Some(f.clone()), d.clone(), None);
        u.started();
        u.set("1.0.1", Some("  flip   fine\u{200b} "), Some(true)).unwrap();
        assert_eq!(u.set("1.0.2", Some("x"), None), Err(()));
        assert_eq!(u.set("1.0.1; rm", Some("x"), None), Err(()));
        assert_eq!(u.set("1.0.01", Some("x"), None), Err(()));
        let again = Updates::new("1.0.1", Some(f), d.clone(), None);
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
        Updates::new("1.0.0-beta5", Some(f.clone()), d.clone(), None).started();
        let u = Updates::new("1.0.1", Some(f), d.clone(), None);
        u.started();
        let v = u.view();
        let old = v["versions"].as_array().unwrap().iter().find(|x| x["version"] == "1.0.0-beta5").unwrap();
        assert!(old["left"].is_string() && old["first_seen"].is_string());
        std::fs::remove_dir_all(d).ok();
    }
}
