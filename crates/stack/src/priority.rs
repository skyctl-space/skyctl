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

pub fn set_yield(percent: u32) { store_yield(&YIELD_PERCENT, percent) }
pub fn yield_percent() -> u32 { YIELD_PERCENT.load(Ordering::Relaxed) }

fn store_yield(at: &AtomicU32, percent: u32) { at.store(percent.min(90), Ordering::Relaxed); }

/// How long to sleep after a work item that took `took`, to give `percent` of the time back (0 when not yielding).
pub fn pause_for(took: Duration, percent: u32) -> Duration {
    if percent == 0 { return Duration::ZERO; }
    let p = f64::from(percent.min(90)) / 100.0;
    took.mul_f64(p / (1.0 - p)).min(MAX_SLEEP)
}

/// Called after each work item of a parallel pass: sleeps if the recorder asked the stacker to yield.
pub fn yield_point(took: Duration) { pause(pause_for(took, yield_percent())) }

fn pause(d: Duration) {
    if !d.is_zero() { std::thread::sleep(d); }
}

/// Paces a worker's loop: `tick()` at the top of each iteration sleeps the share of the time the last iteration took.
pub struct Pacer {
    since: std::time::Instant,
    /// The setting it reads: the process-wide one; a test gives its own, so that no other test can change it under its feet.
    percent: &'static AtomicU32,
}
impl Pacer {
    pub fn new() -> Pacer { Pacer::reading(&YIELD_PERCENT) }
    fn reading(percent: &'static AtomicU32) -> Pacer { Pacer { since: std::time::Instant::now(), percent } }
    /// Returns the sleep it asked for.
    pub fn tick(&mut self) -> Duration {
        let d = pause_for(self.since.elapsed(), self.percent.load(Ordering::Relaxed));
        pause(d);
        self.since = std::time::Instant::now();
        d
    }
}
impl Default for Pacer { fn default() -> Self { Pacer::new() } }

#[cfg(test)]
mod tests {
    use super::*;

    // Neither test touches the process-wide setting: `serve::run` puts it back to 0 when a recorder's connection ends, and the tests of `serve`
    // run beside these in the same process (that is how the pacer test failed: its last two items found the yield off).

    #[test]
    fn a_pacer_slows_the_loop_only_while_a_yield_is_asked_and_by_a_bounded_share() {
        static PERCENT: AtomicU32 = AtomicU32::new(0);
        const WORK: Duration = Duration::from_millis(20);
        let mut p = Pacer::reading(&PERCENT);
        // the pause asked for is checked, not the wall time of the loop, which a busy machine inflates without limit; a sleep is never shorter
        // than asked, so the two lower bounds hold on any load
        std::thread::sleep(WORK);
        assert_eq!(p.tick(), Duration::ZERO, "no yield, no pause");
        store_yield(&PERCENT, 50);
        for _ in 0..3 {
            std::thread::sleep(WORK);
            let t = std::time::Instant::now();
            let asked = p.tick();
            let slept = t.elapsed();
            assert!(asked >= WORK, "every item is paid back: {asked:?}");
            assert!(asked <= MAX_SLEEP, "a yield is a slowdown, not a stall: {asked:?}");
            assert!(slept >= asked, "the pause is really slept: {slept:?} of {asked:?}");
        }
        store_yield(&PERCENT, 0);
        std::thread::sleep(WORK);
        assert_eq!(p.tick(), Duration::ZERO, "lifted again");
    }

    #[test]
    fn a_yield_sleeps_its_share_of_the_work_and_never_more_than_the_cap() {
        assert_eq!(pause_for(Duration::from_millis(100), 0), Duration::ZERO);
        assert_eq!(pause_for(Duration::from_millis(100), 50), Duration::from_millis(100));
        assert_eq!(pause_for(Duration::from_millis(100), 90), MAX_SLEEP);
        assert_eq!(pause_for(Duration::from_secs(10), 50), MAX_SLEEP);
        let percent = AtomicU32::new(0);
        store_yield(&percent, 200);
        assert_eq!(percent.load(Ordering::Relaxed), 90);
    }
}
