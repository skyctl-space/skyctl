//! The run folder on the box's own disk, its append-only journal and the replay that rebuilds the position from it
//! (docs/project/deep-sky/persistent-run.md, "(a) What is saved"; ADR 0080). Pure files: no device, no engine, no route.
//!
//! ```text
//! <root>/active                 the id of the run that is not finished (absent: none)
//! <root>/<run>/document.json    the sequence document (`rundoc.rs`), replaced whole on every revision
//! <root>/<run>/run.state        a snapshot of the state, replaced whole: a shortcut, never the truth
//! <root>/<run>/run.journal      one line per fact, appended, never rewritten
//! ```
//!
//! The journal is the truth. A line is `{"n":1,"t":"<UTC>","k":"<kind>",...}#<crc32 in 8 hex digits>` and a line end. Only the LAST line can be
//! half written (a power cut mid-append): it is dropped when the run is read and cut off when the journal is next appended to. A bad line anywhere
//! else, a gap in `n`, a document or journal of a newer schema: the run is `Refused`, its files are never touched, and the app starts anyway.
//! The files are written in the order the design gives (the file, its sync, the rename, the folder's sync) with a named crash point
//! (`crashpoints.rs`) between the steps. Built ahead of the sequencer (PR S1 of persistent-run-testing.md), so nothing calls it yet.

#![allow(dead_code)]

use crate::crashpoints::{crash_point, points};
use crate::rundoc::{DocError, Document};
use crate::runfs::{parent_of, RealFs, RunFs};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many runs the box keeps, and how many bytes of them (persistent-run.md: "30 runs or 50 MB", taken as 50 MiB).
pub const KEEP_RUNS: usize = 30;
pub const KEEP_BYTES: u64 = 50 * 1024 * 1024;

/// The schema of `run.state` and of the journal's lines.
pub const STATE_SCHEMA: u32 = 1;

const ACTIVE: &str = "active";
const DOCUMENT: &str = "document.json";
const STATE: &str = "run.state";
const JOURNAL: &str = "run.journal";

// ---- the checksum ------------------------------------------------------------------------------------------------------------------------

/// CRC-32 (IEEE), bit by bit: a journal line is short and appended once a second at most.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

// ---- the journal -------------------------------------------------------------------------------------------------------------------------

/// One line of the journal. Fields this build does not know stay in `fields` (and in the file: lines are never rewritten).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub n: u64,
    pub t: String,
    pub k: String,
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

impl Entry {
    pub fn text(&self, key: &str) -> Option<&str> {
        self.fields.get(key).and_then(Value::as_str)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JournalError {
    /// A line that is not the last is bad, or `n` does not follow: the file is damaged and is not touched.
    Damaged { line: usize, why: String },
    Io(String),
}

/// What reading a journal gave.
#[derive(Debug, Default)]
pub struct Read_ {
    pub entries: Vec<Entry>,
    /// The bytes of a half-written last line that were left out (0: the file ended cleanly).
    pub dropped_tail: u64,
    /// The length of the good part of the file.
    pub good_len: u64,
}

fn encode(e: &Entry) -> Vec<u8> {
    let json = serde_json::to_string(e).unwrap_or_default();
    format!("{json}#{:08x}\n", crc32(json.as_bytes())).into_bytes()
}

fn decode(line: &str) -> Result<Entry, String> {
    let (json, sum) = line.rsplit_once('#').ok_or("no checksum")?;
    let want = u32::from_str_radix(sum, 16).map_err(|_| "a checksum that is not hexadecimal")?;
    if sum.len() != 8 || crc32(json.as_bytes()) != want {
        return Err("the checksum does not match".into());
    }
    serde_json::from_str(json).map_err(|e| e.to_string())
}

/// Reads a journal from its bytes (see the module's rules for what is dropped and what is damage).
pub fn read_bytes(bytes: &[u8]) -> Result<Read_, JournalError> {
    let mut out = Read_::default();
    let mut pos = 0usize;
    let mut line_no = 0usize;
    while pos < bytes.len() {
        line_no += 1;
        let Some(rel) = bytes[pos..].iter().position(|&b| b == b'\n') else {
            // no line end: the last line, half written
            out.dropped_tail = (bytes.len() - pos) as u64;
            break;
        };
        let end = pos + rel;
        let is_last = end + 1 == bytes.len();
        let parsed = std::str::from_utf8(&bytes[pos..end]).map_err(|_| "not text".to_string()).and_then(decode);
        match parsed {
            Ok(e) => {
                let want = out.entries.last().map(|p| p.n + 1).unwrap_or(1);
                if e.n != want {
                    return Err(JournalError::Damaged { line: line_no, why: format!("line number {} where {want} was expected", e.n) });
                }
                out.entries.push(e);
                out.good_len = (end + 1) as u64;
            }
            Err(_) if is_last => {
                out.dropped_tail = (bytes.len() - pos) as u64;
                break;
            }
            Err(why) => return Err(JournalError::Damaged { line: line_no, why }),
        }
        pos = end + 1;
    }
    Ok(out)
}

pub fn read_journal(path: &Path) -> Result<Read_, JournalError> {
    read_journal_on(&RealFs, path)
}

/// Held by everything that appends ONE line to a run's journal with a journal opened for it (the prologue, the pre-authorised chain, its Wait
/// button): two of them at once would number their lines alike and the journal would read as damaged. A live run writes through its own
/// `RunLog` and needs none.
pub(crate) static ONE_LINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn read_journal_on(fs: &dyn RunFs, path: &Path) -> Result<Read_, JournalError> {
    match fs.read(path) {
        Ok(b) => read_bytes(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Read_::default()),
        Err(e) => Err(JournalError::Io(e.to_string())),
    }
}

/// How an append is made durable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sync {
    /// `fdatasync` before `append` returns: an intention, or a result that must not be lost.
    Now,
    /// Left for `Journal::sync` (the groups of short frames).
    Later,
}

pub struct Journal {
    fs: Arc<dyn RunFs>,
    path: PathBuf,
    next_n: u64,
}

impl Journal {
    /// Opens the journal for appending. A half-written last line is cut off first (and the cut synced), so the next line starts clean. A damaged
    /// journal is an error and is not touched. A journal that did not exist is created, and the folder is synced so that its name outlives a power cut.
    pub fn open(path: &Path) -> Result<Journal, JournalError> {
        Journal::open_on(Arc::new(RealFs), path)
    }

    pub fn open_on(fs: Arc<dyn RunFs>, path: &Path) -> Result<Journal, JournalError> {
        let io = |e: std::io::Error| JournalError::Io(e.to_string());
        let read = read_journal_on(fs.as_ref(), path)?;
        if !fs.exists(path) {
            fs.append(path, &[]).map_err(io)?;
            fs.sync_file(path).map_err(io)?;
            fs.sync_dir(&parent_of(path));
        } else if read.dropped_tail > 0 {
            fs.truncate(path, read.good_len).map_err(io)?;
            fs.sync_file(path).map_err(io)?;
        }
        Ok(Journal { fs, path: path.to_path_buf(), next_n: read.entries.last().map(|e| e.n + 1).unwrap_or(1) })
    }

