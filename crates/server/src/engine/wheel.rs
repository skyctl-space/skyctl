//! The filter wheel in the engine: open, turn to a slot, name the filters, and keep the screen told where it is. Like the focuser, a wheel
//! that stops answering is dropped with a notice and the remembered one is tried again every few seconds. The wheel never turns while a
//! recording runs (a frame half through a filter change is spoiled), and no frame of a recording, a still picture or a focus score is one
//! exposed while the wheel moved (`wheel_spoils`). Filter names and the slot count the owner chose are saved in the
//! settings file under `filter_wheel`, PER WHEEL (ADR 0044): a map from the wheel's identity (its serial number) to its names and slots, so two
//! wheels do not share names and one keeps them when it is unplugged or moved to another port.

use super::*;

pub(super) struct OpenWheel {
    pub driver: String,
    pub id: String,
    /// The key its settings are saved under (`wheel_key`).
    pub key: String,
    pub dev: Box<dyn skyctl_core::FilterWheel>,
    /// The slot it was last sent to, until it is there.
    pub target: Option<u32>,
    /// Where it is (`None` while it turns).
    pub position: Option<u32>,
    /// When it started turning, until it is somewhere.
    pub since: Option<Instant>,
    /// It has been turning for longer than the wheel's own limit (`FilterWheel::move_limit`, 15 s unless the wheel says more): it may never say it arrived.
    pub stuck: bool,
}

/// A turn longer than this is taken as a wheel that will not say it arrived. A ToupTek EFW turns a slot in about 1.2 s and never more than
/// seven slots (8.5 s); once, on 2026-12-10, one read "turning" for over a minute after a one-slot move and needed a reconnection, as its owner
/// had seen under NINA and INDI.
#[cfg(test)]
pub(super) const WHEEL_MOVE_LIMIT: Duration = Duration::from_secs(15);

/// A recording that needs a wheel that is not connected waits this long for it to come back before it stops.
pub(super) const WHEEL_WAIT: Duration = Duration::from_secs(120);

/// From this exposure on, the one in progress is started again when the wheel arrives.
const RESTART_EXPOSURE_US: f64 = 500_000.0;

pub(super) fn stuck_message(wheel: &str, limit: Duration) -> String {
    format!("the filter wheel ({wheel}) did not arrive at the filter: it has not said it arrived after {} s. Disconnect it and connect it again, then start again", limit.as_secs())
}

/// Whether a wheel still turning should now be reported stuck (once).
pub(super) fn turn_overdue(since: Option<Instant>, stuck: bool, now: Instant, limit: Duration) -> bool {
    !stuck && since.is_some_and(|t| now.duration_since(t) >= limit)
}

/// What the owner chose for the wheel, saved under `filter_wheel`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct WheelSettings {
    /// Filter names by slot (from 0); a missing or empty one is shown as "Slot N".
    pub names: Vec<String>,
    /// The slot count the owner chose, for wheels that cannot tell (a ToupTek EFW without the memory).
    pub slots: Option<u32>,
}

/// What is saved under `filter_wheel`: the settings of every wheel the owner has used, by key, and (only until the first wheel is opened after
/// an upgrade) the single set of the old layout.
#[derive(Debug, Default, PartialEq)]
pub(super) struct WheelStore {
    pub wheels: std::collections::BTreeMap<String, WheelSettings>,
    /// The old layout (`{ "names": [...], "slots": n }`, one set for the whole app): given to the first wheel opened, then gone.
    pub legacy: Option<WheelSettings>,
}

impl WheelStore {
    /// Reads either layout. The old one is recognised by `names` or `slots` at the top (a key is an identity such as `efw-12ab...`, never
    /// one of those words). Anything unreadable is ignored: the owner then names the filters again rather than the app failing.
    pub fn parse(v: Option<&serde_json::Value>) -> WheelStore {
        let Some(obj) = v.and_then(|v| v.as_object()) else { return WheelStore::default() };
        if obj.contains_key("names") || obj.contains_key("slots") {
            return WheelStore { wheels: Default::default(), legacy: serde_json::from_value(serde_json::Value::Object(obj.clone())).ok() };
        }
        let wheels = obj.iter().filter_map(|(k, v)| serde_json::from_value(v.clone()).ok().map(|s| (k.clone(), s))).collect();
        WheelStore { wheels, legacy: None }
    }

