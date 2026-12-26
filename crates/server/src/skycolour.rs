//! The colour sky picture on Windows (ADR 0089, addendum): Linux has it as the package `skyctl-sky-colour`; the Windows app downloads the same
//! files, as a zip from this repository's release, into `<state>/sky/colour/<version>/`, where `skyview.rs` looks. One code path for the
//! installer (`skyctl-server --fetch-sky-colour`) and for Settings, Sky (`/api/sky/colour`).
//!
//! The address, the size and the sha256 are the pin in `vendor/sky-colour-manifest.json`, compiled in: nothing else is ever unpacked. The zip is
//! fetched with `curl` (part of Windows 10 and later) into a `.part` file, checked, unpacked into a hidden folder and renamed, so a version folder
//! that exists is whole.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::api::AppState;

const MANIFEST: &str = include_str!("../../../vendor/sky-colour-manifest.json");
/// The most the unpacked files may take (the pinned pack is under 90 MB).
const MAX_UNPACKED: u64 = 200_000_000;

#[derive(Clone, Debug)]
pub struct Pin {
    pub version: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

impl Pin {
    pub fn shipped() -> Pin {
        let m: Value = serde_json::from_str(MANIFEST).expect("vendor/sky-colour-manifest.json");
        let text = |v: &Value| v.as_str().expect("vendor/sky-colour-manifest.json: a text is missing").to_string();
        let z = &m["windows_zip"];
        Pin {
            version: text(&m["version"]),
            url: format!("https://github.com/skyctl-space/skyctl/releases/download/{}/{}", text(&z["tag"]), text(&z["name"])),
            bytes: z["bytes"].as_u64().expect("vendor/sky-colour-manifest.json: windows_zip.bytes"),
            sha256: text(&z["sha256"]),
        }
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Fail {
    Cancelled,
    /// The server could not be reached, or the download stopped.
    Download,
    /// What arrived is not the pinned file.
    BadFile,
    Unpack,
    Disk,
}

impl Fail {
    fn key(self) -> Option<&'static str> {
        match self {
            Fail::Cancelled => None,
            Fail::Download => Some("error.sky.colour_download"),
            Fail::BadFile => Some("error.sky.colour_bad_file"),
            Fail::Unpack => Some("error.sky.colour_unpack"),
            Fail::Disk => Some("error.sky.colour_disk"),
        }
    }
}

/// What a download is doing, for its caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Downloading(u64),
    /// Held while a recording runs.
    Paused(u64),
    Unpacking,
}

pub struct Control<'a> {
    pub cancel: &'a AtomicBool,
    /// A recording runs: the download waits.
    pub busy: &'a dyn Fn() -> bool,
    pub progress: &'a dyn Fn(Progress),
    /// Let `curl` draw its own progress bar (the installer's console window).
    pub console: bool,
}

pub fn installed(root: &Path, version: &str) -> bool {
    root.join(version).join("manifest.json").is_file()
}

fn curl() -> Command {
    // by its full path on Windows: never a `curl.exe` that happens to sit in the current folder or on the person's PATH. It shares the server's
    // console (hidden when the app started it, the installer's window for `--fetch-sky-colour`), so it opens none of its own.
    #[cfg(windows)]
    {
        let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        Command::new(system.join("System32").join("curl.exe"))
    }
    #[cfg(not(windows))]
    Command::new("curl")
}

