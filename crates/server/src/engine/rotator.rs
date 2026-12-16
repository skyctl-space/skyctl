//! The rotator (a camera angle adjuster such as the ZWO CAA) in the engine: open, move, halt, sync the sky angle, and keep the screen told where it is.
//! Like the filter wheel (`wheel.rs`) a rotator that stops answering is dropped with a notice and the remembered one is looked for again, matched by
//! its identity (the SDK renumbers a device that is plugged in again), with a growing wait between tries. It does not move while a recording runs
//! (a frame taken while the picture turns is spoiled); a halt is always allowed. What the owner chose is saved in the settings file under
//! `rotator`, PER ROTATOR (ADR 0045): a map from the rotator's identity (its serial number) to the sky angle offset, the direction and a name.

use super::*;

pub(super) struct OpenRotator {
    pub driver: String,
    pub id: String,
    /// The key its settings are saved under (`rotator_key`).
    pub key: String,
    pub dev: Box<dyn skyctl_core::Rotator>,
    /// Where it was last read, in its own degrees.
    pub angle: f64,
    pub moving: bool,
    pub hand_control: bool,
    pub range: (f64, f64),
    pub reverse: Option<bool>,
    /// Where it was last sent, until it is there.
    pub target: Option<f64>,
    /// When it started moving, until it has stopped.
    pub since: Option<Instant>,
    /// How long that move may take before it is called stuck.
    pub limit: Duration,
    /// It has been moving for longer than `limit`: it may never say it arrived.
    pub stuck: bool,
}

/// A move may take this long however short it is (the motor starts, the HID round trips)...
const MOVE_BASE: Duration = Duration::from_secs(15);
/// ... plus this many degrees a second the rotator is expected to manage at least. Not measured on a real CAA (the hardware checklist asks for the
/// turn time): a CAA turning the whole 360 degrees is allowed 15 s + 120 s.
const MOVE_MIN_DEG_PER_S: f64 = 3.0;

/// How long a move of `distance_deg` may take before the rotator is called stuck.
pub(super) fn move_limit(distance_deg: f64) -> Duration {
    MOVE_BASE + Duration::from_secs_f64((distance_deg.abs().min(720.0)) / MOVE_MIN_DEG_PER_S)
}

/// Whether a rotator still moving should now be reported stuck (once).
pub(super) fn move_overdue(since: Option<Instant>, stuck: bool, limit: Duration, now: Instant) -> bool {
    !stuck && since.is_some_and(|t| now.duration_since(t) >= limit)
}

pub(super) fn stuck_message(rotator: &str, limit: Duration) -> String {
    format!("the rotator ({rotator}) has not said it arrived after {} s. Halt it, or disconnect it and connect it again", limit.as_secs())
}

/// An angle as 0 up to (not including) 360.
pub(super) fn norm360(deg: f64) -> f64 {
    let r = deg.rem_euclid(360.0);
    if r >= 360.0 { 0.0 } else { r }
}

/// What the owner chose for the rotator, saved under `rotator` by its key.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct RotatorSettings {
    /// Added to the rotator's angle to get the sky position angle (set by `sync`).
    pub offset_deg: f64,
    /// The direction the owner chose, applied again when the rotator opens (`None`: as the rotator has it).
    pub reverse: Option<bool>,
    /// The owner's name for it.
    pub label: Option<String>,
}

pub(super) fn read_settings(storage: &crate::storage::Storage) -> std::collections::BTreeMap<String, RotatorSettings> {
    let v = crate::config::read(storage.config_file()).get("rotator").cloned();
    let Some(obj) = v.as_ref().and_then(|v| v.as_object()) else { return Default::default() };
    // anything unreadable is ignored: the owner then syncs again rather than the app failing
    obj.iter().filter_map(|(k, v)| serde_json::from_value(v.clone()).ok().map(|s| (k.clone(), s))).collect()
}

/// How long to wait before looking for the remembered rotator again: 5 s after it was lost, then 10, 20, 40 and at most 60 s while it stays away
/// (a rotator that is not there is not worth a USB scan every 5 s for a whole night).
#[derive(Default)]
pub(super) struct Retry {
    next: Option<Instant>,
    fails: u32,
}