    pub fn next_n(&self) -> u64 {
        self.next_n
    }

    /// Appends one line and, with `Sync::Now`, syncs it. Returns the line's `n`.
    pub fn append(&mut self, t: &str, k: &str, fields: Map<String, Value>, how: Sync) -> std::io::Result<u64> {
        let e = Entry { n: self.next_n, t: t.to_string(), k: k.to_string(), fields };
        let bytes = encode(&e);
        let half = bytes.len() / 2;
        self.fs.append(&self.path, &bytes[..half])?;
        crash_point!(points::JOURNAL_MID_LINE);
        self.fs.append(&self.path, &bytes[half..])?;
        crash_point!(points::JOURNAL_BEFORE_SYNC);
        if how == Sync::Now {
            self.fs.sync_file(&self.path)?;
            crash_point!(points::JOURNAL_AFTER_SYNC);
        }
        self.next_n += 1;
        Ok(e.n)
    }

    pub fn sync(&mut self) -> std::io::Result<()> {
        self.fs.sync_file(&self.path)
    }
}

// ---- the state and the replay -----------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeState {
    /// `started`, `done`, `skipped`, `failed` (the words of `node_ended`'s `result`).
    pub state: String,
    pub attempts: u32,
}

/// What the journal says, in the shape the snapshot keeps. `journal_n` is the last line it includes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunState {
    pub schema_version: u32,
    pub run_id: String,
    pub document_revision: u32,
    pub journal_n: u64,
    /// `starting`, `running`, `paused`, `waiting_for_resume`, `stopped`, `ended`.
    pub status: String,
    pub nodes: BTreeMap<String, NodeState>,
    /// Frames accepted per node and filter (`""` for no filter).
    pub frames: BTreeMap<String, BTreeMap<String, u32>>,
    /// The file of every frame counted (relative to the capture folder): a frame is counted once whatever the journal says twice.
    pub frame_files: BTreeSet<String>,
    pub frames_not_counted: u32,
    /// The times of the interruptions found at starts.
    pub interruptions: Vec<String>,
}

impl RunState {
    pub fn new(run_id: &str) -> RunState {
        RunState {
            schema_version: STATE_SCHEMA,
            run_id: run_id.to_string(),
            document_revision: 1,
            journal_n: 0,
            status: "starting".into(),
            nodes: BTreeMap::new(),
            frames: BTreeMap::new(),
            frame_files: BTreeSet::new(),
            frames_not_counted: 0,
            interruptions: Vec::new(),
        }
    }

    pub fn frames_total(&self) -> u32 {
        self.frames.values().flat_map(|m| m.values()).sum()
    }

    /// Applies one line. A kind this build does not know changes nothing but `journal_n` (the line stays in the file). Never fails.
    pub fn apply(&mut self, e: &Entry) {
        self.journal_n = e.n;
        match e.k.as_str() {
            "run_started" => self.status = "running".into(),
            "node_started" => {
                if let Some(id) = e.text("node") {
                    let n = self.nodes.entry(id.to_string()).or_default();
                    n.state = "started".into();
                    n.attempts += 1;
                }
            }
            "node_ended" => {
                if let Some(id) = e.text("node") {
                    let n = self.nodes.entry(id.to_string()).or_default();
                    n.state = e.text("result").unwrap_or("done").to_string();
                }
            }
            "frame_accepted" => {
                if let (Some(node), Some(file)) = (e.text("node"), e.text("file")) {
                    if self.frame_files.insert(file.to_string()) {
                        *self.frames.entry(node.to_string()).or_default().entry(e.text("filter").unwrap_or("").to_string()).or_insert(0) += 1;
                    }
                }
            }
            "frame_not_counted" => self.frames_not_counted += 1,
            "paused" => self.status = "paused".into(),
            "recovery_wait" => self.status = "waiting_for_resume".into(),
            "resumed" | "unpaused" => self.status = "running".into(),
            "stopped_by_user" => self.status = "stopped".into(),
            "ended" => self.status = "ended".into(),
            "edit" => {
                if let Some(r) = e.fields.get("revision").and_then(Value::as_u64) {
                    self.document_revision = r as u32;
                }
            }
            "interrupted" => self.interruptions.push(e.t.clone()),
            _ => {}
        }
    }
}

/// The state after all of `entries`.
pub fn replay(run_id: &str, entries: &[Entry]) -> RunState {
    let mut s = RunState::new(run_id);
    for e in entries {
        s.apply(e);
    }
    s
}

/// The state from a snapshot and the lines after it. A snapshot that is of another run, newer than the journal (lines lost) or of another schema
/// is not used: the whole journal is replayed.
pub fn recover_state(run_id: &str, snapshot: Option<RunState>, entries: &[Entry]) -> RunState {
    let last = entries.last().map(|e| e.n).unwrap_or(0);
    match snapshot {
        Some(mut s) if s.run_id == run_id && s.schema_version == STATE_SCHEMA && s.journal_n <= last => {
            let from = s.journal_n;
            for e in entries.iter().filter(|e| e.n > from) {
                s.apply(e);
            }
            s
        }
        _ => replay(run_id, entries),
    }
}

// ---- the files ---------------------------------------------------------------------------------------------------------------------------

/// A run id is `run_` and letters, digits, `_` or `-`: it names a folder, so nothing else is accepted (the `active` file is read from a disk).
pub fn valid_run_id(id: &str) -> bool {
    id.len() > 4 && id.len() <= 64 && id.starts_with("run_") && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The file, its sync, a named point, the rename, a named point, the folder's sync: a power cut leaves the old file or the new one.
fn write_atomic(fs: &dyn RunFs, path: &Path, bytes: &[u8], before_rename: &'static str, after_rename: &'static str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs.write_new(&tmp, bytes)?;
    fs.sync_file(&tmp)?;
    crash_point!(before_rename);
    if let Err(e) = fs.rename(&tmp, path) {
        let _ = fs.remove_file(&tmp);
        return Err(e);
    }
    crash_point!(after_rename);
    fs.sync_dir(&parent_of(path));
    Ok(())
}

/// Why a run was found but not taken up. The files are as they were.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// The document is of a newer schema than this build knows.
    NewerSchema { found: u64 },
    DamagedDocument(String),
    DamagedJournal(String),
    /// A file that cannot be read.
    Unreadable(String),
    /// The `active` file holds something that is not a run id.
    BadActive,
}

#[derive(Debug)]
pub enum Loaded {
    /// No run is active.
    None,
    Run(Box<Found>),
    Refused { run_id: Option<String>, why: Refusal },
}

