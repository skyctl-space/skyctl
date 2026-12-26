use super::super::*;

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-untilstop-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    (h, dir)
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn recording(frames: Option<u32>, format: &str) -> Command {
    Command::CaptureBursts { name: Some("iss".into()), frames, seconds: None, interval_s: None, bursts: None, format: Some(format.into()), on_full: None, home_when_done: true, until_stopped: true, filter: None }
}

/// Starts it, waiting for the simulated camera's first frame.
async fn record(h: &Handle) {
    let t0 = Instant::now();
    loop {
        match h.call(recording(None, "ser")).await {
            Ok(_) => return,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the recording: {e}"),
        }
    }
}

fn files(dir: &std::path::Path, ext: &str) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.path().is_dir() { todo.push(e.path()); } else if e.path().to_string_lossy().ends_with(ext) { out.push(e.path()); }
        }
    }
    out
}

/// One file that goes on until Stop: no goal, no end time, never resumed after a restart, and the stacker is told to leave it alone.
#[tokio::test]
async fn a_recording_until_stop_has_no_goal_and_ends_with_stop() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("stop");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(h.call(recording(Some(5), "ser")).await.unwrap_err().contains("takes no frames"));
    assert!(h.call(recording(None, "fits")).await.unwrap_err().contains("SER"));
    record(&h).await;
    until(&h, 30.0, "frames and the space left", |s| s.capture.done > 20 && s.capture.space_left_s.is_some() && s.capture.running_s.is_some()).await;
    {
        let s = h.status.borrow();
        assert!(s.capture.until_stopped);
        assert_eq!((s.capture.total, s.capture.eta_s, s.capture.home_when_done), (None, None, false));
    }
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 30.0, "saved", |s| s.capture.state == "idle").await;
    assert!(!h.status.borrow().capture.until_stopped);
    assert!(h.status.borrow().capture.full_stop.is_none());
    let t0 = Instant::now();
    while files(&dir, ".ser.ready").is_empty() && t0.elapsed().as_secs_f64() < 20.0 * test_slack() { tokio::time::sleep(Duration::from_millis(100)).await; }
    assert_eq!(files(&dir, ".ser").len(), 1);
    assert!(std::fs::read_to_string(&files(&dir, ".ser.ready")[0]).unwrap().contains("\"stack\":false"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The drive filling up is the expected end: the file is finished, nothing is an error, and the status says what was kept.
#[tokio::test]
async fn a_full_drive_ends_a_recording_until_stop_and_keeps_the_file() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir) = engine("full");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    record(&h).await;
    until(&h, 30.0, "frames", |s| s.capture.done > 5).await;
    crate::config::set(&dir.join("cfg.json"), "test_room_bytes", serde_json::json!(0)).unwrap();
    until(&h, 30.0, "the end at the full drive", |s| s.capture.state == "idle" && s.capture.full_stop.is_some()).await;
    let (full, error, early) = { let s = h.status.borrow(); (s.capture.full_stop.clone().unwrap(), s.error.clone(), s.capture.stopped_early.clone()) };
    assert_eq!((error, early), (None, None));
    let file = files(&dir, ".ser");
    assert_eq!(file.len(), 1);
    assert!(file[0].to_string_lossy().ends_with(&full.file), "{} {}", file[0].display(), full.file);
    let bytes = std::fs::read(&file[0]).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[38..42].try_into().unwrap()), full.frames, "the header counts every frame");
    let _ = std::fs::remove_dir_all(&dir);
}
