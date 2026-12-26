use super::super::*;

fn engine() -> (Handle, std::path::PathBuf) {
    // one folder per call: the tests run side by side and each removes its own at the end
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("skyctl-roi-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    (h, dir)
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

async fn wait_size(h: &Handle, w: u32, ht: u32) -> bool {
    for _ in 0..(100.0 * test_slack()) as u32 {
        if h.status.borrow().camera.as_ref().map_or(false, |c| c.width == w && c.height == ht) { return true; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// Binning through the real engine and the simulator: the picture follows, the scale follows, the sensor stays the same size, tracking starts over,
/// and a binning the camera does not list is refused.
#[tokio::test]
async fn manual_exposure_takes_one_picture_per_trigger_and_not_continuously() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, dir) = engine();
    assert!(h.call(Command::Expose).await.unwrap_err().contains("no camera"));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(h.call(Command::Expose).await.unwrap_err().contains("exposing all the time"));
    let frames = |h: &Handle| h.status.borrow().camera.as_ref().map(|c| c.frames).unwrap_or(0);
    until(&h, 10.0, "a first picture (continuous by default)", |s| s.camera.as_ref().is_some_and(|c| c.frames > 0)).await;
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    // an exposure that was already running when the switch was made still lands: wait for the camera to be idle, then count
    until(&h, 10.0, "the running exposure is over", |s| s.camera.as_ref().is_some_and(|c| c.manual_exposure && !c.exposing)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let n = frames(&h);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(frames(&h), n, "nothing is exposed until asked");
    assert!(h.status.borrow().camera.as_ref().unwrap().manual_exposure);
    h.call(Command::Expose).await.unwrap();
    let t0 = Instant::now();
    while frames(&h) == n && t0.elapsed() < Duration::from_secs(5) { tokio::time::sleep(Duration::from_millis(50)).await; }
    assert_eq!(frames(&h), n + 1, "one picture for one trigger");
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(frames(&h), n + 1, "and then it stops again");
    // the picture of the last exposure can be saved, without exposing again
    let n_before = frames(&h);
    let first = h.call(Command::SaveLastExposure { format: None }).await.unwrap();
    assert_eq!(first["saved"], true, "the answer says it saved: {first}");
    let name = first["name"].as_str().unwrap().to_string();
    assert!(name.starts_with("exposure") && name.ends_with(".fits"), "and names the file: {name}");
    assert_eq!(frames(&h), n_before, "saving does not expose");
    // pressing Save again for the same exposure writes nothing and names the file that is there (#675)
    let again = h.call(Command::SaveLastExposure { format: None }).await.unwrap();
    assert_eq!(again["already_saved"], true, "{again}");
    assert_eq!(again["name"].as_str(), Some(name.as_str()));
    fn count(d: &std::path::Path) -> usize { std::fs::read_dir(d).map(|rd| rd.flatten().map(|e| { let p = e.path(); if p.is_dir() { count(&p) } else if p.extension().is_some_and(|x| x == "fits") && p.to_string_lossy().contains("exposure") { 1 } else { 0 } }).sum()).unwrap_or(0) }
    assert_eq!(count(&dir), 1, "one file, not two");
    // a new exposure can be saved again
    h.call(Command::Expose).await.unwrap();
    until(&h, 10.0, "the second exposure", |s| s.camera.as_ref().is_some_and(|c| c.frames > n_before && !c.exposing)).await;
    let third = h.call(Command::SaveLastExposure { format: None }).await.unwrap();
    assert_eq!(third["saved"], true, "{third}");
    assert_ne!(third["name"].as_str(), Some(name.as_str()));
    let mut found = false;
    fn walk(d: &std::path::Path, found: &mut bool) { if let Ok(rd) = std::fs::read_dir(d) { for e in rd.flatten() { let p = e.path(); if p.is_dir() { walk(&p, found) } else if p.extension().is_some_and(|x| x == "fits") && p.to_string_lossy().contains("exposure") { *found = true } } } }
    walk(&dir, &mut found);
    assert!(found, "a FITS file of the exposure is on disk");
    assert!(!h.status.borrow().camera.as_ref().unwrap().exposing);
    h.call(Command::SetManualExposure { enabled: false }).await.unwrap();
    until(&h, 10.0, "continuous again", |s| s.camera.as_ref().is_some_and(|c| c.frames > n + 1)).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn binning_changes_the_picture_and_the_scale_and_is_refused_when_not_listed() {
    let (h, dir) = engine();
    assert!(h.call(Command::SetBinning { bin: 2 }).await.unwrap_err().contains("no camera"));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(2800.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await.unwrap();
    assert!(wait_size(&h, 1280, 960).await);
    let scale1 = h.status.borrow().optics.scale_arcsec_per_px.unwrap();
    assert_eq!(h.status.borrow().camera.as_ref().unwrap().binning_modes, vec![1, 2, 4]);
    assert!(h.call(Command::SetBinning { bin: 3 }).await.unwrap_err().contains("not available"));
    h.call(Command::SetBinning { bin: 2 }).await.unwrap();
    assert!(wait_size(&h, 640, 480).await, "the picture is half the size");
    {
        let s = h.status.borrow();
        assert_eq!(s.camera.as_ref().unwrap().binning, 2);
        assert!((s.optics.scale_arcsec_per_px.unwrap() / scale1 - 2.0).abs() < 1e-6, "twice the arcseconds per pixel");
        let roi = s.roi.as_ref().unwrap();
        assert_eq!((roi.width, roi.height, roi.sensor_width, roi.sensor_height), (1280, 960, 1280, 960), "regions stay in sensor pixels");
    }
    h.call(Command::SetBinning { bin: 1 }).await.unwrap();
    assert!(wait_size(&h, 1280, 960).await);
    assert!((h.status.borrow().optics.scale_arcsec_per_px.unwrap() - scale1).abs() < 1e-9);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_analysis_keeps_to_a_quarter_of_the_engines_time_on_huge_frames() {
    assert_eq!(analysis_gap(0.0, 61_000_000), Duration::from_millis(100), "no measurement yet");
    assert_eq!(analysis_gap(f64::NAN, 61_000_000), Duration::from_millis(100));
    assert_eq!(analysis_gap(8.0, 61_000_000), Duration::from_millis(100), "a planetary camera: 10 a second as before");
    assert_eq!(analysis_gap(900.0, 2_000_000), Duration::from_millis(100), "a frame of 12 MP or less is never slowed, however long the analysis took (a debug build)");
    assert_eq!(analysis_gap(250.0, 61_000_000), Duration::from_millis(1000), "61 MP on a fast computer");
    assert_eq!(analysis_gap(1000.0, 61_000_000), Duration::from_millis(4000), "61 MP on a Pi");
    assert_eq!(analysis_gap(60_000.0, 61_000_000), Duration::from_secs(5), "never more than 5 s");
}

/// Read modes through the real engine and the simulator: the select is in the status, a change is remembered per camera and applied when the camera opens again, a camera
/// with one mode or none refuses, and a recording refuses it.
#[tokio::test]
async fn the_read_mode_is_listed_changed_remembered_and_refused_while_recording() {
    let (h, dir) = engine();
    assert!(h.call(Command::SetReadMode { index: 1 }).await.unwrap_err().contains("no camera"));
    // a camera with no read mode lists no choice
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(h.status.borrow().camera.as_ref().unwrap().choices.is_empty());
    assert!(h.call(Command::SetReadMode { index: 1 }).await.unwrap_err().contains("no other read mode"));
    // one mode: listed (the page greys it), nothing to choose
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_osc".into() }).await.unwrap();
    {
        let s = h.status.borrow();
        let c = &s.camera.as_ref().unwrap().choices;
        assert_eq!((c.len(), c[0].id.as_str(), c[0].options.len()), (1, "read_mode", 1));
    }
    assert!(h.call(Command::SetReadMode { index: 1 }).await.unwrap_err().contains("no other read mode"));
    // two modes
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    {
        let s = h.status.borrow();
        let c = &s.camera.as_ref().unwrap().choices[0];
        assert_eq!((c.options.clone(), c.value), (vec!["Standard".to_string(), "Low noise".to_string()], 0));
    }
    assert!(h.call(Command::SetReadMode { index: 5 }).await.is_err());
    h.call(Command::SetReadMode { index: 1 }).await.unwrap();
    assert_eq!(h.status.borrow().camera.as_ref().unwrap().choices[0].value, 1);
    // remembered for this camera and applied again at the next open
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    assert_eq!(h.status.borrow().camera.as_ref().unwrap().choices[0].value, 1);
    // not while a recording runs
    assert!(wait_size(&h, 1280, 960).await, "a recording starts only once a frame has arrived");
    // the start must be accepted (not swallowed) and the recording too long to end first; the refusal comes from the engine's own job state, the same call as for the binning
    h.call(Command::CaptureBursts { name: None, frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: None, on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.expect("the recording starts");
    let err = h.call(Command::SetReadMode { index: 0 }).await.unwrap_err();
    assert!(err.contains("capture is running"), "{err}");
    assert_eq!(h.status.borrow().camera.as_ref().unwrap().choices[0].value, 1);
    h.call(Command::CaptureStop).await.ok();
    let _ = std::fs::remove_dir_all(dir);
}

/// A custom region through the real engine and the simulator: refusals with reasons, the effective (rounded) region in the answer and in
/// `status.roi`, the picture size following it, and tracking starting over.
#[tokio::test]
async fn a_custom_region_is_rounded_applied_and_resets_tracking() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let (h, dir) = engine();
    assert!(h.call(Command::SetRoi { fraction: None, region: Some(skyctl_core::Roi { x: 0, y: 0, width: 640, height: 480 }) }).await.unwrap_err().contains("no camera"));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(wait_size(&h, 1280, 960).await);
    let lim = h.status.borrow().roi.as_ref().expect("the simulator supports regions").limits;
    assert_eq!((lim.step_w, lim.min_w), (4, 64));
    let r = |x, y, width, height| Some(skyctl_core::Roi { x, y, width, height });
    h.call(Command::StartTracking { mode: "anchor".into(), x: Some(640.0), y: Some(480.0), radius: None }).await.unwrap();
    let mut tracked = false;
    for _ in 0..60 {
        if h.status.borrow().tracking.is_some() { tracked = true; break; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(tracked, "tracking runs before the change");
    let e = h.call(Command::SetRoi { fraction: None, region: r(101, 51, 603, 401) }).await.unwrap();
    assert_eq!((e["x"].as_u64(), e["y"].as_u64(), e["width"].as_u64(), e["height"].as_u64()), (Some(102), Some(52), Some(600), Some(400)));
    assert!(wait_size(&h, 600, 400).await, "the picture is the region");
    {
        let st = h.status.borrow();
        let roi = st.roi.as_ref().unwrap();
        assert_eq!((roi.x, roi.y, roi.width, roi.height), (102, 52, 600, 400));
        assert!(st.tracking.is_none(), "tracking starts over");
    }
    for bad in [r(0, 0, 32, 32), r(1000, 0, 400, 400), r(0, 0, 2000, 400), r(0, 900, 400, 100)] {
        let err = h.call(Command::SetRoi { fraction: None, region: bad }).await.unwrap_err();
        assert!(err.contains("region"), "{err}");
    }
    assert!(h.call(Command::SetRoi { fraction: None, region: None }).await.is_err());
    // the centred presets still work, and full frame comes back
    h.call(Command::SetRoi { fraction: Some(0.5), region: None }).await.unwrap();
    assert!(wait_size(&h, 640, 480).await);
    h.call(Command::SetRoi { fraction: Some(1.0), region: None }).await.unwrap();
    assert!(wait_size(&h, 1280, 960).await);
    // not while a capture runs
    h.call(Command::CaptureBursts { name: None, frames: Some(2000), seconds: None, interval_s: None, bursts: Some(1), format: None, on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.ok();
    let err = h.call(Command::SetRoi { fraction: None, region: r(0, 0, 640, 480) }).await.unwrap_err();
    assert!(err.contains("capture is running"), "{err}");
    let _ = std::fs::remove_dir_all(dir);
}
