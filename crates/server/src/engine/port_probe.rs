//! A device on a serial adapter that has no serial number is known by what it answers, not by the port it sat on (issue #1300, item 9).
//!
//! The Gemini EAF and the Gemini flip-flat both use a CH340/CH341 adapter without a serial number, so `/dev/serial/by-id` has one name for the two and
//! the app saves the port by its place on the bus (`/dev/serial/by-path/...usb-0:3.1...`). After the cables were moved the saved port was another
//! device's socket (here the camera's), so the saved focuser could never be opened again. The automatic reconnect of the Gemini focuser and flip-flat
//! now tries the saved port first and, when that is not that kind of device any more, looks at the other ports of the adapter with the driver's own
//! handshake: it reads (`:03#` and `:83#` for the focuser, `>H#`, `>V#`, `>J#` and `>S#` for the flip-flat) and never moves anything, so nothing is sent
//! to a port as a move before it has answered as the right kind. A port another of our devices holds open (or the mount's) is never looked at. The look
//! takes seconds a port (the board restarts when the port opens), so it runs on a thread of its own; the engine adopts the answer. The other ports are
//! searched at most once a minute.

use super::*;
use std::sync::mpsc::Receiver;

/// How often the other ports are searched when the saved one is not the device.
const SEARCH_EVERY: Duration = Duration::from_secs(60);

type FoundFocuser = Result<(String, Box<dyn skyctl_core::Focuser>), String>;
type FoundCover = Result<(String, Box<dyn skyctl_core::FlatCover>), String>;

/// The searches that are running (at most one of each).
#[derive(Default)]
pub(super) struct PortSearches {
    focuser: Option<Receiver<FoundFocuser>>,
    cover: Option<Receiver<FoundCover>>,
    /// When the other ports were last looked at, per kind.
    searched: std::collections::HashMap<&'static str, Instant>,
    /// The warning about adapters that share a name was given in this run.
    shared_told: bool,
}

impl Engine {
    /// The serial ports another device of ours holds (or is remembered on), by the names the engine knows them by.
    fn serial_ports_in_use(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        if let Some(f) = &self.focus.focuser { v.push(f.id.clone()); }
        if let Some(c) = &self.cover.cover { v.push(c.id.clone()); }
        if let Some(r) = &self.rotator.rotator { v.push(r.id.clone()); }
        // the mount's own port, connected or not: a mount on a CH340 is never probed as a focuser
        if let Some((_, Some(dev))) = &self.cam.startup.mount { v.push(dev.clone()); }
        v
    }

    /// One notice per run when two serial adapters share one name: a device is then told from the other by what it answers.
    pub(super) fn warn_shared_adapters(&mut self) {
        if self.hk.port_searches.shared_told || !skyctl_focuser::gemini::adapters_share_a_name() {
            return;
        }
        self.hk.port_searches.shared_told = true;
        self.event("serial_adapters_share_a_name", json!({}));
        self.notice_key("warning", "notice.serial_adapters_share_a_name", &[]);
    }

