//! The persistent run, slice S3: the frame order, the journal of a night as it works, and what the box decides when it starts and finds a run
//! that was not finished (docs/project/deep-sky/persistent-run.md, ADR 0080). Built on `runstore.rs`; moves no device and sends nothing to one.
//!
//! * **The frame order.** A frame file is written whole and synced before anything else (`skyctl_core::durable::write_atomic`: `.part`, sync,
//!   rename, folder sync). Only then does the journal get its `frame_accepted` line. So at any cut a frame is on the drive and counted, on the drive
//!   and not yet counted (an *orphan*), or not whole (a `.part`). `reconcile` is the one code that turns the drive into lines, whether a step has
//!   just ended or the box has just started: a final-name FITS that reads back whole and no line names is counted once (`adopted` at a recovery); a
//!   whole `.part` is renamed `<name>.recovered.fits` and counted once; a `.part` or file that does not read back whole is left and logged
//!   `frame_not_counted`, once; a name already counted is never counted again.
//! * **The decision** (`decide`) is a pure function of facts: over, paused (stays paused), the boot-loop guard, the night's window, the clock, and
//!   what has to move (the mount and the rotator). With a mount or rotator to move, or a clock that cannot be trusted, the run waits for the person.
//! * **What S3 does not do:** it does not carry a run on (no executor yet), it checks no device (S4), and it has no Wait-for-me or Go-back-to-the-plan
//!   choice (unattended-nights.md): every interrupted run that is not over waits, with the reasons in its journal.

#![allow(dead_code)]

use crate::crashpoints::{crash_point, points};
use crate::rundoc::Document;
use crate::runstore::{read_journal_on, Entry, Journal, Loaded, RunState, RunStore, Sync, KEEP_BYTES, KEEP_RUNS};
use serde_json::{json, Map, Value};
use skyctl_core::durable;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// How long after its own end (the plan's end time, or the fallback) a run may still be recovered, in seconds.
pub const NIGHT_GUARD_S: f64 = 15.0 * 60.0;
/// A run that was resumed this many times in a row with no frame accepted after any of them is given up.
pub const MAX_RESUMES_WITHOUT_FRAME: u32 = 3;
/// The length of a night when the plan gives no end of its own (a plan that ends at dawn): longer than any night, shorter than a day.
pub const FALLBACK_NIGHT_S: f64 = 16.0 * 3600.0;
/// A clock with no time server is trusted for this long after the run's last line (a real-time clock that kept running), and no longer.
pub const CLOCK_MAX_GAP_S: f64 = 12.0 * 3600.0;

pub fn now_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn unix_of(t: &str) -> Option<f64> {
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp() as f64)
}

// ---- the frames on the drive ---------------------------------------------------------------------------------------------------------------

/// What a look at a step's folder found that the journal has no line for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Find {
    /// A whole frame, counted once. `from` is the `.part` it was renamed from, when it was rescued.
    Whole { rel: String, from: Option<String> },
    /// A file that does not read back whole: left as it is, never counted.
    Short { rel: String, reason: &'static str },
}

fn is_fits_name(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    l.ends_with(".fits") || l.ends_with(".fit")
}

fn is_fits_part(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    l.ends_with(".fits.part") || l.ends_with(".fit.part")
}

/// The file reads back whole: its length is what its own header says.
pub fn reads_whole(p: &Path) -> bool {
    match (durable::fits_expected_len(p), std::fs::metadata(p)) {
        (Ok(Some(n)), Ok(m)) => n == m.len(),
        _ => false,
    }
}

/// `X.fits.part` is rescued as `X.recovered.fits`: a name no plan produces, so the numbering is untouched and the person can see which frames the
/// box rescued.
fn recovered_name(part: &str) -> String {
    let final_name = part.strip_suffix(".part").unwrap_or(part);
    match final_name.rfind('.') {
        Some(i) => format!("{}.recovered{}", &final_name[..i], &final_name[i..]),
        None => format!("{final_name}.recovered"),
    }
}

/// The whole frames of `folder` under their final name that the journal does not know, sorted. Renames and notes nothing.
fn arrived(data_dir: &Path, folder: &str, known: &BTreeSet<String>) -> Vec<String> {
    let dir = data_dir.join(folder);
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<String> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_fits_name(n) && !known.contains(&format!("{folder}/{n}")) && reads_whole(&dir.join(n)))
        .map(|n| format!("{folder}/{n}"))
        .collect();
    out.sort();
    out
}

/// Looks at `folder` (relative to `data_dir`) and returns what the journal does not know: `known` are the files already counted, `noted` the files
/// already logged as not counted (so a second look says nothing new). Renames a whole `.part` (never over a file). Sorted by name.
pub fn reconcile(data_dir: &Path, folder: &str, known: &BTreeSet<String>, noted: &BTreeSet<String>) -> Vec<Find> {
    let dir = data_dir.join(folder);
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut names: Vec<String> = rd.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let rel = |n: &str| format!("{folder}/{n}");
    let mut out = Vec::new();
    for n in &names {
        if is_fits_name(n) && !known.contains(&rel(n)) {
            if reads_whole(&dir.join(n)) {
                out.push(Find::Whole { rel: rel(n), from: None });
            } else if !noted.contains(&rel(n)) {
                out.push(Find::Short { rel: rel(n), reason: "short" });
            }
        }
    }
    for n in &names {
        if !is_fits_part(n) {
            continue;
        }
        let final_name = n.strip_suffix(".part").unwrap_or(n);
        if !reads_whole(&dir.join(n)) {
            if !noted.contains(&rel(n)) {
                out.push(Find::Short { rel: rel(n), reason: "short" });
            }
        } else if names.iter().any(|x| x == final_name) {
            // the frame was renamed after all and this is a stale copy: nothing is lost, nothing is counted from it
            if !noted.contains(&rel(n)) {
                out.push(Find::Short { rel: rel(n), reason: "duplicate_of_final" });
            }
        } else {
            let to = recovered_name(n);
            if names.contains(&to) || dir.join(&to).exists() {
                continue; // already rescued: the final-name pass above counts it
            }
            crash_point!(points::RECOVER_BEFORE_RENAME);
            if std::fs::rename(dir.join(n), dir.join(&to)).is_ok() {
                durable::sync_dir(&dir);
                crash_point!(points::RECOVER_AFTER_RENAME);
                if !known.contains(&rel(&to)) {
                    out.push(Find::Whole { rel: rel(&to), from: Some(rel(n)) });
                }
            }
        }
    }
    out.sort_by(|a, b| key(a).cmp(key(b)));
    out
}

fn key(f: &Find) -> &str {
    match f {
        Find::Whole { rel, .. } | Find::Short { rel, .. } => rel,
    }
}

fn size_of(data_dir: &Path, rel: &str) -> u64 {
    std::fs::metadata(data_dir.join(rel)).map(|m| m.len()).unwrap_or(0)
}

// ---- the decision ---------------------------------------------------------------------------------------------------------------------------

