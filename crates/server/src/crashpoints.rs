//! Named crash points of the persistent run (docs/project/deep-sky/persistent-run-testing.md, "The crash-point model").
//!
//! A crash point is a place in the code where the box could lose power. `crash_point!(points::NAME)` compiles to nothing unless the build is a
//! test build or has the `sim-faults` feature; the name is a constant listed here, so a test that names a point that no longer exists does not
//! compile. A test never sleeps to reach a point: it arms the point on its own thread (`arm`), runs the code, and the point stops it at that line
//! with a panic carrying `Crashed` (`catch`); the files are then exactly what a power cut at that line leaves (the process model: what was
//! written to the file system stays, what was not never was). On the real binary built with `sim-faults`, `SKYCTL_CRASH_AT=<name>[:<count>]`
//! aborts the process there (no destructors, as a power cut). The package never has the feature.

#![allow(dead_code)]

/// The ids of the crash-point model that the run's own files have (the id in the comment is the row of the table).
pub mod points {
    /// CP01: the run folder and its document are written, `run_started` is not.
    pub const START_BEFORE_RUN_STARTED: &str = "run.start.before_run_started";
    /// CP01: the `active` pointer, before its rename and after.
    pub const ACTIVE_BEFORE_RENAME: &str = "run.active.before_rename";
    pub const ACTIVE_AFTER_RENAME: &str = "run.active.after_rename";
    /// CP20: the document (a new revision), before its rename and after.
    pub const DOCUMENT_BEFORE_RENAME: &str = "run.document.before_rename";
    pub const DOCUMENT_AFTER_RENAME: &str = "run.document.after_rename";
    /// CP08, CP09: the snapshot `run.state`, before its rename and after.
    pub const STATE_BEFORE_RENAME: &str = "run.state.before_rename";
    pub const STATE_AFTER_RENAME: &str = "run.state.after_rename";
    /// CP10: half of a journal line is written (the other half never was).
    pub const JOURNAL_MID_LINE: &str = "run.journal.mid_line";
    /// CP10: a whole line is written, not yet synced.
    pub const JOURNAL_BEFORE_SYNC: &str = "run.journal.before_sync";
    /// A line is synced: it is on the disk, the caller has not acted on it yet.
    pub const JOURNAL_AFTER_SYNC: &str = "run.journal.after_sync";
    /// CP05 to CP07: a FITS frame (`skyctl_core::durable::write_atomic`): its `.part` is written and not synced, synced and not renamed, renamed
    /// and the folder not synced. The names are the ones the core crate calls the hook with.
    pub const FITS_PART_WRITTEN: &str = skyctl_core::durable::points::PART_WRITTEN;
    pub const FITS_PART_SYNCED: &str = skyctl_core::durable::points::PART_SYNCED;
    pub const FITS_RENAMED: &str = skyctl_core::durable::points::RENAMED;
    /// S3, the frame order: the frame file is whole on the drive, its journal line is not written yet; the line is written and synced.
    pub const FRAME_BEFORE_LINE: &str = "run.frame.before_line";
    pub const FRAME_AFTER_LINE: &str = "run.frame.after_line";
    /// S3, recovery: a whole `.part` is about to be renamed to its `.recovered.fits` name; it is renamed (the line is not written).
    pub const RECOVER_BEFORE_RENAME: &str = "run.recover.before_rename";
    pub const RECOVER_AFTER_RENAME: &str = "run.recover.after_rename";
    /// S3, recovery: the `interrupted` line is written and synced, the decision's line is not.
    pub const RECOVER_BEFORE_DECISION: &str = "run.recover.before_decision";
    /// S4, the prologue: an action (a stop, tracking off, the cooler) was sent and its line is not written; the checks are written and the
    /// decision's line is not. Tested in `runcheck.rs` (not in `ALL`: the script of the run store does not reach them).
    pub const PROLOGUE_AFTER_ACTION: &str = "run.prologue.after_action";
    pub const PROLOGUE_AFTER_CHECKS: &str = "run.prologue.after_checks";
    /// S5, a move of the night runner (CP12, CP13, CP22): its `motion_intent` is synced and the move is not sent yet; the move is over and its
    /// `motion_done` is not written. Tested in `nightrun.rs` (not in `ALL`, for the same reason as the prologue's).
    pub const MOTION_AFTER_INTENT: &str = "run.motion.after_intent";
    /// S6 part 2: a run is taken up again (`resumed` line), before the line and after it, synced. Tested in `runresume.rs` (not in `ALL`).
    pub const RESUME_BEFORE_LINE: &str = "run.resume.before_line";
    pub const RESUME_AFTER_LINE: &str = "run.resume.after_line";
    /// S6 part 3: an edit or an undo of a running plan: the journal line is written first, the plan file after it. Tested in `runedit.rs` (not in `ALL`).
    pub const EDIT_BEFORE_LINE: &str = "run.edit.before_line";
    pub const EDIT_AFTER_LINE: &str = "run.edit.after_line";
    pub const EDIT_AFTER_PLAN: &str = "run.edit.after_plan";
    pub const MOTION_BEFORE_DONE: &str = "run.motion.before_done";
    /// S5, the meridian flip (CP16): a stage's line is written and the flip goes on.
    pub const FLIP_AFTER_STAGE: &str = "run.flip.after_stage";
    /// The End area: its `end_decision` line (what it will do, what it will skip and why) is synced and nothing of it is done yet. Tested in `nightrun.rs`.
    pub const END_AFTER_DECISION: &str = "run.end.after_decision";
    /// A run that waits after a mount fault: the `recovery_wait` line is about to be written / is written (and the run stays active). Tested in `planrun.rs`.
    pub const WAIT_BEFORE_LINE: &str = "run.wait.before_line";
    pub const WAIT_AFTER_LINE: &str = "run.wait.after_line";
}