    /// The automatic reconnect of the Gemini focuser: the saved port first, then (at most once a minute) the other ports of the adapter, on a thread of
    /// its own. Called every few seconds while the focuser is not open; true when it was opened this time.
    pub(super) fn reconnect_gemini_focuser(&mut self, saved: &str) -> bool {
        if let Some(rx) = &self.hk.port_searches.focuser {
            match rx.try_recv() {
                Ok(found) => {
                    self.hk.port_searches.focuser = None;
                    return self.adopt_found_focuser(saved, found);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.hk.port_searches.focuser = None,
            }
        }
        let search = self.search_due("focuser");
        if search { self.warn_shared_adapters(); }
        let (skip, saved) = (self.serial_ports_in_use(), saved.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("focuser-port".into()).spawn(move || {
            use skyctl_core::FocuserDriver;
            let d = skyctl_focuser::gemini::GeminiDriver;
            let found: FoundFocuser = match d.open(&saved) {
                Ok(dev) => Ok((saved.clone(), dev)),
                Err(first) if search => {
                    let candidates: Vec<String> = d.enumerate().map(|l| l.into_iter().map(|i| i.id).collect()).unwrap_or_default();
                    skyctl_core::serial::probe_others(&saved, &candidates, &skip, |p| d.open(p).map_err(|e| e.to_string())).ok_or_else(|| first.to_string())
                }
                Err(first) => Err(first.to_string()),
            };
            let _ = tx.send(found);
        });
        if spawned.is_ok() { self.hk.port_searches.focuser = Some(rx); }
        false
    }

    fn adopt_found_focuser(&mut self, saved: &str, found: FoundFocuser) -> bool {
        let Ok((port, dev)) = found else { return false };
        if self.focus.focuser.is_some() { return false } // opened by hand meanwhile: the device found is closed again
        if self.adopt_focuser("gemini", &port, dev).is_err() { return false }
        if !skyctl_core::serial::same_port(&port, saved) {
            self.cam.startup.focuser = Some(("gemini".into(), port.clone()));
            self.save_startup();
            self.event("focuser_found_on_another_port", json!({ "saved": saved, "now": port }));
            let name = self.focus.focuser.as_ref().map(|f| f.dev.name()).unwrap_or_default();
            self.notice_key("info", "notice.focuser_found_on_another_port", &[("name", name)]);
        }
        true
    }

    /// The same for the Gemini flip-flat.
    pub(super) fn reconnect_gemini_cover(&mut self, saved: &str) -> bool {
        if let Some(rx) = &self.hk.port_searches.cover {
            match rx.try_recv() {
                Ok(found) => {
                    self.hk.port_searches.cover = None;
                    return self.adopt_found_cover(saved, found);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.hk.port_searches.cover = None,
            }
        }
        let search = self.search_due("cover");
        if search { self.warn_shared_adapters(); }
        let (skip, saved) = (self.serial_ports_in_use(), saved.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("cover-port".into()).spawn(move || {
            use skyctl_core::FlatCoverDriver;
            let d = skyctl_cover::gemini::GeminiCoverDriver;
            let found: FoundCover = match d.open(&saved) {
                Ok(dev) => Ok((saved.clone(), dev)),
                Err(first) if search => {
                    let candidates: Vec<String> = d.enumerate().map(|l| l.into_iter().map(|i| i.id).collect()).unwrap_or_default();
                    skyctl_core::serial::probe_others(&saved, &candidates, &skip, |p| d.open(p).map_err(|e| e.to_string())).ok_or_else(|| first.to_string())
                }
                Err(first) => Err(first.to_string()),
            };
            let _ = tx.send(found);
        });
        if spawned.is_ok() { self.hk.port_searches.cover = Some(rx); }
        false
    }

    fn adopt_found_cover(&mut self, saved: &str, found: FoundCover) -> bool {
        let Ok((port, dev)) = found else { return false };
        if self.cover.cover.is_some() { return false }
        if self.adopt_cover("gemini", &port, dev).is_err() { return false }
        if !skyctl_core::serial::same_port(&port, saved) {
            self.cam.startup.flat_cover = Some(("gemini".into(), port.clone()));
            self.save_startup();
            self.event("flat_cover_found_on_another_port", json!({ "saved": saved, "now": port }));
            let name = self.cover.cover.as_ref().map(|c| c.dev.name()).unwrap_or_default();
            self.notice_key("info", "notice.flat_cover_found_on_another_port", &[("name", name)]);
        }
        true
    }

    /// Whether the other ports may be searched now (once a minute per kind); says yes at most once per period.
    fn search_due(&mut self, kind: &'static str) -> bool {
        let now = self.now();
        let due = self.hk.port_searches.searched.get(kind).is_none_or(|t| t.elapsed() >= SEARCH_EVERY);
        if due { self.hk.port_searches.searched.insert(kind, now); }
        due
    }
}
