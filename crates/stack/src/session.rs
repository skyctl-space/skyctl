//! Stacking everything in a session folder: every SER (lanes included) becomes a FITS still under `stacks/`, mirroring the
//! folder structure, with a manifest. A recording whose stack already exists (and is newer) is skipped, so a run can be
//! repeated, or a watcher can call it again as files arrive.

use crate::calib::{CalSet, Settings};
use crate::output::write_fits;
use crate::stack::Options;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    /// Source recording, relative to the session folder.
    pub source: String,
    pub output: String,
    pub frames: usize,
    pub kept: usize,
    pub signal: f64,
    pub shift_rms_px: f64,
    pub refine_change_px: f64,
    pub clipped_fraction: f64,
    pub exposure_us: Option<f64>,
    pub gain: Option<f64>,
    pub dark_applied: bool,
    pub flat_applied: bool,
    /// The flat was corrected with a dark taken at the flat's own exposure (FLATDARK in the FITS header).
    #[serde(default)]
    pub flat_dark_applied: bool,
    pub notes: Vec<String>,
    pub seconds: f64,
    #[serde(default)]
    pub phases: Vec<(String, f64)>,
    /// Where the Sun's disc was found in the stack (prominence lanes), and whether a black disc was drawn there.
    #[serde(default)]
    pub disc: Option<crate::disc::DiscInfo>,
    /// How useful the stack is, measured once (see `measure`); stacks made before it was added get it from `skyctl-stack measure`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<crate::measure::Measure>,
    /// A colour stack: three planes, red, green, blue, not white balanced (ADR 0041). Absent for a mono stack.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub colour: bool,
    /// The colour-filter pattern of the recording a colour stack was made from (`RGGB`, `GRBG`, `GBRG`, `BGGR`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bayer: Option<String>,
    /// How good the seeing was during the burst (ADR 0050): the mean detail of its best frames and the wobble between frames. Absent from older stacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seeing: Option<crate::seeing::Seeing>,
}

/// `path` as the manifest and the pages name it: relative to `base`, with `/` between the folders on every system.
pub(crate) fn rel_name(path: &Path, base: &Path) -> String {
    let rel = path.strip_prefix(base).unwrap_or(path).to_string_lossy().to_string();
    if cfg!(windows) { rel.replace('\\', "/") } else { rel }
}

/// Recordings under `root`, oldest name first. Calibration recordings, `_partN` continuations and the output folder are left out.
pub fn find_recordings(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if p.is_dir() {
                if name != "stacks" && !name.starts_with('.') {
                    walk(&p, out);
                }
            } else if name.ends_with(".ser") && !name.starts_with("dark_") && !name.starts_with("flat_") && !name.contains("_part") && !name.starts_with("._") {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(root, &mut v);
    v.sort();
    v
}

pub fn output_path(root: &Path, out: &Path, src: &Path) -> PathBuf {
    let rel = src.strip_prefix(root).unwrap_or(src);
    let stem = rel.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    out.join(rel.parent().unwrap_or(Path::new(""))).join(format!("stack_{stem}.fits"))
}

fn newer(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a).and_then(|m| m.modified()), std::fs::metadata(b).and_then(|m| m.modified())) {
        (Ok(x), Ok(y)) => x >= y,
        _ => false,
    }
}

/// The calibration the recorder's `catalog.json` names for this recording (the library dark and flat that fit it exactly), with the notes
/// that say which and why. It wins over the configured ones; when it finds nothing that fits, `None` and the configured ones are used.
fn catalog_calibration(src: &Path, settings: Settings) -> (Option<CalSet>, Vec<String>) {
    let choice = crate::calib::catalog_choice(src);
    let from_catalog = choice.as_ref().filter(|c| c.dark.is_some() || c.flat.is_some()).map(|c| crate::calib::CalSet::from_catalog(c, settings));
    match (from_catalog, choice) {
        (Some(Ok(set)), Some(c)) => (Some(set), c.notes),
        (Some(Err(e)), Some(mut c)) => { c.notes.push(format!("catalog.json calibration could not be loaded ({e}): the configured one was used")); (None, c.notes) }
        (_, Some(c)) => (None, c.notes),
        _ => (None, Vec::new()),
    }
}

