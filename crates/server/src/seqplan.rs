//! The running recording plan, kept on the app's own disk (next to the settings file, never on the capture drive, which may be what dropped)
//! so a sequence can carry on after a camera drop or an app restart (issue #299, ADR 0032).
//!
//! The file is `sequence.plan`, JSON, written atomically (a temp file, then a rename). It exists only while a plan is running: a Stop by the user,
//! a normal end and a cancelled resume delete it. A file that cannot be read, is of another version or is too old is ignored with a reason
//! (the caller raises a notice) and removed; it never stops the app from starting.

use crate::engine::ResumeSpec;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
/// Resumes allowed in one hour; the next one stops with a notice (a camera that keeps dropping should be reported, not retried for ever).
pub const MAX_RESUMES_PER_HOUR: usize = 6;
/// How long after the last sign of life a plan may still be resumed, by default (minutes), and the range the setting accepts.
pub const DEFAULT_WINDOW_MIN: u32 = 15;
pub const WINDOW_RANGE_MIN: std::ops::RangeInclusive<u32> = 1..=240;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub version: u32,
    /// What was asked for (bursts or lanes, name, frames, seconds, interval, bursts left to take as the original count, format, buffer policy,
    /// home when done). The after-burst mode is a setting of its own and persists by itself.
    pub spec: ResumeSpec,
    /// The lane recording's folder (lanes only), so a resumed run writes into it again.
    pub lanes_dir: Option<String>,
    /// The burst counter: the number of the last burst that was started (it may have been cut off), and the total of the plan.
    pub burst_no: u32,
    pub bursts_total: Option<u32>,
    /// Unix seconds: when the plan was first started, when the last burst started, and the last moment the app was seen alive with the plan.
    pub started_unix: u64,
    pub last_burst_unix: u64,
    pub alive_unix: u64,
    /// Unix seconds of the resumes already done (for the limit per hour); they carry over a restart.
    pub resumes: Vec<u64>,
}

impl Plan {
    /// Whether the plan is one single take (a `seq`: no interval, one burst), which has no counter in its names and is taken again as a whole.
    pub fn is_single(&self) -> bool {
        matches!(&self.spec, ResumeSpec::Bursts { interval_s: None, .. })
    }

    /// Resumes in the last hour before `now`.
    pub fn resumes_in_hour(&self, now: u64) -> usize {
        self.resumes.iter().filter(|t| now.saturating_sub(**t) < 3600).count()
    }

    /// The number of the burst a resume would start: the next one, or `None` when the burst that was cut off was the last of the plan.
    /// A single take is taken again from its start (number 1, no counter in its name).
    pub fn next_burst(&self) -> Option<u32> {
        if self.is_single() { return Some(1); }
        match self.bursts_total {
            Some(t) if self.burst_no >= t => None,
            _ => Some(self.burst_no + 1),
        }
    }

    /// Why this plan must not be resumed now, or `None` when it may: too old, a limit reached, nothing left to take.
    pub fn refusal(&self, now: u64, window_s: u64) -> Option<String> {
        let age = now.saturating_sub(self.alive_unix);
        if age > window_s {
            return Some(format!("it was last seen running {} min ago (the limit is {} min, More > Resume an interrupted sequence)", age / 60, window_s / 60));
        }
        if self.resumes_in_hour(now) >= MAX_RESUMES_PER_HOUR {
            return Some(format!("it has already been resumed {MAX_RESUMES_PER_HOUR} times in the last hour: look at the camera, its cable and its port"));
        }
        if self.next_burst().is_none() {
            return Some("its last burst was the one that was cut off, nothing is left to take".into());
        }
        None
    }
}

pub fn path(config_file: &Path) -> PathBuf {
    config_file.with_file_name("sequence.plan")
}

/// The mark of a night plan (`night.run`, next to `sequence.plan`): it is on disk while a night plan runs and is removed when the plan ends by itself
/// or by a Stop. If it is found at a start, the app ended in the middle of a night plan, and the recording plan of its step is NOT resumed: that
/// resume takes a single step again from its first frame, with none of the night's rules (stopgap until the persistent run, ADR 0034 amendment).
pub fn night_mark(config_file: &Path) -> PathBuf {
    config_file.with_file_name("night.run")
}

/// Writes the plan: to a temp file next to it, synced to the disk, then a rename, so a power cut leaves the old file or the new one, never half of one.
pub fn save(file: &Path, plan: &Plan) -> Result<(), String> {
    let tmp = file.with_extension("plan.tmp");
    let body = serde_json::to_vec_pretty(plan).map_err(|e| e.to_string())?;
    skyctl_access::store::write_durable(file, &tmp, &body).map_err(|e| format!("cannot save the sequence plan to {}: {e}", file.display()))
}

