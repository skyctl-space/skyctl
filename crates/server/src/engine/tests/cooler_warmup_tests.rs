//! Warm up a cooled camera (ADR 0099), on the simulated cooled camera (nothing here has run on a real camera).
use super::super::*;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn dir_for(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skyctl-warmup-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

fn cooler(h: &Handle) -> crate::status::CoolerView { h.status.borrow().camera.as_ref().map(|c| c.cooler.clone()).unwrap() }

/// A cooled camera cooled to 15 C (the simulator moves 1 degree a second).
async fn cooled(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(true), target_c: Some(15.0), fan: None, heater: None } }).await.unwrap();
    until(h, 20.0, "the sensor reaches 16 C", |s| s.camera.as_ref().and_then(|c| c.temperature_c).is_some_and(|t| t <= 16.0)).await;
}

async fn warm(h: &Handle, then: cooler_warmup::WarmThen) -> Reply {
    h.call(Command::WarmUp { minutes: Some(5), then, by: "person" }).await
}

#[tokio::test]
async fn a_warm_up_raises_the_target_and_switches_the_cooler_off_when_it_has_nothing_left_to_do() {
    let dir = dir_for("done");
    let (h, _jh) = start(&dir);
    cooled(&h).await;
    warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap();
    assert!(cooler(&h).warmup.is_some());
    assert_eq!(cooler(&h).warmup_minutes, Some(5), "the length is remembered for the camera");
    until(&h, 30.0, "the target rises above where it began", |s| s.camera.as_ref().and_then(|c| c.cooler.warmup.as_ref()).is_some_and(|w| w.target_c > w.from_c + 2.0)).await;
    until(&h, 60.0, "the cooler is switched off by the ramp", |s| s.camera.as_ref().is_some_and(|c| !c.cooler.on && c.cooler.warmup.is_none())).await;
    let last = cooler(&h).warmup_last.expect("how it ended");
    assert_eq!(last.ended_by, "done");
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.cooler_warmup_done")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cancelling_leaves_the_cooler_on_at_the_target_reached() {
    let dir = dir_for("cancel");
    let (h, _jh) = start(&dir);
    cooled(&h).await;
    warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap();
    until(&h, 20.0, "one step", |s| s.camera.as_ref().and_then(|c| c.cooler.warmup.as_ref()).is_some_and(|w| w.target_c > w.from_c)).await;
    h.call(Command::CancelWarmUp).await.unwrap();
    let c = cooler(&h);
    assert!(c.on && c.warmup.is_none(), "the cooler holds its target");
    assert_eq!(c.warmup_last.as_ref().map(|l| l.ended_by), Some("cancelled"));
    assert!(h.call(Command::CancelWarmUp).await.is_err(), "nothing to cancel");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_new_target_or_off_from_the_person_cancels_it() {
    let dir = dir_for("takeover");
    let (h, _jh) = start(&dir);
    cooled(&h).await;
    warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap();
    h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: None, target_c: Some(5.0), fan: None, heater: None } }).await.unwrap();
    assert!(cooler(&h).warmup.is_none());
    assert_eq!(cooler(&h).target_c, Some(5.0));
    warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap();
    h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(false), target_c: None, fan: None, heater: None } }).await.unwrap();
    let c = cooler(&h);
    assert!(!c.on && c.warmup.is_none(), "Off is immediate and ends the warm-up");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_warm_up_is_refused_with_the_cooler_off_or_twice_and_starts_are_refused_while_it_runs() {
    let dir = dir_for("refuse");
    let (h, _jh) = start(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    assert!(warm(&h, cooler_warmup::WarmThen::Stay).await.is_err(), "the cooler is off");
    cooled(&h).await;
    warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap();
    assert!(warm(&h, cooler_warmup::WarmThen::Stay).await.is_err(), "one at a time");
    let e = h.call(Command::CaptureSingle { name: None, format: None }).await.unwrap_err();
    assert!(e.contains("warming up"), "{e}");
    let e = h.call(Command::CaptureBursts { name: None, frames: Some(3), seconds: None, interval_s: None, bursts: None, format: None, on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.unwrap_err();
    assert!(e.contains("warming up"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_warm_up_does_not_start_during_a_recording() {
    let dir = dir_for("recording");
    let (h, _jh) = start(&dir);
    cooled(&h).await;
    h.call(Command::CaptureBursts { name: None, frames: Some(2000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    let e = warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap_err();
    assert!(e.contains("not while recording"), "{e}");
    let _ = h.call(Command::CaptureStop).await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn with_disconnect_the_camera_is_closed_once_the_cooler_is_off() {
    let dir = dir_for("disconnect");
    let (h, _jh) = start(&dir);
    cooled(&h).await;
    warm(&h, cooler_warmup::WarmThen::Disconnect).await.unwrap();
    until(&h, 60.0, "the camera is closed", |s| s.camera.is_none()).await;
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.cooler_warmup_done_disconnected")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn starting_a_warm_up_drops_the_saved_target_so_a_restart_never_cools_it_again() {
    let dir = dir_for("saved");
    let (h, _jh) = start(&dir);
    cooled(&h).await;
    let cfg = || crate::config::read(&dir.join("cfg.json"));
    assert!(cfg().get("cooler_saved").and_then(|v| v.as_object()).is_some_and(|m| !m.is_empty()), "the person's target is kept");
    warm(&h, cooler_warmup::WarmThen::Stay).await.unwrap();
    until(&h, 20.0, "one step", |s| s.camera.as_ref().and_then(|c| c.cooler.warmup.as_ref()).is_some_and(|w| w.target_c > w.from_c + 1.0)).await;
    assert!(cfg().get("cooler_saved").and_then(|v| v.as_object()).map_or(true, |m| m.is_empty()), "{:?}", cfg().get("cooler_saved"));
    let _ = std::fs::remove_dir_all(&dir);
}
