//! Installing, going back and pinning from the page (ADR 0098, decisions 2, 3, 6, 7 and 8): the server's side. It decides whether a request may go to the
//! helper (a version the repository or a kept installer has, in the right direction, not pinned, nothing running that an update would interrupt), starts it on
//! a thread, and shows the helper's progress file. Whatever the helper decides again, it decides itself: this is the first check, not the only one.

use super::backend::{Fail, InstallRequest};
use super::history::Failed;
use super::version::{Ver, FLOOR};
use super::Updates;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Why a request was not sent to the helper.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// this computer cannot install (a local build, a Mac, a Windows PC without the shell, no helper)
    Unavailable,
    Pinned,
    /// something runs that an update would interrupt: the words for the person
    Busy(String),
    /// an install is running already
    Already,
    /// not a version this box can install (not listed by the repository, no kept installer)
    UnknownVersion,
    /// an update goes to a newer version, going back to an older one
    Direction,
    /// going back below the first version that has this page
    BelowFloor,
}

/// `20261230T031500Z` (the helper's stamps) as seconds before now.
fn stamp_age_s(s: &str) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%SZ").ok()?;
    Some((chrono::Utc::now().naive_utc() - t).num_seconds())
}

fn rfc3339_of(stamp: &str) -> Option<String> {
    let t = chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%dT%H%M%SZ").ok()?;
    Some(t.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// An install that has not ended for this long is not running any more (the box lost power, the helper was killed): it no longer holds the update lock.
const STALE_S: i64 = 3 * 3600;
/// How long the end of an install stays on the page (the person can dismiss it sooner).
const SHOW_END_S: i64 = 14 * 24 * 3600;

impl Updates {
    /// What the helper says it is doing, with what this process knows added (an install the helper refused before it began). Only what the page shows: the
    /// phase, the versions, the end and its reason, never a path.
    pub fn install_view(&self) -> Option<Value> {
        let mut p = self.backend.progress();
        let err = self.install_err.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if p.is_none() {
            // the helper refused (or never started) before it wrote any progress
            let (id, code) = err?;
            return Some(json!({"id": id, "phase": "ended", "result": "refused", "reason": code}));
        }
        let v = p.as_mut()?;
        let id = v["id"].as_str().unwrap_or_default().to_string();
        let ended = v["phase"] == "ended";
        let age = v[if ended { "ended_at" } else { "updated_at" }].as_str().and_then(stamp_age_s);
        if ended {
            if self.hist().data.dismissed_install == id || age.is_some_and(|a| a > SHOW_END_S) {
                return None;
            }
        } else if age.is_some_and(|a| a > STALE_S) {
            return None;
        }
        // keep only what the page shows
        let mut out = json!({});
        for k in ["id", "mode", "phase", "from", "to", "started_at", "ended_at", "result", "reason", "back_ok", "journal"] {
            if !v[k].is_null() {
                out[k] = v[k].clone();
            }
        }
        if let Some((eid, code)) = err {
            if eid == id && out["result"].is_null() {
                out["phase"] = json!("ended");
                out["result"] = json!("refused");
                out["reason"] = json!(code);
            }
        }
        Some(out)
    }

    /// True from the press until the new version answers (and the way back, if it came to that): starting a recording, a run or a Go to is refused meanwhile.
    pub fn lock_active(&self) -> bool {
        if self.installing.load(Ordering::SeqCst) {
            return true;
        }
        self.install_view().is_some_and(|v| v["phase"] != "ended")
    }

    /// Writes the end of an install into the history, once: the version that did not come up.
    pub fn observe_install(&self) {
        let Some(v) = self.install_view() else { return };
        if v["phase"] != "ended" {
            return;
        }
        let (Some(id), Some(to)) = (v["id"].as_str(), v["to"].as_str().and_then(Ver::parse)) else { return };
        let failed = match v["result"].as_str() {
            Some("done") | None => None,
            Some(r) => Some(Failed { at: v["ended_at"].as_str().and_then(rfc3339_of).unwrap_or_default(), reason: v["reason"].as_str().unwrap_or(r).to_string(), went_back: r == "went_back" }),
        };
        self.hist().record_install(id, &to, failed);
    }

    /// `apt-mark showhold`, asked at most every few seconds.
    pub fn held(&self) -> bool {
        let mut c = self.held_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, h)) = *c {
            if at.elapsed() < Duration::from_secs(5) {
                return h;
            }
        }
        let h = self.backend.held();
        *c = Some((Instant::now(), h));
        h
    }

    pub(super) fn forget_held(&self) {
        *self.held_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// The versions that have a kept installer: what the helper says in `copies.json`.
    pub fn kept_versions(&self) -> Vec<Ver> {
        let c = self.backend.copies();
        c["kept"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).filter_map(Ver::parse).collect()).unwrap_or_default()
    }

    /// A version this box can install: the repository lists it (as of the last look) or an installer of it is kept.
    pub fn installable(&self, v: &Ver) -> bool {
        self.known.lock().unwrap_or_else(|e| e.into_inner()).contains(v) || self.kept_versions().contains(v)
    }

    /// Where *Go back* points first: the newest version below the running one that is marked good, else the one just before it (decision 7).
    pub fn go_back_target(&self) -> Option<Ver> {
        let cur = self.cur()?;
        let h = self.hist();
        let mut older: Vec<Ver> = self.listed_raw(&h).into_iter().filter(|v| *v < cur && *v >= FLOOR).filter(|v| self.installable(v)).collect();
        older.sort();
        older.reverse();
        older.iter().find(|v| h.entry(v).good).or_else(|| older.first()).copied()
    }

    /// What going back to `v` with the settings of that version would undo: the files and the sections of `skyctl.json` that differ from today's. `None`
    /// when no copy was taken when that version was left (a version that was never updated away from on this box).
    pub fn undo_of(&self, v: &Ver) -> Option<Value> {
        let state = self.state_dir.as_deref()?;
        let c = self.backend.copies();
        let want = v.to_string();
        let copy = c["copies"].as_array()?.iter().filter(|e| e["version"] == want).max_by_key(|e| e["taken_at"].as_str().unwrap_or_default().to_string())?;
        Some(super::copies::undo(state, copy))
    }

    /// Sends an install or a going back to the helper, on a thread of its own. Returns the request's id.
    pub fn begin_install(self: &Arc<Self>, mode: &'static str, version: &str, restore: Option<&'static str>, busy: Option<String>) -> Result<String, Refused> {
        let cur = self.cur().ok_or(Refused::Unavailable)?;
        if !self.backend.can_install() {
            return Err(Refused::Unavailable);
        }
        let v = Ver::parse(version).filter(|v| version == v.to_string()).ok_or(Refused::UnknownVersion)?;
        if self.held() {
            return Err(Refused::Pinned);
        }
        if let Some(why) = busy {
            return Err(Refused::Busy(why));
        }
        match mode {
            "update" if v <= cur => return Err(Refused::Direction),
            "go_back" if v >= cur => return Err(Refused::Direction),
            "go_back" if v < FLOOR => return Err(Refused::BelowFloor),
            _ => {}
        }
        if !self.installable(&v) {
            return Err(Refused::UnknownVersion);
        }
        if self.lock_active() || self.installing.swap(true, Ordering::SeqCst) {
            return Err(Refused::Already);
        }
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let id = format!("u-{}-{}", chrono::Utc::now().timestamp(), N.fetch_add(1, Ordering::SeqCst));
        *self.install_err.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let good: Vec<Ver> = {
            let h = self.hist();
            h.versions().into_iter().filter(|x| h.entry(x).good).collect()
        };
        let req = InstallRequest { id: id.clone(), mode, from: self.shown(), version: v, restore, good };
        let me = self.clone();
        let rid = id.clone();
        let work = move || {
            let r = me.backend.install(&req);
            if let Err(f) = r {
                log::warn!("updates: the install ended with {} ({})", f.code, f.detail);
                *me.install_err.lock().unwrap_or_else(|e| e.into_inner()) = Some((rid, f.code));
            }
            me.installing.store(false, Ordering::SeqCst);
        };
        match tokio::runtime::Handle::try_current() {
            Ok(h) => {
                h.spawn_blocking(work);
            }
            Err(_) => {
                std::thread::spawn(work);
            }
        }
        Ok(id)
    }

    /// `apt-mark hold` or `unhold` for the app and its packages, and the line in the history.
    pub fn set_pin(&self, on: bool, busy: Option<String>) -> Result<(), PinRefused> {
        if self.cur().is_none() || !self.backend.can_install() {
            return Err(PinRefused::Refused(Refused::Unavailable));
        }
        if let Some(why) = busy {
            return Err(PinRefused::Refused(Refused::Busy(why)));
        }
        if self.lock_active() {
            return Err(PinRefused::Refused(Refused::Already));
        }
        let r = self.backend.pin(on);
        self.forget_held();
        r.map_err(PinRefused::Helper)?;
        self.hist().set_pinned(on.then(|| chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)));
        Ok(())
    }

    /// The person has read how the last install ended.
    pub fn dismiss_install(&self) {
        let id = self.install_view().filter(|v| v["phase"] == "ended").and_then(|v| v["id"].as_str().map(str::to_string));
        if let Some(id) = id {
            self.hist().set_dismissed(&id);
        }
        *self.install_err.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn state_dir(&self) -> Option<&Path> {
        self.state_dir.as_deref()
    }
}

#[derive(Debug)]
pub enum PinRefused {
    Refused(Refused),
    Helper(Fail),
}
