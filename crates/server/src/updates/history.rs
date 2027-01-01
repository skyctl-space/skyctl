//! What the box keeps about each version it has run (ADR 0098, decision 9): the person's note, *Marked good*, and what the server records by itself (when it
//! first ran, when it was left, how long it ran, how many times it started). One file in the state folder (`updates/history.json`, written by a temporary name
//! and a rename), outside every settings copy, so going back never loses a note, and in no package, so an update never touches it.

use super::version::Ver;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub good: bool,
    /// UTC, `2027-01-10T21:40:03Z`
    #[serde(default)]
    pub first_seen: Option<String>,
    #[serde(default)]
    pub left: Option<String>,
    /// seconds the server ran as this version
    #[serde(default)]
    pub seconds: u64,
    #[serde(default)]
    pub starts: u32,
    /// The version first ran while the clock was not set by a time server (a box with no clock battery starts on its image's date): `first_seen` waits
    /// until the clock is right and is then worked out from the time the version has run.
    #[serde(default, skip_serializing_if = "is_false")]
    pub first_pending: bool,
    /// The same for `left`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub left_pending: bool,
    /// An install of this version that did not come up (UTC, the helper's reason, whether the old version is back)
    #[serde(default)]
    pub failed: Option<Failed>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Failed {
    pub at: String,
    pub reason: String,
    pub went_back: bool,
}

/// The last time the box looked for updates (what apt knew then stays in apt's own lists).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Check {
    /// UTC
    pub at: String,
    /// `online`, `offline` or `failed`
    pub result: String,
    /// the helper's code for `failed`
    #[serde(default)]
    pub error: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct File {
    #[serde(default)]
    pub v: u32,
    /// Look for updates by itself once a day (owner's answer 2026-12-29: on by default). It only looks; it never installs.
    #[serde(default = "yes")]
    pub look_daily: bool,
    #[serde(default)]
    pub check: Option<Check>,
    /// the id of the last install whose end was written into the versions below (it is written once)
    #[serde(default)]
    pub last_install: String,
    /// when the set was pinned (UTC), while it is
    /// the id of the last install whose end the person dismissed
    #[serde(default)]
    pub dismissed_install: String,
    #[serde(default)]
    pub pinned_at: Option<String>,
    #[serde(default)]
    pub versions: BTreeMap<String, Entry>,
}

impl Default for File {
    fn default() -> Self {
        File { v: 0, look_daily: true, check: None, last_install: String::new(), dismissed_install: String::new(), pinned_at: None, versions: BTreeMap::new() }
    }
}

pub struct History {
    path: Option<PathBuf>,
    pub data: File,
}

impl History {
    /// The file of `<state>/updates/history.json`, or an empty history in memory (`None`). A file that cannot be read is an empty history and is
    /// left where it is until the first change, which writes a new one.
    pub fn open(path: Option<PathBuf>) -> History {
        let data = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<File>(&b).ok()).unwrap_or_default();
        History { path, data }
    }

    pub fn entry(&self, v: &Ver) -> Entry {
        self.data.versions.get(&v.to_string()).cloned().unwrap_or_default()
    }

    pub fn versions(&self) -> Vec<Ver> {
        self.data.versions.keys().filter_map(|k| Ver::parse(k)).collect()
    }

    pub fn edit(&mut self, v: &Ver, f: impl FnOnce(&mut Entry)) {
        f(self.data.versions.entry(v.to_string()).or_default());
        self.data.v = 1;
        self.save();
    }

    /// The server started as `current`: it has been seen, it started once more, and every other version that was running is left. With a clock that
    /// is not trusted (`synced` false) no date is written: the entry waits for `settle_clock`.
    pub fn started(&mut self, current: &Ver, now: &str, synced: bool) {
        let key = current.to_string();
        for (k, e) in self.data.versions.iter_mut() {
            if *k != key && (e.first_seen.is_some() || e.first_pending) && e.left.is_none() && !e.left_pending {
                if synced {
                    e.left = Some(now.to_string());
                } else {
                    e.left_pending = true;
                }
            }
        }
        let e = self.data.versions.entry(key).or_default();
        if e.first_seen.is_none() && !e.first_pending {
            if synced {
                e.first_seen = Some(now.to_string());
            } else {
                e.first_pending = true;
            }
        }
        e.left = None;
        e.left_pending = false;
        e.starts = e.starts.saturating_add(1);
        self.data.v = 1;
        self.save();
    }

    /// The clock is right now (`now`, UTC, RFC 3339): the dates that waited are written. A version's first run is `now` minus the time it has run; a
    /// leaving is `now` minus `since_start_s`, the time this process has run.
    pub fn settle_clock(&mut self, now: &str, since_start_s: u64) {
        let Ok(t) = chrono::DateTime::parse_from_rfc3339(now) else { return };
        let at = |back: u64| (t - chrono::Duration::seconds(back.min(i64::MAX as u64 / 4) as i64)).with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let mut changed = false;
        for e in self.data.versions.values_mut() {
            if e.first_pending {
                e.first_seen = Some(at(e.seconds));
                e.first_pending = false;
                changed = true;
            }
            if e.left_pending {
                e.left = Some(at(since_start_s));
                e.left_pending = false;
                changed = true;
            }
        }
        if changed {
            self.data.v = 1;
            self.save();
        }
    }

    pub fn set_look_daily(&mut self, on: bool) {
        self.data.look_daily = on;
        self.data.v = 1;
        self.save();
    }

    /// Forgets the last look and puts the switch back to its default (the browser tests' reset).
    pub fn forget_check(&mut self) {
        self.data.check = None;
        self.data.look_daily = true;
        self.save();
    }

    /// Writes the end of an install once: `failed` on the version that did not come up.
    pub fn record_install(&mut self, id: &str, target: &Ver, failed: Option<Failed>) {
        if self.data.last_install == id {
            return;
        }
        self.data.last_install = id.to_string();
        if let Some(f) = failed {
            self.data.versions.entry(target.to_string()).or_default().failed = Some(f);
        } else if let Some(e) = self.data.versions.get_mut(&target.to_string()) {
            e.failed = None;
        }
        self.data.v = 1;
        self.save();
    }

    pub fn set_dismissed(&mut self, id: &str) {
        self.data.dismissed_install = id.to_string();
        self.data.v = 1;
        self.save();
    }

    pub fn set_pinned(&mut self, at: Option<String>) {
        self.data.pinned_at = at;
        self.data.v = 1;
        self.save();
    }

    pub fn set_check(&mut self, c: Check) {
        self.data.check = Some(c);
        self.data.v = 1;
        self.save();
    }

    pub fn add_seconds(&mut self, current: &Ver, s: u64) {
        if let Some(e) = self.data.versions.get_mut(&current.to_string()) {
            e.seconds = e.seconds.saturating_add(s);
        }
        self.save();
    }

    fn save(&self) {
        let Some(p) = &self.path else { return };
        let write = || -> std::io::Result<()> {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            let tmp = p.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&self.data).unwrap_or_default())?;
            std::fs::rename(&tmp, p)
        };
        if let Err(e) = write() {
            log::warn!("updates: the history could not be written: {e}");
        }
    }
}
