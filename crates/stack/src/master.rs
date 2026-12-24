//! The saved master of a dark or flat: a 32-bit float FITS (`<stem>_master.fits`) with the number of frames it was made from and
//! the settings it was taken with in its header (ADR 0033). It replaces the raw frames of the library, which are deleted once the master
//! has been written and read back. The master is the plain mean of the frames in float, the same numbers the stacker used to build from
//! the raw recording each time (`calib::mean_of`), so nothing changes for the pictures that are calibrated with it.

use crate::fits::{self, quoted, Extra};
use std::path::{Path, PathBuf};

/// The end of a master's file name.
pub const SUFFIX: &str = "_master.fits";

/// `dir/dark_x.ser`, `dir/dark_x_master.fits` and `dir/dark_x_master.png` are all of the library entry `dir/dark_x`.
pub fn stem_of(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let stem = [SUFFIX, "_master.png", ".ser"].iter().find_map(|s| name.strip_suffix(s)).unwrap_or(&name).to_string();
    path.with_file_name(stem)
}

/// The master FITS of a library entry.
pub fn master_path(stem: &Path) -> PathBuf {
    stem.with_file_name(format!("{}{SUFFIX}", stem.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
}

/// The note (`<stem>.json`) of the library entry a raw recording, master FITS or master picture belongs to.
pub fn note_path(path: &Path) -> PathBuf {
    let stem = stem_of(path);
    stem.with_file_name(format!("{}.json", stem.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
}

/// The file to read for `path`: `path` itself when it is there, otherwise (a raw recording or a master picture that was removed) the
/// master FITS of the same entry when that is there.
pub fn resolve(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        return Some(path.to_path_buf());
    }
    let m = master_path(&stem_of(path));
    m.exists().then_some(m)
}

/// A master read from its FITS.
pub struct Master {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
    pub cards: Vec<(String, String)>,
}

impl Master {
    pub fn card(&self, key: &str) -> Option<&str> {
        self.cards.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    /// How many frames the master was made from.
    pub fn frames(&self) -> Option<u32> {
        self.card("NFRAMES")?.parse().ok()
    }
    /// How many frames were left out (the mean uses all of them: 0).
    pub fn rejected(&self) -> Option<u32> {
        self.card("NREJECT")?.parse().ok()
    }
}

/// How many frames a master was made from, read from its header alone.
pub fn frames_of(path: &Path) -> Option<u32> {
    fits::read_cards(path).ok()?.iter().find(|(k, _)| k == "NFRAMES")?.1.parse().ok()
}

pub fn read(path: &Path) -> Result<Master, String> {
    let (width, height, data, cards) = fits::read_with_cards(path)?;
    Ok(Master { width, height, data, cards })
}

/// Header cards. `text` values are quoted; the keys are at most eight characters.
pub fn int(key: &str, v: i64, comment: &str) -> Extra {
    (key.into(), v.to_string(), comment.into())
}
pub fn num(key: &str, v: f64, comment: &str) -> Extra {
    (key.into(), format!("{v}"), comment.into())
}
pub fn text(key: &str, v: &str, comment: &str) -> Extra {
    (key.into(), quoted(v), comment.into())
}

/// Writes the master and reads it back: the file is written beside its final name, flushed to the drive, read again and compared
/// with what was meant to be written (size, every pixel, the frame count), and only then renamed into place. On any difference the
/// file is removed and the reason returned; the caller must then keep the raw frames.
pub fn write_verified(path: &Path, w: usize, h: usize, data: &[f32], extra: &[Extra]) -> Result<(), String> {
    write_verified_with(path, w, h, data, extra, read)
}

/// `write_verified` with the read-back step given (a test makes it fail).
pub fn write_verified_with(path: &Path, w: usize, h: usize, data: &[f32], extra: &[Extra], readback: impl Fn(&Path) -> Result<Master, String>) -> Result<(), String> {
    if data.len() != w * h || data.is_empty() {
        return Err("the master has no pixels".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_file_name(format!("{}.tmp", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
    let attempt = (|| -> Result<(), String> {
        fits::write(&tmp, w, h, data, true, extra).map_err(|e| format!("writing {}: {e}", tmp.display()))?;
        // (Windows flushes only a file opened for writing)
        std::fs::OpenOptions::new().read(true).write(cfg!(windows)).open(&tmp).and_then(|f| f.sync_all()).map_err(|e| format!("flushing {}: {e}", tmp.display()))?;
        let back = readback(&tmp)?;
        if (back.width, back.height) != (w, h) || back.data.len() != data.len() {
            return Err("the master read back has another size than the one written".into());
        }
        if let Some(i) = back.data.iter().zip(data).position(|(a, b)| a.to_bits() != b.to_bits()) {
            return Err(format!("the master read back differs from the one written (first at pixel {i})"));
        }
        if let Some((_, want, _)) = extra.iter().find(|(k, _, _)| k == "NFRAMES") {
            if back.card("NFRAMES") != Some(want.trim()) {
                return Err("the frame count in the master read back differs from the one written".into());
            }
        }
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(dir) = path.parent() {
            skyctl_core::durable::sync_dir(dir); // the rename itself, before the caller deletes the frames (ADR 0033)
        }
        Ok(())
    })();
    if attempt.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    attempt
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-master-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_of_one_entry_agree() {
        let s = Path::new("calibration/533/darks/dark_g100_o30");
        for f in ["dark_g100_o30.ser", "dark_g100_o30_master.fits", "dark_g100_o30_master.png"] {
            assert_eq!(stem_of(&s.with_file_name(f)), s);
        }
        assert_eq!(master_path(s), Path::new("calibration/533/darks/dark_g100_o30_master.fits"));
        assert_eq!(note_path(&s.with_file_name("dark_g100_o30_master.fits")), Path::new("calibration/533/darks/dark_g100_o30.json"));
    }

    #[test]
    fn a_master_keeps_its_float_values_and_its_header() {
        let d = dir("roundtrip");
        let (w, h) = (6, 4);
        let data: Vec<f32> = (0..w * h).map(|i| i as f32 * 0.37 + 1000.123).collect();
        let p = d.join("flat_x_master.fits");
        write_verified(&p, w, h, &data, &[int("NFRAMES", 12, "frames"), int("NREJECT", 0, ""), text("INSTRUME", "ZWO ASI533MC Pro", ""), num("EXPTIME", 0.0034, "s")]).unwrap();
        let m = read(&p).unwrap();
        assert_eq!((m.width, m.height, m.frames(), m.rejected()), (w, h, Some(12), Some(0)));
        assert_eq!(m.card("INSTRUME"), Some("ZWO ASI533MC Pro"));
        assert!(m.data.iter().zip(&data).all(|(a, b)| a.to_bits() == b.to_bits()), "float values are kept, not rounded");
        assert!(!d.join("flat_x_master.fits.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_read_back_that_differs_leaves_no_master() {
        let d = dir("badback");
        let p = d.join("dark_x_master.fits");
        let data = vec![1.5f32; 16];
        let r = write_verified_with(&p, 4, 4, &data, &[int("NFRAMES", 3, "")], |f| {
            let mut m = read(f)?;
            m.data[5] += 1.0;
            Ok(m)
        });
        assert!(r.unwrap_err().contains("differs"));
        assert!(!p.exists() && !d.join("dark_x_master.fits.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn resolve_falls_back_to_the_master_of_the_same_entry() {
        let d = dir("resolve");
        let ser = d.join("f.ser");
        assert_eq!(resolve(&ser), None);
        write_verified(&master_path(&d.join("f")), 2, 2, &[1.0; 4], &[int("NFRAMES", 1, "")]).unwrap();
        assert_eq!(resolve(&ser), Some(d.join("f_master.fits")));
        std::fs::write(&ser, b"x").unwrap();
        assert_eq!(resolve(&ser), Some(ser));
        let _ = std::fs::remove_dir_all(&d);
    }
}
