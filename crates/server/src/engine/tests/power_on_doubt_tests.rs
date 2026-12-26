use super::super::*;
use skyctl_core::{Axis, RadPerSec, SlewSpeed};
use std::sync::Mutex;

/// What the mock Sky-Watcher was told and whether its link answers.
#[derive(Default)]
struct Script {
    dead: bool,
    homes: u32,
    syncs: u32,
    gotos: u32,
    /// Behaves as a mount with absolute encoders.
    absolute: bool,
}

struct PowerOnMount(Arc<Mutex<Script>>);

impl Mount for PowerOnMount {
    fn info(&self) -> String { "Mock Sky-Watcher".into() }
    fn position_starts_at_power_on(&self) -> bool { !self.0.lock().unwrap().absolute }
    fn state(&mut self) -> skyctl_core::Result<MountState> {
        if self.0.lock().unwrap().dead { return Err(skyctl_core::Error::Mount("no answer".into())); }
        Ok(MountState { tracking: Some(false), slewing: Some(false), at_home: Some(true), ..Default::default() })
    }
    fn can_sync(&self) -> bool { true }
    fn sync_equatorial(&mut self, _ra: f64, _dec: f64) -> skyctl_core::Result<()> { self.0.lock().unwrap().syncs += 1; Ok(()) }
    fn can_set_site_time(&self) -> bool { true }
    fn set_site_time(&mut self, _st: &SiteTime) -> skyctl_core::Result<()> { Ok(()) }
    fn goto_equatorial(&mut self, _ra: f64, _dec: f64) -> skyctl_core::Result<()> { self.0.lock().unwrap().gotos += 1; Ok(()) }
    fn go_home(&mut self) -> skyctl_core::Result<()> { self.0.lock().unwrap().homes += 1; Ok(()) }
    fn set_tracking(&mut self, _enabled: bool) -> skyctl_core::Result<()> { Ok(()) }
    fn set_tracking_rate(&mut self, _rate: TrackingRate) -> skyctl_core::Result<()> { Ok(()) }
    fn guide(&mut self, _a1: RadPerSec, _a2: RadPerSec) -> skyctl_core::Result<()> { Ok(()) }
    fn pulse_guide(&mut self, _a1_ms: i32, _a2_ms: i32, _rate: RadPerSec) -> skyctl_core::Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
    fn slew(&mut self, _axis: Axis, _speed: SlewSpeed) -> skyctl_core::Result<()> { Ok(()) }
    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }
    fn stop(&mut self) -> skyctl_core::Result<()> { Ok(()) }
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn at_home(h: &Handle) -> Option<bool> { h.status.borrow().mount.as_ref().and_then(|m| m.at_home) }
fn said(h: &Handle, key: &str) -> bool { h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some(key)) }

fn doubt(h: &Handle) -> Option<&'static str> { h.status.borrow().mount.as_ref().and_then(|m| m.power_on_doubt) }

