//! Where captures are stored: selectable at run time (e.g. a USB drive), persisted, and guarded
//! against the drive being removed, full, or on a filesystem with a file-size limit (ADR 0011).

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Refuse to start a capture with less free space than this.
pub const MIN_FREE_BYTES: u64 = 200 * 1024 * 1024;
/// Stop a running capture when free space drops below this.
pub const STOP_FREE_BYTES: u64 = 50 * 1024 * 1024;
/// The default reserve kept free on the internal disk.
const DEFAULT_RESERVE_GB: f64 = 8.0;
/// Extra room the internal disk's guard leaves over its reserve and the frames in memory.
const INTERNAL_MARGIN: u64 = 1_000_000_000;
const FAT_MAX_FILE: u64 = 4 * 1024 * 1024 * 1024 - 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    pub device: String,
    pub point: PathBuf,
    pub fstype: String,
    /// Mounted read-only (the kernel does this when a filesystem has errors, for example after the drive was pulled without ejecting).
    pub read_only: bool,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// Parses /proc/mounts text (spaces in paths are escaped as `\040`).
pub fn parse_mounts(text: &str) -> Vec<Mount> {
    fn unescape(s: &str) -> String {
        let mut out = String::new();
        let b: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < b.len() {
            if b[i] == '\\' && i + 3 < b.len() + 0 && b[i + 1..i + 4].iter().all(|c| c.is_digit(8)) {
                let n = u32::from_str_radix(&b[i + 1..i + 4].iter().collect::<String>(), 8).unwrap_or(63);
                out.push(char::from_u32(n).unwrap_or('?'));
                i += 4;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        out
    }
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (device, point, fstype) = (unescape(f.next()?), PathBuf::from(unescape(f.next()?)), f.next()?.to_string());
            let read_only = f.next().is_some_and(|o| o.split(',').any(|x| x == "ro"));
            Some(Mount { device, point, fstype, read_only })
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub(crate) fn read_mounts() -> Vec<Mount> {
    std::fs::read_to_string("/proc/mounts").map(|t| parse_mounts(&t)).unwrap_or_default()
}

#[cfg(windows)]
pub(crate) fn read_mounts() -> Vec<Mount> { crate::platform::storage::read_mounts() }

#[cfg(target_os = "macos")]
pub(crate) fn read_mounts() -> Vec<Mount> { crate::platform::storage::read_mounts() }

/// Any other system says nothing about its drives.
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub(crate) fn read_mounts() -> Vec<Mount> { Vec::new() }

/// A filesystem that is memory or the kernel's own, never a drive a person plugged in: on Ubuntu 26.04 `/tmp` is a tmpfs, and a folder below it
/// was taken for a removable drive (the internal disk was not recognised, 14 tests failed, a drive "not mounted" could be reported for it).
fn is_not_a_drive(fstype: &str) -> bool {
    matches!(fstype, "tmpfs" | "ramfs" | "devtmpfs" | "devpts" | "proc" | "sysfs" | "cgroup" | "cgroup2" | "overlay")
}

/// The most specific mount containing `path`, ignoring the root filesystem and memory or kernel filesystems.
pub fn containing_mount<'a>(path: &Path, mounts: &'a [Mount]) -> Option<&'a Mount> {
    mounts
        .iter()
        .filter(|m| m.point != Path::new("/") && !is_not_a_drive(&m.fstype) && path.starts_with(&m.point))
        .max_by_key(|m| m.point.as_os_str().len())
}

/// What to call the computer's own disk: a Raspberry Pi boots from an SD card (`/dev/mmcblk...`), a mini PC or a laptop from an SSD or a disk.
fn internal_label(mounts: &[Mount]) -> &'static str {
    if root_is_sd_card(mounts) { "Internal storage (SD card)" } else { "Internal storage" }
}

/// Whether the system's own disk is an SD card, as on a Raspberry Pi.
fn root_is_sd_card(mounts: &[Mount]) -> bool {
    root_is_sd_card_in(mounts, Path::new("/sys"))
}

/// An eMMC is `/dev/mmcblk...` too: the kernel says which it is in `block/mmcblkN/device/type` (`MMC` soldered flash, `SD` a card). When it does not
/// say, it is taken for a card.
fn root_is_sd_card_in(mounts: &[Mount], sys: &Path) -> bool {
    let Some(rest) = mounts.iter().find(|m| m.point == Path::new("/")).and_then(|m| m.device.strip_prefix("/dev/mmcblk")) else { return false };
    let number: String = rest.chars().take_while(char::is_ascii_digit).collect();
    !std::fs::read_to_string(sys.join(format!("block/mmcblk{number}/device/type"))).is_ok_and(|t| t.trim() == "MMC")
}

pub fn max_file_bytes(fstype: &str) -> Option<u64> {
    matches!(fstype, "vfat" | "msdos" | "fat" | "fat32").then_some(FAT_MAX_FILE)
}

#[cfg(windows)]
pub(crate) fn space(path: &Path) -> Option<(u64, u64)> { crate::platform::storage::space(path) }

#[cfg(unix)]
pub(crate) fn space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let fr = s.f_frsize as u64;
    Some((s.f_blocks as u64 * fr, s.f_bavail as u64 * fr))
}

/// Cheap check (no I/O on the drive) used for polling: does the OS permit writing here?
#[cfg(not(unix))]
fn may_write(dir: &Path) -> Result<(), String> {
    std::fs::metadata(dir).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(unix)]
fn may_write(dir: &Path) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    if unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

