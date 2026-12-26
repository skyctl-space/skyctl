//! The guiding side comes first (the owner, 2026-12-17: "instead of lowering the stacker, raise the guider").
//!
//! Two threads decide whether a guiding frame is on time: the engine thread (it measures the frame, runs the tracker and the guider, and
//! sends the pulses) and the camera thread (it reads the frames from the USB camera). Both are raised to `GUIDING_NICE` (-10), the camera
//! thread exactly as high as the engine's, so the camera is never the one that waits. The frame writer, the stacker, the web server and the
//! rest stay where the service put them (the unit's `Nice=-5`, the stacker's `Nice=19`).
//!
//! Raising a thread above the service's level needs a right to: `LimitNICE=30` in `packaging/skyctl.service` (a nice of -10, and no
//! capability at all) or `CAP_SYS_NICE` or root. Without it, or on a system that is not Linux, the thread stays as it is and the reason is
//! logged once and shown in `status.after_burst.guiding_priority`: never an error.

use serde::Serialize;
use std::sync::Mutex;

pub const GUIDING_NICE: i32 = -10;

/// What each raise gave, for the status and the diagnostics.
#[derive(Clone, Serialize, Default, Debug, PartialEq, schemars::JsonSchema)]
pub struct GuidingPriority {
    /// The nice value the engine thread runs at, and the camera thread (the latest one started); `None` before they have started or off Linux.
    pub engine_nice: Option<i32>,
    pub camera_nice: Option<i32>,
    /// Why a raise did not go through (the first reason seen), `None` when all went through.
    pub note: Option<String>,
}

static STATE: Mutex<GuidingPriority> = Mutex::new(GuidingPriority { engine_nice: None, camera_nice: None, note: None });

pub fn current() -> GuidingPriority { STATE.lock().unwrap().clone() }

/// Raises the calling thread to `nice` (never lowers it) and returns the nice value it now has.
pub fn raise_this_thread(nice: i32) -> Result<i32, String> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: gettid, getpriority and setpriority take plain integers.
        unsafe {
            let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
            let was = libc::getpriority(libc::PRIO_PROCESS, tid);
            if was <= nice {
                return Ok(was);
            }
            if libc::setpriority(libc::PRIO_PROCESS, tid, nice) != 0 {
                return Err(format!("nice {nice} refused ({}); the thread stays at {was}", std::io::Error::last_os_error()));
            }
            Ok(libc::getpriority(libc::PRIO_PROCESS, tid))
        }
    }
    // Windows has levels and macOS classes, not nice values: the thread gets the highest of the ordinary ones and reports the value that was asked for
    #[cfg(any(windows, target_os = "macos"))]
    {
        crate::platform::priority::raise_this_thread().map(|()| nice)
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = nice;
        Err("thread priorities are set on Linux only".into())
    }
}

#[derive(Copy, Clone)]
pub enum Which { Engine, Camera }

/// Raises the calling thread (the engine's or the camera's) and records the result. Call it first thing in the thread.
pub fn raise_guiding_thread(which: Which) {
    let r = raise_this_thread(GUIDING_NICE);
    let mut s = STATE.lock().unwrap();
    let name = match which { Which::Engine => "engine", Which::Camera => "camera" };
    match r {
        Ok(n) => match which { Which::Engine => s.engine_nice = Some(n), Which::Camera => s.camera_nice = Some(n) },
        Err(e) => {
            if s.note.is_none() {
                log::warn!("the {name} thread could not be raised for guiding: {e}");
                s.note = Some(format!("{name}: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raising_never_fails_loudly_and_reports_the_value_it_has() {
        // a test thread has no right to go below its level (unless the tests run as root): either way the call answers, and never lowers
        let r = std::thread::spawn(|| raise_this_thread(GUIDING_NICE)).join().unwrap();
        #[cfg(target_os = "linux")]
        match r { Ok(n) => assert!(n <= 0 || n <= GUIDING_NICE), Err(e) => assert!(e.contains("refused")) }
        #[cfg(any(windows, target_os = "macos"))]
        assert_eq!(r, Ok(GUIDING_NICE));
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
        assert!(r.is_err());
    }

    #[test]
    fn a_refused_raise_is_noted_once() {
        let before = current().note.is_some();
        std::thread::spawn(|| raise_guiding_thread(Which::Camera)).join().unwrap();
        std::thread::spawn(|| raise_guiding_thread(Which::Engine)).join().unwrap();
        // whatever happened, a note names the first refusal only, and a success sets the value
        let s = current();
        assert!(s.note.is_some() || before || (s.camera_nice.is_some() && s.engine_nice.is_some()));
    }
}
