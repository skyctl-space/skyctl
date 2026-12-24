use super::super::*;

/// One run takes a dark for every exposure (and gain), saves a master each with its own settings, and puts the camera's back. A stopped run
/// keeps the finished ones, and the one it stopped in is filed under the exposure it was taken at.
#[tokio::test]
async fn a_dark_series_saves_one_master_per_exposure_and_puts_the_settings_back() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("ds").await;
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 3000.0 }).await.unwrap();
    h.call(Command::SetControl { id: "gain".into(), value: 100.0 }).await.unwrap();
    until(&h, "the camera's settings", |s| value(s, CTRL_EXPOSURE_US) == Some(3000.0) && value(s, "gain") == Some(100.0)).await;
    let item = |exposure_us: f64, gain: Option<f64>| DarkRequest { exposure_us, gain, frames: None };
    h.call(Command::CaptureDarkSeries { name: None, frames: Some(3), series: vec![item(1000.0, None), item(8000.0, Some(150.0))] }).await.unwrap();
    until(&h, "the series ends with the settings back", |s| s.capture.state == "idle" && value(s, CTRL_EXPOSURE_US) == Some(3000.0) && value(s, "gain") == Some(100.0)).await;
    assert_eq!(masters(&h).await, vec![(1000, 100), (8000, 150)]);

    // stopped in the second item
    h.call(Command::CaptureDarkSeries { name: None, frames: None, series: vec![DarkRequest { exposure_us: 2000.0, gain: None, frames: Some(3) }, DarkRequest { exposure_us: 5000.0, gain: None, frames: Some(500) }] }).await.unwrap();
    until(&h, "the second item with a few frames", |s| s.capture.calibration.as_ref().is_some_and(|c| c.series.as_ref().is_some_and(|x| x.index == 1) && c.done >= 10)).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, "stopped with the settings back", |s| s.capture.state == "idle" && value(s, CTRL_EXPOSURE_US) == Some(3000.0) && value(s, "gain") == Some(100.0)).await;
    assert_eq!(masters(&h).await, vec![(1000, 100), (2000, 100), (5000, 100), (8000, 150)]);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_empty_or_impossible_series_is_refused() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("dr").await;
    for series in [vec![], vec![DarkRequest { exposure_us: 0.0, gain: None, frames: None }]] {
        assert!(h.call(Command::CaptureDarkSeries { name: None, frames: None, series }).await.is_err());
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The masters of the library as (exposure us, gain), sorted: what the note of each says it was taken with.
async fn masters(h: &Handle) -> Vec<(i64, i64)> {
    let lib = h.call(Command::CalibrationLibrary).await.unwrap();
    let mut v: Vec<(i64, i64)> = lib["files"].as_array().unwrap().iter().filter(|f| f["kind"] == "dark").map(|f| (f["settings"]["exposure_us"].as_f64().unwrap() as i64, f["settings"]["gain"].as_f64().unwrap() as i64)).collect();
    v.sort();
    v
}

fn value(s: &Status, id: &str) -> Option<f64> {
    s.camera.as_ref()?.controls.iter().find(|c| c.id == id).map(|c| c.value)
}

async fn engine(tag: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("sk-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let h = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0;
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    (h, dir)
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, what: &str, f: F) {
    let t0 = Instant::now();
    while !f(&h.status.borrow()) {
        assert!(t0.elapsed().as_secs_f64() < 30.0 * test_slack(), "{what}: not within 30 s: {:?}", h.status.borrow().error);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
