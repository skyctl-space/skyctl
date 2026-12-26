//! The second camera (ADR 0083, slice G3): a guide camera on the simulators beside the main one.
use super::super::*;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-guidecam-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn engine_in(d: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

const SIM: (&str, &str) = ("simulator-guide", "simg0");

async fn connect_guide(h: &Handle) {
    h.call(Command::GuideCameraConnect { driver: SIM.0.into(), id: SIM.1.into() }).await.unwrap();
    h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: None, pixel_um: None }).await.unwrap();
}

#[tokio::test]
async fn without_a_guide_camera_the_status_has_no_guide_block_and_the_main_list_is_unchanged() {
    let d = dir("none");
    let (h, _jh) = engine_in(&d);
    let v = serde_json::to_value(h.status_now()).unwrap();
    assert!(v.get("guide_camera").is_none(), "no guide camera, no block");
    let list = h.call(Command::ListCameras).await.unwrap().to_string();
    assert!(!list.contains("guide"), "the guide camera is not in the main list: {list}");
    let g = h.call(Command::GuideCameraList).await.unwrap().to_string();
    assert!(g.contains("Simulated guide camera") && !g.contains("Simulated solar camera"), "{g}");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_guide_camera_loops_serves_a_picture_and_keeps_its_optics_and_nothing_reaches_the_sun_path() {
    let d = dir("loop");
    let (h, _jh) = engine_in(&d);
    connect_guide(&h).await;
    h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(240.0), pixel_um: Some(3.75) }).await.unwrap();
    until(&h, 20.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 5)).await;
    let g = h.status.borrow().guide_camera.clone().unwrap();
    assert_eq!((g.name.as_str(), g.focal_mm, g.pixel_um), ("Simulated guide camera", Some(240.0), Some(3.75)));
    assert!((g.scale_arcsec_px.unwrap() - 3.22).abs() < 0.01, "{:?}", g.scale_arcsec_px);
    assert!(h.guide_preview.borrow().as_ref().is_some_and(|j| j.starts_with(&[0xff, 0xd8])), "a JPEG for /guide.jpg");
    // the guide frames went nowhere else: no main picture, no Sun, no tracker, nothing recorded
    {
        let s = h.status.borrow();
        assert!(s.camera.is_none() && s.sun.is_none() && s.tracking.is_none(), "the Sun path saw nothing");
        assert_eq!(s.capture.state, "idle");
    }
    assert!(h.preview.borrow().is_none(), "the live view got no guide frame");
    // bad values are refused with their reason
    assert!(h.call(Command::GuideCameraSettings { exposure_s: Some(60.0), gain: None, binning: None, focal_mm: None, pixel_um: None }).await.is_err());
    assert!(h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: Some(3), focal_mm: None, pixel_um: None }).await.is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn one_camera_cannot_hold_both_roles() {
    let d = dir("roles");
    let (h, _jh) = engine_in(&d);
    // the main camera holds sim0: the guide role refuses it, and lists it as in use
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let e = h.call(Command::GuideCameraConnect { driver: "simulator".into(), id: "sim0".into() }).await.unwrap_err();
    assert!(e.contains("main camera"), "{e}");
    // the guide role holds the simulated guide camera: the main role refuses it
    connect_guide(&h).await;
    let e = h.call(Command::OpenCamera { driver: SIM.0.into(), id: SIM.1.into() }).await.unwrap_err();
    assert!(e.contains("guide camera"), "{e}");
    let g = h.call(Command::GuideCameraList).await.unwrap();
    assert!(g.as_array().unwrap().iter().any(|c| c["id"] == SIM.1 && c["in_use_as"] == "guide"), "{g}");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_guide_camera_that_drops_never_stops_a_recording_and_comes_back_by_itself() {
    let d = dir("drop");
    let (h, _jh) = engine_in(&d);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 20.0, "a main frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    connect_guide(&h).await;
    until(&h, 20.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 2)).await;
    h.call(Command::CaptureBursts { name: Some("guidedrop".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    until(&h, 20.0, "recording", |s| s.capture.state != "idle" && s.capture.done >= 3).await;
    let before = h.status.borrow().capture.done;
    h.call(Command::SimGuideCameraDrop).await.unwrap();
    until(&h, 20.0, "the guide camera is gone", |s| s.guide_camera.is_none()).await;
    until(&h, 20.0, "the recording goes on", |s| s.capture.done > before + 3).await;
    assert!(h.status.borrow().camera.is_some(), "the main camera is untouched");
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.guide_camera_lost")), "one notice says so");
    // it is looked for again by itself
    until(&h, 40.0, "the guide camera is back", |s| s.guide_camera.is_some()).await;
    assert_ne!(h.status.borrow().capture.state, "idle", "the recording was never stopped");
    h.call(Command::CaptureStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn the_guide_role_and_its_settings_are_remembered_across_a_restart() {
    let d = dir("restart");
    {
        let (h, jh) = engine_in(&d);
        connect_guide(&h).await;
        h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(400.0), pixel_um: Some(2.9) }).await.unwrap();
        drop(h);
        tokio::task::spawn_blocking(move || jh.join().unwrap()).await.unwrap();
    }
    let (h, _jh) = engine_in(&d);
    until(&h, 30.0, "the guide camera opens by itself", |s| s.guide_camera.is_some()).await;
    let g = h.status.borrow().guide_camera.clone().unwrap();
    assert_eq!((g.focal_mm, g.pixel_um), (Some(400.0), Some(2.9)));
    assert!((g.exposure_s - 0.1).abs() < 1e-6, "the exposure came back: {}", g.exposure_s);
    // a disconnection on purpose is forgotten
    h.call(Command::GuideCameraDisconnect).await.unwrap();
    assert!(h.status.borrow().guide_camera.is_none());
    let cfg = std::fs::read_to_string(d.join("cfg.json")).unwrap();
    assert!(cfg.contains("\"startup\": null") || cfg.contains("\"startup\":null"), "{cfg}");
    let _ = std::fs::remove_dir_all(&d);
}

/// With an off-axis guider the guide camera looks through the telescope: the setup's focal length with its reducer is the guide focal length.
#[tokio::test]
async fn an_off_axis_guider_guides_at_the_setups_focal_length() {
    let d = dir("oag");
    let (h, _jh) = engine_in(&d);
    connect_guide(&h).await;
    h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(240.0), pixel_um: Some(3.75) }).await.unwrap();
    let setup = |guiding: &str| Command::SaveSetup { name: "C11".into(), body: serde_json::json!({ "focal_length_mm": 2800.0, "focal_multiplier": 0.7, "guiding": guiding }) };
    h.call(Command::SetOptics { focal_length_mm: Some(2800.0), focal_multiplier: 0.7, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(setup("oag")).await.unwrap();
    until(&h, 20.0, "the setup's focal length", |s| s.guide_camera.as_ref().is_some_and(|g| g.focal_from_setup && g.focal_mm.is_some_and(|f| (f - 1960.0).abs() < 1e-6))).await;
    assert!((h.status.borrow().guide_camera.as_ref().unwrap().scale_arcsec_px.unwrap() - 0.39).abs() < 0.01);
    // back to a guide scope: the camera's own entry is what it was
    h.call(setup("guide_scope")).await.unwrap();
    until(&h, 20.0, "the guide scope again", |s| s.guide_camera.as_ref().is_some_and(|g| !g.focal_from_setup && g.focal_mm == Some(240.0))).await;
    let _ = std::fs::remove_dir_all(&d);
}
