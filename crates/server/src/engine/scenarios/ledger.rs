//! The frame ledger (N6 of the refactor plan): a test-only record of what happened to EVERY frame the simulated camera delivered.
//!
//! The simulated camera numbers its frames (`Frame::seq`) and stamps each with the exposure and gain it was taken at (`Frame::meta`). The engine
//! reports, from a few one-line hooks behind `#[cfg(test)]` in `step_capture`, `step_flats`, `step_darks_inner` and `step_prominence`, what it did
//! with each: skipped (a lane change, a filter wheel turning or settling, an exposure change), pushed to the recording, written to a calibration,
//! kept, dropped (buffer full), or not recording. Two properties must always hold, and `check` states them:
//!
//!  A. every frame that was used (pushed, written, kept) was exposed with the settings of the unit it was used for (its lane's, the flat's, the dark's);
//!  B. the sequence numbers of the frames of one unit (a burst) are consecutive: the frames skipped by rule, the dropped ones and the used ones
//!     together are one unbroken run, so no frame vanished between the camera and its fate.
//!
//! Besides: every frame the camera delivered reached the engine's job (the numbers from the first to the last have no hole), and every frame that
//! reached a recording, a calibration or a prominence job has a fate.
//!
//! The golden `frames.txt` is a summary that does not depend on the speed of the machine: per unit, in order, the counts of each fate that are
//! fixed by rule (not the frames that waited between bursts).

use super::super::*;
use skyctl_core::FrameMeta;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// What was done with one frame.
#[derive(Clone, Debug)]
pub(super) struct Fate {
    /// `skipped: lane change`, `pushed`, `dropped: buffer full`, ... (see `USED` for the kinds that count as used).
    pub kind: &'static str,
    /// The burst (or the calibration run) the frame belongs to: `burst 3 lane b`, `flats`.
    pub unit: String,
    /// The frame's number in what was kept (`pushed` as frame 3), 0 when not applicable.
    pub n: u32,
    /// The exposure (us) and the gain (None: not set by the unit) the unit asked for.
    pub expect: Option<(f64, Option<f64>)>,
}

/// The fates that mean the frame was used for what it was taken for.
const USED: &[&str] = &["pushed", "written", "kept"];
fn is_used(kind: &str) -> bool { USED.iter().any(|u| kind.starts_with(u)) }

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub seq: u64,
    pub job: &'static str,
    pub meta: Option<FrameMeta>,
    pub fate: Option<Fate>,
    /// A second fate was reported for the same frame (a hook in the wrong place).
    pub twice: bool,
}

/// The rows of one scenario's engine.
#[derive(Default)]
pub(super) struct FrameLedger(Mutex<Vec<Row>>);

impl FrameLedger {
    pub fn rows(&self) -> Vec<Row> { self.0.lock().unwrap().clone() }
}

/// The ledgers scenarios asked for, by the data folder of their engine.
static LEDGERS: Mutex<Option<HashMap<PathBuf, Arc<FrameLedger>>>> = Mutex::new(None);

pub(super) fn register(dir: PathBuf, ledger: Arc<FrameLedger>) { LEDGERS.lock().unwrap().get_or_insert_with(HashMap::new).insert(dir, ledger); }
pub(super) fn unregister(ledger: &Arc<FrameLedger>) { if let Some(m) = LEDGERS.lock().unwrap().as_mut() { m.retain(|_, l| !Arc::ptr_eq(l, ledger)) } }

thread_local! {
    /// The frame the engine thread is working on: its ledger and its row.
    static CURRENT: RefCell<Option<(Arc<FrameLedger>, usize)>> = const { RefCell::new(None) };
}

fn job_kind(j: &Job) -> &'static str {
    match j { Job::Idle => "idle", Job::Single { .. } => "single", Job::Capture(_) => "capture", Job::Flats(_) => "flats", Job::Prominence(_) => "prominence", Job::Darks(_) => "darks" }
}

/// Hook (in `step_job`): a frame has reached the engine's job.
pub(crate) fn arrive(e: &Engine, frame: &Frame) {
    let ledger = LEDGERS.lock().unwrap().as_ref().and_then(|m| m.get(&e.storage.dir()).cloned());
    CURRENT.with(|c| *c.borrow_mut() = ledger.map(|l| {
        let mut rows = l.0.lock().unwrap();
        rows.push(Row { seq: frame.seq, job: job_kind(&e.capture.job), meta: frame.meta, fate: None, twice: false });
        let i = rows.len() - 1;
        drop(rows);
        (l, i)
    }));
}

