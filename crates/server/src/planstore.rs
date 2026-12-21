//! The plan store (PR PL2; docs/project/deep-sky/plan-workspace.md, "Where it is stored"): the person's plans, kept on the box.
//!
//! **Where**: `<state folder>/plans/<uuid>.json` (one file a plan) and `<state folder>/plans/active` (one line: the id of the active plan), never on
//! the capture drive. A file name is made by the server from a UUID it parsed; nothing a request says is ever used to open anything, and no request
//! reads a file (the store is held in memory; a GET never touches the disk).
//!
//! **How a file is written**: as `skystore.rs` does: a temporary file, flushed, renamed over the old one, the folder flushed (`write_private`, mode
//! 0600), the file it replaces first copied to `<name>.bak`. A file that cannot be read, understood or made valid at start is looked for as `.bak`;
//! failing that it is MOVED ASIDE (`.damaged-<time>`), reported (`damaged()`, the plans route, the log) and the box starts with the rest. A file of a
//! NEWER `schema_version` is left alone and read-only (never rewritten in the old shape, never started). At most [`MAX_FILE_BYTES`] a file.
//!
//! **Who writes**: every write holds one lock for its whole read-modify-write-and-save, so writes apply in the order they got the lock, and a write that
//! fails to reach the disk leaves the memory as it was. The caller runs it on the blocking pool, never on the engine thread, which the store never
//! touches. At most [`WRITES_PER_SECOND`] writes a second for the box (over it: `429`). A revision a plan; a change sends the revision it read
//! (`If-Match`) and gets `409` with the current plan when it is stale.
//!
//! The server compiles the tree (`plancompile.rs`) at every write and stores both; a client's tree is never read.

use crate::plandoc::{DocError, PlanDoc, PlanError, MAX_FILE_BYTES, MAX_PLANS};
use crate::skystore::{new_uuid, now_utc, parse_uuid, set_aside, tmp_clean};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const WRITES_PER_SECOND: usize = 10;

#[derive(Debug)]
pub enum StoreError {
    /// `400` (or `413` when `too_big`) with a key and parameters.
    Plan(PlanError),
    NotFound,
    NeedsIfMatch,
    Stale,
    Exists,
    /// A run of this plan is active: the run is the only writer (its id). `409`.
    Running(String),
    ReadOnly,
    RateLimited,
    TooBig(&'static str, Vec<(&'static str, String)>),
    Io(String),
}

impl From<PlanError> for StoreError {
    fn from(e: PlanError) -> Self {
        StoreError::Plan(e)
    }
}

type Res<T> = Result<T, StoreError>;

/// A file that was set aside or read from its backup at start.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Damaged {
    pub file: String,
    /// `unreadable` (moved aside), `invalid` (it parsed but is not a valid plan: moved aside), `newer_version` (left alone, read-only), `wrong_id`,
    /// `from_backup` (the `.bak` was read because the file was not).
    pub reason: &'static str,
    pub count: usize,
}

struct Inner {
    plans: BTreeMap<String, PlanDoc>,
    newer: BTreeSet<String>,
    active: Option<String>,
    /// plan id -> id of the active run of it. Set by the run that starts (a later pull request), cleared when it ends; memory only (a restart's prologue sets it again).
    running: BTreeMap<String, String>,
    damaged: Vec<Damaged>,
    writes: VecDeque<Instant>,
}

pub struct PlanStore {
    /// `<state>/plans`; none: kept in memory only (tests, a box with nowhere to write).
    dir: Option<PathBuf>,
    max_writes_per_second: usize,
    inner: Mutex<Inner>,
}

impl Default for PlanStore {
    fn default() -> Self {
        PlanStore::memory()
    }
}

enum Load {
    Ok(Box<PlanDoc>),
    Missing,
    Newer,
    Bad(String),
}

fn read_plan(path: &Path) -> Load {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Load::Missing,
        Err(e) => return Load::Bad(e.to_string()),
    };
    if !meta.is_file() || meta.len() as usize > MAX_FILE_BYTES {
        return Load::Bad("not a plain file or too big".into());
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return Load::Bad(e.to_string()),
    };
    match PlanDoc::parse(&bytes) {
        Ok(mut d) => match valid(&mut d) {
            Ok(()) => Load::Ok(Box::new(d)),
            Err(why) => Load::Bad(why),
        },
        Err(DocError::Newer { .. }) => Load::Newer,
        Err(DocError::Damaged(w)) => Load::Bad(w),
    }
}