/// Stack one recording: write its FITS under `out` (mirroring the folder structure below `root`) and return the manifest entry.
pub fn stack_one(root: &Path, out: &Path, src: &Path, opts: &Options, cals: &CalSet, float: bool) -> Result<Entry, String> {
    let ser = crate::ser::Ser::open(src).map_err(|e| e.to_string())?;
    let track = crate::disc::track_from_sidecar(src);
    let settings = Settings::from_sidecar(src);
    let (set, mut cat_notes) = catalog_calibration(src, settings);
    let result = stack_source(root, out, src, &ser, settings, track.as_deref(), opts, set.as_ref().unwrap_or(cals), float).map(|(mut e, _)| { cat_notes.append(&mut e.notes); e.notes = cat_notes; e });
    crate::source::FrameSource::release(&ser);
    result
}

/// Stack frames from any source (a SER file, a burst in the frame ring). `name` is where the recording is or would be: it names the
/// output and goes into the FITS header and the manifest. Returns the entry and the ranking score of every frame (higher is better),
/// which tells a recorder which frames are worth keeping.
pub fn stack_source(root: &Path, out: &Path, name: &Path, src: &dyn crate::source::FrameSource, settings: Settings, disc_track: Option<&[crate::disc::Pos]>, opts: &Options, cals: &CalSet, float: bool) -> Result<(Entry, Vec<f64>), String> {
    let target = output_path(root, out, name);
    let rel = rel_name(name, root);
    let (cal, mut notes) = cals.for_settings(settings);
    if cal.flat.is_some() {
        notes.push(if cal.flat_dark_applied { "flat: dark-corrected with a dark taken at the flat's own exposure (FLATDARK = T)".to_string() } else { "flat: not dark-corrected, it carries the dark current of its own exposure (FLATDARK = F; take flat darks in the Camera tab)".to_string() });
    }
    if let Some(b) = src.bayer() {
        notes.push(format!("colour: {} mosaic stacked as three planes (R, G, B), debayered {} after the dark and the flat; not white balanced (the stack keeps the sensor's colours); ranked and measured on the luminance", b.name(), crate::colour::DEMOSAIC));
    }
    let t0 = std::time::Instant::now();
    let mut stacked = crate::stack::stack_frames(src, opts, &cal)?;
    // prominence lanes: find the disc in the stack and, if asked, black it out (the frames themselves are raw)
    if let Some(track) = disc_track.filter(|t| !t.is_empty()) {
        if track.len() != src.frames() {
            notes.push(format!("the recorded disc positions ({}) do not match the frames ({}): no disc drawn", track.len(), src.frames()));
        } else {
            match crate::disc::locate(&stacked, track) {
                Ok(mut d) => {
                    if d.how != "fitted" {
                        notes.push("the disc's edge could not be found in the stack: its recorded position was used".into());
                    }
                    if opts.disc_mask {
                        let scale = crate::disc::mask_scale(&d.how, opts.disc_scale);
                        crate::disc::blank(&mut stacked, &mut d, scale);
                    }
                    stacked.disc = Some(d);
                }
                Err(e) => notes.push(format!("no disc drawn: {e}")),
            }
        }
    }
    stacked.ensure_measure();
    write_fits(&target, &stacked, name, opts, float, settings).map_err(|e| format!("{}: {e}", target.display()))?;
    let r = &stacked.report;
    let entry = Entry {
        source: rel,
        output: rel_name(&target, out),
        frames: r.frames,
        kept: r.kept,
        signal: r.signal,
        shift_rms_px: r.shift_rms_px,
        refine_change_px: r.refine_change_px,
        clipped_fraction: r.clipped_fraction,
        exposure_us: settings.exposure_us,
        gain: settings.gain,
        dark_applied: r.dark_applied,
        flat_applied: r.flat_applied,
        flat_dark_applied: r.flat_dark_applied,
        notes,
        seconds: t0.elapsed().as_secs_f64(),
        phases: r.phases.clone(),
        disc: stacked.disc.clone(),
        measure: stacked.measure,
        colour: stacked.colour.is_some(),
        bayer: r.bayer.clone(),
        seeing: r.seeing.map(|sg| sg.with_settings(settings.exposure_us, settings.gain)),
    };
    Ok((entry, stacked.report.score.clone()))
}