    pub fn read(storage: &crate::storage::Storage) -> WheelStore {
        WheelStore::parse(crate::config::read(storage.config_file()).get("filter_wheel"))
    }

    /// The settings of the wheel `key`. A wheel not seen before takes over the old layout's set if there still is one (the names typed before
    /// wheels were told apart go to the first wheel opened after the upgrade); the second return value says so, and the caller saves.
    pub fn take_for(&mut self, key: &str) -> (WheelSettings, bool) {
        if let Some(s) = self.wheels.get(key) { return (s.clone(), false); }
        match self.legacy.take() {
            Some(l) => {
                self.wheels.insert(key.to_string(), l.clone());
                (l, true)
            }
            None => (WheelSettings::default(), false),
        }
    }

    pub fn save(&self, storage: &crate::storage::Storage) -> Result<(), String> {
        // the old layout is written only while it has not been given to a wheel yet
        let v = match (&self.legacy, self.wheels.is_empty()) {
            (Some(l), true) => serde_json::to_value(l),
            _ => serde_json::to_value(&self.wheels),
        };
        crate::config::set(storage.config_file(), "filter_wheel", v.unwrap_or_default())
    }
}

/// Opens a wheel of `driver` and returns it with the id it was opened by. The ids a driver gives are the SDK's own and are NOT stable: a ZWO
/// EFW that was unplugged and plugged in again was 0 before and 1 after, and `efw/0` is then "not found". So:
/// * with an identity `want` (the serial number of the wheel that was open): the remembered id is tried first, then every other wheel the
///   driver lists, and the one whose identity is `want` is kept (a wheel with another identity is closed again). Nothing matches: an error.
/// * without one (a wheel with no readable serial, which some real EFWs have): the remembered id if it opens, else the only wheel the driver
///   lists (several: an error, the owner connects the one they mean).
pub(super) fn find_wheel(
    drivers: &[Box<dyn skyctl_core::FilterWheelDriver>],
    driver: &str,
    id: &str,
    want: Option<&str>,
) -> Result<(String, Box<dyn skyctl_core::FilterWheel>), String> {
    let d = drivers.iter().find(|d| d.name() == driver).ok_or_else(|| format!("no filter wheel driver {driver}"))?;
    let listed: Vec<String> = d.enumerate().map(|l| l.into_iter().map(|i| i.id).collect()).unwrap_or_default();
    let mut tries = vec![id.to_string()];
    match want {
        Some(_) => tries.extend(listed.iter().filter(|l| *l != id).cloned()),
        None if !listed.contains(&id.to_string()) && listed.len() == 1 => tries.push(listed[0].clone()),
        None => {}
    }
    let mut first_err = None;
    for t in tries {
        match d.open(&t) {
            Ok(dev) => match want {
                None => return Ok((t, dev)),
                Some(w) if dev.identity().as_deref() == Some(w) => return Ok((t, dev)),
                Some(_) => {} // another wheel: dropped (closed)
            },
            Err(e) => { first_err.get_or_insert(e.to_string()); }
        }
    }
    Err(match (first_err, want) {
        (Some(e), None) => e,
        (_, Some(w)) => format!("the filter wheel {w} is not connected"),
        (None, None) => format!("no filter wheel {id}"),
    })
}

/// The key a wheel's settings are saved under: its identity (the maker's serial number, the same on every port) when it has one, otherwise
/// `driver/name` (the id is left out on purpose: the SDK renumbers a wheel when it is plugged in again). Two wheels of one model that both
/// have no serial therefore share their names; a real EFW may have none (its USB descriptor can carry serial 0).
pub(super) fn wheel_key(driver: &str, name: &str, identity: Option<&str>) -> String {
    match identity.map(str::trim).filter(|i| !i.is_empty()) {
        Some(i) => i.to_string(),
        None => format!("{driver}/{name}"),
    }
}

/// The name the screen shows for a slot (from 0).
pub(super) fn filter_name(names: &[String], slot: u32) -> String {
    names.get(slot as usize).map(|n| n.trim()).filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| format!("Slot {}", slot + 1))
}

