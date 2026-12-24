//! The rig and who else is looking (deep sky top bar, slice D6 of `docs/project/deep-sky/visual/build-plan.md`): `status.rig` (the optical setup in use,
//! the camera, the mount) and `status.access.watching` (how many OTHER status sockets are open). Filled on the HTTP side; the engine is not involved.
//!
//! There is no `controller_elsewhere`: the box has no notion of one screen holding the controls (every signed-in caller may control, ADR 0065), so
//! there is nothing true to say.

use crate::status::Status;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, PartialEq, Debug, Default, schemars::JsonSchema)]
pub struct RigStatus {
    /// The name of the optical setup in use (`GET /api/optics/setups`, `active`); null when none is.
    pub setup: Option<String>,
    /// The open main camera's name; null when none is open.
    pub camera: Option<String>,
    /// What the connected mount calls itself; null when none is connected.
    pub mount: Option<String>,
}

/// The active setup's name, read from the settings at most once a second (the status goes out several times a second to every screen).
pub fn setup_name(file: &Path) -> Option<String> {
    static CACHE: Mutex<Option<(PathBuf, Instant, Option<String>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((f, at, name)) = c.as_ref() {
        if f == file && at.elapsed() < Duration::from_secs(1) { return name.clone(); }
    }
    let name = crate::setups::Setups::load(file).active;
    *c = Some((file.to_path_buf(), Instant::now(), name.clone()));
    name
}

pub fn stamp(s: &mut Status, file: &Path) {
    s.rig = Some(RigStatus {
        setup: setup_name(file),
        camera: s.camera.as_ref().map(|c| c.name.clone()),
        mount: s.mount.as_ref().map(|m| m.info.clone()).filter(|i| !i.is_empty()),
    });
}

/// The status sockets that are open.
#[derive(Default)]
pub struct Screens(AtomicUsize);

pub struct ScreenGuard(Arc<Screens>);

impl Screens {
    pub fn connect(self: &Arc<Self>) -> ScreenGuard {
        self.0.fetch_add(1, Ordering::Relaxed);
        ScreenGuard(self.clone())
    }
}

impl ScreenGuard {
    /// How many sockets are open besides this one.
    pub fn others(&self) -> u32 { self.0 .0.load(Ordering::Relaxed).saturating_sub(1) as u32 }
}

impl Drop for ScreenGuard {
    fn drop(&mut self) { self.0 .0.fetch_sub(1, Ordering::Relaxed); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_counts_the_others_and_leaves_when_it_closes() {
        let s = Arc::new(Screens::default());
        let a = s.connect();
        assert_eq!(a.others(), 0);
        let b = s.connect();
        assert_eq!((a.others(), b.others()), (1, 1));
        drop(b);
        assert_eq!(a.others(), 0);
    }

    #[test]
    fn the_rig_names_the_setup_in_use_and_nothing_it_does_not_know() {
        let d = std::env::temp_dir().join(format!("skyctl-rig-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("cfg.json");
        crate::config::set(&f, "optical_setups", serde_json::json!([{"name": "Askar V80", "focal_length_mm": 400.0}])).unwrap();
        crate::config::set(&f, "optical_setup", serde_json::json!("Askar V80")).unwrap();
        let mut s = Status::default();
        stamp(&mut s, &f);
        assert_eq!(s.rig, Some(RigStatus { setup: Some("Askar V80".into()), camera: None, mount: None }));
        let _ = std::fs::remove_dir_all(&d);
    }
}