/// Real check: create and delete a file. Only used when selecting a location or starting a capture.
fn writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(format!(".skyctl-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"x").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct Info {
    pub path: String,
    pub label: String,
    pub mount_point: Option<String>,
    pub fstype: Option<String>,
    pub total: Option<u64>,
    pub free: Option<u64>,
    /// Largest file this filesystem can hold (FAT32: 4 GiB − 1).
    pub max_file_bytes: Option<u64>,
    /// Usable now: exists, mounted (if it was on a removable mount), writable.
    pub available: bool,
    pub problem: Option<String>,
    /// The Pi's own disk (the SD card), where recording is allowed but a reserve is always kept free for the system.
    pub internal: bool,
    /// The internal disk is an SD card (`/dev/mmcblk...`), not an SSD or a disk: only then is it slow for long recordings.
    pub sd_card: bool,
    /// A partition of the computer's own disks that is not the system one (never ejected).
    pub fixed: bool,
    /// What the capture folder holds now (only on `info()`, refreshed at most once a minute, counting stops at 200000 files).
    pub folder_used: Option<u64>,
    /// How old `folder_used` is, in seconds (it is counted in the background when no capture is writing, never on a request).
    pub folder_used_age_s: Option<u64>,
    /// Bytes kept free on an internal disk (0 for a removable drive).
    pub reserve_bytes: u64,
    /// The drive's USB link speed in Mbit/s (480 = USB 2, 5000 = USB 3), when it is on USB and Linux can tell.
    pub link_mbps: Option<u32>,
}

struct State {
    dir: PathBuf,
    /// Mount point the directory was on when selected; it must still be mounted to use the directory.
    required_mount: Option<PathBuf>,
    /// The drive's filesystem UUID and the folder inside it. The mount point's name is not stable (the desktop mounts a drive as
    /// `/media/<user>/<LABEL>` and as `<LABEL>1` when a stale mount point of that name is left over), the UUID is.
    uuid: Option<String>,
    rel: Option<PathBuf>,
    checked: Option<std::time::Instant>,
}

/// Filesystem UUID of a block device, from `/dev/disk/by-uuid`.
#[cfg(target_os = "linux")]
pub(crate) fn uuid_of(device: &str) -> Option<String> {
    let dev = std::fs::canonicalize(device).ok()?;
    std::fs::read_dir("/dev/disk/by-uuid").ok()?.flatten().find(|e| std::fs::canonicalize(e.path()).ok().as_deref() == Some(dev.as_path())).map(|e| e.file_name().to_string_lossy().to_string())
}

#[cfg(windows)]
pub(crate) fn uuid_of(device: &str) -> Option<String> { crate::platform::storage::uuid_of(device) }
#[cfg(target_os = "macos")]
pub(crate) fn uuid_of(device: &str) -> Option<String> { crate::platform::storage::uuid_of(device) }
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub(crate) fn uuid_of(_device: &str) -> Option<String> { None }

/// Where the drive with `uuid` is mounted now, and the stored folder on it: (directory, mount point).
pub fn resolve_uuid(uuid: &str, rel: &Path, mounts: &[Mount], uuid_of: &dyn Fn(&str) -> Option<String>) -> Option<(PathBuf, PathBuf)> {
    mounts.iter().filter(|m| m.device.starts_with('/')).find(|m| uuid_of(&m.device).as_deref() == Some(uuid)).map(|m| (m.point.join(rel), m.point.clone()))
}

/// Makes SkyCtl's own capture folder again when it was deleted on a computer and the drive it was chosen on (by UUID) is the one
/// mounted there. Never anywhere else: a stale, empty mount folder is not that drive.
fn restore_capture_folder(dir: &Path, uuid: &str, mounts: &[Mount], uuid_of: &dyn Fn(&str) -> Option<String>) -> bool {
    let ours = dir.file_name().is_some_and(|n| n == "skyctl" || n == OLD_FOLDER_NAME);
    let on_it = containing_mount(dir, mounts).is_some_and(|m| !m.read_only && uuid_of(&m.device).as_deref() == Some(uuid));
    if !ours || !on_it || !matches!(dir.try_exists(), Ok(false)) || !dir.parent().is_some_and(Path::is_dir) {
        return false;
    }
    let made = std::fs::create_dir(dir).is_ok();
    if made {
        log::info!("storage: {} had been deleted from the drive: made again", dir.display());
    }
    made
}

/// Writes out what the system still holds for the filesystem of `dir` (Linux `syncfs`; elsewhere nothing).
pub fn sync_filesystem(dir: &Path) {
    #[cfg(target_os = "linux")]
    if let Ok(f) = std::fs::File::open(dir) {
        use std::os::fd::AsRawFd;
        // SAFETY: the descriptor is valid for the duration of the call.
        if unsafe { libc::syncfs(f.as_raw_fd()) } != 0 {
            log::warn!("could not write out {}: {}", dir.display(), std::io::Error::last_os_error());
        }
    }
    // macOS: the full flush to the drive (`F_FULLFSYNC`, what `sync_all` does there) of the folder
    #[cfg(target_os = "macos")]
    if let Err(e) = std::fs::File::open(dir).and_then(|f| f.sync_all()) {
        log::warn!("could not write out {}: {e}", dir.display());
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = dir;
}

/// The mount point a path on a removable drive was under: `/media/<user>/<LABEL>`, `/run/media/<user>/<LABEL>`, `/media/<LABEL>`, `/mnt/<name>`.
fn removable_root(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(root) = crate::platform::storage::drive_root(path) {
        return Some(root);
    }
    let parts: Vec<_> = path.components().collect();
    let n = match parts.get(1).and_then(|c| c.as_os_str().to_str())? {
        "media" => if parts.len() >= 4 { 4 } else { 3 }, // /media/<user>/<LABEL> (a bare /media/<LABEL> has no user part)
        "run" if parts.get(2).and_then(|c| c.as_os_str().to_str()) == Some("media") => 5,
        "mnt" => 3,
        "Volumes" if cfg!(target_os = "macos") => 3,
        _ => return None,
    };
    (parts.len() >= n).then(|| parts[..n].iter().collect())
}

/// A drive that used to be at `old_root` and is mounted under a slightly different name now (`ASTRODRIVE` became `ASTRODRIVE1`):
/// the one mount in the same folder whose name is the old name followed by digits. Only an unambiguous match counts.
pub fn renamed_mount(old_root: &Path, mounts: &[Mount]) -> Option<Mount> {
    let (parent, name) = (old_root.parent()?, old_root.file_name()?.to_string_lossy().to_string());
    let hits: Vec<&Mount> = mounts.iter().filter(|m| m.point.parent() == Some(parent) && m.point.file_name().map_or(false, |n| { let n = n.to_string_lossy(); n.starts_with(&name) && n.len() > name.len() && n[name.len()..].chars().all(|c| c.is_ascii_digit()) })).collect();
    (hits.len() == 1).then(|| hits[0].clone())
}

pub struct Storage {
    state: Mutex<State>,
    config_file: PathBuf,
    /// The Pi's own data folder (the default): recording here is allowed, with a reserve kept free.
    internal_dir: PathBuf,
    used_cache: Mutex<Option<(PathBuf, std::time::Instant, u64)>>,
    /// A walk of the capture folder is running on its own thread (only one at a time).
    walking: std::sync::atomic::AtomicBool,
    /// The last answer of `GET /api/storage` and when it was made (stale-while-revalidate, see `snapshot`).
    snap: Mutex<Option<(std::time::Instant, serde_json::Value)>>,
    /// A computation of that answer is running (a drive that does not answer must not pile up threads).
    snap_inflight: std::sync::atomic::AtomicBool,
    /// Raised by every change, so that an answer computed before it is not kept.
    snap_gen: std::sync::atomic::AtomicU64,
    /// The folders that hold the box's own secrets (the state folder: `auth.json`, `audit/`, the settings): never chosen as the capture folder, never
    /// served or deleted through the file routes (review of #507, B2).
    protected: Mutex<Vec<PathBuf>>,
    /// The capture folder as it went away while the program ran (see [`Storage::info`]).
    gone: Mutex<Gone>,
}

#[derive(Default)]
struct Gone {
    /// How many times the folder was made again, and the one that the person has not been told about yet.
    remade: u64,
    unsaid: Option<PathBuf>,
    /// The folder as the last `ensure_ready` found it: its path, `remade` then, and which folder on the disk it was.
    ready: Option<(PathBuf, u64, Option<(u64, u64)>)>,
    looked: Option<std::time::Instant>,
}

/// Which folder on the disk a path names now (device and inode): a folder deleted and made again under the same name is another one.
/// Windows does not let a folder with an open file be deleted, and has no stable number here.
fn folder_id(dir: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(dir).ok().map(|m| (m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        None
    }
}

/// `p` made absolute and with every link resolved as far as it exists (the part that does not exist yet is added back as written).
pub fn canon_loose(p: &Path) -> PathBuf {
    let mut rest: Vec<std::ffi::OsString> = vec![];
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = cur.canonicalize() {
            let mut out = c;
            for r in rest.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(Path::to_path_buf)) {
            (Some(n), Some(par)) => {
                rest.push(n);
                cur = par;
            }
            _ => return p.to_path_buf(),
        }
    }
}

impl Storage {
    /// Uses the saved choice in `config_file` if there is one, otherwise `default_dir`.
    pub fn load(config_file: PathBuf, default_dir: PathBuf) -> Storage {
        // macOS: an external disk is a mount under /Volumes, and a drive's folder is not made later (that guards an unplugged drive). The folder the
        // program was started with is made now while its drive is there; where the drive is not there, /Volumes refuses it.
        #[cfg(target_os = "macos")]
        if default_dir.starts_with("/Volumes") && containing_mount(&default_dir, &read_mounts()).is_some() { let _ = std::fs::create_dir_all(&default_dir); }
        let internal_dir = default_dir.clone();
        let saved = crate::config::read(&config_file).get("data_dir").and_then(|v| v.as_str()).map(PathBuf::from);
        let (dir, from_saved) = match saved {
            Some(d) => (d, true),
            None => (default_dir, false),
        };
        if from_saved {
            log::info!("storage: using saved choice {} (from {}; overrides --data-dir)", dir.display(), config_file.display());
        }
        let cfg = crate::config::read(&config_file);
        let mut uuid = cfg.get("data_dir_uuid").and_then(|v| v.as_str()).map(String::from);
        let mut rel = cfg.get("data_dir_rel").and_then(|v| v.as_str()).map(PathBuf::from);
        let mounts = read_mounts();
        let mut dir = dir;
        let mut required_mount = containing_mount(&dir, &mounts).map(|m| m.point.clone());
        if uuid.is_none() && from_saved {
            // an older settings file: learn the drive's UUID now if it is mounted, or find it under its new name if the name changed
            if let Some(m) = containing_mount(&dir, &mounts).cloned().filter(|m| m.device.starts_with('/')) {
                (uuid, rel) = (uuid_of(&m.device), dir.strip_prefix(&m.point).ok().map(|r| r.to_path_buf()));
            } else if let Some(old_root) = removable_root(&dir) {
                if let Some(m) = renamed_mount(&old_root, &mounts) {
                    if let (Some(u), Ok(r)) = (uuid_of(&m.device), dir.strip_prefix(&old_root)) {
                        log::info!("storage: {} is now mounted as {}; following it", old_root.display(), m.point.display());
                        (uuid, rel) = (Some(u), Some(r.to_path_buf()));
                        dir = m.point.join(r);
                        required_mount = Some(m.point);
                    }
                }
            }
            if let (Some(u), Some(r)) = (&uuid, &rel) {
                let _ = crate::config::set(&config_file, "data_dir", serde_json::json!(dir));
                let _ = crate::config::set(&config_file, "data_dir_uuid", serde_json::json!(u));
                let _ = crate::config::set(&config_file, "data_dir_rel", serde_json::json!(r));
            }
        }
        if required_mount.is_none() && uuid.is_some() {
            // the saved drive is not mounted (yet): its folder is that drive's, never a plain folder to make or record into on the computer's own disk
            required_mount = removable_root(&dir);
        }
        if !dir.exists() && required_mount.is_none() {
            let _ = std::fs::create_dir_all(&dir);
        }
        Storage { state: Mutex::new(State { dir, required_mount, uuid, rel, checked: None }), config_file, internal_dir, used_cache: Mutex::new(None), walking: Default::default(), snap: Mutex::new(None), snap_inflight: Default::default(), snap_gen: Default::default(), protected: Mutex::new(vec![]), gone: Default::default() }
    }

    /// THE way to a file or folder of the capture folder named by a request: the relative name must be plain, the resolved path must stay under the
    /// capture folder (a link that leads out is refused) and must not be one of the box's own files. Every file route uses it: list, search,
    /// archive, download, delete, statistics, thumbnails (review 2 of #507, N3).
    pub fn capture_path(&self, rel: &str) -> Result<PathBuf, String> {
        let p = if rel.is_empty() { self.dir() } else { crate::files::resolve(&self.dir(), rel)? };
        if self.is_protected(&p) {
            return Err("this belongs to the computer itself and is not a capture".into());
        }
        Ok(p)
    }

    /// Declares the folder of the box's own files (`auth.json`, `reset-code.json`, `audit/`, the settings): see [`Storage::is_protected`].
    pub fn protect(&self, dir: &Path) {
        let c = canon_loose(dir);
        if let Ok(mut v) = self.protected.lock() {
            if !v.contains(&c) {
                v.push(c);
            }
        }
    }

    /// Must this path never be chosen as the capture folder, served or deleted? True for the state folder and anything above it, for what the
    /// state folder holds apart from the capture folders (the Pi's default one and the one in use), and for the secret files by name wherever they are.
    pub fn is_protected(&self, path: &Path) -> bool {
        let p = canon_loose(path);
        let dirs = self.protected.lock().map(|v| v.clone()).unwrap_or_default();
        let internal = canon_loose(&self.internal_dir);
        let current = canon_loose(&self.dir());
        let settings = canon_loose(&self.config_file);
        for st in &dirs {
            if st.starts_with(&p) || p == settings {
                return true; // the state folder itself or a folder that contains it
            }
            if p.starts_with(st) {
                let own_name = p.strip_prefix(st).ok().and_then(|r| r.components().next()).and_then(|c| c.as_os_str().to_str().map(str::to_string)).unwrap_or_default();
                if matches!(own_name.as_str(), "auth.json" | "reset-code.json" | "audit" | "local-read-token" | "env-password-imported") || own_name.starts_with("auth.") {
                    return true;
                }
                if !p.starts_with(&internal) && !p.starts_with(&current) {
                    return true;
                }
            }
        }
        false
    }

    /// The computer's own data folder (the default capture folder).
    pub fn internal_dir(&self) -> &Path {
        &self.internal_dir
    }

    pub fn config_file(&self) -> &Path {
        &self.config_file
    }

    /// The always-on logs (events, mount commands) live next to the settings file, on the Pi's own disk, so they survive the
    /// capture drive being ejected. They are kept inside a size and age limit (see `logs::prune`).
    pub fn internal_log_dir(&self) -> PathBuf {
        self.config_file.parent().map(|p| p.join("logs")).unwrap_or_else(|| PathBuf::from("logs"))
    }

    /// Follows the drive to wherever it is mounted now (checked at most every 2 s). A drive that is not mounted leaves the last
    /// path in place, which then reports as unavailable.
    fn follow_drive(&self) {
        let mut s = self.state.lock().unwrap();
        let (Some(uuid), Some(rel)) = (s.uuid.clone(), s.rel.clone()) else { return };
        if s.checked.map_or(false, |t| t.elapsed() < std::time::Duration::from_secs(2)) {
            return;
        }
        s.checked = Some(std::time::Instant::now());
        if let Some((dir, point)) = resolve_uuid(&uuid, &rel, &read_mounts(), &uuid_of) {
            if dir != s.dir {
                log::info!("storage: the drive is mounted at {} now (was {})", point.display(), s.dir.display());
                s.dir = dir;
            }
            s.required_mount = Some(point);
            let dir = s.dir.clone();
            drop(s);
            let _ = crate::config::set(&self.config_file, "data_dir", serde_json::json!(dir));
        }
    }

    pub fn dir(&self) -> PathBuf {
        self.follow_drive();
        self.state.lock().unwrap().dir.clone()
    }

    pub fn info(&self) -> Info {
        self.follow_drive();
        // the lock is let go before the drive is touched: a statvfs on a saturated drive must never hold up `dir()` (the engine's)
        let (dir, required_mount) = {
            let s = self.state.lock().unwrap();
            (s.dir.clone(), s.required_mount.clone())
        };
        let mounts = read_mounts();
        let mut i = describe(&dir, required_mount.as_deref(), &mounts);
        let uuid = self.state.lock().unwrap().uuid.clone();
        if !i.available && (uuid.is_some_and(|u| restore_capture_folder(&dir, &u, &mounts, &uuid_of)) || self.make_again(&dir, required_mount.as_deref(), &mounts)) {
            log::warn!("storage: {} was deleted or moved: made it again, empty", dir.display());
            let mut g = self.gone.lock().unwrap();
            g.remade += 1;
            g.unsaid = Some(dir.clone());
            drop(g);
            i = describe(&dir, required_mount.as_deref(), &mounts);
        }
        // Windows gives a letter to whichever drive comes first: the saved folder is the saved drive's only
        #[cfg(windows)]
        if let Some(u) = self.state.lock().unwrap().uuid.clone() {
            if containing_mount(&dir, &mounts).is_some_and(|m| uuid_of(&m.device).as_deref() != Some(u.as_str())) {
                i.available = false;
                i.problem = Some(format!("another drive has the letter of the one chosen for {}: plug that one in, or choose this one in Settings > Storage", dir.display()));
            }
        }
        self.mark_internal(&mut i, &dir, &mounts);
        (i.folder_used, i.folder_used_age_s) = self.folder_used(&dir).unzip();
        i
    }

    /// A capture folder that was deleted or moved while the program ran is made again, as a restart would: on the computer's own disk, or the
    /// default folder of a drive that is there. Never where a drive's folder would be while that drive is out.
    fn make_again(&self, dir: &Path, required_mount: Option<&Path>, mounts: &[Mount]) -> bool {
        let there = match required_mount {
            None => removable_root(dir).is_none(),
            Some(point) => mounts.iter().any(|m| m.point == point && !m.read_only) && canon_loose(dir) == canon_loose(&self.internal_dir),
        };
        there && matches!(dir.try_exists(), Ok(false)) && std::fs::create_dir_all(dir).is_ok()
    }

    /// For the engine's loop: looks at most every 2 s whether the folder is still there (making it again as [`Storage::info`] does), and
    /// answers once with a folder that was made again, to tell the person.
    pub fn tend(&self) -> Option<PathBuf> {
        {
            let mut g = self.gone.lock().unwrap();
            if g.unsaid.is_none() && g.looked.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2)) {
                return None;
            }
            g.looked = Some(std::time::Instant::now());
        }
        if !self.dir().is_dir() {
            self.info();
        }
        self.gone.lock().unwrap().unsaid.take()
    }

    /// What the capture folder held when it was last counted, and how long ago (seconds). Never walks the folder: see `refresh_folder_used`.
    fn folder_used(&self, dir: &Path) -> Option<(u64, u64)> {
        let c = self.used_cache.lock().unwrap();
        c.as_ref().filter(|(d, _, _)| d == dir).map(|(_, at, n)| (*n, at.elapsed().as_secs()))
    }

    /// Counts the capture folder on a thread of its own, at the lowest priority, when the count is over a minute old and `busy()` says
    /// nothing is writing (a capture, a drive in trouble). The walk looks at `busy()` as it goes and gives up the moment it turns true, so a
    /// recording never shares the drive with it. Returns at once; the number shows in `info()` when it is done.
    pub fn refresh_folder_used(self: &std::sync::Arc<Self>, busy: impl Fn() -> bool + Send + 'static) {
        use std::sync::atomic::Ordering::SeqCst;
        if busy() {
            return;
        }
        let dir = self.state.lock().unwrap().dir.clone();
        if self.used_cache.lock().unwrap().as_ref().is_some_and(|(d, at, _)| *d == dir && at.elapsed() < std::time::Duration::from_secs(60)) {
            return;
        }
        if self.walking.swap(true, SeqCst) {
            return;
        }
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("storage-count".into()).spawn(move || {
            lower_thread_priority();
            if dir.is_dir() {
                if let Some(n) = dir_bytes_until(&dir, 200_000, &busy) {
                    *me.used_cache.lock().unwrap() = Some((dir, std::time::Instant::now(), n));
                }
            }
            me.walking.store(false, SeqCst);
        });
        if spawned.is_err() {
            self.walking.store(false, SeqCst);
        }
    }

    /// The answer of `GET /api/storage`, never later than `deadline`: a fresh one (under 2 s old) is returned as it is; otherwise it is
    /// computed by `compute` on a blocking thread and, when that is not done in time (the drive is busy), the last answer is returned with
    /// `stale: true` and its `age_s`. `None` only when there is no earlier answer to give. The computation is never abandoned (it fills the
    /// cache when it ends) and only one runs at a time.
    pub async fn snapshot<F>(self: &std::sync::Arc<Self>, deadline: std::time::Duration, compute: F) -> Option<serde_json::Value>
    where
        F: FnOnce(&Storage) -> serde_json::Value + Send + 'static,
    {
        use std::sync::atomic::Ordering::SeqCst;
        let given = |me: &Storage, max_age: Option<std::time::Duration>| -> Option<serde_json::Value> {
            let c = me.snap.lock().unwrap();
            let (at, v) = c.as_ref()?;
            if max_age.is_some_and(|m| at.elapsed() > m) {
                return None;
            }
            let mut v = v.clone();
            let age = at.elapsed().as_secs_f64();
            v["age_s"] = serde_json::json!((age * 10.0).round() / 10.0);
            v["stale"] = serde_json::json!(age >= 2.0);
            Some(v)
        };
        if let Some(v) = given(self, Some(std::time::Duration::from_secs(2))) {
            return Some(v);
        }
        if !self.snap_inflight.swap(true, SeqCst) {
            let me = self.clone();
            tokio::task::spawn_blocking(move || {
                let gen = me.snap_gen.load(SeqCst);
                let v = compute(&me);
                if me.snap_gen.load(SeqCst) == gen {
                    *me.snap.lock().unwrap() = Some((std::time::Instant::now(), v));
                }
                me.snap_inflight.store(false, SeqCst);
            });
        }
        let end = tokio::time::Instant::now() + deadline;
        loop {
            if let Some(v) = given(self, Some(std::time::Duration::from_millis(1500))) {
                return Some(v);
            }
            if tokio::time::Instant::now() >= end {
                return given(self, None);
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    /// Marks `i` as the Pi's own disk and gives it its reserve (the label says what it is, whatever the folder is called).
    fn mark_internal(&self, i: &mut Info, dir: &Path, mounts: &[Mount]) {
        // (the folder of a drive that was pulled out is on no filesystem either: it is a missing drive, not the computer's own disk)
        if i.mount_point.is_none() && (dir.exists() || removable_root(dir).is_none()) {
            // any folder on the system's own filesystem keeps the reserve, the default one or a folder the user chose
            i.internal = true;
            i.sd_card = root_is_sd_card(mounts);
            // never more than a quarter of the disk: a small filesystem (a 4 GB tmpfs, a 16 GB card) would otherwise refuse every recording
            i.reserve_bytes = i.total.map_or(self.reserve_bytes(), |t| self.reserve_bytes().min(t / 4));
            i.label = if canon_loose(dir) == canon_loose(&self.internal_dir) { internal_label(mounts).into() } else { format!("Folder {}", dir.display()) };
        }
    }

    /// How much of the internal disk is always kept free (the system, its logs and the settings live there): 2 to 100 GB, 8 by default.
    pub fn reserve_bytes(&self) -> u64 {
        let gb = crate::config::read(&self.config_file).get("internal_reserve_gb").and_then(|v| v.as_f64()).unwrap_or(DEFAULT_RESERVE_GB);
        (gb.clamp(2.0, 100.0) * 1e9) as u64
    }

    /// Forgets the last answer of `snapshot`: the next read is made afresh (a change was just made).
    pub fn forget_snapshot(&self) {
        self.snap_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *self.snap.lock().unwrap() = None;
    }

    pub fn set_reserve_gb(&self, gb: f64) -> Result<f64, String> {
        self.forget_snapshot();
        if !(2.0..=100.0).contains(&gb) {
            return Err("keep between 2 and 100 GB free".into());
        }
        crate::config::set(&self.config_file, "internal_reserve_gb", serde_json::json!(gb))?;
        Ok(gb)
    }

    /// Fails with a user-facing message unless captures can safely be written now.
    pub fn ensure_ready(&self) -> Result<PathBuf, String> {
        let i = self.info();
        if !i.available {
            return Err(format!("storage not available: {}", i.problem.unwrap_or_default()));
        }
        if i.internal {
            if let Some(f) = i.free {
                if f < i.reserve_bytes + MIN_FREE_BYTES {
                    return Err(format!("the internal disk has {:.1} GB free and SkyCtl keeps {:.0} GB of it free for the system: free some space, or lower the reserve in Settings > Storage", f as f64 / 1e9, i.reserve_bytes as f64 / 1e9));
                }
            }
        }
        if i.free.is_some_and(|f| f < MIN_FREE_BYTES) {
            return Err(format!("storage almost full ({} MB free)", i.free.unwrap_or(0) / 1_000_000));
        }
        let dir = self.dir();
        writable(&dir).map_err(|e| format!("storage not writable: {e}{}", perm_hint_str(&e)))?;
        let mut g = self.gone.lock().unwrap();
        g.ready = Some((dir.clone(), g.remade, folder_id(&dir)));
        drop(g);
        Ok(dir)
    }

    /// Cheap check used while recording.
    /// `pending` is what is still in memory waiting to be written: it will use space too.
    pub fn running_problem(&self, pending: u64) -> Option<String> {
        let i = self.info();
        if !i.available {
            return Some(format!("storage not available: {}", i.problem.unwrap_or_default()));
        }
        // the folder is there but is not the one the recording started in: what is being written is in a deleted or moved folder
        let dir = self.dir();
        let g = self.gone.lock().unwrap();
        if g.ready.as_ref().is_some_and(|(d, remade, id)| *d == dir && (*remade != g.remade || *id != folder_id(&dir))) {
            return Some("the capture folder was deleted or moved while recording".into());
        }
        drop(g);
        guard(i.free, i.internal, i.reserve_bytes, pending)
    }

    /// How many bytes a recording until Stop may still add before it must end, keeping the file whole: what is free less what is still in memory
    /// (`pending`), three seconds of writing at `rate` bytes a second, the floor, and on the internal disk its reserve. `Err` when the drive is gone.
    pub fn room_to_record(&self, pending: u64, rate: u64) -> Result<u64, String> {
        let i = self.info();
        if !i.available {
            return Err(format!("storage not available: {}", i.problem.unwrap_or_default()));
        }
        #[cfg(test)]
        if let Some(v) = crate::config::read(&self.config_file).get("test_room_bytes").and_then(|v| v.as_u64()) {
            return Ok(v);
        }
        Ok(room(i.free, i.internal, i.reserve_bytes, pending, rate))
    }

    /// Drives and other mounted volumes that could hold captures (target folder: `<mount>/skyctl`).
    pub fn candidates(&self) -> Vec<Info> {
        let mounts = read_mounts();
        let mut internal = describe(&self.internal_dir, None, &mounts);
        self.mark_internal(&mut internal, &self.internal_dir, &mounts);
        // a relative --data-dir (a development run): the page chooses it by its path, which `select` wants absolute
        if let Ok(p) = std::path::absolute(&self.internal_dir) { internal.path = p.display().to_string(); }
        let mut out = vec![internal];
        out.extend(mounts.iter().filter(|m| is_removable_mount(&m.point)).map(|m| {
            // judged on the drive itself: the `skyctl` folder is created when selected
            let mut i = describe(&m.point, Some(&m.point), &mounts);
            i.path = capture_folder(&m.point).display().to_string();
            i
        }));
        // another disk or partition of the computer itself (a mini PC with a small system partition and a big `/home`)
        out.extend(mounts.iter().filter(|m| is_other_internal_disk(m)).map(|m| other_disk_candidate(m, &mounts)));
        out
    }

    /// Safely removes a drive: flushes it, unmounts it and (where possible) powers the port down. `mount_point` must
    /// be one of `candidates()`. Returns a message for the user.
    pub fn eject(&self, mount_point: &Path) -> Result<String, String> {
        self.forget_snapshot();
        #[cfg(windows)]
        if !is_removable_mount(mount_point) {
            return Err(crate::msg::keyed("storage.eject_fixed", &[]));
        }
        #[cfg(not(windows))]
        if !is_removable_mount(mount_point) {
            return Err("that is one of the computer's own disks, not a drive to unplug".into());
        }
        let mounts = read_mounts();
        let m = mounts
            .iter()
            .find(|m| m.point == mount_point && self.candidates().iter().any(|c| Path::new(&c.path).parent() == Some(&m.point)))
            .ok_or("that is not a removable drive")?
            .clone();
        // flush this filesystem only
        sync_filesystem(&m.point);
        #[cfg(windows)]
        return crate::platform::storage::eject(&m.point);
        #[cfg(target_os = "macos")]
        return crate::platform::storage::eject(&m.point);
        #[cfg_attr(any(windows, target_os = "macos"), allow(unreachable_code))]
        let run = |prog: &str, args: &[&str]| -> Result<(), String> {
            let o = std::process::Command::new(prog).args(args).output().map_err(|e| format!("{prog}: {e}"))?;
            if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
        };
        // udisks where a desktop runs it; then sudo; then `systemd-umount`, which is what a box without udisks (Nightbase, SkyCtl OS)
        // uses: it mounts a drive as a systemd unit and a polkit rule lets the service account stop that unit and nothing else.
        let point = m.point.display().to_string();
        run("udisksctl", &["unmount", "-b", &m.device])
            .or_else(|_| run("sudo", &["-n", "umount", &point]))
            .or_else(|_| run("systemd-umount", &[&point]))
            .map_err(|e| {
                // systemd-umount does not say "busy": a drive that is still mounted and has files open is busy
                let busy = if e.contains("busy") || (mount_still_there(&m.point) && !open_by(&m.point).is_empty()) {
                    let who = open_by(&m.point);
                    if who.is_empty() { " Something still has the drive open (a terminal whose folder is on the drive: type `cd ~` there; a file viewer).".to_string() }
                    else { format!(" Still open by: {}. Close it (a terminal: type `cd ~`) and try again.", who.join(", ")) }
                } else { String::new() };
                format!("could not unmount: {e}.{busy}")
            })?;
        // best effort: power off the whole device so it can be pulled safely
        let parent = std::process::Command::new("lsblk").args(["-no", "pkname", &m.device]).output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let powered = parent.as_deref().map(|p| run("udisksctl", &["power-off", "-b", &format!("/dev/{p}")]).is_ok()).unwrap_or(false);
        log::info!("storage: ejected {} ({})", m.point.display(), if powered { "powered off" } else { "unmounted" });
        Ok(if powered { "Safe to remove the drive.".into() } else { "Unmounted: safe to remove the drive.".into() })
    }

    /// Selects a directory (created if missing) after verifying it is writable, and saves the choice.
    pub fn select(&self, path: &Path) -> Result<Info, String> {
        self.select_as(path, true)
    }

    /// [`Storage::select`] for a caller: only an admin may choose a folder that is not on a drive the page lists (the Pi's own folder or a
    /// removable or fixed drive's mount); nobody may choose the folder of the box's own files or one that contains it.
    pub fn select_as(&self, path: &Path, admin: bool) -> Result<Info, String> {
        self.forget_snapshot();
        if !path.is_absolute() {
            return Err("path must be absolute".into());
        }
        if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return Err("path must not contain ..".into());
        }
        if self.is_protected(path) {
            return Err("this folder holds the computer's own settings and passwords: choose another".into());
        }
        if !admin {
            let want = canon_loose(path);
            let listed = self.candidates().into_iter().filter(|i| !i.internal).flat_map(|i| [Some(i.path), i.mount_point]).flatten().map(|p| canon_loose(Path::new(&p))).chain([canon_loose(&self.internal_dir)]).filter(|r| r.parent().is_some()).any(|root| want.starts_with(&root)); // (never the whole filesystem)
            if !listed {
                return Err("only an admin may choose a folder that is not on a drive the page lists".into());
            }
        }
        let mounts = read_mounts();
        if let Some(m) = containing_mount(path, &mounts) {
            if !path.starts_with(&m.point) || !m.point.exists() {
                return Err("mount point is not available".into());
            }
        }
        std::fs::create_dir_all(path).map_err(|e| format!("cannot create {}: {e}{}", path.display(), perm_hint(&e)))?;
        writable(path).map_err(|e| format!("{} is not writable by the SkyCtl service: {e}{}", path.display(), perm_hint_str(&e)))?;
        let dir = path.canonicalize().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let dir = crate::platform::plain(&dir);
        let mount = containing_mount(&dir, &mounts).cloned();
        let required_mount = mount.as_ref().map(|m| m.point.clone());
        let (uuid, rel) = match mount.as_ref().filter(|m| m.device.starts_with('/')) {
            Some(m) => (uuid_of(&m.device), dir.strip_prefix(&m.point).ok().map(|r| r.to_path_buf())),
            None => (None, None),
        };
        crate::config::set(&self.config_file, "data_dir", serde_json::json!(dir))?;
        // the drive is remembered by its UUID, so a different mount name next time does not matter
        crate::config::set(&self.config_file, "data_dir_uuid", serde_json::json!(uuid))?;
        crate::config::set(&self.config_file, "data_dir_rel", serde_json::json!(rel))?;
        let mut s = self.state.lock().unwrap();
        s.dir = dir;
        s.required_mount = required_mount;
        s.uuid = uuid;
        s.rel = rel;
        s.checked = Some(std::time::Instant::now());
        let mut i = describe(&s.dir, s.required_mount.as_deref(), &mounts);
        self.mark_internal(&mut i, &s.dir, &mounts);
        Ok(i)
    }
}

/// See `Storage::room_to_record`. A free space that cannot be read is taken as unlimited: the writer's own error then ends the recording.
pub fn room(free: Option<u64>, internal: bool, reserve: u64, pending: u64, rate: u64) -> u64 {
    let Some(f) = free else { return u64::MAX };
    let keep = if internal { reserve + INTERNAL_MARGIN } else { 0 };
    f.saturating_sub(keep + STOP_FREE_BYTES + pending + rate.saturating_mul(3))
}

/// Should a running recording stop for lack of space? On a removable drive when under 50 MB would be left; on the internal disk when
/// what is left after the frames still in memory are written would eat into the reserve kept for the system.
pub fn guard(free: Option<u64>, internal: bool, reserve: u64, pending: u64) -> Option<String> {
    let f = free?;
    if internal {
        // a margin of 1 GB: the check runs every 2 s and the disk takes a few hundred MB meanwhile
        let need = reserve + pending.min(f) + INTERNAL_MARGIN;
        (f < need + STOP_FREE_BYTES).then(|| format!("the internal disk is down to {:.1} GB free (keeping {:.0} GB for the system, and {:.1} GB still has to be written from memory)", f as f64 / 1e9, reserve as f64 / 1e9, pending as f64 / 1e9))
    } else {
        (f < STOP_FREE_BYTES).then(|| format!("disk full ({} MB left)", f / 1_000_000))
    }
}

/// Names of the programs that have a file or their working folder on the mount (Linux: from /proc), other than this one.
#[cfg(target_os = "linux")]
fn open_by(point: &Path) -> Vec<String> {
    let me = std::process::id().to_string();
    let mut names = std::collections::BTreeSet::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return vec![] };
    for e in rd.flatten() {
        let pid = e.file_name().to_string_lossy().to_string();
        if !pid.bytes().all(|b| b.is_ascii_digit()) || pid == me { continue; }
        let dir = e.path();
        let mut hit = std::fs::read_link(dir.join("cwd")).is_ok_and(|l| l.starts_with(point));
        if !hit {
            if let Ok(fds) = std::fs::read_dir(dir.join("fd")) {
                hit = fds.flatten().any(|f| std::fs::read_link(f.path()).is_ok_and(|l| l.starts_with(point)));
            }
        }
        if hit {
            names.insert(std::fs::read_to_string(dir.join("comm")).map(|s| s.trim().to_string()).unwrap_or(pid));
        }
    }
    names.into_iter().collect()
}
#[cfg(not(target_os = "linux"))]
fn open_by(_point: &Path) -> Vec<String> { vec![] }

fn perm_hint(e: &std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::PermissionDenied { PERM_HINT } else { "" }
}
fn perm_hint_str(e: &str) -> &'static str {
    if e.to_lowercase().contains("permission denied") { PERM_HINT } else { "" }
}
#[cfg(windows)]
const PERM_HINT: &str = " (access denied: choose a folder your Windows account may write to)";
#[cfg(target_os = "macos")]
const PERM_HINT: &str = " (permission denied: choose a folder your account may write to; for a USB drive or a card, allow SkyCtl under System Settings > Privacy & Security > Files and Folders)";
#[cfg(not(any(windows, target_os = "macos")))]
const PERM_HINT: &str = " (permission denied: auto-mounted drives belong to your login user; run `sudo skyctl-user <your-login>` to run the service as that user)";