/// Why a run waits (or is given up). The words are the journal's, and the keys of the screen that comes later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    BootLoop,
    ClockDoubtful,
    MountMustMove,
    RotatorMustMove,
    /// S4: the mount (or the rotator) the run had is not connected after the devices had time to come up.
    MountNotConnected,
    RotatorNotConnected,
    /// S3 has not looked at the devices (that is the recovery prologue of S4): the mount and the rotator are taken as having to move.
    DevicesNotChecked,
    /// A mount fault (`night::raise_mount_fault`) was journaled and no Resume has followed: only a person who has looked takes the run up again
    /// (error-handling.md, question 3). Nothing carries on by itself.
    MountFault,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::BootLoop => "boot_loop",
            Why::ClockDoubtful => "clock_doubtful",
            Why::MountMustMove => "mount_must_move",
            Why::RotatorMustMove => "rotator_must_move",
            Why::MountNotConnected => "mount_not_connected",
            Why::RotatorNotConnected => "rotator_not_connected",
            Why::DevicesNotChecked => "devices_not_checked",
            Why::MountFault => "mount_fault",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Stopped by the person or ended: not an interruption.
    Over,
    /// A pause is a person's decision: still paused.
    StayPaused,
    /// The run's night (and the guard) has passed: the run is ended, nothing moves in daylight.
    NightOver,
    GiveUp(Why),
    /// Nothing has to move and the clock is good: the run may carry on by itself.
    CarryOn,
    Wait(Vec<Why>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// The run's status from its journal: `running`, `paused`, `waiting_for_resume`, `stopped`, `ended`...
    pub status: String,
    /// The time now; `None` when the clock cannot be trusted.
    pub now_unix: Option<f64>,
    pub night_ends_unix: f64,
    pub resumes_without_frame: u32,
    /// What has to move: `Why::MountMustMove`, `Why::RotatorMustMove`, `Why::DevicesNotChecked`.
    pub moves: Vec<Why>,
}

/// The rules of persistent-run.md in order: over, paused, the boot-loop guard, the clock, the night's window, what has to move.
pub fn decide(f: &Facts) -> Decision {
    if f.status == "stopped" || f.status == "ended" {
        return Decision::Over;
    }
    if f.status == "paused" {
        return Decision::StayPaused;
    }
    if f.resumes_without_frame >= MAX_RESUMES_WITHOUT_FRAME {
        return Decision::GiveUp(Why::BootLoop);
    }
    let Some(now) = f.now_unix else {
        let mut w = vec![Why::ClockDoubtful];
        w.extend(f.moves.iter().copied());
        return Decision::Wait(w);
    };
    if now > f.night_ends_unix + NIGHT_GUARD_S {
        return Decision::NightOver;
    }
    if f.moves.is_empty() {
        Decision::CarryOn
    } else {
        Decision::Wait(f.moves.clone())
    }
}

/// The reason of a mount fault the journal holds that no Resume has answered (`mount_fault` line, then nothing named `resumed`). A run with one never
/// carries on by itself, wherever the cut fell: before the `recovery_wait` line that follows it, or after.
pub fn unresolved_mount_fault(entries: &[Entry]) -> Option<String> {
    let mut why = None;
    for e in entries {
        match e.k.as_str() {
            "mount_fault" => why = Some(e.fields.get("why").and_then(Value::as_str).unwrap_or("mount_fault").to_string()),
            "resumed" => why = None,
            _ => {}
        }
    }
    why
}

/// The clock may be used when the box's time is not before the run's last line and either a time server set it or the gap is short (a real-time
/// clock that kept running). A Pi that restores a saved time at boot starts behind: that is "before".
pub fn clock_trusted(now_unix: f64, last_seen_unix: Option<f64>, ntp_synced: bool) -> bool {
    let Some(last) = last_seen_unix else { return ntp_synced };
    if now_unix < last {
        return false;
    }
    ntp_synced || now_unix - last <= CLOCK_MAX_GAP_S
}

/// Resumes with no frame accepted after them: the `resumed` lines by recovery after the last `frame_accepted` line.
pub fn resumes_without_frame(entries: &[Entry]) -> u32 {
    let mut n = 0;
    for e in entries.iter().rev() {
        match e.k.as_str() {
            "frame_accepted" => break,
            "resumed" if e.fields.get("by").and_then(Value::as_str) == Some("recovery") => n += 1,
            _ => {}
        }
    }
    n
}

/// What the cause of the interruption was, from the boot ids (the last line that carries one, and now) and the last line.
pub fn cause(last_boot: Option<&str>, boot_now: &str, last_kind: &str) -> &'static str {
    match (last_boot, last_kind) {
        (Some(b), "suspended") if b == boot_now => "service_restart",
        (Some(b), "suspended") if b != boot_now => "reboot",
        (Some(b), _) if b == boot_now => "crash",
        _ => "power_cut",
    }
}

// ---- the journal of a running night ---------------------------------------------------------------------------------------------------------

fn fields(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

/// The lines of a run in progress. Every failure of the box's disk is logged once and the log goes quiet: a night's exposures never wait for it
/// (decision 11: raw data is the product; the run just cannot be resumed after a power cut any more).
pub struct RunLog {
    store: RunStore,
    pub run_id: String,
    journal: Option<Journal>,
    data_dir: PathBuf,
    pub state: RunState,
    noted: BTreeSet<String>,
    /// node -> the folders (relative to the capture folder) its frames go into
    folders: BTreeMap<String, BTreeSet<String>>,
    boot: String,
    /// The star guider's rolling RMS (arcsec) while it guides, set by the runner just before a step ends: the frames written then carry it.
    guide_rms: Option<f64>,
}

/// A run id for a run started now: `run_<UTC stamp>_<ms>`.
pub fn new_run_id() -> String {
    format!("run_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S_%3f"))
}

impl RunLog {
    /// Ends a run that was left active (the person started another one): its journal says so and it stops being active.
    fn close_old(store: &RunStore, reason: &str) {
        if let Loaded::Run(f) = store.load_active() {
            if f.state.status != "stopped" && f.state.status != "ended" {
                if let Ok(mut j) = Journal::open_on(store.fs(), &store.journal_path(&f.run_id)) {
                    let _ = j.append(&now_utc(), "ended", fields(json!({"reason": reason})), Sync::Now);
                }
            }
            store.clear_active();
        }
    }

    /// Starts a run: the document, the `run_started` line (synced), then `active`. `started` is what the line holds (the plan, the boot id...).
    /// A run left active from before is ended first ("replaced"). Never prunes: pruning is for when a run has ended.
    pub fn start(store: RunStore, data_dir: PathBuf, doc: &Document, started: Map<String, Value>, boot: &str) -> std::io::Result<RunLog> {
        RunLog::close_old(&store, "replaced_by_a_new_run");
        let run_id = new_run_id();
        let mut f = started;
        f.insert("boot".into(), json!(boot));
        f.entry("started_unix").or_insert(json!(chrono::Utc::now().timestamp()));
        let journal = store.start(&run_id, doc, &now_utc(), f)?;
        let mut state = RunState::new(&run_id);
        state.apply(&Entry { n: 1, t: now_utc(), k: "run_started".into(), fields: Map::new() });
        Ok(RunLog { store, run_id, journal: Some(journal), data_dir, state, noted: BTreeSet::new(), folders: BTreeMap::new(), boot: boot.to_string(), guide_rms: None })
    }

