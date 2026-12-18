//! The stacker gives way to the guider on request.
//!
//! The owner, 2026-12-17: "stacker should have less priority than guiding". The answer is on the guiding side (the engine and camera threads are
//! raised, `skyctl-server::threadprio`); the stacker keeps the service's own settings (`Nice=19`, idle I/O class, a core pinning on a Pi).
//! When, even so, guiding frames are late during a stack, the recorder tells the stacker to yield (`{"t":"yield","percent":N}`, see
//! `skyctl-server::guidecadence`): every work item then sleeps that share of its own time, up to a cap, and the recorder lifts it again by itself.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// The share (percent, 0 to 90) of its own time every work item sleeps, set by the recorder while guiding frames are late.
static YIELD_PERCENT: AtomicU32 = AtomicU32::new(0);
/// The longest one sleep lasts, so that a yield is a slowdown and never a stall.
const MAX_SLEEP: Duration = Duration::from_millis(250);

pub fn set_yield(percent: u32) { YIELD_PERCENT.store(percent.min(90), Ordering::Relaxed); }
pub fn yield_percent() -> u32 { YIELD_PERCENT.load(Ordering::Relaxed) }

/// How long to sleep after a work item that took `took`, to give `percent` of the time back (0 when not yielding).
pub fn pause_for(took: Duration, percent: u32) -> Duration {
    if percent == 0 { return Duration::ZERO; }
    let p = f64::from(percent.min(90)) / 100.0;
    took.mul_f64(p / (1.0 - p)).min(MAX_SLEEP)
}

/// Called after each work item of a parallel pass: sleeps if the recorder asked the stacker to yield.
pub fn yield_point(took: Duration) {
    let d = pause_for(took, yield_percent());
    if !d.is_zero() { std::thread::sleep(d); }
}

/// Paces a worker's loop: `tick()` at the top of each iteration sleeps the share of the time the last iteration took.
pub struct Pacer(std::time::Instant);
impl Pacer {
    pub fn new() -> Pacer { Pacer(std::time::Instant::now()) }
    pub fn tick(&mut self) {
        yield_point(self.0.elapsed());
        self.0 = std::time::Instant::now();
    }
}
impl Default for Pacer { fn default() -> Self { Pacer::new() } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pacer_slows_the_loop_only_while_a_yield_is_asked_and_by_a_bounded_share() {
        // one test owns the global (the others in this file do not set it): work of 20 ms, yield 50 percent: the loop takes about double
        let mut p = Pacer::new();
        set_yield(0);
        let t = std::time::Instant::now();
        for _ in 0..5 { p.tick(); std::thread::sleep(Duration::from_millis(20)); }
        let free = t.elapsed();
        set_yield(50);
        let t = std::time::Instant::now();
        for _ in 0..5 { p.tick(); std::thread::sleep(Duration::from_millis(20)); }
        let yielded = t.elapsed();
        set_yield(0);
        assert!(yielded >= free + Duration::from_millis(60), "{yielded:?} against {free:?}");
        assert!(yielded < free * 4 + Duration::from_millis(300), "a yield is a slowdown, not a stall: {yielded:?}");
    }

    #[test]
    fn a_yield_sleeps_its_share_of_the_work_and_never_more_than_the_cap() {
        assert_eq!(pause_for(Duration::from_millis(100), 0), Duration::ZERO);
        assert_eq!(pause_for(Duration::from_millis(100), 50), Duration::from_millis(100));
        assert_eq!(pause_for(Duration::from_millis(100), 90), MAX_SLEEP);
        assert_eq!(pause_for(Duration::from_secs(10), 50), MAX_SLEEP);
        set_yield(200);
        assert_eq!(yield_percent(), 90);
        set_yield(0);
    }
}