/// The USB link speed of the drive behind `/dev/sdX1` in Mbit/s (Linux only).
#[cfg(target_os = "linux")]
pub fn drive_link_mbps(device: &str) -> Option<u32> {
    let name = device.strip_prefix("/dev/")?;
    let real = std::fs::canonicalize(format!("/sys/class/block/{name}")).ok()?;
    let usb = real.ancestors().find(|a| a.join("idVendor").exists())?;
    std::fs::read_to_string(usb.join("speed")).ok()?.trim().parse().ok()
}
#[cfg(not(target_os = "linux"))]
pub fn drive_link_mbps(_device: &str) -> Option<u32> {
    None
}

/// What a drive on this USB link sustains when written for minutes, in MB/s, or `None` when the link is not known. USB 2 is a measured
/// figure (28 MB/s on the owner's drive, 2026-11-28); USB 3 is a typical SSD behind it and not measured here.
pub fn write_estimate_mb_s(link_mbps: Option<u32>) -> Option<f64> {
    match link_mbps? {
        0..=480 => Some(28.0),
        _ => Some(250.0),
    }
}

/// The USB link speed (Mbit/s) of the open camera, found by name among the USB devices of the makers that have drivers here (ZWO,
/// Player One). When a USB 3 camera falls back to USB 2 it shows up at 480 behind its own hub; on USB 3 it is at 5000.
#[cfg(target_os = "linux")]
pub fn camera_usb_speed(camera_name: &str) -> Option<u32> {
    let want = camera_name.to_lowercase();
    let read = |dir: &Path, f: &str| std::fs::read_to_string(dir.join(f)).ok().map(|s| s.trim().to_string());
    let mut best: Option<u32> = None;
    for e in std::fs::read_dir("/sys/bus/usb/devices").ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.contains(':') || n.starts_with("usb") {
            continue;
        }
        let p = e.path();
        if !matches!(read(&p, "idVendor").as_deref(), Some("03c3") | Some("a0a0")) {
            continue;
        }
        let product = read(&p, "product").unwrap_or_default().to_lowercase();
        if product.is_empty() || !want.contains(&product) {
            continue;
        }
        if let Some(sp) = read(&p, "speed").and_then(|s| s.parse::<u32>().ok()) {
            best = Some(best.map_or(sp, |b| b.max(sp)));
        }
    }
    best
}
#[cfg(not(target_os = "linux"))]
pub fn camera_usb_speed(_camera_name: &str) -> Option<u32> {
    None
}

