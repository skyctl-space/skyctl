//! Masters in the calibration library (ADR 0033): a dark or flat is saved as the 32-bit float FITS of its mean (`<stem>_master.fits`), and
//! its raw frames (`<stem>.ser`) are deleted once that file has been written and read back. This module has the header of a master, the
//! deletion of the frames and the migration that does the same to a library of older recordings. The reading is in
//! `rustflare_stack::master` (the stacker and the live view read it the same way).

use crate::calkey::{CalKey, Kind};
use rustflare_stack::fits::Extra;
use rustflare_stack::master::{self, int, num, text};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The library entry (path without extension, relative or not) of a library file name: `x.ser`, `x_master.fits` and `x_master.png` give `x`.
pub fn lib_stem(rel: &str) -> &str {
    [master::SUFFIX, "_master.png", ".ser"].iter().find_map(|s| rel.strip_suffix(s)).unwrap_or(rel)
}

/// What goes into the header of a master besides the structure.
pub struct Source<'a> {
    pub kind: Kind,
    pub frames: u32,
    /// The exposure the frames were really taken at (a flat sets its own; the key of a flat holds the imaging exposure restored after it).
    pub exposure_us: Option<f64>,
    pub key: Option<&'a CalKey>,
    /// A dark taken for one flat: that flat's entry (the file name without extension).
    pub flat_for: Option<&'a str>,
    /// "capture" or "migration".
    pub origin: &'a str,
}

/// The header cards of a master: how many frames it is the mean of (and how many were left out: none, the mean uses all of them),
/// exposure, gain, offset, temperature, region, binning, bit depth mode, camera, optical setup and, for a flat dark, its flat.
pub fn cards(s: &Source) -> Vec<Extra> {
    let mut c = vec![
        text("IMAGETYP", if s.kind == Kind::Dark { "Master Dark" } else { "Master Flat" }, "what this master is"),
        int("NFRAMES", s.frames as i64, "frames the mean was made of"),
        int("NREJECT", 0, "frames left out: none, plain mean"),
        text("COMBINE", "mean", "how the frames were combined"),
        text("MADEBY", s.origin, "capture: made when the frames were taken; migration: from an older recording"),
        text("DATE", &chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string(), "UTC, when this master was written"),
    ];
    if let Some(e) = s.exposure_us {
        c.push(num("EXPTIME", e / 1e6, "exposure of each frame, seconds"));
    }
    if let Some(k) = s.key {
        c.push(text("INSTRUME", &k.camera, "camera"));
        if let Some(g) = k.gain {
            c.push(num("GAIN", g, ""));
        }
        if let Some(o) = k.offset {
            c.push(num("OFFSET", o, ""));
        }
        if let Some(t) = k.temp_c {
            c.push(num("CCD-TEMP", t, "sensor temperature, Celsius"));
        }
        if let Some([x, y, w, h]) = k.roi {
            c.push(int("XORGSUBF", x as i64, "region of the sensor: left"));
            c.push(int("YORGSUBF", y as i64, "region of the sensor: top"));
            c.push(int("ROIW", w as i64, "region of the sensor: width"));
            c.push(int("ROIH", h as i64, "region of the sensor: height"));
        }
        if let Some(b) = k.binning {
            c.push(int("XBINNING", b as i64, ""));
            c.push(int("YBINNING", b as i64, ""));
        }
        if let Some(b) = k.bit16 {
            c.push(("HIGHBITS".into(), if b { "T" } else { "F" }.into(), "the camera's high bit depth mode".into()));
        }
        if let Some(s) = &k.setup {
            c.push(text("SETUP", s, "optical setup"));
        }
        if let Some(f) = &k.filter {
            c.push(text("FILTER", f, "the filter in the light path (a flat belongs to its filter)"));
        }
    }
    if let Some(f) = s.flat_for {
        c.push(text("FLATFOR", f, "a flat dark: the flat this dark belongs to"));
    }
    c
}

/// The raw frames of a library entry: its `.ser` and any `_partN.ser` that came with it.
pub fn frame_files(ser: &Path) -> Vec<PathBuf> {
    let mut v = vec![ser.to_path_buf()];
    let (Some(dir), Some(stem)) = (ser.parent(), ser.file_stem().map(|s| s.to_string_lossy().to_string())) else { return v };
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut parts: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().map_or(false, |n| { let n = n.to_string_lossy(); n.starts_with(&format!("{stem}_part")) && n.ends_with(".ser") })).collect();
        parts.sort();
        v.extend(parts);
    }
    v.retain(|p| p.exists());
    v
}

