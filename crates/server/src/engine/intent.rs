//! The motion-intent record (stage 1 plan, revision 2, PR 28; liveness rule 4): a move of ours is written down BEFORE the command is sent and
//! cleared when our stop is sent (or, for a bounded move, when the mount reports it has finished), so that a process that dies during a move
//! (a crash, a watchdog restart, a kill) does not leave the mount moving with ADR 0030 saying "not ours, send nothing" at the next start.
//!
//! - The record is one small file in the box's own state folder (next to the settings file, not on the capture drive).
//! - The write is OFF the engine thread (a tiny writer thread): a pad press never waits for the disk. A write that has not landed yet, or that
//!   failed, is "unknown": the engine says so once (`motion_intent_write_failed`) and logs it, and a graceful shutdown clears the record last.
//!   What is NOT covered, and cannot be from this process: a kill in the few milliseconds before the write lands (the pad's lease, the
//!   driver's own stop on drop and the mount's own limits are what remain).
//! - At the first mount a start-up meets, a CONTINUOUS record (the pad) means the move was ours: our stop is sent and confirmed inside ADR
//!   0030's window (`recover_intent`). A BOUNDED record (home, search home, a Go to, the flip's moves, a Go to's second look) is written and
//!   cleared like the others but is only reported at start-up (`motion_intent_bounded_found`) and nothing is sent: what a restart does to a
//!   bounded move is decided by the ADR 0052 addendum, not here. No record and a slewing mount stay "not ours: send nothing".
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::path::Path;

pub(super) const FILE_NAME: &str = "motion-intent.json";

/// What was written: the kind of move, whether it ends by itself, which mount (its `info()`), and when.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Record { pub(super) kind: String, pub(super) bounded: bool, pub(super) mount: Option<String>, pub(super) since_unix: i64 }

impl Record {
    fn to_json(&self) -> Value { json!({ "kind": self.kind, "bounded": self.bounded, "mount": self.mount, "since_unix": self.since_unix }) }
    fn from_json(v: &Value) -> Option<Record> {
        Some(Record { kind: v.get("kind")?.as_str()?.to_string(), bounded: v.get("bounded")?.as_bool()?, mount: v.get("mount").and_then(|m| m.as_str()).map(String::from), since_unix: v.get("since_unix")?.as_i64()? })
    }
}

#[derive(Default)]
struct Shared { landed: AtomicU64, failed: AtomicBool }

enum Msg { Write(u64, Option<Record>), Flush(mpsc::Sender<()>) }

pub(super) struct Intent {
    path: PathBuf,
    tx: Option<mpsc::Sender<Msg>>,
    shared: Arc<Shared>,
    seq: u64,
    /// What is set now (what the engine wrote last).
    pub(super) set: Option<Record>,
    /// The record a previous process left, until a mount takes it over (`recover_intent`).
    pub(super) found: Option<Record>,
    /// The mount's `info()` while one is connected.
    pub(super) mount_info: Option<String>,
    failure_said: bool,
    /// When the set record was begun, and whether the mount was seen slewing since (a bounded record ends when it stops).
    begun: Instant,
    seen_moving: bool,
    /// Test hook: the kinds begun, in order.
    #[cfg(test)]
    pub(super) log: Arc<Mutex<Vec<String>>>,
}