impl Engine {
    pub(super) fn cmd_list_filter_wheels(&mut self) -> Reply {
        let mut list = vec![];
        for d in &self.wheel.drivers {
            match d.enumerate() {
                Ok(w) => list.extend(w),
                Err(e) => log::debug!("filter wheel driver {}: {e}", d.name()),
            }
        }
        Ok(json!(list))
    }

    pub(super) fn cmd_open_filter_wheel(&mut self, driver: String, id: String) -> Reply {
        // the screen's "Reconnect" asks for the id the wheel had: after a re-plug the SDK has given it another one, so the wheel that was open
        // is looked for by its identity
        let want = self.wheel.wheel.as_ref().filter(|w| w.driver == driver && w.id == id).and_then(|w| w.dev.identity());
        self.close_wheel();
        self.forget_device_lost("wheel");
        self.open_wheel_matching(&driver, &id, want.as_deref())?;
        self.remember_wheel();
        Ok(json!({}))
    }

    /// Remembers the open wheel for the next start and for a reconnection (the simulator is not remembered).
    fn remember_wheel(&mut self) {
        let Some(w) = self.wheel.wheel.as_ref() else { return };
        if w.driver == "simulator" { return; }
        let now = (Some((w.driver.clone(), w.id.clone())), w.dev.identity());
        if (self.cam.startup.filter_wheel.clone(), self.cam.startup.filter_wheel_identity.clone()) != now {
            self.cam.startup.filter_wheel = now.0;
            self.cam.startup.filter_wheel_identity = now.1;
            self.save_startup();
        }
    }

    pub(super) fn cmd_close_filter_wheel(&mut self) -> Reply {
        self.close_wheel();
        self.cam.startup.filter_wheel = None; // closing on purpose: do not reopen it by itself
        self.cam.startup.filter_wheel_identity = None;
        self.save_startup();
        Ok(json!({}))
    }

    /// Turns the wheel to `slot` (from 0), or to the slot whose filter is called `name` (case is ignored).
    pub(super) fn cmd_filter_wheel_select(&mut self, slot: Option<u32>, name: Option<String>) -> Reply {
        self.require_no_recording("the filter wheel does not turn")?;
        let names = self.wheel.settings.names.clone();
        let w = self.wheel.wheel.as_mut().ok_or("no filter wheel open")?;
        let slot = match (slot, name) {
            (Some(s), _) => s,
            (None, Some(n)) => (0..w.dev.slots())
                .find(|s| filter_name(&names, *s).eq_ignore_ascii_case(n.trim()))
                .ok_or_else(|| format!("no filter called {n} in the wheel"))?,
            (None, None) => return Err(crate::msg::keyed("error.say_which_slot_slot_or_which", &[])),
        };
        self.turn_wheel(slot)?;
        Ok(json!({}))
    }

    /// The wheel is moving (or has not yet said where it is). A stuck wheel is not counted: it may never say it arrived, and it has raised its own error.
    pub(super) fn wheel_turning(&self) -> bool {
        self.wheel.wheel.as_ref().is_some_and(|w| !w.stuck && (w.position.is_none() || w.target.is_some()))
    }

    /// Notices that a turn has ended: what was exposed, or is being exposed, up to now saw the wheel move.
    fn note_wheel_settle(&mut self) {
        let turning = self.wheel_turning();
        if std::mem::replace(&mut self.wheel.was_turning, turning) && !turning && self.wheel.wheel.as_ref().is_some_and(|w| !w.stuck) {
            self.wheel.settled_at = Some(Instant::now());
            // frames a video stream already holds may be handed over late, so the first two after a turn are dropped too
            self.wheel.settle_frames = 2;
            // an exposure in progress began during the turn: a long one is started again at once rather than waited for and thrown away
            if self.cam.expose_pending || (!self.cam.manual_exposure && self.exposure() >= RESTART_EXPOSURE_US) {
                self.cam.camera.halt_stream();
                self.cam.frame_wait = self.now();
            }
        }
    }

    /// Whether this frame of the main camera saw the wheel move: it arrived while the wheel turns, or its exposure began before the wheel was
    /// read as arrived. `triggered` is a single exposure (no frames queued behind it). Called once for every frame.
    pub(super) fn wheel_spoils(&mut self, frame: &Frame, triggered: bool) -> bool {
        self.note_wheel_settle();
        if self.wheel_turning() { return true; }
        let Some(settled) = self.wheel.settled_at else { return false };
        if !triggered && self.wheel.settle_frames > 0 {
            self.wheel.settle_frames -= 1;
            return true;
        }
        let exposure_us = frame.meta.map_or(0.0, |m| m.exposure_us).max(self.exposure());
        frame.t_mono.checked_sub(Duration::from_secs_f64(exposure_us.max(0.0) / 1e6)).is_some_and(|began| began < settled)
    }

