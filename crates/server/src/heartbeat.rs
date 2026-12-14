//! The engine's heartbeat (ADR 0052, issue #427): the engine thread stamps the time on every turn of its loop and on every publish, and the HTTP side
//! reads it WITHOUT the engine thread. When the engine sleeps in a device call that never returns, the status keeps its last values and looks fine;
//! the heartbeat is what says it is old.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{Duration, Instant};

/// The engine has not turned for longer than this: the status says so.
pub const STALL_AFTER: Duration = Duration::from_secs(5);

pub struct Heartbeat {
    start: Instant,
    last_ms: AtomicI64,
    /// Whether the stall was already logged (so the log has one line per stall, not one per request).
    logged: AtomicBool,
}

impl Default for Heartbeat {
    fn default() -> Self { Self { start: Instant::now(), last_ms: AtomicI64::new(0), logged: AtomicBool::new(false) } }
}

impl Heartbeat {
    /// Called by the engine thread. Returns how long it had been since the previous beat.
    pub fn beat(&self) -> Duration {
        let now = self.start.elapsed().as_millis() as i64;
        let before = self.last_ms.swap(now, Ordering::Relaxed);
        Duration::from_millis(now.saturating_sub(before).max(0) as u64)
    }

    /// Seconds since the engine last turned, when that is more than `after`; None when it is healthy. Callable from any thread.
    pub fn stalled_s(&self, after: Duration) -> Option<f64> {
        let age = self.age();
        (age > after).then(|| (age.as_secs_f64() * 10.0).round() / 10.0)
    }

    pub fn age(&self) -> Duration {
        let now = self.start.elapsed().as_millis() as i64;
        Duration::from_millis(now.saturating_sub(self.last_ms.load(Ordering::Relaxed)).max(0) as u64)
    }

    /// The HTTP side saw the stall: true the first time only (the caller writes the log line).
    pub fn first_sight(&self) -> bool { !self.logged.swap(true, Ordering::Relaxed) }

    /// The engine turned again after a stall: true when a stall had been logged (the caller writes the recovery line).
    pub fn recovered(&self) -> bool { self.logged.swap(false, Ordering::Relaxed) }

    /// A test hook: pretends the last beat was `ago` ago, which is how a frozen engine looks from outside.
    #[cfg(test)]
    pub fn pretend_last_beat_was(&self, ago: Duration) {
        let now = self.start.elapsed().as_millis() as i64;
        self.last_ms.store(now - ago.as_millis() as i64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_appears_after_the_threshold_and_clears_with_the_next_beat() {
        let h = Heartbeat::default();
        h.beat();
        assert_eq!(h.stalled_s(STALL_AFTER), None);
        h.pretend_last_beat_was(Duration::from_secs(12));
        let s = h.stalled_s(STALL_AFTER).expect("stalled");
        assert!((11.9..13.0).contains(&s), "{s}");
        assert!(h.first_sight());
        assert!(!h.first_sight(), "one log line per stall");
        let gap = h.beat();
        assert!(gap >= Duration::from_secs(11));
        assert_eq!(h.stalled_s(STALL_AFTER), None);
        assert!(h.recovered());
        assert!(!h.recovered());
    }
}