/// The list of stacks made, kept in two files on the drive (the drive is a FAT stick that is sometimes pulled or dropped, and the file being
/// written at that moment is the one that gets damaged: on 2026-11-26 the manifest came back empty after two drops): `manifest.json`, the list
/// as one array, and `manifest.jsonl`, one entry per line, appended to (a drop can lose at most the line being written). Whichever is whole is
/// used, and the other is made again from it the next time something is recorded.
const MANIFEST: &str = "manifest.json";
const MANIFEST_LOG: &str = "manifest.jsonl";

/// The entries of the manifest in `out`: from `manifest.json` when it holds a list, else from the lines of `manifest.jsonl` (the last line
/// for a recording wins), else nothing. A file that is empty, cut off or not JSON counts as missing.
pub fn read_manifest(out: &Path) -> Vec<Entry> {
    manifest_values(out).into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

/// The same list as raw JSON values (for readers that only want a few fields and accept entries of an older shape).
pub fn manifest_values(out: &Path) -> Vec<serde_json::Value> {
    use serde_json::Value;
    let source = |v: &Value| v["source"].as_str().map(String::from);
    if let Some(Value::Array(list)) = std::fs::read_to_string(out.join(MANIFEST)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        // the log may know entries the array does not (a drop while the array was being written): the longer of the two wins
        let log = read_log(out);
        if log.len() > list.len() && list.iter().all(|e| log.iter().any(|l| source(l) == source(e))) { return log; }
        return list;
    }
    read_log(out)
}

fn read_log(out: &Path) -> Vec<serde_json::Value> {
    let Ok(text) = std::fs::read_to_string(out.join(MANIFEST_LOG)) else { return vec![] };
    let mut list: Vec<serde_json::Value> = vec![];
    for line in text.lines() {
        let Ok(e) = serde_json::from_str::<serde_json::Value>(line) else { continue }; // a line cut off by a drop
        if !e.is_object() { continue; }
        list.retain(|x| x["source"] != e["source"]);
        list.push(e);
    }
    list
}

/// Writes the whole list to both files, each through a temporary file that is flushed to the drive before it replaces the old one.
pub fn write_manifest(out: &Path, list: &[Entry]) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let replace = |name: &str, bytes: Vec<u8>| -> Result<(), String> {
        let path = out.join(name);
        let tmp = path.with_extension("tmp");
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut f, &bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    };
    // the log first: if the drive drops while the array is written, the log has everything
    let lines: String = list.iter().filter_map(|e| serde_json::to_string(e).ok()).map(|l| l + "\n").collect();
    replace(MANIFEST_LOG, lines.into_bytes())?;
    replace(MANIFEST, serde_json::to_vec_pretty(list).unwrap_or_default())
}

/// Add `entry` to the manifest in `out` (replacing an older entry for the same source).
pub fn record(out: &Path, entry: &Entry) -> Result<(), String> {
    let mut manifest = read_manifest(out);
    manifest.retain(|e| e.source != entry.source);
    prune(out, &mut manifest);
    manifest.push(entry.clone());
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    // one line appended and flushed first (small, so a drop costs at most that line), then both files made whole again
    if let Ok(line) = serde_json::to_string(entry) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(out.join(MANIFEST_LOG)) {
            let _ = f.write_all((line + "\n").as_bytes());
            let _ = f.sync_all();
        }
    }
    write_manifest(out, &manifest)
}

/// Forgets the entries of folders deleted from the drive (on a computer): neither the stack nor its recording is there any more, so
/// there is nothing to link to. Its cached preview goes too. An entry with either of the two is kept (a stack-only burst has no video).
fn prune(out: &Path, manifest: &mut Vec<Entry>) {
    let Some(root) = out.parent() else { return };
    // the folder, not the file: only a definite "not there" counts (a drive that errors is not a deletion)
    let gone = |p: PathBuf| p.parent().is_some_and(|d| matches!(d.try_exists(), Ok(false)));
    manifest.retain(|e| {
        let keep = !(gone(out.join(&e.output)) && gone(root.join(&e.source)));
        if !keep {
            let _ = std::fs::remove_file(out.join(".thumbs").join(format!("{}.png", e.output.replace('/', "__"))));
        }
        keep
    });
}