pub fn frame_bytes(ser: &Path) -> u64 {
    frame_files(ser).iter().map(|p| std::fs::metadata(p).map_or(0, |m| m.len())).sum()
}

/// Deletes the raw frames of an entry whose master was written and verified. Returns the bytes freed.
pub fn discard_frames(ser: &Path) -> Result<u64, String> {
    let mut freed = 0;
    for p in frame_files(ser) {
        let n = std::fs::metadata(&p).map_or(0, |m| m.len());
        std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        freed += n;
    }
    Ok(freed)
}

/// Writes the entry's master, reads it back and compares (`master::write_verified`). `Ok` means the frames are no longer the only copy.
pub fn store(stem: &Path, w: usize, h: usize, data: &[f32], cards: &[Extra]) -> Result<PathBuf, String> {
    let m = master::master_path(stem);
    master::write_verified(&m, w, h, data, cards)?;
    Ok(m)
}

/// Records in the entry's note that it has a master and whether the frames were kept (the library scan and the sheet read it).
pub fn mark_note(stem: &Path, master: &Path, frames_kept: bool) {
    let note = master::note_path(master);
    let Some(mut v) = std::fs::read(&note).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return };
    let name = master.file_name().map(|n| n.to_string_lossy().to_string());
    if let Some(d) = v.get_mut("details").and_then(|d| d.as_object_mut()) {
        d.insert("master_fits".into(), json!(name));
        d.insert("frames_kept".into(), json!(frames_kept));
    } else if let Some(o) = v.as_object_mut() {
        o.insert("master_fits".into(), json!(name));
        o.insert("frames_kept".into(), json!(frames_kept));
    }
    let tmp = note.with_extension("json.tmp");
    let _ = std::fs::write(&tmp, serde_json::to_vec_pretty(&v).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &note));
}

// ------------------------------------------------------------------------------------------------------------------ migration

#[derive(Debug, Serialize, Clone, Default)]
pub struct Item {
    /// The raw recording, relative to the storage folder.
    pub file: String,
    /// `convert` (a master is made), `has_master` (there is one), `skipped` (nothing done, see `why`).
    pub action: &'static str,
    pub frames: Option<u32>,
    pub frame_bytes: u64,
    pub master: Option<String>,
    pub master_bytes: u64,
    /// The frames are (or, in a dry run, would be) deleted.
    pub remove_frames: bool,
    /// What the entry gains: the frames deleted minus the master written.
    pub freed: i64,
    pub why: Option<String>,
}

#[derive(Debug, Serialize, Default)]
pub struct Report {
    pub dry_run: bool,
    pub remove_frames: bool,
    pub items: Vec<Item>,
    pub converted: u32,
    pub already_masters: u32,
    pub skipped: u32,
    pub frames_removed: u32,
    /// Bytes the frames of the entries that are (or would be) deleted take.
    pub frame_bytes: u64,
    /// Bytes of the masters that are (or would be) written.
    pub master_bytes_new: u64,
    /// The space (to be) freed: frames deleted minus masters written.
    pub freed: i64,
}

static RUNNING: AtomicBool = AtomicBool::new(false);

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

fn library_entries(root: &Path) -> Vec<(PathBuf, Kind)> {
    let mut out = Vec::new();
    let Ok(cams) = std::fs::read_dir(root.join("calibration")) else { return out };
    let mut cams: Vec<PathBuf> = cams.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    cams.sort();
    for cam in cams {
        for (sub, kind) in [("darks", Kind::Dark), ("flats", Kind::Flat)] {
            let Ok(rd) = std::fs::read_dir(cam.join(sub)) else { continue };
            let mut files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().map_or(false, |n| { let n = n.to_string_lossy(); n.ends_with(".ser") && !n.contains("_part") && !n.starts_with("._") }))
                .collect();
            files.sort();
            out.extend(files.into_iter().map(|f| (f, kind)));
        }
    }
    out
}