fn size_of(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn download(part: &Path, pin: &Pin, ctl: &Control) -> Result<(), Fail> {
    let proto = if cfg!(test) { "=file" } else { "=https" };
    loop {
        while (ctl.busy)() {
            (ctl.progress)(Progress::Paused(size_of(part)));
            if ctl.cancel.load(Ordering::SeqCst) {
                return Err(Fail::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if size_of(part) > pin.bytes {
            fs::remove_file(part).map_err(|_| Fail::Disk)?;
        }
        if size_of(part) == pin.bytes {
            return Ok(());
        }
        let mut c = curl();
        // https only, also after a redirect (GitHub sends the download on to its file host once), and no long chain of them
        c.args(["-f", "-L", "--proto", proto, "--proto-redir", proto, "--max-redirs", "3", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60", "-C", "-", "--max-filesize"]).arg(pin.bytes.to_string());
        c.arg(if ctl.console { "--progress-bar" } else { "-sS" }).arg("-o").arg(part).arg(&pin.url).stdin(Stdio::null()).stdout(Stdio::null());
        if !ctl.console {
            c.stderr(Stdio::null());
        }
        let mut child = c.spawn().map_err(|e| {
            log::warn!("sky colour: curl cannot be run: {e}");
            Fail::Download
        })?;
        let held = loop {
            match child.try_wait() {
                Ok(Some(st)) if st.success() => return Ok(()),
                Ok(Some(st)) => {
                    log::warn!("sky colour: curl ended with {st}");
                    return Err(Fail::Download);
                }
                Ok(None) => {
                    let cancelled = ctl.cancel.load(Ordering::SeqCst);
                    if cancelled || (ctl.busy)() {
                        let _ = child.kill();
                        let _ = child.wait();
                        break !cancelled;
                    }
                    (ctl.progress)(Progress::Downloading(size_of(part)));
                    std::thread::sleep(Duration::from_millis(300));
                }
                Err(_) => return Err(Fail::Download),
            }
        };
        if !held {
            return Err(Fail::Cancelled);
        }
    }
}

fn sha256_of(p: &Path) -> std::io::Result<String> {
    let mut h = Sha256::new();
    let mut f = fs::File::open(p)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        h.update(&buf[..n]);
    }
}

/// Unpacks `<version>/...` of the zip into `into`. Only the names the server would serve (and the copyright text) are written, so no entry can
/// leave the folder; a zip with anything else is refused whole.
fn unpack(zip: &Path, into: &Path, version: &str, cancel: &AtomicBool) -> Result<(), Fail> {
    let file = fs::File::open(zip).map_err(|_| Fail::Disk)?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|_| Fail::Unpack)?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        if cancel.load(Ordering::SeqCst) {
            return Err(Fail::Cancelled);
        }
        let entry = archive.by_index(i).map_err(|_| Fail::Unpack)?;
        let name = entry.name().to_string();
        if entry.is_dir() {
            continue;
        }
        let parts: Vec<&str> = name.strip_prefix(version).and_then(|r| r.strip_prefix('/')).ok_or(Fail::Unpack)?.split('/').collect();
        if !(parts == ["COPYRIGHT.txt"] || crate::skyview::colour_path(&parts).is_some()) {
            return Err(Fail::Unpack);
        }
        let dest = parts.iter().fold(into.to_path_buf(), |p, part| p.join(part));
        fs::create_dir_all(dest.parent().ok_or(Fail::Unpack)?).map_err(|_| Fail::Disk)?;
        let mut out = fs::File::create(&dest).map_err(|_| Fail::Disk)?;
        total += std::io::copy(&mut entry.take(MAX_UNPACKED + 1 - total), &mut out).map_err(|_| Fail::Disk)?;
        if total > MAX_UNPACKED {
            return Err(Fail::Unpack);
        }
    }
    if into.join("manifest.json").is_file() { Ok(()) } else { Err(Fail::Unpack) }
}

/// Downloads, checks and installs the pinned picture into `root/<version>/`; other versions there are removed afterwards. Nothing to do when it is
/// installed already.
pub fn fetch(root: &Path, pin: &Pin, ctl: &Control) -> Result<(), Fail> {
    if installed(root, &pin.version) {
        return Ok(());
    }
    fs::create_dir_all(root).map_err(|_| Fail::Disk)?;
    let part = root.join(format!(".{}.zip.part", pin.version));
    let tmp = root.join(format!(".{}.tmp", pin.version));
    let result = (|| {
        download(&part, pin, ctl)?;
        (ctl.progress)(Progress::Unpacking);
        if size_of(&part) != pin.bytes || sha256_of(&part).map_err(|_| Fail::Disk)? != pin.sha256 {
            let _ = fs::remove_file(&part);
            return Err(Fail::BadFile);
        }
        let _ = fs::remove_dir_all(&tmp);
        unpack(&part, &tmp, &pin.version, ctl.cancel)?;
        let dest = root.join(&pin.version);
        let _ = fs::remove_dir_all(&dest);
        // Windows: a virus scanner may hold a file just written for a moment
        for left in (0..10).rev() {
            match fs::rename(&tmp, &dest) {
                Ok(()) => break,
                Err(_) if left > 0 => std::thread::sleep(Duration::from_millis(500)),
                Err(_) => return Err(Fail::Disk),
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    match result {
        Ok(()) => {
            let _ = fs::remove_file(&part);
            for e in fs::read_dir(root).into_iter().flatten().flatten() {
                if e.file_name().to_str() != Some(pin.version.as_str()) {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
            Ok(())
        }
        Err(e) => {
            // a download that stopped is continued the next time; one the person cancelled is not kept
            if e == Fail::Cancelled {
                let _ = fs::remove_file(&part);
            }
            Err(e)
        }
    }
}

/// `skyctl-server --fetch-sky-colour`: what the installer runs, in a console window of its own. Exit code 0 when the picture is there.
#[cfg(windows)]
pub fn fetch_in_console(root: &Path) -> i32 {
    let pin = Pin::shipped();
    println!("SkyCtl: downloading the colour sky picture ({} MB).\nClose this window to skip it: Settings, Sky can download it later.\n", pin.bytes / 1_000_000);
    let ctl = Control { cancel: &AtomicBool::new(false), busy: &|| false, progress: &|p| if p == Progress::Unpacking { println!("\nUnpacking...") }, console: true };
    match fetch(root, &pin, &ctl) {
        Ok(()) => 0,
        Err(e) => {
            println!("The colour sky picture was not installed ({e:?}).");
            1
        }
    }
}

// ------------------------------------------------------------------ Settings, Sky

#[derive(Default)]
struct Job {
    running: bool,
    progress: Option<Progress>,
    error: Option<&'static str>,
}

/// The download Settings starts. The default has no folder: it offers nothing.
pub struct SkyColour {
    root: Option<PathBuf>,
    pin: Pin,
    job: Arc<Mutex<Job>>,
    cancel: Arc<AtomicBool>,
}

impl Default for SkyColour {
    fn default() -> Self {
        SkyColour { root: None, pin: Pin::shipped(), job: Default::default(), cancel: Default::default() }
    }
}

fn lock(job: &Mutex<Job>) -> std::sync::MutexGuard<'_, Job> {
    job.lock().unwrap_or_else(|e| e.into_inner())
}

impl SkyColour {
    /// `root` is `<state>/sky/colour`.
    pub fn new(root: PathBuf) -> Self {
        SkyColour { root: Some(root), ..Default::default() }
    }

    fn running(&self) -> bool {
        lock(&self.job).running
    }

    fn state(&self) -> Value {
        let Some(root) = &self.root else { return json!({ "available": false }) };
        // the highest version folder in the state folder
        let present = fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.path().join("manifest.json").is_file()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).max();
        let job = lock(&self.job);
        let (phase, done, paused) = match job.progress.filter(|_| job.running) {
            Some(Progress::Downloading(n)) => ("downloading", n, false),
            Some(Progress::Paused(n)) => ("downloading", n, true),
            Some(Progress::Unpacking) => ("unpacking", self.pin.bytes, false),
            None => ("idle", 0, false),
        };
        let error = job.error.map(|key| json!({ "key": key, "params": {}, "text": crate::msg::keyed(key, &[]) }));
        json!({
            "available": true, "installed": present, "latest": installed(root, &self.pin.version), "version": self.pin.version,
            "total_bytes": self.pin.bytes, "done_bytes": done, "phase": phase, "paused": paused, "error": error,
        })
    }

    fn start(&self, busy: impl Fn() -> bool + Send + 'static) {
        let Some(root) = self.root.clone() else { return };
        let mut job = lock(&self.job);
        if job.running {
            return;
        }
        *job = Job { running: true, progress: Some(Progress::Downloading(0)), error: None };
        self.cancel.store(false, Ordering::SeqCst);
        let (pin, shared, cancel) = (self.pin.clone(), self.job.clone(), self.cancel.clone());
        let spawned = std::thread::Builder::new().name("sky-colour".into()).spawn(move || {
            let ctl = Control { cancel: &cancel, busy: &busy, progress: &|p| lock(&shared).progress = Some(p), console: false };
            let result = fetch(&root, &pin, &ctl);
            if let Err(e) = result {
                log::warn!("sky colour: not installed: {e:?}");
            }
            *lock(&shared) = Job { running: false, progress: None, error: result.err().and_then(Fail::key) };
        });
        if spawned.is_err() {
            *job = Job { running: false, progress: None, error: Fail::Disk.key() };
        }
    }
}

fn recording(st: &AppState) -> bool {
    matches!(st.engine.status.borrow().capture.state, "sequence" | "bursts")
}

/// Why this box does not download or remove the picture here and now.
fn refused(st: &AppState) -> Option<Response> {
    let deny = |status, key| Some(crate::access_http::deny(status, key, &[]));
    if st.opts.desktop().is_none() || st.opts.colour.root.is_none() {
        return deny(StatusCode::NOT_IMPLEMENTED, "error.sky.colour_linux");
    }
    if recording(st) {
        return deny(StatusCode::CONFLICT, "error.sky.colour_recording");
    }
    None
}

fn answer(st: &AppState) -> Response {
    let state = if st.opts.desktop().is_some() { st.opts.colour.state() } else { json!({ "available": false }) };
    Json(state).into_response()
}

pub async fn get(State(st): State<AppState>) -> Response {
    answer(&st)
}

pub async fn download_start(State(st): State<AppState>) -> Response {
    if let Some(no) = refused(&st) {
        return no;
    }
    let status = st.engine.status.clone();
    st.opts.colour.start(move || matches!(status.borrow().capture.state, "sequence" | "bursts"));
    answer(&st)
}

pub async fn download_cancel(State(st): State<AppState>) -> Response {
    st.opts.colour.cancel.store(true, Ordering::SeqCst);
    answer(&st)
}

pub async fn remove(State(st): State<AppState>) -> Response {
    if let Some(no) = refused(&st) {
        return no;
    }
    if st.opts.colour.running() {
        return crate::access_http::deny(StatusCode::CONFLICT, "error.sky.colour_running", &[]);
    }
    let Some(root) = st.opts.colour.root.clone() else { return answer(&st) };
    match tokio::task::spawn_blocking(move || fs::remove_dir_all(root)).await {
        Ok(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => crate::access_http::deny(StatusCode::INTERNAL_SERVER_ERROR, "error.sky.colour_disk", &[]),
        _ => answer(&st),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const V: &str = "0.0.1";

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-colour-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A zip of these entries in `dir`, and the pin that matches it.
    fn zipped(dir: &Path, entries: &[&str]) -> Pin {
        let path = dir.join("pack.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for name in entries {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(name.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let url = format!("file:///{}", path.to_string_lossy().replace('\\', "/").replace(' ', "%20").trim_start_matches('/'));
        Pin { version: V.into(), url, bytes: size_of(&path), sha256: sha256_of(&path).unwrap() }
    }

    fn run(root: &Path, pin: &Pin) -> Result<(), Fail> {
        fetch(root, pin, &Control { cancel: &AtomicBool::new(false), busy: &|| false, progress: &|_| {}, console: false })
    }

    #[test]
    fn the_shipped_pin_names_the_zip_of_our_own_release() {
        let p = Pin::shipped();
        assert!(p.url.starts_with("https://github.com/skyctl-space/skyctl/releases/download/sky-colour-") && p.url.ends_with("_windows.zip"), "{}", p.url);
        assert!(p.sha256.len() == 64 && p.bytes > 50_000_000);
    }

    #[test]
    fn the_pinned_zip_is_installed_and_an_older_version_goes() {
        let dir = folder("ok");
        let root = dir.join("colour");
        fs::create_dir_all(root.join("0.0.0")).unwrap();
        let tile = format!("{V}/Norder3/Dir0/Npix7.webp");
        let pin = zipped(&dir, &[&format!("{V}/manifest.json"), &tile, &format!("{V}/COPYRIGHT.txt")]);
        run(&root, &pin).unwrap();
        assert_eq!(fs::read_to_string(root.join(&tile)).unwrap(), tile);
        let left: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, [std::ffi::OsString::from(V)]);
        // installed: nothing is fetched again, whatever the address says
        run(&root, &Pin { url: "file:///nowhere".into(), ..pin }).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_the_pinned_one_or_leaves_the_folder_installs_nothing() {
        let dir = folder("bad");
        let root = dir.join("colour");
        let manifest = format!("{V}/manifest.json");
        let good = zipped(&dir, &[&manifest]);
        assert_eq!(run(&root, &Pin { sha256: "0".repeat(64), ..good.clone() }), Err(Fail::BadFile));
        assert_eq!(run(&root, &Pin { bytes: good.bytes + 1, ..good.clone() }), Err(Fail::BadFile));
        for bad in [format!("{V}/../evil"), "../evil".into(), format!("{V}/Norder3/Dir0/evil.exe"), "other/manifest.json".into()] {
            let pin = zipped(&dir, &[&manifest, &bad]);
            assert_eq!(run(&root, &pin), Err(Fail::Unpack), "{bad}");
            assert!(!installed(&root, V) && !dir.join("evil").exists() && !root.join("evil").exists(), "{bad}");
            let _ = fs::remove_file(root.join(format!(".{V}.zip.part")));
        }
        assert_eq!(run(&root, &Pin { url: "file:///nowhere/at/all".into(), ..good }), Err(Fail::Download));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancel_keeps_nothing() {
        let dir = folder("cancel");
        let pin = zipped(&dir, &[&format!("{V}/manifest.json")]);
        let root = dir.join("colour");
        let ctl = Control { cancel: &AtomicBool::new(true), busy: &|| true, progress: &|_| {}, console: false };
        assert_eq!(fetch(&root, &pin, &ctl), Err(Fail::Cancelled));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn off_windows_the_picture_is_the_packages_business() {
        use tower::ServiceExt;
        let dir = folder("api");
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        for windows in [false, true] {
            let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
            let opts = crate::api::Options { windows, colour: Arc::new(SkyColour::new(dir.join("state").join("colour"))), ..Default::default() };
            let app = crate::api::router(AppState { engine: h, storage: storage.clone(), stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
            let call = |method: &str| {
                let req = axum::http::Request::builder().method(method).uri("/api/sky/colour").body(axum::body::Body::empty()).unwrap();
                let app = app.clone();
                async move {
                    let r = app.oneshot(req).await.unwrap();
                    let status = r.status().as_u16();
                    let body = axum::body::to_bytes(r.into_body(), 100_000).await.unwrap();
                    (status, serde_json::from_slice::<Value>(&body).unwrap())
                }
            };
            let (status, v) = call("GET").await;
            assert_eq!((status, v["available"].as_bool()), (200, Some(windows)), "{v}");
            let (status, v) = call("DELETE").await;
            assert_eq!(status, if windows { 200 } else { 501 }, "{v}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
