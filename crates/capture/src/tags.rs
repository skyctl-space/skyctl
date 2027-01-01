//! Frame tags: what was off while a frame was taken (`focus_suspect`, `unguided`, ...). A night run raises them; the FITS writer reads them when it
//! writes each frame and puts them in the `SKYFLAGS` card (see `docs/reference/frame-tags.md`). Raw data is the product: a doubtful frame is kept
//! and tagged, never dropped.
//!
//! Two kinds: a **level** tag stays on until something switches it off (`focus_suspect` from a failed autofocus to the next good one), and a **once**
//! tag belongs to the frame that is being taken when it is raised (a brief tracking loss): the next frame written carries it, and then it is gone.

use std::collections::BTreeSet;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub struct FrameTags {
    inner: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    level: BTreeSet<String>,
    once: BTreeSet<String>,
}

impl FrameTags {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> { self.inner.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Switches a level tag on or off. True when that changed it.
    pub fn set_level(&self, tag: &str, on: bool) -> bool {
        let mut s = self.lock();
        if on { s.level.insert(tag.to_string()) } else { s.level.remove(tag) }
    }

    /// Puts a tag on the frame being taken (and only that one).
    pub fn raise_once(&self, tag: &str) { self.lock().once.insert(tag.to_string()); }

    /// The tags the next frame written carries, sorted; the once tags are used up.
    pub fn for_next_frame(&self) -> Vec<String> {
        let mut s = self.lock();
        let mut all: BTreeSet<String> = s.level.clone();
        all.append(&mut s.once);
        all.into_iter().collect()
    }

    /// The level tags now (what a status or a test shows); does not use up anything.
    pub fn level(&self) -> Vec<String> { self.lock().level.iter().cloned().collect() }

    /// Forgets everything: a run begins or ends, and a frame taken by hand after it carries nothing.
    pub fn clear(&self) {
        let mut s = self.lock();
        s.level.clear();
        s.once.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_once_tag_goes_to_one_frame_and_a_level_tag_stays_until_switched_off() {
        let t = FrameTags::default();
        assert!(t.set_level("focus_suspect", true));
        assert!(!t.set_level("focus_suspect", true), "already on");
        t.raise_once("tracking_gap");
        assert_eq!(t.for_next_frame(), vec!["focus_suspect", "tracking_gap"]);
        assert_eq!(t.for_next_frame(), vec!["focus_suspect"]);
        assert!(t.set_level("focus_suspect", false));
        assert!(t.for_next_frame().is_empty());
        t.set_level("unguided", true);
        t.raise_once("x");
        t.clear();
        assert!(t.for_next_frame().is_empty());
    }
}