#[derive(Debug)]
pub struct Found {
    pub run_id: String,
    pub document: Document,
    pub state: RunState,
    /// The last line of the journal (what the next start reads to tell the cause).
    pub last: Option<Entry>,
    /// Bytes of a half-written last line that were not counted.
    pub dropped_tail: u64,
    /// Said in words for the log: a stale `active` that was cleared, a snapshot that was not used.
    pub notes: Vec<String>,
}

pub struct RunStore {
    root: PathBuf,
    fs: Arc<dyn RunFs>,
}

impl RunStore {
    pub fn new(root: impl Into<PathBuf>) -> RunStore {
        RunStore { root: root.into(), fs: Arc::new(RealFs) }
    }

    /// The same store over another file layer (the power-cut disk of the tests).
    pub fn with_fs(root: impl Into<PathBuf>, fs: Arc<dyn RunFs>) -> RunStore {
        RunStore { root: root.into(), fs }
    }

    /// The state folder's `runs` folder (`/var/lib/skyctl/runs` in the package).
    pub fn in_state_dir(state_dir: &Path) -> RunStore {
        RunStore::new(state_dir.join("runs"))
    }

    /// The file layer, so that the code around the store opens its journals on the same disk.
    #[cfg(test)]
    pub fn root_for_tests(&self) -> PathBuf {
        self.root.clone()
    }

    pub fn fs(&self) -> Arc<dyn RunFs> {
        self.fs.clone()
    }

    /// The ids of the runs kept on the box (the oldest are pruned).
    pub fn run_ids(&self) -> Vec<String> {
        self.fs.list(&self.root).map(|l| l.into_iter().filter(|e| e.is_dir && valid_run_id(&e.name)).map(|e| e.name).collect()).unwrap_or_default()
    }

    /// A run's document; None when it cannot be read.
    pub fn document(&self, run_id: &str) -> Option<Document> {
        Document::parse(&self.fs.read(&self.run_dir(run_id).join(DOCUMENT)).ok()?).ok()
    }

    pub fn run_dir(&self, run_id: &str) -> PathBuf {
        self.root.join(run_id)
    }

    pub fn journal_path(&self, run_id: &str) -> PathBuf {
        self.run_dir(run_id).join(JOURNAL)
    }

