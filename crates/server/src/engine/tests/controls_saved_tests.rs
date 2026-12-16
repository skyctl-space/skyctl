//! The camera settings the person chose survive a restart (2026-12-15: the service came back with an exposure from before the session).

use super::super::*;
use skyctl_core::camera::CTRL_EXPOSURE_US;

fn start(dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    std::fs::create_dir_all(dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn exposure(h: &Handle) -> f64 {
    h.status.borrow().camera.as_ref().unwrap().controls.iter().find(|c| c.id == CTRL_EXPOSURE_US).unwrap().value
}

fn saved_exposure(dir: &std::path::Path) -> Option<f64> {
    let c = crate::config::read(&dir.join("cfg.json"));
    c.get("camera_controls")?.as_object()?.values().find_map(|v| v.get(CTRL_EXPOSURE_US)?.as_f64())
}

/// A change made a moment before the restart is written when the engine stops; a flat run's temporary exposure is never saved and the exposure it
/// puts back is the person's; a new engine on the same settings file opens the camera with that exposure.
#[tokio::test]
async fn the_exposure_set_just_before_a_restart_is_kept_and_a_jobs_temporary_exposure_is_not() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = std::env::temp_dir().join(format!("skyctl-controls-saved-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (h, jh) = start(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::StopTracking).await.unwrap();
    h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the simulator's flat field
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 300.0 }).await.unwrap();
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureFlats { name: None, frames: 3, level: Some(0.5) }).await {
            Ok(_) => break,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("{e}"),
        }
    }
    until(&h, 60.0, "the flats", |s| s.capture.state == "idle" && s.flats.available).await;
    assert_eq!(exposure(&h), 300.0, "the flat run puts the exposure back");
    // the change is younger than the 1.5 s the settings wait before they are written: stop at once
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 19230.0 }).await.unwrap();
    drop(h);
    jh.join().unwrap();
    assert_eq!(saved_exposure(&dir), Some(19230.0), "written when the engine stops, not lost");
    let (h, jh) = start(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert_eq!(exposure(&h), 19230.0, "the camera comes back with the saved exposure");
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
