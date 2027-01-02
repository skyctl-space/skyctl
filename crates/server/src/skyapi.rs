//! The sky routes under `/api/sky` (milestone I1 of the sky integration plan; ADR 0070): search the catalogue, one object, the visibility of a point, and
//! the observing setup. Every one is a GET with no side effect, tagged `read`, and none of them touches the engine thread or the hardware.
//!
//! **Where the maths run.** Never on the engine thread and never on tokio's worker or blocking threads: in a small pool of their own ([`SkyPool`]: two
//! threads at a low priority, a queue of eight). A request that finds the queue full is answered `429` with `Retry-After`, so fifty tabs cannot start fifty
//! passes over the catalogue while a recording is running (issue #655). The pack is read once, on that pool, and kept as an `Arc<Catalogue>`.
//!
//! **While a recording runs** a request is answered from the cache only: an answer worked out earlier is served whatever its age (the sky does not change in
//! a way a page can see in a few minutes), and a request that would need new work is refused with `503` and its reason (`error.sky.waits_for_recording`),
//! the same rule as the index installer and the tile fetch. The setup route does no sky maths (it reads the status) and always answers.
//!
//! **Bounded inputs.** `q` at most 64 characters, `limit` 1 to 200, `ra_hours`, `dec_deg`, `lat`, `lon` finite and in range, `t` within 100 years of now,
//! the place rounded to 0.01 degree and the point to 0.0001 hour and 0.001 degree before anything is worked out, so the cache (an LRU of 512 answers) is keyed
//! by values a loop cannot multiply without bound.
//!
//! **No pack, no panic.** A box without the pack (a package built without it, a folder that cannot be read) answers `503` `error.sky.no_data` from the routes
//! that need the catalogue; the visibility of a point and the setup do not need it and answer.