    /// Takes a run that was interrupted up again (S6 part 2): the journal is opened for appending, the state is the journal's, the folders its steps
    /// used and the files already noted as short are read back, and a `resumed` line (`by` `recovery`, `preauth` or `person`) is written and synced
    /// BEFORE anything is sent to a device. `by` `recovery` and `preauth` count toward the boot-loop guard (3 resumes with no frame accepted).
    pub fn reopen(store: RunStore, data_dir: PathBuf, run_id: &str, by: &str, extra: Value, boot: &str) -> std::io::Result<RunLog> {
        let Loaded::Run(found) = store.load_active() else { return Err(std::io::Error::other("no such active run")) };
        if found.run_id != run_id {
            return Err(std::io::Error::other("another run is the active one"));
        }
        let read = read_journal_on(store.fs().as_ref(), &store.journal_path(run_id)).map_err(|_| std::io::Error::other("the journal cannot be read"))?;
        let mut folders: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut noted = BTreeSet::new();
        for e in &read.entries {
            match e.k.as_str() {
                "step_folder" => {
                    if let (Some(n), Some(f)) = (e.text("node"), e.text("folder")) {
                        folders.entry(n.to_string()).or_default().insert(f.to_string());
                    }
                }
                "frame_not_counted" => {
                    if let Some(f) = e.text("file") {
                        noted.insert(f.to_string());
                    }
                }
                _ => {}
            }
        }
        let journal = Journal::open_on(store.fs(), &store.journal_path(run_id)).map_err(|_| std::io::Error::other("the journal cannot be opened"))?;
        let mut l = RunLog { store, run_id: run_id.to_string(), journal: Some(journal), data_dir, state: found.state, noted, folders, boot: boot.to_string(), guide_rms: None };
        crash_point!(points::RESUME_BEFORE_LINE);
        let mut f = fields(extra);
        f.insert("by".into(), json!(by));
        f.insert("boot".into(), json!(boot));
        if !l.put("resumed", f, Sync::Now) {
            return Err(std::io::Error::other("the resumed line could not be written"));
        }
        crash_point!(points::RESUME_AFTER_LINE);
        l.snapshot();
        Ok(l)
    }

    fn put(&mut self, k: &str, f: Map<String, Value>, how: Sync) -> bool {
        let Some(j) = self.journal.as_mut() else { return false };
        let t = now_utc();
        match j.append(&t, k, f.clone(), how) {
            Ok(n) => {
                self.state.apply(&Entry { n, t, k: k.into(), fields: f });
                true
            }
            Err(e) => {
                log::warn!("the run journal of {} cannot be written ({e}): this run can no longer be resumed after a power cut", self.run_id);
                self.journal = None;
                false
            }
        }
    }

    fn snapshot(&self) {
        if self.journal.is_some() {
            let _ = self.store.write_state(&self.state);
        }
    }

    /// The folders of the run's steps as `(step id without its round, absolute folder)`: where a step's frames are as they arrive (the journal counts them when the step ends).
    pub fn step_folders(&self) -> Vec<(String, PathBuf)> {
        self.folders.iter().flat_map(|(node, set)| set.iter().map(move |f| (node.split('#').next().unwrap_or("").to_string(), self.data_dir.join(f)))).collect()
    }

    pub fn node_started(&mut self, node: &str, filter: Option<&str>) {
        let boot = self.boot.clone();
        self.put("node_started", fields(json!({"node": node, "filter": filter, "boot": boot})), Sync::Now);
    }

    /// The step's frames go into this folder (relative to the capture folder). Written once per folder, before the first frame is known.
    pub fn step_folder(&mut self, node: &str, folder: &str) {
        let set = self.folders.entry(node.to_string()).or_default();
        if set.insert(folder.to_string()) {
            self.put("step_folder", fields(json!({"node": node, "folder": folder})), Sync::Now);
        }
    }

    /// The guide error to stamp (`guide_rms_arcsec`) on the frames the next `node_ended` writes; `None` (unguided) stamps nothing.
    pub fn set_guide_rms(&mut self, rms: Option<f64>) { self.guide_rms = rms.filter(|v| v.is_finite()); }

    /// The step ended: every whole frame of its folders that the journal does not know is written as a line (the frame's file is on the drive,
    /// whole and synced, BEFORE this line: that is the order), then `node_ended`, then the snapshot.
    pub fn node_ended(&mut self, node: &str, filter: Option<&str>, result: &str) {
        let folders: Vec<String> = self.folders.get(node).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        self.write_frames(node, filter, &folders, false);
        self.put("node_ended", fields(json!({"node": node, "result": result})), Sync::Now);
        self.snapshot();
    }

    /// Frames with their final name that are whole are counted while the step is still being taken; `.part` files (being written) are left alone.
    pub fn frames_arrived(&mut self, node: &str, filter: Option<&str>) {
        let folders: Vec<String> = self.folders.get(node).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        let mut wrote = false;
        for folder in &folders {
            for rel in arrived(&self.data_dir, folder, &self.state.frame_files) {
                crash_point!(points::FRAME_BEFORE_LINE);
                let mut l = json!({"node": node, "filter": filter.unwrap_or(""), "file": rel, "size": size_of(&self.data_dir, &rel)});
                if let Some(r) = self.guide_rms {
                    l["guide_rms_arcsec"] = json!(r);
                }
                let flags = crate::frametags::of_file(&self.data_dir, &rel);
                if !flags.is_empty() {
                    l["flags"] = json!(flags);
                }
                if self.put("frame_accepted", fields(l), Sync::Later) {
                    crate::thumbs::offer(&self.data_dir, &rel);
                    wrote = true;
                }
            }
        }
        if wrote {
            if let Some(j) = self.journal.as_mut() {
                let _ = j.sync();
            }
            self.snapshot();
            crash_point!(points::FRAME_AFTER_LINE);
        }
    }

    fn write_frames(&mut self, node: &str, filter: Option<&str>, folders: &[String], adopted: bool) -> (u32, u32) {
        let (mut counted, mut left) = (0, 0);
        for folder in folders {
            let finds = reconcile(&self.data_dir, folder, &self.state.frame_files, &self.noted);
            let mut wrote = false;
            for f in finds {
                match f {
                    Find::Whole { rel, from } => {
                        crash_point!(points::FRAME_BEFORE_LINE);
                        let mut l = json!({"node": node, "filter": filter.unwrap_or(""), "file": rel, "size": size_of(&self.data_dir, &rel)});
                        if adopted {
                            l["adopted"] = json!(true);
                        }
                        if let Some(p) = from {
                            l["recovered_from"] = json!(p);
                        }
                        if let Some(r) = self.guide_rms {
                            l["guide_rms_arcsec"] = json!(r);
                        }
                        let flags = crate::frametags::of_file(&self.data_dir, &rel);
                        if !flags.is_empty() {
                            l["flags"] = json!(flags);
                        }
                        if self.put("frame_accepted", fields(l), Sync::Later) {
                            crate::thumbs::offer(&self.data_dir, &rel);
                            counted += 1;
                            wrote = true;
                        }
                    }
                    Find::Short { rel, reason } => {
                        self.noted.insert(rel.clone());
                        left += 1;
                        self.put("frame_not_counted", fields(json!({"node": node, "file": rel, "reason": reason})), Sync::Later);
                        wrote = true;
                    }
                }
            }
            if wrote {
                if let Some(j) = self.journal.as_mut() {
                    let _ = j.sync();
                }
                crash_point!(points::FRAME_AFTER_LINE);
            }
        }
        (counted, left)
    }