pub fn clear(file: &Path) {
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_file(file.with_extension("plan.tmp"));
}

pub enum Loaded {
    /// No file: nothing was running.
    None,
    Plan(Box<Plan>),
    /// A file that could not be used and has been removed, and why.
    Ignored(String),
}

pub fn load(file: &Path) -> Loaded {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::None,
        Err(e) => { clear(file); return Loaded::Ignored(format!("the saved sequence plan could not be read ({e})")); }
    };
    match serde_json::from_slice::<Plan>(&bytes) {
        Ok(p) if p.version == VERSION => Loaded::Plan(Box::new(p)),
        Ok(p) => { clear(file); Loaded::Ignored(format!("the saved sequence plan is of another version ({})", p.version)) }
        Err(e) => { clear(file); Loaded::Ignored(format!("the saved sequence plan is damaged ({e})")) }
    }
}

pub fn new_version() -> u32 { VERSION }

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-seqplan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("cfg.json")
    }

    fn plan(burst_no: u32, total: Option<u32>, interval: Option<f64>) -> Plan {
        Plan {
            version: VERSION,
            spec: ResumeSpec::Bursts { name: Some("sun".into()), frames: Some(100), seconds: None, interval_s: interval, bursts: total, format: Some("ser".into()), on_full: None, home_when_done: false, filter: None, until_stopped: false },
            lanes_dir: None, burst_no, bursts_total: total, started_unix: 1_000, last_burst_unix: 1_100, alive_unix: 1_200, resumes: vec![],
        }
    }

    #[test]
    fn a_plan_round_trips_and_is_written_atomically() {
        let f = path(&tmp("rt"));
        assert!(matches!(load(&f), Loaded::None));
        let mut p = plan(44, Some(100), Some(60.0));
        p.resumes = vec![1_150];
        save(&f, &p).unwrap();
        assert!(!f.with_extension("plan.tmp").exists(), "the temp file is renamed away");
        let Loaded::Plan(q) = load(&f) else { panic!("the plan comes back") };
        assert_eq!((q.burst_no, q.bursts_total, q.alive_unix, q.resumes.clone()), (44, Some(100), 1_200, vec![1_150]));
        // an update replaces it whole
        p.burst_no = 45;
        save(&f, &p).unwrap();
        let Loaded::Plan(q) = load(&f) else { panic!() };
        assert_eq!(q.burst_no, 45);
        clear(&f);
        assert!(matches!(load(&f), Loaded::None), "a stop, an end or a cancel deletes it");
    }

    #[test]
    fn a_corrupt_or_foreign_file_is_ignored_with_a_reason_and_removed() {
        let f = path(&tmp("bad"));
        std::fs::write(&f, b"{ not json").unwrap();
        assert!(matches!(load(&f), Loaded::Ignored(m) if m.contains("damaged")));
        assert!(!f.exists());
        let mut p = plan(1, Some(3), Some(10.0));
        p.version = 99;
        std::fs::write(&f, serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(matches!(load(&f), Loaded::Ignored(m) if m.contains("another version")));
        assert!(!f.exists());
        std::fs::write(&f, b"").unwrap();
        assert!(matches!(load(&f), Loaded::Ignored(_)), "an empty file (a power cut) is not a plan");
    }

    #[test]
    fn a_stale_plan_or_one_resumed_too_often_is_refused() {
        let p = plan(44, Some(100), Some(60.0));
        assert!(p.refusal(1_300, 900).is_none(), "100 s after the last sign of life");
        assert!(p.refusal(1_200 + 901, 900).unwrap().contains("15 min"), "a quarter of an hour: stale");
        let mut q = plan(44, Some(100), Some(60.0));
        q.resumes = (0..6).map(|i| 1_000 + i * 10).collect();
        assert!(q.refusal(1_300, 900).unwrap().contains("6 times"));
        assert_eq!(q.resumes_in_hour(1_000 + 3600 + 100), 0, "old resumes stop counting after an hour");
    }

    #[test]
    fn the_next_burst_continues_the_counter() {
        assert_eq!(plan(44, Some(100), Some(60.0)).next_burst(), Some(45));
        assert_eq!(plan(44, None, Some(60.0)).next_burst(), Some(45), "until stopped: no end");
        assert_eq!(plan(100, Some(100), Some(60.0)).next_burst(), None, "the last burst was the cut one: nothing left");
        assert_eq!(plan(1, Some(1), None).next_burst(), Some(1), "a single take is taken again as a whole");
    }
}
