//! A saved guiding calibration that may no longer fit (2026-12-23: the rig was rebuilt and the day before's came back 16 degrees off): it is
//! restored with a warning and compared with the person's own guiding corrections (`calcheck`).
use super::super::*;
use skyctl_core::sim::SimSky;
use super::park_tests::noon_longitude;

fn start(dir: &std::path::Path, sky: SimSky) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky)
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s; notices {:?}", h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>());
}

async fn set_up(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    // the Sun two hours past the meridian, so the side of the pier can be told
    h.call(Command::SetSite { latitude: 10.0, longitude: (noon_longitude() + 30.0 + 180.0).rem_euclid(360.0) - 180.0 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    until(h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
}

/// Calibrates, stops the engine, turns the saved calibration by `turn_deg` and marks it 20 hours old, then starts again and guides.
async fn restored_old(name: &str, turn_deg: f64) -> (Handle, PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-caldoubt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("cfg.json");
    std::fs::write(&cfg, r#"{"test_keep_sim_calibration":true}"#).unwrap();
    let (h, jh) = start(&dir, SimSky::new());
    set_up(&h).await;
    h.call(Command::Calibrate).await.unwrap();
    until(&h, 90.0, "calibrated", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
    drop(h);
    jh.join().unwrap();
    let mut saved = crate::config::read(&cfg).remove("guiding_calibration").expect("saved");
    // (the boot id is empty off Linux, so the doubt here is the age; the boot rule has its own unit test)
    saved["stamp"]["checked"] = json!(chrono::Utc::now().timestamp() - 20 * 3600);
    let (s, c) = turn_deg.to_radians().sin_cos();
    let turn = |v: &Value| { let (x, y) = (v[0].as_f64().unwrap(), v[1].as_f64().unwrap()); json!([x * c - y * s, x * s + y * c]) };
    let mut cal: skyctl_tracking::guiding::Calibration = serde_json::from_value(saved["calibration"].clone()).unwrap();
    let (p, q) = (turn(&json!([cal.primary_dir.x, cal.primary_dir.y])), turn(&json!([cal.secondary_dir.x, cal.secondary_dir.y])));
    cal.primary_dir = skyctl_core::Vec2::new(p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
    cal.secondary_dir = skyctl_core::Vec2::new(q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
    cal.img_to_axes = skyctl_core::Mat2::from_cols(cal.primary_dir, cal.secondary_dir).invert().unwrap();
    saved["calibration"] = serde_json::to_value(cal).unwrap();
    crate::config::set(&cfg, "guiding_calibration", saved).unwrap();

    let h = start(&dir, SimSky::new()).0;
    set_up(&h).await;
    until(&h, 30.0, "restored, to be checked", |s| s.guiding.calibration_unchecked).await;
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("20 hours old")));
    // corrections large against the simulator's drift and the picture's own scatter
    h.call(Command::SetGuideParams { window_s: 2.0, deadband_px: 8.0, gain: 0.8, speed: 0.5, fast_speed: 0.9, fast_above_px: 100.0, pause_while_recording: Some(true) }).await.unwrap();
    h.call(Command::StartGuiding { center: false }).await.unwrap();
    (h, dir)
}

#[tokio::test]
async fn a_doubted_calibration_that_still_fits_is_accepted_by_the_guiding_corrections() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = restored_old("fits", 10.0).await;
    until(&h, 180.0, "checked", |s| !s.guiding.calibration_unchecked).await;
    assert!(h.status.borrow().guiding.calibration.is_some(), "notices {:?}", h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>());
    let saved = crate::config::read(&dir.join("cfg.json")).remove("guiding_calibration").unwrap();
    assert!(chrono::Utc::now().timestamp() - saved["stamp"]["checked"].as_i64().unwrap() < 600, "a checked calibration is stamped again");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_doubted_calibration_of_a_turned_camera_is_rejected_and_removed() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = restored_old("turned", 75.0).await;
    until(&h, 180.0, "rejected", |s| s.guiding.calibration.is_none()).await;
    assert_eq!(h.status.borrow().guiding.state, "off");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.contains("Guiding stopped") && n.text.contains("removed")));
    assert!(!crate::config::read(&dir.join("cfg.json")).contains_key("guiding_calibration"));
    let _ = std::fs::remove_dir_all(dir);
}