impl Retry {
    pub fn due(&self, now: Instant) -> bool { self.next.map_or(true, |n| now >= n) }
    pub fn failed(&mut self, now: Instant) {
        self.fails += 1;
        self.next = Some(now + Self::wait(self.fails));
    }
    /// It was lost just now: the first look is soon.
    pub fn lost(&mut self, now: Instant) {
        self.fails = 0;
        self.next = Some(now + Self::wait(0));
    }
    pub fn ok(&mut self) { *self = Retry::default(); }
    pub fn wait(fails: u32) -> Duration { Duration::from_secs((5u64 << fails.min(4)).min(60)) }
}

/// Two "stopped answering" notices closer than this are one: a rotator that comes and goes says it once (the events and the log have every time).
const NOTICE_GAP: Duration = Duration::from_secs(120);

/// Opens a rotator of `driver` and returns it with the id it was opened by (the same matching as `wheel::find_wheel`, ADR 0044 and 0045): the SDK
/// ids are not stable, so with an identity `want` the remembered id is tried first, then every other rotator the driver lists, and the one whose
/// identity is `want` is kept; without one the remembered id, else the only rotator the driver lists.
pub(super) fn find_rotator(
    drivers: &[Box<dyn skyctl_core::RotatorDriver>],
    driver: &str,
    id: &str,
    want: Option<&str>,
) -> Result<(String, Box<dyn skyctl_core::Rotator>), String> {
    let d = drivers.iter().find(|d| d.name() == driver).ok_or_else(|| format!("no rotator driver {driver}"))?;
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
                Some(_) => {} // another rotator: dropped (closed)
            },
            Err(e) => { first_err.get_or_insert(e.to_string()); }
        }
    }
    Err(match (first_err, want) {
        (Some(e), None) => e,
        (_, Some(w)) => format!("the rotator {w} is not connected"),
        (None, None) => format!("no rotator {id}"),
    })
}

/// The key a rotator's settings are saved under: its identity when it has one, otherwise `driver/name` (the id is left out on purpose: the SDK
/// renumbers a rotator that is plugged in again).
pub(super) fn rotator_key(driver: &str, name: &str, identity: Option<&str>) -> String {
    match identity.map(str::trim).filter(|i| !i.is_empty()) {
        Some(i) => i.to_string(),
        None => format!("{driver}/{name}"),
    }
}

impl Engine {
    pub(super) fn cmd_list_rotators(&mut self) -> Reply {
        let mut list = vec![];
        for d in &self.rotator.drivers {
            match d.enumerate() {
                Ok(r) => list.extend(r),
                Err(e) => log::debug!("rotator driver {}: {e}", d.name()),
            }
        }
        Ok(json!(list))
    }

    pub(super) fn cmd_open_rotator(&mut self, driver: String, id: String) -> Reply {
        // "Reconnect" asks for the id the rotator had: after a re-plug the SDK has given it another one, so the one that was open is looked for by
        // its identity
        let want = self.rotator.rotator.as_ref().filter(|r| r.driver == driver && r.id == id).and_then(|r| r.dev.identity());
        self.close_rotator();
        self.open_rotator_matching(&driver, &id, want.as_deref())?;
        self.remember_rotator();
        Ok(json!({}))
    }

    /// Remembers the open rotator for the next start and for a reconnection (the simulator is not remembered, except the one the tests of the
    /// reconnection unplug, `simulator-flaky`: it is never listed on a screen).
    fn remember_rotator(&mut self) {
        let Some(r) = self.rotator.rotator.as_ref() else { return };
        if r.driver == "simulator" && r.dev.identity().as_deref() != Some("simulator-flaky") { return; }
        let now = (Some((r.driver.clone(), r.id.clone())), r.dev.identity());
        if (self.cam.startup.rotator.clone(), self.cam.startup.rotator_identity.clone()) != now {
            self.cam.startup.rotator = now.0;
            self.cam.startup.rotator_identity = now.1;
            self.save_startup();
        }
    }

