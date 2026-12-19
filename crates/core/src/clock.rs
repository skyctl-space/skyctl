//! The clock the sky is computed with (the Sun's place, the sidereal time).
//!
//! In the program it is the system clock, always. A test that plays a scenario on the simulators can ask for another instant: the engine thread
//! of that test (and the test itself) then read "now" shifted by a fixed offset, and a scenario that depends on the Sun's place (which depends on the
//! date, and on the sidereal time at the longitude) plays at the same sky whatever the time of day it runs. The offset is per thread, so tests that
//! run side by side do not meet each other's clock. It is never set outside tests.

use std::cell::Cell;
use std::time::{Duration, SystemTime};

thread_local! {
    static OFFSET_S: Cell<f64> = const { Cell::new(0.0) };
}

/// Makes this thread read the sky's clock `offset_s` seconds away from the system clock (tests only; 0 puts it back).
pub fn set_thread_offset_s(offset_s: f64) { OFFSET_S.with(|o| o.set(offset_s)); }

/// The offset this thread reads the sky's clock with.
pub fn thread_offset_s() -> f64 { OFFSET_S.with(|o| o.get()) }

/// The system clock, moved by this thread's offset (none outside tests): the instant to compute the sky at.
pub fn sky_now() -> SystemTime {
    let off = thread_offset_s();
    if off == 0.0 { SystemTime::now() } else if off > 0.0 { SystemTime::now() + Duration::from_secs_f64(off) } else { SystemTime::now() - Duration::from_secs_f64(-off) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_moves_the_clock_of_its_thread_only() {
        let real = || SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64();
        let at = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64();
        set_thread_offset_s(-3600.0);
        assert!((at(sky_now()) - (real() - 3600.0)).abs() < 1.0);
        std::thread::spawn(move || assert!((at(sky_now()) - real()).abs() < 1.0)).join().unwrap();
        set_thread_offset_s(7200.0);
        assert!((at(sky_now()) - (real() + 7200.0)).abs() < 1.0);
        set_thread_offset_s(0.0);
        assert!((at(sky_now()) - real()).abs() < 1.0);
    }
}