    /// Starts the turn to `slot` (from 0) and returns at once; `poll_wheel` says when it is there.
    pub(super) fn turn_wheel(&mut self, slot: u32) -> Result<(), String> {
        let names = self.wheel.settings.names.clone();
        let w = self.wheel.wheel.as_mut().ok_or("no filter wheel open")?;
        w.dev.move_to(slot).map_err(s)?;
        let from = w.position;
        w.target = Some(slot);
        w.position = None;
        w.since = Some(Instant::now());
        w.stuck = false;
        self.event("filter_wheel_move", json!({ "from": from, "to": slot, "filter": filter_name(&names, slot) }));
        self.wheel.last_poll = self.now() - Duration::from_secs(10);
        self.note_wheel_settle();
        self.refresh_wheel_status();
        Ok(())
    }

    /// The slot (from 0) whose filter is called `name`, case and edge spaces aside.
    pub(super) fn slot_of(&self, name: &str) -> Option<u32> {
        let w = self.wheel.wheel.as_ref()?;
        (0..w.dev.slots()).find(|s| filter_name(&self.wheel.settings.names, *s).eq_ignore_ascii_case(name.trim()))
    }

    /// A filter as the wheel names it (the case the owner typed it in), or the text trimmed when the wheel is not open or has no such filter.
    pub(super) fn canonical_filter(&self, name: &str) -> String {
        match self.slot_of(name) {
            Some(s) => filter_name(&self.wheel.settings.names, s),
            None => name.trim().to_string(),
        }
    }

    /// Refuses to start a recording whose filters cannot be had: a wheel that is not open (unless `resuming`: after a restart the wheel is
    /// found again by itself a few seconds later and the recording waits for it), a filter the wheel does not have, a wheel that is stuck.
    pub(super) fn check_filters(&self, wanted: &[Option<&str>], resuming: bool) -> Result<(), String> {
        let wanted: Vec<&str> = wanted.iter().flatten().copied().filter(|f| !f.trim().is_empty()).collect();
        if wanted.is_empty() { return Ok(()); }
        let Some(w) = self.wheel.wheel.as_ref() else {
            if resuming { return Ok(()); }
            return Err(format!("the filter {} was chosen but no filter wheel is connected: connect it (More, Filter wheel) or choose no filter", wanted[0]));
        };
        if w.stuck {
            return Err(stuck_message(&w.dev.name(), w.dev.move_limit()));
        }
        for f in wanted {
            if self.slot_of(f).is_none() {
                let have: Vec<String> = (0..w.dev.slots()).map(|i| filter_name(&self.wheel.settings.names, i)).collect();
                return Err(format!("no filter called {f} in the wheel (it has {})", have.join(", ")));
            }
        }
        Ok(())
    }

    /// Gets the wheel to the filter `name` for the next burst of a recording. `Ok(true)`: it is there and has been read back (`position()`);
    /// `Ok(false)`: it is turning (or not connected yet: it is waited for up to [`WHEEL_WAIT`], `waiting` keeps since when); `Err`: the recording
    /// cannot go on (a wheel that does not arrive, one that is gone for good, a filter it does not have). Called for every frame while it turns.
    pub(super) fn wheel_for_recording(&mut self, name: &str, waiting: &mut Option<Instant>) -> Result<bool, String> {
        if self.wheel.wheel.is_none() {
            let since = *waiting.get_or_insert_with(Instant::now);
            if since.elapsed() >= WHEEL_WAIT {
                return Err(crate::msg::keyed("error.the_filter_wheel_is_not_connected", &[("name", name.to_string()), ("wheel_wait", WHEEL_WAIT.as_secs().to_string())]));
            }
            self.poll_wheel(); // tries to reopen the remembered wheel
            return Ok(false);
        }
        *waiting = None;
        let slot = self.slot_of(name).ok_or_else(|| format!("no filter called {name} in the wheel"))?;
        let w = self.wheel.wheel.as_mut().unwrap();
        if w.stuck {
            return Err(stuck_message(&w.dev.name(), w.dev.move_limit()));
        }
        if w.target.is_none() {
            // it says it is somewhere: read it back before the first frame, a wheel moved by hand or reset is not where it was left
            match w.dev.position().map_err(s)? {
                Some(p) if p == slot => {
                    w.position = Some(p);
                    self.note_wheel_settle();
                    return Ok(true);
                }
                p => w.position = p,
            }
        }
        if w.target != Some(slot) {
            self.turn_wheel(slot)?;
        }
        self.poll_wheel();
        Ok(false)
    }

