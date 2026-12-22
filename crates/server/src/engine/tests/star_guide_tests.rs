//! The star guider in the engine (ADR 0083, slice G5): the simulated mount, the simulated guide camera and a calibration put in place by a test hook
//! (the calibration run is G6). Closed loop on the wall clock (the guide camera paces itself), so every wait is for a condition.
use super::super::*;
use skyctl_core::Vec2;
use skyctl_tracking::starguide::StarCalibration;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s; guide = {:?}", h.status.borrow().guide.as_ref().map(|g| (g.state, g.stars, g.pulses, g.error_px, g.rms_px)));
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-starguide-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn engine_in(d: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

/// What the simulated guide camera and mount do, in the guide camera's pixels: the guide camera's angle is 20 degrees, one main pixel of the sky is half a guide pixel,
/// the sky moves 15 main px per sidereal second of axis speed, and the pulse speed is `STAR_GUIDE_SPEED`.
fn sim_calibration() -> StarCalibration {
    let a = 20f64.to_radians();
    let rate = skyctl_core::sim::PX_PER_SIDEREAL * crate::simguidecam::GUIDE_PX_PER_MAIN_PX * star_guide::STAR_GUIDE_SPEED;
    StarCalibration { ra_dir: Vec2::new(a.cos(), a.sin()), dec_dir: Vec2::new(-a.sin(), a.cos()), ra_rate: rate, dec_rate: rate, dec_deg: 0.0 }
}

async fn ready(h: &Handle) {
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: Some(240.0), pixel_um: Some(3.75) }).await.unwrap();
    until(h, 20.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
}