/// Whether a camera at `speed_mbps` runs slower than it could: below USB 3, for a camera that is not USB 2 only (the ASI120 family is).
pub fn usb_link_is_slow(camera_name: &str, speed_mbps: u32) -> bool {
    speed_mbps < 5000 && !camera_name.to_lowercase().contains("asi120")
}

/// What is wrong with a mounted drive that is still listed: unplugged without ejecting (its device is gone but the mount is left over),
/// or mounted read-only because the kernel found errors in the filesystem (what a pulled drive comes back as). Said in words, with what to do.
fn drive_trouble(m: &Mount) -> Option<String> {
    let gone = m.device.starts_with("/dev/") && !Path::new(&m.device).exists();
    if gone {
        return Some(format!("{} was unplugged without being ejected: its mount is left over and cannot be written. Plug the drive in again; if it comes back under a new name the app finds it by its label, otherwise choose it in Settings > Storage. Eject before unplugging next time.", m.point.display()));
    }
    #[cfg(windows)]
    if m.read_only {
        return Some(format!("{} is read-only: check the drive's write-protect switch, or let Windows check it (Properties > Tools > Check).", m.point.display()));
    }
    #[cfg(target_os = "macos")]
    if m.read_only {
        return Some(format!("{} is read-only: check the drive's write-protect switch, or check it with Disk Utility (First Aid). Drives formatted NTFS can only be read on a Mac.", m.point.display()));
    }
    if m.read_only && !matches!(m.fstype.as_str(), "iso9660" | "squashfs" | "erofs") {
        return Some(format!("{} is mounted read-only: the filesystem has errors, usually after the drive was pulled without ejecting. Nothing can be recorded to it until it is checked: unmount it and {check}, then plug it in again.", m.point.display(), check = if cfg!(target_os = "linux") { format!("run `sudo fsck.vfat -a {}` (or `fsck -fy`) on this computer", if m.device.is_empty() { "<device>" } else { &m.device }) } else { "check it with the system's disk tool (First Aid in Disk Utility on a Mac, chkdsk on Windows)".to_string() }));
    }
    None
}