/// Lets the core crate's file saver reach the named points above (a test build or `sim-faults` only; the package never calls it).
#[cfg(any(test, feature = "sim-faults"))]
pub fn install_file_hook() {
    skyctl_core::durable::set_hook(reached);
}

/// Every name above, for the tests that arm each point in turn.
pub const ALL: &[&str] = &[
    points::START_BEFORE_RUN_STARTED,
    points::ACTIVE_BEFORE_RENAME,
    points::ACTIVE_AFTER_RENAME,
    points::DOCUMENT_BEFORE_RENAME,
    points::DOCUMENT_AFTER_RENAME,
    points::STATE_BEFORE_RENAME,
    points::STATE_AFTER_RENAME,
    points::JOURNAL_MID_LINE,
    points::JOURNAL_BEFORE_SYNC,
    points::JOURNAL_AFTER_SYNC,
    points::FITS_PART_WRITTEN,
    points::FITS_PART_SYNCED,
    points::FITS_RENAMED,
    points::FRAME_BEFORE_LINE,
    points::FRAME_AFTER_LINE,
    points::RECOVER_BEFORE_RENAME,
    points::RECOVER_AFTER_RENAME,
    points::RECOVER_BEFORE_DECISION,
];

/// The panic payload of a crash point that fired.
#[derive(Debug, PartialEq, Eq)]
pub struct Crashed(pub &'static str);

#[cfg(any(test, feature = "sim-faults"))]
mod armed {
    use std::cell::RefCell;

    thread_local! {
        /// (name, how many more times it may be reached before it fires), per thread, so tests that run side by side never see each other's.
        static ARMED: RefCell<Option<(&'static str, u32)>> = const { RefCell::new(None) };
    }

    pub fn arm(name: &'static str, nth: u32) {
        ARMED.with(|a| *a.borrow_mut() = Some((name, nth.max(1))));
    }

    pub fn disarm() {
        ARMED.with(|a| *a.borrow_mut() = None);
    }

    pub fn reached(name: &'static str) {
        let fire = ARMED.with(|a| {
            let mut a = a.borrow_mut();
            match a.as_mut() {
                Some((n, left)) if *n == name => {
                    *left -= 1;
                    *left == 0
                }
                _ => false,
            }
        });
        if fire {
            disarm();
            std::panic::resume_unwind(Box::new(super::Crashed(name)));
        }
        #[cfg(all(feature = "sim-faults", not(test)))]
        from_env(name);
    }

    /// `SKYCTL_CRASH_AT=<name>[:<count>]`: the Nth time the point is reached the process aborts, as a power cut would.
    #[cfg(all(feature = "sim-faults", not(test)))]
    fn from_env(name: &str) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static SEEN: AtomicU32 = AtomicU32::new(0);
        let Ok(spec) = std::env::var("SKYCTL_CRASH_AT") else { return };
        let (want, count) = match spec.split_once(':') {
            Some((n, c)) => (n.to_string(), c.parse::<u32>().unwrap_or(1).max(1)),
            None => (spec.clone(), 1),
        };
        if want == name && SEEN.fetch_add(1, Ordering::SeqCst) + 1 >= count {
            std::process::abort();
        }
    }
}

#[cfg(any(test, feature = "sim-faults"))]
#[allow(unused_imports)]
pub use armed::{arm, disarm, reached};

/// Compiles to nothing in the package.
macro_rules! crash_point {
    ($name:expr) => {{
        #[cfg(any(test, feature = "sim-faults"))]
        $crate::crashpoints::reached($name);
        #[cfg(not(any(test, feature = "sim-faults")))]
        {
            let _ = $name;
        }
    }};
}
pub(crate) use crash_point;

/// Runs `f` and says whether the point fired in it (`Err(name)`) or not; any other panic goes on.
#[cfg(test)]
pub fn catch<R>(f: impl FnOnce() -> R) -> Result<R, &'static str> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => Ok(r),
        Err(p) => match p.downcast::<Crashed>() {
            Ok(c) => Err(c.0),
            Err(other) => std::panic::resume_unwind(other),
        },
    }
}

#[cfg(test)]
mod fits_points {
    use super::*;

    #[test]
    fn a_cut_at_each_fits_step_leaves_no_short_file_under_its_name() {
        install_file_hook();
        let d = std::env::temp_dir().join(format!("skyctl-fits-cp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let frame = skyctl_core::Frame::new(4, 4, skyctl_core::PixelFormat::Mono16, vec![9; 32]);
        for (i, name) in [points::FITS_PART_WRITTEN, points::FITS_PART_SYNCED, points::FITS_RENAMED].into_iter().enumerate() {
            let p = d.join(format!("f{i}.fits"));
            arm(name, 1);
            let r = catch(|| skyctl_capture::write_fits(&p, &frame, &Default::default()));
            disarm();
            assert_eq!(r.err(), Some(name));
            if name == points::FITS_RENAMED {
                let n = skyctl_core::durable::fits_expected_len(&p).unwrap();
                assert_eq!(n, Some(std::fs::metadata(&p).unwrap().len()), "after the rename the file is whole");
            } else {
                assert!(!p.exists(), "{name}: the final name must not exist yet");
                assert!(skyctl_core::durable::part_path(&p).exists());
            }
        }
        // the sweep at the next start sets the leftovers right
        let s = skyctl_core::durable::sweep_fits(&d, 100);
        assert_eq!(s.removed_parts.len() + s.whole_parts.len(), 2);
        assert!(s.short_files.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