    /// A move of the night runner is about to be sent (S5): `motion_intent` is written and synced BEFORE it, so a cut in the middle leaves an
    /// intent with no `motion_done`, which the recovery prologue reads as "a move of ours may be running". Returns the id to give `motion_done`.
    pub fn motion_intent(&mut self, kind: &str) -> String {
        let id = format!("m{}", self.state.journal_n + 1);
        self.put("motion_intent", fields(json!({"id": id, "kind": kind})), Sync::Now);
        crash_point!(points::MOTION_AFTER_INTENT);
        id
    }

    /// The move is over (`result`: `done`, `failed`, `stopped`, `skipped`); `target` is the angle a rotator was sent to.
    pub fn motion_done(&mut self, id: &str, kind: &str, result: &str, target: Option<f64>) {
        crash_point!(points::MOTION_BEFORE_DONE);
        let mut f = fields(json!({"id": id, "kind": kind, "result": result}));
        if let Some(t) = target {
            f.insert("target".into(), json!(t));
        }
        self.put("motion_done", f, Sync::Now);
    }

    /// A plain line of the night's own doing (the flip's stages, `cooler_off`). Never a command: only what was done.
    pub fn note(&mut self, k: &str, f: Value) {
        self.put(k, fields(f), Sync::Now);
        if k == "flip_stage" {
            crash_point!(points::FLIP_AFTER_STAGE);
        }
        if k == "end_decision" {
            crash_point!(points::END_AFTER_DECISION);
        }
    }

    /// The run stops here and waits for a person (`recovery_wait`, status `waiting_for_resume`): the journal is closed and the run stays ACTIVE, so that
    /// `POST /api/run/{id}/resume` finds it. `why` are the words of the reasons, `end_not_done` the End's moving steps that were NOT done.
    pub fn wait_for_resume(&mut self, why: &[&str], end_not_done: &[&str]) {
        crash_point!(points::WAIT_BEFORE_LINE);
        self.put("recovery_wait", fields(json!({"why": why, "waiting_for": [], "end_not_done": end_not_done})), Sync::Now);
        crash_point!(points::WAIT_AFTER_LINE);
        self.snapshot();
        self.journal = None;
    }

    /// The run is over: `ended` or `stopped_by_user`, `active` cleared, then the oldest finished runs are pruned (the one place that does).
    pub fn finish(&mut self, kind: &str, reason: &str) {
        self.put(kind, fields(json!({"reason": reason})), Sync::Now);
        self.snapshot();
        self.journal = None;
        self.store.clear_active();
        if let Err(e) = self.store.prune(KEEP_RUNS, KEEP_BYTES) {
            log::warn!("pruning the old runs failed: {e}");
        }
    }
}

// ---- the start of the box -------------------------------------------------------------------------------------------------------------------

/// What the box knows when it starts.
#[derive(Clone, Debug)]
pub struct Boot {
    pub now_unix: f64,
    pub ntp_synced: bool,
    pub boot_id: String,
}

#[derive(Debug, PartialEq)]
pub struct Recovered {
    pub run_id: String,
    pub cause: &'static str,
    pub decision: Decision,
    pub adopted: u32,
    pub left: u32,
    /// Set when the decision waited only because the devices were not looked at: the prologue (`runcheck.rs`) takes it from here.
    pub pending: Option<crate::runcheck::Pending>,
}

/// Reads the run that was not finished and decides. Sends nothing to a device. Writes (in this order, each synced): the frames the journal did not
/// know, an `interrupted` line, the decision's line (`recovery_wait`, `ended`), and the snapshot. A run that cannot be read is left exactly as it
/// is. Returns what it found, `None` when no run was active.
pub fn recover(store: &RunStore, data_dir: &Path, boot: &Boot) -> Option<Recovered> {
    let found = match store.load_active() {
        Loaded::None => return None,
        Loaded::Refused { run_id, why } => {
            log::error!("the run {run_id:?} was not taken up and its files are left as they are: {why:?}");
            return None;
        }
        Loaded::Run(f) => *f,
    };
    let run_id = found.run_id.clone();
    let jpath = store.journal_path(&run_id);
    let Ok(read) = read_journal_on(store.fs().as_ref(), &jpath) else { return None };
    let entries = read.entries;
    let started = entries.iter().find(|e| e.k == "run_started");
    let started_unix = started.and_then(|e| e.fields.get("started_unix").and_then(Value::as_f64)).or_else(|| started.and_then(|e| unix_of(&e.t)));
    let night_ends = started.and_then(|e| e.fields.get("night_ends_unix").and_then(Value::as_f64)).or(started_unix.map(|s| s + FALLBACK_NIGHT_S)).unwrap_or(0.0);
    let last = entries.last().cloned();
    let last_seen = last.as_ref().and_then(|e| unix_of(&e.t));
    let last_boot = entries.iter().rev().find_map(|e| e.fields.get("boot").and_then(Value::as_str).map(str::to_string));
    let cause = cause(last_boot.as_deref(), &boot.boot_id, last.as_ref().map(|e| e.k.as_str()).unwrap_or(""));
    let status = found.state.status.clone();
    let over = status == "stopped" || status == "ended";

    let mut log_ = match Journal::open_on(store.fs(), &jpath) {
        Ok(j) => j,
        Err(_) => return None,
    };
    let mut state = found.state.clone();
    let put = |j: &mut Journal, state: &mut RunState, k: &str, f: Map<String, Value>, how: Sync| {
        let t = now_utc();
        if let Ok(n) = j.append(&t, k, f.clone(), how) {
            state.apply(&Entry { n, t, k: k.into(), fields: f });
        }
    };
    if over {
        store.clear_active();
        let _ = store.prune(KEEP_RUNS, KEEP_BYTES);
        return Some(Recovered { run_id, cause: "not_interrupted", decision: Decision::Over, adopted: 0, left: 0, pending: None });
    }

    // what was on the drive when the power went: the frames no line names
    let noted: BTreeSet<String> = entries.iter().filter(|e| e.k == "frame_not_counted").filter_map(|e| e.fields.get("file").and_then(Value::as_str).map(str::to_string)).collect();
    let mut folders: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.k == "step_folder") {
        if let (Some(n), Some(f)) = (e.fields.get("node").and_then(Value::as_str), e.fields.get("folder").and_then(Value::as_str)) {
            folders.entry(n.to_string()).or_default().insert(f.to_string());
        }
    }
    let (mut adopted, mut left) = (0u32, 0u32);
    let mut noted_now = noted;
    for (node, set) in &folders {
        let filter = entries.iter().rev().find(|e| e.k == "node_started" && e.fields.get("node").and_then(Value::as_str) == Some(node)).and_then(|e| e.fields.get("filter").and_then(Value::as_str)).unwrap_or("").to_string();
        for folder in set {
            let finds = reconcile(data_dir, folder, &state.frame_files, &noted_now);
            for f in finds {
                match f {
                    Find::Whole { rel, from } => {
                        crash_point!(points::FRAME_BEFORE_LINE);
                        let mut l = json!({"node": node, "filter": filter, "file": rel, "size": size_of(data_dir, &rel), "adopted": true});
                        if let Some(p) = from {
                            l["recovered_from"] = json!(p);
                        }
                        put(&mut log_, &mut state, "frame_accepted", fields(l), Sync::Later);
                        adopted += 1;
                    }
                    Find::Short { rel, reason } => {
                        noted_now.insert(rel.clone());
                        put(&mut log_, &mut state, "frame_not_counted", fields(json!({"node": node, "file": rel, "reason": reason})), Sync::Later);
                        left += 1;
                    }
                }
            }
        }
    }
    let _ = log_.sync();
    crash_point!(points::FRAME_AFTER_LINE);

    let gap = last_seen.map(|l| (boot.now_unix - l).max(0.0));
    put(&mut log_, &mut state, "interrupted", fields(json!({"cause": cause, "gap_s": gap, "boot": boot.boot_id})), Sync::Now);
    crash_point!(points::RECOVER_BEFORE_DECISION);

    let trusted = clock_trusted(boot.now_unix, last_seen, boot.ntp_synced);
    let facts = Facts {
        status,
        now_unix: trusted.then_some(boot.now_unix),
        night_ends_unix: night_ends,
        resumes_without_frame: resumes_without_frame(&entries),
        moves: vec![Why::DevicesNotChecked],
    };
    let mut decision = decide(&facts);
    if matches!(decision, Decision::CarryOn | Decision::Wait(_)) && unresolved_mount_fault(&entries).is_some() {
        decision = Decision::Wait(vec![Why::MountFault]);
    }
    let pending = match &decision {
        Decision::StayPaused => Some(crate::runcheck::Pending { run_id: run_id.clone(), cause, gap_s: gap, facts: facts.clone() }),
        Decision::Wait(w) if w.contains(&Why::DevicesNotChecked) => Some(crate::runcheck::Pending { run_id: run_id.clone(), cause, gap_s: gap, facts: facts.clone() }),
        _ => None,
    };
    match &decision {
        Decision::Wait(w) => {
            let words: Vec<&str> = w.iter().map(|x| x.word()).collect();
            put(&mut log_, &mut state, "recovery_wait", fields(json!({"why": words})), Sync::Now);
        }
        Decision::CarryOn => {
            // S3 has no executor: a run that could carry on is still waiting for the code that can. The line says so.
            put(&mut log_, &mut state, "recovery_wait", fields(json!({"why": ["no_executor"]})), Sync::Now);
        }
        Decision::StayPaused => {}
        Decision::NightOver => {
            put(&mut log_, &mut state, "ended", fields(json!({"reason": "interrupted_until_dawn"})), Sync::Now);
        }
        Decision::GiveUp(w) => {
            put(&mut log_, &mut state, "ended", fields(json!({"reason": w.word()})), Sync::Now);
        }
        Decision::Over => {}
    }
    let _ = store.write_state(&state);
    if matches!(decision, Decision::NightOver | Decision::GiveUp(_)) {
        store.clear_active();
        let _ = store.prune(KEEP_RUNS, KEEP_BYTES);
    }
    Some(Recovered { run_id, cause, decision, adopted, left, pending })
}

