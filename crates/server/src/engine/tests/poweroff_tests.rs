use super::super::*;
use skyctl_core::{Axis, RadPerSec, SlewSpeed};
use std::sync::Mutex;

/// A mock mount whose link can be cut and that reaches home only when it is told to.
#[derive(Default)]
struct Script { dead: bool, home: bool, reaches_home: bool }

struct HomeMount(Arc<Mutex<Script>>);

impl Mount for HomeMount {
    fn info(&self) -> String { "Mock mount".into() }
    fn state(&mut self) -> skyctl_core::Result<MountState> {
        let s = self.0.lock().unwrap();
        if s.dead { return Err(skyctl_core::Error::Mount("no answer".into())); }
        Ok(MountState { tracking: Some(false), slewing: Some(false), at_home: Some(s.home), ..Default::default() })
    }
    fn goto_equatorial(&mut self, _ra: f64, _dec: f64) -> skyctl_core::Result<()> { Ok(()) }
    fn go_home(&mut self) -> skyctl_core::Result<()> { let mut s = self.0.lock().unwrap(); if s.reaches_home { s.home = true; } Ok(()) }
    fn set_tracking(&mut self, _enabled: bool) -> skyctl_core::Result<()> { Ok(()) }
    fn set_tracking_rate(&mut self, _rate: TrackingRate) -> skyctl_core::Result<()> { Ok(()) }
    fn guide(&mut self, _a1: RadPerSec, _a2: RadPerSec) -> skyctl_core::Result<()> { Ok(()) }
    fn pulse_guide(&mut self, _a1_ms: i32, _a2_ms: i32, _rate: RadPerSec) -> skyctl_core::Result<()> { Err(skyctl_core::Error::Unsupported("pulse_guide".into())) }
    fn slew(&mut self, _axis: Axis, _speed: SlewSpeed) -> skyctl_core::Result<()> { Ok(()) }
    fn slewing_speed_supported(&self, _speed: RadPerSec) -> bool { true }
    fn stop(&mut self) -> skyctl_core::Result<()> { Ok(()) }
}

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-poweroff-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    (h, dir)
}

/// The power-offs of THIS engine (its settings file is under `dir`): the process-wide counter also counts the engines of the tests that run beside this one.
fn calls(dir: &std::path::Path) -> usize { POWER_OFF_FROM.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|p| p.starts_with(dir)).count() }

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

/// Starts the short recording, waiting for the simulated camera's first frame (a slow machine has none yet right after opening it).
async fn record(h: &Handle) {
    let t0 = Instant::now();
    loop {
        match h.call(short_recording()).await {
            Ok(_) => return,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the recording: {e}"),
        }
    }
}

fn short_recording() -> Command {
    Command::CaptureBursts { name: Some("poweroff".into()), frames: Some(5), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }
}

/// A recording stopped while it waits for its next burst leaves no countdown behind: the stacker reads it from the state file and, with the
/// "between bursts" rule, stayed paused for good (the Pi, 2026-12-12: `next_in_s` 1.1 while idle, 275 recordings waiting for 107 minutes).
#[tokio::test]
async fn a_recording_stopped_between_bursts_leaves_no_countdown() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, dir) = engine("countdown");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureBursts { name: Some("gap".into()), frames: Some(5), seconds: None, interval_s: Some(30.0), bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await {
            Ok(_) => break,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the recording: {e}"),
        }
    }
    until(&h, 30.0, "the wait for the next burst", |s| s.capture.next_in_s.is_some()).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 20.0, "idle", |s| s.capture.state == "idle").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(h.status.borrow().capture.next_in_s, None, "no countdown left after the stop");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mount that cannot report its tracking rate (the simulated mount, like Sky-Watcher and OnStep) shows the rate the app last set for it after a