/// Whether `src` has a stack at least as new as itself.
pub fn is_stacked(root: &Path, out: &Path, src: &Path) -> bool {
    let target = output_path(root, out, src);
    target.exists() && newer(&target, src)
}

/// Where a recording's seeing is kept: the manifest entry of its stack when it has one, else `stacks/seeing.json`.
pub fn seeing_of(out: &Path, source: &str) -> Option<crate::seeing::Seeing> {
    manifest_values(out).into_iter().find(|v| v["source"] == source).and_then(|v| serde_json::from_value(v["seeing"].clone()).ok()).or_else(|| crate::seeing::read_store(out).get(source).copied())
}

/// The seeing of a recording that was stacked before the summary existed, or never: reads and ranks every frame as the stacker does (the
/// same passes, the same numbers as inside a stack made with these options) and stacks nothing. A recording with a manifest entry gets the
/// summary there, any other in `stacks/seeing.json`. The pictures and headers of finished stacks are not touched.
pub fn seeing_one(root: &Path, out: &Path, src: &Path, opts: &Options, cals: &CalSet) -> Result<crate::seeing::Seeing, String> {
    let ser = crate::ser::Ser::open(src).map_err(|e| e.to_string())?;
    let settings = Settings::from_sidecar(src);
    let (set, _) = catalog_calibration(src, settings);
    let (cal, _) = set.as_ref().unwrap_or(cals).for_settings(settings);
    let o = Options { rank_only: true, ..opts.clone() };
    let result = crate::stack::stack_frames(&ser, &o, &cal);
    crate::source::FrameSource::release(&ser);
    let sg = result?.report.seeing.ok_or("no frame of the recording could be scored")?.with_settings(settings.exposure_us, settings.gain);
    let rel = rel_name(src, root);
    let mut list = read_manifest(out);
    if let Some(e) = list.iter_mut().find(|e| e.source == rel) {
        e.seeing = Some(sg);
        write_manifest(out, &list)?;
    } else {
        crate::seeing::record(out, &rel, &sg)?;
    }
    Ok(sg)
}

/// Several recordings read as one: their frames one after the other, so that the stacker ranks them together and keeps the best frames of all.
pub struct Concat {
    parts: Vec<crate::ser::Ser>,
    starts: Vec<usize>,
    total: usize,
}

impl Concat {
    /// Opens the recordings; they must be the same size and colour pattern.
    pub fn open(files: &[PathBuf]) -> Result<Concat, String> {
        let mut parts: Vec<crate::ser::Ser> = Vec::new();
        for f in files {
            let s = crate::ser::Ser::open(f).map_err(|e| e.to_string())?;
            if let Some(a) = parts.first() {
                if (a.width, a.height) != (s.width, s.height) || crate::source::FrameSource::bayer(a) != crate::source::FrameSource::bayer(&s) {
                    return Err(format!("{} is not the same size or colour pattern as {}: bursts of different pictures cannot be stacked together", f.display(), files[0].display()));
                }
            }
            parts.push(s);
        }
        let (mut starts, mut total) = (Vec::new(), 0);
        for p in &parts {
            starts.push(total);
            total += p.frames();
        }
        Ok(Concat { parts, starts, total })
    }
}

impl crate::source::FrameSource for Concat {
    fn width(&self) -> usize { self.parts[0].width }
    fn height(&self) -> usize { self.parts[0].height }
    fn frames(&self) -> usize { self.total }
    fn bayer(&self) -> Option<crate::colour::Bayer> { crate::source::FrameSource::bayer(&self.parts[0]) }
    fn first_timestamp(&self) -> Option<f64> { crate::source::FrameSource::first_timestamp(&self.parts[0]) }
    fn last_timestamp(&self) -> Option<f64> { self.parts.last().and_then(|p| crate::source::FrameSource::last_timestamp(p)) }
    fn stamps_are_exposure_start(&self) -> bool { self.parts.iter().all(|p| crate::source::FrameSource::stamps_are_exposure_start(p)) }
    fn read_frame(&self, i: usize) -> Result<std::borrow::Cow<'_, [u16]>, String> {
        if i >= self.total {
            return Err(format!("frame {i} is past the end ({} frames)", self.total));
        }
        let k = self.starts.partition_point(|&s| s <= i).saturating_sub(1);
        crate::source::FrameSource::read_frame(&self.parts[k], i - self.starts[k])
    }
    fn describe(&self) -> String { format!("{} recordings, {} frames", self.parts.len(), self.total) }
    fn release(&self) { self.parts.iter().for_each(|p| crate::source::FrameSource::release(p)); }
}