/// A plan read from a file is held to the rules of a plan written now (the form is normalized, the tree compiled again from it: the form is the
/// truth, a stored tree that differs is replaced).
fn valid(d: &mut PlanDoc) -> Result<(), String> {
    d.name = crate::plandoc::clean_name(&d.name).map_err(|e| e.key.to_string())?;
    if d.night.as_deref().is_some_and(|n| !crate::plandoc::valid_night(n)) {
        d.night = None;
    }
    d.form.normalize().map_err(|e| format!("{} {:?}", e.key, e.params))?;
    d.recompile();
    Ok(())
}

impl PlanStore {
    pub fn memory() -> PlanStore {
        PlanStore::new(None)
    }

    fn new(dir: Option<PathBuf>) -> PlanStore {
        PlanStore { dir, max_writes_per_second: WRITES_PER_SECOND, inner: Mutex::new(Inner { plans: BTreeMap::new(), newer: BTreeSet::new(), active: None, running: BTreeMap::new(), damaged: vec![], writes: VecDeque::new() }) }
    }

    /// For tests that write more than the limit allows.
    pub fn unlimited(mut self) -> PlanStore {
        self.max_writes_per_second = 0;
        self
    }

    /// Opens the store in `dir` (`<state>/plans`). Never fails: what cannot be read is set aside and reported.
    pub fn open(dir: &Path) -> PlanStore {
        let s = PlanStore::new(Some(dir.to_path_buf()));
        if let Err(e) = std::fs::create_dir_all(dir) {
            log::warn!("plan store: {} cannot be made: {e}", dir.display());
        }
        tmp_clean(dir);
        {
            let mut g = s.inner.lock().unwrap();
            let mut damaged = Vec::new();
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .filter(|n| n.ends_with(".json") && parse_uuid(&n[..n.len() - 5]).is_some_and(|u| u == n[..n.len() - 5]))
                .collect();
            names.sort();
            for n in names.into_iter().take(MAX_PLANS * 2) {
                let id = n[..n.len() - 5].to_string();
                let path = dir.join(&n);
                let bak = PathBuf::from(format!("{}.bak", path.display()));
                let loaded = match read_plan(&path) {
                    Load::Ok(d) => Some(*d),
                    Load::Newer => {
                        damaged.push(Damaged { file: n.clone(), reason: "newer_version", count: 1 });
                        g.newer.insert(id.clone());
                        continue;
                    }
                    Load::Missing => None,
                    Load::Bad(why) => {
                        log::warn!("plan store: {n} cannot be used ({why}): set aside");
                        set_aside(&path);
                        match read_plan(&bak) {
                            Load::Ok(d) => {
                                damaged.push(Damaged { file: n.clone(), reason: "from_backup", count: 1 });
                                Some(*d)
                            }
                            _ => {
                                damaged.push(Damaged { file: n.clone(), reason: if why.contains("error.plan") { "invalid" } else { "unreadable" }, count: 1 });
                                None
                            }
                        }
                    }
                };
                if let Some(d) = loaded {
                    if d.id != id {
                        log::warn!("plan store: {n} holds another plan's id: set aside");
                        set_aside(&path);
                        damaged.push(Damaged { file: n.clone(), reason: "wrong_id", count: 1 });
                    } else if g.plans.len() < MAX_PLANS {
                        g.plans.insert(id, d);
                    }
                }
            }
            // a plan whose main file is gone but whose copy is there comes back from it (the next write makes the file again)
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if let Some(base) = n.strip_suffix(".json.bak") {
                    if parse_uuid(base).is_some_and(|u| u == base) && !g.plans.contains_key(base) && !g.newer.contains(base) && !dir.join(format!("{base}.json")).exists() {
                        if let Load::Ok(d) = read_plan(&e.path()) {
                            if d.id == base && g.plans.len() < MAX_PLANS {
                                damaged.push(Damaged { file: format!("{base}.json"), reason: "from_backup", count: 1 });
                                g.plans.insert(base.to_string(), *d);
                            }
                        }
                    }
                }
            }
            if let Ok(a) = std::fs::read_to_string(dir.join("active")) {
                if let Some(u) = parse_uuid(a.trim()) {
                    if g.plans.contains_key(&u) || g.newer.contains(&u) {
                        g.active = Some(u);
                    }
                }
            }
            g.damaged = damaged;
        }
        s
    }

    pub fn damaged(&self) -> Vec<Damaged> {
        self.lock().damaged.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn allow_write(&self, g: &mut Inner) -> Res<()> {
        if self.max_writes_per_second == 0 {
            return Ok(());
        }
        let now = Instant::now();
        while g.writes.front().is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1)) {
            g.writes.pop_front();
        }
        if g.writes.len() >= self.max_writes_per_second {
            return Err(StoreError::RateLimited);
        }
        g.writes.push_back(now);
        Ok(())
    }

    fn save(&self, rel: &str, bytes: &[u8]) -> Res<()> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(StoreError::TooBig("error.plan.file_too_big", vec![("max", (MAX_FILE_BYTES / 1024 / 1024).to_string())]));
        }
        let Some(dir) = &self.dir else { return Ok(()) };
        let path = dir.join(rel);
        if path.exists() {
            let _ = std::fs::copy(&path, PathBuf::from(format!("{}.bak", path.display())));
        }
        skyctl_access::store::write_private(&path, bytes).map_err(|e| {
            log::warn!("plan store: {rel} not saved: {e}");
            StoreError::Io(e.to_string())
        })
    }

    fn save_plan(&self, d: &PlanDoc) -> Res<()> {
        self.save(&format!("{}.json", d.id), &d.to_vec())
    }

    fn remove(&self, rel: &str) {
        if let Some(dir) = &self.dir {
            let p = dir.join(rel);
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(PathBuf::from(format!("{}.bak", p.display())));
        }
    }

    // ---------------------------------------------------------------- reads (memory only)

    pub fn summaries(&self) -> Vec<Value> {
        let g = self.lock();
        let run = g.running.clone();
        g.plans
            .iter()
            .map(|(id, d)| {
                let mut v = d.summary();
                if let (Some(o), Some(r)) = (v.as_object_mut(), run.get(id)) {
                    o.insert("running_run_id".into(), serde_json::json!(r));
                }
                v
            })
            .chain(g.newer.iter().map(|id| serde_json::json!({ "id": id, "name": null, "rev": null, "read_only": true, "targets": null }))).collect()
    }

    pub fn active(&self) -> Option<String> {
        self.lock().active.clone()
    }

    pub fn get(&self, id: &str) -> Option<PlanDoc> {
        let u = parse_uuid(id)?;
        self.lock().plans.get(&u).cloned()
    }

    /// The id of the active run of this plan, if there is one.
    pub fn running_run(&self, id: &str) -> Option<String> {
        let u = parse_uuid(id)?;
        self.lock().running.get(&u).cloned()
    }

    /// A run of this plan starts: from now the run is the only writer of it (`replace` and `delete` answer `Running`). One run a plan.
    pub fn set_running(&self, uuid: &str, run_id: &str) -> Res<()> {
        let id = parse_uuid(uuid).ok_or(StoreError::NotFound)?;
        let mut g = self.lock();
        if !g.plans.contains_key(&id) {
            return Err(StoreError::NotFound);
        }
        match g.running.get(&id) {
            Some(r) if r != run_id => Err(StoreError::Running(r.clone())),
            _ => {
                g.running.insert(id, run_id.to_string());
                Ok(())
            }
        }
    }

    /// The run ended (or was discarded): the plan can be written again. Only the run that set it clears it.
    pub fn clear_running(&self, uuid: &str, run_id: &str) {
        if let Some(id) = parse_uuid(uuid) {
            let mut g = self.lock();
            if g.running.get(&id).is_some_and(|r| r == run_id) {
                g.running.remove(&id);
            }
        }
    }

    pub fn is_newer(&self, id: &str) -> bool {
        parse_uuid(id).is_some_and(|u| self.lock().newer.contains(&u))
    }

    pub fn len(&self) -> usize {
        self.lock().plans.len()
    }

    // ---------------------------------------------------------------- writes

    /// A new plan. `id` is kept when it is a free uuid (Undo of a delete). The form is normalized here; the tree is compiled here.
    pub fn create(&self, id: Option<&str>, name: &str, night: Option<String>, mut form: crate::plandoc::Form, mut extra: Map<String, Value>) -> Res<PlanDoc> {
        let mut g = self.lock();
        let id = match id {
            Some(i) => parse_uuid(i).ok_or(PlanError { key: "error.plan.bad_id", params: vec![], too_big: false })?,
            None => new_uuid(),
        };
        let name = crate::plandoc::clean_name(name)?;
        if night.as_deref().is_some_and(|n| !crate::plandoc::valid_night(n)) {
            return Err(PlanError { key: "error.plan.bad_night", params: vec![], too_big: false }.into());
        }
        form.normalize()?;
        PlanDoc::strip_reserved(&mut extra);
        self.allow_write(&mut g)?;
        if g.plans.contains_key(&id) || g.newer.contains(&id) {
            return Err(StoreError::Exists);
        }
        if g.plans.len() >= MAX_PLANS {
            return Err(StoreError::TooBig("error.plan.too_many_plans", vec![("max", MAX_PLANS.to_string())]));
        }
        let d = PlanDoc::assemble(id.clone(), name, night, form, extra, &now_utc());
        self.save_plan(&d)?;
        g.plans.insert(id, d.clone());
        Ok(d)
    }

    /// Replaces a plan's name, night, form and the fields it does not know. `If-Match` is the revision read.
    pub fn replace(&self, uuid: &str, name: &str, night: Option<String>, form: crate::plandoc::Form, extra: Map<String, Value>, if_match: Option<u64>) -> Res<PlanDoc> {
        self.replace_as(uuid, None, name, night, form, extra, if_match)
    }

    /// The write of a run of the plan (`POST /api/run/{id}/edit`, a later pull request): the same as `replace`, allowed only to the run that holds the plan.
    pub fn replace_by_run(&self, uuid: &str, run_id: &str, name: &str, night: Option<String>, form: crate::plandoc::Form, extra: Map<String, Value>, if_match: Option<u64>) -> Res<PlanDoc> {
        self.replace_as(uuid, Some(run_id), name, night, form, extra, if_match)
    }

    #[allow(clippy::too_many_arguments)]
    fn replace_as(&self, uuid: &str, by_run: Option<&str>, name: &str, night: Option<String>, mut form: crate::plandoc::Form, mut extra: Map<String, Value>, if_match: Option<u64>) -> Res<PlanDoc> {
        let id = parse_uuid(uuid).ok_or(StoreError::NotFound)?;
        let mut g = self.lock();
        if g.newer.contains(&id) {
            return Err(StoreError::ReadOnly);
        }
        match (g.running.get(&id), by_run) {
            (Some(r), by) if by != Some(r.as_str()) => return Err(StoreError::Running(r.clone())),
            (None, Some(_)) => return Err(StoreError::NotFound),
            _ => {}
        }
        let Some(cur) = g.plans.get(&id).cloned() else { return Err(StoreError::NotFound) };
        let name = crate::plandoc::clean_name(name)?;
        if night.as_deref().is_some_and(|n| !crate::plandoc::valid_night(n)) {
            return Err(PlanError { key: "error.plan.bad_night", params: vec![], too_big: false }.into());
        }
        form.normalize()?;
        let Some(m) = if_match else { return Err(StoreError::NeedsIfMatch) };
        if m != cur.rev {
            return Err(StoreError::Stale);
        }
        PlanDoc::strip_reserved(&mut extra);
        self.allow_write(&mut g)?;
        let mut d = PlanDoc { name, night, form, extra, rev: cur.rev + 1, changed_utc: now_utc(), ..cur };
        d.recompile();
        self.save_plan(&d)?;
        g.plans.insert(id, d.clone());
        Ok(d)
    }

    /// Deletes a plan and returns it (Undo posts it back with its id). The file and its `.bak` go; the active plan, if it was this, becomes none.
    pub fn delete(&self, uuid: &str, if_match: Option<u64>) -> Res<PlanDoc> {
        let id = parse_uuid(uuid).ok_or(StoreError::NotFound)?;
        let mut g = self.lock();
        if g.newer.contains(&id) {
            return Err(StoreError::ReadOnly);
        }
        if let Some(r) = g.running.get(&id) {
            return Err(StoreError::Running(r.clone()));
        }
        let Some(cur) = g.plans.get(&id).cloned() else { return Err(StoreError::NotFound) };
        let Some(m) = if_match else { return Err(StoreError::NeedsIfMatch) };
        if m != cur.rev {
            return Err(StoreError::Stale);
        }
        self.allow_write(&mut g)?;
        self.remove(&format!("{id}.json"));
        if g.active.as_deref() == Some(id.as_str()) {
            self.remove("active");
            g.active = None;
        }
        g.plans.remove(&id);
        Ok(cur)
    }

    /// The plan the Sequence workspace shows and starts; none clears it.
    pub fn set_active(&self, uuid: Option<&str>) -> Res<Option<String>> {
        let mut g = self.lock();
        let id = match uuid {
            Some(u) => {
                let id = parse_uuid(u).ok_or(StoreError::NotFound)?;
                if g.newer.contains(&id) {
                    return Err(StoreError::ReadOnly);
                }
                if !g.plans.contains_key(&id) {
                    return Err(StoreError::NotFound);
                }
                Some(id)
            }
            None => None,
        };
        self.allow_write(&mut g)?;
        match &id {
            Some(i) => self.save("active", format!("{i}\n").as_bytes())?,
            None => self.remove("active"),
        }
        g.active = id.clone();
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plandoc::tests::sample_form;
    use crate::plandoc::Form;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-planstore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn mk(s: &PlanStore, name: &str) -> PlanDoc {
        s.create(None, name, None, sample_form(2), Map::new()).unwrap()
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_plan_is_made_changed_with_its_revision_and_removed() {
        let dir = tmp("crud");
        let pd = dir.join("plans");
        let s = PlanStore::open(&pd);
        let p = mk(&s, "Tonight\u{202e}");
        assert_eq!((p.name.as_str(), p.rev, p.form.targets.len(), p.tree.targets.len()), ("Tonight", 1, 2, 2));
        assert_eq!(std::fs::metadata(pd.join(format!("{}.json", p.id))).unwrap().len() > 100, true);
        // a change needs the revision read
        let mut f = p.form.clone();
        f.targets.remove(0);
        assert!(matches!(s.replace(&p.id, "x", None, f.clone(), Map::new(), None), Err(StoreError::NeedsIfMatch)));
        assert!(matches!(s.replace(&p.id, "x", None, f.clone(), Map::new(), Some(7)), Err(StoreError::Stale)));
        let q = s.replace(&p.id, "Second", Some("2026-12-21".into()), f, Map::new(), Some(1)).unwrap();
        assert_eq!((q.rev, q.tree.targets.len(), q.night.as_deref(), q.created_utc == p.created_utc), (2, 1, Some("2026-12-21"), true));
        assert!(files(&pd).contains(&format!("{}.json.bak", p.id)), "the version before the last write is kept");
        assert!(matches!(s.replace(&p.id, "x", Some("tonight".into()), q.form.clone(), Map::new(), Some(2)), Err(StoreError::Plan(_))));
        // it survives a restart
        let again = PlanStore::open(&pd);
        assert_eq!(again.get(&p.id).unwrap(), q);
        // delete needs the revision, answers the plan and Undo keeps the id
        assert!(matches!(s.delete(&p.id, Some(1)), Err(StoreError::Stale)));
        let gone = s.delete(&p.id, Some(2)).unwrap();
        assert!(s.get(&p.id).is_none() && files(&pd).is_empty(), "{:?}", files(&pd));
        let back = s.create(Some(&gone.id), &gone.name, gone.night.clone(), gone.form.clone(), Map::new()).unwrap();
        assert_eq!(back.id, p.id);
        assert!(matches!(s.create(Some(&gone.id), "twice", None, Form::default(), Map::new()), Err(StoreError::Exists)));
        assert!(matches!(s.create(Some("not-a-uuid"), "x", None, Form::default(), Map::new()), Err(StoreError::Plan(_))));
        assert!(matches!(s.get("../../etc"), None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_active_plan_is_a_file_and_goes_with_its_plan() {
        let dir = tmp("active");
        let pd = dir.join("plans");
        let s = PlanStore::open(&pd);
        let a = mk(&s, "a");
        assert_eq!(s.active(), None);
        assert!(matches!(s.set_active(Some("5b0c1111-2222-4333-8444-555566667777")), Err(StoreError::NotFound)));
        s.set_active(Some(&a.id)).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join("active")).unwrap().trim(), a.id);
        assert_eq!(PlanStore::open(&pd).active(), Some(a.id.clone()));
        s.delete(&a.id, Some(1)).unwrap();
        assert_eq!((s.active(), pd.join("active").exists()), (None, false));
        // an active file that names nothing is ignored
        std::fs::write(pd.join("active"), "5b0c1111-2222-4333-8444-555566667777\n").unwrap();
        assert_eq!(PlanStore::open(&pd).active(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limits_are_413_and_writes_are_429() {
        let s = PlanStore::memory().unlimited();
        for i in 0..MAX_PLANS {
            s.create(None, &format!("p{i}"), None, Form::default(), Map::new()).unwrap();
        }
        match s.create(None, "one more", None, Form::default(), Map::new()) {
            Err(StoreError::TooBig(k, p)) => assert_eq!((k, p[0].1.as_str()), ("error.plan.too_many_plans", "200")),
            other => panic!("{other:?}"),
        }
        let mut f = Form::default();
        f.targets = (0..51).map(|n| f.new_target(crate::plandoc::tests::object(n))).collect();
        let l = PlanStore::memory();
        match l.create(None, "x", None, f, Map::new()) {
            Err(StoreError::Plan(e)) => assert!(e.too_big && e.key == "error.plan.too_many_targets"),
            other => panic!("{other:?}"),
        }
        // the eleventh write inside a second is refused
        let r = PlanStore::memory();
        let n = (0..12).filter(|i| matches!(r.create(None, &format!("w{i}"), None, Form::default(), Map::new()), Err(StoreError::RateLimited))).count();
        assert_eq!(n, 2);
        // a form too big for the file is refused whole
        let mut big = sample_form(1);
        big.extra.insert("pad".into(), Value::String("x".repeat(MAX_FILE_BYTES)));
        assert!(matches!(PlanStore::memory().unlimited().create(None, "big", None, big, Map::new()), Err(StoreError::Plan(_)) | Err(StoreError::TooBig(..))));
    }

    #[test]
    fn a_damaged_file_is_moved_aside_the_backup_is_used_and_the_rest_loads() {
        let dir = tmp("damaged");
        let pd = dir.join("plans");
        let s = PlanStore::open(&pd);
        let good = mk(&s, "good");
        let hurt = mk(&s, "hurt");
        let hurt2 = s.replace(&hurt.id, "hurt v2", None, hurt.form.clone(), Map::new(), Some(1)).unwrap();
        let lost = mk(&s, "lost");
        let broken = mk(&s, "broken");
        drop(s);
        // truncated main file: the .bak (v1) is read and the broken file is kept aside
        std::fs::write(pd.join(format!("{}.json", hurt.id)), b"{ \"schema_version\": 1, \"ki").unwrap();
        // main file gone, copy present
        let bak = pd.join(format!("{}.json.bak", lost.id));
        std::fs::copy(pd.join(format!("{}.json", lost.id)), &bak).unwrap();
        std::fs::remove_file(pd.join(format!("{}.json", lost.id))).unwrap();
        // broken with no backup
        std::fs::write(pd.join(format!("{}.json", broken.id)), b"garbage").unwrap();
        // a stray file whose name is not a uuid, and a leftover temporary file
        std::fs::write(pd.join("notes.json"), b"{}").unwrap();
        std::fs::write(pd.join(format!("{}.json.tmp-abc", good.id)), b"half").unwrap();
        let s = PlanStore::open(&pd);
        assert_eq!(s.get(&good.id).unwrap().name, "good");
        let h = s.get(&hurt.id).unwrap();
        assert_eq!(h.name, "hurt", "the copy before the last write ({} was v2)", hurt2.name);
        assert_eq!(s.get(&lost.id).unwrap().name, "lost");
        assert!(s.get(&broken.id).is_none());
        let d = s.damaged();
        let find = |id: &str| d.iter().find(|x| x.file.starts_with(id)).map(|x| x.reason);
        assert_eq!((find(&hurt.id), find(&lost.id), find(&broken.id)), (Some("from_backup"), Some("from_backup"), Some("unreadable")), "{d:?}");
        let names = files(&pd);
        assert!(names.iter().any(|n| n.starts_with(&format!("{}.json.damaged-", broken.id))), "never deleted: {names:?}");
        assert!(names.iter().any(|n| n.starts_with(&format!("{}.json.damaged-", hurt.id))));
        assert!(!names.iter().any(|n| n.contains(".tmp-")), "{names:?}");
        assert_eq!(s.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plan_that_parses_but_breaks_the_rules_is_set_aside_not_kept() {
        let dir = tmp("invalid");
        let pd = dir.join("plans");
        let s = PlanStore::open(&pd);
        let p = mk(&s, "p");
        drop(s);
        let path = pd.join(format!("{}.json", p.id));
        let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        v["form"]["targets"][0]["blocks"][0]["exposure_s"] = serde_json::json!(99999.0);
        std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        std::fs::remove_file(format!("{}.bak", path.display())).ok();
        let s = PlanStore::open(&pd);
        assert!(s.get(&p.id).is_none());
        assert_eq!(s.damaged()[0].reason, "invalid");
        assert!(files(&pd).iter().any(|n| n.contains(".damaged-")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_newer_plan_is_left_alone_and_read_only_and_unknown_fields_survive() {
        let dir = tmp("newer");
        let pd = dir.join("plans");
        let s = PlanStore::open(&pd);
        let mut extra = Map::new();
        extra.insert("unattended".into(), serde_json::json!({ "choice": "wait" }));
        extra.insert("rev".into(), serde_json::json!(99));
        let a = s.create(None, "keeps", None, sample_form(1), extra).unwrap();
        assert_eq!(a.extra.get("rev"), None, "the server's fields are not the client's");
        drop(s);
        let id = "5b0c1111-2222-4333-8444-555566667777";
        let newer = br#"{"schema_version": 2, "kind": "skyctl.sequence", "id": "5b0c1111-2222-4333-8444-555566667777", "form": "a new shape"}"#;
        std::fs::write(pd.join(format!("{id}.json")), newer).unwrap();
        let s = PlanStore::open(&pd);
        assert_eq!(s.get(id), None);
        assert!(s.is_newer(id));
        assert_eq!(s.get(&a.id).unwrap().extra["unattended"]["choice"], "wait");
        assert!(matches!(s.replace(id, "x", None, Form::default(), Map::new(), Some(1)), Err(StoreError::ReadOnly)));
        assert!(matches!(s.delete(id, Some(1)), Err(StoreError::ReadOnly)));
        assert!(matches!(s.set_active(Some(id)), Err(StoreError::ReadOnly)));
        assert!(matches!(s.create(Some(id), "x", None, Form::default(), Map::new()), Err(StoreError::Exists)));
        assert_eq!(std::fs::read(pd.join(format!("{id}.json"))).unwrap(), newer.to_vec(), "never rewritten in the old shape");
        assert_eq!(s.damaged()[0].reason, "newer_version");
        assert!(s.summaries().iter().any(|v| v["read_only"] == true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_write_leaves_the_memory_as_it_was() {
        let dir = tmp("iofail");
        let pd = dir.join("plans");
        let s = PlanStore::open(&pd);
        let p = mk(&s, "p");
        // the folder goes away (a drive pulled): the write fails and nothing changes in memory
        std::fs::remove_dir_all(&pd).unwrap();
        std::fs::write(&pd, b"a file where the folder was").unwrap();
        let r = s.replace(&p.id, "changed", None, p.form.clone(), Map::new(), Some(1));
        assert!(matches!(r, Err(StoreError::Io(_))), "{r:?}");
        assert_eq!(s.get(&p.id).unwrap().name, "p");
        assert_eq!(s.get(&p.id).unwrap().rev, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