impl Intent {
    pub(super) fn new(state_dir: &Path) -> Intent {
        let path = state_dir.join(FILE_NAME);
        let found = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| Record::from_json(&v));
        Intent {
            path, tx: None, shared: Arc::new(Shared::default()), seq: 0, set: None, found, mount_info: None, failure_said: false, begun: Instant::now(), seen_moving: false,
            #[cfg(test)]
            log: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn send(&mut self, rec: Option<Record>) {
        self.seq += 1;
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Msg>();
            let (path, shared) = (self.path.clone(), self.shared.clone());
            let _ = std::thread::Builder::new().name("motion-intent".into()).spawn(move || {
                while let Ok(m) = rx.recv() {
                    match m {
                        Msg::Write(seq, rec) => {
                            let ok = match &rec {
                                Some(r) => {
                                    let tmp = path.with_extension("tmp");
                                    std::fs::write(&tmp, r.to_json().to_string()).and_then(|_| std::fs::rename(&tmp, &path)).is_ok()
                                }
                                None => matches!(std::fs::remove_file(&path), Ok(()) | Err(_)) && !path.exists(),
                            };
                            if ok { shared.landed.store(seq, Ordering::SeqCst) } else { shared.failed.store(true, Ordering::SeqCst) }
                        }
                        Msg::Flush(ack) => { let _ = ack.send(()); }
                    }
                }
            });
            tx
        });
        let _ = tx.send(Msg::Write(self.seq, rec));
    }

    /// A move of ours is about to start (call BEFORE the command): written off-thread. A pad record is not rewritten while one is set.
    pub(super) fn begin(&mut self, kind: &'static str, bounded: bool) {
        #[cfg(test)]
        self.log.lock().unwrap().push(kind.to_string());
        if self.set.as_ref().is_some_and(|r| r.kind == kind && !bounded) {
            return;
        }
        let rec = Record { kind: kind.into(), bounded, mount: self.mount_info.clone(), since_unix: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) };
        self.set = Some(rec.clone());
        self.begun = Instant::now();
        self.seen_moving = false;
        self.send(Some(rec));
    }

    /// Our stop was sent (or the move was refused): the record goes.
    pub(super) fn end(&mut self) {
        if self.set.take().is_some() {
            self.send(None);
        }
    }

    /// One reading of the mount's slewing flag: a bounded record goes when the mount has finished moving (seen slewing and then not, or never seen
    /// slewing for 3 s: a mount that moved too little or too fast to be seen). A continuous record stays until our stop.
    /// Returns the kind of the record that ended on this reading, if one did.
    pub(super) fn observe_slewing(&mut self, slewing: Option<bool>) -> Option<String> {
        if !self.set.as_ref().is_some_and(|r| r.bounded) { return None }
        match slewing {
            Some(true) => self.seen_moving = true,
            Some(false) if self.seen_moving || self.begun.elapsed() >= Duration::from_secs(3) => {
                let kind = self.set.as_ref().map(|r| r.kind.clone());
                self.end();
                return kind;
            }
            _ => {}
        }
        None
    }

    /// The writer did not land what it was given, or has not yet: the engine does not know whether a record exists on disk.
    pub(super) fn unknown(&self) -> bool { self.shared.failed.load(Ordering::SeqCst) || (self.seq > 0 && self.shared.landed.load(Ordering::SeqCst) < self.seq) }

    /// True once, when a write has failed.
    pub(super) fn failure_to_say(&mut self) -> bool {
        if self.shared.failed.load(Ordering::SeqCst) && !self.failure_said { self.failure_said = true; true } else { false }
    }

    /// The record a previous process left has been dealt with: the file goes (whatever is set now was written after it and is not touched here).
    pub(super) fn send_clear_found(&mut self) {
        if self.set.is_none() { self.send(None); }
    }

    /// Waits for the writer to have everything it was given (shutdown, tests).
    pub(super) fn flush(&mut self) {
        if let Some(tx) = &self.tx {
            let (ack, rx) = mpsc::channel();
            if tx.send(Msg::Flush(ack)).is_ok() { let _ = rx.recv_timeout(Duration::from_secs(2)); }
        }
    }
}

impl Engine {
    /// A mount was taken over: a continuous record a previous process left means that move was ours (the mount is the same one): stop it and
    /// confirm the stop, before anything else is done with the mount. Anything else is left alone.
    pub(super) fn recover_intent(&mut self) {
        let Some(rec) = self.mnt.intent.found.take() else { return };
        let same = rec.mount.is_none() || rec.mount == self.mnt.mount.info();
        if !same {
            self.event("motion_intent_other_mount", json!({ "kind": rec.kind }));
            self.mnt.intent.found = None;
            self.mnt.intent.send_clear_found();
            return;
        }
        if rec.bounded {
            self.event("motion_intent_bounded_found", json!({ "kind": rec.kind, "since_unix": rec.since_unix }));
            // a Go to sets the tracking rate on arrival, and the process that would have done it is gone: the mount keeps the rate it had
            if matches!(rec.kind.as_str(), "goto" | "goto_second_look") {
                self.notice_key("warning", "notice.goto_interrupted_rate_not_set", &[]);
            }
        } else {
            let r = self.send_our_stop();
            self.event("motion_intent_recovered", json!({ "kind": rec.kind, "since_unix": rec.since_unix, "stop_error": r.err() }));
        }
        self.mnt.intent.send_clear_found();
    }

    /// Once per tick: say a failed write, once.
    pub(super) fn check_intent(&mut self) {
        if self.mnt.intent.failure_to_say() {
            log::warn!("the motion-intent record could not be written: a restart now would not know a move of ours is running");
            self.event("motion_intent_write_failed", json!({}));
        }
    }
}