/// A Sky-Watcher whose link dropped (it may have been switched off and on again away from home) is not sent to Home or to a Go to when it is back,
/// says so, and goes home only when the owner says it was switched on at home.
#[tokio::test]
async fn a_sky_watcher_that_lost_its_link_is_not_sent_home_or_to_a_target_on_its_own() {
    let dir = std::env::temp_dir().join(format!("skyctl-power-on-doubt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    // a site where the Sun is up
    let utc_h = (chrono::Utc::now().timestamp() % 86_400) as f64 / 3600.0;
    let lon = ((((12.0 - utc_h) * 15.0 + 180.0) % 360.0 + 360.0) % 360.0) - 180.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
    let first = Arc::new(Mutex::new(Script::default()));
    crate::stopwatch::test_support::put("sw-power-on-1", Box::new(PowerOnMount(first.clone())));
    h.call(Command::ConnectMount { driver: "sw-power-on-1".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    assert_eq!(doubt(&h), None, "a mount that has not lost its link is trusted as before");

    // the link drops (the mount is switched off), then a mount answers again: the same board, switched on again
    first.lock().unwrap().dead = true;
    until(&h, 30.0, "the link is lost", |s| s.mount.is_none()).await;
    let second = Arc::new(Mutex::new(Script::default()));
    crate::stopwatch::test_support::put("sw-power-on-2", Box::new(PowerOnMount(second.clone())));
    h.call(Command::ConnectMount { driver: "sw-power-on-2".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount is back", |s| s.mount.is_some()).await;
    assert_eq!(doubt(&h), Some("position"), "the status says the position is not trusted");
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.the_mount_came_back_but_it_may")), "and a notice says what to do");
    // the counts read home where it was switched on: that is not to be believed
    assert_eq!(at_home(&h), None, "at home is not known while the doubt stands");

    // nothing that depends on where the mount thinks it points is sent
    let home = h.call(Command::MountHome { switched_on_at_home: false }).await;
    assert!(home.unwrap_err().contains("switched on again away from home"), "Home is refused with its reason");
    let go = h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await;
    assert!(go.unwrap_err().contains("not trusted"), "a Go to is refused with its reason");
    let flip = h.call(Command::StartFlip { record_only: false, restore: false }).await;
    assert!(flip.unwrap_err().contains("not trusted"), "a flip is refused with its reason");
    let told = { let s = second.lock().unwrap(); (s.homes, s.gotos) };
    assert_eq!(told, (0, 0), "the mount was told to move nowhere");

    // the owner says it was switched on at home: Home goes, and the doubt is gone
    h.call(Command::MountHome { switched_on_at_home: true }).await.unwrap();
    assert_eq!(second.lock().unwrap().homes, 1);
    until(&h, 10.0, "trusted again", |s| s.mount.as_ref().is_some_and(|m| m.power_on_doubt.is_none() && m.at_home == Some(true))).await;
    assert!(!said(&h, "notice.the_mount_came_back_but_it_may"), "the notice that is no longer true is gone");
    h.call(Command::MountStop).await.unwrap();
    h.call(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await.unwrap();
    assert_eq!(second.lock().unwrap().gotos, 1, "a Go to is sent once the position is trusted");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The mount a driver can read its absolute position from (every other mount) never has the doubt: a lost link changes nothing for it.
#[tokio::test]
async fn a_mount_with_absolute_encoders_is_trusted_after_a_lost_link() {
    let dir = std::env::temp_dir().join(format!("skyctl-power-on-doubt-abs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    assert_eq!(doubt(&h), None);
    h.call(Command::MountHome { switched_on_at_home: false }).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// After a Sync a Go to is safe again, but the zero Home goes to is still the power-on spot: at home stays unknown, and the notice says only that.
#[tokio::test]
async fn a_sync_leaves_home_in_doubt_and_replaces_the_notice() {
    let dir = std::env::temp_dir().join(format!("skyctl-power-on-doubt-sync-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    // a site with the Moon overhead, so that the sync is not refused for an object below the horizon
    let now = chrono::Utc::now().timestamp() as f64;
    let (ra, dec) = skyctl_tracking::bodies::equatorial(skyctl_tracking::bodies::Body::Moon, now, 0.0, 0.0);
    let lon = ((ra - skyctl_tracking::solar::local_sidereal_hours(now, 0.0)) * 15.0 + 540.0).rem_euclid(360.0) - 180.0;
    h.call(Command::SetSite { latitude: dec, longitude: lon }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 30.0, "the camera", |s| s.camera.is_some()).await;
    let second = Arc::new(Mutex::new(Script::default()));
    // lose the link and find the mount again
    let first = Arc::new(Mutex::new(Script::default()));
    crate::stopwatch::test_support::put("sw-sync-2", Box::new(PowerOnMount(first.clone())));
    h.call(Command::ConnectMount { driver: "sw-sync-2".into(), device: None }).await.unwrap();
    first.lock().unwrap().dead = true;
    until(&h, 30.0, "the link is lost", |s| s.mount.is_none()).await;
    crate::stopwatch::test_support::put("sw-sync-3", Box::new(PowerOnMount(second.clone())));
    h.call(Command::ConnectMount { driver: "sw-sync-3".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount is back", |s| s.mount.is_some()).await;
    assert_eq!(doubt(&h), Some("position"));

    h.call(Command::MountSync { target: "moon".into(), allow_unsynced_clock: true, centred: true }).await.unwrap();
    assert_eq!(second.lock().unwrap().syncs, 1);
    until(&h, 10.0, "home is what is left in doubt", |s| s.mount.as_ref().is_some_and(|m| m.power_on_doubt == Some("home"))).await;
    assert_eq!(at_home(&h), None);
    assert!(!said(&h, "notice.the_mount_came_back_but_it_may"));
    assert!(said(&h, "notice.the_mount_is_synced_home_still_goes"));

    h.call(Command::MountHome { switched_on_at_home: true }).await.unwrap();
    until(&h, 10.0, "trusted again", |s| s.mount.as_ref().is_some_and(|m| m.power_on_doubt.is_none())).await;
    assert!(!said(&h, "notice.the_mount_is_synced_home_still_goes"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A park kept by the box is a memory of where the mount was sent. A mount that may have been switched off and on again is not "parked" on the
/// strength of it (the page, a run's end and an armed power off read that as safe), also after a restart of the app; one that knows where it is keeps it.
#[tokio::test]
async fn a_box_park_is_forgotten_when_a_lost_link_puts_the_position_in_doubt() {
    for absolute in [false, true] {
        let dir = std::env::temp_dir().join(format!("skyctl-power-on-doubt-park-{absolute}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let key = crate::calstore::mount_model("Mock Sky-Watcher");
        crate::config::set(&dir.join("cfg.json"), "mount_park", serde_json::json!({ key.clone(): { "ha_hours": -6.0, "dec_deg": 40.0, "box_parked": true } })).unwrap();
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
        let mock = |name: String| {
            let script = Arc::new(Mutex::new(Script { absolute, ..Default::default() }));
            crate::stopwatch::test_support::put(&name, Box::new(PowerOnMount(script.clone())));
            script
        };
        let parked = |h: &Handle| h.status.borrow().mount.as_ref().is_some_and(|m| m.park == Some(skyctl_core::ParkState::Parked));
        let (a, b) = (format!("sw-park-{absolute}-1"), format!("sw-park-{absolute}-2"));
        let first = mock(a.clone());
        h.call(Command::ConnectMount { driver: a, device: None }).await.unwrap();
        until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
        assert!(parked(&h), "the box remembers its park");

        first.lock().unwrap().dead = true;
        until(&h, 30.0, "the link is lost", |s| s.mount.is_none()).await;
        mock(b.clone());
        h.call(Command::ConnectMount { driver: b, device: None }).await.unwrap();
        until(&h, 10.0, "the mount is back", |s| s.mount.is_some()).await;

        assert_eq!(parked(&h), absolute, "parked is only said where the position is still known");
        let record = crate::config::read(&dir.join("cfg.json"))["mount_park"][&key].clone();
        assert_eq!(record["box_parked"], serde_json::json!(absolute), "and so it stays after a restart");
        assert_eq!(record["dec_deg"], serde_json::json!(40.0), "the park position is kept");
        // nothing is moved by any of this, and Unpark stays harmless
        h.call(Command::MountUnpark).await.unwrap();
        assert!(!parked(&h));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