use crate::api::{error_body, AppState};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::catalogue::{Catalogue, Object, MAX_QUERY_CHARS};
use skyctl_sky::pack::Pack;
use skyctl_sky::setup::{fov, sidereal_hours, AngleSource, Optics};
use skyctl_sky::visibility::{report, state_word, DEFAULT_LIMIT};
use skyctl_sky::{Site, Target};
use skyctl_tracking::bodies::Body;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Threads of the sky pool and the places in its queue (issue #655: one or two threads, a queue of 8).
pub const POOL_THREADS: usize = 2;
pub const POOL_QUEUE: usize = 8;
/// An answer of the cache this young is served as it is when nothing records.
pub const TTL_NOW: Duration = Duration::from_secs(30);
pub const TTL_SEARCH: Duration = Duration::from_secs(120);
/// The answers the cache keeps.
pub const CACHE_ENTRIES: usize = 512;
/// The most results of a search, and the default.
pub const MAX_LIMIT: usize = 200;
pub const DEFAULT_SEARCH_LIMIT: usize = 20;
/// A missing pack is looked for again at most this often (a pack installed while the app runs is found).
const RETRY_PACK: Duration = Duration::from_secs(10);
/// The points of the altitude curve in an answer.
const CURVE_POINTS: usize = 25;
const HORIZON_CURVE_POINTS: usize = 97;

type Job = Box<dyn FnOnce() + Send + 'static>;

/// The pool that does the sky's maths. Threads start with the first job (a box that never opens the sky never starts them).
pub struct SkyPool {
    threads: usize,
    queue: usize,
    tx: OnceLock<SyncSender<Job>>,
    /// Jobs accepted and not finished (queued and running), for tests and the debug view.
    pending: Arc<AtomicUsize>,
    running: Arc<AtomicUsize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Full;

impl SkyPool {
    pub fn new(threads: usize, queue: usize) -> SkyPool {
        SkyPool { threads: threads.max(1), queue: queue.max(1), tx: OnceLock::new(), pending: Arc::new(AtomicUsize::new(0)), running: Arc::new(AtomicUsize::new(0)) }
    }

    fn sender(&self) -> &SyncSender<Job> {
        self.tx.get_or_init(|| {
            let (tx, rx) = sync_channel::<Job>(self.queue);
            let rx: Arc<Mutex<Receiver<Job>>> = Arc::new(Mutex::new(rx));
            for i in 0..self.threads {
                let (rx, running) = (rx.clone(), self.running.clone());
                let _ = std::thread::Builder::new().name(format!("sky-pool-{i}")).spawn(move || {
                    lower_priority();
                    loop {
                        let job = match rx.lock() {
                            Ok(g) => g.recv(),
                            Err(_) => return,
                        };
                        let Ok(job) = job else { return };
                        running.fetch_add(1, Ordering::SeqCst);
                        // a panic in the maths is a failed answer, never a dead thread (the sender of the answer is dropped with the job)
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                        running.fetch_sub(1, Ordering::SeqCst);
                    }
                });
            }
            tx
        })
    }

    /// Queues `f`; the answer comes through the returned receiver. `Err(Full)` when the queue has no place (the caller answers `429`).
    pub fn submit<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> Result<tokio::sync::oneshot::Receiver<T>, Full> {
        let (otx, orx) = tokio::sync::oneshot::channel();
        self.pending.fetch_add(1, Ordering::SeqCst);
        // the guard travels with the job: it counts down when the job ends, and when a job that was refused is dropped unrun
        let guard = Pending(self.pending.clone());
        let job: Job = Box::new(move || {
            let _guard = guard;
            let _ = otx.send(f());
        });
        match self.sender().try_send(job) {
            Ok(()) => Ok(orx),
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => Err(Full),
        }
    }

    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub fn running(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub fn capacity(&self) -> usize {
        self.threads + self.queue
    }
}

/// Counts a job down when it ends or is dropped unrun.
struct Pending(Arc<AtomicUsize>);
impl Drop for Pending {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The pool's threads run at a low priority (nice 10): the capture and the recorder come first on a busy Pi.
#[cfg(target_os = "linux")]
fn lower_priority() {
    // SAFETY: gettid and setpriority take plain integers; a failure (no permission) changes nothing and is ignored.
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 10);
    }
}
#[cfg(any(windows, target_os = "macos"))]
fn lower_priority() { crate::platform::priority::below_normal_thread() }
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn lower_priority() {}

#[derive(Clone)]
enum PackState {
    Untried,
    Loaded(Arc<Catalogue>),
    /// Not installed (`damaged: false`) or unreadable (`true`), and when it was last looked for.
    Missing { at: Instant, damaged: bool },
}

struct Cache {
    map: HashMap<String, (Instant, Arc<Value>, u64)>,
    tick: u64,
}

/// Why a sky request is not answered with an answer.
#[derive(Debug)]
pub enum SkyError {
    /// The pool's queue is full: `429`.
    Busy,
    /// A recording runs and the answer is not in the cache: `503`.
    Recording,
    /// No pack, or an unreadable one: `503`.
    NoData { damaged: bool },
    /// The answer to a request that is not valid: `400` with a key.
    Bad(String),
    NotFound,
    NoSite,
    Failed,
}

/// The sky: the pool, the pack, the cache.
pub struct Sky {
    pub pool: SkyPool,
    dirs: Vec<PathBuf>,
    state: Mutex<PackState>,
    cache: Mutex<Cache>,
    /// The person's own objects and lists (milestone I7). In memory only until `with_store` gives it a folder.
    pub store: Arc<crate::skystore::SkyStore>,
}

impl Default for Sky {
    /// No folder to look in: a box that was not given a pack (tests; a build with no package).
    fn default() -> Sky {
        Sky::new(Vec::new())
    }
}

impl Sky {
    /// `dirs`: where a pack may be, in order (the first that has a `manifest.json` is read).
    pub fn new(dirs: Vec<PathBuf>) -> Sky {
        Sky::with_pool(dirs, SkyPool::new(POOL_THREADS, POOL_QUEUE))
    }

    pub fn with_pool(dirs: Vec<PathBuf>, pool: SkyPool) -> Sky {
        Sky { pool, dirs, state: Mutex::new(PackState::Untried), cache: Mutex::new(Cache { map: HashMap::new(), tick: 0 }), store: Arc::new(crate::skystore::SkyStore::memory()) }
    }

    /// The store that keeps the person's objects and lists (`<state>/sky`).
    pub fn with_store(mut self, store: crate::skystore::SkyStore) -> Sky {
        self.store = Arc::new(store);
        self
    }

    /// The places a pack is looked for on a box: `SKYCTL_SKY_PACK`, the package's folder, and `sky/pack` in the state folder.
    pub fn default_dirs(state_dir: &std::path::Path) -> Vec<PathBuf> {
        let mut v = Vec::new();
        if let Some(d) = std::env::var_os("SKYCTL_SKY_PACK").filter(|d| !d.is_empty()) {
            v.push(PathBuf::from(d));
        }
        v.push(crate::skyview::packaged_dir().join("pack"));
        v.push(state_dir.join("sky").join("pack"));
        v
    }

    /// The folder the pack is read from (the first of the places with a `manifest.json`), for the map's read-only route `/sky/pack/...` (`skyview.rs`).
    pub fn pack_dir(&self) -> Option<&PathBuf> {
        self.dirs.iter().find(|d| d.join("manifest.json").exists())
    }

    /// Reads the pack on the pool now (at start-up, before any recording), so the first search does not wait for it. A full queue is no matter.
    pub fn preload(self: &Arc<Self>) {
        let me = self.clone();
        let _ = self.pool.submit(move || {
            let _ = me.catalogue();
        });
    }

    /// The catalogue. BLOCKS (reads files the first time): call it only from a pool thread.
    pub fn catalogue(&self) -> Result<Arc<Catalogue>, SkyError> {
        let mut g = self.state.lock().map_err(|_| SkyError::Failed)?;
        match &*g {
            PackState::Loaded(c) => return Ok(c.clone()),
            PackState::Missing { at, damaged } if at.elapsed() < RETRY_PACK => return Err(SkyError::NoData { damaged: *damaged }),
            _ => {}
        }
        let Some(dir) = self.dirs.iter().find(|d| d.join("manifest.json").exists()) else {
            *g = PackState::Missing { at: Instant::now(), damaged: false };
            return Err(SkyError::NoData { damaged: false });
        };
        match Pack::load_dir(dir) {
            Ok(p) => {
                let c = Arc::new(Catalogue::from_pack(&p));
                log::info!("sky pack {} read from {}: {} objects", c.pack_version, dir.display(), c.len());
                *g = PackState::Loaded(c.clone());
                Ok(c)
            }
            Err(e) => {
                // the reason goes to the log; the answer says only that the data cannot be read
                log::warn!("the sky pack in {} cannot be used: {e}", dir.display());
                *g = PackState::Missing { at: Instant::now(), damaged: true };
                Err(SkyError::NoData { damaged: true })
            }
        }
    }

    /// What the setup route says of the pack without reading it.
    pub fn pack_info(&self) -> Value {
        match self.state.try_lock().as_deref() {
            Ok(PackState::Loaded(c)) => json!({ "state": "ready", "version": c.pack_version, "objects": c.len() }),
            Ok(PackState::Missing { damaged: true, .. }) => json!({ "state": "damaged" }),
            Ok(PackState::Missing { damaged: false, .. }) => json!({ "state": "missing" }),
            Ok(PackState::Untried) | Err(_) => json!({ "state": "loading" }),
        }
    }

    fn cache_get(&self, key: &str) -> Option<(Duration, Arc<Value>)> {
        let mut c = self.cache.lock().ok()?;
        c.tick += 1;
        let tick = c.tick;
        let (at, v, used) = c.map.get_mut(key)?;
        *used = tick;
        Some((at.elapsed(), v.clone()))
    }

    fn cache_put(&self, key: String, v: Arc<Value>) {
        let Ok(mut c) = self.cache.lock() else { return };
        c.tick += 1;
        let tick = c.tick;
        if c.map.len() >= CACHE_ENTRIES && !c.map.contains_key(&key) {
            if let Some(oldest) = c.map.iter().min_by_key(|(_, (_, _, used))| *used).map(|(k, _)| k.clone()) {
                c.map.remove(&oldest);
            }
        }
        c.map.insert(key, (Instant::now(), v, tick));
    }

    #[cfg(test)]
    pub fn cache_len(&self) -> usize {
        self.cache.lock().map_or(0, |c| c.map.len())
    }

    /// Answers `key` from the cache when it can, else works it out on the pool. `recording`: the cache only (see the module's text). An answer is
    /// cached when it is a success; a refusal never is.
    pub async fn run<F>(self: &Arc<Self>, key: String, ttl: Duration, recording: bool, f: F) -> Result<Arc<Value>, SkyError>
    where
        F: FnOnce(&Sky) -> Result<Value, SkyError> + Send + 'static,
    {
        if let Some((age, v)) = self.cache_get(&key) {
            if recording || age <= ttl {
                return Ok(v);
            }
        }
        if recording {
            return Err(SkyError::Recording);
        }
        let me = self.clone();
        let rx = self.pool.submit(move || f(&me)).map_err(|_| SkyError::Busy)?;
        let v = rx.await.map_err(|_| SkyError::Failed)??;
        let v = Arc::new(v);
        self.cache_put(key, v.clone());
        Ok(v)
    }
}

// ------------------------------------------------------------------ the answers

fn err(status: StatusCode, key: &str, params: &[(&str, String)], retry_after: Option<u32>) -> Response {
    let mut r = (status, Json(error_body(&crate::msg::keyed(key, params)))).into_response();
    if let Some(s) = retry_after {
        r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(s));
    }
    r
}

/// The answer to a sky error, for the Go to's id lookup (the same statuses and keys as the sky routes).
pub fn respond_public(r: Result<Arc<Value>, SkyError>) -> Response {
    respond(r, || json!({}))
}

pub(crate) fn respond(r: Result<Arc<Value>, SkyError>, extra_pack: impl Fn() -> Value) -> Response {
    match r {
        Ok(v) => Json(v.as_ref().clone()).into_response(),
        Err(SkyError::Busy) => err(StatusCode::TOO_MANY_REQUESTS, "error.sky.busy", &[], Some(2)),
        Err(SkyError::Recording) => err(StatusCode::SERVICE_UNAVAILABLE, "error.sky.waits_for_recording", &[], Some(10)),
        Err(SkyError::NoData { damaged }) => {
            let mut r = err(StatusCode::SERVICE_UNAVAILABLE, if damaged { "error.sky.data_damaged" } else { "error.sky.no_data" }, &[], None);
            // the body also says what the pack is, for the page's empty state
            if let Ok(bytes) = serde_json::to_vec(&{
                let mut b = error_body(&crate::msg::keyed(if damaged { "error.sky.data_damaged" } else { "error.sky.no_data" }, &[]));
                b["pack"] = extra_pack();
                b
            }) {
                *r.body_mut() = axum::body::Body::from(bytes);
            }
            r
        }
        Err(SkyError::Bad(text)) => (StatusCode::BAD_REQUEST, Json(error_body(&text))).into_response(),
        Err(SkyError::NotFound) => err(StatusCode::NOT_FOUND, "error.sky.no_such_object", &[], None),
        Err(SkyError::NoSite) => err(StatusCode::CONFLICT, "error.sky.no_site", &[], None),
        Err(SkyError::Failed) => err(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.failed", &[], None),
    }
}

pub(crate) fn now_unix() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

/// Exposures from here up are long ones: a frame a second or slower is no frame rate for the sky's small pool to disturb.
const LONG_EXPOSURE_US: f64 = 1_000_000.0;

/// A high-rate video recording is running: the sky answers from its cache only (ADR 0072, addendum). Not held: a single frame, darks and flats,
/// a plan run (its frames are stills), any recording in Still mode, and a Video recording with exposures of a second or more. A camera that is not
/// there (dropped during a recording) leaves the recording held.
pub(crate) fn recording(st: &AppState) -> bool {
    let plan_running = st.opts.night.plan_status().is_some_and(|p| p.phase == "running");
    !plan_running && video_recording(&st.engine.status.borrow())
}

/// The part of `recording` that the status says (the page's `web/src/sky/held.ts` is the same rule).
fn video_recording(s: &crate::status::Status) -> bool {
    matches!(s.capture.state, "sequence" | "bursts")
        && !s.camera.as_ref().is_some_and(|c| c.manual_exposure || c.controls.iter().any(|k| k.id == skyctl_core::camera::CTRL_EXPOSURE_US && k.value >= LONG_EXPOSURE_US))
}

/// What a request carries, checked. `Err` is the answer to give.
pub(crate) struct Params(pub(crate) HashMap<String, String>);

impl Params {
    pub(crate) fn num(&self, name: &str, lo: f64, hi: f64) -> Result<Option<f64>, SkyError> {
        let Some(s) = self.0.get(name) else { return Ok(None) };
        match s.trim().parse::<f64>() {
            Ok(v) if v.is_finite() && v >= lo && v <= hi => Ok(Some(v)),
            _ => Err(bad("error.sky.bad_number", &[("name", name.to_string()), ("min", lo.to_string()), ("max", hi.to_string())])),
        }
    }

    /// `t`: Unix seconds within 100 years of now.
    pub(crate) fn time(&self, now: f64) -> Result<Option<f64>, SkyError> {
        const CENTURY: f64 = 100.0 * 365.25 * 86400.0;
        match self.num("t", now - CENTURY, now + CENTURY) {
            Err(_) => Err(bad("error.sky.bad_time", &[])),
            ok => ok,
        }
    }

    /// The site: both `lat` and `lon` (east positive) when given, else the box's, rounded to 0.01 degree.
    pub(crate) fn site(&self, st: &AppState) -> Result<Site, SkyError> {
        let (lat, lon) = (self.num("lat", -90.0, 90.0)?, self.num("lon", -180.0, 180.0)?);
        let (lat, lon) = match (lat, lon) {
            (Some(a), Some(b)) => (a, b),
            (None, None) => match &st.engine.status.borrow().site {
                Some(s) if s.latitude.is_finite() && s.longitude.is_finite() => (s.latitude, s.longitude),
                _ => return Err(SkyError::NoSite),
            },
            _ => return Err(bad("error.sky.bad_number", &[("name", "lon".into()), ("min", "-180".into()), ("max", "180".into())])),
        };
        Ok(Site::new((lat * 100.0).round() / 100.0, (lon * 100.0).round() / 100.0))
    }
}

pub(crate) fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
pub(crate) fn secs(v: f64) -> i64 {
    v.round() as i64
}

/// The object as the API shows it.
fn object_json(o: &Object) -> Value {
    let mut v = json!({
        "id": o.id, "name": o.name, "names": o.names, "kind": o.kind, "group": o.group(),
        "source": if o.source == skyctl_sky::catalogue::Source::User { "user" } else { "catalogue" },
        "epoch": o.ra_hours.map(|_| "j2000"),
        "ra_hours": o.ra_hours.map(|v| (v * 1e6).round() / 1e6), "dec_deg": o.dec_deg.map(|v| (v * 1e5).round() / 1e5),
        "mag": o.mag, "size_arcmin": match (o.major_arcmin, o.minor_arcmin) { (Some(a), b) => json!([a, b]), _ => Value::Null },
        "pa_deg": o.pa_deg, "constellation": o.constellation,
    });
    // a dark nebula of Lynds' catalogue has an opacity class (1 lightest to 6 darkest); the key is absent for every other object
    if let (Some(q), Some(m)) = (o.opacity, v.as_object_mut()) {
        m.insert("opacity".into(), q.into());
    }
    v
}

pub(crate) fn body_target(name: &str) -> Option<Target> {
    if name == "Sun" {
        return Some(Target::Sun);
    }
    Body::ALL.into_iter().find(|b| b.name() == name).map(Target::Body)
}

/// Where to look in the page's words (#1388): the compass point (16), the height in fists (the page shows the degrees beside it) and the level
/// (`below`, `low`, `above`, `overhead`); the sentence is the page's, by key (ADR 0053).
pub(crate) fn look_json(alt_deg: f64, az_deg: f64) -> Value {
    let l = skyctl_sky::look::look(alt_deg, az_deg);
    json!({ "compass": l.compass, "fists": l.fists, "level": l.level.word() })
}

/// The visibility block of a target for a site at a time.
fn visibility_json(target: Target, site: Site, t: f64, limit: f64, horizon: &crate::limits::Horizon) -> Value {
    // with a horizon the curve is finer (the target's azimuth moves along it) and each point says the floor there
    let r = report(target, site, t, limit, if horizon.is_empty() { CURVE_POINTS } else { HORIZON_CURVE_POINTS });
    let dark = crate::limits::clear_windows(horizon, None, target, site, r.dark);
    let dark_s: f64 = dark.iter().map(|i| i.seconds()).sum();
    let sampler = target.sampler(site, t);
    let floor = |t: f64| horizon.alt_at(sampler.alt_az(t).1);
    json!({
        "site": { "lat_deg": site.lat_deg, "lon_deg": site.lon_east_deg },
        "t": secs(t), "limit_deg": limit,
        "now": { "alt_deg": r3(r.alt_deg), "az_deg": r3(r.az_deg), "above_limit": r.alt_deg >= horizon.alt_at(r.az_deg).map_or(limit, |f| f.max(limit)), "look": look_json(r.alt_deg, r.az_deg) },
        "state": state_word(r.events.visibility),
        "rise": r.events.rise.map(secs), "transit": r.events.transit.map(secs), "set": r.events.set.map(secs),
        "transit_alt_deg": r.events.transit_altitude_deg.map(r3),
        "window": { "start": secs(r.window_start), "end": secs(r.window_start + 86400.0) },
        "sun": {
            "alt_deg": r3(r.sun_alt_deg), "separation_deg": r3(r.sun_separation_deg), "state": state_word(r.sun.visibility),
            "sunset": r.sun.down.map(secs), "sunrise": r.sun.up.map(secs),
        },
        "astronomical_night": { "state": state_word(r.astronomical.visibility), "start": r.astronomical.down.map(secs), "end": r.astronomical.up.map(secs) },
        "dark_windows": dark.iter().map(|i| json!({ "start": secs(i.start), "end": secs(i.end) })).collect::<Vec<_>>(),
        "dark_seconds": secs(dark_s),
        "moon": { "separation_deg": r3(r.moon_separation_deg) },
        "curve": r.curve.iter().map(|(t, a)| match floor(*t) {
            Some(f) => json!([secs(*t), r3(*a), r3(f)]),
            None => json!([secs(*t), r3(*a)]),
        }).collect::<Vec<_>>(),
    })
}

// (kept here, before a function whose first literals are not keys: the catalog test reads the literal that follows a `keyed(` call)
pub(crate) fn bad(key: &str, params: &[(&str, String)]) -> SkyError {
    SkyError::Bad(crate::msg::keyed(key, params))
}

fn limit_param(p: &Params) -> Result<f64, SkyError> {
    Ok(p.num("limit_deg", 0.0, 89.0)?.unwrap_or(DEFAULT_LIMIT))
}

fn night_index(site: Site, t: f64) -> i64 {
    (skyctl_sky::visibility::night_start(site, t) / 86400.0).round() as i64
}

// ------------------------------------------------------------------ the handlers

/// `GET /api/sky/objects?q=&limit=&kind=`
pub async fn objects(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let parsed = (|| {
        let text = p.0.get("q").cloned().unwrap_or_default();
        if text.chars().count() > MAX_QUERY_CHARS {
            return Err(bad("error.sky.bad_query", &[("max", MAX_QUERY_CHARS.to_string())]));
        }
        let limit = match p.0.get("limit") {
            None => DEFAULT_SEARCH_LIMIT,
            Some(s) => match s.trim().parse::<usize>() {
                Ok(n) if (1..=MAX_LIMIT).contains(&n) => n,
                _ => return Err(bad("error.sky.bad_limit", &[("max", MAX_LIMIT.to_string())])),
            },
        };
        let kind = match p.0.get("kind") {
            None => None,
            Some(k) if !k.is_empty() && k.len() <= 32 && k.chars().all(|c| c.is_ascii_lowercase() || c == '_') => Some(k.clone()),
            Some(_) => return Err(bad("error.sky.bad_kind", &[])),
        };
        Ok((skyctl_core::text::clean_text(&text, skyctl_core::text::TextLimit::LABEL), limit, kind))
    })();
    let (text, limit, kind) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let key = format!("obj|{}|{}|{}|u{}", text.to_lowercase(), kind.as_deref().unwrap_or(""), limit, sky.store.objects_rev());
    let rec = recording(&st);
    let t_text = text.clone();
    let r = sky
        .run(key, TTL_SEARCH, rec, move |sky| {
            let cat = sky.catalogue()?;
            let users = crate::skystoreapi::as_sky_objects(&sky.store.objects().1);
            let hits = cat.search(&t_text, kind.as_deref(), limit, &users);
            Ok(json!({
                "q": t_text, "limit": limit,
                "objects": hits.iter().map(|h| { let mut o = object_json(&h.object); o["match"] = json!(h.tier); o["copies_catalogue"] = json!(h.copies_catalogue); o }).collect::<Vec<_>>(),
                "pack": { "state": "ready", "version": cat.pack_version },
            }))
        })
        .await;
    respond(r, pack)
}

/// `GET /api/sky/objects/:id`
pub async fn object(State(st): State<AppState>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = now_unix();
    let parsed = (|| {
        if id.chars().count() > 128 {
            return Err(SkyError::NotFound);
        }
        let scheme = id.split(':').next().unwrap_or("");
        if !["dso", "star", "body", "user"].contains(&scheme) || !id.contains(':') {
            return Err(bad("error.sky.bad_id", &[]));
        }
        // a person's own object is looked up in the store's memory by a uuid it parsed: the id is never read as a path or a file name
        if scheme == "user" && crate::skystore::user_uuid(&id["user:".len()..]).is_none() {
            return Err(SkyError::NotFound);
        }
        let t = p.time(now)?;
        let limit = limit_param(&p)?;
        let has_place = p.0.contains_key("lat") || p.0.contains_key("lon");
        let site = match p.site(&st) {
            Ok(s) => Some(s),
            Err(SkyError::NoSite) if !has_place => None,
            Err(e) => return Err(e),
        };
        Ok((t, limit, site))
    })();
    let (t, limit, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let tt = t.unwrap_or(now);
    let site_key = site.map_or("-".to_string(), |s| format!("{:.2},{:.2}", s.lat_deg, s.lon_east_deg));
    let night = site.map_or(0, |s| night_index(s, tt));
    let horizon = st.opts.night.horizon();
    let key = format!("one|{id}|{site_key}|{limit}|{}|{night}|u{}|{}", t.map_or("now".to_string(), |t| format!("{}", (t / 60.0).floor())), if id.starts_with("user:") { sky.store.objects_rev() } else { 0 }, horizon.key());
    let ttl = if t.is_some() { Duration::from_secs(u64::MAX / 4) } else { TTL_NOW };
    let rec = recording(&st);
    let r = sky
        .run(key, ttl, rec, move |sky| {
            let owned;
            let held;
            let copies;
            let obj = if id.starts_with("user:") {
                let u = sky.store.user_object(&id).ok_or(SkyError::NotFound)?;
                // R6: marked when it copies a name of the catalogue (a box without the pack cannot say, and says no)
                copies = sky.catalogue().map(|c| c.has_name(&u.name)).unwrap_or(false);
                owned = crate::skystoreapi::as_sky_object(&u);
                &owned
            } else {
                copies = false;
                held = sky.catalogue()?;
                held.get(&id).ok_or(SkyError::NotFound)?
            };
            let mut out = json!({ "object": object_json(obj) });
            if obj.source == skyctl_sky::catalogue::Source::User {
                out["object"]["copies_catalogue"] = json!(copies);
            }
            let target = match (obj.ra_hours, obj.dec_deg) {
                (Some(ra), Some(dec)) => Some(Target::fixed(ra, dec)),
                _ => body_target(&obj.name),
            };
            // a body's disc is the ephemeris's, for this time (and place, for the Moon); a catalogue object has its own size
            if let Some(d) = target.and_then(|t| t.angular_diameter_arcsec(site, tt)) {
                out["object"]["size_arcmin"] = json!([r3(d / 60.0), r3(d / 60.0)]);
            }
            match (target, site) {
                (Some(target), Some(site)) => {
                    out["visibility"] = visibility_json(target, site, tt, limit, &horizon);
                    // a body's coordinates are those of date, at this time and place
                    if obj.ra_hours.is_none() {
                        let (ra, dec) = target.apparent(site, tt);
                        out["object"]["ra_hours"] = json!((ra * 1e6).round() / 1e6);
                        out["object"]["dec_deg"] = json!((dec * 1e5).round() / 1e5);
                        out["object"]["epoch"] = json!("date");
                    }
                }
                (Some(_), None) => {
                    out["visibility"] = Value::Null;
                    out["visibility_reason"] = json!("no_site");
                }
                (None, _) => out["visibility"] = Value::Null,
            }
            Ok(out)
        })
        .await;
    respond(r, pack)
}

/// `GET /api/sky/visibility?ra_hours=&dec_deg=&limit_deg=&t=&lat=&lon=`
pub async fn visibility(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    let now = now_unix();
    let parsed = (|| {
        let ra = p.num("ra_hours", 0.0, 24.0)?;
        let dec = p.num("dec_deg", -90.0, 90.0)?;
        let (Some(ra), Some(dec)) = (ra, dec) else {
            return Err(bad("error.sky.bad_number", &[("name", "ra_hours and dec_deg".into()), ("min", "ra 0 to 24, dec -90".into()), ("max", "90".into())]));
        };
        // the point is rounded before it is worked out: 0.0001 hour (0.36 s of time) and 0.001 degree
        let (ra, dec) = (((ra * 1e4).round() / 1e4) % 24.0, (dec * 1e3).round() / 1e3);
        Ok((ra, dec, p.time(now)?, limit_param(&p)?, p.site(&st)?))
    })();
    let (ra, dec, t, limit, site) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let tt = t.unwrap_or(now);
    let horizon = st.opts.night.horizon();
    let key = format!("vis|{ra:.4}|{dec:.3}|{:.2},{:.2}|{limit}|{}|{}|{}", site.lat_deg, site.lon_east_deg, t.map_or("now".to_string(), |t| format!("{}", (t / 60.0).floor())), night_index(site, tt), horizon.key());
    let ttl = if t.is_some() { Duration::from_secs(u64::MAX / 4) } else { TTL_NOW };
    let rec = recording(&st);
    let r = sky
        .run(key, ttl, rec, move |_| {
            Ok(json!({
                "point": { "ra_hours": ra, "dec_deg": dec, "epoch": "j2000" },
                "visibility": visibility_json(Target::fixed(ra, dec), site, tt, limit, &horizon),
            }))
        })
        .await;
    respond(r, pack)
}

/// The optics the sky reads from the status (focal length, pixel size and the camera's frame) and what is missing of them, as the setup names it.
pub(crate) fn optics_of(s: &crate::status::Status) -> (Option<Optics>, Vec<&'static str>) {
    let cam = s.camera.as_ref();
    let o = (|| {
        Some(Optics {
            focal_mm: s.optics.effective_focal_mm?,
            pixel_um: s.optics.pixel_size_um?,
            width_px: cam?.width,
            height_px: cam?.height,
            binning: cam?.binning.max(1),
        })
    })();
    let missing: Vec<&str> = [
        s.optics.effective_focal_mm.is_none().then_some("focal_length"),
        s.optics.pixel_size_um.is_none().then_some("pixel_size"),
        cam.is_none().then_some("camera"),
    ]
    .into_iter()
    .flatten()
    .collect();
    (o, missing)
}

/// The camera's angle on the sky: the rotator's sky angle (its offset applied), else the last solve's, else none (ADR 0071).
pub(crate) fn angle_of(s: &crate::status::Status) -> AngleSource {
    AngleSource::choose(s.rotator.as_ref().map(|r| r.sky_pa_deg), s.solve.as_ref().filter(|v| v.phase == "solved").and_then(|v| v.rotation_deg))
}

/// `GET /api/sky/setup`: the place, the time, the field the optics give and what is imaged. Reads the status only (no sky maths, no pool, no cache).
pub async fn setup(State(st): State<AppState>) -> Response {
    let now = now_unix();
    let rec = recording(&st);
    let (site, profile, optics, angle) = {
        let s = st.engine.status.borrow();
        let site = s.site.as_ref().filter(|x| x.latitude.is_finite() && x.longitude.is_finite()).map(|x| Site::new(x.latitude, x.longitude));
        let angle = angle_of(&s);
        let (o, m) = optics_of(&s);
        (site, s.profile, (o, m, s.optics.binning), angle)
    };
    let (o, missing, _) = optics;
    let field = o.and_then(|o| fov(&o).map(|f| (o, f)));
    Json(json!({
        "t": secs(now),
        "site": site.map(|s| json!({ "lat_deg": s.lat_deg, "lon_deg": s.lon_east_deg })),
        "lst_hours": sidereal_hours(site, now).map(|v| (v * 1e5).round() / 1e5),
        "profile": profile,
        "limit_deg": DEFAULT_LIMIT, "limit_source": "default",
        "field": field.map(|(o, f)| json!({
            "width_deg": r3(f.width_deg), "height_deg": r3(f.height_deg), "diagonal_deg": r3(f.diagonal_deg), "scale_arcsec_px": (f.scale_arcsec_px * 1e4).round() / 1e4,
            "focal_mm": o.focal_mm, "pixel_um": o.pixel_um, "binning": o.binning, "frame_px": [o.width_px, o.height_px],
        })),
        "field_missing": if field.is_some() { Vec::new() } else { missing },
        "angle": { "source": angle.word(), "angle_deg": angle.angle_deg().map(r3) },
        "recording": rec,
        "pack": st.opts.sky.pack_info(),
        // the colour sky picture is a package of its own (ADR 0089): the map asks for it only when this says it is there
        "colour": crate::skyview::colour_state(&st.opts.colour_dirs).await,
        "deep": crate::skyview::deep_state(&st.opts.deep_dirs).await,
    }))
    .into_response()
}

/// `GET /api/sky/framing?id=<object id>` or `?ra_hours=&dec_deg=[&major_arcmin=&minor_arcmin=&pa_deg=]`, optional `angle` (position angle of the picture's top edge, -360 to
/// 360, default the setup's) and `parity` (`normal` or `mirrored`, default `normal`). What the active optics give for that object (ADR 0071): the field, the object's size in
/// it, the sampling and the frame's four corners. Reads the status and does arithmetic; by an id it looks the object up on the sky's pool, by coordinates it needs no pool
/// and answers during a recording.
pub async fn framing(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    use skyctl_sky::framing as fr;
    let sky = st.opts.sky.clone();
    let pack = { let s = sky.clone(); move || s.pack_info() };
    let p = Params(q);
    // (ra, dec, major, minor, pa) of the object
    type Obj = (f64, f64, Option<f64>, Option<f64>, Option<f64>);
    let parsed = (|| -> Result<(Option<String>, Option<Obj>, Option<f64>, fr::Parity), SkyError> {
        let parity = match p.0.get("parity").map(|v| v.as_str()) {
            None | Some("normal") => fr::Parity::Normal,
            Some("mirrored") => fr::Parity::Mirrored,
            _ => return Err(bad("error.sky.bad_parity", &[])),
        };
        let angle = p.num("angle", -360.0, 360.0)?;
        if let Some(id) = p.0.get("id") {
            if id.chars().count() > 128 || !["dso:", "star:", "body:", "user:"].iter().any(|k| id.starts_with(k)) {
                return Err(bad("error.sky.bad_id", &[]));
            }
            return Ok((Some(id.clone()), None, angle, parity));
        }
        let (ra, dec) = (p.num("ra_hours", 0.0, 24.0)?, p.num("dec_deg", -90.0, 90.0)?);
        let (Some(ra), Some(dec)) = (ra, dec) else {
            return Err(bad("error.sky.bad_number", &[("name", "ra_hours and dec_deg".into()), ("min", "ra 0 to 24, dec -90".into()), ("max", "90".into())]));
        };
        let (major, minor, pa) = (p.num("major_arcmin", 0.0, 10800.0)?, p.num("minor_arcmin", 0.0, 10800.0)?, p.num("pa_deg", -360.0, 360.0)?);
        Ok((None, Some((ra % 24.0, dec, major, minor, pa)), angle, parity))
    })();
    // a mosaic of the frame about this object (ADR 0092): the grid, and the centre's offset
    let mosaic = (|| -> Result<Option<(u32, u32, f64, String, crate::aim::Offset)>, SkyError> {
        if !p.0.contains_key("columns") && !p.0.contains_key("rows") {
            return Ok(None);
        }
        let side = |k: &str| Ok::<_, SkyError>(p.num(k, 1.0, f64::from(crate::mosaic::MAX_SIDE))?.map_or(1, |v| v.round() as u32));
        let overlap = p.num("overlap_pct", *crate::mosaic::OVERLAP_RANGE_PCT.start(), *crate::mosaic::OVERLAP_RANGE_PCT.end())?.unwrap_or(crate::mosaic::DEFAULT_OVERLAP_PCT);
        let order = p.0.get("order").cloned().unwrap_or_else(|| "west_first".into());
        if !crate::mosaic::ORDERS.contains(&order.as_str()) {
            return Err(bad("error.mosaic.bad_order", &[]));
        }
        let max = crate::aim::MAX_OFFSET_ARCMIN;
        let offset = crate::aim::Offset::new(p.num("offset_east_arcmin", -max, max)?, p.num("offset_north_arcmin", -max, max)?);
        Ok(Some((side("columns")?, side("rows")?, overlap, order, offset)))
    })();
    let mosaic = match mosaic {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let (id, coords, angle_in, parity) = match parsed {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let (optics, missing, setup_angle) = {
        let s = st.engine.status.borrow();
        let (o, m) = optics_of(&s);
        (o, m, angle_of(&s))
    };
    // a body by id is where the box's clock and site put it now (no site: it has no position to frame)
    let body = id.as_deref().and_then(|i| i.strip_prefix("body:")).and_then(body_target);
    let site = body.and_then(|_| Params(HashMap::new()).site(&st).ok());
    let now = now_unix();
    // the object: by coordinates as given, by an id from the catalogue or the person's own objects on the sky's pool
    let obj: Result<Obj, SkyError> = match (id, coords) {
        (_, Some(c)) => Ok(c),
        (Some(id), None) => {
            let when = body.map_or(String::new(), |_| format!("|{}|{}", (now / 60.0).floor(), site.map_or("-".to_string(), |s| format!("{:.2},{:.2}", s.lat_deg, s.lon_east_deg))));
            let key = format!("frameobj|{id}|u{}{when}", if id.starts_with("user:") { sky.store.objects_rev() } else { 0 });
            let rec = recording(&st);
            sky.run(key, Duration::from_secs(300), rec, move |sky| {
                let owned;
                let held;
                let o = if id.starts_with("user:") {
                    if crate::skystore::user_uuid(&id["user:".len()..]).is_none() {
                        return Err(SkyError::NotFound);
                    }
                    owned = crate::skystoreapi::as_sky_object(&sky.store.user_object(&id).ok_or(SkyError::NotFound)?);
                    &owned
                } else {
                    held = sky.catalogue()?;
                    held.get(&id).ok_or(SkyError::NotFound)?
                };
                if let (Some(target), Some(site)) = (body, site) {
                    let (ra, dec) = target.apparent(site, now);
                    let d = target.angular_diameter_arcsec(Some(site), now).map(|d| d / 60.0);
                    return Ok(json!([ra, dec, d, d, null]));
                }
                let (Some(ra), Some(dec)) = (o.ra_hours, o.dec_deg) else { return Err(bad("error.sky.framing_needs_position", &[])) };
                Ok(json!([ra, dec, o.major_arcmin, o.minor_arcmin, o.pa_deg]))
            })
            .await
            .map(|v| {
                let a = v.as_array().cloned().unwrap_or_default();
                let f = |i: usize| a.get(i).and_then(|x| x.as_f64());
                (f(0).unwrap_or(0.0), f(1).unwrap_or(0.0), f(2), f(3), f(4))
            })
        }
        _ => Err(SkyError::Failed),
    };
    let (ra, dec, major, minor, pa) = match obj {
        Ok(v) => v,
        Err(e) => return respond(Err(e), pack),
    };
    let field = optics.and_then(|o| fov(&o).map(|f| (o, f)));
    let angle_deg = angle_in.map(|a| a.rem_euclid(360.0)).or(setup_angle.angle_deg());
    let angle_source = if angle_in.is_some() { "given" } else { setup_angle.word() };
    let judged = field.as_ref().and_then(|(_, f)| major.and_then(|m| fr::judge(m, f)));
    let mosaic = mosaic.zip(field.as_ref()).map(|((columns, rows, overlap, order, offset), (_, f))| {
        let (ra_hours, dec_deg) = offset.apply(ra, dec);
        let g = skyctl_sky::mosaic::Grid { ra_hours, dec_deg, columns, rows, overlap: overlap / 100.0, angle_deg: angle_deg.unwrap_or(0.0), width_deg: f.width_deg, height_deg: f.height_deg };
        crate::mosaic::framing_json(&g, &order, parity)
    });
    let mut answer = json!({
        "object": { "ra_hours": r6(ra), "dec_deg": r5(dec), "epoch": if body.is_some() { "date" } else { "j2000" }, "major_arcmin": major, "minor_arcmin": minor, "pa_deg": pa.map(|v| r3(v.rem_euclid(360.0))) },
        "field": field.as_ref().map(|(o, f)| json!({
            "width_deg": r3(f.width_deg), "height_deg": r3(f.height_deg), "diagonal_deg": r3(f.diagonal_deg), "scale_arcsec_px": (f.scale_arcsec_px * 1e4).round() / 1e4,
            "focal_mm": o.focal_mm, "pixel_um": o.pixel_um, "binning": o.binning, "frame_px": [o.width_px, o.height_px],
        })),
        "field_missing": if field.is_some() { Vec::new() } else { missing },
        "sampling_arcsec_px": field.as_ref().map(|(_, f)| (f.scale_arcsec_px * 1e4).round() / 1e4),
        "angle": { "source": angle_source, "angle_deg": angle_deg.map(r3) },
        "parity": if parity == fr::Parity::Normal { "normal" } else { "mirrored" },
        "percent_of_short_side": judged.map(|(p, _)| (p * 10.0).round() / 10.0),
        "object_px": field.as_ref().and_then(|(_, f)| major.map(|m| (m * 60.0 / f.scale_arcsec_px).round())),
        "verdict": judged.map(|(_, v)| v.word()),
        "verdict_key": judged.map(|(_, v)| format!("sky.framing.{}", v.word())),
        "object_angle_in_frame_deg": match (pa, angle_deg) { (Some(pa), Some(a)) => Some(r3(fr::angle_in_frame(pa, a))), _ => None },
        "corners": match (&field, angle_deg) {
            (Some((_, f)), Some(a)) => Some(fr::corners(ra, dec, f.width_deg, f.height_deg, a, parity).iter().map(|c| json!({ "ra_hours": r6(c.ra_hours), "dec_deg": r5(c.dec_deg) })).collect::<Vec<_>>()),
            _ => None,
        },
    });
    if let Some(m) = mosaic {
        answer["mosaic"] = m;
    }
    Json(answer)
    .into_response()
}

fn r5(v: f64) -> f64 { (v * 1e5).round() / 1e5 }
fn r6(v: f64) -> f64 { (v * 1e6).round() / 1e6 }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{router, Options};
    use axum::body::Body;
    use tower::ServiceExt;

    struct Rig {
        app: axum::Router,
        h: crate::engine::Handle,
        sky: Arc<Sky>,
        dir: PathBuf,
    }

    fn rig_with(name: &str, pack: bool, pool: SkyPool) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-skyapi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pack_dir = dir.join("pack");
        if pack {
            skyctl_sky::testpack::write_test_pack(&pack_dir).unwrap();
        }
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let sky = Arc::new(Sky::with_pool(vec![pack_dir], pool));
        let opts = Options { sky: sky.clone(), ..Default::default() };
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        Rig { app, h, sky, dir }
    }

    fn rig(name: &str) -> Rig {
        rig_with(name, true, SkyPool::new(POOL_THREADS, POOL_QUEUE))
    }

    async fn get(app: &axum::Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
        let r = app.clone().oneshot(axum::http::Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
        let (st, hd) = (r.status(), r.headers().clone());
        let b = axum::body::to_bytes(r.into_body(), 4_000_000).await.unwrap();
        (st, hd, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    const SITE: &str = "lat=51.5&lon=0";
    /// 2026-10-15 20:00 UTC
    const T: &str = "t=1792180800";

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_search_finds_by_designation_name_and_misspelling_and_checks_its_inputs() {
        let r = rig("search");
        let (s, _, v) = get(&r.app, "/api/sky/objects?q=m31").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["objects"][0]["id"], "dso:NGC 224");
        assert_eq!((v["objects"][0]["match"].clone(), v["objects"][0]["epoch"].clone()), (json!(0), json!("j2000")));
        assert_eq!(v["pack"]["version"], "test.1");
        assert_eq!(get(&r.app, "/api/sky/objects?q=Andromeda%20Gal").await.2["objects"][0]["id"], "dso:NGC 224");
        assert_eq!(get(&r.app, "/api/sky/objects?q=sirus").await.2["objects"][0]["id"], "star:32349");
        assert_eq!(get(&r.app, "/api/sky/objects?q=jupiter").await.2["objects"][0]["id"], "body:Jupiter");
        assert_eq!(get(&r.app, "/api/sky/objects?q=m&limit=2").await.2["objects"].as_array().unwrap().len(), 2);
        assert!(get(&r.app, "/api/sky/objects?q=m&kind=star").await.2["objects"].as_array().unwrap().iter().all(|o| o["group"] == "star"));
        assert_eq!(get(&r.app, "/api/sky/objects").await.2["objects"], json!([]));
        // text is cleaned: a control character and a direction mark do not change what is asked
        assert_eq!(get(&r.app, "/api/sky/objects?q=m%E2%80%AE31%07").await.2["objects"][0]["id"], "dso:NGC 224");
        // bounds
        let long = "a".repeat(65);
        for (uri, key) in [
            (format!("/api/sky/objects?q={long}"), "error.sky.bad_query"),
            ("/api/sky/objects?q=m&limit=0".into(), "error.sky.bad_limit"),
            ("/api/sky/objects?q=m&limit=201".into(), "error.sky.bad_limit"),
            ("/api/sky/objects?q=m&limit=x".into(), "error.sky.bad_limit"),
            ("/api/sky/objects?q=m&kind=A%20B".into(), "error.sky.bad_kind"),
        ] {
            let (s, _, v) = get(&r.app, &uri).await;
            assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!(key)), "{uri} {v}");
        }
        assert_eq!(get(&r.app, &format!("/api/sky/objects?q={}", "a".repeat(64))).await.0, StatusCode::OK);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn dark_nebulae_emission_regions_and_caldwell_numbers_are_found() {
        let r = rig("nebulae");
        let first = |q: &str| {
            let app = r.app.clone();
            let uri = format!("/api/sky/objects?q={}", q.replace(' ', "%20"));
            async move { get(&app, &uri).await.2["objects"][0].clone() }
        };
        let l = first("LDN 1622").await;
        assert_eq!((l["id"].clone(), l["kind"].clone(), l["mag"].clone(), l["opacity"].clone(), l["size_arcmin"].clone()), (json!("dso:LDN 1622"), json!("dark_nebula"), json!(null), json!(6), json!([23.6, 23.6])), "{l}");
        let rcw = first("RCW 38").await;
        assert_eq!((rcw["id"].clone(), rcw["kind"].clone(), rcw["mag"].clone()), (json!("dso:RCW 38"), json!("emission_nebula"), json!(null)), "{rcw}");
        assert!(rcw.get("opacity").is_none(), "only a dark nebula has an opacity: {rcw}");
        // the answer of any other object has no such key at all
        assert!(first("m31").await.get("opacity").is_none());
        for q in ["Caldwell 14", "C 14", "c14"] {
            let (_, _, v) = get(&r.app, &format!("/api/sky/objects?q={}", q.replace(' ', "%20"))).await;
            let ids: Vec<&str> = v["objects"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect();
            assert_eq!(ids, ["dso:C 14", "dso:NGC 869", "dso:NGC 884"], "{q}");
        }
        let (s, _, o) = get(&r.app, "/api/sky/objects/dso:LDN%201622").await;
        assert_eq!((s, o["object"]["opacity"].clone()), (StatusCode::OK, json!(6)), "{o}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn one_object_with_its_visibility_a_body_and_the_ids_that_are_not_objects() {
        let r = rig("object");
        let (s, _, v) = get(&r.app, &format!("/api/sky/objects/dso%3AM%2031?{SITE}&{T}")).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["object"]["id"], "dso:NGC 224", "another designation finds it; the id to keep is the pack's");
        let vis = &v["visibility"];
        assert_eq!(vis["state"], "crosses");
        let alt = vis["transit_alt_deg"].as_f64().unwrap();
        assert!((alt - 79.9).abs() < 0.3, "{alt}");
        assert_eq!(vis["curve"].as_array().unwrap().len(), 25);
        assert!(vis["dark_seconds"].as_i64().unwrap() > 3600);
        assert!(vis["sun"]["separation_deg"].as_f64().unwrap() > 90.0, "M 31 in October at night is far from the Sun");
        // a body: its place is of date, for this time and place
        let (s, _, v) = get(&r.app, &format!("/api/sky/objects/body%3AMoon?{SITE}&{T}")).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!((v["object"]["epoch"].clone(), v["object"]["ra_hours"].is_number()), (json!("date"), true));
        assert!(v["visibility"]["moon"]["separation_deg"].as_f64().unwrap() < 0.05);
        let (_, _, sun) = get(&r.app, &format!("/api/sky/objects/body%3ASun?{SITE}&{T}")).await;
        // the discs come from the ephemeris: about half a degree
        for (b, lo, hi) in [(&v, 29.0, 34.2), (&sun, 31.0, 33.0)] {
            let d = b["object"]["size_arcmin"][0].as_f64().unwrap();
            assert!((lo..hi).contains(&d) && b["object"]["size_arcmin"][1] == b["object"]["size_arcmin"][0], "{b}");
        }
        assert!(sun["visibility"]["sun"]["separation_deg"].as_f64().unwrap() < 0.05);
        // a star
        assert_eq!(get(&r.app, &format!("/api/sky/objects/star%3A91262?{SITE}&{T}")).await.2["object"]["name"], "Vega");
        // no site: the object, and a reason where the visibility would be
        let (s, _, v) = get(&r.app, "/api/sky/objects/star%3A91262").await;
        assert_eq!((s, v["visibility"].clone(), v["visibility_reason"].clone()), (StatusCode::OK, Value::Null, json!("no_site")));
        // what is not an object
        assert_eq!(get(&r.app, "/api/sky/objects/dso%3ANope").await.0, StatusCode::NOT_FOUND);
        let (s, _, v) = get(&r.app, "/api/sky/objects/user%3A5b0c1111-2222-4333-8444-555566667777").await;
        assert_eq!((s, v["key"].clone()), (StatusCode::NOT_FOUND, json!("error.sky.no_such_object")), "a user id is reserved and touches no file");
        let (s, _, v) = get(&r.app, "/api/sky/objects/..%2Fetc%2Fpasswd").await;
        assert!(s == StatusCode::BAD_REQUEST || s == StatusCode::NOT_FOUND, "{s} {v}");
        assert_eq!(get(&r.app, "/api/sky/objects/xyz%3A1").await.2["key"], "error.sky.bad_id");
        assert_eq!(get(&r.app, &format!("/api/sky/objects/dso%3AM%2031?{SITE}&t=-4000000000")).await.2["key"], "error.sky.bad_time", "a time a century away is refused");
        assert_eq!(get(&r.app, "/api/sky/objects/dso%3AM%2031?lat=51.5").await.0, StatusCode::BAD_REQUEST, "a latitude without a longitude");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_visibility_of_a_point_is_checked_and_needs_a_site_not_a_pack() {
        let r = rig_with("vis", false, SkyPool::new(POOL_THREADS, POOL_QUEUE));
        let (s, _, v) = get(&r.app, &format!("/api/sky/visibility?ra_hours=0.7123&dec_deg=41.269&{SITE}&{T}")).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["visibility"]["state"], "crosses");
        assert_eq!(v["point"]["epoch"], "j2000");
        let (s, _, v) = get(&r.app, "/api/sky/visibility?ra_hours=0.7&dec_deg=41").await;
        assert_eq!((s, v["key"].clone()), (StatusCode::CONFLICT, json!("error.sky.no_site")));
        for q in ["", "ra_hours=1", "dec_deg=1", "ra_hours=25&dec_deg=0", "ra_hours=1&dec_deg=91", "ra_hours=NaN&dec_deg=0", "ra_hours=inf&dec_deg=0", "ra_hours=x&dec_deg=0",
                  "ra_hours=1&dec_deg=1&limit_deg=90", "ra_hours=1&dec_deg=1&lat=91&lon=0", "ra_hours=1&dec_deg=1&lat=1&lon=181", "ra_hours=1&dec_deg=1&t=NaN"] {
            let (s, _, v) = get(&r.app, &format!("/api/sky/visibility?{SITE}&{q}")).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{q} {v}");
        }
        // a polar summer is said, not made up
        let (_, _, v) = get(&r.app, "/api/sky/visibility?ra_hours=0&dec_deg=80&lat=70&lon=20&t=1782043200&limit_deg=10").await;
        assert_eq!((v["visibility"]["astronomical_night"]["state"].clone(), v["visibility"]["dark_seconds"].clone()), (json!("always_above"), json!(0)));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_box_without_the_pack_says_no_sky_data_yet_and_a_damaged_pack_says_so_too() {
        let r = rig_with("nopack", false, SkyPool::new(POOL_THREADS, POOL_QUEUE));
        for uri in ["/api/sky/objects?q=m31", "/api/sky/objects/dso%3AM%2031"] {
            let (s, _, v) = get(&r.app, uri).await;
            assert_eq!((s, v["key"].clone(), v["pack"]["state"].clone()), (StatusCode::SERVICE_UNAVAILABLE, json!("error.sky.no_data"), json!("missing")), "{uri} {v}");
        }
        let (s, _, v) = get(&r.app, "/api/sky/setup").await;
        assert_eq!((s, v["pack"]["state"].clone()), (StatusCode::OK, json!("missing")));
        let _ = std::fs::remove_dir_all(&r.dir);

        let r = rig("damaged");
        let mut b = std::fs::read(r.dir.join("pack/objects.svo")).unwrap();
        b[30] ^= 0xFF;
        std::fs::write(r.dir.join("pack/objects.svo"), b).unwrap();
        let (s, _, v) = get(&r.app, "/api/sky/objects?q=m31").await;
        assert_eq!((s, v["key"].clone(), v["pack"]["state"].clone()), (StatusCode::SERVICE_UNAVAILABLE, json!("error.sky.data_damaged"), json!("damaged")), "{v}");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_setup_names_the_site_the_profile_and_what_the_optics_lack() {
        let r = rig("setup");
        let (s, _, v) = get(&r.app, "/api/sky/setup").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!((v["site"].clone(), v["field"].clone(), v["angle"]["source"].clone(), v["recording"].clone()), (Value::Null, Value::Null, json!("none"), json!(false)));
        assert!(v["field_missing"].as_array().unwrap().contains(&json!("camera")), "{v}");
        // no colour package on this box (the rig has no folder for it): a plain state, never an error
        assert_eq!(v["colour"], json!({ "state": "missing" }), "{v}");
        assert_eq!(v["deep"], json!({ "state": "missing" }), "{v}");
        assert!(v["profile"].is_string() && v["limit_deg"] == 30.0 && v["t"].as_i64().unwrap() > 1_700_000_000);
        r.h.call(crate::engine::Command::SetSite { latitude: 51.5, longitude: -0.1 }).await.unwrap();
        r.h.call(crate::engine::Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        let t0 = Instant::now();
        loop {
            let (_, _, v) = get(&r.app, "/api/sky/setup").await;
            if v["site"].is_object() && v["lst_hours"].is_number() {
                assert_eq!(v["site"]["lat_deg"], 51.5);
                break;
            }
            assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "the site never appeared: {v}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn framing_by_coordinates_and_by_id_with_the_optics_and_without() {
        let r = rig("framing");
        // no camera, no optics: 200, the field is null and says what is missing
        let (s, _, v) = get(&r.app, "/api/sky/framing?ra_hours=0.712&dec_deg=41.27&major_arcmin=190").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(v["field"].is_null() && v["verdict"].is_null() && v["corners"].is_null(), "{v}");
        assert!(v["field_missing"].as_array().unwrap().contains(&json!("focal_length")), "{v}");
        // bad input
        for u in ["/api/sky/framing", "/api/sky/framing?ra_hours=25&dec_deg=0", "/api/sky/framing?ra_hours=1&dec_deg=0&angle=400", "/api/sky/framing?ra_hours=1&dec_deg=0&parity=left", "/api/sky/framing?id=x"] {
            assert_eq!(get(&r.app, u).await.0, StatusCode::BAD_REQUEST, "{u}");
        }
        assert_eq!(get(&r.app, "/api/sky/framing?id=dso:Nothing%20Here").await.0, StatusCode::NOT_FOUND);
        // an object with a position, by id (the test pack's first object)
        let (_, _, f) = get(&r.app, "/api/sky/objects?q=m31").await;
        let id = f["objects"][0]["id"].as_str().unwrap().to_string();
        let (s, _, v) = get(&r.app, &format!("/api/sky/framing?id={}", id.replace(' ', "%20"))).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(v["object"]["ra_hours"].is_number(), "{v}");
        // a body has no position without a site; with one it is framed with the ephemeris's size
        assert_eq!(get(&r.app, "/api/sky/framing?id=body%3AMoon").await.0, StatusCode::BAD_REQUEST);
        r.h.call(crate::engine::Command::SetSite { latitude: 51.5, longitude: 0.0 }).await.unwrap();
        let t0 = Instant::now();
        loop {
            let (s, _, v) = get(&r.app, "/api/sky/framing?id=body%3AMoon").await;
            if s == StatusCode::OK {
                assert!((29.0..34.5).contains(&v["object"]["major_arcmin"].as_f64().unwrap()) && v["object"]["epoch"] == "date", "{v}");
                break;
            }
            assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "no frame: {v}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // a camera and optics: the simulator's frame at 1000 mm
        r.h.call(crate::engine::Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        r.h.call(crate::engine::Command::SetOptics { focal_length_mm: Some(1000.0), focal_multiplier: 1.0, pixel_size_um: Some(4.8), binning: 1 }).await.unwrap();
        let t0 = Instant::now();
        let v = loop {
            let (_, _, v) = get(&r.app, "/api/sky/framing?ra_hours=6&dec_deg=0&major_arcmin=20&pa_deg=35&angle=20").await;
            if v["field"].is_object() {
                break v;
            }
            assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "no field: {v}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let w = v["field"]["width_deg"].as_f64().unwrap();
        let (px, py) = (v["field"]["frame_px"][0].as_f64().unwrap(), v["field"]["frame_px"][1].as_f64().unwrap());
        // by hand: 2 atan(px * 4.8 um / 2 / 1000 mm)
        let by_hand = 2.0 * (px * 0.0048 / 2.0 / 1000.0).atan().to_degrees();
        assert!((w - by_hand).abs() < 0.001, "{w} vs {by_hand}");
        assert!((v["sampling_arcsec_px"].as_f64().unwrap() - 0.99).abs() < 0.001, "{v}");
        assert_eq!(v["angle"]["source"], "given");
        assert_eq!(v["angle"]["angle_deg"], 20.0);
        assert_eq!(v["object_angle_in_frame_deg"], 15.0);
        assert_eq!(v["corners"].as_array().unwrap().len(), 4);
        let short = (py * 0.0048 / 2.0 / 1000.0).atan().to_degrees() * 2.0 * 60.0;
        assert!((v["percent_of_short_side"].as_f64().unwrap() - 20.0 / short.min(w * 60.0) * 100.0).abs() < 0.2, "{v}");
        assert!(["fits", "too_big", "too_small"].contains(&v["verdict"].as_str().unwrap()));
        assert_eq!(v["verdict_key"], format!("sky.framing.{}", v["verdict"].as_str().unwrap()));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn every_sky_get_is_free_of_side_effects() {
        let r = rig("effects");
        r.h.call(crate::engine::Command::SetSite { latitude: 51.5, longitude: 0.0 }).await.unwrap();
        let snapshot = |dir: &std::path::Path| -> Vec<(String, Vec<u8>)> {
            let mut v = Vec::new();
            fn walk(p: &std::path::Path, base: &std::path::Path, v: &mut Vec<(String, Vec<u8>)>) {
                if let Ok(rd) = std::fs::read_dir(p) {
                    for e in rd.flatten() {
                        let path = e.path();
                        if path.is_dir() { walk(&path, base, v) } else { v.push((path.strip_prefix(base).unwrap().display().to_string(), std::fs::read(&path).unwrap_or_default())) }
                    }
                }
            }
            walk(dir, dir, &mut v);
            v.sort();
            v
        };
        let uris = ["/api/sky/objects?q=m31", "/api/sky/objects/dso%3AM%2031", "/api/sky/visibility?ra_hours=1&dec_deg=1", "/api/sky/setup", "/api/sky/objects/user%3Aabc"];
        for u in uris {
            let _ = get(&r.app, u).await;
        }
        // the engine writes its own files on its own clock: let it settle, then compare what the sky calls do over two rounds
        tokio::time::sleep(Duration::from_millis(500)).await;
        let before = snapshot(&r.dir);
        for _ in 0..2 {
            for u in uris {
                let _ = get(&r.app, u).await;
            }
        }
        assert_eq!(snapshot(&r.dir).iter().map(|(n, b)| (n.clone(), b.len())).collect::<Vec<_>>(), before.iter().map(|(n, b)| (n.clone(), b.len())).collect::<Vec<_>>(), "the state folder is the same after the sky was asked");
        // and a POST, PUT or DELETE to a sky route is not a route at all
        for m in ["POST", "PUT", "DELETE"] {
            let rq = axum::http::Request::builder().method(m).uri("/api/sky/objects").body(Body::empty()).unwrap();
            let s = r.app.clone().oneshot(rq).await.unwrap().status();
            assert!(s == StatusCode::METHOD_NOT_ALLOWED || s == StatusCode::NOT_FOUND, "{m} {s}");
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// Holds the pool's threads until `open` is called.
    struct Gate(std::sync::mpsc::Sender<()>, Arc<Mutex<std::sync::mpsc::Receiver<()>>>);
    fn gate() -> Gate {
        let (tx, rx) = std::sync::mpsc::channel();
        Gate(tx, Arc::new(Mutex::new(rx)))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_sky_queue_refuses_when_full() {
        // the pool alone: one thread, a queue of two
        let pool = SkyPool::new(1, 2);
        let g = gate();
        let mut held = Vec::new();
        for i in 0..3 {
            let rx = g.1.clone();
            held.push(pool.submit(move || { let _ = rx.lock().unwrap().recv(); }).expect("one running and two waiting fit"));
            if i == 0 {
                // the first job leaves the queue when the thread takes it: wait for that, or the queue would hold it and one more
                let t0 = Instant::now();
                while pool.running() != 1 {
                    assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        }
        assert_eq!(pool.submit(|| ()).err(), Some(Full), "the fourth finds no place");
        assert_eq!(pool.pending(), 3, "a refused job is not counted");
        for _ in 0..3 {
            g.0.send(()).unwrap();
        }
        for h in held {
            h.await.unwrap();
        }
        let t0 = Instant::now();
        while pool.pending() != 0 {
            assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(pool.submit(|| 7).is_ok(), "the places are free again");

        // and through the route: 429 with Retry-After and its key, then an answer once the pool is free
        let r = rig_with("full", true, SkyPool::new(1, 2));
        let g = gate();
        let mut held = Vec::new();
        for i in 0..3 {
            let rx = g.1.clone();
            held.push(r.sky.pool.submit(move || { let _ = rx.lock().unwrap().recv(); }).unwrap());
            if i == 0 {
                let t0 = Instant::now();
                while r.sky.pool.running() != 1 {
                    assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        }
        let (s, hd, v) = get(&r.app, &format!("/api/sky/visibility?ra_hours=3&dec_deg=3&{SITE}&{T}")).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::TOO_MANY_REQUESTS, json!("error.sky.busy")), "{v}");
        assert!(hd.contains_key(header::RETRY_AFTER));
        for _ in 0..3 {
            g.0.send(()).unwrap();
        }
        for h in held {
            h.await.unwrap();
        }
        let t0 = Instant::now();
        loop {
            let (s, _, _) = get(&r.app, &format!("/api/sky/visibility?ra_hours=3&dec_deg=3&{SITE}&{T}")).await;
            if s == StatusCode::OK {
                break;
            }
            assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
            assert!(t0.elapsed().as_secs_f64() < 10.0 * crate::engine::test_slack());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_cache_is_bounded_and_a_panic_in_the_maths_is_a_failed_answer_not_a_dead_pool() {
        let sky = Arc::new(Sky::new(Vec::new()));
        for i in 0..(CACHE_ENTRIES + 100) {
            let v = sky.run(format!("k{i}"), TTL_NOW, false, move |_| Ok(json!(i))).await.unwrap();
            assert_eq!(*v, json!(i));
        }
        assert_eq!(sky.cache_len(), CACHE_ENTRIES);
        let e = sky.run("boom".into(), TTL_NOW, false, |_| -> Result<Value, SkyError> { panic!("a bug in the maths") }).await;
        assert!(matches!(e, Err(SkyError::Failed)), "{e:?}");
        assert_eq!(*sky.run("after".into(), TTL_NOW, false, |_| Ok(json!("fine"))).await.unwrap(), json!("fine"), "the pool still works");
        assert!(sky.cache_get("boom").is_none(), "a failure is never cached");
    }

    async fn until_status(h: &crate::engine::Handle, what: &str, f: impl Fn(&crate::status::Status) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack() {
            if f(&h.status.borrow()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}");
    }

    fn bursts() -> crate::engine::Command {
        crate::engine::Command::CaptureBursts { name: Some("sky".into()), frames: Some(1_000_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }
    }

    /// Long exposures do not hold the sky: a recording in Still mode (short or long), a Video recording with exposures of a second or more, and a
    /// run of darks all answer new questions (the other way round: `during_a_recording_only_what_was_worked_out_before_is_answered`).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn long_exposures_do_not_hold_the_sky() {
        use crate::engine::Command;
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("long_exposures");
        r.h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until_status(&r.h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        let cases: [(&str, bool, f64, Command); 4] = [
            ("Still, long", true, 2_000_000.0, bursts()),
            ("Still, short", true, 5_000.0, bursts()),
            ("Video, long", false, 2_000_000.0, bursts()),
            ("darks", false, 100_000.0, Command::CaptureDarks { name: None, frames: Some(500) }),
        ];
        for (i, (what, still, us, start)) in cases.into_iter().enumerate() {
            r.h.call(Command::SetManualExposure { enabled: still }).await.unwrap();
            r.h.call(Command::SetControl { id: skyctl_core::camera::CTRL_EXPOSURE_US.into(), value: us }).await.unwrap();
            until_status(&r.h, what, |s| s.camera.as_ref().is_some_and(|c| c.manual_exposure == still && c.controls.iter().any(|k| k.id == skyctl_core::camera::CTRL_EXPOSURE_US && k.value == us))).await;
            r.h.call(start).await.unwrap();
            until_status(&r.h, what, |s| s.capture.state != "idle").await;
            let (s, _, v) = get(&r.app, &format!("/api/sky/visibility?ra_hours={i}&dec_deg=7&{SITE}&{T}")).await;
            assert_eq!(s, StatusCode::OK, "{what}: {v}");
            let (s, _, v) = get(&r.app, &format!("/api/sky/objects?q=m3{}", i + 1)).await;
            assert_eq!(s, StatusCode::OK, "{what}: {v}");
            assert_eq!(get(&r.app, "/api/sky/setup").await.2["recording"], false, "{what}");
            assert!(r.h.status.borrow().capture.state != "idle", "{what}: still running when asked");
            r.h.call(Command::CaptureStop).await.unwrap();
            until_status(&r.h, "idle", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn during_a_recording_only_what_was_worked_out_before_is_answered() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("recording");
        let known = format!("/api/sky/visibility?ra_hours=5&dec_deg=5&{SITE}&{T}");
        let new = format!("/api/sky/visibility?ra_hours=6&dec_deg=6&{SITE}&{T}");
        let known_search = "/api/sky/objects?q=m31";
        assert_eq!(get(&r.app, &known).await.0, StatusCode::OK);
        assert_eq!(get(&r.app, known_search).await.0, StatusCode::OK);
        r.h.call(crate::engine::Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until_status(&r.h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        r.h.call(bursts()).await.unwrap();
        until_status(&r.h, "a recording", |s| s.capture.state != "idle").await;
        let (s, hd, v) = get(&r.app, &new).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::SERVICE_UNAVAILABLE, json!("error.sky.waits_for_recording")), "{v}");
        assert!(hd.contains_key(header::RETRY_AFTER));
        assert_eq!(get(&r.app, &known).await.0, StatusCode::OK, "an answer worked out before is served");
        assert_eq!(get(&r.app, known_search).await.0, StatusCode::OK);
        assert_eq!(get(&r.app, "/api/sky/setup").await.2["recording"], true, "the setup does no sky maths and always answers");
        assert_eq!(r.sky.pool.pending(), 0, "nothing was queued during the recording");
        r.h.call(crate::engine::Command::CaptureStop).await.unwrap();
        until_status(&r.h, "idle", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
        assert_eq!(get(&r.app, &new).await.0, StatusCode::OK, "after the recording the new answer is worked out");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// The engine's turns, measured from outside: the age of its heartbeat, sampled while the sky is hammered.
    async fn hammer(r: &Rig, clients: usize, rounds: usize, first: usize) -> (f64, usize, usize, usize, u64) {
        let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
        let hb = r.h.heartbeat.clone();
        let sampler = tokio::spawn(async move {
            let mut worst = 0f64;
            while stopped.try_recv().is_err() {
                worst = worst.max(hb.age().as_secs_f64());
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            worst
        });
        // frames the camera delivered plus frames the recorder wrote: either one moving is the pipeline alive
        let progress = |h: &crate::engine::Handle| { let s = h.status.borrow(); s.camera.as_ref().map_or(0, |c| c.frames) + s.capture.done as u64 };
        let frames0 = progress(&r.h);
        let mut tasks = Vec::new();
        for c in 0..clients {
            let app = r.app.clone();
            tasks.push(tokio::spawn(async move {
                let mut out = (0usize, 0usize, 0usize);
                for k in first..first + rounds {
                    // every request is a different point (`first` moves on with each barrage, a slow machine needs several), so the cache absorbs nothing
                    let ra = ((c * 7 + k * 13) % 2400) as f64 / 100.0;
                    let dec = ((c * 31 + k * 17) % 160) as f64 - 80.0;
                    let uri = if k % 4 == 3 { format!("/api/sky/objects?q=m{}", c * 100_000 + k) } else { format!("/api/sky/visibility?ra_hours={ra}&dec_deg={dec}&{SITE}&{T}") };
                    match get(&app, &uri).await.0 {
                        StatusCode::OK => out.0 += 1,
                        StatusCode::TOO_MANY_REQUESTS => out.1 += 1,
                        StatusCode::SERVICE_UNAVAILABLE => out.2 += 1,
                        other => panic!("{uri}: {other}"),
                    }
                }
                out
            }));
        }
        let (mut ok, mut busy, mut waits) = (0, 0, 0);
        for t in tasks {
            let (a, b, c) = t.await.unwrap();
            ok += a;
            busy += b;
            waits += c;
        }
        let _ = stop.send(());
        let worst = sampler.await.unwrap();
        let frames1 = progress(&r.h);
        (worst, ok, busy, waits, frames1.saturating_sub(frames0))
    }

    /// The plan's "50-client test" (issue #655): fifty clients ask the sky as fast as they can while the simulated camera streams and records; the engine's
    /// loop is not delayed, the camera keeps delivering frames, and every answer is an answer, a 429 or a 503 (never a hang or a 5xx of another kind).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn fifty_clients_asking_the_sky_do_not_delay_the_engine_or_the_frames() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("fifty");
        r.h.call(crate::engine::Command::SetSite { latitude: 51.5, longitude: 0.0 }).await.unwrap();
        r.h.call(crate::engine::Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until_status(&r.h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        until_status(&r.h, "the site", |s| s.site.is_some()).await;
        let slack = crate::engine::test_slack();
        // 1. the camera streams, nothing records: the sky does real work on its pool. Fifty clients ask again and again until at least 5 frames went by (a
        // condition, not a time), so the engine is measured for as long as the barrage lasts
        let barrage = |rounds_of: usize, from: usize| {
            let r = &r;
            async move {
                let (mut worst, mut tot, mut frames, mut n) = (0f64, (0, 0, 0), 0u64, 0);
                let t0 = Instant::now();
                while frames < 5 {
                    assert!(t0.elapsed().as_secs_f64() < 60.0 * slack, "the pipeline made no progress under the barrage");
                    let (w, ok, busy, waits, f) = hammer(r, 50, rounds_of, from + n / 50).await;
                    worst = worst.max(w);
                    tot = (tot.0 + ok, tot.1 + busy, tot.2 + waits);
                    frames += f;
                    n += 50 * rounds_of;
                }
                (worst, tot, frames, n)
            }
        };
        let (worst, (ok, busy, waits), frames, n) = barrage(8, 0).await;
        eprintln!("streaming: engine worst turn {worst:.3} s, {ok} answered, {busy} refused 429, {waits} 503, {frames} frames");
        assert_eq!(ok + busy + waits, n, "every request got an answer");
        assert!(ok > 0, "the pool worked");
        assert_eq!(waits, 0, "nothing records yet");
        // the bound only ends a hung engine: a turn of the loop is milliseconds, and the sky's pool never holds the engine's locks
        assert!(worst < slack, "the engine's loop was delayed: {worst} s");
        assert_eq!(r.sky.pool.pending(), 0, "the pool drained");
        // 2. a recording: the sky answers from the cache only, and the recording runs on
        r.h.call(bursts()).await.unwrap();
        until_status(&r.h, "a recording", |s| s.capture.state != "idle").await;
        let (worst, (ok, busy, waits), frames, n) = barrage(8, 1_000_000).await;
        eprintln!("recording: engine worst turn {worst:.3} s, {ok} answered, {busy} refused 429, {waits} 503, {frames} frames");
        assert_eq!(ok + busy + waits, n);
        assert!(waits > n * 3 / 4, "a recording refuses new work: {waits} of {n}");
        assert!(worst < slack, "the engine's loop was delayed during the recording: {worst} s");
        assert!(r.h.status.borrow().capture.state != "idle", "the recording was never disturbed");
        r.h.call(crate::engine::Command::CaptureStop).await.unwrap();
        until_status(&r.h, "idle", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// Nothing of the engine names the sky (issue #655, "nothing of the sky in the engine"): the sky's maths and its pack are not reachable from the engine
    /// thread. The coordinate Go to of milestone I2 will take its precession from `skyctl-sky`'s apparent place, one line, and is then the one allowed name:
    /// add it here, with the file, when it exists.
    #[test]
    fn nothing_under_the_engine_names_the_sky() {
        fn walk(p: &std::path::Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let q = e.path();
                if q.is_dir() { walk(&q, out) } else if q.extension().is_some_and(|x| x == "rs") { out.push(q) }
            }
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![root.join("engine.rs")];
        walk(&root.join("engine"), &mut files);
        assert!(files.len() > 20);
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            for word in ["skyctl_sky", "skyapi", "SkyPool", "Catalogue"] {
                // the one allowed name (I2): the coordinate Go to's precession, `skyctl_sky::apparent::apparent_place`, one line of `goto_point.rs`
                if word == "skyctl_sky" && f.ends_with("goto_point.rs") {
                    assert_eq!(text.matches("skyctl_sky").count(), 1, "goto_point.rs may name skyctl_sky once, for the precession");
                    continue;
                }
                // #1395: the magnetic declination of the site is pure arithmetic of `skyctl_sky::magnetic` (no pool, no I/O), one line of `engine/publish.rs`
                if word == "skyctl_sky" && f.ends_with("engine/publish.rs") {
                    assert_eq!(text.replace("skyctl_sky::magnetic", "").matches("skyctl_sky").count(), 0, "publish.rs may name only skyctl_sky::magnetic");
                    continue;
                }
                // PA-3: the polar run's test scenarios build their sky positions with `skyctl_sky::setup` and `horizon` (test code, not the engine)
                if word == "skyctl_sky" && f.ends_with("scenarios/polar_run.rs") { continue; }
                // PA-2: the polar turn's planner is pure arithmetic of `skyctl_sky::polar` (no pool, no I/O) and its `Site`: these two paths only, in `engine/polar.rs`
                if word == "skyctl_sky" && f.ends_with("engine/polar.rs") {
                    let rest = text.replace("skyctl_sky::polar", "").replace("skyctl_sky::horizon::Site", "");
                    assert!(!rest.contains("skyctl_sky"), "engine/polar.rs may name only skyctl_sky::polar and skyctl_sky::horizon::Site");
                    continue;
                }
                assert!(!text.contains(word), "{} names {word}: the sky is not the engine's (issue #655)", f.display());
            }
        }
    }

    async fn put(app: &axum::Router, uri: &str, body: Value) -> (StatusCode, Value) {
        let req = axum::http::Request::put(uri).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(req).await.unwrap();
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 4_000_000).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_objects_place_comes_with_where_to_look_in_sixteen_points_and_fists() {
        let r = rig("look");
        let (s, _, v) = get(&r.app, &format!("/api/sky/visibility?ra_hours=5.588&dec_deg=-5.39&lat=51.5&lon=0&{T}")).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let now = &v["visibility"]["now"];
        let (alt, az) = (now["alt_deg"].as_f64().unwrap(), now["az_deg"].as_f64().unwrap());
        let l = &now["look"];
        assert_eq!(l["compass"], json!(skyctl_sky::look::compass_point(az)), "{now}");
        assert!(skyctl_sky::look::COMPASS.contains(&l["compass"].as_str().unwrap()));
        assert_eq!(l["level"], json!(skyctl_sky::look::look(alt, az).level.word()));
        if alt >= 10.0 && alt < 80.0 {
            assert_eq!(l["fists"], json!((alt / 10.0).round() as i64));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_night_has_altitude_samples_every_ten_minutes() {
        let r = rig("samples");
        let (s, _, v) = get(&r.app, "/api/sky/night?date=2026-10-15&lat=51.5&lon=0").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let sm = &v["samples"];
        assert_eq!(sm["step_s"], 600);
        for k in ["sun", "moon"] {
            assert_eq!(sm[k].as_array().unwrap().len(), 145, "{k}");
        }
        assert!(sm.get("target").is_none());
        // the Sun is up at noon and down at midnight (the samples start at the local noon)
        assert!(sm["sun"][0].as_f64().unwrap() > 10.0 && sm["sun"][72].as_f64().unwrap() < -20.0, "{}", sm["sun"]);
        let (_, _, w) = get(&r.app, "/api/sky/night?date=2026-10-15&lat=51.5&lon=0&ra_hours=0.712&dec_deg=41.27").await;
        assert_eq!(w["samples"]["target"].as_array().unwrap().len(), 145);
        assert_eq!(get(&r.app, "/api/sky/night?lat=51.5&lon=0&ra_hours=1").await.0, StatusCode::BAD_REQUEST);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn what_is_coming_is_offline_checked_and_filtered() {
        let r = rig("events");
        // 1 Jan 2024 00:00 UTC, 30 days: the full Moon of 25 January at 17:54 UTC is in it
        let (s, _, v) = get(&r.app, "/api/sky/events?from=1704067200&days=30&lat=51.5&lon=0").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let ev = v["events"].as_array().unwrap();
        let full = ev.iter().find(|e| e["kind"] == "moon_phase" && e["phase"] == "full").expect("a full Moon");
        assert!((full["t"].as_i64().unwrap() - 1706205240).abs() < 300, "{full}");
        assert!(full["alt_deg"].is_number() && full["t_local"].is_string());
        assert!(ev.windows(2).all(|w| w[0]["t"].as_i64() <= w[1]["t"].as_i64()));
        // the default is eight weeks, and a kind filter keeps only that kind
        let (_, _, d) = get(&r.app, "/api/sky/events?from=1704067200").await;
        assert_eq!(d["days"], 56);
        let (_, _, f) = get(&r.app, "/api/sky/events?from=1704067200&days=120&kinds=meteor_shower,solar_eclipse").await;
        assert!(f["events"].as_array().unwrap().iter().all(|e| e["kind"] == "meteor_shower" || e["kind"] == "solar_eclipse"));
        assert!(f["events"].as_array().unwrap().iter().any(|e| e["name"] == "quadrantids"));
        // the eclipse of 8 April 2024 is the tracker's own for the place: a site in the path or out of it says so
        let (_, _, e) = get(&r.app, "/api/sky/events?from=1712500000&days=10&kinds=solar_eclipse&lat=30&lon=-98").await;
        let x = &e["events"][0];
        assert_eq!((x["kind"].clone(), x["phase"].clone()), (json!("solar_eclipse"), json!("total")), "{e}");
        assert_eq!(x["here"]["visible"], true, "{x}");
        let (_, _, e2) = get(&r.app, "/api/sky/events?from=1712500000&days=10&kinds=solar_eclipse&lat=-35&lon=150").await;
        assert_eq!(e2["events"][0]["here"]["visible"], false, "{e2}");
        // no site: no heights
        let (_, _, n) = get(&r.app, "/api/sky/events?from=1704067200&days=10").await;
        assert!(n["events"][0].get("alt_deg").is_none() && n["site"].is_null());
        // checks
        for bad in ["kinds=nope", "days=0", "days=400", "from=-9999999999", "from=x"] {
            assert_eq!(get(&r.app, &format!("/api/sky/events?{bad}")).await.0, StatusCode::BAD_REQUEST, "{bad}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_overlay_route_names_jupiters_moons_for_the_planet_profile_only() {
        let r = rig("overlay");
        // not the planet profile: nothing to name, and it says so
        let (s, _, v) = get(&r.app, "/api/overlay").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(v["body"].is_null() && v["moons"].as_array().unwrap().is_empty());
        assert_eq!(v["chips"][0]["key"], "not_planet");
        let (s, _) = put(&r.app, "/api/profile", json!({ "id": "planet" })).await;
        assert_eq!(s, StatusCode::OK);
        until_status(&r.h, "the planet profile", |s| s.profile == "planet").await;
        // no Go to, no pointing: it asks
        let (_, _, v) = get(&r.app, "/api/overlay").await;
        assert!(v["body"].is_null() && v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "pick_body"), "{v}");
        // the person's pick: Jupiter's four moons, north assumed until something says otherwise
        let (_, _, v) = get(&r.app, "/api/overlay?body=jupiter&t=1792180800").await;
        assert_eq!((v["body"].clone(), v["body_source"].clone()), (json!("jupiter"), json!("person")), "{v}");
        let m = v["moons"].as_array().unwrap();
        assert_eq!(m.iter().map(|x| x["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Io", "Europa", "Ganymede", "Callisto"]);
        assert_eq!((v["orientation"]["source"].clone(), v["orientation"]["known"].clone()), (json!("assumed"), json!(false)));
        assert!(v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "north_assumed"));
        // the person's answer makes it known, and a mirror is kept
        let (_, _, v) = get(&r.app, "/api/overlay?body=jupiter&t=1792180800&top_pa_deg=30&mirrored=1").await;
        assert_eq!((v["orientation"]["source"].clone(), v["orientation"]["known"].clone(), v["orientation"]["mirrored"].clone()), (json!("person"), json!(true), json!(true)));
        assert!(!v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "north_assumed"));
        // Saturn's five moons with the rings' tilt, Mars' face; a planet without names yet says so; the Moon is not a planet here
        let (_, _, v) = get(&r.app, "/api/overlay?body=saturn&t=1792180800").await;
        let m = v["moons"].as_array().unwrap();
        assert_eq!(m.iter().map(|x| x["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Tethys", "Dione", "Rhea", "Titan", "Iapetus"], "{v}");
        assert!(v["rings"]["b_deg"].as_f64().unwrap().abs() < 30.0 && v["rings"]["outer_radii"].as_f64().unwrap() > 2.0, "{v}");
        assert!(m[3]["east_radii"].as_f64().unwrap().hypot(m[3]["north_radii"].as_f64().unwrap()) < 21.0, "Titan is within its orbit: {v}");
        // outside the years the fitted elements are good for: no names, and a chip says so
        let (_, _, v) = get(&r.app, "/api/overlay?body=saturn&t=2400000000").await;
        assert!(v["moons"].as_array().unwrap().is_empty() && v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "out_of_range"), "{v}");
        let (_, _, v) = get(&r.app, "/api/overlay?body=mars&t=1792180800&top_pa_deg=0").await;
        let mars = &v["mars"];
        assert!(mars["cm_west_deg"].as_f64().unwrap() >= 0.0 && mars["cm_west_deg"].as_f64().unwrap() < 360.0 && mars["tilt_deg"].as_f64().unwrap().abs() < 30.0, "{v}");
        assert!(mars["illuminated_pct"].as_f64().unwrap() > 70.0 && v["moons"].as_array().unwrap().is_empty(), "{v}");
        let (_, _, v) = get(&r.app, "/api/overlay?body=venus").await;
        assert!(v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "no_names_yet" && c["body"] == "venus"), "{v}");
        assert_eq!(get(&r.app, "/api/overlay?body=moon").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get(&r.app, "/api/overlay?body=nope").await.0, StatusCode::BAD_REQUEST);
        // a moon that is crossing the disc: the route says when it ends, a few hours at most
        let start = 1792180800.0;
        let t = (0..40_000).map(|i| start + i as f64 * 120.0).find(|t| skyctl_sky::galilean::seen(&skyctl_sky::galilean::positions(*t), 0).0 == skyctl_sky::galilean::Seen::Transit).expect("Io transits within 55 days");
        let (_, _, v) = get(&r.app, &format!("/api/overlay?body=jupiter&t={}", t as i64 + 300)).await;
        let ev = v["events"].as_array().unwrap().iter().find(|e| e["kind"] == "transit" && e["moon"] == "Io").expect("an Io transit event");
        let end = ev["ends_unix"].as_i64().unwrap();
        assert!(end > t as i64 + 300 && end < t as i64 + 6 * 3600, "{ev}");
        // the end is really the end: a few minutes later Io is not in front of the disc any more
        let g = skyctl_sky::galilean::positions(end as f64 + 180.0);
        assert_ne!(skyctl_sky::galilean::seen(&g, 0).0, skyctl_sky::galilean::Seen::Transit);
        // the simulator's moons follow the same ephemeris (north up, east on the left)
        let sim = crate::overlayapi::simulated_moons(t + 300.0);
        assert!(sim.len() <= 3, "a moon in front of the disc is not drawn: {sim:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_overlay_route_names_the_moons_features_once_north_is_known() {
        let r = rig("overlay-moon");
        let (s, _) = put(&r.app, "/api/profile", json!({ "id": "moon" })).await;
        assert_eq!(s, StatusCode::OK);
        until_status(&r.h, "the moon profile", |s| s.profile == "moon").await;
        // 2027-02-12 07:00 UTC, first quarter: without an orientation there are no names (a wrong name is worse than none) and the chip asks
        let t = 1_802_588_400;
        let (_, _, v) = get(&r.app, &format!("/api/overlay?t={t}")).await;
        assert_eq!((v["body"].clone(), v["body_source"].clone()), (json!("moon"), json!("profile")), "{v}");
        assert!(v["features"].as_array().unwrap().is_empty(), "{v}");
        assert!(v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "north_needed"), "{v}");
        // the person's answer: features on the near side, lit, the terminator's first, each a sky offset inside the disc
        let (_, _, v) = get(&r.app, &format!("/api/overlay?t={t}&top_pa_deg=0")).await;
        let f = v["features"].as_array().unwrap();
        assert!(f.len() > 20, "{v}");
        assert!(!v["chips"].as_array().unwrap().iter().any(|c| c["key"] == "north_needed"));
        let first_lit = f.iter().position(|x| x["state"] == "lit").expect("lit features beyond the terminator");
        assert!(f[..first_lit].iter().all(|x| x["state"] == "terminator"));
        for x in f {
            assert!(x["east_radii"].as_f64().unwrap().hypot(x["north_radii"].as_f64().unwrap()) <= 1.0001, "{x}");
            assert!(x["sun_alt_deg"].as_f64().unwrap() > 0.0, "{x}");
        }
        // first quarter: the lit half is the western one on the sky with north up, so the named features lie to the west (east < 0) of the terminator's band
        assert!(f.iter().filter(|x| x["state"] == "lit").all(|x| x["east_radii"].as_f64().unwrap() < 0.3), "the lit side is the west");
        let l = &v["libration"];
        assert!(l["b_deg"].as_f64().unwrap().abs() < 7.0 && l["l_deg"].as_f64().unwrap().abs() < 9.0, "{l}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_moon_route_names_what_the_terminator_crosses() {
        let r = rig("moon");
        // 1969-07-20 20:17 UTC (Apollo 11): JPL says the Sun was over 102.79 east, so the colongitude is 347.21
        let (s, _, v) = get(&r.app, "/api/sky/moon?t=-14182980&limit=60").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!((v["colongitude_deg"].as_f64().unwrap() - 347.21).abs() < 0.1, "{v}");
        let (s, _, v) = get(&r.app, "/api/sky/moon?t=1706205240&limit=8").await;
        assert_eq!(s, StatusCode::OK, "{v}");
        // full Moon of 25 Jan 2024: the colongitude is about 90
        assert!((v["colongitude_deg"].as_f64().unwrap() - 90.0).abs() < 9.0, "{v}");
        let (_, _, q) = get(&r.app, "/api/sky/moon?t=1705550000&limit=8").await; // first quarter, 18 Jan 2024
        assert!(q["colongitude_deg"].as_f64().unwrap() < 9.0 || q["colongitude_deg"].as_f64().unwrap() > 351.0, "{q}");
        assert_eq!(q["terminator"], "sunrise");
        let f = q["features"].as_array().unwrap();
        assert!(!f.is_empty() && f.len() <= 8);
        assert!(f.iter().all(|x| x["name"].is_string() && x["sun_alt_deg"].as_f64().unwrap() >= -2.0 && x["sun_alt_deg"].as_f64().unwrap() <= 12.0));
        assert!(q["source"].as_str().unwrap().contains("Gazetteer"));
        for bad in ["window_deg=0", "window_deg=31", "limit=0", "limit=61", "t=x", "t=-9999999999"] {
            assert_eq!(get(&r.app, &format!("/api/sky/moon?{bad}")).await.0, StatusCode::BAD_REQUEST, "{bad}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_sky_darkness_is_kept_and_not_set_ranks_exactly_as_before() {
        let r = rig("darkness");
        let q = "/api/sky/tonight?lat=40&lon=-100&date=2026-10-15&min_hours=0&min_alt_deg=10&limit=200";
        let (_, _, before) = get(&r.app, q).await;
        assert!(before["params"].get("sky").is_none(), "an unset sky leaves the answer as it was");
        let ids = |v: &Value| v["objects"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(ids(&before).len() >= 3, "{}", ids(&before).len());
        // not set, in every way of saying it
        let (_, _, a) = get(&r.app, &format!("{q}&darkness=unknown")).await;
        assert_eq!(a, before);
        let (s, d) = put(&r.app, "/api/sky/darkness", json!({ "level": "unknown" })).await;
        assert_eq!((s, d["set"].clone()), (StatusCode::OK, json!(false)), "{d}");
        assert_eq!(get(&r.app, q).await.2, before);
        // a city sky: kept, reported, and it can only lower an object, never raise it or drop it
        let (s, d) = put(&r.app, "/api/sky/darkness", json!({ "level": "city" })).await;
        assert_eq!((s, d["sky_mag_arcsec2"].clone()), (StatusCode::OK, json!(18.0)), "{d}");
        assert_eq!(get(&r.app, "/api/sky/darkness").await.2["level"], "city");
        let (_, _, city) = get(&r.app, q).await;
        assert_eq!(city["params"]["sky"]["level"], "city");
        assert!(before["objects"].as_array().unwrap().iter().all(|o| o.get("sky_penalty").is_none()), "an unset sky adds nothing to a row");
        let pen = |o: &Value| o["sky_penalty"].as_f64().unwrap();
        assert!(city["objects"].as_array().unwrap().iter().all(|o| (0.0..=1.0).contains(&pen(o))), "a set sky gives every row its penalty");
        let mut a1 = ids(&before);
        let mut a2 = ids(&city);
        a1.sort();
        a2.sort();
        assert_eq!(a1, a2, "the same objects, ranked differently");
        assert_eq!(city["total"], before["total"]);
        // a meter reading replaces the level
        let (s, d) = put(&r.app, "/api/sky/darkness", json!({ "level": "city", "sqm": 21.3 })).await;
        assert_eq!((s, d["sky_mag_arcsec2"].clone()), (StatusCode::OK, json!(21.3)));
        // refused
        for body in [json!({ "level": "Bortle 4" }), json!({}), json!({ "level": "dark", "sqm": 30 }), json!({ "level": "dark", "sqm": "x" })] {
            assert_eq!(put(&r.app, "/api/sky/darkness", body.clone()).await.0, StatusCode::BAD_REQUEST, "{body}");
        }
        assert_eq!(get(&r.app, &format!("{q}&darkness=murky")).await.0, StatusCode::BAD_REQUEST);
        // taking the setting away restores the old answer, byte for byte
        put(&r.app, "/api/sky/darkness", json!({ "level": "unknown" })).await;
        assert_eq!(get(&r.app, q).await.2, before);
    }
}
