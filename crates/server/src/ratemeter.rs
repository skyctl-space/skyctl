//! The camera's frame rate: frames counted over a window of time, never an average of `1 / gap`.
//!
//! The old rate was `0.9 * old + 0.1 / gap`. When a busy machine (a stack running) picks frames up late and then several back to back, the tiny
//! gaps give huge instant rates that pull the average up (issue 429: 55.7 fps shown from a camera on USB 2 that delivers 21 to 25). Counting the
//! frames of a whole window gives the real rate: a stall and the catch-up after it add up to the frames the camera really delivered.

use std::time::Instant;

/// A window is at least this long before it gives a rate (seconds).
const WINDOW_S: f64 = 1.0;

#[derive(Debug, Default)]
pub struct RateMeter {
    start: Option<Instant>,
    /// Frames that arrived after the one that opened the window.
    count: u32,
    value: f64,
}

impl RateMeter {
    /// A frame arrived at `now`. Returns the rate in frames per second (0 until the first window is done, except a first guess from two frames).
    pub fn frame(&mut self, now: Instant) -> f64 {
        let Some(start) = self.start else {
            self.start = Some(now);
            return self.value;
        };
        self.count += 1;
        let elapsed = now.duration_since(start).as_secs_f64();
        if elapsed >= WINDOW_S {
            let window = self.count as f64 / elapsed;
            self.value = if self.value == 0.0 { window } else { 0.5 * self.value + 0.5 * window };
            self.start = Some(now);
            self.count = 0;
        } else if self.value == 0.0 && self.count >= 2 {
            // before the first window is done: what the first frames say, which a window replaces within a second
            self.value = self.count as f64 / elapsed.max(1e-3);
        }
        self.value
    }

    pub fn value(&self) -> f64 {
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn feed(m: &mut RateMeter, t0: Instant, times_ms: &[u64]) -> f64 {
        let mut v = 0.0;
        for t in times_ms {
            v = m.frame(t0 + Duration::from_millis(*t));
        }
        v
    }

    #[test]
    fn a_steady_camera_reads_its_rate() {
        let (mut m, t0) = (RateMeter::default(), Instant::now());
        let times: Vec<u64> = (0..100).map(|i| i * 40).collect(); // 25 fps for 4 s
        let v = feed(&mut m, t0, &times);
        assert!((v - 25.0).abs() < 0.6, "{v}");
    }

    #[test]
    fn frames_picked_up_late_and_then_back_to_back_do_not_raise_the_rate() {
        // 22 fps camera; the machine stalls for 1.5 s every 3 s and the frames queued meanwhile arrive 1 ms apart
        let (mut m, t0) = (RateMeter::default(), Instant::now());
        let mut times = vec![];
        let mut t = 0u64;
        for _ in 0..8 {
            for _ in 0..40 {
                t += 45;
                times.push(t);
            }
            t += 1500; // the stall
            for _ in 0..33 {
                t += 1; // the catch-up: the 33 frames the camera made during the stall
                times.push(t);
            }
        }
        let v = feed(&mut m, t0, &times);
        let truth = times.len() as f64 / (t as f64 / 1000.0);
        assert!(v < truth * 1.35, "shown {v:.1} fps, the real rate is {truth:.1}");
        // the old average of 1 / gap, for the record, reads far higher on the same frames
        let mut old = 0.0f64;
        for w in times.windows(2) {
            let inst = 1.0 / ((w[1] - w[0]) as f64 / 1000.0).max(1e-3);
            old = if old == 0.0 { inst } else { 0.9 * old + 0.1 * inst };
        }
        assert!(old > truth * 1.5, "{old}");
    }

    #[test]
    fn a_slow_exposure_reads_less_than_one_frame_a_second() {
        let (mut m, t0) = (RateMeter::default(), Instant::now());
        let v = feed(&mut m, t0, &[0, 2000, 4000, 6000, 8000]);
        assert!((v - 0.5).abs() < 0.05, "{v}");
    }
}