/// A stopped flat or dark run builds a master from the frames it took only when it took at least this many (ADR 0033, addendum).
pub const MIN_INTERRUPTED_FRAMES: u32 = 8;

/// A raw calibration file must be this old before the sweep may remove it.
pub const ORPHAN_MIN_AGE: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// The orphan raw calibration files under `root/calibration/<camera>/(darks|flats)/`: a `.ser` that has no master of the same stem and no note
/// (`<stem>.json`: every finished run, and every library from before the masters, has one, and the migration still needs those frames), that is
/// older than `min_age` and is not `active` (the entry being written now). Nothing else is ever listed: when in doubt the file stays.
pub fn orphans(root: &Path, min_age: std::time::Duration, active: Option<&Path>) -> Vec<PathBuf> {
    let now = std::time::SystemTime::now();
    library_entries(root)
        .into_iter()
        .map(|(ser, _)| ser)
        .filter(|ser| {
            let stem = master::stem_of(ser);
            if active.is_some_and(|a| master::stem_of(a) == stem) || master::master_path(&stem).exists() || master::note_path(ser).exists() {
                return false;
            }
            let old = std::fs::metadata(ser).and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age >= min_age);
            old && !ser.is_symlink()
        })
        .collect()
}

/// Deletes the files `orphans` lists (with their `_partN.ser`). Returns what was removed, with the sizes.
pub fn remove_orphans(list: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let mut gone = Vec::new();
    for ser in list {
        for p in frame_files(ser) {
            let n = std::fs::metadata(&p).map_or(0, |m| m.len());
            if std::fs::remove_file(&p).is_ok() {
                gone.push((p, n));
            }
        }
    }
    gone
}