/// The box's own facts: the time, whether a time server set it (`timedatectl`), the boot id. Linux only; elsewhere the clock is not synced.
pub fn boot_now() -> Boot {
    let ntp_synced = std::process::Command::new("timedatectl")
        .args(["show", "-p", "NTPSynchronized", "--value"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "yes")
        .unwrap_or(false);
    Boot {
        now_unix: chrono::Utc::now().timestamp() as f64,
        ntp_synced,
        boot_id: crate::engine::boot_id(),
    }
}

/// Called once when the server starts, after the leftovers of cut saves are swept and before the engine's first tick matters. Never fails the start.
pub fn recover_at_start(state_dir: &Path, data_dir: &Path) -> Option<Recovered> {
    let store = RunStore::in_state_dir(state_dir);
    let boot = boot_now();
    let r = recover(&store, data_dir, &boot)?;
    log::warn!("a run was found at start: {} ({}): {:?}; {} frame(s) adopted, {} file(s) left and not counted", r.run_id, r.cause, r.decision, r.adopted, r.left);
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crashpoints::{self, arm, catch};
    use crate::runstore::{read_journal, replay};
    use crate::simdisk::{Choice, DataFate, SimFs};
    use std::sync::Arc;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-runrec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A whole FITS file of 4 x 4 16-bit pixels (a header block and one data block).
    fn fits_bytes() -> Vec<u8> {
        let mut h = Vec::new();
        for c in ["SIMPLE  =                    T", "BITPIX  =                   16", "NAXIS   =                    2", "NAXIS1  =                    4", "NAXIS2  =                    4", "END"] {
            h.extend_from_slice(format!("{c:<80}").as_bytes());
        }
        h.resize(2880, b' ');
        h.resize(5760, 0);
        h
    }

    fn put_frame(dir: &Path, folder: &str, name: &str) {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join(name), fits_bytes()).unwrap();
    }

    fn doc() -> Document {
        let mut d = Document::new();
        d.targets = vec![crate::rundoc::Node { id: "night".into(), kind: "target".into(), children: vec![], fields: Map::new() }];
        d
    }

    fn boot(id: &str) -> Boot {
        Boot { now_unix: chrono::Utc::now().timestamp() as f64, ntp_synced: true, boot_id: id.into() }
    }

    fn start(store: RunStore, data: &Path) -> RunLog {
        RunLog::start(store, data.to_path_buf(), &doc(), Map::new(), "boot-a").unwrap()
    }

    #[test]
    fn a_folder_is_read_as_the_recommendation_says() {
        let d = tmp("reconcile");
        put_frame(&d, "s", "a.fits");
        put_frame(&d, "s", "b.fits.part"); // whole part, no final name: rescued
        put_frame(&d, "s", "c.fits");
        put_frame(&d, "s", "c.fits.part"); // whole part and the final name: stale copy
        std::fs::write(d.join("s/d.fits.part"), &fits_bytes()[..3000]).unwrap(); // short part
        std::fs::write(d.join("s/e.fits"), &fits_bytes()[..3000]).unwrap(); // short final
        let known: BTreeSet<String> = ["s/a.fits".to_string()].into();
        let got = reconcile(&d, "s", &known, &BTreeSet::new());
        assert!(got.contains(&Find::Whole { rel: "s/b.recovered.fits".into(), from: Some("s/b.fits.part".into()) }));
        assert!(got.contains(&Find::Whole { rel: "s/c.fits".into(), from: None }));
        assert!(!got.iter().any(|f| key(f) == "s/a.fits"), "a counted name is never counted again");
        assert!(got.contains(&Find::Short { rel: "s/d.fits.part".into(), reason: "short" }));
        assert!(got.contains(&Find::Short { rel: "s/e.fits".into(), reason: "short" }));
        assert!(got.contains(&Find::Short { rel: "s/c.fits.part".into(), reason: "duplicate_of_final" }));
        assert!(d.join("s/b.recovered.fits").exists() && !d.join("s/b.fits.part").exists());
        assert!(d.join("s/d.fits.part").exists() && d.join("s/e.fits").exists(), "what is short is never deleted");
        let known2: BTreeSet<String> = ["s/a.fits", "s/b.recovered.fits", "s/c.fits"].iter().map(|s| s.to_string()).collect();
        let noted: BTreeSet<String> = ["s/d.fits.part", "s/e.fits", "s/c.fits.part"].iter().map(|s| s.to_string()).collect();
        assert!(reconcile(&d, "s", &known2, &noted).is_empty(), "a second look says nothing new");
    }

    #[test]
    fn the_decision_follows_the_rules_in_order() {
        let base = Facts { status: "running".into(), now_unix: Some(1000.0), night_ends_unix: 5000.0, resumes_without_frame: 0, moves: vec![] };
        let d = |f: &dyn Fn(&mut Facts)| {
            let mut x = base.clone();
            f(&mut x);
            decide(&x)
        };
        assert_eq!(d(&|_| {}), Decision::CarryOn, "nothing moves, the clock is good");
        assert_eq!(d(&|f| f.status = "stopped".into()), Decision::Over);
        assert_eq!(d(&|f| f.status = "ended".into()), Decision::Over);
        assert_eq!(d(&|f| { f.status = "paused".into(); f.resumes_without_frame = 9; }), Decision::StayPaused, "a pause is kept whatever else");
        assert_eq!(d(&|f| f.resumes_without_frame = 3), Decision::GiveUp(Why::BootLoop));
        assert_eq!(d(&|f| f.resumes_without_frame = 2), Decision::CarryOn);
        assert_eq!(d(&|f| f.moves = vec![Why::MountMustMove, Why::RotatorMustMove]), Decision::Wait(vec![Why::MountMustMove, Why::RotatorMustMove]));
        assert_eq!(d(&|f| f.now_unix = None), Decision::Wait(vec![Why::ClockDoubtful]), "a doubtful clock waits");
        assert_eq!(d(&|f| { f.now_unix = None; f.moves = vec![Why::MountMustMove]; }), Decision::Wait(vec![Why::ClockDoubtful, Why::MountMustMove]));
        assert_eq!(d(&|f| f.now_unix = Some(5000.0 + NIGHT_GUARD_S)), Decision::CarryOn, "the guard still holds the window open");
        assert_eq!(d(&|f| f.now_unix = Some(5000.0 + NIGHT_GUARD_S + 1.0)), Decision::NightOver);
        assert_eq!(d(&|f| { f.now_unix = Some(9000.0); f.moves = vec![Why::MountMustMove]; }), Decision::NightOver, "daylight moves nothing");
    }

    #[test]
    fn the_clock_the_cause_and_the_resumes_are_read_from_the_facts() {
        assert!(clock_trusted(1000.0, Some(900.0), false));
        assert!(!clock_trusted(800.0, Some(900.0), true), "behind the last line is never trusted");
        assert!(!clock_trusted(900.0 + CLOCK_MAX_GAP_S + 1.0, Some(900.0), false), "no time server and a long gap");
        assert!(clock_trusted(900.0 + CLOCK_MAX_GAP_S + 1.0, Some(900.0), true));
        assert!(!clock_trusted(1000.0, None, false) && clock_trusted(1000.0, None, true));
        assert_eq!(cause(Some("a"), "a", "node_started"), "crash");
        assert_eq!(cause(Some("a"), "b", "node_started"), "power_cut");
        assert_eq!(cause(Some("a"), "a", "suspended"), "service_restart");
        assert_eq!(cause(Some("a"), "b", "suspended"), "reboot");
        let e = |n, k: &str, by: Option<&str>| Entry { n, t: "2026-12-20T22:00:00Z".into(), k: k.into(), fields: by.map(|b| fields(json!({"by": b}))).unwrap_or_default() };
        assert_eq!(resumes_without_frame(&[e(1, "run_started", None), e(2, "resumed", Some("recovery")), e(3, "resumed", Some("recovery"))]), 2);
        assert_eq!(resumes_without_frame(&[e(1, "resumed", Some("recovery")), e(2, "frame_accepted", None), e(3, "resumed", Some("recovery"))]), 1, "a frame resets it");
        assert_eq!(resumes_without_frame(&[e(1, "resumed", Some("person"))]), 0);
    }

    #[test]
    fn a_step_writes_its_frames_once_after_the_files_and_the_snapshot_agrees() {
        let (state, data) = (tmp("flow-s"), tmp("flow-d"));
        let store = RunStore::in_state_dir(&state);
        let mut l = start(RunStore::in_state_dir(&state), &data);
        put_frame(&data, "s1", "1.fits");
        put_frame(&data, "s1", "2.fits");
        l.node_started("step1", Some("L"));
        l.step_folder("step1", "s1");
        l.step_folder("step1", "s1");
        l.node_ended("step1", Some("L"), "done");
        l.node_ended("step1", Some("L"), "done"); // the same step looked at again counts nothing new
        let run_id = l.run_id.clone();
        let Loaded::Run(f) = store.load_active() else { panic!() };
        assert_eq!(f.state.frame_files.len(), 2);
        assert_eq!(f.state.frames_total(), 2);
        let j = read_journal(&store.journal_path(&run_id)).unwrap();
        assert_eq!(f.state, replay(&run_id, &j.entries));
        assert_eq!(j.entries.iter().filter(|e| e.k == "step_folder").count(), 1);
        l.finish("ended", "done");
        assert!(matches!(store.load_active(), Loaded::None), "an ended run is no longer active");
    }

    #[test]
    fn a_guided_step_stamps_its_frames_with_the_guide_rms_and_an_unguided_one_stamps_none() {
        let (state, data) = (tmp("rms-s"), tmp("rms-d"));
        let store = RunStore::in_state_dir(&state);
        let mut l = start(RunStore::in_state_dir(&state), &data);
        put_frame(&data, "g1", "1.fits");
        put_frame(&data, "u1", "1.fits");
        l.node_started("g", Some("L"));
        l.step_folder("g", "g1");
        l.set_guide_rms(Some(0.82));
        l.node_ended("g", Some("L"), "done");
        l.node_started("u", Some("L"));
        l.step_folder("u", "u1");
        l.set_guide_rms(None);
        l.node_ended("u", Some("L"), "done");
        let j = read_journal(&store.journal_path(&l.run_id)).unwrap();
        let rms: Vec<Option<f64>> = j.entries.iter().filter(|e| e.k == "frame_accepted").map(|e| e.fields.get("guide_rms_arcsec").and_then(Value::as_f64)).collect();
        assert_eq!(rms, vec![Some(0.82), None]);
    }

    #[test]
    fn a_frame_with_tags_in_its_header_has_them_in_its_journal_line_and_a_clean_one_has_none() {
        let (state, data) = (tmp("flags-s"), tmp("flags-d"));
        let store = RunStore::in_state_dir(&state);
        let mut l = start(RunStore::in_state_dir(&state), &data);
        std::fs::create_dir_all(data.join("t1")).unwrap();
        let f = skyctl_core::Frame::new(2, 2, skyctl_core::PixelFormat::Mono16, vec![0; 8]);
        skyctl_capture::write_fits(&data.join("t1/frame_000001.fits"), &f, &skyctl_capture::FitsMeta { tags: vec!["focus_suspect".into(), "unguided".into()], ..Default::default() }).unwrap();
        skyctl_capture::write_fits(&data.join("t1/frame_000002.fits"), &f, &Default::default()).unwrap();
        l.node_started("t", None);
        l.step_folder("t", "t1");
        l.node_ended("t", None, "done");
        let j = read_journal(&store.journal_path(&l.run_id)).unwrap();
        let flags: Vec<Option<Value>> = j.entries.iter().filter(|e| e.k == "frame_accepted").map(|e| e.fields.get("flags").cloned()).collect();
        assert_eq!(flags, vec![Some(json!(["focus_suspect", "unguided"])), None]);
    }

    #[test]
    fn a_new_run_ends_the_one_left_active_and_starting_never_prunes() {
        let (state, data) = (tmp("replace-s"), tmp("replace-d"));
        let store = RunStore::in_state_dir(&state);
        let first = start(RunStore::in_state_dir(&state), &data).run_id.clone();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let mut second = start(RunStore::in_state_dir(&state), &data);
        let j = read_journal(&store.journal_path(&first)).unwrap();
        assert_eq!(j.entries.last().unwrap().k, "ended");
        assert_eq!(j.entries.last().unwrap().fields["reason"], "replaced_by_a_new_run");
        assert!(store.run_dir(&first).exists());
        second.finish("stopped_by_user", "stopped");
        assert!(matches!(store.load_active(), Loaded::None));
    }

    #[test]
    fn a_recovery_counts_an_unrecorded_frame_once_however_often_it_runs() {
        let (state, data) = (tmp("rec-s"), tmp("rec-d"));
        let store = RunStore::in_state_dir(&state);
        let mut l = start(RunStore::in_state_dir(&state), &data);
        l.node_started("step1", Some("L"));
        l.step_folder("step1", "s1");
        put_frame(&data, "s1", "1.fits"); // whole, the power went before its line
        put_frame(&data, "s1", "2.fits.part"); // whole, never renamed
        std::fs::write(data.join("s1/3.fits.part"), &fits_bytes()[..100]).unwrap(); // short
        drop(l);
        let r = recover(&store, &data, &boot("boot-b")).unwrap();
        assert_eq!((r.adopted, r.left, r.cause), (2, 1, "power_cut"));
        assert_eq!(r.decision, Decision::Wait(vec![Why::DevicesNotChecked]));
        let Loaded::Run(f) = store.load_active() else { panic!() };
        assert_eq!((f.state.frame_files.len(), f.state.frames_not_counted, f.state.status.as_str()), (2, 1, "waiting_for_resume"));
        assert!(data.join("s1/2.recovered.fits").exists() && data.join("s1/3.fits.part").exists());
        let again = recover(&store, &data, &boot("boot-c")).unwrap();
        assert_eq!((again.adopted, again.left), (0, 0));
        let Loaded::Run(f) = store.load_active() else { panic!() };
        assert_eq!((f.state.frame_files.len(), f.state.frames_not_counted), (2, 1));
        assert_eq!(f.state.interruptions.len(), 2, "each start adds its own interruption");
    }

    #[test]
    fn a_paused_run_stays_paused_an_ended_one_is_cleared_and_a_late_one_is_ended() {
        for (case, want) in [("paused", Decision::StayPaused), ("stopped_by_user", Decision::Over), ("late", Decision::NightOver)] {
            let (state, data) = (tmp(&format!("c-{case}-s")), tmp(&format!("c-{case}-d")));
            let store = RunStore::in_state_dir(&state);
            let mut started = Map::new();
            if case == "late" {
                started.insert("night_ends_unix".into(), json!(1000.0));
            }
            let mut l = RunLog::start(RunStore::in_state_dir(&state), data.clone(), &doc(), started, "boot-a").unwrap();
            if case != "late" {
                l.put(case, Map::new(), Sync::Now);
            }
            drop(l);
            let r = recover(&store, &data, &boot("boot-b")).unwrap();
            assert_eq!(r.decision, want, "{case}");
            match case {
                "paused" => {
                    let Loaded::Run(f) = store.load_active() else { panic!() };
                    assert_eq!(f.state.status, "paused");
                }
                _ => assert!(matches!(store.load_active(), Loaded::None), "{case}: no longer active"),
            }
        }
    }

    #[test]
    fn three_resumes_with_no_frame_give_the_run_up_and_a_doubtful_clock_waits() {
        let (state, data) = (tmp("loop-s"), tmp("loop-d"));
        let store = RunStore::in_state_dir(&state);
        let mut l = start(RunStore::in_state_dir(&state), &data);
        for _ in 0..3 {
            l.put("resumed", fields(json!({"by": "recovery"})), Sync::Now);
        }
        drop(l);
        let r = recover(&store, &data, &boot("b")).unwrap();
        assert_eq!(r.decision, Decision::GiveUp(Why::BootLoop));
        assert!(matches!(store.load_active(), Loaded::None));
        let (state, data) = (tmp("clk-s"), tmp("clk-d"));
        let store = RunStore::in_state_dir(&state);
        drop(start(RunStore::in_state_dir(&state), &data));
        let mut b = boot("b");
        b.now_unix -= 3600.0;
        let r = recover(&store, &data, &b).unwrap();
        assert_eq!(r.decision, Decision::Wait(vec![Why::ClockDoubtful, Why::DevicesNotChecked]));
    }

    #[test]
    fn a_run_that_cannot_be_read_is_left_exactly_as_it_is() {
        let (state, data) = (tmp("bad-s"), tmp("bad-d"));
        let store = RunStore::in_state_dir(&state);
        let l = start(RunStore::in_state_dir(&state), &data);
        let jp = store.journal_path(&l.run_id);
        drop(l);
        let mut bytes = std::fs::read(&jp).unwrap();
        bytes.splice(0..0, b"garbage line\n".iter().copied());
        std::fs::write(&jp, &bytes).unwrap();
        assert!(recover(&store, &data, &boot("b")).is_none());
        assert_eq!(std::fs::read(&jp).unwrap(), bytes);
    }

    /// The step script of the crash tests: frames whole, a whole `.part`, a short `.part`, two steps, the end.
    fn script(state: &Path, data: &Path) {
        let mut l = start(RunStore::in_state_dir(state), data);
        l.node_started("step1", Some("L"));
        put_frame(data, "s1", "1.fits");
        put_frame(data, "s1", "2.fits");
        l.step_folder("step1", "s1");
        l.node_ended("step1", Some("L"), "done");
        put_frame(data, "s1", "3.fits");
        put_frame(data, "s1", "4.fits.part");
        let _ = std::fs::write(data.join("s1/5.fits.part"), &fits_bytes()[..50]);
        l.node_started("step1", Some("L"));
        l.node_ended("step1", Some("L"), "done");
        l.finish("ended", "done");
    }

    fn check_after_restarts(store: &RunStore, data: &Path, ctx: &str) {
        let _ = recover(store, data, &boot("c"));
        let _ = recover(store, data, &boot("d"));
        if let Loaded::Run(f) = store.load_active() {
            let j = read_journal(&store.journal_path(&f.run_id)).unwrap();
            let accepted: Vec<&str> = j.entries.iter().filter(|e| e.k == "frame_accepted").filter_map(|e| e.fields.get("file").and_then(Value::as_str)).collect();
            let uniq: BTreeSet<&&str> = accepted.iter().collect();
            assert_eq!(accepted.len(), uniq.len(), "{ctx}: a frame was written twice");
            assert_eq!(f.state, replay(&f.run_id, &j.entries), "{ctx}: snapshot and replay differ");
            assert!(!accepted.iter().any(|a| a.contains("5.fits")), "{ctx}: a short file was counted");
            if j.entries.iter().any(|e| e.k == "step_folder") {
                for w in ["s1/1.fits", "s1/2.fits"] {
                    assert!(accepted.contains(&w), "{ctx}: {w} is on the drive and not counted");
                }
            }
        }
        if data.join("s1").exists() && data.join("s1/5.fits.part").exists() {
            assert!(std::fs::metadata(data.join("s1/5.fits.part")).unwrap().len() == 50, "{ctx}: a short file is never touched");
        }
    }

    /// Power cut around the run's wait after a mount fault (`wait_for_resume`): whichever side of the `recovery_wait` line the cut falls on, the next start
    /// finds a run that waits for a person (`Why::MountFault`) and never one that carries on by itself; after a Resume the fault is answered.
    #[test]
    fn a_cut_around_the_wait_after_a_mount_fault_never_carries_on_by_itself() {
        for (cut, nth) in [(None, 0u32), (Some(points::WAIT_BEFORE_LINE), 1), (Some(points::WAIT_AFTER_LINE), 1)] {
            let tag = format!("fault-{}", cut.unwrap_or("none").replace('.', "_"));
            let (state, data) = (tmp(&format!("{tag}-s")), tmp(&format!("{tag}-d")));
            let store = RunStore::in_state_dir(&state);
            let mut l = start(RunStore::in_state_dir(&state), &data);
            l.node_started("step1", Some("L"));
            l.note("mount_fault", json!({"why": "stop_unconfirmed"}));
            l.note("end_decision", json!({"ending": "mount_fault", "then": "park", "skipped": ["park"], "why": "stop_unconfirmed"}));
            if let Some(c) = cut {
                arm(c, nth);
            }
            let fired = catch(|| l.wait_for_resume(&["mount_fault", "stop_unconfirmed"], &["park"])).is_err();
            crashpoints::disarm();
            assert_eq!(fired, cut.is_some(), "{tag}");
            let Loaded::Run(f) = store.load_active() else { panic!("{tag}: the run stays active") };
            if cut.is_none() || cut == Some(points::WAIT_AFTER_LINE) {
                assert_eq!(f.state.status, "waiting_for_resume", "{tag}");
            }
            let r = recover(&store, &data, &boot("boot-b")).unwrap();
            assert_eq!(r.decision, Decision::Wait(vec![Why::MountFault]), "{tag}");
            assert!(r.pending.is_none(), "{tag}: nothing assesses the devices and carries on");
            // a Resume by a person answers the fault
            let mut again = RunLog::reopen(RunStore::in_state_dir(&state), data.clone(), &r.run_id, "person", json!({}), "boot-c").unwrap();
            again.note("tick", json!({}));
            drop(again);
            let Loaded::Run(f) = store.load_active() else { panic!() };
            let read = read_journal_on(store.fs().as_ref(), &store.journal_path(&f.run_id)).unwrap();
            assert_eq!(unresolved_mount_fault(&read.entries), None, "{tag}");
        }
    }

    #[test]
    fn a_cut_at_every_new_crash_point_loses_no_frame_and_counts_none_twice() {
        let mut cuts = 0;
        for name in [
            points::FRAME_BEFORE_LINE,
            points::FRAME_AFTER_LINE,
            points::RECOVER_BEFORE_RENAME,
            points::RECOVER_AFTER_RENAME,
            points::RECOVER_BEFORE_DECISION,
            points::JOURNAL_MID_LINE,
            points::JOURNAL_BEFORE_SYNC,
            points::JOURNAL_AFTER_SYNC,
            points::STATE_BEFORE_RENAME,
            points::STATE_AFTER_RENAME,
        ] {
            for nth in 1..=30u32 {
                for in_recovery in [false, true] {
                    let tag = format!("cp-{}-{nth}-{in_recovery}", name.replace('.', "_"));
                    let (state, data) = (tmp(&format!("{tag}-s")), tmp(&format!("{tag}-d")));
                    let store = RunStore::in_state_dir(&state);
                    let fired;
                    if !in_recovery {
                        arm(name, nth);
                        fired = catch(|| script(&state, &data)).is_err();
                        crashpoints::disarm();
                    } else {
                        let mut l = start(RunStore::in_state_dir(&state), &data);
                        l.node_started("step1", Some("L"));
                        l.step_folder("step1", "s1");
                        for n in ["1.fits", "2.fits"] {
                            put_frame(&data, "s1", n);
                        }
                        put_frame(&data, "s1", "4.fits.part");
                        let _ = std::fs::write(data.join("s1/5.fits.part"), &fits_bytes()[..50]);
                        drop(l);
                        arm(name, nth);
                        fired = catch(|| recover(&store, &data, &boot("b"))).is_err();
                        crashpoints::disarm();
                    }
                    if !fired {
                        break;
                    }
                    cuts += 1;
                    check_after_restarts(&store, &data, &format!("{name} #{nth} recovery={in_recovery}"));
                }
            }
        }
        assert!(cuts >= 20, "the new points were reached ({cuts} cuts)");
    }

    #[test]
    fn a_power_cut_after_every_disk_operation_of_a_night_keeps_the_acknowledged_frames_and_counts_each_once() {
        let data = tmp("simcut-d");
        let fs = Arc::new(SimFs::new("/sim"));
        let store = RunStore::with_fs("/sim/runs", fs.clone());
        let mut l = RunLog::start(store, data.clone(), &doc(), Map::new(), "boot-a").unwrap();
        let mut acked: Vec<(usize, String)> = Vec::new();
        l.node_started("step1", Some("L"));
        l.step_folder("step1", "s1");
        for i in 1..=3 {
            put_frame(&data, "s1", &format!("{i}.fits"));
        }
        l.node_ended("step1", Some("L"), "done");
        for i in 1..=3 {
            acked.push((fs.op_count(), format!("s1/{i}.fits")));
        }
        l.finish("ended", "done");
        let n = fs.op_count();
        let mut cases = 0;
        for k in 0..=n {
            for dirs in [0usize, 2, 6] {
                for fate in [DataFate::Lost, DataFate::Kept, DataFate::Torn(4)] {
                    let crashed = Arc::new(fs.crash(k, &Choice::Level { dirs, data: fate }));
                    let store = RunStore::with_fs("/sim/runs", crashed.clone());
                    let r = recover(&store, &data, &boot("boot-b"));
                    cases += 1;
                    if let Some(r) = r {
                        if let Loaded::Run(f) = store.load_active() {
                            let j = read_journal_on(crashed.as_ref(), &store.journal_path(&r.run_id)).unwrap();
                            let accepted: Vec<&str> = j.entries.iter().filter(|e| e.k == "frame_accepted").filter_map(|e| e.fields.get("file").and_then(Value::as_str)).collect();
                            let uniq: BTreeSet<&&str> = accepted.iter().collect();
                            assert_eq!(accepted.len(), uniq.len(), "cut {k}: a frame counted twice");
                            assert_eq!(f.state, replay(&r.run_id, &j.entries), "cut {k}: snapshot and replay differ");
                            for (at, file) in &acked {
                                if *at <= k && j.entries.iter().any(|e| e.k == "step_folder") {
                                    assert!(accepted.contains(&file.as_str()), "cut {k}: lost the acknowledged frame {file}");
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(cases > 100);
    }
}
