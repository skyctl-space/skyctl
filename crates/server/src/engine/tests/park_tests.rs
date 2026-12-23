//! Park, unpark and the park position (ADR 0074): a mount's own park on the simulator, and the box's park on a mock mount that has none.
use super::super::*;
use skyctl_core::{Axis, RadPerSec, SlewSpeed};
use std::sync::Mutex;

#[derive(Default)]
struct Held { sent: Vec<String>, at: (f64, f64), tracking: bool, slewing: bool }

/// A mount with no park of its own: it records what it is told and arrives at once, unless the test holds it "slewing".
struct PlainMount(Arc<Mutex<Held>>);

impl Mount for PlainMount {
    fn info(&self) -> String { "Mock Plain Mount on /dev/null".into() }
    fn state(&mut self) -> skyctl_core::Result<MountState> {
        let h = self.0.lock().unwrap();
        Ok(MountState { tracking: Some(h.tracking), slewing: Some(h.slewing), at_home: Some(false), park: Some(ParkState::Unparked), alt_az: Some(false) })
    }
    fn equatorial(&mut self) -> skyctl_core::Result<Option<(f64, f64)>> { Ok(Some(self.0.lock().unwrap().at)) }
    fn can_set_site_time(&self) -> bool { true }
    fn set_site_time(&mut self, _st: &SiteTime) -> skyctl_core::Result<()> { Ok(()) }
    fn goto_equatorial(&mut self, ra: f64, dec: f64) -> skyctl_core::Result<()> {
        let mut h = self.0.lock().unwrap();
        h.sent.push("goto".into());
        h.at = (ra, dec);
        h.tracking = true;
        Ok(())
    }
    fn go_home(&mut self) -> skyctl_core::Result<()> { self.0.lock().unwrap().sent.push("home".into()); Ok(()) }
    fn set_tracking(&mut self, enabled: bool) -> skyctl_core::Result<()> {
        let mut h = self.0.lock().unwrap();
        h.sent.push(format!("tracking {enabled}"));
        h.tracking = enabled;
        Ok(())
    }
    fn set_tracking_rate(&mut self, _rate: TrackingRate) -> skyctl_core::Result<()> { Ok(()) }
    fn guide(&mut self, _a1: RadPerSec, _a2: RadPerSec) -> skyctl_core::Result<()> { Ok(()) }
    fn pulse_guide(&mut self, _a1_ms: i32, _a2_ms: i32, _rate: RadPerSec) -> skyctl_core::Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
    fn slew(&mut self, _axis: Axis, _speed: SlewSpeed) -> skyctl_core::Result<()> { self.0.lock().unwrap().sent.push("slew".into()); Ok(()) }
    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }
    fn stop(&mut self) -> skyctl_core::Result<()> { self.0.lock().unwrap().sent.push("stop".into()); Ok(()) }
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn park_of(s: &Status) -> Option<ParkState> { s.mount.as_ref().and_then(|m| m.park) }

/// A site where it is about noon now, so that the Sun is up whenever the test runs.
pub(super) fn noon_longitude() -> f64 {
    let utc_h = (unix_now_f64() / 3600.0).rem_euclid(24.0);
    ((12.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0) - 180.0
}

fn engine(tag: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-park-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    (h, dir)
}

async fn plain(h: &Handle, name: &str, held: Arc<Mutex<Held>>) {
    let driver = format!("park-mock-{name}");
    crate::stopwatch::test_support::put(&driver, Box::new(PlainMount(held)));
    h.call(Command::ConnectMount { driver, device: None }).await.unwrap();
    until(h, 10.0, "the mount", |s| s.mount.is_some()).await;
}

async fn moves_are_refused(h: &Handle) {
    for c in [
        Command::MountSlew { axis: Axis::Primary, speed: 8.0, lease_ms: None, renew: false },
        Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: true },
        Command::MountHome { switched_on_at_home: false },
        Command::MountTracking { enabled: Some(true), rate: None },
        Command::MountSetParkPosition,
    ] {
        let e = h.call(c).await.expect_err("a parked mount takes no move");
        assert!(e.contains("parked"), "{e}");
    }
}