/// restart, says that it is the app's own record, and stops saying so once the rate is set again (#368).
#[tokio::test]
async fn a_mount_that_cannot_report_its_rate_shows_the_apps_own_record_after_a_restart() {
    let dir = std::env::temp_dir().join(format!("skyctl-rate-record-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the first mount", |s| s.mount.is_some()).await;
    assert_eq!(h.status.borrow().mount.as_ref().unwrap().rate_record_unix, None, "nothing recorded yet");
    h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap();
    until(&h, 10.0, "the rate is lunar", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Lunar)).await;
    until(&h, 10.0, "the rate is recorded", |_| crate::config::read(storage.config_file()).contains_key("mount_rates")).await;
    drop(h);
    // a restart of the service: a new engine on the same storage and a new connection to the mount
    let (h2, _jh2) = spawn(storage.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h2.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h2, 10.0, "the mount again", |s| s.mount.is_some()).await;
    let m = h2.status.borrow().mount.clone().unwrap();
    assert_eq!(m.rate, TrackingRate::Lunar, "the screen shows the rate the app set, not the default");
    assert!(m.rate_record_unix.is_some(), "and says it is the app's own record");
    // set again: the note goes
    h2.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Sidereal) }).await.unwrap();
    until(&h2, 10.0, "sidereal and no note", |s| s.mount.as_ref().is_some_and(|m| m.rate == TrackingRate::Sidereal && m.rate_record_unix.is_none())).await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR 0047: a Go to is sent to the Sun's true position plus the offset learned for the side the mount will take, and plain again once the offset
