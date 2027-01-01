//! The sky store (milestone I7 of the sky plan; ADR 0070 T1 to T3, R3, R5 and R7): the person's own objects and observation lists, kept on the box.
//!
//! **Where**: `<state folder>/sky/user-objects.json` (one file for the whole set) and `<state folder>/sky/lists/<uuid>.json` (one per list), never on
//! the capture drive, never in the settings file. A file name is made by the server from a UUID it parsed; no name, path or URL of a request is ever
//! used to open anything, and no request reads a file (the store is held in memory; a GET never touches the disk).
//!
//! **How a file is written**: a temporary file in the same folder, flushed, renamed over the old one, the folder flushed (`skyctl_access::store::write_private`,
//! mode 0600); the file it replaces is first copied to `<name>.bak`. A file that cannot be read or understood at start is looked for as `.bak`; failing
//! that it is MOVED ASIDE (`<name>.damaged-<unix time>`), reported (`damaged()`, the lists route, the log) and the box starts with the rest. A file with a
//! `version` newer than this program knows is left alone and read-only (writes to it are refused), never rewritten in the old shape. At most
//! [`MAX_FILE_BYTES`] a file; entries that fail the rules below are dropped when loading and counted.
//!
//! **Who writes**: every write holds one lock for the whole of its read-modify-write-and-save, so writes are applied in the order they got the lock and a
//! write that fails to reach the disk leaves the memory as it was. The caller runs it on the blocking pool (`spawn_blocking`), never on the engine
//! thread, which the store never touches. Writes are limited to [`WRITES_PER_SECOND`] for the box (over it: `429`).
//!
//! **Revisions**: the user objects have ONE revision for the whole set, a list its own; a change bumps it; a client that changes something sends the
//! revision it read (`If-Match`) and gets `409` with the current document when it is stale (nothing silently loses). A list alone may be saved over with
//! `force`, the "save mine over theirs" of the page.
//!
//! **Text** (ADR 0070 T1): every name and note goes through `skyctl_core::clean_text` before it is stored. **Overrides** (R3): `allow_near_sun`,
//! `allow_below_horizon` and `near_sun_ticket` are never a field of anything stored; a request that carries one has it dropped, and the answer says how
//! many were. No site, time of observation or position of the mount is in either file.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use skyctl_core::text::{clean_text, TextLimit};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const VERSION: u32 = 1;
pub const MAX_OBJECTS: usize = 5000;
pub const MAX_LISTS: usize = 200;
pub const MAX_ITEMS: usize = 5000;
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
/// The body of a request to the store's routes (also the cap the access layer puts on JSON).
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
pub const WRITES_PER_SECOND: usize = 10;
/// A reference (`dso:M 31`, `user:<uuid>`) is at most this long.
const REF: TextLimit = TextLimit { chars: 128, bytes: 512 };

/// The kinds a person's object may be (the words the catalogue uses).
pub const KINDS: [&str; 15] = [
    "galaxy", "galaxy_group", "globular_cluster", "open_cluster", "cluster_nebula", "planetary_nebula", "emission_nebula", "reflection_nebula", "dark_nebula",
    "nebula", "supernova_remnant", "star_group", "nova", "star", "other",
];

/// The fields a request may never store (R3).
const OVERRIDES: [&str; 3] = ["allow_near_sun", "allow_below_horizon", "near_sun_ticket"];

