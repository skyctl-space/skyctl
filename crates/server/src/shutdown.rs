//! Waiting for the signal that stops the server: Ctrl-C (SIGINT) and SIGTERM, which is what `systemctl stop`, `systemctl restart` and
//! `apt` send. Both end the same way, so the engine's `shutdown()` runs (camera controls put back, the cooler record kept, the RAM buffer
//! flushed to disk, the mount stopped and detached).
//!
//! The stop is bounded (2026-12-22: the box logged "connections still open" and then nothing for 3 minutes until systemd's SIGKILL): each step is
//! logged with its duration (`step`), so the log shows what hung, and a watchdog (`start_watchdog`) ends the process by itself when the stop has
//! not finished in `LIMIT` (longer only while a recording's buffer is still being written to the drive).
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long the stop may take before the process exits by itself.
pub const LIMIT: Duration = Duration::from_secs(30);
/// How long it may take while the recording buffer is flushed (frames still in RAM): still under systemd's TimeoutStopSec of 180 s.
pub const FLUSH_LIMIT: Duration = Duration::from_secs(150);
/// The step that flushes the recording buffer (the one that may take longer).
pub const FLUSH_STEP: &str = "writing the recording buffer to the drive";

static STEP: Mutex<&'static str> = Mutex::new("");

/// Runs one step of the stop, logging what it is and how long it took; the watchdog names the step that did not end.
pub fn step<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    *STEP.lock().unwrap_or_else(|e| e.into_inner()) = name;
    let t = Instant::now();
    let r = f();
    log::info!("shutdown: {name}: {} ms", t.elapsed().as_millis());
    r
}

/// Names the step that starts now, without timing it (one whose end is logged elsewhere).
pub fn step_name(name: &'static str) {
    *STEP.lock().unwrap_or_else(|e| e.into_inner()) = name;
}

/// Whether the watchdog gives up after `elapsed` with `step` running.
pub fn give_up(elapsed: Duration, step: &str) -> bool {
    elapsed >= if step == FLUSH_STEP { FLUSH_LIMIT } else { LIMIT }
}

/// Starts the last resort: a thread that exits the process (code 1) when the stop has not finished in time, naming the step it was in.
pub fn start_watchdog() {
    let t = Instant::now();
    let _ = std::thread::Builder::new().name("shutdown-watchdog".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let step = *STEP.lock().unwrap_or_else(|e| e.into_inner());
        if give_up(t.elapsed(), step) {
            log::error!("shutdown: not finished {:.0} s after the stop signal, still at \"{step}\": the process exits by itself", t.elapsed().as_secs_f64());
            std::process::exit(1);
        }
    });
}

/// Resolves when the process is asked to stop (SIGINT or SIGTERM; on a system without Unix signals, Ctrl-C only).
pub async fn signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) {
            (Ok(mut term), Ok(mut int)) => {
                tokio::select! {
                    _ = term.recv() => log::info!("SIGTERM received"),
                    _ = int.recv() => log::info!("SIGINT received"),
                }
                return;
            }
            (Err(e), _) | (_, Err(e)) => log::warn!("cannot listen for SIGTERM: {e}; Ctrl-C only"),
        }
    }
    // Windows: Ctrl-C, Ctrl-Break (what a program that started the server can send), the console window closed, signing out and shutting
    // down. After the last three Windows ends the process within a few seconds whatever it is still doing.
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        if let (Ok(mut c), Ok(mut brk), Ok(mut close), Ok(mut off), Ok(mut down)) = (windows::ctrl_c(), windows::ctrl_break(), windows::ctrl_close(), windows::ctrl_logoff(), windows::ctrl_shutdown()) {
            tokio::select! {
                _ = c.recv() => log::info!("Ctrl-C received"),
                _ = brk.recv() => log::info!("Ctrl-Break received"),
                _ = close.recv() => log::info!("the console window is closing"),
                _ = off.recv() => log::info!("signing out"),
                _ = down.recv() => log::info!("Windows is shutting down"),
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Runs `wait` (the signal in production, any future in a test), then logs that the server is shutting down.
pub async fn wait_then_log(wait: impl std::future::Future<Output = ()>) {
    wait.await;
    log::info!("shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watchdog_waits_longer_only_while_the_recording_buffer_is_written() {
        assert!(!give_up(Duration::from_secs(29), "stopping the engine"));
        assert!(give_up(LIMIT, "stopping the engine"));
        assert!(!give_up(Duration::from_secs(100), FLUSH_STEP));
        assert!(give_up(FLUSH_LIMIT, FLUSH_STEP));
    }

    #[tokio::test]
    async fn the_shutdown_waits_for_its_future_and_then_returns() {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let mut done = Box::pin(wait_then_log(async { let _ = rx.await; }));
        // nothing happens before the signal
        assert!(futures_poll_once(&mut done).await.is_none());
        tx.send(()).unwrap();
        done.await;
    }

    async fn futures_poll_once<F: std::future::Future<Output = ()> + Unpin>(f: &mut F) -> Option<()> {
        futures_util::poll!(f).is_ready().then_some(())
    }
}