/// The most recordings one combined stack takes (the server checks a request against it too).
pub const BEST_MAX: usize = 50;

/// Where the combined stack of these recordings goes, and the name the manifest knows it by: `stacks/<folder of the first>/stack_best<N>_<name of
/// the first>.fits` and `<folder>/best<N>_<name>.ser`, a recording that does not exist. The recordings are taken in name order, so the same
/// choice always gives the same file.
pub fn best_name(root: &Path, out: &Path, files: &[PathBuf]) -> (PathBuf, PathBuf) {
    let first = files.iter().min().cloned().unwrap_or_default();
    let stem = first.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let name = first.with_file_name(format!("best{}_{stem}.ser", files.len()));
    (output_path(root, out, &name), name)
}

/// Stack the best frames of several bursts together: the same pipeline as one burst, with the frames of all of them ranked as one list and the
/// best part kept. The recordings must have been taken with the same settings (exposure, gain, turned over after a flip or not). Prominence
/// lanes get no black disc: a combined stack has no disc positions. Records the entry like any other stack.
pub fn stack_best(root: &Path, out: &Path, files: &[PathBuf], opts: &Options, cals: &CalSet, float: bool) -> Result<Entry, String> {
    if files.len() < 2 {
        return Err("choose at least two recordings to stack together".into());
    }
    let mut files = files.to_vec();
    files.sort();
    let settings = Settings::from_sidecar(&files[0]);
    if let Some(f) = files.iter().skip(1).find(|f| Settings::from_sidecar(f) != settings) {
        return Err(format!("{} was taken with other settings (exposure, gain or turned over after a flip) than {}: stack them separately", f.display(), files[0].display()));
    }
    let src = Concat::open(&files)?;
    let (_, name) = best_name(root, out, &files);
    let (set, mut cat_notes) = catalog_calibration(&files[0], settings);
    let rels: Vec<String> = files.iter().map(|f| rel_name(f, root)).collect();
    cat_notes.push(format!("combined from {} recordings, their frames ranked together: {}", files.len(), rels.join(", ")));
    let result = stack_source(root, out, &name, &src, settings, None, opts, set.as_ref().unwrap_or(cals), float).map(|(mut e, _)| { cat_notes.append(&mut e.notes); e.notes = cat_notes; e });
    crate::source::FrameSource::release(&src);
    let entry = result?;
    record(out, &entry)?;
    Ok(entry)
}

/// Stack every recording under `root` into `out` (default `root/stacks`). Returns the entries of this run.
pub fn run(root: &Path, out: Option<&Path>, opts: &Options, cals: &CalSet, float: bool, force: bool, log: &dyn Fn(&str)) -> Result<Vec<Entry>, String> {
    let out = out.map(|p| p.to_path_buf()).unwrap_or_else(|| root.join("stacks"));
    let mut done = Vec::new();
    for src in find_recordings(root) {
        let rel = rel_name(&src, root);
        if !force && is_stacked(root, &out, &src) {
            log(&format!("skip {rel} (already stacked)"));
            continue;
        }
        match stack_one(root, &out, &src, opts, cals, float) {
            Ok(entry) => {
                log(&format!("{rel}: {} of {} frames, shift rms {:.2} px, {:.1} s", entry.kept, entry.frames, entry.shift_rms_px, entry.seconds));
                record(&out, &entry)?; // after every recording, so a stopped run keeps what it did
                done.push(entry);
            }
            Err(e) => log(&format!("{rel}: {e}")),
        }
    }
    Ok(done)
}

#[cfg(test)]
mod manifest_tests {
    use super::*;