    /// Starts a run: the folder, the document, the `run_started` line (synced), then `active`. A power cut before the line leaves no run
    /// (`active` is never written first); between the line and `active` it leaves a run nobody points at, which is only a folder.
    pub fn start(&self, run_id: &str, doc: &Document, t: &str, run_started: Map<String, Value>) -> std::io::Result<Journal> {
        if !valid_run_id(run_id) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a run id"));
        }
        self.fs.create_dir_all(&self.run_dir(run_id))?;
        // the folders' own names must outlive a power cut before anything is acknowledged inside them (`active`'s sync covers the run's name)
        self.fs.sync_dir(&self.root);
        self.fs.sync_dir(&parent_of(&self.root));
        self.write_document(run_id, doc)?;
        crash_point!(points::START_BEFORE_RUN_STARTED);
        let mut j = Journal::open_on(self.fs.clone(), &self.journal_path(run_id)).map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        j.append(t, "run_started", run_started, Sync::Now)?;
        self.set_active(run_id)?;
        Ok(j)
    }

    pub fn write_document(&self, run_id: &str, doc: &Document) -> std::io::Result<()> {
        write_atomic(self.fs.as_ref(), &self.run_dir(run_id).join(DOCUMENT), &doc.to_vec(), points::DOCUMENT_BEFORE_RENAME, points::DOCUMENT_AFTER_RENAME)
    }

    pub fn write_state(&self, state: &RunState) -> std::io::Result<()> {
        let body = serde_json::to_vec_pretty(state).map_err(std::io::Error::other)?;
        write_atomic(self.fs.as_ref(), &self.run_dir(&state.run_id).join(STATE), &body, points::STATE_BEFORE_RENAME, points::STATE_AFTER_RENAME)
    }

    pub fn set_active(&self, run_id: &str) -> std::io::Result<()> {
        write_atomic(self.fs.as_ref(), &self.root.join(ACTIVE), run_id.as_bytes(), points::ACTIVE_BEFORE_RENAME, points::ACTIVE_AFTER_RENAME)
    }

    pub fn clear_active(&self) {
        let _ = self.fs.remove_file(&self.root.join(ACTIVE));
        let _ = self.fs.remove_file(&self.root.join("active.tmp"));
        self.fs.sync_dir(&self.root);
    }

    /// Removes the oldest finished runs beyond `max_runs` runs or `max_bytes` bytes together (the plan keeps 30 runs or 50 MiB:
    /// `KEEP_RUNS`, `KEEP_BYTES`). Never removed: the active run, a run that is not over (its journal says anything but `stopped` or `ended`: a
    /// resume may be pending), and any run whose files cannot be read or are of a newer schema or damaged (a person looks at those, a newer build
    /// wrote them). Oldest first by the time of its `run_started` line, then by id, so the same folder always gives the same removals. Call it when no
    /// run is being started. Returns the ids removed, oldest first.
    pub fn prune(&self, max_runs: usize, max_bytes: u64) -> std::io::Result<Vec<String>> {
        let active = self.fs.read(&self.root.join(ACTIVE)).ok().map(|b| String::from_utf8_lossy(&b).trim().to_string());
        struct Candidate {
            id: String,
            started: String,
            bytes: u64,
            protected: bool,
        }
        let mut runs = Vec::new();
        for e in self.fs.list(&self.root)? {
            if !e.is_dir || !valid_run_id(&e.name) {
                continue;
            }
            let dir = self.root.join(&e.name);
            let bytes = self.dir_bytes(&dir);
            let mut protected = active.as_deref() == Some(e.name.as_str());
            let mut started = String::new();
            match read_journal_on(self.fs.as_ref(), &dir.join(JOURNAL)) {
                Ok(j) => {
                    started = j.entries.first().map(|e| e.t.clone()).unwrap_or_default();
                    let state = replay(&e.name, &j.entries);
                    if !j.entries.is_empty() && state.status != "stopped" && state.status != "ended" {
                        protected = true;
                    }
                }
                Err(_) => protected = true,
            }
            // a folder with no document never became a run; one with a document that does not parse is for a person to look at
            if self.fs.read(&dir.join(DOCUMENT)).is_ok_and(|b| Document::parse(&b).is_err()) {
                protected = true;
            }
            runs.push(Candidate { id: e.name, started, bytes, protected });
        }
        runs.sort_by(|a, b| (&a.started, &a.id).cmp(&(&b.started, &b.id)));
        let mut count = runs.len();
        let mut total: u64 = runs.iter().map(|r| r.bytes).sum();
        let mut removed = Vec::new();
        for r in runs.iter().filter(|r| !r.protected) {
            if count <= max_runs && total <= max_bytes {
                break;
            }
            self.fs.remove_dir_all(&self.run_dir(&r.id))?;
            count -= 1;
            total -= r.bytes;
            removed.push(r.id.clone());
        }
        if !removed.is_empty() {
            self.fs.sync_dir(&self.root);
        }
        Ok(removed)
    }

    fn dir_bytes(&self, dir: &Path) -> u64 {
        self.fs.list(dir).map(|v| v.iter().map(|e| if e.is_dir { self.dir_bytes(&dir.join(&e.name)) } else { e.len }).sum()).unwrap_or(0)
    }

    /// What is on disk for the run that was not finished. Reads only (apart from clearing an `active` that points at nothing): a refused run's
    /// files are never changed, and nothing here panics or stops the app from starting.
    pub fn load_active(&self) -> Loaded {
        let text = match self.fs.read(&self.root.join(ACTIVE)).map(|b| String::from_utf8_lossy(&b).into_owned()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::None,
            Err(_) => return Loaded::Refused { run_id: None, why: Refusal::BadActive },
        };
        let run_id = text.trim().to_string();
        if !valid_run_id(&run_id) {
            return Loaded::Refused { run_id: None, why: Refusal::BadActive };
        }
        let refuse = |why| Loaded::Refused { run_id: Some(run_id.clone()), why };
        let mut notes = Vec::new();

        let journal = match read_journal_on(self.fs.as_ref(), &self.journal_path(&run_id)) {
            Ok(j) => j,
            Err(JournalError::Damaged { line, why }) => return refuse(Refusal::DamagedJournal(format!("line {line}: {why}"))),
            Err(JournalError::Io(e)) => return refuse(Refusal::Unreadable(e)),
        };
        if !journal.entries.iter().any(|e| e.k == "run_started") {
            // the start did not get as far as its first line: there is no run
            self.clear_active();
            notes.push(format!("{run_id} had no run_started line: nothing was running, `active` is cleared"));
            return Loaded::None;
        }
        let document = match self.fs.read(&self.run_dir(&run_id).join(DOCUMENT)) {
            Ok(b) => match Document::parse(&b) {
                Ok(d) => d,
                Err(DocError::Newer { found, .. }) => return refuse(Refusal::NewerSchema { found }),
                Err(DocError::Damaged(w)) => return refuse(Refusal::DamagedDocument(w)),
            },
            Err(e) => return refuse(Refusal::Unreadable(e.to_string())),
        };
        let snapshot = match self.fs.read(&self.run_dir(&run_id).join(STATE)) {
            Ok(b) => match serde_json::from_slice::<RunState>(&b) {
                Ok(s) => Some(s),
                Err(e) => {
                    notes.push(format!("run.state was not used ({e}): the state is rebuilt from the journal"));
                    None
                }
            },
            Err(_) => None,
        };
        let state = recover_state(&run_id, snapshot, &journal.entries);
        Loaded::Run(Box::new(Found { run_id, document, state, last: journal.entries.last().cloned(), dropped_tail: journal.dropped_tail, notes }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crashpoints::{self, arm, catch};
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-runstore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fields(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    fn frame(node: &str, filter: &str, file: &str) -> Map<String, Value> {
        fields(json!({"node": node, "filter": filter, "file": file, "size": 1000}))
    }

    fn doc() -> Document {
        Document::parse(br#"{"schema_version":1,"revision":1,"targets":[{"id":"t1","kind":"target","children":[{"id":"e1","kind":"expose"}]}]}"#).unwrap()
    }

    const T: &str = "2026-12-20T22:00:00Z";
    const RUN: &str = "run_test1";

    fn loaded_run(store: &RunStore) -> Found {
        match store.load_active() {
            Loaded::Run(f) => *f,
            other => panic!("expected a run, got {other:?}"),
        }
    }

    #[test]
    fn the_checksum_is_the_standard_one() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn a_run_is_started_read_back_and_numbering_continues() {
        let store = RunStore::new(tmp("basic"));
        let mut j = store.start(RUN, &doc(), T, fields(json!({"boot": "b1"}))).unwrap();
        j.append(T, "node_started", fields(json!({"node": "e1"})), Sync::Now).unwrap();
        j.append(T, "frame_accepted", frame("e1", "L", "a/1.fits"), Sync::Now).unwrap();
        drop(j);
        let f = loaded_run(&store);
        assert_eq!(f.state.status, "running");
        assert_eq!(f.state.frames_total(), 1);
        assert_eq!(f.state.journal_n, 3);
        assert_eq!(f.document, doc());
        let mut j = Journal::open(&store.journal_path(RUN)).unwrap();
        assert_eq!(j.next_n(), 4, "the numbers continue after a restart");
        j.append(T, "frame_accepted", frame("e1", "L", "a/2.fits"), Sync::Now).unwrap();
        assert_eq!(loaded_run(&store).state.frames_total(), 2);
    }

    #[test]
    fn a_frame_that_the_journal_says_twice_is_counted_once() {
        let mut es = Vec::new();
        for (i, f) in ["a.fits", "b.fits", "a.fits"].iter().enumerate() {
            es.push(Entry { n: i as u64 + 1, t: T.into(), k: "frame_accepted".into(), fields: frame("e1", "L", f) });
        }
        assert_eq!(replay(RUN, &es).frames_total(), 2);
    }

    #[test]
    fn unknown_kinds_and_fields_are_kept_in_the_journal_and_change_nothing_else() {
        let store = RunStore::new(tmp("unknown"));
        let mut j = store.start(RUN, &doc(), T, Map::new()).unwrap();
        j.append(T, "from_the_future", fields(json!({"x": [1, 2], "node": "e1"})), Sync::Now).unwrap();
        j.append(T, "frame_accepted", fields(json!({"node": "e1", "file": "f", "new_field": {"a": 1}})), Sync::Now).unwrap();
        let read = read_journal(&store.journal_path(RUN)).unwrap();
        assert_eq!(read.entries[1].fields["x"], json!([1, 2]));
        assert_eq!(read.entries[2].fields["new_field"], json!({"a": 1}));
        assert_eq!(loaded_run(&store).state.frames_total(), 1);
    }

    #[test]
    fn a_half_written_last_line_is_dropped_at_every_byte_and_never_fails_the_read() {
        let store = RunStore::new(tmp("torn"));
        let mut j = store.start(RUN, &doc(), T, Map::new()).unwrap();
        j.append(T, "frame_accepted", frame("e1", "L", "1.fits"), Sync::Now).unwrap();
        let path = store.journal_path(RUN);
        let whole = std::fs::read(&path).unwrap();
        let start_of_last = whole[..whole.len() - 1].iter().rposition(|&b| b == b'\n').unwrap() + 1;
        for cut in start_of_last..whole.len() {
            let read = read_bytes(&whole[..cut]).unwrap_or_else(|e| panic!("cut at {cut}: {e:?}"));
            assert_eq!(read.entries.len(), 1, "cut at {cut}: only the complete line counts");
            assert_eq!(read.dropped_tail as usize, cut - start_of_last);
        }
        // the same, on the disk: the run loads without the frame and an append cleans the tail
        std::fs::write(&path, &whole[..whole.len() - 7]).unwrap();
        let f = loaded_run(&store);
        assert_eq!((f.state.frames_total(), f.dropped_tail > 0), (0, true));
        let mut j = Journal::open(&path).unwrap();
        assert_eq!(j.next_n(), 2);
        j.append(T, "frame_accepted", frame("e1", "L", "1.fits"), Sync::Now).unwrap();
        let f = loaded_run(&store);
        assert_eq!((f.state.frames_total(), f.dropped_tail), (1, 0));
    }

    #[test]
    fn a_bad_line_in_the_middle_or_a_gap_is_damage_and_the_file_is_not_touched() {
        let store = RunStore::new(tmp("damage"));
        let mut j = store.start(RUN, &doc(), T, Map::new()).unwrap();
        for i in 0..3 {
            j.append(T, "frame_accepted", frame("e1", "L", &format!("{i}.fits")), Sync::Now).unwrap();
        }
        let path = store.journal_path(RUN);
        let good = std::fs::read(&path).unwrap();
        let mut bad = good.clone();
        bad[20] ^= 0x01; // inside line 1
        std::fs::write(&path, &bad).unwrap();
        assert!(matches!(read_bytes(&bad), Err(JournalError::Damaged { line: 1, .. })));
        match store.load_active() {
            Loaded::Refused { run_id, why: Refusal::DamagedJournal(_) } => assert_eq!(run_id.as_deref(), Some(RUN)),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read(&path).unwrap(), bad, "the damaged journal is kept as it is");
        assert!(Journal::open(&path).is_err());
        // a line missing from the middle is a gap in n
        let lines: Vec<&[u8]> = good.split_inclusive(|&b| b == b'\n').collect();
        let gap: Vec<u8> = [lines[0], lines[2], lines[3]].concat();
        assert!(matches!(read_bytes(&gap), Err(JournalError::Damaged { line: 2, .. })));
    }

    #[test]
    fn a_newer_or_damaged_document_refuses_the_run_and_changes_no_file() {
        let store = RunStore::new(tmp("refuse"));
        store.start(RUN, &doc(), T, Map::new()).unwrap();
        let dir = store.run_dir(RUN);
        let snapshot = |d: &Path| -> Vec<(String, Vec<u8>)> {
            let mut v: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
            v.sort();
            v
        };
        for (body, expect_newer) in [(&br#"{"schema_version":9,"targets":[]}"#[..], true), (b"{ not json", false), (b"", false)] {
            std::fs::write(dir.join(DOCUMENT), body).unwrap();
            let before = (snapshot(&dir), std::fs::read(store.root.join(ACTIVE)).unwrap());
            match store.load_active() {
                Loaded::Refused { why: Refusal::NewerSchema { found: 9 }, .. } => assert!(expect_newer),
                Loaded::Refused { why: Refusal::DamagedDocument(_), .. } => assert!(!expect_newer),
                other => panic!("{other:?}"),
            }
            assert_eq!((snapshot(&dir), std::fs::read(store.root.join(ACTIVE)).unwrap()), before, "nothing was written, removed or renamed");
        }
        std::fs::write(store.root.join(ACTIVE), "../../etc").unwrap();
        assert!(matches!(store.load_active(), Loaded::Refused { why: Refusal::BadActive, .. }));
    }

    #[test]
    fn an_active_run_with_no_run_started_is_no_run() {
        let store = RunStore::new(tmp("norun"));
        std::fs::create_dir_all(store.run_dir(RUN)).unwrap();
        store.write_document(RUN, &doc()).unwrap();
        store.set_active(RUN).unwrap();
        assert!(matches!(store.load_active(), Loaded::None));
        assert!(!store.root.join(ACTIVE).exists(), "the stale pointer is cleared");
        assert!(matches!(store.load_active(), Loaded::None));
    }

    /// The script every crash test cuts: start, frames, a snapshot, an edit, more frames. Returns the frames whose append returned.
    fn script(store: &RunStore, acked: &mut Vec<String>) -> std::io::Result<()> {
        let mut d = doc();
        let mut j = store.start(RUN, &d, T, fields(json!({"boot": "b1"})))?;
        let mut state = RunState::new(RUN);
        state.apply(&Entry { n: 1, t: T.into(), k: "run_started".into(), fields: Map::new() });
        for i in 0..6 {
            let file = format!("f{i}.fits");
            let n = j.append(T, "frame_accepted", frame("e1", "L", &file), Sync::Now)?;
            acked.push(file.clone());
            state.apply(&Entry { n, t: T.into(), k: "frame_accepted".into(), fields: frame("e1", "L", &file) });
            if i == 2 {
                store.write_state(&state)?;
            }
            if i == 3 {
                d.revision = 2;
                store.write_document(RUN, &d)?;
                j.append(T, "edit", fields(json!({"revision": 2})), Sync::Now)?;
            }
        }
        Ok(())
    }

    #[test]
    fn a_cut_at_every_crash_point_and_every_visit_leaves_a_run_that_loads_with_no_frame_lost_or_doubled() {
        let mut cuts = 0;
        for &name in crashpoints::ALL {
            let name: &'static str = name;
            for nth in 1..=40u32 {
                let store = RunStore::new(tmp(&format!("cp-{}-{nth}", name.replace('.', "_"))));
                let mut acked = Vec::new();
                arm(name, nth);
                let cut = catch(|| script(&store, &mut acked).unwrap());
                crashpoints::disarm();
                if cut.is_ok() {
                    break; // the point is not reached an nth time: done with this one
                }
                cuts += 1;
                match store.load_active() {
                    Loaded::None => assert!(acked.is_empty(), "{name} #{nth}: a run with acknowledged frames must load"),
                    Loaded::Run(f) => {
                        let counted: Vec<&String> = f.state.frame_files.iter().collect();
                        for a in &acked {
                            assert!(f.state.frame_files.contains(a), "{name} #{nth}: lost the accepted frame {a}");
                        }
                        assert!(counted.len() <= acked.len() + 1, "{name} #{nth}: more frames than were ever written");
                        assert_eq!(f.state.frames_total() as usize, counted.len(), "{name} #{nth}: counted twice");
                        // the snapshot, whichever one is on disk, gives the same state as the journal alone
                        let journal = read_journal(&store.journal_path(RUN)).unwrap();
                        assert_eq!(f.state, replay(RUN, &journal.entries), "{name} #{nth}: snapshot and replay differ");
                        // the next start carries on numbering and the document is a whole revision
                        let mut j = Journal::open(&store.journal_path(RUN)).unwrap();
                        assert_eq!(j.next_n(), f.state.journal_n + 1);
                        j.append(T, "frame_accepted", frame("e1", "L", "after.fits"), Sync::Now).unwrap();
                        assert_eq!(loaded_run(&store).state.frames_total(), f.state.frames_total() + 1);
                        assert!(f.document.revision == 1 || f.document.revision == 2);
                    }
                    Loaded::Refused { why, .. } => panic!("{name} #{nth}: a power cut must never refuse the run: {why:?}"),
                }
            }
        }
        assert!(cuts > 30, "the script reached every point several times ({cuts} cuts)");
    }

    #[test]
    fn a_cut_between_the_snapshot_file_and_its_rename_keeps_the_old_one_and_a_temp_file() {
        let store = RunStore::new(tmp("snap"));
        let mut j = store.start(RUN, &doc(), T, Map::new()).unwrap();
        j.append(T, "frame_accepted", frame("e1", "L", "1.fits"), Sync::Now).unwrap();
        let old = loaded_run(&store).state;
        store.write_state(&old).unwrap();
        j.append(T, "frame_accepted", frame("e1", "L", "2.fits"), Sync::Now).unwrap();
        let mut newer = old.clone();
        newer.journal_n = 3;
        arm(points::STATE_BEFORE_RENAME, 1);
        assert_eq!(catch(|| store.write_state(&newer).unwrap()).unwrap_err(), points::STATE_BEFORE_RENAME);
        let on_disk: RunState = serde_json::from_slice(&std::fs::read(store.run_dir(RUN).join(STATE)).unwrap()).unwrap();
        assert_eq!(on_disk, old, "the old snapshot is whole");
        assert_eq!(loaded_run(&store).state.frames_total(), 2, "old snapshot plus the journal");
    }

    #[test]
    fn a_snapshot_of_another_run_or_ahead_of_the_journal_is_not_used() {
        let es: Vec<Entry> = (1..=3).map(|n| Entry { n, t: T.into(), k: "frame_accepted".into(), fields: frame("e1", "L", &format!("{n}.fits")) }).collect();
        let mut ahead = replay(RUN, &es);
        ahead.journal_n = 99;
        ahead.frames.clear();
        assert_eq!(recover_state(RUN, Some(ahead), &es), replay(RUN, &es));
        let other = replay("run_other", &es);
        assert_eq!(recover_state(RUN, Some(other), &es), replay(RUN, &es));
    }

    // ---- properties (a seeded generator: a failing seed is printed and can be run again) ----

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    fn generate(seed: u64) -> Vec<Entry> {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let kinds = ["node_started", "node_ended", "frame_accepted", "frame_accepted", "frame_accepted", "frame_not_counted", "paused", "resumed", "edit", "interrupted", "from_the_future", "decision"];
        let mut es = vec![Entry { n: 1, t: T.into(), k: "run_started".into(), fields: Map::new() }];
        let mut files = 0u64;
        for n in 2..(2 + r.below(60)) {
            let k = kinds[r.below(kinds.len() as u64) as usize];
            let node = format!("n{}", r.below(4));
            let mut f = Map::new();
            f.insert("node".into(), json!(node));
            match k {
                "frame_accepted" => {
                    // sometimes the same file again (a line written twice by a retry)
                    let file = if files > 0 && r.below(5) == 0 { r.below(files) } else { files += 1; files - 1 };
                    f.insert("file".into(), json!(format!("{node}/{file}.fits")));
                    f.insert("filter".into(), json!(["L", "R", "G"][r.below(3) as usize]));
                }
                "node_ended" => {
                    f.insert("result".into(), json!(["done", "skipped", "failed"][r.below(3) as usize]));
                }
                "edit" => {
                    f.insert("revision".into(), json!(r.below(9) + 1));
                }
                _ => {}
            }
            es.push(Entry { n, t: T.into(), k: k.into(), fields: f });
        }
        es
    }

    #[test]
    fn property_every_prefix_replays_counts_never_go_down_and_a_frame_is_counted_once() {
        for seed in 1..=300u64 {
            let es = generate(seed);
            let mut prev = 0;
            for i in 0..=es.len() {
                let s = replay(RUN, &es[..i]);
                assert!(s.frames_total() >= prev, "seed {seed}, prefix {i}: a count went down");
                prev = s.frames_total();
                let distinct: BTreeSet<_> = es[..i].iter().filter(|e| e.k == "frame_accepted").filter_map(|e| e.text("file")).collect();
                assert_eq!(s.frames_total() as usize, distinct.len(), "seed {seed}, prefix {i}: counted twice or lost");
                assert_eq!(s.journal_n, if i == 0 { 0 } else { es[i - 1].n });
            }
        }
    }

    #[test]
    fn property_a_snapshot_at_any_line_plus_the_lines_after_it_equals_the_replay() {
        for seed in 1..=200u64 {
            let es = generate(seed);
            let full = replay(RUN, &es);
            for i in 0..=es.len() {
                let snap = replay(RUN, &es[..i]);
                let json = serde_json::to_vec(&snap).unwrap();
                let snap: RunState = serde_json::from_slice(&json).unwrap();
                assert_eq!(recover_state(RUN, Some(snap), &es), full, "seed {seed}, snapshot at {i}");
            }
        }
    }

    #[test]
    fn property_a_power_cut_at_any_byte_of_the_file_keeps_exactly_the_complete_lines() {
        for seed in 1..=60u64 {
            let es = generate(seed);
            let bytes: Vec<u8> = es.iter().flat_map(encode).collect();
            let mut ends = Vec::new();
            let mut at = 0;
            for e in &es {
                at += encode(e).len();
                ends.push(at);
            }
            for cut in 0..=bytes.len() {
                let read = read_bytes(&bytes[..cut]).unwrap_or_else(|e| panic!("seed {seed}, cut {cut}: {e:?}"));
                let complete = ends.iter().filter(|&&e| e <= cut).count();
                assert_eq!(read.entries.len(), complete, "seed {seed}, cut {cut}");
                assert_eq!(read.entries, es[..complete], "seed {seed}, cut {cut}");
            }
        }
    }

    // ---- the power-cut disk (simdisk.rs): unsynced data and unsynced names are lost ----

    use crate::simdisk::{Choice, DataFate, SimFs};

    const BASE: &str = "/sim";

    fn sim_store() -> (Arc<SimFs>, RunStore) {
        let fs = Arc::new(SimFs::new(BASE));
        let store = RunStore::with_fs(format!("{BASE}/runs"), fs.clone());
        (fs, store)
    }

    /// What the script was told came back, and at which operation: a power cut before that operation may lose it, one after never may.
    #[derive(Default)]
    struct Rec {
        started_at: Option<usize>,
        acked: Vec<(usize, String)>,
    }

    fn sim_script(store: &RunStore, fs: &SimFs, rec: &mut Rec) -> std::io::Result<()> {
        let mut d = doc();
        let mut j = store.start(RUN, &d, T, fields(json!({"boot": "b1"})))?;
        rec.started_at = Some(fs.op_count());
        let mut state = RunState::new(RUN);
        state.apply(&Entry { n: 1, t: T.into(), k: "run_started".into(), fields: Map::new() });
        for i in 0..6 {
            let file = format!("f{i}.fits");
            let n = j.append(T, "frame_accepted", frame("e1", "L", &file), Sync::Now)?;
            rec.acked.push((fs.op_count(), file.clone()));
            state.apply(&Entry { n, t: T.into(), k: "frame_accepted".into(), fields: frame("e1", "L", &file) });
            if i == 2 {
                store.write_state(&state)?;
            }
            if i == 3 {
                d.revision = 2;
                store.write_document(RUN, &d)?;
                j.append(T, "edit", fields(json!({"revision": 2})), Sync::Now)?;
            }
        }
        // a group of short frames: their lines are synced once, at the end
        let mut group = Vec::new();
        for i in 6..10 {
            let file = format!("f{i}.fits");
            j.append(T, "frame_accepted", frame("e1", "L", &file), Sync::Later)?;
            group.push(file);
        }
        j.sync()?;
        for f in group {
            rec.acked.push((fs.op_count(), f));
        }
        Ok(())
    }

    /// Everything a recovery must hold on a disk after a power cut at operation `k`.
    fn check_cut(fs: &SimFs, rec: &Rec, k: usize, choice: &Choice, may_refuse: bool) {
        let ctx = format!("cut after op {k} with {choice:?}");
        let crashed = Arc::new(fs.crash(k, choice));
        let store = RunStore::with_fs(format!("{BASE}/runs"), crashed.clone());
        let before = crashed.dump();
        let acked: Vec<&String> = rec.acked.iter().filter(|(at, _)| *at <= k).map(|(_, f)| f).collect();
        match store.load_active() {
            Loaded::None => {
                assert!(acked.is_empty(), "{ctx}: frames were acknowledged but the run is gone");
                assert!(rec.started_at.is_none_or(|s| s > k), "{ctx}: the run had started (active synced) and is gone");
            }
            Loaded::Run(f) => {
                for a in &acked {
                    assert!(f.state.frame_files.contains(*a), "{ctx}: lost the acknowledged frame {a}");
                }
                assert!(f.state.frame_files.len() <= 10, "{ctx}: more frames than were ever written");
                assert_eq!(f.state.frames_total() as usize, f.state.frame_files.len(), "{ctx}: a frame counted twice");
                let journal = read_journal_on(crashed.as_ref(), &store.journal_path(RUN)).unwrap();
                assert_eq!(f.state, replay(RUN, &journal.entries), "{ctx}: the snapshot and the replay differ");
                assert!(f.state.document_revision <= f.document.revision, "{ctx}: an edit line without its document revision");
                assert!(f.document.revision == 1 || f.document.revision == 2, "{ctx}: a mixed document");
                // the next start carries on: numbering continues, a new frame counts once
                let mut j = Journal::open_on(crashed.clone(), &store.journal_path(RUN)).unwrap();
                assert_eq!(j.next_n(), f.state.journal_n + 1, "{ctx}");
                j.append(T, "frame_accepted", frame("e1", "L", "after.fits"), Sync::Now).unwrap();
                assert_eq!(loaded_run_on(&store).state.frames_total(), f.state.frames_total() + 1, "{ctx}");
            }
            Loaded::Refused { why, .. } => {
                assert!(may_refuse, "{ctx}: a power cut must never refuse the run: {why:?}");
                assert_eq!(crashed.dump(), before, "{ctx}: a refused run's files must not change");
            }
        }
    }

    fn loaded_run_on(store: &RunStore) -> Found {
        loaded_run(store)
    }

    fn scripted_disk() -> (Arc<SimFs>, Rec) {
        let (fs, store) = sim_store();
        let mut rec = Rec::default();
        sim_script(&store, &fs, &mut rec).unwrap();
        (fs, rec)
    }

    #[test]
    fn the_script_on_the_power_cut_disk_ends_with_everything_counted() {
        let (fs, store) = sim_store();
        let mut rec = Rec::default();
        sim_script(&store, &fs, &mut rec).unwrap();
        assert_eq!(loaded_run(&store).state.frames_total(), 10);
        // and when nothing is cut every file is there after the last operation, whatever the fate of unsynced data
        for data in [DataFate::Lost, DataFate::Kept, DataFate::Torn(3)] {
            check_cut(&fs, &rec, fs.op_count(), &Choice::Level { dirs: 0, data }, false);
        }
    }

    #[test]
    fn a_power_cut_after_every_operation_with_every_fate_of_the_unsynced_leaves_a_run_that_loads() {
        let (fs, rec) = scripted_disk();
        let n = fs.op_count();
        assert!(n > 40, "the script made {n} operations");
        let mut cases = 0;
        for k in 0..=n {
            for dirs in 0..=4 {
                for data in [DataFate::Lost, DataFate::Kept, DataFate::Torn(1), DataFate::Torn(4), DataFate::Torn(7)] {
                    check_cut(&fs, &rec, k, &Choice::Level { dirs, data }, false);
                    cases += 1;
                }
            }
        }
        assert!(cases > 400);
    }

    #[test]
    fn seeded_power_cuts_cut_a_write_at_any_byte_and_lose_any_unsynced_name() {
        let (fs, rec) = scripted_disk();
        for seed in 1..=400u64 {
            let k = (seed as usize * 7) % (fs.op_count() + 1);
            check_cut(&fs, &rec, k, &Choice::Random { seed, holes: false }, false);
        }
    }

    #[test]
    fn a_disk_that_leaves_holes_in_unsynced_appends_never_breaks_the_run_it_loads_or_refuses_it_untouched() {
        let (fs, rec) = scripted_disk();
        for seed in 1..=400u64 {
            let k = (seed as usize * 5) % (fs.op_count() + 1);
            check_cut(&fs, &rec, k, &Choice::Random { seed, holes: true }, true);
        }
    }

    #[test]
    fn a_run_cut_twice_in_a_row_still_loads_and_never_loses_what_was_acknowledged() {
        let (fs, _rec) = scripted_disk();
        for seed in 1..=60u64 {
            let k = (seed as usize * 11) % (fs.op_count() + 1);
            let first = Arc::new(fs.crash(k, &Choice::Random { seed, holes: false }));
            let store = RunStore::with_fs(format!("{BASE}/runs"), first.clone());
            let Loaded::Run(f) = store.load_active() else { continue };
            let before: BTreeSet<String> = f.state.frame_files.clone();
            // the run carries on after the first cut: a frame, a snapshot, a frame; then the power goes again
            let mut j = Journal::open_on(first.clone(), &store.journal_path(RUN)).unwrap();
            j.append(T, "interrupted", Map::new(), Sync::Now).unwrap();
            j.append(T, "frame_accepted", frame("e1", "L", "g1.fits"), Sync::Now).unwrap();
            let acked_at = first.op_count();
            store.write_state(&loaded_run(&store).state).unwrap();
            j.append(T, "frame_accepted", frame("e1", "L", "g2.fits"), Sync::Now).unwrap();
            for k2 in 0..=first.op_count() {
                for dirs in [0, 1, 9] {
                    for data in [DataFate::Lost, DataFate::Kept, DataFate::Torn(4)] {
                        let second = Arc::new(first.crash(k2, &Choice::Level { dirs, data }));
                        let s2 = RunStore::with_fs(format!("{BASE}/runs"), second);
                        let Loaded::Run(g) = s2.load_active() else { panic!("seed {seed} k2 {k2}: the run was lost") };
                        assert!(before.is_subset(&g.state.frame_files), "seed {seed} k2 {k2}: a frame that was on the disk before is gone");
                        if k2 >= acked_at {
                            assert!(g.state.frame_files.contains("g1.fits"), "seed {seed} k2 {k2}");
                        }
                        assert_eq!(g.state.frames_total() as usize, g.state.frame_files.len());
                    }
                }
            }
        }
    }

    #[test]
    fn a_run_whose_folder_names_were_never_synced_would_be_lost_and_this_store_syncs_them() {
        // the lines of the journal are synced, the run is acknowledged: the names of runs/, the run and run.journal must be durable too
        let (fs, store) = sim_store();
        let mut j = store.start(RUN, &doc(), T, Map::new()).unwrap();
        j.append(T, "frame_accepted", frame("e1", "L", "a.fits"), Sync::Now).unwrap();
        let crashed = Arc::new(fs.crash(fs.op_count(), &Choice::Level { dirs: 0, data: DataFate::Lost }));
        let s = RunStore::with_fs(format!("{BASE}/runs"), crashed);
        assert_eq!(loaded_run(&s).state.frames_total(), 1);
    }

    // ---- retention ----

    fn finished_run(store: &RunStore, id: &str, t: &str, kind: &str, pad: usize) {
        let mut j = store.start(id, &doc(), t, Map::new()).unwrap();
        j.append(t, "frame_accepted", frame("e1", "L", &format!("{id}.fits")), Sync::Now).unwrap();
        if !kind.is_empty() {
            j.append(t, kind, Map::new(), Sync::Now).unwrap();
        }
        std::fs::write(store.run_dir(id).join("big.bin"), vec![0u8; pad]).unwrap();
    }

    fn run_ids(store: &RunStore) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&store.root).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn retention_removes_the_oldest_finished_runs_beyond_the_count_and_never_the_active_or_an_unfinished_one() {
        let store = RunStore::new(tmp("keep-count"));
        for i in 0..8 {
            finished_run(&store, &format!("run_{i:02}"), &format!("2026-12-{:02}T22:00:00Z", 10 + i), "ended", 10);
        }
        // run_00, the oldest, was never finished (a resume may be pending), run_01 is stopped; the newest is the active one
        std::fs::remove_dir_all(store.run_dir("run_00")).unwrap();
        finished_run(&store, "run_00", "2026-12-09T22:00:00Z", "", 10);
        store.set_active("run_07").unwrap();
        let removed = store.prune(4, u64::MAX).unwrap();
        assert_eq!(removed, vec!["run_01", "run_02", "run_03", "run_04"], "oldest first, run_00 is not over");
        assert_eq!(run_ids(&store), vec!["run_00", "run_05", "run_06", "run_07"]);
        // the same folder gives the same answer again, and nothing more goes
        assert!(store.prune(4, u64::MAX).unwrap().is_empty());
        // asking for fewer than the protected ones leaves them
        let removed = store.prune(1, u64::MAX).unwrap();
        assert_eq!(removed, vec!["run_05", "run_06"]);
        assert_eq!(run_ids(&store), vec!["run_00", "run_07"]);
        assert!(matches!(store.load_active(), Loaded::Run(_)));
    }

    #[test]
    fn retention_by_size_removes_the_oldest_until_the_rest_fits() {
        let store = RunStore::new(tmp("keep-bytes"));
        for i in 0..5 {
            finished_run(&store, &format!("run_{i}"), &format!("2026-12-1{i}T22:00:00Z"), "stopped_by_user", 1000);
        }
        let one = store.dir_bytes(&store.run_dir("run_0"));
        assert!(one > 1000);
        let removed = store.prune(100, one * 2 + 10).unwrap();
        assert_eq!(removed, vec!["run_0", "run_1", "run_2"]);
        assert_eq!(run_ids(&store), vec!["run_3", "run_4"]);
    }

    #[test]
    fn retention_leaves_a_run_it_cannot_read_or_of_a_newer_schema_and_one_a_person_has_not_looked_at() {
        let store = RunStore::new(tmp("keep-odd"));
        finished_run(&store, "run_a", "2026-12-01T22:00:00Z", "ended", 1);
        finished_run(&store, "run_b", "2026-12-02T22:00:00Z", "ended", 1);
        finished_run(&store, "run_c", "2026-12-03T22:00:00Z", "ended", 1);
        std::fs::write(store.run_dir("run_a").join(JOURNAL), b"garbage\nmore garbage\n").unwrap();
        let mut newer: Value = serde_json::from_slice(&std::fs::read(store.run_dir("run_b").join(DOCUMENT)).unwrap()).unwrap();
        newer["schema_version"] = json!(99);
        std::fs::write(store.run_dir("run_b").join(DOCUMENT), serde_json::to_vec(&newer).unwrap()).unwrap();
        store.clear_active(); // the last one started is the active one
        let removed = store.prune(0, 0).unwrap();
        assert_eq!(removed, vec!["run_c"]);
        assert_eq!(run_ids(&store), vec!["run_a", "run_b"]);
    }

    #[test]
    fn retention_ignores_what_is_not_a_run_folder_and_a_missing_root() {
        let store = RunStore::new(tmp("keep-other"));
        std::fs::create_dir_all(store.root.join("not-a-run")).unwrap();
        std::fs::write(store.root.join("stray.txt"), b"x").unwrap();
        assert!(store.prune(0, 0).unwrap().is_empty());
        assert!(store.root.join("not-a-run").exists());
    }

    #[test]
    fn retention_works_on_the_power_cut_disk_too_and_what_it_removed_stays_removed_only_once_synced() {
        let (fs, store) = sim_store();
        for i in 0..3 {
            let mut j = store.start(&format!("run_{i}"), &doc(), &format!("2026-12-1{i}T22:00:00Z"), Map::new()).unwrap();
            j.append(T, "ended", Map::new(), Sync::Now).unwrap();
        }
        assert_eq!(store.prune(1, u64::MAX).unwrap(), vec!["run_0", "run_1"]);
        let crashed = fs.crash(fs.op_count(), &Choice::Level { dirs: 0, data: DataFate::Lost });
        assert_eq!(RunStore::with_fs(format!("{BASE}/runs"), Arc::new(crashed)).prune(100, u64::MAX).unwrap(), Vec::<String>::new());
    }
}