/// The bytes of the files below `dir` (links not followed); stops after `max_files` files.
fn dir_bytes(dir: &Path, max_files: usize) -> u64 {
    dir_bytes_until(dir, max_files, &|| false).unwrap_or(0)
}

/// [`dir_bytes`] that gives up (`None`) as soon as `stop()` is true, checked at every folder and every 256 files.
fn dir_bytes_until(dir: &Path, max_files: usize, stop: &dyn Fn() -> bool) -> Option<u64> {
    let (mut total, mut files, mut stack) = (0u64, 0usize, vec![dir.to_path_buf()]);
    while let Some(d) = stack.pop() {
        if stop() {
            return None;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if files % 256 == 255 && stop() {
                return None;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                stack.push(e.path());
            } else if t.is_file() {
                files += 1;
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
                if files >= max_files {
                    return Some(total);
                }
            }
        }
    }
    Some(total)
}

/// The calling thread gets the lowest scheduling priority (and, where the kernel has it, idle I/O priority) so that counting files never
/// competes with the camera's writes.
pub(crate) fn lower_thread_priority() {
    #[cfg(any(windows, target_os = "macos"))]
    crate::platform::priority::background_thread();
    #[cfg(target_os = "linux")]
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 19);
        // ioprio_set(IOPRIO_WHO_PROCESS = 1, tid, IOPRIO_CLASS_IDLE (3) << 13)
        libc::syscall(libc::SYS_ioprio_set, 1, tid as libc::c_int, 3 << 13);
    }
}

