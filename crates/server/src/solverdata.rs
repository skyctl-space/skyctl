//! The index files that plate solving needs (astrometry.net's 4200 series, built from 2MASS): which ones this telescope needs, and a background
//! downloader that can be stopped, restarted and interrupted at any point.
//!
//! The index files come in bands: each band holds star patterns ("quads") of a range of sizes, and a picture is solved by patterns that fit
//! inside it. A longer focal length means a smaller field, so it needs the smaller bands, which are much bigger to store (the full sky of the
//! smallest band is 14 GB). The user says the longest focal length they care about and how much storage they can give; [`plan`] chooses the bands.
//!
//! Files are downloaded one at a time to `<name>.part` with `curl -C -` (continuing where it stopped) and renamed when complete, so a file that
//! exists under its own name is whole. The download pauses (and stops using the disk and the network) while a recording runs.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const BASE_URL: &str = "https://data.astrometry.net/4200";

/// One band of the 4200 series.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub series: u16,
    /// The pattern sizes in arcminutes.
    pub lo: f64,
    pub hi: f64,
    /// Files for the whole sky (48, 12 or 1) and their total size in bytes.
    pub tiles: u8,
    pub bytes: u64,
}

/// From data.astrometry.net/4200 (sizes of the whole sky, rounded).
pub const BANDS: [Band; 10] = [
    Band { series: 4200, lo: 2.0, hi: 2.8, tiles: 48, bytes: 14_220_000_000 },
    Band { series: 4201, lo: 2.8, hi: 4.0, tiles: 48, bytes: 9_250_000_000 },
    Band { series: 4202, lo: 4.0, hi: 5.6, tiles: 48, bytes: 5_060_000_000 },
    Band { series: 4203, lo: 5.6, hi: 8.0, tiles: 48, bytes: 2_630_000_000 },
    Band { series: 4204, lo: 8.0, hi: 11.0, tiles: 48, bytes: 1_310_000_000 },
    Band { series: 4205, lo: 11.0, hi: 16.0, tiles: 12, bytes: 660_000_000 },
    Band { series: 4206, lo: 16.0, hi: 22.0, tiles: 12, bytes: 330_000_000 },
    Band { series: 4207, lo: 22.0, hi: 30.0, tiles: 12, bytes: 170_000_000 },
    Band { series: 4208, lo: 30.0, hi: 44.0, tiles: 1, bytes: 82_000_000 },
    Band { series: 4209, lo: 44.0, hi: 60.0, tiles: 1, bytes: 40_000_000 },
];

/// The file names of a band: `index-4203-07.fits` for 48 or 12 tiles, `index-4208.fits` for one.
pub fn files_of(b: &Band) -> Vec<String> {
    if b.tiles <= 1 { vec![format!("index-{}.fits", b.series)] } else { (0..b.tiles).map(|i| format!("index-{}-{i:02}.fits", b.series)).collect() }
}