    pub(super) fn cmd_close_rotator(&mut self) -> Reply {
        self.close_rotator();
        self.cam.startup.rotator = None; // closing on purpose: do not reopen it by itself
        self.cam.startup.rotator_identity = None;
        self.save_startup();
        Ok(json!({}))
    }

    /// Moves to a mechanical angle (`to`), a sky position angle (`sky`) or by an amount (`by`, from where it was last sent).
    pub(super) fn cmd_rotator_move(&mut self, to: Option<f64>, by: Option<f64>, sky: Option<f64>) -> Reply {
        self.require_no_recording("the rotator does not turn")?;
        let offset = self.rotator.settings.offset_deg;
        let r = self.rotator.rotator.as_ref().ok_or("no rotator open")?;
        if [to, by, sky].iter().filter(|v| v.is_some()).count() != 1 {
            return Err(crate::msg::keyed("error.say_where_to_an_angle_to", &[]));
        }
        if [to, by, sky].iter().flatten().any(|v| !v.is_finite()) { return Err(crate::msg::keyed("error.the_angle_must_be_a_number", &[])); }
        if r.hand_control { return Err(crate::msg::keyed("error.the_rotator_is_being_turned_with", &[])); }
        if r.stuck { return Err(stuck_message(&r.dev.name(), r.limit)); }
        let from = r.target.unwrap_or(r.angle); // several presses of +10 in a row add up
        let target = match (to, by, sky) {
            (Some(t), _, _) => t,
            (_, Some(b), _) => from + b,
            (_, _, Some(s)) => norm360(s - offset),
            _ => unreachable!(),
        };
        let (lo, hi) = r.range;
        if target < lo - 0.05 || target > hi + 0.05 {
            return Err(crate::msg::keyed("error.degrees_is_outside_the_range_of", &[("target", format!("{:.1}", target)), ("lo", format!("{:.1}", lo)), ("hi", format!("{:.1}", hi))]));
        }
        self.turn_rotator(target.clamp(lo, hi))?;
        Ok(json!({}))
    }

    /// Starts the move to `target` (mechanical) and returns at once; `poll_rotator` says when it is there.
    fn turn_rotator(&mut self, target: f64) -> Result<(), String> {
        let r = self.rotator.rotator.as_mut().ok_or("no rotator open")?;
        let distance = (target - r.angle).abs();
        if distance < 0.05 && !r.moving {
            return Ok(()); // already there
        }
        r.dev.move_to(target).map_err(s)?;
        let from = r.angle;
        r.target = Some(target);
        r.moving = true;
        r.since = Some(Instant::now());
        r.limit = move_limit(distance);
        r.stuck = false;
        self.event("rotator_move", json!({ "from_deg": from, "to_deg": target }));
        self.rotator.last_poll = Instant::now() - Duration::from_secs(10);
        self.refresh_rotator_status();
        Ok(())
    }

    pub(super) fn cmd_rotator_halt(&mut self) -> Reply {
        let r = self.rotator.rotator.as_mut().ok_or("no rotator open")?;
        r.dev.halt().map_err(s)?;
        r.target = None;
        self.event("rotator_halt", json!({}));
        self.rotator.last_poll = Instant::now() - Duration::from_secs(10);
        Ok(json!({}))
    }

    /// The direction (a rotator that has the setting) and the owner's name for it.
    pub(super) fn cmd_rotator_settings(&mut self, reverse: Option<bool>, label: Option<String>) -> Reply {
        if reverse.is_none() && label.is_none() { return Ok(json!({})); }
        let r = self.rotator.rotator.as_mut().ok_or("no rotator open")?;
        if let Some(on) = reverse {
            if r.moving { return Err(crate::msg::keyed("error.the_direction_cannot_be_changed_while", &[])); }
            r.dev.set_reverse(on).map_err(s)?;
            r.reverse = Some(on);
            self.rotator.settings.reverse = Some(on);
        }
        if let Some(l) = label {
            let l: String = l.trim().chars().take(24).collect();
            self.rotator.settings.label = (!l.is_empty()).then_some(l);
        }
        self.save_rotator_settings()?;
        self.refresh_rotator_status();
        Ok(json!({}))
    }

