//! A QHY camera that is plugged in shows on the USB bus as a blank loader (Cypress, vendor 1618) until the app uploads its firmware. The upload used to
//! happen only when somebody asked for a camera search (`GET /api/cameras`) or opened a camera; a camera plugged in while not open sat as a loader for
//! minutes (issue #1300, item 4). This step looks at the bus every couple of seconds (a directory listing, never the library) and, when a loader waits,
//! runs the same upload on a thread of its own, so a recording or the guiding is not held for the 8 s it can take.
//!
//! It never touches an open QHY camera and never overlaps a search: `skyctl_camera::qhy::firmware_on_hotplug` does nothing while a camera is open or while a
//! search or another upload holds the driver's lock (both are checked there, not here).

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// An upload thread is running.
static RUNNING: AtomicBool = AtomicBool::new(false);
/// The last upload thread uploaded something; the engine says so once.
static UPLOADED: AtomicBool = AtomicBool::new(false);
/// How often the bus is looked at.
const EVERY: Duration = Duration::from_secs(2);

impl Engine {
    /// Called from the engine's loop.
    pub(super) fn poll_usb_firmware(&mut self) {
        if UPLOADED.swap(false, Ordering::SeqCst) {
            self.event("qhy_firmware_uploaded", json!({ "after": "hot-plug" }));
            self.notice_key("info", "notice.qhy_firmware_uploaded", &[]);
        }
        if self.hk.usb_fw_checked.is_some_and(|t| t.elapsed() < EVERY) || RUNNING.load(Ordering::SeqCst) {
            return;
        }
        self.hk.usb_fw_checked = Some(self.now());
        #[cfg(feature = "qhy")]
        {
            if !skyctl_camera::qhy::firmware_wanted() {
                return;
            }
            RUNNING.store(true, Ordering::SeqCst);
            let spawned = std::thread::Builder::new().name("qhy-firmware".into()).spawn(|| {
                if skyctl_camera::qhy::firmware_on_hotplug() {
                    UPLOADED.store(true, Ordering::SeqCst);
                }
                RUNNING.store(false, Ordering::SeqCst);
            });
            if spawned.is_err() {
                RUNNING.store(false, Ordering::SeqCst);
            }
        }
    }
}
