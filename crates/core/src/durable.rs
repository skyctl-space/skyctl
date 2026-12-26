//! Crash-safe saving of a file that is the product (a FITS frame, a stack, a master): the bytes go to `<name>.part` in the SAME folder, the
//! file is synced, renamed to its final name and the folder is synced. Whatever instant the power goes, the final name is either absent or a
//! whole file; a killed writer leaves only a `.part`, which no lister, stacker or counter reads (docs/project/deep-sky/persistent-run.md).
//!
//! The capture drive may be exFAT or FAT32 (the Pi's is exFAT): a folder cannot always be synced there (`EINVAL`, `ENOTSUP`, or a refused
//! open). That never fails a save: the file's own sync and the rename carry the guarantee, the folder sync is a best effort and the first
//! refusal is logged once.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// The suffix of a file being written. Listings, the stacker and the library ignore it.
pub const PART_SUFFIX: &str = ".part";

/// How much of the save to force to the drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sync {
    /// The file's data, then the rename, then the folder (one frame that must count: a sequence frame, a stack, a master).
    Full,
    /// The file's data and the rename; the folder is left to `sync_dir`, once for a whole burst.
    File,
}

/// The names of the steps where a test (or a `sim-faults` build) may cut the power; the server turns them into its crash points.
pub mod points {
    pub const PART_WRITTEN: &str = "fits.part_written";
    pub const PART_SYNCED: &str = "fits.part_synced";
    pub const RENAMED: &str = "fits.renamed";
}