    /// The picture is at the sky position angle `sky_deg` NOW: the offset from the rotator's angle is kept (under its identity), and every angle
    /// the screen shows and every recording's note says follows it.
    pub(super) fn cmd_rotator_sync(&mut self, sky_deg: f64) -> Reply {
        if !sky_deg.is_finite() { return Err(crate::msg::keyed("error.the_sky_angle_must_be_a", &[])); }
        let r = self.rotator.rotator.as_ref().ok_or("no rotator open")?;
        if r.moving { return Err(crate::msg::keyed("error.wait_until_the_rotator_has_stopped", &[])); }
        let offset = norm360(sky_deg - r.angle);
        self.rotator.settings.offset_deg = offset;
        self.save_rotator_settings()?;
        self.event("rotator_sync", json!({ "sky_deg": norm360(sky_deg), "angle_deg": self.rotator.rotator.as_ref().map(|r| r.angle), "offset_deg": offset }));
        self.refresh_rotator_status();
        Ok(json!({}))
    }

    fn save_rotator_settings(&mut self) -> Result<(), String> {
        let key = self.rotator.rotator.as_ref().ok_or("no rotator open")?.key.clone();
        let mut all = read_settings(&self.storage);
        all.insert(key, self.rotator.settings.clone());
        crate::config::set(self.storage.config_file(), "rotator", serde_json::to_value(&all).unwrap_or_default())
    }

    pub(super) fn open_rotator_matching(&mut self, driver: &str, id: &str, want: Option<&str>) -> Result<(), String> {
        let (found_id, mut dev) = find_rotator(&self.rotator.drivers, driver, id, want)?;
        let id = found_id.as_str();
        let key = rotator_key(driver, &dev.name(), dev.identity().as_deref());
        let settings = read_settings(&self.storage).remove(&key).unwrap_or_default();
        // the direction the owner chose is kept in the app and put into the rotator again, whatever it was left at
        if let (Some(want), Ok(Some(has))) = (settings.reverse, dev.reverse()) {
            if want != has {
                if let Err(e) = dev.set_reverse(want) { log::warn!("rotator {key}: could not set the direction again: {e}"); }
            }
        }
        let st = dev.state().map_err(s)?;
        let reverse = dev.reverse().ok().flatten();
        let range = dev.range();
        log::info!("rotator {driver}/{id} open: {} at {:.1} degrees (range {:.1} to {:.1}), settings key {key}", dev.name(), st.angle_deg, range.0, range.1);
        self.event("rotator_open", json!({ "driver": driver, "id": id, "name": dev.name(), "angle_deg": st.angle_deg, "identity": dev.identity(), "firmware": dev.firmware() }));
        self.rotator.settings = settings;
        let since = st.moving.then(Instant::now);
        self.rotator.rotator = Some(OpenRotator {
            driver: driver.into(), id: id.into(), key, dev, angle: st.angle_deg, moving: st.moving, hand_control: st.hand_control, range, reverse,
            target: None, since, limit: move_limit(360.0), stuck: false,
        });
        self.refresh_rotator_status();
        Ok(())
    }

    pub(super) fn close_rotator(&mut self) {
        self.rotator.rotator = None;
        self.rotator.settings = RotatorSettings::default(); // the next rotator loads its own
        self.out.status.rotator = None;
    }

    pub(super) fn refresh_rotator_status(&mut self) {
        let offset = self.rotator.settings.offset_deg;
        let label = self.rotator.settings.label.clone();
        self.out.status.rotator = self.rotator.rotator.as_ref().map(|r| crate::status::RotatorStatus {
            driver: r.driver.clone(),
            id: r.id.clone(),
            name: r.dev.name(),
            label,
            identity: r.dev.identity(),
            firmware: r.dev.firmware(),
            angle_deg: r.angle,
            sky_pa_deg: norm360(r.angle + offset),
            offset_deg: offset,
            target_deg: r.target,
            moving: r.moving,
            hand_control: r.hand_control,
            stuck: r.stuck,
            min_deg: r.range.0,
            max_deg: r.range.1,
            reverse: r.reverse,
        });
    }

