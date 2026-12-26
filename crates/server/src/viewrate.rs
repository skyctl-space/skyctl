//! The frame rate each open live view actually gets (the "screen fps" of the stats on the picture): the frames handed to that view's connection,
//! over the last few seconds. A view names itself with `?view=` on the stream; the rate goes with the connection.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(3);
/// More open views than a box ever has: past it a new one is not counted, so a caller cannot grow the table.
const MAX_VIEWS: usize = 64;

#[derive(Default)]
struct View {
    since: Option<Instant>,
    frames: VecDeque<Instant>,
}

impl View {
    fn push(&mut self, now: Instant) {
        self.since.get_or_insert(now);
        self.frames.push_back(now);
        self.trim(now);
    }
    fn trim(&mut self, now: Instant) {
        while self.frames.front().is_some_and(|t| now.duration_since(*t) > WINDOW) {
            self.frames.pop_front();
        }
    }
    fn rate(&mut self, now: Instant) -> Option<f64> {
        self.trim(now);
        // the first second says nothing yet; a view just opened is divided by its age, not by a whole window
        let age = now.duration_since(self.since?).min(WINDOW);
        (age >= Duration::from_secs(1)).then(|| self.frames.len() as f64 / age.as_secs_f64())
    }
}

fn views() -> std::sync::MutexGuard<'static, HashMap<String, View>> {
    static VIEWS: OnceLock<Mutex<HashMap<String, View>>> = OnceLock::new();
    VIEWS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Counts the frames of one view until it is dropped (the connection closed).
pub struct Counted(Option<String>);

impl Counted {
    /// `id` is the page's own random name for its view: letters, digits and `-`, up to 40.
    pub fn open(id: Option<&str>) -> Counted {
        let id = id.filter(|i| !i.is_empty() && i.len() <= 40 && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let mut v = views();
        Counted(id.filter(|_| v.len() < MAX_VIEWS).map(|i| {
            v.insert(i.to_string(), View::default());
            i.to_string()
        }))
    }
    pub fn frame(&self) {
        if let Some(v) = self.0.as_ref().and_then(|i| views().get_mut(i).map(|v| v.push(Instant::now()))) {
            v
        }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        if let Some(i) = &self.0 {
            views().remove(i);
        }
    }
}

/// Frames per second that view is getting, or `None` when it is not open or was just opened.
pub fn rate(id: &str) -> Option<f64> {
    views().get_mut(id).and_then(|v| v.rate(Instant::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_is_counted_over_its_window_and_forgotten_when_it_closes() {
        let t0 = Instant::now();
        let mut v = View::default();
        for i in 0..=100 {
            v.push(t0 + Duration::from_millis(i * 100));
        }
        let r = v.rate(t0 + Duration::from_secs(10)).unwrap();
        assert!((r - 10.0).abs() < 0.5, "{r}");
        assert_eq!(View::default().rate(t0), None);
        let c = Counted::open(Some("abc-1"));
        c.frame();
        assert!(views().contains_key("abc-1"));
        drop(c);
        assert!(!views().contains_key("abc-1"));
        assert!(Counted::open(Some("no spaces")).0.is_none());
    }
}