// ------------------------------------------------------------------ what is stored

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UserObject {
    /// `user:<uuid>`.
    pub id: String,
    pub name: String,
    /// J2000, degrees (0 to 360, exclusive) and (-90 to 90).
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub epoch: String,
    pub kind: String,
    pub size_arcmin: Option<f64>,
    pub mag: Option<f64>,
    pub note: String,
    /// `typed` or `import`.
    pub origin: String,
    pub created_utc: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct List {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub rev: u64,
    pub created_utc: String,
    pub changed_utc: String,
    pub items: Vec<Item>,
    /// The index of the item to do next, if any (moves nothing: R5).
    pub next: Option<usize>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct ObjectsFile {
    version: u32,
    rev: u64,
    objects: Vec<UserObject>,
}

// ------------------------------------------------------------------ what a request may say

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct ObjectIn {
    pub id: Option<String>,
    pub name: Option<String>,
    pub ra_deg: Option<f64>,
    pub dec_deg: Option<f64>,
    pub epoch: Option<String>,
    pub kind: Option<String>,
    pub size_arcmin: Option<f64>,
    pub mag: Option<f64>,
    pub note: Option<String>,
    pub origin: Option<String>,
    pub created_utc: Option<String>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct ItemIn {
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    pub note: Option<String>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct ListIn {
    pub id: Option<String>,
    pub name: Option<String>,
    pub items: Option<Vec<ItemIn>>,
    pub next: Option<usize>,
    pub created_utc: Option<String>,
    /// "Save mine over theirs": the revision is not compared.
    pub force: bool,
}


/// What an imported list item points at: a reference that is already checked, or the n-th new object of the same import.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportTarget {
    Ref(String),
    New(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportItem {
    pub target: ImportTarget,
    pub note: String,
}

// ------------------------------------------------------------------ what can go wrong

#[derive(Debug)]
pub enum StoreError {
    /// `400` with a key and its parameters.
    Bad(&'static str, Vec<(&'static str, String)>),
    NotFound,
    /// A change needs the revision that was read (`428`).
    NeedsIfMatch,
    /// The revision is not the current one (`409`, with the current document).
    Stale,
    /// The id is taken (`409`).
    Exists,
    /// A file of a newer version of the program: not written (`409`).
    ReadOnly,
    /// `429`.
    RateLimited,
    /// A count or a file over its cap (`413`).
    TooBig(&'static str, Vec<(&'static str, String)>),
    /// The disk refused (`500`); the memory is unchanged.
    Io(String),
}

type Res<T> = Result<T, StoreError>;

fn bad<T>(key: &'static str) -> Res<T> {
    Err(StoreError::Bad(key, vec![]))
}

/// A file that was set aside or partly read at start.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Damaged {
    /// The file's name (server-made: `user-objects.json` or `<uuid>.json`).
    pub file: String,
    /// `unreadable` (moved aside), `newer_version` (left alone, read-only), `wrong_id`, `entries_dropped` (some entries failed the rules), or
    /// `from_backup` (the `.bak` was read because the file was not).
    pub reason: &'static str,
    pub count: usize,
}

// ------------------------------------------------------------------ the store

struct Inner {
    objects: Vec<UserObject>,
    objects_rev: u64,
    objects_read_only: bool,
    lists: BTreeMap<String, List>,
    /// Lists of a newer version: their ids are taken and they are not written.
    newer_lists: BTreeSet<String>,
    damaged: Vec<Damaged>,
    writes: VecDeque<Instant>,
}

pub struct SkyStore {
    /// `<state>/sky`; none: kept in memory only (tests, a box with nowhere to write).
    dir: Option<PathBuf>,
    max_writes_per_second: usize,
    inner: Mutex<Inner>,
}

pub fn now_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// A canonical (lower case, 8-4-4-4-12) UUID, or none.
pub fn parse_uuid(s: &str) -> Option<String> {
    let l = s.to_ascii_lowercase();
    let b = l.as_bytes();
    if b.len() != 36 {
        return None;
    }
    for (i, c) in b.iter().enumerate() {
        let dash = matches!(i, 8 | 13 | 18 | 23);
        if dash != (*c == b'-') || (!dash && !c.is_ascii_hexdigit()) {
            return None;
        }
    }
    Some(l)
}

pub(crate) fn new_uuid() -> String {
    let mut b = skyctl_access::random_bytes::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// The uuid of `user:<uuid>` or of a bare `<uuid>`.
pub fn user_uuid(id: &str) -> Option<String> {
    parse_uuid(id.strip_prefix("user:").unwrap_or(id))
}

/// How many of the override fields (R3) a request carries, anywhere in it.
pub fn count_overrides(v: &Value) -> usize {
    match v {
        Value::Object(m) => m.iter().map(|(k, v)| usize::from(OVERRIDES.contains(&k.as_str())) + count_overrides(v)).sum(),
        Value::Array(a) => a.iter().map(count_overrides).sum(),
        _ => 0,
    }
}

/// Removes the override fields (R3) from a request, anywhere in it, and says how many there were (a plan's form has them dropped the same way).
pub fn strip_overrides(v: &mut Value) -> usize {
    match v {
        Value::Object(m) => {
            let before = m.len();
            m.retain(|k, _| !OVERRIDES.contains(&k.as_str()));
            (before - m.len()) + m.values_mut().map(strip_overrides).sum::<usize>()
        }
        Value::Array(a) => a.iter_mut().map(strip_overrides).sum(),
        _ => 0,
    }
}

fn rfc3339_or_now(s: &Option<String>) -> String {
    match s {
        Some(s) if chrono::DateTime::parse_from_rfc3339(s).is_ok() => chrono::DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_else(|_| now_utc()),
        _ => now_utc(),
    }
}

pub(crate) fn clean_name(s: &Option<String>) -> Res<String> {
    let c = clean_text(s.as_deref().unwrap_or(""), TextLimit::NAME);
    if c.is_empty() {
        return bad("error.sky.bad_name");
    }
    Ok(c)
}

fn finite_in(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

/// The rules for an object: what is stored is the cleaned, checked copy. `id` is the id it will have.
pub(crate) fn make_object(inp: &ObjectIn, id: String, created: String) -> Res<UserObject> {
    let name = clean_name(&inp.name)?;
    let (Some(ra), Some(dec)) = (inp.ra_deg, inp.dec_deg) else { return bad("error.sky.bad_coords") };
    if !finite_in(ra, 0.0, 360.0) || ra >= 360.0 || !finite_in(dec, -90.0, 90.0) {
        return bad("error.sky.bad_coords");
    }
    if inp.epoch.as_deref().is_some_and(|e| !e.eq_ignore_ascii_case("j2000")) {
        return bad("error.sky.bad_epoch");
    }
    let kind = inp.kind.clone().unwrap_or_else(|| "other".into());
    if !KINDS.contains(&kind.as_str()) {
        return bad("error.sky.bad_object_kind");
    }
    if inp.size_arcmin.is_some_and(|s| !(s.is_finite() && s > 0.0 && s <= 10800.0)) || inp.mag.is_some_and(|m| !finite_in(m, -30.0, 40.0)) {
        return bad("error.sky.bad_number_field");
    }
    let origin = match inp.origin.as_deref() {
        None | Some("typed") => "typed",
        Some("import") => "import",
        Some(_) => return bad("error.sky.bad_origin"),
    };
    Ok(UserObject {
        id,
        name,
        ra_deg: ra,
        dec_deg: dec,
        epoch: "j2000".into(),
        kind,
        size_arcmin: inp.size_arcmin,
        mag: inp.mag,
        note: clean_text(inp.note.as_deref().unwrap_or(""), TextLimit::NOTE),
        origin: origin.into(),
        created_utc: created,
    })
}

/// A reference to an object of the sky: `dso:<designation>`, `star:<number>`, `body:<Name>` or `user:<uuid>`, cleaned and checked by its shape only
/// (whether the object exists is the sky's, and a list may name what a pack does not have yet).
pub(crate) fn make_ref(s: &str) -> Res<String> {
    let c = clean_text(s, REF);
    let Some((scheme, rest)) = c.split_once(':') else { return bad("error.sky.bad_ref") };
    let ok = match scheme {
        "dso" => !rest.trim().is_empty(),
        "star" => !rest.is_empty() && rest.len() <= 9 && rest.bytes().all(|b| b.is_ascii_digit()),
        "body" => skyctl_sky::catalogue::BODIES.contains(&rest),
        "user" => return parse_uuid(rest).map(|u| format!("user:{u}")).ok_or(StoreError::Bad("error.sky.bad_ref", vec![])),
        _ => false,
    };
    if ok { Ok(c) } else { bad("error.sky.bad_ref") }
}

fn make_items(items: &[ItemIn]) -> Res<Vec<Item>> {
    if items.len() > MAX_ITEMS {
        return Err(StoreError::TooBig("error.sky.too_many_items", vec![("max", MAX_ITEMS.to_string())]));
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        let reference = make_ref(i.reference.as_deref().unwrap_or(""))?;
        if !seen.insert(reference.clone()) {
            return bad("error.sky.duplicate_item");
        }
        out.push(Item { reference, note: clean_text(i.note.as_deref().unwrap_or(""), TextLimit::NOTE) });
    }
    Ok(out)
}

pub(crate) fn tmp_clean(dir: &Path) {
    // leftovers of a write that was cut short: `<name>.tmp-<hex>` (never read, never listed)
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().contains(".tmp-") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

enum Load<T> {
    Ok(T),
    Missing,
    Newer,
    Bad(String),
}

fn read_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Load<T> {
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
    let v: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return Load::Bad(json_error(&e)),
    };
    match v.get("version").and_then(|x| x.as_u64()) {
        Some(n) if n as u32 > VERSION => Load::Newer,
        Some(_) => serde_json::from_value(v).map_or_else(|e| Load::Bad(json_error(&e)), Load::Ok),
        None => Load::Bad("no version".into()),
    }
}

/// How many files set aside a folder keeps (the newest); an older one goes when another is set aside.
pub(crate) const MAX_SET_ASIDE: usize = 5;

pub(crate) fn set_aside(path: &Path) {
    let stamp = chrono::Utc::now().timestamp();
    let to = PathBuf::from(format!("{}.damaged-{stamp}", path.display()));
    if std::fs::rename(path, &to).is_err() {
        let _ = std::fs::remove_file(path);
    }
    if let Some(dir) = path.parent() {
        prune_set_aside(dir, MAX_SET_ASIDE);
    }
}

/// Keeps the `keep` newest `<name>.damaged-<unix time>` files of `dir` (by the time in the name, then the name) and removes the others, so a file
/// that breaks again at every start cannot fill the disk. Only plain files of that shape are ever removed.
pub(crate) fn prune_set_aside(dir: &Path, keep: usize) {
    let mut found: Vec<(i64, String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let (_, stamp) = name.rsplit_once(".damaged-")?;
            let t = stamp.parse::<i64>().ok()?;
            Some((t, name, e.path()))
        })
        .collect();
    found.sort();
    let over = found.len().saturating_sub(keep);
    for (_, _, p) in found.into_iter().take(over) {
        let _ = std::fs::remove_file(p);
    }
}

/// Why a file is not JSON of the right shape, for the log: the kind of error and where, never a piece of the file (a name or a note in a
/// person's list is personal data and the log may reach the capture drive or a diagnostics file).
pub(crate) fn json_error(e: &serde_json::Error) -> String {
    let kind = match e.classify() {
        serde_json::error::Category::Io => "cannot be read",
        serde_json::error::Category::Syntax => "not JSON",
        serde_json::error::Category::Data => "wrong shape",
        serde_json::error::Category::Eof => "cut short",
    };
    if e.line() > 0 { format!("{kind} (line {}, column {})", e.line(), e.column()) } else { kind.to_string() }
}

/// Reads `path`, else its `.bak`; a file that is neither is set aside. Returns the value and what to report.
fn load_with_backup<T: for<'de> Deserialize<'de>>(path: &Path, name: &str, damaged: &mut Vec<Damaged>) -> Option<Result<T, ()>> {
    match read_file::<T>(path) {
        Load::Ok(v) => Some(Ok(v)),
        Load::Newer => {
            damaged.push(Damaged { file: name.into(), reason: "newer_version", count: 1 });
            Some(Err(()))
        }
        Load::Missing => {
            // the main file is gone: the copy before the last change may still be there
            let bak = PathBuf::from(format!("{}.bak", path.display()));
            match read_file::<T>(&bak) {
                Load::Ok(v) => {
                    log::warn!("sky store: {name} is missing, its .bak was read");
                    damaged.push(Damaged { file: name.into(), reason: "from_backup", count: 1 });
                    Some(Ok(v))
                }
                _ => None,
            }
        }
        Load::Bad(why) => {
            log::warn!("sky store: {name} cannot be read ({why}): set aside");
            set_aside(path);
            let bak = PathBuf::from(format!("{}.bak", path.display()));
            match read_file::<T>(&bak) {
                Load::Ok(v) => {
                    damaged.push(Damaged { file: name.into(), reason: "from_backup", count: 1 });
                    Some(Ok(v))
                }
                _ => {
                    damaged.push(Damaged { file: name.into(), reason: "unreadable", count: 1 });
                    None
                }
            }
        }
    }
}

impl SkyStore {
    /// A store that is kept in memory only.
    pub fn memory() -> SkyStore {
        SkyStore::new(None)
    }

    fn new(dir: Option<PathBuf>) -> SkyStore {
        SkyStore {
            dir,
            max_writes_per_second: WRITES_PER_SECOND,
            inner: Mutex::new(Inner {
                objects: Vec::new(),
                objects_rev: 0,
                objects_read_only: false,
                lists: BTreeMap::new(),
                newer_lists: BTreeSet::new(),
                damaged: Vec::new(),
                writes: VecDeque::new(),
            }),
        }
    }

    /// For tests that write more than the limit allows.
    pub fn unlimited(mut self) -> SkyStore {
        self.max_writes_per_second = 0;
        self
    }

    /// Opens the store in `dir` (`<state>/sky`), reading what is there. Never fails: a file that cannot be read is set aside and reported.
    pub fn open(dir: &Path) -> SkyStore {
        let s = SkyStore::new(Some(dir.to_path_buf()));
        let lists_dir = dir.join("lists");
        if let Err(e) = std::fs::create_dir_all(&lists_dir) {
            log::warn!("sky store: {} cannot be made: {e}", lists_dir.display());
        }
        tmp_clean(dir);
        tmp_clean(&lists_dir);
        {
            let mut g = s.inner.lock().unwrap();
            let mut damaged = Vec::new();
            match load_with_backup::<ObjectsFile>(&dir.join("user-objects.json"), "user-objects.json", &mut damaged) {
                Some(Ok(f)) => {
                    let (objs, dropped) = sanitize_objects(f.objects);
                    if dropped > 0 {
                        damaged.push(Damaged { file: "user-objects.json".into(), reason: "entries_dropped", count: dropped });
                    }
                    g.objects = objs;
                    g.objects_rev = f.rev;
                }
                Some(Err(())) => g.objects_read_only = true,
                None => {}
            }
            let mut names: Vec<String> = std::fs::read_dir(&lists_dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .filter(|n| n.ends_with(".json") && parse_uuid(&n[..n.len() - 5]).is_some_and(|u| u == n[..n.len() - 5]))
                .collect();
            names.sort();
            for n in names.into_iter().take(MAX_LISTS * 2) {
                let id = n[..n.len() - 5].to_string();
                match load_with_backup::<List>(&lists_dir.join(&n), &n, &mut damaged) {
                    Some(Ok(mut l)) if l.id == id => {
                        let (items, dropped) = sanitize_items(&l.items);
                        if dropped > 0 {
                            damaged.push(Damaged { file: n.clone(), reason: "entries_dropped", count: dropped });
                        }
                        l.name = clean_text(&l.name, TextLimit::NAME);
                        if l.name.is_empty() {
                            l.name = "?".into();
                        }
                        l.items = items;
                        l.next = l.next.filter(|&i| i < l.items.len());
                        if g.lists.len() < MAX_LISTS {
                            g.lists.insert(id, l);
                        }
                    }
                    Some(Ok(_)) => {
                        log::warn!("sky store: {n} holds another list's id: set aside");
                        set_aside(&lists_dir.join(&n));
                        damaged.push(Damaged { file: n.clone(), reason: "wrong_id", count: 1 });
                    }
                    Some(Err(())) => {
                        g.newer_lists.insert(id);
                    }
                    None => {}
                }
            }
            g.damaged = damaged;
        }
        s
    }

    /// What was wrong at start (empty on a healthy box).
    pub fn damaged(&self) -> Vec<Damaged> {
        self.inner.lock().unwrap().damaged.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // a panic while a write held the lock leaves the memory as it was before that write (it writes the disk first): go on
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
            return Err(StoreError::TooBig("error.sky.file_too_big", vec![("max", (MAX_FILE_BYTES / 1024 / 1024).to_string())]));
        }
        let Some(dir) = &self.dir else { return Ok(()) };
        let path = dir.join(rel);
        if path.exists() {
            let _ = std::fs::copy(&path, PathBuf::from(format!("{}.bak", path.display())));
        }
        skyctl_access::store::write_private(&path, bytes).map_err(|e| {
            log::warn!("sky store: {rel} not saved: {e}");
            StoreError::Io(e.to_string())
        })
    }

    fn remove(&self, rel: &str) {
        if let Some(dir) = &self.dir {
            let p = dir.join(rel);
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(PathBuf::from(format!("{}.bak", p.display())));
        }
    }

    // ---------------------------------------------------------------- user objects

    pub fn objects_rev(&self) -> u64 {
        self.lock().objects_rev
    }

    /// The whole set and its revision.
    pub fn objects(&self) -> (u64, Vec<UserObject>) {
        let g = self.lock();
        (g.objects_rev, g.objects.clone())
    }

    /// One object by `user:<uuid>` (or the bare uuid). Memory only: no disk, no path.
    pub fn user_object(&self, id: &str) -> Option<UserObject> {
        let u = format!("user:{}", user_uuid(id)?);
        self.lock().objects.iter().find(|o| o.id == u).cloned()
    }

    fn save_objects(&self, g: &Inner, objects: &[UserObject], rev: u64) -> Res<()> {
        let _ = g;
        let f = ObjectsFile { version: VERSION, rev, objects: objects.to_vec() };
        let bytes = serde_json::to_vec_pretty(&f).map_err(|e| StoreError::Io(e.to_string()))?;
        self.save("user-objects.json", &bytes)
    }

    fn check_objects_write(&self, g: &mut Inner, if_match: Option<u64>) -> Res<()> {
        if g.objects_read_only {
            return Err(StoreError::ReadOnly);
        }
        let Some(m) = if_match else { return Err(StoreError::NeedsIfMatch) };
        if m != g.objects_rev {
            return Err(StoreError::Stale);
        }
        self.allow_write(g)
    }

    /// Adds an object. `id` in the request is kept when it is a free `user:<uuid>` (the page's Undo posts a deleted object back with its id).
    pub fn create_object(&self, inp: &ObjectIn, if_match: Option<u64>) -> Res<(UserObject, u64)> {
        let mut g = self.lock();
        // the cheap refusals come before the revision, so a bad request is told what is wrong with it
        let id = match &inp.id {
            Some(i) => format!("user:{}", user_uuid(i).ok_or(StoreError::Bad("error.sky.bad_id_field", vec![]))?),
            None => format!("user:{}", new_uuid()),
        };
        let obj = make_object(inp, id, rfc3339_or_now(&inp.created_utc))?;
        self.check_objects_write(&mut g, if_match)?;
        if g.objects.iter().any(|o| o.id == obj.id) {
            return Err(StoreError::Exists);
        }
        if g.objects.len() >= MAX_OBJECTS {
            return Err(StoreError::TooBig("error.sky.too_many_objects", vec![("max", MAX_OBJECTS.to_string())]));
        }
        let mut next = g.objects.clone();
        next.push(obj.clone());
        let rev = g.objects_rev + 1;
        self.save_objects(&g, &next, rev)?;
        g.objects = next;
        g.objects_rev = rev;
        Ok((obj, rev))
    }

    /// The copy of an object of another computer's person (Manage, issue 1368): made like an import (the text cleaned, the same limits as an object made
    /// here), with no revision to read, because it is safe to ask twice. The object's own `id` is kept when it is free; when this computer already has
    /// that id AT THE SAME PLACE it is the same object and nothing is written (`false`); at another place it is a different object and gets a new id.
    pub fn copy_object(&self, inp: &ObjectIn) -> Res<(UserObject, u64, bool)> {
        let mut g = self.lock();
        let wanted = match &inp.id {
            Some(i) => Some(format!("user:{}", user_uuid(i).ok_or(StoreError::Bad("error.sky.bad_id_field", vec![]))?)),
            None => None,
        };
        let mut inp = inp.clone();
        inp.origin = Some("import".into());
        let probe = make_object(&inp, "user:probe".into(), now_utc())?;
        if g.objects_read_only {
            return Err(StoreError::ReadOnly);
        }
        let mut id = wanted.clone().unwrap_or_else(|| format!("user:{}", new_uuid()));
        if let Some(have) = g.objects.iter().find(|o| o.id == id) {
            if (have.ra_deg - probe.ra_deg).abs() < 1e-6 && (have.dec_deg - probe.dec_deg).abs() < 1e-6 {
                return Ok((have.clone(), g.objects_rev, false));
            }
            id = format!("user:{}", new_uuid());
        }
        let obj = UserObject { id, ..probe };
        if g.objects.len() >= MAX_OBJECTS {
            return Err(StoreError::TooBig("error.sky.too_many_objects", vec![("max", MAX_OBJECTS.to_string())]));
        }
        self.allow_write(&mut g)?;
        let mut next = g.objects.clone();
        next.push(obj.clone());
        let rev = g.objects_rev + 1;
        self.save_objects(&g, &next, rev)?;
        g.objects = next;
        g.objects_rev = rev;
        Ok((obj, rev, true))
    }

    /// Adds many at once (the import, I8): all or none, one revision.
    pub fn create_objects(&self, inps: &[ObjectIn], if_match: Option<u64>) -> Res<(Vec<UserObject>, u64)> {
        let mut g = self.lock();
        let mut made = Vec::with_capacity(inps.len());
        for i in inps {
            made.push(make_object(i, format!("user:{}", new_uuid()), now_utc())?);
        }
        self.check_objects_write(&mut g, if_match)?;
        if g.objects.len() + made.len() > MAX_OBJECTS {
            return Err(StoreError::TooBig("error.sky.too_many_objects", vec![("max", MAX_OBJECTS.to_string())]));
        }
        let mut next = g.objects.clone();
        next.extend(made.iter().cloned());
        let rev = g.objects_rev + 1;
        self.save_objects(&g, &next, rev)?;
        g.objects = next;
        g.objects_rev = rev;
        Ok((made, rev))
    }

    pub fn update_object(&self, uuid: &str, inp: &ObjectIn, if_match: Option<u64>) -> Res<(UserObject, u64)> {
        let id = format!("user:{}", user_uuid(uuid).ok_or(StoreError::NotFound)?);
        let mut g = self.lock();
        if inp.id.as_deref().is_some_and(|i| user_uuid(i).map(|u| format!("user:{u}")).as_deref() != Some(id.as_str())) {
            return bad("error.sky.id_differs");
        }
        let Some(pos) = g.objects.iter().position(|o| o.id == id) else { return Err(StoreError::NotFound) };
        let created = g.objects[pos].created_utc.clone();
        let obj = make_object(inp, id, created)?;
        self.check_objects_write(&mut g, if_match)?;
        let mut next = g.objects.clone();
        next[pos] = obj.clone();
        let rev = g.objects_rev + 1;
        self.save_objects(&g, &next, rev)?;
        g.objects = next;
        g.objects_rev = rev;
        Ok((obj, rev))
    }

    /// Removes an object and returns it (the page's Undo posts it back). A list that names it keeps the reference.
    pub fn delete_object(&self, uuid: &str, if_match: Option<u64>) -> Res<(UserObject, u64)> {
        let id = format!("user:{}", user_uuid(uuid).ok_or(StoreError::NotFound)?);
        let mut g = self.lock();
        let Some(pos) = g.objects.iter().position(|o| o.id == id) else { return Err(StoreError::NotFound) };
        self.check_objects_write(&mut g, if_match)?;
        let mut next = g.objects.clone();
        let gone = next.remove(pos);
        let rev = g.objects_rev + 1;
        self.save_objects(&g, &next, rev)?;
        g.objects = next;
        g.objects_rev = rev;
        Ok((gone, rev))
    }

    // ---------------------------------------------------------------- lists

    /// A summary of every list: id, name, revision, number of items, `next`, when it changed.
    pub fn lists(&self) -> Vec<Value> {
        self.lock()
            .lists
            .values()
            .map(|l| json!({ "id": l.id, "name": l.name, "rev": l.rev, "count": l.items.len(), "next": l.next, "created_utc": l.created_utc, "changed_utc": l.changed_utc }))
            .collect()
    }

    /// The revision of a list without copying it (the sky's cache keys on it).
    pub fn list_rev(&self, uuid: &str) -> Option<u64> {
        let u = parse_uuid(uuid)?;
        self.lock().lists.get(&u).map(|l| l.rev)
    }

    pub fn list(&self, uuid: &str) -> Option<List> {
        let u = parse_uuid(uuid)?;
        self.lock().lists.get(&u).cloned()
    }

    fn save_list(&self, l: &List) -> Res<()> {
        let bytes = serde_json::to_vec_pretty(l).map_err(|e| StoreError::Io(e.to_string()))?;
        self.save(&format!("lists/{}.json", l.id), &bytes)
    }

    fn list_fields(inp: &ListIn) -> Res<(String, Vec<Item>, Option<usize>)> {
        let name = clean_name(&inp.name)?;
        let items = make_items(inp.items.as_deref().unwrap_or(&[]))?;
        if inp.next.is_some_and(|n| n >= items.len()) {
            return bad("error.sky.bad_next");
        }
        Ok((name, items, inp.next))
    }

    /// A new list. `id` in the request is kept when it is a free uuid (Undo).
    pub fn create_list(&self, inp: &ListIn) -> Res<List> {
        let mut g = self.lock();
        let id = match &inp.id {
            Some(i) => parse_uuid(i).ok_or(StoreError::Bad("error.sky.bad_id_field", vec![]))?,
            None => new_uuid(),
        };
        let (name, items, next) = Self::list_fields(inp)?;
        self.allow_write(&mut g)?;
        if g.lists.contains_key(&id) || g.newer_lists.contains(&id) {
            return Err(StoreError::Exists);
        }
        if g.lists.len() >= MAX_LISTS {
            return Err(StoreError::TooBig("error.sky.too_many_lists", vec![("max", MAX_LISTS.to_string())]));
        }
        let now = now_utc();
        let l = List { version: VERSION, id: id.clone(), name, rev: 1, created_utc: rfc3339_or_now(&inp.created_utc), changed_utc: now, items, next };
        self.save_list(&l)?;
        g.lists.insert(id, l.clone());
        Ok(l)
    }


    /// An import (I8): a NEW list and the new objects its items need, saved together (all or none; the objects' revision goes up by one when there are
    /// any). Never overwrites a list or an object: every id here is made now. One write for the rate limit.
    pub fn import_list(&self, name: &str, objects: &[ObjectIn], items: &[ImportItem]) -> Res<(List, Vec<UserObject>)> {
        let mut g = self.lock();
        let name = clean_name(&Some(name.to_string()))?;
        if items.len() > MAX_ITEMS {
            return Err(StoreError::TooBig("error.sky.too_many_items", vec![("max", MAX_ITEMS.to_string())]));
        }
        let mut made = Vec::with_capacity(objects.len());
        for i in objects {
            made.push(make_object(i, format!("user:{}", new_uuid()), now_utc())?);
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::with_capacity(items.len());
        for it in items {
            let reference = match &it.target {
                ImportTarget::Ref(r) => make_ref(r)?,
                ImportTarget::New(n) => made.get(*n).map(|o| o.id.clone()).ok_or(StoreError::Bad("error.sky.bad_ref", vec![]))?,
            };
            if !seen.insert(reference.clone()) {
                return bad("error.sky.duplicate_item");
            }
            out.push(Item { reference, note: clean_text(&it.note, TextLimit::NOTE) });
        }
        if !made.is_empty() && g.objects_read_only {
            return Err(StoreError::ReadOnly);
        }
        self.allow_write(&mut g)?;
        if g.lists.len() >= MAX_LISTS {
            return Err(StoreError::TooBig("error.sky.too_many_lists", vec![("max", MAX_LISTS.to_string())]));
        }
        if g.objects.len() + made.len() > MAX_OBJECTS {
            return Err(StoreError::TooBig("error.sky.too_many_objects", vec![("max", MAX_OBJECTS.to_string())]));
        }
        let id = new_uuid();
        let now = now_utc();
        let l = List { version: VERSION, id: id.clone(), name, rev: 1, created_utc: now.clone(), changed_utc: now, items: out, next: None };
        let old = (g.objects.clone(), g.objects_rev);
        let mut next_objects = old.0.clone();
        next_objects.extend(made.iter().cloned());
        let rev = old.1 + 1;
        if !made.is_empty() {
            self.save_objects(&g, &next_objects, rev)?;
        }
        if let Err(e) = self.save_list(&l) {
            if !made.is_empty() {
                let _ = self.save_objects(&g, &old.0, old.1);
            }
            return Err(e);
        }
        if !made.is_empty() {
            g.objects = next_objects;
            g.objects_rev = rev;
        }
        g.lists.insert(id, l.clone());
        Ok((l, made))
    }

    /// Replaces a whole list. `If-Match` is the revision read; `inp.force` saves over a newer one.
    pub fn update_list(&self, uuid: &str, inp: &ListIn, if_match: Option<u64>) -> Res<List> {
        let id = parse_uuid(uuid).ok_or(StoreError::NotFound)?;
        let mut g = self.lock();
        if g.newer_lists.contains(&id) {
            return Err(StoreError::ReadOnly);
        }
        let Some(cur) = g.lists.get(&id).cloned() else { return Err(StoreError::NotFound) };
        if inp.id.as_deref().is_some_and(|i| parse_uuid(i).as_deref() != Some(id.as_str())) {
            return bad("error.sky.id_differs");
        }
        let (name, items, next) = Self::list_fields(inp)?;
        if !inp.force {
            let Some(m) = if_match else { return Err(StoreError::NeedsIfMatch) };
            if m != cur.rev {
                return Err(StoreError::Stale);
            }
        }
        self.allow_write(&mut g)?;
        let l = List { version: VERSION, id: id.clone(), name, rev: cur.rev + 1, created_utc: cur.created_utc, changed_utc: now_utc(), items, next };
        self.save_list(&l)?;
        g.lists.insert(id, l.clone());
        Ok(l)
    }

    /// Deletes a list and returns it (Undo posts it back with its id). The file and its `.bak` are removed.
    pub fn delete_list(&self, uuid: &str, if_match: Option<u64>) -> Res<List> {
        let id = parse_uuid(uuid).ok_or(StoreError::NotFound)?;
        let mut g = self.lock();
        if g.newer_lists.contains(&id) {
            return Err(StoreError::ReadOnly);
        }
        let Some(cur) = g.lists.get(&id).cloned() else { return Err(StoreError::NotFound) };
        let Some(m) = if_match else { return Err(StoreError::NeedsIfMatch) };
        if m != cur.rev {
            return Err(StoreError::Stale);
        }
        self.allow_write(&mut g)?;
        self.remove(&format!("lists/{id}.json"));
        g.lists.remove(&id);
        Ok(cur)
    }
}

fn sanitize_objects(objs: Vec<UserObject>) -> (Vec<UserObject>, usize) {
    let mut out: Vec<UserObject> = Vec::new();
    let mut dropped = 0;
    for o in objs {
        let inp = ObjectIn {
            id: None,
            name: Some(o.name.clone()),
            ra_deg: Some(o.ra_deg),
            dec_deg: Some(o.dec_deg),
            epoch: Some(o.epoch.clone()),
            kind: Some(o.kind.clone()),
            size_arcmin: o.size_arcmin,
            mag: o.mag,
            note: Some(o.note.clone()),
            origin: Some(o.origin.clone()),
            created_utc: None,
        };
        let id_ok = user_uuid(&o.id).map(|u| format!("user:{u}"));
        match (id_ok, make_object(&inp, o.id.clone(), o.created_utc.clone())) {
            (Some(id), Ok(mut fixed)) if !out.iter().any(|x| x.id == id) && out.len() < MAX_OBJECTS => {
                fixed.id = id;
                out.push(fixed);
            }
            _ => dropped += 1,
        }
    }
    (out, dropped)
}

fn sanitize_items(items: &[Item]) -> (Vec<Item>, usize) {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut dropped = 0;
    for i in items {
        match make_ref(&i.reference) {
            Ok(r) if seen.insert(r.clone()) && out.len() < MAX_ITEMS => out.push(Item { reference: r, note: clean_text(&i.note, TextLimit::NOTE) }),
            _ => dropped += 1,
        }
    }
    (out, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-skystore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn obj(name: &str) -> ObjectIn {
        ObjectIn { name: Some(name.into()), ra_deg: Some(49.5), dec_deg: Some(18.0), ..Default::default() }
    }

    fn list(name: &str, refs: &[&str]) -> ListIn {
        ListIn { name: Some(name.into()), items: Some(refs.iter().map(|r| ItemIn { reference: Some((*r).into()), note: None }).collect()), ..Default::default() }
    }

    #[test]
    fn uuids_are_canonical_and_made_by_the_server() {
        let u = new_uuid();
        assert_eq!(parse_uuid(&u).as_deref(), Some(u.as_str()));
        assert_eq!(parse_uuid(&u.to_uppercase()).as_deref(), Some(u.as_str()));
        for s in ["", "../etc/passwd", "5b0c1111-2222-4333-8444-55556666777", "5b0c1111-2222-4333-8444-5555666677777", "5b0c11112222-4333-8444-5555-66667777-", "zzzzzzzz-2222-4333-8444-555566667777", "5b0c1111-2222-4333-8444-555566667777/.."] {
            assert!(parse_uuid(s).is_none(), "{s}");
        }
        assert_ne!(new_uuid(), new_uuid());
    }

    #[test]
    fn an_object_is_cleaned_checked_and_kept_across_a_restart() {
        let d = tmp("objects");
        let s = SkyStore::open(&d).unlimited();
        let mut inp = obj("SN\u{202e} field\u{7}  one");
        inp.note = Some("<script>alert(1)</script>\n=cmd()".into());
        inp.kind = Some("galaxy".into());
        let (o, rev) = s.create_object(&inp, Some(0)).unwrap();
        assert_eq!((o.name.as_str(), rev, o.epoch.as_str()), ("SN field one", 1, "j2000"));
        assert!(o.id.starts_with("user:") && parse_uuid(&o.id[5..]).is_some());
        // markup is only text here: it is stored as text, never interpreted
        assert!(o.note.contains("<script>") && !o.note.contains('\n'));
        let again = SkyStore::open(&d);
        assert_eq!(again.objects(), (1, vec![o.clone()]));
        assert_eq!(again.user_object(&o.id), Some(o.clone()));
        assert_eq!(again.user_object(&o.id[5..]), Some(o));
        assert!(again.damaged().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hostile_input_is_refused_with_a_key_and_stores_nothing() {
        let s = SkyStore::memory().unlimited();
        let key = |r: Res<(UserObject, u64)>| match r {
            Err(StoreError::Bad(k, _)) => k,
            other => panic!("{other:?}"),
        };
        let mut i = obj("x");
        i.ra_deg = Some(f64::NAN);
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_coords");
        for (ra, dec) in [(360.0, 0.0), (-0.1, 0.0), (10.0, 90.1), (10.0, f64::INFINITY), (f64::NEG_INFINITY, 0.0)] {
            let mut i = obj("x");
            i.ra_deg = Some(ra);
            i.dec_deg = Some(dec);
            assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_coords", "{ra} {dec}");
        }
        let mut i = obj("   \u{200b}\u{7}  ");
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_name");
        i = obj("x");
        i.epoch = Some("jnow".into());
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_epoch");
        i = obj("x");
        i.kind = Some("../../etc".into());
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_object_kind");
        i = obj("x");
        i.mag = Some(1e9);
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_number_field");
        i = obj("x");
        i.origin = Some("evil".into());
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_origin");
        i = obj("x");
        i.id = Some("user:../../x".into());
        assert_eq!(key(s.create_object(&i, Some(0))), "error.sky.bad_id_field");
        // a name is cut to 120 characters, a note to 500
        let mut i = obj(&"é".repeat(1000));
        i.note = Some("n".repeat(100_000));
        let (o, _) = s.create_object(&i, Some(0)).unwrap();
        assert_eq!((o.name.chars().count(), o.note.chars().count()), (120, 500));
        assert_eq!(s.objects().1.len(), 1);
    }

    #[test]
    fn a_stale_revision_is_refused_and_a_missing_one_is_asked_for() {
        let s = SkyStore::memory().unlimited();
        assert!(matches!(s.create_object(&obj("a"), None), Err(StoreError::NeedsIfMatch)));
        let (a, r1) = s.create_object(&obj("a"), Some(0)).unwrap();
        assert!(matches!(s.create_object(&obj("b"), Some(0)), Err(StoreError::Stale)));
        let (_, r2) = s.update_object(&a.id, &obj("a2"), Some(r1)).unwrap();
        assert_eq!(r2, 2);
        assert!(matches!(s.update_object(&a.id, &obj("a3"), Some(r1)), Err(StoreError::Stale)));
        assert!(matches!(s.delete_object(&a.id, Some(r1)), Err(StoreError::Stale)));
        assert!(matches!(s.delete_object(&a.id, None), Err(StoreError::NeedsIfMatch)));
        let (gone, r3) = s.delete_object(&a.id, Some(r2)).unwrap();
        assert_eq!((gone.name.as_str(), r3, s.objects().1.len()), ("a2", 3, 0));
        // Undo: the deleted object posted back keeps its id; a taken id is refused
        let mut back = obj("a2");
        back.id = Some(gone.id.clone());
        let (again, _) = s.create_object(&back, Some(r3)).unwrap();
        assert_eq!(again.id, gone.id);
        assert!(matches!(s.create_object(&back, Some(r3 + 1)), Err(StoreError::Exists)));
        assert!(matches!(s.update_object("not-a-uuid", &obj("x"), Some(0)), Err(StoreError::NotFound)));
    }

    #[test]
    fn the_caps_are_held() {
        let s = SkyStore::memory().unlimited();
        let many: Vec<ObjectIn> = (0..MAX_OBJECTS).map(|i| obj(&format!("o{i}"))).collect();
        let (_, rev) = s.create_objects(&many, Some(0)).unwrap();
        assert!(matches!(s.create_object(&obj("one too many"), Some(rev)), Err(StoreError::TooBig("error.sky.too_many_objects", _))));
        assert_eq!(s.objects().1.len(), MAX_OBJECTS);
        for i in 0..MAX_LISTS {
            s.create_list(&list(&format!("l{i}"), &[])).unwrap();
        }
        assert!(matches!(s.create_list(&list("one too many", &[])), Err(StoreError::TooBig("error.sky.too_many_lists", _))));
        let l = s.create_list(&list("x", &[])).err();
        assert!(l.is_some());
        let s2 = SkyStore::memory().unlimited();
        let l = s2.create_list(&list("items", &[])).unwrap();
        let refs: Vec<String> = (0..MAX_ITEMS + 1).map(|i| format!("star:{}", i + 1)).collect();
        let r: Vec<&str> = refs.iter().map(|s| s.as_str()).collect();
        assert!(matches!(s2.update_list(&l.id, &list("items", &r), Some(1)), Err(StoreError::TooBig("error.sky.too_many_items", _))));
        let ok = s2.update_list(&l.id, &list("items", &r[..MAX_ITEMS]), Some(1)).unwrap();
        assert_eq!(ok.items.len(), MAX_ITEMS);
    }

    #[test]
    fn a_file_over_two_mebibytes_is_not_written() {
        let s = SkyStore::open(&tmp("big")).unlimited();
        let l = s.create_list(&list("big", &[])).unwrap();
        // 5000 items of 500-character notes: 2.5 MB
        let items: Vec<ItemIn> = (0..MAX_ITEMS).map(|i| ItemIn { reference: Some(format!("star:{}", i + 1)), note: Some("n".repeat(500)) }).collect();
        let inp = ListIn { name: Some("big".into()), items: Some(items), ..Default::default() };
        assert!(matches!(s.update_list(&l.id, &inp, Some(1)), Err(StoreError::TooBig("error.sky.file_too_big", _))));
        assert_eq!(s.list(&l.id).unwrap().rev, 1, "the memory is as it was");
    }

    #[test]
    fn a_list_keeps_its_order_notes_and_duplicates_are_refused() {
        let d = tmp("lists");
        let s = SkyStore::open(&d).unlimited();
        let u = format!("user:{}", new_uuid());
        let mut inp = list("Autumn", &["dso:M 31", "body:Moon", &u, "star:32349"]);
        inp.items.as_mut().unwrap()[1].note = Some("after midnight".into());
        inp.next = Some(1);
        let l = s.create_list(&inp).unwrap();
        assert_eq!((l.rev, l.next), (1, Some(1)));
        let again = SkyStore::open(&d);
        let r = again.list(&l.id).unwrap();
        assert_eq!(r.items.iter().map(|i| i.reference.as_str()).collect::<Vec<_>>(), ["dso:M 31", "body:Moon", u.as_str(), "star:32349"]);
        assert_eq!(r.items[1].note, "after midnight");
        for refs in [&["dso:M 31", "dso:M 31"][..], &["xyz:1"], &["dso:"], &["body:Pluto"], &["star:abc"], &["user:../x"], &["noscheme"]] {
            assert!(matches!(s.create_list(&list("x", refs)), Err(StoreError::Bad(..))), "{refs:?}");
        }
        let mut bad_next = list("x", &["dso:M 1"]);
        bad_next.next = Some(1);
        assert!(matches!(s.create_list(&bad_next), Err(StoreError::Bad("error.sky.bad_next", _))));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn two_writers_with_one_revision_get_one_winner() {
        let s = std::sync::Arc::new(SkyStore::memory().unlimited());
        let l = s.create_list(&list("race", &["dso:M 1"])).unwrap();
        let mut hs = Vec::new();
        for i in 0..8 {
            let s = s.clone();
            let id = l.id.clone();
            hs.push(std::thread::spawn(move || s.update_list(&id, &list(&format!("w{i}"), &["dso:M 1"]), Some(1))));
        }
        let results: Vec<Res<List>> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(results.iter().filter(|r| matches!(r, Err(StoreError::Stale))).count(), 7);
        assert_eq!(s.list(&l.id).unwrap().rev, 2);
        // force saves over a newer revision
        let mut f = list("mine", &["dso:M 1"]);
        f.force = true;
        assert_eq!(s.update_list(&l.id, &f, None).unwrap().rev, 3);
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_reported_and_the_rest_starts() {
        let d = tmp("damaged");
        let s = SkyStore::open(&d).unlimited();
        let good = s.create_list(&list("good", &["dso:M 1"])).unwrap();
        let broken = s.create_list(&list("broken", &["dso:M 2"])).unwrap();
        s.create_object(&obj("o"), Some(0)).unwrap();
        drop(s);
        let lists = d.join("lists");
        // the broken list has no .bak (it was written once): set aside; the objects file is cut in half and its .bak is not there yet either
        std::fs::write(lists.join(format!("{}.json", broken.id)), b"{ \"version\": 1, \"id\": ").unwrap();
        std::fs::write(d.join("user-objects.json"), b"\x00\x01garbage").unwrap();
        // a file that is not a uuid's, and a leftover temporary file, are never read
        std::fs::write(lists.join("..json"), b"x").unwrap();
        std::fs::write(lists.join("abc.tmp-1234"), b"x").unwrap();
        let s = SkyStore::open(&d);
        assert!(s.list(&good.id).is_some() && s.list(&broken.id).is_none());
        assert!(s.objects().1.is_empty());
        let dm = s.damaged();
        assert_eq!(dm.len(), 2, "{dm:?}");
        assert!(dm.iter().all(|x| x.reason == "unreadable"));
        let names: Vec<String> = std::fs::read_dir(&lists).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(names.iter().any(|n| n.starts_with(&broken.id) && n.contains(".damaged-")), "{names:?}");
        assert!(!names.iter().any(|n| n.contains(".tmp-")));
        // and the box goes on: a new object is saved
        assert!(s.create_object(&obj("again"), Some(0)).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_file_with_a_backup_is_read_from_the_backup() {
        let d = tmp("bak");
        let s = SkyStore::open(&d).unlimited();
        let (_, r) = s.create_object(&obj("one"), Some(0)).unwrap();
        s.create_object(&obj("two"), Some(r)).unwrap();
        drop(s);
        // the second save copied the first state to .bak; the main file is now cut
        std::fs::write(d.join("user-objects.json"), b"{ \"version\": 1, \"rev\"").unwrap();
        let s = SkyStore::open(&d);
        assert_eq!(s.objects().1.len(), 1);
        assert_eq!(s.damaged()[0].reason, "from_backup");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_truncated_list_file_is_quarantined_and_the_backup_is_used() {
        let d = tmp("trunclist");
        let s = SkyStore::open(&d).unlimited();
        let l = s.create_list(&list("night", &["dso:M 1"])).unwrap();
        s.update_list(&l.id, &list("night", &["dso:M 1", "dso:M 2"]), Some(1)).unwrap();
        drop(s);
        // the second save copied the first state to `.bak`; a power cut left the main file short
        let path = d.join("lists").join(format!("{}.json", l.id));
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        let s = SkyStore::open(&d);
        let got = s.list(&l.id).expect("the list comes back from its .bak");
        assert_eq!(got.items.len(), 1, "the .bak holds the state before the last save");
        assert!(s.damaged().iter().any(|x| x.reason == "from_backup"), "{:?}", s.damaged());
        // and the box goes on
        assert!(s.create_object(&obj("again"), Some(0)).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_newer_version_is_left_alone_and_read_only() {
        let d = tmp("newer");
        let s = SkyStore::open(&d).unlimited();
        let l = s.create_list(&list("old", &[])).unwrap();
        drop(s);
        let p = d.join("lists").join(format!("{}.json", l.id));
        let newer = format!("{{\"version\": 99, \"id\": \"{}\", \"future\": true}}", l.id);
        std::fs::write(&p, &newer).unwrap();
        std::fs::write(d.join("user-objects.json"), b"{\"version\": 99, \"rev\": 1, \"objects\": []}").unwrap();
        let s = SkyStore::open(&d).unlimited();
        assert!(s.list(&l.id).is_none());
        assert!(matches!(s.update_list(&l.id, &list("x", &[]), Some(1)), Err(StoreError::ReadOnly)));
        assert!(matches!(s.delete_list(&l.id, Some(1)), Err(StoreError::ReadOnly)));
        assert!(matches!(s.create_list(&ListIn { id: Some(l.id.clone()), ..list("x", &[]) }), Err(StoreError::Exists)));
        assert!(matches!(s.create_object(&obj("x"), Some(0)), Err(StoreError::ReadOnly)));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), newer, "never rewritten in the old shape");
        assert!(s.damaged().iter().all(|x| x.reason == "newer_version"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_a_hand_edited_file_holds_is_checked_again_when_it_is_read() {
        let d = tmp("edited");
        std::fs::create_dir_all(&d).unwrap();
        let id = new_uuid();
        let text = json!({ "version": 1, "rev": 4, "objects": [
            { "id": format!("user:{id}"), "name": "ok", "ra_deg": 10.0, "dec_deg": 5.0, "epoch": "j2000", "kind": "other", "size_arcmin": null, "mag": null, "note": "", "origin": "typed", "created_utc": "2026-01-01T00:00:00Z" },
            { "id": "user:../../x", "name": "path", "ra_deg": 10.0, "dec_deg": 5.0, "epoch": "j2000", "kind": "other", "size_arcmin": null, "mag": null, "note": "", "origin": "typed", "created_utc": "" },
            { "id": format!("user:{}", new_uuid()), "name": "far", "ra_deg": 1000.0, "dec_deg": 5.0, "epoch": "j2000", "kind": "other", "size_arcmin": null, "mag": null, "note": "", "origin": "typed", "created_utc": "" }
        ]});
        std::fs::write(d.join("user-objects.json"), text.to_string()).unwrap();
        let s = SkyStore::open(&d);
        assert_eq!(s.objects().1.len(), 1);
        assert_eq!(s.objects_rev(), 4);
        assert_eq!(s.damaged(), vec![Damaged { file: "user-objects.json".into(), reason: "entries_dropped", count: 2 }]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_overrides_are_counted_wherever_they_hide() {
        let v = json!({ "name": "x", "allow_near_sun": true, "items": [ { "ref": "dso:M 1", "near_sun_ticket": "t", "x": { "allow_below_horizon": 1 } } ] });
        assert_eq!(count_overrides(&v), 3);
        assert_eq!(count_overrides(&json!({ "name": "x" })), 0);
        // and nothing of them can be stored: the types have no field for them
        let l: ListIn = serde_json::from_value(v).unwrap();
        let s = SkyStore::memory().unlimited();
        let saved = serde_json::to_string(&s.create_list(&l).unwrap()).unwrap();
        assert!(!saved.contains("allow_") && !saved.contains("ticket"));
    }

    #[test]
    fn writes_are_limited_to_ten_a_second() {
        let s = SkyStore::memory();
        let mut ok = 0;
        let mut limited = 0;
        for i in 0..14 {
            match s.create_list(&list(&format!("l{i}"), &[])) {
                Ok(_) => ok += 1,
                Err(StoreError::RateLimited) => limited += 1,
                Err(e) => panic!("{e:?}"),
            }
        }
        assert_eq!((ok, limited), (10, 4));
    }

    #[test]
    fn a_write_that_the_disk_refuses_leaves_the_memory_as_it_was() {
        let d = tmp("io");
        let s = SkyStore::open(&d).unlimited();
        let (_, r) = s.create_object(&obj("kept"), Some(0)).unwrap();
        // the folder is gone and a plain file stands in its place: the rename cannot happen
        std::fs::remove_dir_all(&d).unwrap();
        std::fs::write(&d, b"a file").unwrap();
        assert!(matches!(s.create_object(&obj("lost"), Some(r)), Err(StoreError::Io(_))));
        assert_eq!(s.objects().1.len(), 1);
        assert_eq!(s.objects_rev(), r);
        let _ = std::fs::remove_file(&d);
    }

    #[test]
    fn a_folder_keeps_at_most_five_files_set_aside_and_the_newest() {
        let d = tmp("aside");
        std::fs::create_dir_all(&d).unwrap();
        for t in [100, 300, 200, 600, 500, 400, 700] {
            std::fs::write(d.join(format!("a.json.damaged-{t}")), b"x").unwrap();
        }
        // what is not a file set aside is never touched
        std::fs::write(d.join("keep.json"), b"x").unwrap();
        std::fs::write(d.join("odd.damaged-notatime"), b"x").unwrap();
        std::fs::create_dir_all(d.join("dir.damaged-1")).unwrap();
        prune_set_aside(&d, MAX_SET_ASIDE);
        let mut names: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(
            names,
            ["a.json.damaged-300", "a.json.damaged-400", "a.json.damaged-500", "a.json.damaged-600", "a.json.damaged-700", "dir.damaged-1", "keep.json", "odd.damaged-notatime"]
        );
        // a store that finds a broken file at every start keeps no more than five of them
        let s = SkyStore::open(&d.join("sky")).unlimited();
        s.create_object(&obj("o"), Some(0)).unwrap();
        drop(s);
        let lists = d.join("sky");
        for i in 0..8 {
            std::fs::write(lists.join("user-objects.json"), b"{ broken").unwrap();
            std::fs::write(lists.join(format!("user-objects.json.damaged-{}", 10 + i)), b"old").unwrap();
            let _ = SkyStore::open(&lists);
        }
        let aside = std::fs::read_dir(&lists).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".damaged-")).count();
        assert_eq!(aside, MAX_SET_ASIDE);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn why_a_file_is_damaged_never_quotes_what_it_holds() {
        let d = tmp("why");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("user-objects.json");
        // a name where a number belongs, and text that is not JSON
        for body in [&br#"{"version": 1, "rev": "Zqxmarker secret place", "objects": []}"#[..], &b"Zqxmarker secret place"[..]] {
            std::fs::write(&p, body).unwrap();
            match read_file::<ObjectsFile>(&p) {
                Load::Bad(why) => assert!(!why.contains("Zqx") && !why.contains("secret"), "{why}"),
                _ => panic!("read as good"),
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
