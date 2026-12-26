//! Issue #515: a job started in Still (long exposure) mode must not count the time the camera sat idle as a camera that stopped answering.

use super::super::*;
use skyctl_core::camera::CTRL_EXPOSURE_US;

/// Long enough that the camera only counts as failed after 12.4 s (twice the exposure and ten seconds), and longer than the engine's 1 s wait.
const EXPOSURE_US: f64 = 1_200_000.0;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let s = h.status.borrow();
    panic!("{what}: not within {secs} s (capture {} {}, error {:?})", s.capture.state, s.capture.phase, s.error);
}

/// An engine on the simulator, in Still mode, with a first picture already seen.
async fn still_camera(tag: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-still-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, 15.0, "a first picture", |s| s.camera.as_ref().is_some_and(|c| c.picture_ready)).await;
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: EXPOSURE_US }).await.unwrap();
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    (h, dir)
}

/// Single capture, darks, flats and a sequence, each on its own engine so that one idle wait serves all of them.
#[tokio::test]
async fn a_job_started_after_an_idle_still_mode_is_not_a_dead_camera() {
    let single = still_camera("single").await;
    let darks = still_camera("darks").await;
    let flats = still_camera("flats").await;
    let seq = still_camera("seq").await;
    // the age of the last picture IS the condition: past the limit for a camera that stopped answering
    tokio::time::sleep(Duration::from_secs_f64(EXPOSURE_US / 1e6 * 2.0 + 10.5)).await;
    let _turn = crate::engine::real_time_turn().await;
    flats.0.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the simulator's flat field
    single.0.call(Command::CaptureSingle { name: None, format: Some("fits".into()) }).await.unwrap();
    darks.0.call(Command::CaptureDarks { name: None, frames: Some(1) }).await.unwrap();
    flats.0.call(Command::CaptureFlats { name: None, frames: 1, level: Some(0.5) }).await.unwrap();
    seq.0.call(Command::CaptureBursts { name: None, frames: Some(2), seconds: None, interval_s: None, bursts: None, format: Some("fits".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    for (what, (h, dir)) in [("single", single), ("darks", darks), ("flats", flats), ("sequence", seq)] {
        until(&h, 40.0, what, |s| s.capture.state == "idle" || s.camera.is_none()).await;
        let s = h.status.borrow().clone();
        assert!(s.camera.is_some() && s.usb_trouble.is_none(), "{what}: the camera was given up on: {:?}", s.error);
        assert!(s.capture.last_file.is_some(), "{what}: nothing saved (phase {}, error {:?})", s.capture.phase, s.error);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The owner's report (2026-12-18): a switch Video -> Still -> Video made while the camera streams or an exposure is in flight is a plain switch:
/// no notice, the old work abandoned, the new mode running. With tracking on it is refused with one honest sentence and the mode stays what it was.
#[tokio::test]
async fn switching_mode_abandons_the_running_work_and_raises_no_notice() {
    let (h, dir) = still_camera("switch").await;
    h.call(Command::SetManualExposure { enabled: false }).await.unwrap(); // back to the stream
    until(&h, 15.0, "the stream is back", |s| s.camera.as_ref().is_some_and(|c| !c.manual_exposure && c.frames > 0)).await;
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    h.call(Command::Expose).await.unwrap();
    until(&h, 10.0, "an exposure in flight", |s| s.camera.as_ref().is_some_and(|c| c.exposing)).await;
    h.call(Command::SetManualExposure { enabled: false }).await.unwrap();
    let frames = |h: &Handle| h.status.borrow().camera.as_ref().map_or(0, |c| c.frames);
    let n = frames(&h);
    until(&h, 15.0, "video running again", |s| s.camera.as_ref().is_some_and(|c| !c.manual_exposure && !c.exposing && c.frames > n)).await;
    {
        let s = h.status.borrow();
        assert!(s.error.is_none() && s.notices.is_empty(), "no notice for a switch the user asked for: {:?} {:?}", s.error, s.notices.len());
    }
    // with the tracker on, Still is refused in one sentence and nothing changes
    h.call(Command::StartTracking { mode: "anchor".into(), x: Some(200.0), y: Some(200.0), radius: None }).await.unwrap();
    let e = h.call(Command::SetManualExposure { enabled: true }).await.unwrap_err();
    assert!(e.contains("Stop tracking first"), "{e}");
    assert!(!h.status.borrow().camera.as_ref().unwrap().manual_exposure);
    h.call(Command::StopTracking).await.unwrap();
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    assert!(h.status.borrow().camera.as_ref().unwrap().manual_exposure);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A single exposure with nobody watching must still become the picture: there is no next frame to bring it, so whoever looks later (the live view,
/// `/snapshot.jpg`, the star zoom) would see the picture from before it.
#[tokio::test]
async fn a_single_exposure_becomes_the_picture_with_nobody_watching() {
    let (mut h, dir) = still_camera("unwatched").await;
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 100_000.0 }).await.unwrap();
    h.preview.borrow_and_update();
    h.call(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await.unwrap();
    h.call(Command::Expose).await.unwrap();
    tokio::time::timeout(Duration::from_secs_f64(15.0 * test_slack()), h.preview.changed()).await.expect("no picture of the exposure").unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mount connected again is not shown where the one before it pointed (the live stack took that for its reference and started again by itself
/// at the first real read).
#[tokio::test]
async fn a_reconnected_mount_does_not_show_the_old_position() {
    let dir = std::env::temp_dir().join(format!("skyctl-still-repoint-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = skyctl_core::sim::SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    let ra = |s: &Status| s.mount.as_ref().and_then(|m| m.pointing.as_ref()).map(|p| p.ra_hours);
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    skyctl_mount::simulator::set_sim_pointing(&sky, 10.0, 10.0);
    until(&h, 30.0, "the moved position", |s| ra(s) == Some(10.0)).await;
    h.call(Command::DisconnectMount).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    assert_ne!(ra(&h.status.borrow()), Some(10.0), "the old mount's position is shown for the new one");
    until(&h, 30.0, "the new mount's position", |s| ra(s) == Some(15.8)).await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// A short exposure that arrives sooner after another frame than frames are analysed (100 ms) is still the picture: it is the only one there
/// will be, and Save, Plate solve and the histogram read it. Lost after a turn of the filter wheel now and then, and every time here.
#[tokio::test]
async fn a_short_exposure_right_after_another_is_still_kept() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = still_camera("quick").await;
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 1_000.0 }).await.unwrap();
    let analysed = |h: &Handle| h.status.borrow().camera.as_ref().map_or(0, |c| c.frames);
    for round in 1..=5 {
        h.call(Command::SetManualExposure { enabled: true }).await.unwrap(); // forgets the picture before
        let n = analysed(&h);
        h.call(Command::Expose).await.unwrap();
        until(&h, 10.0, "the exposure is over", |s| s.camera.as_ref().is_some_and(|c| !c.exposing)).await;
        let s = h.status.borrow().clone();
        assert!(s.camera.as_ref().is_some_and(|c| c.picture_ready), "exposure {round}: no picture was kept");
        assert!(analysed(&h) > n, "exposure {round}: the picture was not measured");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
