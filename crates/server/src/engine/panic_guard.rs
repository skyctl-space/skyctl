//! A panic on the engine thread must not leave a living web server in front of a dead engine (2026-12-29: a `clamp` with crossed bounds in the focus
//! score panicked the thread one second into a meridian flip; the page then served a frozen status for as long as nobody noticed, with 201 frames in RAM).
//!
//! What happens now, in order:
//! 1. the panic is caught at the top of the engine thread and logged with its message (the default hook has already written its place);
//! 2. a record goes into the settings file (`engine_panic`: when, and the message), so that the next start says so (a notice, an event);
//! 3. the recording buffer is written to the drive (the same step as a clean stop, under the same watchdog, so a hang cannot keep the process alive);
//! 4. the process exits with code 70, and systemd (`Restart=on-failure`) starts it again.
//!
//! **The mount is NOT touched here.** The engine's state after a panic is not to be trusted, and a command sent from it could be the wrong one (ADR 0030:
//! nothing of ours is assumed running that we cannot show). What covers the mount is the motion-intent record (`intent.rs`), which was written before
//! the move began: a CONTINUOUS move of ours (the pad) is stopped by the next start, confirmed inside ADR 0030's window; a BOUNDED one (a Go to, the
//! flip's slew) ends by itself on the mount, and the next start reports it (`motion_intent_bounded_found`) without sending anything, because stopping a
//! flip half-way would leave the pointing worse than letting it arrive. Tracking, which the flip turned off, is not switched back on from here either:
//! the person is told in the notice, and the resume after a restart (`resume_after_drop`) puts it back once the camera and the target are found.
use super::*;
use std::any::Any;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// The settings key of the record.
pub(super) const KEY: &str = "engine_panic";
/// The exit code (EX_SOFTWARE): not 0, so `Restart=on-failure` restarts the service.
pub(super) const EXIT_CODE: i32 = 70;

/// The text of a panic payload.
pub(super) fn message(p: &(dyn Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() { s.to_string() } else if let Some(s) = p.downcast_ref::<String>() { s.clone() } else { "a panic with no text".into() }
}

/// Runs `run` on `target`; when it panics, calls `on_panic` with the message (itself guarded: a second panic does not stop `exit`), then `exit(EXIT_CODE)`,
/// and returns the payload (only reached when `exit` returns, which a test's does).
pub(super) fn guard<T>(target: &mut T, run: impl FnOnce(&mut T), on_panic: impl FnOnce(&mut T, &str), exit: impl FnOnce(i32)) -> Result<(), Box<dyn Any + Send>> {
    match catch_unwind(AssertUnwindSafe(|| run(target))) {
        Ok(()) => Ok(()),
        Err(p) => {
            let text = message(&*p);
            if catch_unwind(AssertUnwindSafe(|| on_panic(target, &text))).is_err() { log::error!("the engine thread panicked again while it was being closed down"); }
            exit(EXIT_CODE);
            Err(p)
        }
    }
}

/// Writes the record the next start reads.
pub(super) fn record(config_file: &std::path::Path, message: &str) {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let text: String = message.chars().take(500).collect();
    let _ = crate::config::update(config_file, |m| { m.insert(KEY.into(), json!({ "at_unix": at, "message": text })); });
}

impl Engine {
    /// The engine loop, guarded: see the module's text.
    pub(super) fn run_guarded(&mut self, rx: Receiver<Input>) {
        let r = guard(self, |e| e.run(rx), |e, m| e.after_panic(m), |code| {
            // a test binary must not exit; its engine thread simply ends and `resume_unwind` below fails the test that joins it
            if !cfg!(test) { std::process::exit(code) }
        });
        if let Err(p) = r { resume_unwind(p) }
    }

    fn after_panic(&mut self, message: &str) {
        log::error!("the engine thread panicked: {message}: the process exits (code {EXIT_CODE}) and the service starts again");
        record(self.storage.config_file(), message);
        // the journal's line, when it can still be written; a failure here must not keep the frames in RAM from the drive
        let _ = catch_unwind(AssertUnwindSafe(|| self.event("engine_panicked", json!({ "message": message }))));
        crate::shutdown::start_watchdog(); // the flush below is bounded like the one of a clean stop
        crate::shutdown::step(crate::shutdown::FLUSH_STEP, || { let _ = catch_unwind(AssertUnwindSafe(|| self.capture.draining = None)); });
    }

    /// Says once, after the restart, that the engine stopped by itself.
    pub(super) fn step_panic_notice(&mut self) {
        let Some((at, message)) = self.hk.after_restart.panicked.take() else { return };
        let when = chrono::DateTime::from_timestamp(at, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
        self.event("engine_restarted_after_panic", json!({ "at_unix": at, "message": message }));
        self.notice_key("warning", "notice.engine_stopped_unexpectedly", &[("when", when)]);
        self.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_caught_reported_with_its_message_and_ends_in_exit_code_70() {
        let (mut seen, mut code) = (String::new(), None);
        let mut state = 0;
        let r = guard(&mut state, |s| { *s = 1; let v: Vec<i32> = vec![]; let _ = v[3]; }, |s, m| { *s = 2; seen = m.to_string(); }, |c| code = Some(c));
        assert!(r.is_err());
        assert_eq!(state, 2, "the clean-up ran after the run");
        assert!(seen.contains("index out of bounds"), "{seen}");
        assert_eq!(code, Some(70));
    }

    #[test]
    fn a_panic_with_a_formatted_message_keeps_its_text() {
        let (mut seen, mut code) = (String::new(), None);
        let _ = guard(&mut (), |_| panic!("min > max: {} > {}", 3, 2), |_, m| seen = m.to_string(), |c| code = Some(c));
        assert_eq!((seen.as_str(), code), ("min > max: 3 > 2", Some(70)));
    }

    #[test]
    fn a_second_panic_in_the_clean_up_still_exits() {
        let mut code = None;
        let r = guard(&mut (), |_| panic!("first"), |_, _| panic!("second"), |c| code = Some(c));
        assert!(r.is_err());
        assert_eq!(code, Some(70));
    }

    #[test]
    fn a_run_that_ends_by_itself_does_not_exit() {
        let mut code = None;
        let r = guard(&mut (), |_| {}, |_, _| panic!("not called"), |c| code = Some(c));
        assert!(r.is_ok());
        assert_eq!(code, None);
    }

    #[tokio::test]
    async fn the_start_after_a_panic_says_so_once_and_takes_the_record_off() {
        let dir = std::env::temp_dir().join(format!("skyctl-panic-guard-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir.join("cfg.json"), "min > max");
        let start = || {
            let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
            spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
        };
        let (h, jh) = start();
        let t0 = Instant::now();
        while !h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.engine_stopped_unexpectedly")) {
            assert!(t0.elapsed().as_secs_f64() < 10.0 * test_slack(), "no notice");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let n = h.status.borrow().notices.iter().find(|n| n.key.as_deref() == Some("notice.engine_stopped_unexpectedly")).cloned().unwrap();
        assert!(n.text.contains("stopped unexpectedly"), "{}", n.text);
        assert!(crate::config::read(&dir.join("cfg.json")).get(KEY).is_none(), "the record is taken off the file");
        drop(h);
        jh.join().unwrap();
        // the next start has nothing to say
        let (h, jh) = start();
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(!h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.engine_stopped_unexpectedly")));
        drop(h);
        jh.join().unwrap();
    }
}