    fn entry(source: &str) -> Entry {
        Entry { source: source.into(), output: format!("{source}.fits"), frames: 100, kept: 25, signal: 1.0, shift_rms_px: 0.5, refine_change_px: 0.1, clipped_fraction: 0.0, exposure_us: None, gain: None, dark_applied: false, flat_applied: false, flat_dark_applied: false, notes: vec![], seconds: 2.0, phases: vec![], disc: None, measure: None, colour: false, bayer: None, seeing: None }
    }
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-manifest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_folder_deleted_on_a_computer_is_forgotten_with_its_preview_and_the_rest_stays() {
        let root = dir("prune");
        let out = root.join("stacks");
        std::fs::create_dir_all(out.join("kept")).unwrap();
        std::fs::create_dir_all(out.join(".thumbs")).unwrap();
        std::fs::write(out.join("kept/a.fits"), b"x").unwrap();
        std::fs::write(out.join(".thumbs/gone__b.fits.png"), b"x").unwrap();
        // the first stack has no video (a stack-only burst), the second lost both its folders
        let named = |source: &str, output: &str| Entry { output: output.into(), ..entry(source) };
        write_manifest(&out, &[named("kept/a.ser", "kept/a.fits"), named("gone/b.ser", "gone/b.fits")]).unwrap();
        std::fs::write(out.join("kept/c.fits"), b"x").unwrap();
        record(&out, &named("kept/c.ser", "kept/c.fits")).unwrap();
        let got: Vec<String> = read_manifest(&out).into_iter().map(|e| e.source).collect();
        assert_eq!(got, ["kept/a.ser", "kept/c.ser"]);
        assert!(!out.join(".thumbs/gone__b.fits.png").exists());
    }

    #[test]
    fn a_damaged_manifest_is_made_again_from_the_log() {
        let d = dir("lost");
        for n in ["a", "b", "c"] { record(&d, &entry(n)).unwrap(); }
        assert_eq!(read_manifest(&d).len(), 3);
        // the drive dropped while the array was written, and fsck cut the file to nothing
        std::fs::write(d.join("manifest.json"), b"").unwrap();
        let got: Vec<String> = read_manifest(&d).into_iter().map(|e| e.source).collect();
        assert_eq!(got, ["a", "b", "c"]);
        // and the same for a file cut off in the middle, or deleted
        std::fs::write(d.join("manifest.json"), b"[{\"source\":\"a\",\"outp").unwrap();
        assert_eq!(read_manifest(&d).len(), 3);
        std::fs::remove_file(d.join("manifest.json")).unwrap();
        assert_eq!(read_manifest(&d).len(), 3);
        // the next recording makes both whole again
        record(&d, &entry("d")).unwrap();
        let again: Vec<Entry> = serde_json::from_str(&std::fs::read_to_string(d.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(again.len(), 4);
    }

    #[test]
    fn a_log_cut_off_in_its_last_line_loses_only_that_line() {
        let d = dir("cut");
        for n in ["a", "b"] { record(&d, &entry(n)).unwrap(); }
        let log = std::fs::read_to_string(d.join("manifest.jsonl")).unwrap();
        std::fs::write(d.join("manifest.jsonl"), format!("{log}{{\"source\":\"c\",\"outp")).unwrap();
        assert_eq!(read_manifest(&d).len(), 2, "the array is whole");
        std::fs::remove_file(d.join("manifest.json")).unwrap();
        let got: Vec<String> = read_manifest(&d).into_iter().map(|e| e.source).collect();
        assert_eq!(got, ["a", "b"], "the cut line is dropped, the rest stays");
    }

    #[test]
    fn deleting_entries_rewrites_both_files_so_they_do_not_come_back() {
        let d = dir("delete");
        for n in ["a", "b", "c"] { record(&d, &entry(n)).unwrap(); }
        let keep: Vec<Entry> = read_manifest(&d).into_iter().filter(|e| e.source != "b").collect();
        write_manifest(&d, &keep).unwrap();
        std::fs::remove_file(d.join("manifest.json")).unwrap();
        let got: Vec<String> = read_manifest(&d).into_iter().map(|e| e.source).collect();
        assert_eq!(got, ["a", "c"]);
    }

    #[test]
    fn a_recording_stacked_again_replaces_its_entry() {
        let d = dir("again");
        record(&d, &entry("a")).unwrap();
        let mut e = entry("a");
        e.kept = 99;
        record(&d, &e).unwrap();
        let got = read_manifest(&d);
        assert_eq!((got.len(), got[0].kept), (1, 99));
        std::fs::remove_file(d.join("manifest.json")).unwrap();
        let got = read_manifest(&d);
        assert_eq!((got.len(), got[0].kept), (1, 99), "the log keeps the last line for a recording");
    }
}