/// The height of the picture in arcminutes for a sensor of `sensor_height_mm` behind `focal_length_mm`.
pub fn field_arcmin(focal_length_mm: f64, sensor_height_mm: f64) -> f64 {
    206_264.8 * sensor_height_mm / focal_length_mm / 60.0
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct SolverSettings {
    /// The longest focal length (mm, with any Barlow) that plate solving should work at: it sets the smallest field.
    pub max_focal_length_mm: f64,
    /// The most storage (GB) the index files may take.
    pub max_storage_gb: f64,
    /// Height of the camera's sensor in mm, for the field size when no camera is open (the ASI533 is 11.3).
    pub sensor_height_mm: f64,
}

impl Default for SolverSettings {
    fn default() -> Self { SolverSettings { max_focal_length_mm: 3000.0, max_storage_gb: 10.0, sensor_height_mm: 11.3 } }
}

impl SolverSettings {
    /// Keeps the numbers in a sane range.
    pub fn clamped(mut self) -> Self {
        self.max_focal_length_mm = self.max_focal_length_mm.clamp(100.0, 20_000.0);
        self.max_storage_gb = self.max_storage_gb.clamp(0.1, 200.0);
        self.sensor_height_mm = self.sensor_height_mm.clamp(1.0, 60.0);
        self
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct Plan {
    /// The smallest picture the longest focal length gives, in arcminutes.
    pub field_arcmin: f64,
    /// The bands to install, largest patterns first, and what they take.
    pub series: Vec<u16>,
    pub bytes: u64,
    /// What this field size would like, within no limit on storage.
    pub recommended_series: Vec<u16>,
    pub recommended_bytes: u64,
    /// The storage limit leaves out bands that would help.
    pub limited: bool,
}

/// The bands for a field of `field_arcmin`: those with patterns that fit inside the picture (the lower size at most the field's) and are not
/// much smaller than it (the upper size at least a quarter of it), largest patterns first, as many as `budget_bytes` allows (a band that
/// does not fit is skipped and a cheaper one after it may still be taken). Every band wider than the field is cheaper than the wanted ones
/// and is added after them when there is room, so the plan has no gap between its smaller and its widest bands.
pub fn plan(field_arcmin: f64, budget_bytes: u64) -> Plan {
    let mut want: Vec<Band> = BANDS.iter().copied().filter(|b| b.lo <= field_arcmin && b.hi >= field_arcmin / 4.0).collect();
    want.sort_by(|a, b| b.hi.partial_cmp(&a.hi).unwrap());
    let recommended_bytes: u64 = want.iter().map(|b| b.bytes).sum();
    let mut taken: Vec<Band> = Vec::new();
    let mut used = 0u64;
    for b in &want {
        if used + b.bytes <= budget_bytes { used += b.bytes; taken.push(*b); }
    }
    // the cheaper bands with patterns wider than the field (every one of them, so the plan has no gap between its smaller and its wider
    // bands: 4204 was skipped at a 7.2' field), the nearest first, when there is room
    for b in BANDS.iter().filter(|b| b.lo > field_arcmin) {
        if used + b.bytes <= budget_bytes { used += b.bytes; taken.push(*b); }
    }
    let mut series: Vec<u16> = taken.iter().map(|b| b.series).collect();
    series.sort_unstable();
    let mut rec: Vec<u16> = want.iter().map(|b| b.series).collect();
    rec.sort_unstable();
    Plan { field_arcmin, limited: want.iter().any(|b| !series.contains(&b.series)), series, bytes: used, recommended_series: rec, recommended_bytes }
}

/// What is installed: the bands found in `dirs`, with the files and bytes of each.
#[derive(Clone, Debug, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct Installed {
    pub series: u16,
    pub files: u32,
    pub of: u32,
    pub bytes: u64,
}

pub fn installed(dirs: &[PathBuf]) -> Vec<Installed> {
    let mut out: Vec<Installed> = Vec::new();
    for b in BANDS {
        let names = files_of(&b);
        let (mut files, mut bytes) = (0u32, 0u64);
        for n in &names {
            if let Some(m) = dirs.iter().filter_map(|d| std::fs::metadata(d.join(n)).ok()).find(|m| m.is_file()) { files += 1; bytes += m.len(); }
        }
        if files > 0 { out.push(Installed { series: b.series, files, of: names.len() as u32, bytes }); }
    }
    out
}

/// Bands that are installed whole.
pub fn complete_series(inst: &[Installed]) -> Vec<u16> {
    inst.iter().filter(|i| i.files == i.of).map(|i| i.series).collect()
}

/// Can a picture of `field_arcmin` be solved with what is installed? Some installed band must hold patterns that fit it and are not much smaller than
/// it (any tile of it: a band with only some tiles solves only where they are).
pub fn covers(inst: &[Installed], field_arcmin: f64) -> bool {
    inst.iter().any(|i| BANDS.iter().any(|b| b.series == i.series && b.lo <= field_arcmin && b.hi >= field_arcmin / 4.0))
}

/// Writes the solver's configuration: the folder of ours and any index folders already on the system (Debian's `astrometry-data-*` packages).
pub fn write_config(dir: &Path, extra: &[PathBuf]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let mut text = String::from("# written by SkyCtl\n");
    text.push_str(&format!("add_path {}\n", dir.display()));
    for e in extra.iter().filter(|e| e.is_dir() && e.as_path() != dir) { text.push_str(&format!("add_path {}\n", e.display())); }
    text.push_str("autoindex\n");
    let f = dir.join("astrometry.cfg");
    std::fs::write(&f, text)?;
    Ok(f)
}

/// The system's own index folders, where `apt install astrometry-data-...` puts them.
pub fn system_dirs() -> Vec<PathBuf> {
    vec![PathBuf::from("/usr/share/astrometry"), PathBuf::from("/usr/local/astrometry/data")]
}

// ---- the downloader ----

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct DownloadState {
    pub running: bool,
    /// Waiting because a recording runs.
    pub paused: bool,
    pub file: Option<String>,
    pub files_done: u32,
    pub files_total: u32,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub error: Option<String>,
    /// Everything planned is installed.
    pub finished: bool,
}

pub struct Downloader {
    state: Arc<Mutex<DownloadState>>,
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Free space on the disk holding `dir`, bytes.
#[cfg(not(unix))]
pub fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}

#[cfg(unix)]
pub fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

/// Space left alone on the disk, whatever the settings say.
const RESERVE_BYTES: u64 = 2_000_000_000;

impl Downloader {
    pub fn new() -> Self {
        Downloader { state: Arc::new(Mutex::new(DownloadState::default())), stop: Arc::new(AtomicBool::new(false)), pause: Arc::new(AtomicBool::new(false)), thread: None }
    }

    pub fn state(&self) -> DownloadState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Hold the download (a recording runs) or let it go on.
    pub fn set_paused(&self, paused: bool) {
        self.pause.store(paused, Ordering::SeqCst);
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.running = false;
        s.paused = false;
        s.file = None;
    }

    /// Starts (or restarts) the download of the planned bands into `dir`, from `base` (an https URL, or a file:// folder in tests). A download already
    /// running is left alone. Files already there (or in one of `also_in`, such as Debian's own index folders) are skipped; partial ones continue.
    pub fn start(&mut self, dir: &Path, series: &[u16], base: &str, also_in: &[PathBuf]) {
        if self.running() { return; }
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        self.stop.store(false, Ordering::SeqCst);
        let bands: Vec<Band> = BANDS.iter().copied().filter(|b| series.contains(&b.series)).collect();
        let files: Vec<(String, u64)> = bands.iter().flat_map(|b| { let n = files_of(b); let each = b.bytes / n.len() as u64; n.into_iter().map(move |f| (f, each)) }).collect();
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            *s = DownloadState { running: true, files_total: files.len() as u32, bytes_total: files.iter().map(|f| f.1).sum(), ..Default::default() };
        }
        let (state, stop, pause) = (self.state.clone(), self.stop.clone(), self.pause.clone());
        let (dir, base, also_in) = (dir.to_path_buf(), base.trim_end_matches('/').to_string(), also_in.to_vec());
        self.thread = std::thread::Builder::new().name("solver-data".into()).spawn(move || run(dir, also_in, base, files, state, stop, pause)).ok();
    }
}

fn set(state: &Arc<Mutex<DownloadState>>, f: impl FnOnce(&mut DownloadState)) {
    f(&mut state.lock().unwrap_or_else(|e| e.into_inner()));
}

fn run(dir: PathBuf, also_in: Vec<PathBuf>, base: String, files: Vec<(String, u64)>, state: Arc<Mutex<DownloadState>>, stop: Arc<AtomicBool>, pause: Arc<AtomicBool>) {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        set(&state, |s| { s.running = false; s.error = Some(format!("cannot create {}: {e}", dir.display())); });
        return;
    }
    let (mut done_files, mut done_bytes) = (0u32, 0u64);
    for (name, approx) in &files {
        if stop.load(Ordering::SeqCst) { return; }
        let final_path = dir.join(name);
        if std::iter::once(&dir).chain(also_in.iter()).any(|d| std::fs::metadata(d.join(name)).map(|m| m.len() > 0).unwrap_or(false)) {
            done_files += 1;
            done_bytes += approx;
            set(&state, |s| { s.files_done = done_files; s.bytes_done = done_bytes; });
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if let Some(free) = free_bytes(&dir) {
            if free < approx.saturating_sub(have) + RESERVE_BYTES {
                set(&state, |s| { s.running = false; s.error = Some(format!("not enough free space for {name} ({:.1} GB free, {:.1} GB kept free): free some or lower the storage limit", free as f64 / 1e9, RESERVE_BYTES as f64 / 1e9)); });
                return;
            }
        }
        set(&state, |s| s.file = Some(name.clone()));
        let url = format!("{base}/{name}");
        let mut failures = 0;
        loop {
            if stop.load(Ordering::SeqCst) { return; }
            while pause.load(Ordering::SeqCst) {
                set(&state, |s| s.paused = true);
                if stop.load(Ordering::SeqCst) { return; }
                std::thread::sleep(Duration::from_millis(500));
            }
            set(&state, |s| s.paused = false);
            let mut cmd = Command::new("nice");
            cmd.args(["-n", "19", "curl", "-fsS", "--connect-timeout", "20", "--max-time", "7200", "-C", "-", "-o"]).arg(&part).arg(&url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => { set(&state, |s| { s.running = false; s.error = Some(format!("cannot run curl: {e}")); }); return; }
            };
            let mut interrupted = false;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(st)) => break st.code().unwrap_or(-1),
                    Ok(None) => {
                        if stop.load(Ordering::SeqCst) || pause.load(Ordering::SeqCst) { let _ = child.kill(); let _ = child.wait(); interrupted = true; break -1; }
                        let part_size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                        set(&state, |s| s.bytes_done = done_bytes + part_size.min(*approx));
                        std::thread::sleep(Duration::from_millis(500));
                    }
                    Err(_) => break -1,
                }
            };
            if interrupted { continue; }
            // 33: the server says the range is past the end, which is what a complete .part answers
            let ok = status == 0 || status == 33;
            if ok && std::fs::metadata(&part).map(|m| m.len() > 0).unwrap_or(false) {
                if std::fs::rename(&part, &final_path).is_ok() { break; }
            }
            failures += 1;
            let mut msg = String::new();
            if let Some(mut e) = child.stderr.take() { let _ = std::io::Read::read_to_string(&mut e, &mut msg); }
            if failures >= 5 {
                set(&state, |s| { s.running = false; s.error = Some(format!("{name}: {}", msg.trim().lines().last().unwrap_or("the download failed"))); });
                return;
            }
            // a network that is down for a while: wait and try again (the .part continues)
            let step = if cfg!(test) { 5 } else { 500 };
            for _ in 0..20 { if stop.load(Ordering::SeqCst) { return; } std::thread::sleep(Duration::from_millis(step)); }
        }
        done_files += 1;
        done_bytes += approx;
        set(&state, |s| { s.files_done = done_files; s.bytes_done = done_bytes; });
    }
    set(&state, |s| { s.running = false; s.file = None; s.finished = true; s.bytes_done = s.bytes_total; });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_size_follows_the_focal_length() {
        assert!((field_arcmin(2800.0, 11.3) - 13.9).abs() < 0.1);
        assert!((field_arcmin(6000.0, 11.3) - 6.5).abs() < 0.1);
    }

    #[test]
    fn the_plan_takes_the_largest_patterns_that_fit_and_stays_within_the_budget() {
        let gb = 1_000_000_000u64;
        // 2800 mm (13.9'): 4205, 4204, 4203, 4202, 4201 would all help; 10 GB holds the first four and one cheap wide band
        let p = plan(13.9, 10 * gb);
        assert_eq!(p.recommended_series, vec![4201, 4202, 4203, 4204, 4205]);
        assert_eq!(p.series, vec![4202, 4203, 4204, 4205, 4206]);
        assert!(p.limited && p.bytes <= 10 * gb && p.bytes > 9 * gb, "{p:?}");
        // 20 GB holds all of them and the cheap wide bands too
        let p = plan(13.9, 20 * gb);
        assert!(!p.limited && p.series.starts_with(&[4201, 4202, 4203, 4204, 4205]) && p.series.contains(&4207), "{p:?}");
        // 6000 mm (6.5'): 4203 down to 4200 are wanted (31 GB); 20 GB gives the first three; nothing wider than the field
        let p = plan(6.5, 20 * gb);
        assert!(p.series.contains(&4201) && p.series.contains(&4202) && p.series.contains(&4203) && !p.series.contains(&4200) && p.limited, "{p:?}");
        // a tiny budget takes only what fits
        let p = plan(13.9, 1 * gb);
        assert_eq!(p.series, vec![4205, 4206]);
        assert!(p.bytes <= gb);
    }

    #[test]
    fn the_plan_has_no_gap_between_its_smaller_and_its_wider_bands_for_any_field() {
        let gb = 1_000_000_000u64;
        let mut f = 2.0;
        while f <= 70.0 {
            // with no limit, the bands taken are a run of neighbours: the wanted ones and every wider one
            let p = plan(f, 1000 * gb);
            for w in p.series.windows(2) { assert_eq!(w[1], w[0] + 1, "field {f}: a gap in {:?}", p.series); }
            if f < 60.0 { assert_eq!(p.series.last(), Some(&4209), "field {f}: the widest band is missing: {:?}", p.series); }
            f += 0.1;
        }
        // the report on #428: a 7.2' field (3000 mm) and a 17' x 9.7' picture both get 4204
        assert!(plan(7.2, 12 * gb).series.contains(&4204), "{:?}", plan(7.2, 12 * gb));
        assert!(plan(9.7, 12 * gb).series.contains(&4204));
    }

    #[test]
    fn what_is_installed_is_counted_and_says_whether_a_field_is_covered() {
        let dir = std::env::temp_dir().join(format!("skyctl-idx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index-4203-07.fits"), vec![0u8; 100]).unwrap();
        std::fs::write(dir.join("index-4203-08.fits"), vec![0u8; 50]).unwrap();
        std::fs::write(dir.join("index-4208.fits"), vec![0u8; 10]).unwrap();
        let inst = installed(&[dir.clone()]);
        assert_eq!(inst, vec![Installed { series: 4203, files: 2, of: 48, bytes: 150 }, Installed { series: 4208, files: 1, of: 1, bytes: 10 }]);
        assert_eq!(complete_series(&inst), vec![4208]);
        // 4203 holds patterns of 5.6 to 8 arcminutes: a field of 6.5 or 13.9 takes them, one of 3 arcminutes cannot
        assert!(covers(&inst, 6.5) && covers(&inst, 13.9) && !covers(&inst, 3.0));
        let cfg = write_config(&dir, &[]).unwrap();
        let t = std::fs::read_to_string(cfg).unwrap();
        assert!(t.contains(&format!("add_path {}", dir.display())) && t.contains("autoindex"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `file://` address of a folder: curl wants a space written as `%20` (a temp folder on a volume called "Extreme Pro" has one).
    fn file_url(p: &std::path::Path) -> String { format!("file://{}", p.display().to_string().replace(' ', "%20")) }

    fn wait_until(d: &Downloader, what: &str, f: impl Fn(&DownloadState) -> bool) -> DownloadState {
        for _ in 0..200 {
            let s = d.state();
            if f(&s) { return s; }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("timed out waiting for {what}: {:?}", d.state());
    }

    #[test]
    fn the_download_skips_what_is_there_continues_a_part_and_pauses() {
        let root = std::env::temp_dir().join(format!("skyctl-dl-{}", std::process::id()));
        let (server, dir) = (root.join("server"), root.join("dest"));
        std::fs::create_dir_all(&server).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        // the whole of band 4208 (one file) and 4209 (one file) on a "server" that is a folder
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        for n in ["index-4208.fits", "index-4209.fits"] { std::fs::write(server.join(n), &body).unwrap(); }
        let base = file_url(&server);
        // 4208 is half there as a .part: the download continues it and the bytes match
        std::fs::write(dir.join("index-4208.fits.part"), &body[..100_000]).unwrap();
        let mut d = Downloader::new();
        d.set_paused(true);
        d.start(&dir, &[4208, 4209], &base, &[]);
        wait_until(&d, "paused", |s| s.paused);
        assert!(!dir.join("index-4208.fits").exists());
        d.set_paused(false);
        let s = wait_until(&d, "finished", |s| s.finished || s.error.is_some());
        assert!(s.finished && s.error.is_none() && s.files_done == 2, "{s:?}");
        assert_eq!(std::fs::read(dir.join("index-4208.fits")).unwrap(), body);
        assert_eq!(std::fs::read(dir.join("index-4209.fits")).unwrap(), body);
        assert!(!dir.join("index-4208.fits.part").exists());
        // started again: nothing to do, and it says so at once
        d.start(&dir, &[4208, 4209], &base, &[]);
        let s = wait_until(&d, "finished again", |s| s.finished);
        assert_eq!(s.files_done, 2);
        // a file the server does not have is an error, not a hang
        let mut d2 = Downloader::new();
        d2.start(&root.join("other"), &[4208], &file_url(&root.join("nothing")), &[]);
        // a file that is in another folder already is not fetched again
        let mut d3 = Downloader::new();
        d3.start(&root.join("third"), &[4208], &file_url(&root.join("nothing")), &[dir.clone()]);
        let s = wait_until(&d3, "skipped", |s| s.finished);
        assert_eq!(s.files_done, 1);
        let s = wait_until(&d2, "error", |s| s.error.is_some());
        assert!(!s.running && s.error.is_some(), "{s:?}");
        d.stop();
        let _ = std::fs::remove_dir_all(&root);
    }
}