/// Hook: the fate of the frame that has just arrived.
pub(crate) fn fate(kind: &'static str, unit: impl Into<String>, n: u32, expect: Option<(f64, Option<f64>)>) {
    CURRENT.with(|c| {
        if let Some((l, i)) = c.borrow().as_ref() {
            let mut rows = l.0.lock().unwrap();
            let r = &mut rows[*i];
            r.twice = r.fate.is_some();
            r.fate = Some(Fate { kind, unit: unit.into(), n, expect });
        }
    });
}

/// Hook (in `step_capture`): the fate of a frame of a burst, `burst_no` being the burst it belongs to (1 for the first).
pub(crate) fn fate_capture(kind: &'static str, lanes: &Option<Lanes>, burst_no: u32, n: u32) {
    let (unit, expect) = match lanes {
        Some(l) if burst_no >= 1 => {
            let spec = &l.specs[((burst_no - 1) % l.specs.len() as u32) as usize];
            (format!("burst {burst_no} lane {}", spec.name), Some((spec.exposure_us, spec.gain.or(l.original.1))))
        }
        _ => (format!("burst {burst_no}"), None),
    };
    fate(kind, unit, n, expect);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The two properties (and the bookkeeping that makes them mean something).

/// Everything wrong with the ledger, one line each; empty when the properties hold.
pub(super) fn check(rows: &[Row]) -> Vec<String> {
    let mut bad = Vec::new();
    // every frame the camera delivered reached the job, in order, with no hole
    for w in rows.windows(2) {
        if w[1].seq != w[0].seq + 1 { bad.push(format!("the camera's frames {} and {} follow each other in the ledger: a frame never reached the job", w[0].seq, w[1].seq)) }
    }
    for r in rows {
        if r.twice { bad.push(format!("frame {} was given two fates", r.seq)) }
        if r.fate.is_none() && matches!(r.job, "capture" | "flats" | "darks" | "prominence") { bad.push(format!("frame {} reached a {} job and has no fate", r.seq, r.job)) }
    }
    // A. a frame that was used was exposed with the settings of what it was used for
    for r in rows {
        let Some(f) = &r.fate else { continue };
        if !is_used(f.kind) { continue }
        let Some((exp, gain)) = f.expect else { continue };
        match r.meta {
            None => bad.push(format!("A: frame {} ({} of {}) carries no settings", r.seq, f.kind, f.unit)),
            Some(m) => {
                if (m.exposure_us - exp).abs() > 1e-6 { bad.push(format!("A: frame {} was {} in {} but taken at {} us, not the {} us of its unit", r.seq, f.kind, f.unit, m.exposure_us, exp)) }
                if let Some(g) = gain { if (m.gain - g).abs() > 1e-6 { bad.push(format!("A: frame {} was {} in {} but taken at gain {}, not the {} of its unit", r.seq, f.kind, f.unit, m.gain, g)) } }
            }
        }
    }
    // B. the frames of a unit are one unbroken run of sequence numbers
    for (unit, seqs) in units(rows) {
        for w in seqs.windows(2) {
            if w[1] != w[0] + 1 { bad.push(format!("B: in {unit} frame {} is followed by frame {}: {} frames between them have no place in the unit", w[0], w[1], w[1] - w[0] - 1)) }
        }
    }
    bad
}

/// The units in the order they began, each with the (sorted) sequence numbers of the frames that have a fate in it, apart from the frames that waited
/// between bursts.
fn units(rows: &[Row]) -> Vec<(String, Vec<u64>)> {
    let mut out: Vec<(String, Vec<u64>)> = Vec::new();
    for r in rows {
        let Some(f) = &r.fate else { continue };
        if f.kind.starts_with("not recording") { continue }
        match out.iter_mut().find(|(u, _)| *u == f.unit) {
            Some((_, v)) => v.push(r.seq),
            None => out.push((f.unit.clone(), vec![r.seq])),
        }
    }
    for (_, v) in out.iter_mut() { v.sort_unstable() }
    out
}

/// The golden: for each unit, in order, what happened to its frames, as counts that the rules fix. Frames that waited between bursts, and frames
/// that waited for the wheel to turn (as many as the machine delivers in that time), are not counted.
pub(super) fn summary(rows: &[Row]) -> String {
    let mut out = String::from("# What happened to every frame the camera delivered, by burst or run (counts fixed by rule; frames that waited between bursts or for a wheel are not counted)\n");
    let mut seen: Vec<String> = Vec::new();
    for r in rows { if let Some(f) = &r.fate { if !f.kind.starts_with("not recording") && !seen.contains(&f.unit) { seen.push(f.unit.clone()) } } }
    for unit in &seen {
        let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
        let mut settings: Vec<(f64, f64)> = Vec::new();
        let mut numbers: Vec<u32> = Vec::new();
        for r in rows {
            let Some(f) = &r.fate else { continue };
            if &f.unit != unit { continue }
            if f.kind.starts_with("not recording") { continue }
            *counts.entry(f.kind).or_default() += 1;
            if is_used(f.kind) {
                if let Some(m) = r.meta { if !settings.contains(&(m.exposure_us, m.gain)) { settings.push((m.exposure_us, m.gain)) } }
                numbers.push(f.n);
            }
        }
        out.push_str(&format!("{unit}\n"));
        for (k, n) in &counts {
            if k.starts_with("skipped: wheel turning") { out.push_str(&format!("  {k}: yes\n")) } else { out.push_str(&format!("  {k}: {n}\n")) }
        }
        if !settings.is_empty() {
            out.push_str(&format!("  taken at: {}\n", settings.iter().map(|(e, g)| format!("{e} us, gain {g}")).collect::<Vec<_>>().join("; ")));
            let in_order = numbers.iter().enumerate().all(|(i, n)| *n as usize == i + 1);
            out.push_str(&format!("  numbered 1 to {} in order: {}\n", numbers.len(), if in_order { "yes" } else { "NO" }));
        }
    }
    let n = rows.len();
    out.push_str(&format!("every frame reached the job in order: {}\n", if rows.windows(2).all(|w| w[1].seq == w[0].seq + 1) && n > 0 { "yes" } else { "NO" }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(seq: u64, kind: Option<&'static str>, unit: &str, taken_at: (f64, f64)) -> Row {
        Row { seq, job: "capture", meta: Some(FrameMeta { exposure_us: taken_at.0, gain: taken_at.1 }), fate: kind.map(|k| Fate { kind: k, unit: unit.into(), n: 0, expect: Some((1000.0, Some(100.0))) }), twice: false }
    }

    #[test]
    fn a_clean_burst_passes_both_properties() {
        let rows = vec![row(1, Some("skipped: lane change"), "burst 1", (500.0, 100.0)), row(2, Some("skipped: lane change"), "burst 1", (500.0, 100.0)), row(3, Some("pushed"), "burst 1", (1000.0, 100.0)), row(4, Some("pushed"), "burst 1", (1000.0, 100.0))];
        assert_eq!(check(&rows), Vec::<String>::new());
    }

    #[test]
    fn a_frame_pushed_with_the_old_exposure_breaks_property_a() {
        // the lane changed to 1000 us but only ONE frame in flight was skipped: the second pushed frame is still the old exposure
        let rows = vec![row(1, Some("skipped: lane change"), "burst 1", (500.0, 100.0)), row(2, Some("pushed"), "burst 1", (500.0, 100.0)), row(3, Some("pushed"), "burst 1", (1000.0, 100.0))];
        let bad = check(&rows);
        assert!(bad.len() == 1 && bad[0].starts_with("A: frame 2"), "{bad:?}");
        let rows = vec![row(1, Some("pushed"), "burst 1", (1000.0, 150.0))];
        assert!(check(&rows)[0].contains("gain 150"), "the gain is judged too");
    }

    #[test]
    fn a_frame_that_vanished_inside_a_burst_breaks_property_b() {
        let rows = vec![row(1, Some("pushed"), "burst 1", (1000.0, 100.0)), row(2, None, "", (1000.0, 100.0)), row(4, Some("pushed"), "burst 1", (1000.0, 100.0))];
        let bad = check(&rows);
        assert!(bad.iter().any(|b| b.starts_with("B: in burst 1 frame 1 is followed by frame 4: 2 frames")), "{bad:?}");
        assert!(bad.iter().any(|b| b.contains("never reached the job")), "{bad:?}");
        assert!(bad.iter().any(|b| b.contains("frame 2 reached a capture job and has no fate")), "{bad:?}");
    }

    #[test]
    fn frames_that_waited_between_bursts_do_not_break_a_run() {
        let rows = vec![row(1, Some("pushed"), "burst 1", (1000.0, 100.0)), row(2, Some("not recording: waiting"), "burst 1", (1000.0, 100.0)), row(3, Some("pushed"), "burst 2", (1000.0, 100.0))];
        assert_eq!(check(&rows), Vec::<String>::new());
    }
}