    /// Saves the filter names and, for a wheel that takes it, the slot count.
    pub(super) fn cmd_filter_wheel_settings(&mut self, names: Option<Vec<String>>, slots: Option<u32>) -> Reply {
        if names.is_none() && slots.is_none() { return Ok(json!({})); }
        let key = self.wheel.wheel.as_ref().ok_or("no filter wheel open")?.key.clone();
        if let Some(n) = slots {
            let w = self.wheel.wheel.as_mut().ok_or("no filter wheel open")?;
            if !w.dev.slot_choices().contains(&n) {
                return Err(crate::msg::keyed("error.this_wheel_cannot_be_set_to", &[("n", n.to_string())]));
            }
            w.dev.set_slots(n).map_err(s)?;
            self.wheel.settings.slots = Some(n);
        }
        if let Some(mut n) = names {
            n.truncate(16);
            for x in n.iter_mut() {
                *x = x.trim().chars().take(24).collect();
            }
            self.wheel.settings.names = n;
        }
        // saved under this wheel's key, the others stay as they are
        let mut store = WheelStore::read(&self.storage);
        store.legacy = None; // it was given to the first wheel when that one opened
        store.wheels.insert(key, self.wheel.settings.clone());
        store.save(&self.storage)?;
        self.refresh_wheel_status();
        Ok(json!({}))
    }

    pub(super) fn open_wheel(&mut self, driver: &str, id: &str) -> Result<(), String> {
        self.open_wheel_matching(driver, id, None)
    }

    /// Opens the wheel `id` of `driver`, or, when the SDK has given it another id since (after it was plugged in again), the wheel with the
    /// identity `want` (see `find_wheel`).
    pub(super) fn open_wheel_matching(&mut self, driver: &str, id: &str, want: Option<&str>) -> Result<(), String> {
        let (found_id, mut dev) = find_wheel(&self.wheel.drivers, driver, id, want)?;
        let id = found_id.as_str();
        let key = wheel_key(driver, &dev.name(), dev.identity().as_deref());
        let mut store = WheelStore::read(&self.storage);
        let (settings, migrated) = store.take_for(&key);
        if migrated {
            // the names typed before wheels were told apart now belong to this wheel (ADR 0044)
            log::info!("filter wheel {key}: takes over the filter names saved before wheels were told apart");
            if let Err(e) = store.save(&self.storage) { log::warn!("filter wheel settings: {e}"); }
        }
        if let Some(n) = settings.slots {
            if dev.slot_choices().contains(&n) && n != dev.slots() {
                dev.set_slots(n).map_err(s)?;
            }
        }
        let position = dev.position().map_err(s)?;
        log::info!("filter wheel {driver}/{id} open: {} ({} slots) at {:?}, settings key {key}", dev.name(), dev.slots(), position);
        self.event("filter_wheel_open", json!({ "driver": driver, "id": id, "name": dev.name(), "slots": dev.slots(), "position": position, "identity": dev.identity() }));
        self.wheel.settings = settings;
        let since = position.is_none().then(Instant::now); // a reset on connecting turns it too
        self.wheel.wheel = Some(OpenWheel { driver: driver.into(), id: id.into(), key, dev, target: None, position, since, stuck: false });
        self.note_wheel_settle();
        self.refresh_wheel_status();
        Ok(())
    }

    pub(super) fn close_wheel(&mut self) {
        self.wheel.wheel = None;
        self.wheel.was_turning = false;
        self.wheel.settled_at = None;
        self.wheel.settings = WheelSettings::default(); // the next wheel loads its own
        self.out.status.filter_wheel = None;
    }