/// Turns the raw darks and flats of the calibration library into masters, and with `remove_frames` deletes the frames of those whose
/// master was written and read back. `dry_run` only says what it would do and the space it would free; nothing is written or deleted.
/// Never called by itself: only from the owner's request (`POST /api/calibration/masters`).
pub fn migrate(root: &Path, dry_run: bool, remove_frames: bool) -> Result<Report, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("a conversion is already running".into());
    }
    let _guard = Guard;
    let mut report = Report { dry_run, remove_frames, ..Default::default() };
    for (ser, kind) in library_entries(root) {
        let rel = ser.strip_prefix(root).unwrap_or(&ser).to_string_lossy().to_string();
        let stem = master::stem_of(&ser);
        let m_path = master::master_path(&stem);
        let fbytes = frame_bytes(&ser);
        let mut item = Item { file: rel, action: "convert", frame_bytes: fbytes, ..Default::default() };
        let opened = rustflare_stack::ser::Ser::open(&ser);
        let (sw, sh, sn) = match &opened {
            Ok(s) => (s.width, s.height, s.frames()),
            Err(e) => {
                item.action = "skipped";
                item.why = Some(format!("the recording cannot be read: {e}"));
                report.skipped += 1;
                report.items.push(item);
                continue;
            }
        };
        item.frames = Some(sn as u32);
        // an existing master counts only when it reads, has the size of the frames and says it is made of all of them
        let existing = m_path.exists().then(|| master::read(&m_path));
        let existing_ok = match &existing {
            Some(Ok(m)) => (m.width, m.height) == (sw, sh) && m.frames() == Some(sn as u32),
            _ => false,
        };
        if let Some(r) = &existing {
            if !existing_ok {
                let why = match r {
                    Ok(_) => "the master beside it has another size or frame count than the recording".to_string(),
                    Err(e) => format!("the master beside it cannot be read: {e}"),
                };
                item.action = "skipped";
                item.why = Some(why);
                report.skipped += 1;
                report.items.push(item);
                continue;
            }
        }
        let new_master_bytes = if existing_ok { 0 } else { (sw * sh * 4) as u64 + 2880 * 2 };
        item.master = Some(m_path.strip_prefix(root).unwrap_or(&m_path).to_string_lossy().to_string());
        if existing_ok {
            item.action = "has_master";
            item.master_bytes = std::fs::metadata(&m_path).map_or(0, |m| m.len());
            report.already_masters += 1;
        } else {
            item.master_bytes = new_master_bytes;
            report.converted += 1;
            if !dry_run {
                let built = rustflare_stack::calib::mean_of_ser(&ser).and_then(|(w, h, mean)| {
                    let note = std::fs::read(master::note_path(&ser)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                    let key = note.as_ref().and_then(crate::calkey::read_from_note);
                    let detail = |k: &str| note.as_ref().and_then(|n| n.get("details")).and_then(|d| d.get(k)).cloned();
                    let exposure_us = if kind == Kind::Flat { detail("exposure_us").and_then(|v| v.as_f64()) } else { key.as_ref().and_then(|k| k.exposure_us) };
                    let flat_for = detail("flat_for").and_then(|v| v.as_str().map(|s| master::stem_of(Path::new(s)).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                    let c = cards(&Source { kind, frames: sn as u32, exposure_us, key: key.as_ref(), flat_for: flat_for.as_deref(), origin: "migration" });
                    store(&stem, w, h, &mean, &c).map(|_| w * h)
                });
                if let Err(e) = built {
                    item.action = "skipped";
                    item.why = Some(format!("the master could not be made, the frames are kept: {e}"));
                    item.master = None;
                    item.master_bytes = 0;
                    report.converted -= 1;
                    report.skipped += 1;
                    report.items.push(item);
                    continue;
                }
                item.master_bytes = std::fs::metadata(&m_path).map_or(item.master_bytes, |m| m.len());
                mark_note(&stem, &m_path, !remove_frames);
            }
            report.master_bytes_new += item.master_bytes;
        }
        if remove_frames {
            if dry_run {
                item.remove_frames = true;
            } else {
                // the master was verified when it was written, or has just been read and checked above: now the frames can go
                match discard_frames(&ser) {
                    Ok(_) => {
                        item.remove_frames = true;
                        mark_note(&stem, &m_path, false);
                    }
                    Err(e) => item.why = Some(format!("the frames could not be deleted: {e}")),
                }
            }
            if item.remove_frames {
                report.frames_removed += 1;
                report.frame_bytes += fbytes;
                item.freed = fbytes as i64 - if existing_ok { 0 } else { item.master_bytes as i64 };
            }
        }
        if !remove_frames && !existing_ok {
            item.freed = -(item.master_bytes as i64);
        }
        report.freed += item.freed;
        report.items.push(item);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustflare_core::{Frame, PixelFormat};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-calmaster-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn key() -> CalKey {
        CalKey { camera: "Test Cam".into(), roi: Some([0, 0, 8, 6]), exposure_us: Some(5000.0), gain: Some(100.0), offset: Some(30.0), bit16: Some(true), temp_c: Some(10.0), setup: Some("scope".into()), binning: Some(1), filter: None }
    }

    /// A library entry: `n` frames of 8x6 in `calibration/cam/<sub>/<name>.ser` with a note.
    fn entry(root: &Path, sub: &str, name: &str, n: usize, base: u16) -> PathBuf {
        let d = root.join("calibration/cam").join(sub);
        std::fs::create_dir_all(&d).unwrap();
        let ser = d.join(format!("{name}.ser"));
        let mut w = rustflare_capture::ser::SerWriter::create(&ser, 8, 6, PixelFormat::Mono16, "cam", "test").unwrap();
        for i in 0..n {
            let data: Vec<u8> = (0..48u16).flat_map(|p| (base + p * 3 + i as u16 * 7).to_le_bytes()).collect();
            w.write_frame(&Frame::new(8, 6, PixelFormat::Mono16, data)).unwrap();
        }
        w.finalize().unwrap();
        let note = json!({ "kind": sub, "written_utc": "2026-12-01T10:00:00Z", "calibration_key": key(), "details": { "frames": n, "exposure_us": 5000.0 } });
        std::fs::write(d.join(format!("{name}.json")), note.to_string()).unwrap();
        ser
    }

    #[test]
    fn the_header_says_what_the_master_is() {
        let k = key();
        let c = cards(&Source { kind: Kind::Dark, frames: 30, exposure_us: Some(6767.0), key: Some(&k), flat_for: Some("flat_x"), origin: "capture" });
        let get = |n: &str| c.iter().find(|(k, _, _)| k == n).map(|(_, v, _)| v.clone());
        assert_eq!(get("NFRAMES").as_deref(), Some("30"));
        assert_eq!(get("NREJECT").as_deref(), Some("0"));
        assert_eq!(get("INSTRUME").as_deref(), Some("'Test Cam'"));
        for key in ["EXPTIME", "GAIN", "OFFSET", "CCD-TEMP", "XORGSUBF", "ROIW", "XBINNING", "HIGHBITS", "SETUP", "FLATFOR", "COMBINE", "IMAGETYP"] {
            assert!(get(key).is_some(), "{key} is in the header");
        }
        assert!(c.iter().all(|(k, _, _)| k.len() <= 8), "FITS keys are at most 8 characters");
    }

    #[test]
    fn a_master_from_the_capture_equals_the_mean_the_stacker_builds_from_the_frames() {
        let root = dir("equal");
        let ser = entry(&root, "darks", "dark_a", 5, 100);
        let mut acc = rustflare_capture::FlatAccumulator::new(8, 6, PixelFormat::Mono16);
        let s = rustflare_stack::ser::Ser::open(&ser).unwrap();
        for i in 0..s.frames() {
            let px = s.read_frame(i).unwrap();
            acc.add(&Frame::new(8, 6, PixelFormat::Mono16, px.iter().flat_map(|v| v.to_le_bytes()).collect())).unwrap();
        }
        let from_capture = acc.master_f32().unwrap();
        let (_, _, from_stacker) = rustflare_stack::calib::mean_of_ser(&ser).unwrap();
        assert!(from_capture.iter().zip(&from_stacker).all(|(a, b)| a.to_bits() == b.to_bits()));
        let stem = master::stem_of(&ser);
        let k = key();
        let m = store(&stem, 8, 6, &from_capture, &cards(&Source { kind: Kind::Dark, frames: 5, exposure_us: Some(5000.0), key: Some(&k), flat_for: None, origin: "capture" })).unwrap();
        let back = master::read(&m).unwrap();
        assert_eq!((back.frames(), back.rejected()), (Some(5), Some(0)));
        assert!(back.data.iter().zip(&from_stacker).all(|(a, b)| a.to_bits() == b.to_bits()), "float, not rounded");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_read_back_keeps_the_frames() {
        // the capture only deletes the frames after `store` returned Ok: a read back that differs returns Err and leaves no master
        let root = dir("failed");
        let ser = entry(&root, "darks", "dark_a", 3, 100);
        let stem = master::stem_of(&ser);
        let r = master::write_verified_with(&master::master_path(&stem), 8, 6, &vec![1.0; 48], &[int("NFRAMES", 3, "")], |p| master::read(p).map(|mut m| { m.data[0] = 99.0; m }));
        assert!(r.is_err());
        assert!(ser.exists() && !master::master_path(&stem).exists());
        // and a master that cannot even be written (the folder is a file)
        std::fs::write(root.join("blocked"), b"x").unwrap();
        assert!(store(&root.join("blocked/x"), 8, 6, &vec![1.0; 48], &[]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn discarding_removes_the_frames_and_their_parts_only() {
        let root = dir("discard");
        let ser = entry(&root, "flats", "flat_a", 2, 100);
        let part = ser.with_file_name("flat_a_part2.ser");
        std::fs::write(&part, b"more frames").unwrap();
        let other = entry(&root, "flats", "flat_b", 2, 100);
        std::fs::write(master::master_path(&master::stem_of(&ser)), b"master").unwrap();
        assert!(discard_frames(&ser).unwrap() > 0);
        assert!(!ser.exists() && !part.exists());
        assert!(other.exists() && master::master_path(&master::stem_of(&ser)).exists() && ser.with_extension("json").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `migrate` allows one run at a time (its guard is process-wide), so the tests that call it take turns.
    static MIGRATION_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_migration_dry_run_changes_nothing_and_the_real_run_converts_and_removes_only_on_request() {
        let _one_at_a_time = MIGRATION_TESTS.lock().unwrap_or_else(|e| e.into_inner()); // `migrate` refuses a second run at once
        let root = dir("migrate");
        let a = entry(&root, "darks", "dark_a", 4, 100);
        let b = entry(&root, "flats", "flat_b", 6, 5000);
        let (_, _, mean_a) = rustflare_stack::calib::mean_of_ser(&a).unwrap();
        let snapshot = |r: &Path| -> Vec<String> {
            let mut v: Vec<String> = walk(r).iter().map(|p| format!("{} {}", p.display(), std::fs::metadata(p).unwrap().len())).collect();
            v.sort();
            v
        };
        let before = snapshot(&root);
        // dry run, with and without removing: nothing on the drive changes, and it says what it would free
        let dry = migrate(&root, true, true).unwrap();
        assert_eq!(snapshot(&root), before);
        assert_eq!((dry.converted, dry.frames_removed, dry.items.len()), (2, 2, 2));
        assert!(dry.frame_bytes > 0 && dry.freed == dry.frame_bytes as i64 - dry.master_bytes_new as i64);
        // convert without removing: masters appear, frames stay
        let r = migrate(&root, false, false).unwrap();
        assert_eq!((r.converted, r.frames_removed), (2, 0));
        assert!(a.exists() && b.exists() && master::master_path(&master::stem_of(&a)).exists());
        let m = master::read(&master::master_path(&master::stem_of(&a))).unwrap();
        assert!(m.data.iter().zip(&mean_a).all(|(x, y)| x.to_bits() == y.to_bits()));
        assert_eq!((m.frames(), m.card("MADEBY"), m.card("INSTRUME")), (Some(4), Some("migration"), Some("Test Cam")));
        // a second pass sees the masters, and with the request removes the frames
        let again = migrate(&root, false, true).unwrap();
        assert_eq!((again.converted, again.already_masters, again.frames_removed), (0, 2, 2));
        assert!(!a.exists() && !b.exists());
        let note: Value = serde_json::from_slice(&std::fs::read(a.with_extension("json")).unwrap()).unwrap();
        assert_eq!((note["details"]["frames_kept"].clone(), note["details"]["master_fits"].as_str()), (json!(false), Some("dark_a_master.fits")));
        // nothing left to do
        let third = migrate(&root, false, true).unwrap();
        assert!(third.items.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_master_that_does_not_match_the_frames_is_never_trusted_to_delete_them() {
        let _one_at_a_time = MIGRATION_TESTS.lock().unwrap_or_else(|e| e.into_inner()); // `migrate` refuses a second run at once
        let root = dir("mismatch");
        let a = entry(&root, "darks", "dark_a", 4, 100);
        master::write_verified(&master::master_path(&master::stem_of(&a)), 8, 6, &vec![1.0; 48], &[int("NFRAMES", 2, "")]).unwrap();
        let r = migrate(&root, false, true).unwrap();
        assert_eq!((r.skipped, r.frames_removed), (1, 0));
        assert!(a.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A raw file with no note and no master, as a stopped run leaves it, `days` days old.
    fn stray(root: &Path, sub: &str, name: &str, frames: usize, days: u64) -> PathBuf {
        let ser = entry(root, sub, name, frames, 100);
        std::fs::remove_file(ser.with_extension("json")).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&ser).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(days * 24 * 3600 + 60)).unwrap();
        ser
    }

    #[test]
    fn the_sweep_lists_only_old_raw_files_with_no_master_and_no_note_inside_the_library() {
        let root = dir("sweep");
        let orphan = stray(&root, "flats", "flat_orphan", 10, 2);
        let empty = stray(&root, "darks", "dark_empty", 0, 3);
        let young = stray(&root, "flats", "flat_young", 5, 0);
        let active = stray(&root, "flats", "flat_active", 5, 2);
        let mastered = stray(&root, "darks", "dark_mastered", 4, 2);
        master::write_verified(&master::master_path(&master::stem_of(&mastered)), 8, 6, &vec![1.0; 48], &[int("NFRAMES", 4, "")]).unwrap();
        let noted = entry(&root, "darks", "dark_noted", 4, 100); // a finished run of a library from before the masters: has a note
        let outside = root.join("2026-12-01/sun_outside.ser");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::copy(&orphan, &outside).unwrap();
        std::fs::File::options().write(true).open(&outside).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(5 * 24 * 3600)).unwrap();

        let mut found = orphans(&root, ORPHAN_MIN_AGE, Some(&active));
        found.sort();
        let mut want = vec![orphan.clone(), empty.clone()];
        want.sort();
        assert_eq!(found, want);
        let gone = remove_orphans(&found);
        assert_eq!(gone.len(), 2);
        assert!(!orphan.exists() && !empty.exists());
        assert!(young.exists() && active.exists() && mastered.exists() && noted.exists() && outside.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
        }
        out
    }
}