#[tokio::test]
async fn the_star_guider_refuses_to_start_without_what_it_needs_and_says_why() {
    let d = dir("refuse");
    let (h, _jh) = engine_in(&d);
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.contains("no guide camera"), "{e}");
    let e = h.call(Command::StarGuideStart { source: Some("main_camera".into()) }).await.unwrap_err();
    assert!(e.contains("not built"), "{e}");
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.contains("mount"), "{e}");
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.to_lowercase().contains("track"), "{e}");
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.contains("calibrat"), "{e}");
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| g.state), Some("idle"), "a refused start leaves the guider idle");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn the_star_guider_holds_a_drifting_star_and_stops_cleanly() {
    let d = dir("hold");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    // the sky drifts about 0.2 guide px a second here: ten seconds unguided would be two pixels
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 20.0, "stars selected", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.stars >= 1)).await;
    until(&h, 40.0, "pulses and a long run of measured frames", |s| s.guide.as_ref().is_some_and(|g| g.pulses >= 3 && g.measured >= 150)).await;
    let g = h.status.borrow().guide.clone().unwrap();
    let rms = g.rms_px.unwrap();
    eprintln!("star guide: rms {rms:.3} px (ra {:?}, dec {:?}), error {:?}, {} pulses in {} measured frames", g.rms_ra_px, g.rms_dec_px, g.error_px, g.pulses, g.measured);
    assert!(rms < 1.0, "the error is held: rms {rms} px, status {:?}", (g.rms_ra_px, g.rms_dec_px, g.pulses, g.measured));
    assert!(g.error_px.unwrap() < 2.0 && !g.unguided && g.calibrated && !g.marks.is_empty());
    assert!(h.status.borrow().guide_camera.as_ref().unwrap().stars.is_some(), "the guide camera status counts the stars");
    // a disconnection or a change of binning is refused while guiding
    let e = h.call(Command::GuideCameraDisconnect).await.unwrap_err();
    assert!(e.contains("stop guiding"), "{e}");
    // the solar guider refuses to start beside it
    assert!(h.call(Command::Calibrate).await.is_err());
    h.call(Command::StarGuideStop).await.unwrap();
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| g.state), Some("idle"));
    // nothing moves the mount any more: the sky drifts again at the tracking rate only
    tokio::time::sleep(Duration::from_millis(600)).await;
    let before = h.status.borrow().guide_camera.as_ref().unwrap().frames;
    until(&h, 10.0, "frames still come", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames > before + 2)).await;
    h.call(Command::GuideCameraDisconnect).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn stop_motion_ends_the_star_guider_and_a_dropped_guide_camera_pauses_it_until_it_is_back() {
    let d = dir("drop");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 20.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    h.call(Command::SimGuideCameraDrop).await.unwrap();
    until(&h, 20.0, "waiting for the camera", |s| s.guide.as_ref().is_some_and(|g| g.state == "waiting_camera" && g.unguided)).await;
    let pulses = h.status.borrow().guide.as_ref().unwrap().pulses;
    // the camera is looked for again by itself and guiding starts again with no command
    until(&h, 40.0, "guiding again", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    assert!(h.status.borrow().guide.as_ref().unwrap().pulses >= pulses);
    h.call(Command::MountStop).await.unwrap();
    until(&h, 10.0, "stop motion ends it", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn the_star_guider_calibrates_on_the_simulators_saves_it_and_then_guides_with_it() {
    let d = dir("calibrate");
    let (h, _jh) = engine_in(&d);
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    // without the guide optics the steps cannot be sized
    h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: None, pixel_um: None }).await.unwrap();
    until(&h, 20.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
    let e = h.call(Command::StarGuideCalibrate).await.unwrap_err();
    assert!(e.contains("optics"), "{e}");
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| (g.state, g.calibrated)), Some(("idle", false)));
    h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(480.0), pixel_um: Some(3.75) }).await.unwrap();
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 20.0, "calibrating", |s| s.guide.as_ref().is_some_and(|g| g.state == "calibrating")).await;
    // it cannot be started twice, and a second guider cannot start beside it
    assert!(h.call(Command::StarGuideCalibrate).await.is_err());
    assert!(h.call(Command::StarGuideStart { source: None }).await.is_err());
    until(&h, 240.0, "the calibration ends", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    let g = h.status.borrow().guide.clone().unwrap();
    let c = g.calibration.expect("calibrated");
    eprintln!("star calibration: ra {:.1} deg at {:.2} px/s, dec {:.1} deg at {:.2} px/s", c.ra_angle_deg, c.ra_rate_px_s, c.dec_angle_deg, c.dec_rate_px_s);
    // the simulated geometry: the guide camera's angle is 20 degrees, the rate 3.75 px/s at the guide speed; the axes are perpendicular
    let want = sim_calibration();
    assert!((c.ra_rate_px_s - want.ra_rate).abs() / want.ra_rate < 0.15, "ra rate {} against {}", c.ra_rate_px_s, want.ra_rate);
    assert!((c.dec_rate_px_s - want.dec_rate).abs() / want.dec_rate < 0.15, "dec rate {} against {}", c.dec_rate_px_s, want.dec_rate);
    assert!(((c.ra_angle_deg - 20.0).abs() < 10.0 || (c.ra_angle_deg + 160.0).abs() < 10.0), "ra angle {}", c.ra_angle_deg);
    assert!(g.calibrated && !c.restored);
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.guide.calibrated")));
    // it is kept in the box's settings, and the star guider guides with it
    let cfg = std::fs::read_to_string(d.join("cfg.json")).unwrap();
    assert!(cfg.contains("star_calibration") && cfg.contains("guide_camera"), "{cfg}");
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 40.0, "guiding with the calibration made here", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.pulses >= 3 && g.measured >= 100)).await;
    let rms = h.status.borrow().guide.as_ref().unwrap().rms_px.unwrap();
    assert!(rms < 1.2, "guiding with the calibration it made: rms {rms} px");
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_calibration_is_stopped_by_stop_and_by_a_dropped_camera_and_leaves_no_calibration() {
    let d = dir("calstop");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 20.0, "steps", |s| s.guide.as_ref().is_some_and(|g| g.calibrating.as_ref().is_some_and(|c| c.steps >= 1))).await;
    h.call(Command::StarGuideStop).await.unwrap();
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| (g.state, g.calibrated)), Some(("idle", false)));
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 20.0, "calibrating", |s| s.guide.as_ref().is_some_and(|g| g.state == "calibrating")).await;
    h.call(Command::SimGuideCameraDrop).await.unwrap();
    until(&h, 20.0, "the guide camera is gone", |s| s.guide_camera.is_none()).await;
    assert!(h.status.borrow().guide.is_none(), "no camera, no block");
    let _ = std::fs::remove_dir_all(&d);
}