    pub(super) fn refresh_wheel_status(&mut self) {
        let names = &self.wheel.settings.names;
        self.out.status.filter_wheel = self.wheel.wheel.as_ref().map(|w| {
            let slots = w.dev.slots();
            crate::status::FilterWheelStatus {
                driver: w.driver.clone(),
                id: w.id.clone(),
                name: w.dev.name(),
                identity: w.dev.identity(),
                slots,
                slot_choices: w.dev.slot_choices(),
                position: w.position,
                target: w.target,
                moving: w.position.is_none(),
                stuck: w.stuck,
                filters: (0..slots).map(|i| filter_name(names, i)).collect(),
                filter: w.position.map(|p| filter_name(names, p)),
            }
        });
    }

    /// The filter in the light path now, for the recordings' metadata (`None`: no wheel, or it is turning).
    pub(super) fn current_filter(&self) -> Option<String> {
        let w = self.wheel.wheel.as_ref()?;
        w.position.map(|p| filter_name(&self.wheel.settings.names, p))
    }

    /// Reads the wheel (four times a second while it turns, every three seconds otherwise) and publishes what changed.
    pub(super) fn poll_wheel(&mut self) {
        let Some(w) = self.wheel.wheel.as_mut() else {
            if self.cam.startup.enabled && self.wheel.last_try.elapsed() >= Duration::from_secs(5) {
                self.wheel.last_try = self.now();
                if let Some((driver, id)) = self.cam.startup.filter_wheel.clone() {
                    let want = self.cam.startup.filter_wheel_identity.clone();
                    if self.open_wheel_matching(&driver, &id, want.as_deref()).is_ok() {
                        self.remember_wheel(); // it may have another id now
                        let name = self.wheel.wheel.as_ref().map(|w| w.dev.name()).unwrap_or_default();
                        self.say_device_back("wheel", name);
                        self.publish();
                    }
                }
            }
            return;
        };
        let every = if w.position.is_none() || w.target.is_some() { Duration::from_millis(250) } else { Duration::from_secs(3) };
        if self.wheel.last_poll.elapsed() < every { return; }
        self.wheel.last_poll = Instant::now();
        match w.dev.position() {
            Ok(p) => {
                let mut changed = p != w.position;
                if p.is_some() && (w.target.is_none() || w.target == p) {
                    w.target = None; // it is there
                }
                w.position = p;
                let mut overdue = None;
                if p.is_some() {
                    w.since = None;
                    if w.stuck { w.stuck = false; changed = true; }
                } else if w.since.is_none() {
                    w.since = Some(Instant::now()); // turning without being asked (a reset)
                } else if turn_overdue(w.since, w.stuck, Instant::now(), w.dev.move_limit()) {
                    w.stuck = true;
                    changed = true;
                    overdue = Some((w.dev.name(), w.target, w.dev.move_limit()));
                }
                if let Some((name, target, limit)) = overdue {
                    log::warn!("filter wheel {name}: still turning after {} s", limit.as_secs());
                    self.event("filter_wheel_stuck", json!({ "target": target, "after_s": limit.as_secs() }));
                    self.notice_key("error", "notice.the_filter_wheel_has_not_said", &[("name", name.to_string()), ("wheel_move_limit", limit.as_secs().to_string())]);
                }
                if changed {
                    if let Some(at) = p { self.event("filter_wheel_at", json!({ "slot": at, "filter": filter_name(&self.wheel.settings.names, at) })); }
                    self.refresh_wheel_status();
                    self.publish();
                }
                self.note_wheel_settle();
            }
            Err(e) => {
                let name = w.dev.name();
                self.close_wheel();
                self.note_device_lost("wheel");
                self.notice_key("error", "notice.the_filter_wheel_stopped_answering_it", &[("name", name.to_string()), ("e", e.to_string())]);
                self.publish();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{filter_name, turn_overdue, wheel_key, WheelSettings, WheelStore, WHEEL_MOVE_LIMIT};
    use serde_json::json;
    use std::time::{Duration, Instant};

    /// A driver whose wheels are (id, name, identity) and can be re-numbered, as the ZWO library does after a re-plug.
    struct FakeDriver(std::sync::Arc<std::sync::Mutex<Vec<(&'static str, &'static str, Option<&'static str>)>>>);
    struct FakeWheel(&'static str, Option<&'static str>);
    impl skyctl_core::FilterWheel for FakeWheel {
        fn name(&self) -> String { self.0.into() }
        fn identity(&self) -> Option<String> { self.1.map(String::from) }
        fn slots(&self) -> u32 { 5 }
        fn position(&mut self) -> skyctl_core::Result<Option<u32>> { Ok(Some(0)) }
        fn move_to(&mut self, _: u32) -> skyctl_core::Result<()> { Ok(()) }
    }
    impl skyctl_core::FilterWheelDriver for FakeDriver {
        fn name(&self) -> &'static str { "efw" }
        fn enumerate(&self) -> skyctl_core::Result<Vec<skyctl_core::FilterWheelInfo>> {
            Ok(self.0.lock().unwrap().iter().map(|w| skyctl_core::FilterWheelInfo { driver: "efw".into(), id: w.0.into(), name: w.1.into() }).collect())
        }
        fn open(&self, id: &str) -> skyctl_core::Result<Box<dyn skyctl_core::FilterWheel>> {
            self.0.lock().unwrap().iter().find(|w| w.0 == id).map(|w| Box::new(FakeWheel(w.1, w.2)) as Box<dyn skyctl_core::FilterWheel>).ok_or_else(|| skyctl_core::Error::NotFound(format!("ZWO filter wheel {id}")))
        }
    }

    #[test]
    fn a_wheel_that_was_plugged_in_again_under_another_id_is_found_by_its_serial() {
        let wheels = std::sync::Arc::new(std::sync::Mutex::new(vec![("0", "ZWO EFW", Some("efw-aa"))]));
        let drivers: Vec<Box<dyn skyctl_core::FilterWheelDriver>> = vec![Box::new(FakeDriver(wheels.clone()))];
        let (id, dev) = super::find_wheel(&drivers, "efw", "0", Some("efw-aa")).unwrap();
        assert_eq!((id.as_str(), dev.identity().as_deref()), ("0", Some("efw-aa")));
        // unplugged and plugged in: the library numbers it 1; "efw/0" is not found any more
        *wheels.lock().unwrap() = vec![("1", "ZWO EFW", Some("efw-aa"))];
        assert!(drivers[0].open("0").is_err());
        let (id, dev) = super::find_wheel(&drivers, "efw", "0", Some("efw-aa")).unwrap();
        assert_eq!(id, "1");
        // the key (so the names) is the same as before
        assert_eq!(wheel_key("efw", &dev.name(), dev.identity().as_deref()), "efw-aa");
        // two wheels, the remembered id now belongs to the OTHER one: the serial decides
        *wheels.lock().unwrap() = vec![("0", "ZWO EFW", Some("efw-bb")), ("1", "ZWO EFW", Some("efw-aa"))];
        assert_eq!(super::find_wheel(&drivers, "efw", "0", Some("efw-aa")).unwrap().0, "1");
        // the wheel is not there at all
        *wheels.lock().unwrap() = vec![("0", "ZWO EFW", Some("efw-bb"))];
        assert!(super::find_wheel(&drivers, "efw", "0", Some("efw-aa")).err().unwrap().contains("efw-aa"));
    }

    #[test]
    fn a_wheel_with_no_serial_is_found_again_as_the_only_wheel_of_its_driver() {
        let wheels = std::sync::Arc::new(std::sync::Mutex::new(vec![("0", "ZWO EFW", None)]));
        let drivers: Vec<Box<dyn skyctl_core::FilterWheelDriver>> = vec![Box::new(FakeDriver(wheels.clone()))];
        assert_eq!(super::find_wheel(&drivers, "efw", "0", None).unwrap().0, "0");
        *wheels.lock().unwrap() = vec![("1", "ZWO EFW", None)];
        let (id, dev) = super::find_wheel(&drivers, "efw", "0", None).unwrap();
        assert_eq!(id, "1");
        // no identity: the key is driver/name, the same for id 0 and id 1, so the names stay
        assert_eq!(wheel_key("efw", &dev.name(), dev.identity().as_deref()), "efw/ZWO EFW");
        // two wheels and neither is the remembered id: not guessed
        *wheels.lock().unwrap() = vec![("1", "ZWO EFW", None), ("2", "ZWO EFW", None)];
        assert!(super::find_wheel(&drivers, "efw", "0", None).is_err());
        assert!(super::find_wheel(&drivers, "toupcam", "0", None).is_err(), "no such driver");
    }

    #[test]
    fn a_wheel_is_kept_under_its_identity_or_else_under_driver_id_and_name() {
        assert_eq!(wheel_key("efw", "ZWO EFW", Some("efw-12ab")), "efw-12ab");
        assert_eq!(wheel_key("toupcam", "ToupTek EFW", None), "toupcam/ToupTek EFW", "no id in it: the SDK renumbers wheels");
        assert_eq!(wheel_key("toupcam", "ToupTek EFW", Some(" ")), "toupcam/ToupTek EFW", "a blank identity is none");
    }

    #[test]
    fn the_store_reads_both_layouts_and_gives_the_old_one_to_the_first_wheel_only() {
        let old = json!({ "names": ["L", "Ha"], "slots": 8 });
        let mut s = WheelStore::parse(Some(&old));
        assert!(s.wheels.is_empty() && s.legacy.is_some());
        let (a, migrated) = s.take_for("efw-aa");
        assert!(migrated);
        assert_eq!((a.names, a.slots), (vec!["L".to_string(), "Ha".to_string()], Some(8)));
        let (b, migrated) = s.take_for("efw-bb");
        assert!(!migrated && b.names.is_empty() && b.slots.is_none(), "the second wheel starts empty");
        let (a2, migrated) = s.take_for("efw-aa");
        assert!(!migrated && a2.slots == Some(8), "the first keeps them");
        // the new layout round trips and has no legacy
        let v = serde_json::to_value(&s.wheels).unwrap();
        let s2 = WheelStore::parse(Some(&v));
        assert_eq!(s2.legacy.is_none(), true);
        assert_eq!(s2.wheels["efw-aa"].slots, Some(8));
        // nothing, or rubbish, is an empty store
        assert_eq!(WheelStore::parse(None), WheelStore::default());
        assert_eq!(WheelStore::parse(Some(&json!("x"))), WheelStore::default());
        assert_eq!(WheelStore::parse(Some(&json!({ "efw-aa": 5 }))), WheelStore::default());
        let _ = WheelSettings::default();
    }

    #[test]
    fn a_wheel_without_an_identity_keeps_its_names_under_its_fallback_key() {
        let mut s = WheelStore::default();
        let k = wheel_key("toupcam", "ToupTek EFW", None);
        let (mut w, _) = s.take_for(&k);
        w.names = vec!["Ha".into()];
        s.wheels.insert(k.clone(), w);
        let v = serde_json::to_value(&s.wheels).unwrap();
        let again = WheelStore::parse(Some(&v));
        assert_eq!(again.wheels[&k].names[0], "Ha");
        assert_eq!(wheel_key("toupcam", "ToupTek EFW", None), k, "another port or another id is the same wheel without a serial");
        assert!(!again.wheels.contains_key(&wheel_key("efw", "ZWO EFW", None)), "another model is another wheel");
    }

    #[test]
    fn a_turn_is_called_stuck_once_after_the_limit() {
        let start = Instant::now();
        assert!(!turn_overdue(None, false, start + WHEEL_MOVE_LIMIT * 2, WHEEL_MOVE_LIMIT), "not turning");
        assert!(!turn_overdue(Some(start), false, start + WHEEL_MOVE_LIMIT - Duration::from_millis(1), WHEEL_MOVE_LIMIT), "still in time");
        assert!(turn_overdue(Some(start), false, start + WHEEL_MOVE_LIMIT, WHEEL_MOVE_LIMIT), "overdue");
        // a wheel with a longer limit (QHY's own is 25 s) is not overdue at 15 s
        assert!(!turn_overdue(Some(start), false, start + WHEEL_MOVE_LIMIT, Duration::from_secs(30)));
        assert!(!turn_overdue(Some(start), true, start + WHEEL_MOVE_LIMIT * 4, WHEEL_MOVE_LIMIT), "already said");
    }

    #[test]
    fn slots_without_a_name_are_numbered_from_one() {
        let names = vec!["L".to_string(), " ".to_string(), "Ha".to_string()];
        assert_eq!(filter_name(&names, 0), "L");
        assert_eq!(filter_name(&names, 1), "Slot 2");
        assert_eq!(filter_name(&names, 2), "Ha");
        assert_eq!(filter_name(&names, 4), "Slot 5");
    }
}