    /// The angle and sky angle for a recording's metadata (`None`: no rotator open, or it moves, so there is no angle to write).
    pub(super) fn rotator_angles(&self) -> Option<(f64, f64)> {
        let r = self.rotator.rotator.as_ref().filter(|r| !r.moving)?;
        Some((r.angle, norm360(r.angle + self.rotator.settings.offset_deg)))
    }

    /// The rotator for the sidecar note of a recording.
    pub(super) fn rotator_note(&self) -> Value {
        let Some(r) = self.rotator.rotator.as_ref() else { return Value::Null };
        json!({
            "name": r.dev.name(), "identity": r.dev.identity(), "angle_deg": r.angle, "moving": r.moving,
            "sky_pa_deg": norm360(r.angle + self.rotator.settings.offset_deg), "offset_deg": self.rotator.settings.offset_deg,
            "reverse": r.reverse,
        })
    }

    /// Reads the rotator (four times a second while it moves, every three seconds otherwise) and publishes what changed. When there is none open
    /// the remembered one is looked for, with a growing wait between tries.
    pub(super) fn poll_rotator(&mut self) {
        let Some(r) = self.rotator.rotator.as_mut() else {
            if self.cam.startup.enabled && self.rotator.retry.due(Instant::now()) {
                if let Some((driver, id)) = self.cam.startup.rotator.clone() {
                    let want = self.cam.startup.rotator_identity.clone();
                    match self.open_rotator_matching(&driver, &id, want.as_deref()) {
                        Ok(()) => {
                            self.rotator.retry.ok();
                            self.remember_rotator(); // it may have another id now
                            self.publish();
                        }
                        Err(e) => {
                            log::debug!("rotator {driver}/{id}: not back yet: {e}");
                            self.rotator.retry.failed(Instant::now());
                        }
                    }
                }
            }
            return;
        };
        let every = if r.moving || r.target.is_some() { Duration::from_millis(250) } else { Duration::from_secs(3) };
        if self.rotator.last_poll.elapsed() < every { return; }
        self.rotator.last_poll = Instant::now();
        match r.dev.state() {
            Ok(st) => {
                let mut changed = r.moving != st.moving || r.hand_control != st.hand_control || (r.angle - st.angle_deg).abs() >= 0.05;
                r.angle = st.angle_deg;
                r.hand_control = st.hand_control;
                r.moving = st.moving;
                let mut overdue = None;
                if !st.moving {
                    if r.target.is_some() || r.since.is_some() { changed = true; }
                    r.target = None;
                    r.since = None;
                    if r.stuck { r.stuck = false; changed = true; }
                } else if r.since.is_none() {
                    r.since = Some(Instant::now()); // moving without being asked (the hand control)
                    r.limit = move_limit(360.0);
                } else if move_overdue(r.since, r.stuck, r.limit, Instant::now()) {
                    r.stuck = true;
                    changed = true;
                    overdue = Some((r.dev.name(), r.target, r.limit));
                }
                if let Some((name, target, limit)) = overdue {
                    log::warn!("rotator {name}: still moving after {} s", limit.as_secs());
                    self.event("rotator_stuck", json!({ "target_deg": target, "after_s": limit.as_secs() }));
                    self.notice_key("error", "notice.the_rotator_has_not_said_it", &[("name", name.to_string()), ("limit", limit.as_secs().to_string())]);
                }
                if changed {
                    if !st.moving { let a = st.angle_deg; self.event("rotator_at", json!({ "angle_deg": a, "sky_pa_deg": norm360(a + self.rotator.settings.offset_deg) })); }
                    self.refresh_rotator_status();
                    self.publish();
                }
            }
            Err(e) => {
                let name = r.dev.name();
                self.close_rotator();
                self.rotator.retry.lost(Instant::now());
                self.event("rotator_lost", json!({ "name": name, "why": e.to_string() }));
                // a rotator that comes and goes (a USB link that keeps resetting) says it once, not every time
                if self.rotator.last_notice.map_or(true, |t| t.elapsed() >= NOTICE_GAP) {
                    self.rotator.last_notice = Some(Instant::now());
                    self.notice_key("error", "notice.the_rotator_stopped_answering_it_is", &[("name", name.to_string()), ("e", e.to_string())]);
                } else {
                    log::warn!("rotator {name} stopped answering again ({e})");
                }
                self.publish();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A driver whose rotators are (id, name, identity) and can be re-numbered, as the ZWO library does after a re-plug.
    type Shelf = Arc<Mutex<Vec<(&'static str, &'static str, Option<&'static str>)>>>;
    struct FakeDriver(Shelf);
    struct FakeRotator(&'static str, Option<&'static str>);
    impl skyctl_core::Rotator for FakeRotator {
        fn name(&self) -> String { self.0.into() }
        fn identity(&self) -> Option<String> { self.1.map(String::from) }
        fn state(&mut self) -> skyctl_core::Result<skyctl_core::RotatorState> { Ok(skyctl_core::RotatorState { angle_deg: 0.0, moving: false, hand_control: false }) }
        fn move_to(&mut self, _: f64) -> skyctl_core::Result<()> { Ok(()) }
        fn halt(&mut self) -> skyctl_core::Result<()> { Ok(()) }
    }
    impl skyctl_core::RotatorDriver for FakeDriver {
        fn name(&self) -> &'static str { "caa" }
        fn enumerate(&self) -> skyctl_core::Result<Vec<skyctl_core::RotatorInfo>> {
            Ok(self.0.lock().unwrap().iter().map(|w| skyctl_core::RotatorInfo { driver: "caa".into(), id: w.0.into(), name: w.1.into() }).collect())
        }
        fn open(&self, id: &str) -> skyctl_core::Result<Box<dyn skyctl_core::Rotator>> {
            self.0.lock().unwrap().iter().find(|w| w.0 == id).map(|w| Box::new(FakeRotator(w.1, w.2)) as Box<dyn skyctl_core::Rotator>).ok_or_else(|| skyctl_core::Error::NotFound(format!("ZWO rotator {id}")))
        }
    }

    #[test]
    fn a_rotator_that_was_plugged_in_again_under_another_id_is_found_by_its_serial() {
        let shelf: Shelf = Arc::new(Mutex::new(vec![("0", "ZWO CAA", Some("caa-aa"))]));
        let drivers: Vec<Box<dyn skyctl_core::RotatorDriver>> = vec![Box::new(FakeDriver(shelf.clone()))];
        let (id, dev) = find_rotator(&drivers, "caa", "0", Some("caa-aa")).unwrap();
        assert_eq!((id.as_str(), dev.identity().as_deref()), ("0", Some("caa-aa")));
        // unplugged and plugged in: the library numbers it 1; "caa/0" is not found any more
        *shelf.lock().unwrap() = vec![("1", "ZWO CAA", Some("caa-aa"))];
        assert!(drivers[0].open("0").is_err());
        let (id, dev) = find_rotator(&drivers, "caa", "0", Some("caa-aa")).unwrap();
        assert_eq!(id, "1");
        assert_eq!(rotator_key("caa", &dev.name(), dev.identity().as_deref()), "caa-aa", "the settings key does not change");
        // two rotators, the remembered id now belongs to the OTHER one: the serial decides
        *shelf.lock().unwrap() = vec![("0", "ZWO CAA", Some("caa-bb")), ("1", "ZWO CAA", Some("caa-aa"))];
        assert_eq!(find_rotator(&drivers, "caa", "0", Some("caa-aa")).unwrap().0, "1");
        // it is not there at all
        *shelf.lock().unwrap() = vec![("0", "ZWO CAA", Some("caa-bb"))];
        assert!(find_rotator(&drivers, "caa", "0", Some("caa-aa")).err().unwrap().contains("caa-aa"));
    }

    #[test]
    fn a_rotator_with_no_serial_is_found_again_as_the_only_one_of_its_driver_and_two_are_not_guessed() {
        let shelf: Shelf = Arc::new(Mutex::new(vec![("0", "ZWO CAA", None)]));
        let drivers: Vec<Box<dyn skyctl_core::RotatorDriver>> = vec![Box::new(FakeDriver(shelf.clone()))];
        assert_eq!(find_rotator(&drivers, "caa", "0", None).unwrap().0, "0");
        *shelf.lock().unwrap() = vec![("1", "ZWO CAA", None)];
        let (id, dev) = find_rotator(&drivers, "caa", "0", None).unwrap();
        assert_eq!(id, "1");
        assert_eq!(rotator_key("caa", &dev.name(), dev.identity().as_deref()), "caa/ZWO CAA", "no identity: the key leaves the id out");
        *shelf.lock().unwrap() = vec![("1", "ZWO CAA", None), ("2", "ZWO CAA", None)];
        assert!(find_rotator(&drivers, "caa", "0", None).is_err());
        assert!(find_rotator(&drivers, "efw", "0", None).is_err(), "no such driver");
        assert_eq!(rotator_key("caa", "ZWO CAA", Some(" ")), "caa/ZWO CAA", "a blank identity is none");
    }

    #[test]
    fn the_time_allowed_for_a_move_grows_with_its_distance_and_stuck_is_said_once() {
        assert_eq!(move_limit(0.0), Duration::from_secs(15));
        assert!(move_limit(90.0) > move_limit(10.0) && move_limit(360.0) == Duration::from_secs(135));
        assert_eq!(move_limit(-360.0), move_limit(360.0));
        let start = Instant::now();
        let lim = move_limit(30.0);
        assert!(!move_overdue(None, false, lim, start + lim * 2), "not moving");
        assert!(!move_overdue(Some(start), false, lim, start + lim - Duration::from_millis(1)), "still in time");
        assert!(move_overdue(Some(start), false, lim, start + lim), "overdue");
        assert!(!move_overdue(Some(start), true, lim, start + lim * 4), "already said");
    }

    #[test]
    fn angles_are_brought_into_0_to_360() {
        assert_eq!(norm360(370.0), 10.0);
        assert_eq!(norm360(-10.0), 350.0);
        assert_eq!(norm360(360.0), 0.0);
        assert_eq!(norm360(0.0), 0.0);
        assert!(norm360(-1e-18) < 360.0);
    }

    #[test]
    fn the_wait_before_the_next_look_for_a_lost_rotator_grows_to_a_minute_and_resets_when_it_is_back() {
        let t0 = Instant::now();
        let mut r = Retry::default();
        assert!(r.due(t0), "the first look is at once (a start with a remembered rotator)");
        r.lost(t0);
        assert!(!r.due(t0 + Duration::from_secs(4)) && r.due(t0 + Duration::from_secs(5)));
        let waits: Vec<u64> = (0..7).map(|n| Retry::wait(n).as_secs()).collect();
        assert_eq!(waits, vec![5, 10, 20, 40, 60, 60, 60]);
        r.failed(t0);
        r.failed(t0);
        assert!(!r.due(t0 + Duration::from_secs(19)) && r.due(t0 + Duration::from_secs(20)));
        r.ok();
        assert!(r.due(t0));
    }

    #[test]
    fn settings_are_read_by_key_and_rubbish_is_ignored() {
        let dir = std::env::temp_dir().join(format!("rf-rotator-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let st = crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data"));
        assert!(read_settings(&st).is_empty());
        crate::config::set(st.config_file(), "rotator", json!({ "caa-aa": { "offset_deg": 12.5, "reverse": true, "label": "Main" }, "caa-bb": 5 })).unwrap();
        let s = read_settings(&st);
        assert_eq!(s.len(), 1);
        assert_eq!(s["caa-aa"], RotatorSettings { offset_deg: 12.5, reverse: Some(true), label: Some("Main".into()) });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
