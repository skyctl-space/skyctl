use super::super::*;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

/// A camera that drops is USB trouble that was SEEN: counted per session and for the last hour, with an event. Nothing is reported before it happens.
#[tokio::test]
async fn a_camera_drop_is_counted_as_seen_usb_trouble() {
    let dir = std::env::temp_dir().join(format!("skyctl-usbtrouble-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    assert!(h.status.borrow().usb_trouble.is_none(), "nothing seen, nothing said");
    h.call(Command::SimCameraDrop).await.unwrap();
    let t = h.status.borrow().usb_trouble.clone().expect("the drop is counted");
    assert_eq!((t.camera_drops, t.camera_drops_hour, t.drive_losses), (1, 1, 0));
    assert!(t.last_at > 1_600_000_000 && t.last_what.contains("camera"), "{}", t.last_what);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    h.call(Command::SimCameraDrop).await.unwrap();
    let t = h.status.borrow().usb_trouble.clone().unwrap();
    assert_eq!((t.camera_drops, t.camera_drops_hour), (2, 2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Issue #95: a camera that drops takes tracking with it, says so, and the tracker starts again by itself once the camera is back.
#[tokio::test]
async fn tracking_comes_back_by_itself_after_a_camera_drop() {
    let dir = std::env::temp_dir().join(format!("skyctl-drop-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    let t0 = Instant::now();
    loop {
        match h.call(Command::StartTracking { mode: "sun_disc".into(), x: None, y: None, radius: None }).await {
            Ok(_) => break,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the tracker: {e}"),
        }
    }
    until(&h, 20.0, "tracking", |s| s.tracking.is_some()).await;
    h.call(Command::SimCameraDrop).await.unwrap();
    assert!(h.status.borrow().tracking.is_none(), "the drop stopped the tracker");
    assert!(h.status.borrow().camera.is_none());
    // the camera is connected again (by the reconnect loop on a real system): tracking follows without anyone asking
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    until(&h, 30.0, "tracking again", |s| s.tracking.is_some()).await;
    // a stop by the user is final
    h.call(Command::SimCameraDrop).await.unwrap();
    h.call(Command::StopTracking).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(h.status.borrow().tracking.is_none(), "a stopped tracker stays stopped");
}