/// is cleared. (The offset is seeded in the settings as if it had been learned earlier; the maths is in pointing.rs.)
#[tokio::test]
async fn a_go_to_adds_the_learned_pointing_offset_and_a_clear_removes_it() {
    let dir = std::env::temp_dir().join(format!("skyctl-pointing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("cfg.json");
    let now = chrono::Utc::now().timestamp();
    let _ = crate::config::set(&cfg, "pointing_offsets", json!({ "Simulated mount": { "east": { "dra_deg": 0.2, "ddec_deg": -1.0, "at": now, "n": 3 }, "west": null, "jump": null } }));
    let storage = Arc::new(Storage::load(cfg, dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    // a site where the Sun is two hours before the meridian now: the mount takes its east side
    let utc_h = (chrono::Utc::now().timestamp() % 86_400) as f64 / 3600.0;
    let lon = ((((11.0 - utc_h) * 15.0 + 180.0) % 360.0 + 360.0) % 360.0 - 180.0) - 30.0;
    h.call(Command::SetSite { latitude: 20.0, longitude: ((lon + 540.0) % 360.0) - 180.0 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    let go = || Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false };
    let truth = || skyctl_tracking::solar::sun_equatorial(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
    h.call(go()).await.unwrap();
    until(&h, 10.0, "the Go to", |s| s.goto.is_some()).await;
    let g = h.status.borrow().goto.clone().unwrap();
    let (dra, ddec) = crate::pointing::measure((g.ra_hours, g.dec_deg), truth());
    assert!((dra - 0.2).abs() < 0.01 && (ddec + 1.0).abs() < 0.01, "sent {} h {} deg: offset {dra} {ddec}", g.ra_hours, g.dec_deg);
    assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_some(), "the status says an offset is in use");
    h.call(Command::MountStop).await.unwrap();
    until(&h, 20.0, "the Go to stopped", |s| s.goto.is_none()).await;
    // forgotten: the next Go to is the plain position
    h.call(Command::PointingOffset { learn: false, clear: true }).await.unwrap();
    assert!(h.status.borrow().mount.as_ref().unwrap().pointing_offset.is_none());
    h.call(go()).await.unwrap();
    until(&h, 10.0, "the second Go to", |s| s.goto.is_some()).await;
    let g = h.status.borrow().goto.clone().unwrap();
    let (dra, ddec) = crate::pointing::measure((g.ra_hours, g.dec_deg), truth());
    assert!(dra.abs() < 0.01 && ddec.abs() < 0.01, "plain again: {dra} {ddec}");
    h.call(Command::MountStop).await.ok();
    let _ = std::fs::remove_dir_all(&dir);
}

/// One test, because the power-off is counted in one place: it happens after a recording that finishes by itself, and never after a stop, with the
/// camera's cooler on, or when cancelled in the countdown.
#[tokio::test]
async fn the_pi_powers_off_only_after_a_recording_that_finishes_by_itself() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, dir) = engine("all");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    let start = calls(&dir);

    // armed, a recording that finishes by itself: the countdown, then the power-off, once
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    assert_eq!(h.status.borrow().power_off.as_ref().map(|p| p.phase), Some("armed"));
    record(&h).await;
    until(&h, 20.0, "the countdown", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "countdown")).await;
    until(&h, 10.0, "the power-off", |s| s.power_off.is_none()).await;
    assert_eq!(calls(&dir), start + 1, "powered off once");

    // stopped by the owner: not powered off, and not armed any more
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    h.call(Command::CaptureBursts { name: Some("stopme".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 10.0, "the recording is stopped", |s| s.capture.state == "idle").await;
    assert!(h.status.borrow().power_off.is_none(), "stopping disarms it");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("stopped or failed before it finished by itself")));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(calls(&dir), start + 1, "no power-off after a stop");

    // cancelled in the countdown
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    record(&h).await;
    until(&h, 20.0, "the countdown", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "countdown")).await;
    h.call(Command::SetPowerOff { enabled: false }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(calls(&dir), start + 1, "cancelled in the countdown");
    assert!(h.status.borrow().power_off.is_none());

    let off = |target: f64| Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(target), fan: None, heater: None } };
    let cooler_on = |h: &Handle| h.status.borrow().camera.as_ref().is_some_and(|c| c.cooler.on);

    // the cooler is on with the sensor warm: when the recording finishes by itself it is switched off, and then the Pi powers off
    h.call(off(18.0)).await.unwrap();
    until(&h, 10.0, "the cooler is on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    record(&h).await;
    until(&h, 20.0, "the cooler is switched off", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on) && s.notices.iter().any(|n| n.text.contains("cooler is switched off"))).await;
    until(&h, 20.0, "the power-off", |s| s.power_off.is_none()).await;
    assert_eq!(calls(&dir), start + 2, "powered off after the cooler was switched off");

    // the cooler switch alone: the cooler is switched off when the recording finishes by itself, and the Pi is left on
    h.call(off(18.0)).await.unwrap();
    until(&h, 10.0, "the cooler is on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
    h.call(Command::SetCoolerOffWhenDone { enabled: true }).await.unwrap();
    assert!(h.status.borrow().cooler_off_when_done);
    record(&h).await;
    until(&h, 20.0, "the cooler is switched off", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on)).await;
    // the switch is armed for one recording: the status drops it on the engine's next step after the cooler went off, not in the same instant
    until(&h, 10.0, "the switch is disarmed (armed for one recording)", |s| !s.cooler_off_when_done).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(calls(&dir), start + 2, "the Pi is left on");

    // stopping the recording by hand leaves the cooler as it is
    h.call(off(18.0)).await.unwrap();
    until(&h, 10.0, "the cooler is on", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
    h.call(Command::SetCoolerOffWhenDone { enabled: true }).await.unwrap();
    h.call(Command::CaptureBursts { name: Some("stopcool".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 10.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(cooler_on(&h) && !h.status.borrow().cooler_off_when_done, "left as it is, and disarmed");

    // a mount that parks (reaches home) while the Pi waits: powered off as before
    let script = Arc::new(Mutex::new(Script { reaches_home: true, ..Default::default() }));
    crate::stopwatch::test_support::put("poweroff-mount-1", Box::new(HomeMount(script.clone())));
    h.call(Command::ConnectMount { driver: "poweroff-mount-1".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    record(&h).await;
    until(&h, 30.0, "the power-off after the mount reached home", |s| s.power_off.is_none() && s.capture.state == "idle").await;
    assert_eq!(calls(&dir), start + 3, "powered off once the mount was home");
    assert!(!h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.power_off_cancelled_the_mount_link_was_lost")));

    // a mount that never gets home and whose link is lost while the Pi waits: the power-off is cancelled and says so
    let script = Arc::new(Mutex::new(Script::default()));
    crate::stopwatch::test_support::put("poweroff-mount-2", Box::new(HomeMount(script.clone())));
    h.call(Command::ConnectMount { driver: "poweroff-mount-2".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the second mount", |s| s.mount.is_some()).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    record(&h).await;
    until(&h, 30.0, "waiting for the mount", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "waiting_mount")).await;
    script.lock().unwrap().dead = true;
    until(&h, 60.0, "the power-off is cancelled", |s| s.power_off.is_none() && s.notices.iter().any(|n| n.key.as_deref() == Some("notice.power_off_cancelled_the_mount_link_was_lost"))).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(calls(&dir), start + 3, "a lost mount link does not power the computer off");
    let _ = std::fs::remove_dir_all(dir);
}