static HOOK: OnceLock<fn(&'static str)> = OnceLock::new();

/// Installs the function called at each named step (the server's crash points). Never set in the package.
pub fn set_hook(f: fn(&'static str)) {
    let _ = HOOK.set(f);
}

#[cfg(test)]
thread_local! {
    static TEST_ARM: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

fn step(name: &'static str) {
    if let Some(h) = HOOK.get() {
        h(name);
    }
    #[cfg(test)]
    if TEST_ARM.with(|a| a.get()) == Some(name) {
        TEST_ARM.with(|a| a.set(None));
        std::panic::resume_unwind(Box::new(name));
    }
}

/// `<path>.part`
pub fn part_path(path: &Path) -> PathBuf {
    let mut n = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    n.push(PART_SUFFIX);
    path.with_file_name(n)
}

pub fn is_part(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().ends_with(PART_SUFFIX))
}

static DIR_SYNC_WARNED: AtomicBool = AtomicBool::new(false);

/// Syncs a folder so a rename in it survives a power cut. A drive that cannot (exFAT, FAT32, some network shares) is not an error: logged once.
pub fn sync_dir(dir: &Path) {
    let r = std::fs::File::open(dir).and_then(|d| d.sync_all());
    if let Err(e) = r {
        if !DIR_SYNC_WARNED.swap(true, Ordering::Relaxed) {
            log::warn!("cannot sync the folder {} ({e}): this drive does not support it; saves rely on the file's own sync and the rename", dir.display());
        }
    }
}

/// Writes `chunks` (in order) as `path`, crash safely. On an error the `.part` is removed; the final name is never touched until the whole
/// file is on the drive. An existing `path` is replaced whole.
pub fn write_atomic(path: &Path, chunks: &[&[u8]], sync: Sync) -> std::io::Result<()> {
    let part = part_path(path);
    let r = (|| {
        let mut f = std::fs::File::create(&part)?;
        for c in chunks {
            f.write_all(c)?;
        }
        step(points::PART_WRITTEN);
        f.sync_all()?;
        drop(f);
        step(points::PART_SYNCED);
        std::fs::rename(&part, path)?;
        step(points::RENAMED);
        Ok(())
    })();
    match r {
        Ok(()) => {
            if sync == Sync::Full {
                if let Some(d) = path.parent() {
                    sync_dir(if d.as_os_str().is_empty() { Path::new(".") } else { d });
                }
            }
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// The size a FITS file's own header says it has (header blocks plus the padded data), or `None` when the start is not a FITS header.
pub fn fits_expected_len(path: &Path) -> std::io::Result<Option<u64>> {
    let mut f = std::fs::File::open(path)?;
    let (mut bitpix, mut naxis, mut axes) = (0i64, 0usize, Vec::<u64>::new());
    let mut blocks = 0u64;
    let mut buf = [0u8; 2880];
    loop {
        if f.read_exact(&mut buf).is_err() || blocks > 64 {
            return Ok(None);
        }
        blocks += 1;
        if blocks == 1 && !buf.starts_with(b"SIMPLE") {
            return Ok(None);
        }
        for card in buf.chunks_exact(80) {
            let key = String::from_utf8_lossy(&card[..8]).trim().to_string();
            if key == "END" {
                let n: u64 = if naxis == 0 { 0 } else { axes.iter().product::<u64>() };
                let bytes = n * (bitpix.unsigned_abs() / 8);
                return Ok(Some(blocks * 2880 + bytes.div_ceil(2880) * 2880));
            }
            if card[8] != b'=' {
                continue;
            }
            let val = String::from_utf8_lossy(&card[10..]);
            let val = val.split('/').next().unwrap_or("").trim().to_string();
            match key.as_str() {
                "BITPIX" => bitpix = val.parse().unwrap_or(0),
                "NAXIS" => {
                    naxis = val.parse().unwrap_or(0);
                    axes = vec![0; naxis];
                }
                k if k.starts_with("NAXIS") => {
                    if let Ok(i) = k[5..].parse::<usize>() {
                        if i >= 1 && i <= naxis {
                            axes[i - 1] = val.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// What `sweep_fits` found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sweep {
    /// `.part` files that were short or not FITS: removed (they never counted, nothing names them).
    pub removed_parts: Vec<PathBuf>,
    /// `.part` files that are whole (the power went between the sync and the rename): left where they are, for the run's own recovery to judge.
    pub whole_parts: Vec<PathBuf>,
    /// Final-named `.fits` files shorter than their header says: reported, never deleted, never counted.
    pub short_files: Vec<PathBuf>,
    pub scanned: usize,
}

/// Walks `root` (at most `max_entries` entries) for leftovers of an interrupted save. Run once at startup, when no writer is alive.
pub fn sweep_fits(root: &Path, max_entries: usize) -> Sweep {
    let mut out = Sweep::default();
    let mut left = max_entries;
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if left == 0 {
                return out;
            }
            left -= 1;
            let Ok(t) = e.file_type() else { continue };
            let p = e.path();
            // macOS keeps its own things on a drive (`.Trashes`, `.Spotlight-V100`, `._name` beside every file on FAT and exFAT): not captures
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            if t.is_dir() {
                if !hidden {
                    stack.push(p);
                }
                continue;
            }
            if !t.is_file() || e.file_name().to_string_lossy().starts_with("._") {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if name.ends_with(".fits.part") || name.ends_with(".fit.part") {
                out.scanned += 1;
                if matches!(fits_expected_len(&p), Ok(Some(n)) if n == size) {
                    out.whole_parts.push(p);
                } else if std::fs::remove_file(&p).is_ok() {
                    out.removed_parts.push(p);
                }
            } else if name.ends_with(".fits") || name.ends_with(".fit") {
                out.scanned += 1;
                if let Ok(Some(n)) = fits_expected_len(&p) {
                    if size < n {
                        out.short_files.push(p);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_mac_leaves_on_a_drive_is_not_swept() {
        let d = std::env::temp_dir().join(format!("skyctl-sweep-mac-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".Trashes")).unwrap();
        std::fs::write(d.join("._frame.fits"), b"AppleDouble").unwrap();
        std::fs::write(d.join("._frame.fits.part"), b"AppleDouble").unwrap();
        std::fs::write(d.join(".Trashes/old.fits.part"), b"thrown away").unwrap();
        let s = sweep_fits(&d, 100);
        assert_eq!((s.scanned, s.removed_parts.len(), s.short_files.len()), (0, 0, 0));
        assert!(d.join("._frame.fits.part").exists() && d.join(".Trashes/old.fits.part").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-durable-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn crash<R>(at: &'static str, f: impl FnOnce() -> R) -> bool {
        TEST_ARM.with(|a| a.set(Some(at)));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        TEST_ARM.with(|a| a.set(None));
        r.is_err()
    }

    fn fits_bytes(n: usize) -> Vec<u8> {
        let mut h = String::new();
        for c in ["SIMPLE  =                    T", "BITPIX  =                    8", "NAXIS   =                    1", &format!("NAXIS1  =           {n:>10}"), "END"] {
            h.push_str(&format!("{c:<80}"));
        }
        let mut v = h.into_bytes();
        v.resize(2880, b' ');
        v.resize(2880 + n.div_ceil(2880) * 2880, 7);
        v
    }

    #[test]
    fn a_save_leaves_the_whole_file_and_no_part() {
        let d = dir("whole");
        let p = d.join("a.fits");
        write_atomic(&p, &[b"abc", b"def"], Sync::Full).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"abcdef");
        assert!(!part_path(&p).exists());
        write_atomic(&p, &[b"x"], Sync::File).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"x");
    }

    #[test]
    fn a_cut_before_the_rename_leaves_a_part_and_no_final_name() {
        for at in [points::PART_WRITTEN, points::PART_SYNCED] {
            let d = dir(at);
            let p = d.join("a.fits");
            assert!(crash(at, || write_atomic(&p, &[b"data"], Sync::Full)));
            assert!(!p.exists(), "{at}: the final name must not exist");
            assert!(part_path(&p).exists());
        }
    }

    #[test]
    fn a_cut_after_the_rename_leaves_the_whole_file() {
        let d = dir("after");
        let p = d.join("a.fits");
        assert!(crash(points::RENAMED, || write_atomic(&p, &[b"data"], Sync::Full)));
        assert_eq!(std::fs::read(&p).unwrap(), b"data");
        assert!(!part_path(&p).exists());
    }

    #[test]
    fn an_old_file_survives_a_cut_during_its_replacement() {
        let d = dir("replace");
        let p = d.join("a.fits");
        write_atomic(&p, &[b"old"], Sync::Full).unwrap();
        assert!(crash(points::PART_WRITTEN, || write_atomic(&p, &[b"new"], Sync::Full)));
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
    }

    #[test]
    fn a_failed_save_removes_its_part() {
        let d = dir("fail");
        // the final name is a folder: the rename fails
        let p = d.join("a.fits");
        std::fs::create_dir(&p).unwrap();
        assert!(write_atomic(&p, &[b"x"], Sync::Full).is_err());
        assert!(!part_path(&p).exists());
    }

    #[test]
    fn the_header_says_how_long_the_file_must_be() {
        let d = dir("len");
        let b = fits_bytes(5000);
        std::fs::write(d.join("a.fits"), &b).unwrap();
        assert_eq!(fits_expected_len(&d.join("a.fits")).unwrap(), Some(b.len() as u64));
        std::fs::write(d.join("b.fits"), b"not fits").unwrap();
        assert_eq!(fits_expected_len(&d.join("b.fits")).unwrap(), None);
    }

    #[test]
    fn the_sweep_removes_short_parts_and_reports_short_finals_without_deleting_them() {
        let d = dir("sweep");
        let whole = fits_bytes(5000);
        std::fs::write(d.join("good.fits"), &whole).unwrap();
        std::fs::write(d.join("short.fits"), &whole[..whole.len() - 100]).unwrap();
        std::fs::write(d.join("x.fits.part"), &whole[..3000]).unwrap();
        std::fs::write(d.join("y.fits.part"), &whole).unwrap();
        std::fs::write(d.join("note.json"), b"{}").unwrap();
        let s = sweep_fits(&d, 1000);
        assert_eq!(s.removed_parts, vec![d.join("x.fits.part")]);
        assert_eq!(s.whole_parts, vec![d.join("y.fits.part")]);
        assert_eq!(s.short_files, vec![d.join("short.fits")]);
        assert!(d.join("short.fits").exists() && d.join("good.fits").exists() && d.join("y.fits.part").exists());
        assert!(!d.join("x.fits.part").exists());
    }

    #[test]
    #[ignore = "a measurement: cargo test -p skyctl-core --release cost -- --ignored --nocapture"]
    fn cost_of_the_sync_per_frame() {
        let d = dir("cost");
        let frame = vec![3u8; 18 * 1024 * 1024];
        for (name, mode) in [("Full", Some(Sync::Full)), ("File", Some(Sync::File)), ("plain write", None)] {
            let t = std::time::Instant::now();
            for i in 0..20 {
                let p = d.join(format!("{name}{i}.fits"));
                match mode {
                    Some(m) => write_atomic(&p, &[&frame], m).unwrap(),
                    None => std::fs::write(&p, &frame).unwrap(),
                }
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
            println!("{name}: {ms:.1} ms per 18 MB frame ({:.0} MB/s)", 18.0 / (ms / 1000.0));
        }
    }
}
