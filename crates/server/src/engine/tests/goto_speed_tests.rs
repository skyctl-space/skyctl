//! The Go to top speed setting (issue #678): refused values change nothing, an accepted one is kept for the model of mount and is given to the
//! next connection of it, and a mount without the setting says so. Mock mount only.
use super::super::*;
use skyctl_core::{Axis, GotoSpeed, RadPerSec, SlewSpeed};
use std::sync::Mutex;

struct SpeedMount(Arc<Mutex<f64>>);

impl Mount for SpeedMount {
    fn info(&self) -> String { "Mock Speed Mount on /dev/null".into() }
    fn state(&mut self) -> skyctl_core::Result<MountState> { Ok(MountState { tracking: Some(false), slewing: Some(false), ..Default::default() }) }
    fn goto_speed(&self) -> Option<GotoSpeed> { Some(GotoSpeed { x: *self.0.lock().unwrap(), default: 400.0, max: 400.0, applies: true }) }
    fn set_goto_speed(&mut self, x: f64) -> skyctl_core::Result<()> {
        if !(16.0..=400.0).contains(&x) { return Err(skyctl_core::Error::Invalid(format!("{x} is out of range"))); }
        *self.0.lock().unwrap() = x;
        Ok(())
    }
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

async fn connect(h: &Handle, name: &str, held: Arc<Mutex<f64>>) {
    let driver = format!("goto-speed-mock-{name}");
    crate::stopwatch::test_support::put(&driver, Box::new(SpeedMount(held)));
    h.call(Command::ConnectMount { driver, device: None }).await.unwrap();
    until(h, 10.0, "the mount", |s| s.mount.is_some()).await;
}

#[tokio::test]
async fn the_go_to_speed_is_bounded_kept_for_the_model_and_given_again_on_connecting() {
    let dir = std::env::temp_dir().join(format!("skyctl-goto-speed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("cfg.json");
    let storage = Arc::new(Storage::load(cfg.clone(), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    let first = Arc::new(Mutex::new(400.0));
    connect(&h, "a", first.clone()).await;
    assert_eq!(h.status.borrow().mount.as_ref().unwrap().goto_speed.unwrap().x, 400.0, "the default");
    // above the cap and below the floor: refused, nothing changes, nothing is saved
    for bad in [401.0, 1800.0, 0.0, 5.0] {
        assert!(h.call(Command::SetGotoSpeed { x: bad }).await.is_err(), "{bad} was accepted");
    }
    assert_eq!(*first.lock().unwrap(), 400.0);
    assert!(crate::config::read(&cfg).get("mount_goto_speed").is_none());
    h.call(Command::SetGotoSpeed { x: 64.0 }).await.unwrap();
    until(&h, 10.0, "the status shows it", |s| s.mount.as_ref().and_then(|m| m.goto_speed).is_some_and(|g| g.x == 64.0)).await;
    assert_eq!(crate::config::read(&cfg)["mount_goto_speed"]["Mock Speed Mount"], json!(64.0));
    // the mount is connected again (a fresh driver with its default): the saved value is given to it
    h.call(Command::DisconnectMount).await.unwrap();
    let second = Arc::new(Mutex::new(400.0));
    connect(&h, "b", second.clone()).await;
    assert_eq!(*second.lock().unwrap(), 64.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_mount_without_the_setting_says_so_and_refuses_it() {
    let dir = std::env::temp_dir().join(format!("skyctl-goto-speed-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    assert!(h.status.borrow().mount.as_ref().unwrap().goto_speed.is_none());
    assert!(h.call(Command::SetGotoSpeed { x: 64.0 }).await.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