/// Is something still mounted at `point` (after an unmount that failed).
fn mount_still_there(point: &Path) -> bool {
    read_mounts().iter().any(|m| m.point == point)
}

/// Where a drive somebody plugged in is mounted.
pub(crate) fn is_removable_mount(point: &Path) -> bool {
    #[cfg(windows)]
    if crate::platform::storage::is_removable(point) {
        return true;
    }
    ["/media", "/mnt", "/run/media", "/Volumes"].iter().any(|p| point.starts_with(p))
}

/// A mounted partition of the computer's own disks that is neither the root, nor boot, nor a plugged-in drive: for example `/home` or `/data`.
fn is_other_internal_disk(m: &Mount) -> bool {
    // on Windows the list holds drive letters other than the system's: what is not removable is another disk of the computer
    #[cfg(windows)]
    if crate::platform::storage::drive_root(&m.point).is_some() {
        return !is_removable_mount(&m.point);
    }
    let p = m.point.as_path();
    m.device.starts_with("/dev/")
        && !m.device.starts_with("/dev/loop")
        && matches!(m.fstype.as_str(), "ext2" | "ext3" | "ext4" | "xfs" | "btrfs" | "f2fs")
        && p != Path::new("/")
        && !is_removable_mount(p)
        && !["/boot", "/snap", "/var/snap", "/sys", "/proc", "/dev", "/run"].iter().any(|x| p.starts_with(x))
}

/// The account this service runs as (the installing user after `sudo apt install`, or `skyctl`), for the command a hint shows.
#[cfg(unix)]
fn service_user() -> String {
    unsafe {
        let pw = libc::getpwuid(libc::geteuid());
        if pw.is_null() {
            return "skyctl".into();
        }
        std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned()
    }
}
/// The home folder of the account this service runs as (from the password file, never from `$HOME`), if it has one that exists.
#[cfg(unix)]
fn service_home() -> Option<PathBuf> {
    unsafe {
        let pw = libc::getpwuid(libc::geteuid());
        if pw.is_null() || (*pw).pw_dir.is_null() {
            return None;
        }
        let h = PathBuf::from(std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned());
        h.is_dir().then_some(h)
    }
}
#[cfg(not(unix))]
fn service_home() -> Option<PathBuf> { None }
#[cfg(not(unix))]
fn service_user() -> String { "skyctl".into() }

// rustflare-legacy:begin
// KEPT FOR GOOD (not part of the 0.27 removal): a drive made before the rename holds its recordings in `rustflare`, and they are never moved.
/// The name of the folder for recordings under `parent`: `skyctl`, unless the drive already holds one called `rustflare` (the name before the
/// rename to SkyCtl, ADR 0059), which is used as it is: a drive's recordings are never split over two folders, and nothing is moved.
const OLD_FOLDER_NAME: &str = "rustflare"; // rustflare-legacy
pub fn capture_folder(parent: &Path) -> PathBuf {
    let old = parent.join(OLD_FOLDER_NAME);
    if old.is_dir() { old } else { parent.join("skyctl") }
}
// rustflare-legacy:end

/// Where the folder for recordings goes on the partition mounted at `point`, and the folder that must be writable to make it: in the home of the
/// account the service runs as when that home is on the partition, otherwise at the top of the partition.
fn candidate_folder(point: &Path, home: Option<&Path>) -> (PathBuf, PathBuf) {
    match home {
        Some(h) if h.starts_with(point) && h != point => (capture_folder(h), h.to_path_buf()),
        _ => (capture_folder(point), point.to_path_buf()),
    }
}

/// The entry for another internal disk: captures go in `<mount>/skyctl`. The service runs as its own user, so when the folder cannot
/// be made the entry says which command makes it (a disk mounted at `/home` belongs to root).
fn other_disk_candidate(m: &Mount, mounts: &[Mount]) -> Info {
    // the home of the account this service runs as, when it is on this partition: that account can make a folder there without any command
    let (dir, parent) = candidate_folder(&m.point, service_home().as_deref());
    let mut i = describe(if dir.is_dir() { &dir } else { &parent }, Some(&m.point), mounts);
    i.path = dir.display().to_string();
    i.label = format!("Internal disk {}", m.point.display());
    if !cfg!(any(windows, target_os = "macos")) && !dir.is_dir() && i.problem.as_deref().is_some_and(|p| p.starts_with("not writable")) {
        let user = service_user();
        i.problem = Some(format!("make the folder first: sudo install -d -o {user} -g {user} {}", dir.display()));
    }
    i
}

