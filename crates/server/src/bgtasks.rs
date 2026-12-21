//! The tasks that outlive a request and hold the box's state (and so a handle to the engine): a plan's executor, a night plan's runner, the chain of
//! "Go back to the plan". The engine stops only when every handle is gone, so at shutdown (SIGTERM) these are ended at once, or the service would wait
//! for systemd's stop timeout. The run's journal gets an `interrupted` line first, like a power cut but fast: nothing is sent to a device, and on the
//! next start the recovery reads the run as it reads one that was cut.

use std::sync::Mutex;
use tokio::task::AbortHandle;

/// Keyed by the night's address: a test with its own `Night` ends only its own tasks.
static TASKS: Mutex<Vec<(usize, AbortHandle)>> = Mutex::new(Vec::new());

fn key(night: &crate::night::Night) -> usize {
    night as *const crate::night::Night as usize
}

/// `tokio::spawn`, remembered so that `interrupt_all` can end it.
pub fn spawn<F>(night: &crate::night::Night, fut: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let h = tokio::spawn(fut);
    let mut t = TASKS.lock().unwrap_or_else(|e| e.into_inner());
    t.retain(|(_, a)| !a.is_finished());
    t.push((key(night), h.abort_handle()));
}

/// How many of them are still running.
pub fn live(night: &crate::night::Night) -> usize {
    TASKS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(k, a)| *k == key(night) && !a.is_finished()).count()
}

/// Shutdown: the journal says `interrupted` (when a run is open), then every task is aborted. Returns how many were running.
pub fn interrupt_all(night: &crate::night::Night) -> usize {
    let n = live(night);
    if n > 0 {
        crate::nightrun::note(night, "interrupted", serde_json::json!({"why": "shutdown"}));
    }
    let mut t = TASKS.lock().unwrap_or_else(|e| e.into_inner());
    t.retain(|(k, a)| {
        if *k == key(night) {
            a.abort();
            false
        } else {
            true
        }
    });
    n
}