#[tokio::test]
async fn a_mount_with_its_own_park_goes_home_first_refuses_moves_and_unparks() {
    let (h, dir) = engine("native");
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    let info = h.status.borrow().mount.as_ref().unwrap().park_info.clone();
    assert_eq!((info.kind, info.unavailable, info.position.is_some()), ("mount", None, false));
    h.call(Command::MountPark).await.unwrap();
    until(&h, 10.0, "parking", |s| park_of(s) == Some(ParkState::Parking)).await;
    until(&h, 30.0, "parked", |s| park_of(s) == Some(ParkState::Parked)).await;
    assert!(!h.status.borrow().mount.as_ref().unwrap().tracking);
    assert_eq!(h.call(Command::MountPark).await.unwrap()["already"], json!(true));
    moves_are_refused(&h).await;
    h.call(Command::MountUnpark).await.unwrap();
    until(&h, 10.0, "unparked", |s| park_of(s) == Some(ParkState::Unparked)).await;
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_box_parks_a_mount_without_a_park_and_remembers_it_across_a_reconnect() {
    let (h, dir) = engine("box");
    h.call(Command::SetSite { latitude: 10.0, longitude: noon_longitude() }).await.unwrap();
    let held = Arc::new(Mutex::new(Held { at: (3.0, 60.0), ..Default::default() }));
    plain(&h, "box-a", held.clone()).await;
    assert_eq!(h.status.borrow().mount.as_ref().unwrap().park_info.kind, "box");
    let e = h.call(Command::MountPark).await.expect_err("no position yet");
    assert!(e.contains("no park position"), "{e}");
    assert!(held.lock().unwrap().sent.is_empty(), "nothing was sent: {:?}", held.lock().unwrap().sent);
    h.call(Command::MountSetParkPosition).await.unwrap();
    assert!(held.lock().unwrap().sent.is_empty(), "setting the position moves nothing");
    held.lock().unwrap().at = (5.0, 20.0);
    h.call(Command::MountPark).await.unwrap();
    until(&h, 30.0, "parked", |s| park_of(s) == Some(ParkState::Parked)).await;
    assert_eq!(held.lock().unwrap().sent, ["goto", "tracking false"]);
    assert!((held.lock().unwrap().at.1 - 60.0).abs() < 1e-6, "it went to the position that was set");
    moves_are_refused(&h).await;
    h.call(Command::DisconnectMount).await.unwrap();
    plain(&h, "box-b", held.clone()).await;
    assert_eq!(park_of(&h.status.borrow()), Some(ParkState::Parked), "the box remembers");
    h.call(Command::MountUnpark).await.unwrap();
    until(&h, 10.0, "unparked", |s| park_of(s) == Some(ParkState::Unparked)).await;
    assert_eq!(crate::config::read(&dir.join("cfg.json"))["mount_park"]["Mock Plain Mount"]["box_parked"], json!(false));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn stop_gives_a_park_up_and_the_mount_is_not_parked() {
    let (h, dir) = engine("stop");
    h.call(Command::SetSite { latitude: 10.0, longitude: noon_longitude() }).await.unwrap();
    let held = Arc::new(Mutex::new(Held { at: (3.0, 60.0), ..Default::default() }));
    plain(&h, "stop", held.clone()).await;
    h.call(Command::MountSetParkPosition).await.unwrap();
    held.lock().unwrap().slewing = true;
    h.call(Command::MountPark).await.unwrap();
    assert!(h.call(Command::MountUnpark).await.is_err(), "not while it runs");
    h.call(Command::MountStop).await.unwrap();
    held.lock().unwrap().slewing = false;
    until(&h, 10.0, "not parked", |s| park_of(s) == Some(ParkState::Unparked)).await;
    assert!(held.lock().unwrap().sent.contains(&"stop".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_park_position_in_a_forbidden_place_or_near_the_sun_moves_nothing() {
    crate::engine::goto_point::guard_for_test(180.0); // every place is near the Sun
    let (h, dir) = engine("guards");
    let lon = noon_longitude();
    h.call(Command::SetSite { latitude: 10.0, longitude: lon }).await.unwrap();
    let held = Arc::new(Mutex::new(Held { at: (3.0, 60.0), ..Default::default() }));
    plain(&h, "guards", held.clone()).await;
    h.call(Command::MountSetParkPosition).await.unwrap();
    let e = h.call(Command::MountPark).await.expect_err("near the Sun");
    assert!(e.contains("from the Sun"), "{e}");
    h.call(Command::SaveSetup { name: "Newton".into(), body: json!({ "limits": { "min_altitude_deg": 80.0 } }) }).await.unwrap();
    let e = h.call(Command::MountPark).await.expect_err("forbidden");
    assert!(e.contains("Newton"), "{e}");
    let e = h.call(Command::MountSetParkPosition).await.expect_err("a forbidden position is not stored");
    assert!(e.contains("Newton"), "{e}");
    assert!(held.lock().unwrap().sent.is_empty(), "{:?}", held.lock().unwrap().sent);
    let _ = std::fs::remove_dir_all(&dir);
}