fn describe(dir: &Path, required_mount: Option<&Path>, mounts: &[Mount]) -> Info {
    let label = required_mount
        .and_then(|m| m.file_name())
        .or_else(|| dir.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| dir.display().to_string());
    let mount = containing_mount(dir, mounts);
    let mut problem = None;
    if let Some(req) = required_mount {
        if !mounts.iter().any(|m| m.point == req) {
            problem = Some(format!("{} is not mounted (drive removed?)", req.display()));
        }
    }
    if problem.is_none() {
        problem = mount.and_then(drive_trouble);
    }
    let exists = dir.is_dir();
    if problem.is_none() && !exists {
        // For a candidate the folder is simply created on selection; only flag a missing *current* dir.
        problem = Some(format!("{} does not exist (deleted or moved?): make it again, or choose another folder in Settings > Storage", dir.display()));
    }
    let probe = if exists { dir } else { required_mount.unwrap_or(dir) };
    let (total, free) = if problem.as_deref().is_some_and(|p| p.contains("not mounted")) { (None, None) } else { space(probe).unzip() };
    if problem.is_none() {
        if let Err(e) = may_write(dir) {
            problem = Some(format!("not writable: {e}{}", perm_hint_str(&e)));
        }
    }
    let fstype = mount.map(|m| m.fstype.clone());
    Info {
        path: dir.display().to_string(),
        label,
        mount_point: mount.map(|m| m.point.display().to_string()),
        max_file_bytes: fstype.as_deref().and_then(max_file_bytes),
        fstype,
        total,
        free,
        available: problem.is_none(),
        problem,
        internal: false,
        sd_card: false,
        folder_used: None,
        folder_used_age_s: None,
        fixed: mount.is_some_and(|m| !is_removable_mount(&m.point)),
        reserve_bytes: 0,
        link_mbps: mount.and_then(|m| drive_link_mbps(&m.device)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_storage_answer_comes_within_the_deadline_while_the_drive_is_blocked() {
        let dir = std::env::temp_dir().join(format!("skyctl-snap-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let st = std::sync::Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        // the "drive": a computation that blocks until the test lets it go
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (started_tx, started) = std::sync::mpsc::channel::<()>();
        // nothing to give yet: the call ends at its deadline with nothing, it does not hang
        let t0 = std::time::Instant::now();
        let r = st.snapshot(std::time::Duration::from_millis(100), move |_| { started_tx.send(()).unwrap(); wait.recv().ok(); serde_json::json!({ "current": 1 }) }).await;
        assert!(r.is_none() && t0.elapsed() < std::time::Duration::from_secs(2));
        started.recv().unwrap();
        // an old answer is given back as stale while the blocked one still runs (and no second computation starts)
        *st.snap.lock().unwrap() = Some((std::time::Instant::now() - std::time::Duration::from_secs(10), serde_json::json!({ "current": 0 })));
        let r = st.snapshot(std::time::Duration::from_millis(100), |_| panic!("only one computation at a time")).await.unwrap();
        assert_eq!(r["current"], 0);
        assert_eq!(r["stale"], true);
        assert!(r["age_s"].as_f64().unwrap() >= 10.0);
        // the drive answers: the next call is fresh
        go.send(()).unwrap();
        let mut fresh = None;
        for _ in 0..500 {
            let r = st.snapshot(std::time::Duration::from_millis(100), |_| serde_json::json!({ "current": 2 })).await.unwrap();
            if r["stale"] == false { fresh = Some(r); break; }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(fresh.unwrap()["current"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counting_the_folder_stops_when_a_capture_starts_and_never_runs_on_info() {
        let dir = std::env::temp_dir().join(format!("skyctl-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/f"), vec![0u8; 10]).unwrap();
        assert_eq!(dir_bytes_until(&dir, 100, &|| false), Some(10));
        assert_eq!(dir_bytes_until(&dir, 100, &|| true), None);
        let st = std::sync::Arc::new(Storage::load(dir.join("cfg.json"), dir.join("a")));
        // info() reads the cache only: nothing counted yet, so nothing is shown, and it did not walk
        assert!(st.info().folder_used.is_none());
        st.refresh_folder_used(|| true); // a capture is writing: no walk
        assert!(!st.walking.load(std::sync::atomic::Ordering::SeqCst));
        st.refresh_folder_used(|| false);
        for _ in 0..500 {
            if st.info().folder_used.is_some() { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(st.info().folder_used, Some(10));
        assert!(st.info().folder_used_age_s.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_mounts_with_escaped_spaces() {
        let m = parse_mounts("/dev/sda1 /media/user/MY\\040DRIVE vfat rw,nosuid 0 0\nproc /proc proc rw 0 0\n");
        assert_eq!(m[0].point, PathBuf::from("/media/user/MY DRIVE"));
        assert_eq!(m[0].fstype, "vfat");
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn picks_most_specific_mount_and_ignores_root() {
        let m = parse_mounts("/dev/a / ext4 rw 0 0\n/dev/b /media/x vfat rw 0 0\n/dev/c /media/x/inner ext4 rw 0 0\n");
        assert_eq!(containing_mount(Path::new("/media/x/inner/d"), &m).unwrap().fstype, "ext4");
        assert_eq!(containing_mount(Path::new("/media/x/d"), &m).unwrap().fstype, "vfat");
        assert!(containing_mount(Path::new("/var/lib"), &m).is_none());
    }

    #[test]
    fn a_usb_2_drive_is_slow_and_a_usb_3_drive_is_not_and_an_unknown_one_is_not_guessed() {
        assert_eq!(write_estimate_mb_s(Some(480)), Some(28.0));
        assert!(write_estimate_mb_s(Some(5000)).unwrap() > 100.0);
        assert_eq!(write_estimate_mb_s(None), None);
    }

    #[test]
    fn a_camera_below_usb_3_is_slow_unless_it_is_a_usb_2_camera() {
        assert!(usb_link_is_slow("ZWO ASI533MC Pro", 480));
        assert!(!usb_link_is_slow("ZWO ASI533MC Pro", 5000));
        assert!(!usb_link_is_slow("ZWO ASI120MM Mini", 480));
    }

    #[test]
    fn a_drive_that_holds_a_rustflare_folder_keeps_using_it() { // rustflare-legacy:begin
        let base = std::env::temp_dir().join(format!("skyctl-folder-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old_drive, new_drive) = (base.join("old"), base.join("new"));
        std::fs::create_dir_all(old_drive.join("rustflare")).unwrap();
        std::fs::create_dir_all(&new_drive).unwrap();
        assert_eq!(capture_folder(&old_drive), old_drive.join("rustflare"), "the existing folder is used, never a second one");
        assert_eq!(capture_folder(&new_drive), new_drive.join("skyctl"), "a drive chosen fresh gets the new name");
        assert_eq!(candidate_folder(&old_drive, None).0, old_drive.join("rustflare"));
        let _ = std::fs::remove_dir_all(&base);
    } // rustflare-legacy:end

    #[test]
    fn fat_has_a_file_limit_others_do_not() {
        assert_eq!(max_file_bytes("vfat"), Some(4 * 1024 * 1024 * 1024 - 1));
        assert_eq!(max_file_bytes("exfat"), None);
        assert_eq!(max_file_bytes("ext4"), None);
    }

    /// The capture folder deleted while the program runs: the next use makes it again, and a recording that started in the old one is told to stop.
    #[test]
    fn a_deleted_capture_folder_is_made_again_and_stops_the_recording_in_it() {
        let base = std::env::temp_dir().join(format!("skyctl-storage-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let dir = base.join("SkyCtl");
        let st = Storage::load(base.join("cfg.json"), dir.clone());
        st.ensure_ready().unwrap();
        assert_eq!(st.running_problem(0), None);
        assert_eq!(st.tend(), None);

        std::fs::remove_dir_all(&dir).unwrap();
        assert!(st.running_problem(0).unwrap().contains("deleted or moved"));
        assert!(dir.is_dir(), "made again");
        assert_eq!(st.tend(), Some(dir.clone()), "said once");
        assert_eq!(st.tend(), None);
        assert!(st.ensure_ready().is_ok(), "the next recording starts");
        assert_eq!(st.running_problem(0), None);

        // moved away (the bin) and made again by somebody else before anybody looked: still another folder
        #[cfg(unix)]
        {
            std::fs::rename(&dir, base.join("trash")).unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            assert!(st.running_problem(0).unwrap().contains("deleted or moved"));
        }
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn select_persists_and_reloads() {
        let base = std::env::temp_dir().join(format!("skyctl-storage-test-{}", std::process::id()));
        let cfg = base.join("cfg.json");
        std::fs::create_dir_all(&base).unwrap();
        let st = Storage::load(cfg.clone(), base.join("default"));
        assert_eq!(st.dir(), base.join("default"));
        let info = st.select(&base.join("chosen")).unwrap();
        assert!(info.available && info.free.is_some(), "{info:?}");
        let again = Storage::load(cfg, base.join("default"));
        let chosen = base.join("chosen").canonicalize().unwrap();
        #[cfg(windows)]
        let chosen = crate::platform::plain(&chosen);
        assert_eq!(again.dir(), chosen);
        assert!(again.ensure_ready().is_ok());
        assert!(st.select(Path::new("relative/path")).is_err());
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn another_partition_of_the_computers_own_disk_is_offered_but_the_system_ones_are_not() {
        let m = |dev: &str, point: &str, fs: &str| Mount { device: dev.into(), point: point.into(), fstype: fs.into(), read_only: false };
        assert!(is_other_internal_disk(&m("/dev/sda3", "/home", "ext4")));
        assert!(is_other_internal_disk(&m("/dev/nvme0n1p4", "/data", "xfs")));
        assert!(!is_other_internal_disk(&m("/dev/sda2", "/", "ext4")));
        assert!(!is_other_internal_disk(&m("/dev/sda1", "/boot/efi", "vfat")));
        assert!(!is_other_internal_disk(&m("/dev/sda1", "/boot", "ext4")));
        assert!(!is_other_internal_disk(&m("/dev/loop3", "/snap/core/1", "squashfs")));
        assert!(!is_other_internal_disk(&m("/dev/sdb1", "/media/pi/DRIVE", "ext4")));
        assert!(!is_other_internal_disk(&m("tmpfs", "/tmp", "tmpfs")));
    }

    #[test]
    fn the_folder_goes_in_the_service_accounts_home_when_that_is_on_the_partition() {
        let (dir, parent) = candidate_folder(Path::new("/home"), Some(Path::new("/home/jose")));
        assert_eq!((dir, parent), (PathBuf::from("/home/jose/skyctl"), PathBuf::from("/home/jose")));
        // a home on another partition, no home, or a home that is the mount point itself: the top of the partition
        assert_eq!(candidate_folder(Path::new("/data"), Some(Path::new("/home/jose"))).0, PathBuf::from("/data/skyctl"));
        assert_eq!(candidate_folder(Path::new("/data"), None).0, PathBuf::from("/data/skyctl"));
        assert_eq!(candidate_folder(Path::new("/home"), Some(Path::new("/home"))).0, PathBuf::from("/home/skyctl"));
    }

    #[test]
    fn eject_is_refused_for_the_computers_own_disks() {
        let st = Storage::load(std::env::temp_dir().join("rf-eject-own.json"), std::env::temp_dir());
        assert!(st.eject(Path::new("/home")).is_err());
    }

    #[test]
    fn a_folder_is_measured_by_its_files() {
        let d = std::env::temp_dir().join(format!("rf-dirbytes-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("x"), vec![0u8; 1000]).unwrap();
        std::fs::write(d.join("a/b/y"), vec![0u8; 234]).unwrap();
        assert_eq!(dir_bytes(&d, 100), 1234);
        assert!(dir_bytes(&d, 1) <= 1000);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_emmc_is_not_taken_for_an_sd_card() {
        let sys = std::env::temp_dir().join(format!("skyctl-mmc-{}", std::process::id()));
        for (disk, kind) in [("mmcblk0", "MMC\n"), ("mmcblk1", "SD\n")] {
            std::fs::create_dir_all(sys.join("block").join(disk).join("device")).unwrap();
            std::fs::write(sys.join("block").join(disk).join("device/type"), kind).unwrap();
        }
        let root = |d: &str| [Mount { device: d.into(), point: "/".into(), fstype: "ext4".into(), read_only: false }];
        assert!(!root_is_sd_card_in(&root("/dev/mmcblk0p7"), &sys));
        assert!(root_is_sd_card_in(&root("/dev/mmcblk1p2"), &sys));
        assert!(root_is_sd_card_in(&root("/dev/mmcblk2p2"), &sys), "a kernel that does not say: a card, as before");
        std::fs::remove_dir_all(sys).ok();
    }

    #[test]
    fn a_memory_filesystem_is_not_a_drive_and_the_internal_disk_is_named_by_what_it_is() {
        let tmp = Mount { device: "tmpfs".into(), point: "/tmp".into(), fstype: "tmpfs".into(), read_only: false };
        let sd = Mount { device: "/dev/mmcblk0p2".into(), point: "/".into(), fstype: "ext4".into(), read_only: false };
        let nvme = Mount { device: "/dev/nvme0n1p2".into(), point: "/".into(), fstype: "ext4".into(), read_only: false };
        let usb = Mount { device: "/dev/sda1".into(), point: "/media/me/DRIVE".into(), fstype: "exfat".into(), read_only: false };
        // a folder under a tmpfs /tmp is on the root disk, not on a drive; a real drive still is one
        let m = [sd.clone(), tmp.clone(), usb.clone()];
        assert!(containing_mount(Path::new("/tmp/skyctl-test/data"), &m).is_none());
        assert_eq!(containing_mount(Path::new("/media/me/DRIVE/skyctl"), &m).unwrap().fstype, "exfat");
        // the Pi's SD card keeps its name, a mini PC's disk does not claim to be one
        assert!(root_is_sd_card(&[sd.clone()]));
        assert!(!root_is_sd_card(&[nvme.clone(), usb.clone()]) && !root_is_sd_card(&[]));
        assert_eq!(internal_label(&[sd, tmp.clone()]), "Internal storage (SD card)");
        assert_eq!(internal_label(&[nvme, tmp]), "Internal storage");
        assert_eq!(internal_label(&[]), "Internal storage");
    }

    fn mount(dev: &str, point: &str) -> Mount { Mount { device: dev.into(), point: point.into(), fstype: "vfat".into(), read_only: false } }

    #[test]
    fn a_saved_drive_that_is_not_mounted_is_reported_as_such_and_nothing_is_made_for_it() {
        let d = std::env::temp_dir().join(format!("skyctl-unmounted-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cfg = d.join("cfg.json");
        let saved = "/media/nobody-here/STICK/skyctl";
        std::fs::write(&cfg, serde_json::json!({ "data_dir": saved, "data_dir_uuid": "ABCD-1234", "data_dir_rel": "skyctl" }).to_string()).unwrap();
        let i = Storage::load(cfg, d.join("data")).info();
        assert!(!i.available && !i.internal, "{i:?}");
        assert!(i.problem.as_deref().is_some_and(|p| p.contains("not mounted")), "{i:?}");
        assert!(!Path::new(saved).exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_deleted_capture_folder_is_made_again_only_on_the_drive_it_was_chosen_on() {
        let d = std::env::temp_dir().join(format!("skyctl-restore-folder-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let m = [mount("/dev/sda1", d.to_str().unwrap())];
        let uuids = |_: &str| Some("ABCD-1234".to_string());
        let dir = d.join("skyctl");
        assert!(!restore_capture_folder(&dir, "FFFF-0000", &m, &uuids), "another drive");
        assert!(!restore_capture_folder(&d.join("elsewhere"), "ABCD-1234", &m, &uuids), "not a folder of ours");
        assert!(!dir.exists());
        assert!(restore_capture_folder(&dir, "ABCD-1234", &m, &uuids) && dir.is_dir());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_drive_is_found_again_by_its_uuid_whatever_its_mount_name() {
        let uuids = |d: &str| match d { "/dev/sda1" => Some("ABCD-1234".to_string()), "/dev/sdb1" => Some("FFFF-0000".to_string()), _ => None };
        let rel = Path::new("skyctl");
        // mounted as ASTRODRIVE
        let m1 = [mount("/dev/mmcblk0p2", "/"), mount("/dev/sda1", "/media/astropi/ASTRODRIVE")];
        assert_eq!(resolve_uuid("ABCD-1234", rel, &m1, &uuids), Some((PathBuf::from("/media/astropi/ASTRODRIVE/skyctl"), PathBuf::from("/media/astropi/ASTRODRIVE"))));
        // the same drive, now mounted as ASTRODRIVE1, and another drive that must not be confused with it
        let m2 = [mount("/dev/sdb1", "/media/astropi/ASTRODRIVE"), mount("/dev/sda1", "/media/astropi/ASTRODRIVE1")];
        assert_eq!(resolve_uuid("ABCD-1234", rel, &m2, &uuids).unwrap().0, PathBuf::from("/media/astropi/ASTRODRIVE1/skyctl"));
        // not mounted at all
        assert_eq!(resolve_uuid("ABCD-1234", rel, &[mount("/dev/mmcblk0p2", "/")], &uuids), None);
    }

    #[test]
    fn an_old_setting_follows_a_renamed_mount_only_when_it_is_unambiguous() {
        let old = removable_root(Path::new("/media/astropi/ASTRODRIVE/skyctl")).unwrap();
        assert_eq!(old, PathBuf::from("/media/astropi/ASTRODRIVE"));
        assert_eq!(removable_root(Path::new("/run/media/pi/DISK/x/y")).unwrap(), PathBuf::from("/run/media/pi/DISK"));
        // Nightbase and SkyCtl OS mount a card under /media/astro/<label> (a second one with the same label gets a number)
        assert_eq!(removable_root(Path::new("/media/astro/CARD/skyctl")).unwrap(), PathBuf::from("/media/astro/CARD"));
        assert!(is_removable_mount(Path::new("/media/astro/CARD1")));
        let one = [mount("/dev/sda1", "/media/astro/CARD1")];
        assert_eq!(renamed_mount(Path::new("/media/astro/CARD"), &one).unwrap().point, PathBuf::from("/media/astro/CARD1"));
        assert_eq!(removable_root(Path::new("/var/lib/skyctl/captures")), None);
        let one = [mount("/dev/sda1", "/media/astropi/ASTRODRIVE1"), mount("/dev/sdc1", "/media/astropi/OTHER")];
        assert_eq!(renamed_mount(&old, &one).unwrap().point, PathBuf::from("/media/astropi/ASTRODRIVE1"));
        let two = [mount("/dev/sda1", "/media/astropi/ASTRODRIVE1"), mount("/dev/sdb1", "/media/astropi/ASTRODRIVE2")];
        assert!(renamed_mount(&old, &two).is_none(), "two candidates: do not guess");
        assert!(renamed_mount(&old, &[mount("/dev/sda1", "/media/astropi/ASTRODRIVEX")]).is_none(), "only digits may follow the old name");
    }

    #[test]
    fn a_left_over_or_read_only_mount_is_explained() {
        let m = parse_mounts("/dev/sdb1 /media/x/DRIVE vfat rw,nosuid 0 0\n/dev/sdc1 /media/x/OTHER vfat ro,nosuid 0 0\n");
        assert!(!m[0].read_only && m[1].read_only);
        let stale = Mount { device: "/dev/does-not-exist-sdz9".into(), point: "/media/x/GONE".into(), fstype: "vfat".into(), read_only: false };
        assert!(drive_trouble(&stale).unwrap().contains("unplugged without being ejected"));
        // (a device that exists: /dev/null, which Windows does not have; its drives are not below /dev/ at all)
        let there = if cfg!(windows) { "//?/Volume{0}/" } else { "/dev/null" };
        let ro = Mount { device: there.into(), point: "/media/x/DIRTY".into(), fstype: "vfat".into(), read_only: true };
        assert!(drive_trouble(&ro).unwrap().contains(if cfg!(windows) { "write-protect" } else if cfg!(target_os = "macos") { "Disk Utility" } else { "fsck.vfat" }));
        let fine = Mount { device: there.into(), point: "/media/x/OK".into(), fstype: "vfat".into(), read_only: false };
        assert_eq!(drive_trouble(&fine), None);
    }

    #[test]
    fn a_recording_until_stop_leaves_room_for_what_is_still_to_be_written() {
        const MB: u64 = 1_000_000;
        // a removable drive: the floor, the frames in memory and three seconds of writing are not room to record into
        assert_eq!(room(Some(2_000 * MB), false, 0, 500 * MB, 250 * MB), 2_000 * MB - STOP_FREE_BYTES - 500 * MB - 750 * MB);
        assert_eq!(room(Some(400 * MB), false, 0, 0, 250 * MB), 0);
        // the internal disk also keeps its reserve
        assert_eq!(room(Some(8_000 * MB), true, 8_000 * MB, 0, MB), 0);
        assert_eq!(room(None, false, 0, 0, MB), u64::MAX);
    }

    #[test]
    fn the_internal_disk_keeps_a_reserve_for_the_system_and_counts_what_is_still_in_memory() {
        const GB: u64 = 1_000_000_000;
        // a removable drive stops at 50 MB
        assert_eq!(guard(Some(10 * GB), false, 0, 4 * GB), None);
        assert!(guard(Some(40_000_000), false, 0, 0).is_some());
        // the internal disk: 8 GB kept, plus what is queued
        assert_eq!(guard(Some(20 * GB), true, 8 * GB, 4 * GB), None);
        assert!(guard(Some(11 * GB), true, 8 * GB, 4 * GB).is_some(), "11 GB free, 4 GB still to write: the reserve would be eaten");
        assert!(guard(Some(12_500_000_000), true, 8 * GB, 4 * GB).is_some(), "12.5 GB free is inside the 1 GB margin");
        assert_eq!(guard(Some(13_200_000_000), true, 8 * GB, 4 * GB), None);
        assert!(guard(Some(8 * GB), true, 8 * GB, 0).is_some());
        assert_eq!(guard(None, true, 8 * GB, 0), None);
    }

    #[test]
    fn the_internal_disk_is_offered_as_a_place_to_record_with_its_reserve() {
        let d = std::env::temp_dir().join(format!("rf-internal-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // a temp folder on a mounted volume (TMPDIR on an external drive) is a drive of its own, never the computer's own disk: nothing to check there
        if cfg!(target_os = "macos") && containing_mount(&d, &read_mounts()).is_some() {
            eprintln!("skipped: {} is on a mounted volume, not on the computer's own disk", d.display());
            let _ = std::fs::remove_dir_all(&d);
            return;
        }
        let s = Storage::load(d.join("cfg.json"), d.join("captures"));
        let c = s.candidates();
        let i = c.iter().find(|i| i.internal).expect("the internal disk is a candidate");
        assert_eq!(i.reserve_bytes, i.total.map_or(8_000_000_000, |t| 8_000_000_000u64.min(t / 4)));
        assert!(s.info().internal, "the default folder is the internal disk");
        s.set_reserve_gb(12.0).unwrap();
        assert_eq!(s.reserve_bytes(), 12_000_000_000);
        assert!(s.set_reserve_gb(1.0).is_err() && s.set_reserve_gb(500.0).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn removed_drive_is_unavailable() {
        let mounts = parse_mounts("/dev/a / ext4 rw 0 0\n");
        let i = describe(Path::new("/media/u/DRIVE/skyctl"), Some(Path::new("/media/u/DRIVE")), &mounts);
        assert!(!i.available);
        assert!(i.problem.unwrap().contains("not mounted"));
    }
}
