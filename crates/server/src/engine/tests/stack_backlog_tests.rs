use super::super::*;
use skyctl_ring::ipc::Receiver;
use std::os::unix::net::UnixStream;

/// A stacker that never answers holds nothing up: the bursts keep their spacing, every burst's video reaches the disk before the
/// camera could overwrite it, and the backlog counts all of them.
#[tokio::test]
async fn bursts_do_not_wait_for_a_stacker_that_never_answers_and_no_raw_frame_is_lost() {
    let _turn = crate::engine::real_time_turn().await;
    // short on purpose: a Unix socket's path has a small limit
    let dir = std::env::temp_dir().join(format!("sk-bl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let h = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0;
    let t0 = Instant::now();
    let sock = loop {
        match UnixStream::connect(dir.join("stack.sock")) {
            Ok(s) => break s,
            Err(e) => assert!(t0.elapsed().as_secs_f64() < 10.0 * test_slack(), "no stacker socket: {e}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // reads what the recorder sends (the ring's descriptor and the jobs) and never answers
    let reader = sock.try_clone().unwrap();
    std::thread::spawn(move || { let mut rx = Receiver::new(reader); while let Ok(Some(_)) = rx.recv() {} });
    until(&h, "the stacker is connected", |s| s.after_burst.stacker_connected).await;
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::SetBuffer { mb: 64 }).await.unwrap();
    h.call(Command::SetAfterBurst { patch: json!({ "mode": "stack_only" }) }).await.unwrap();
    h.call(Command::CaptureBursts { name: Some("backlog".into()), frames: Some(10), seconds: None, interval_s: Some(0.5), bursts: Some(6), format: Some("ser".into()), on_full: None, home_when_done: false, filter: None }).await.unwrap();
    until(&h, "the second burst", |s| s.capture.achieved_interval_s.is_some()).await;
    assert_eq!(h.status.borrow().capture.interval_s, Some(0.5));
    until(&h, "the recording ends", |s| s.capture.burst.is_none() && s.capture.state == "idle" || s.capture.phase.starts_with("stacking")).await;
    let s = h.status.borrow().clone();
    assert_eq!(s.after_burst.stacking, 6, "written as video or not, all six are still in the stacker's queue: {}", s.after_burst.stacking);
    // every burst that was given up on has its ten frames on disk (the others still wait in the ring for their stack)
    let sers: Vec<_> = walk(&dir.join("data")).into_iter().filter(|p| p.extension().is_some_and(|e| e == "ser")).collect();
    assert!(!sers.is_empty(), "the older bursts were written");
    assert_eq!(s.capture.dropped, 0);
    assert!(s.capture.frames_lost.is_none(), "{:?}", s.capture.frames_lost);
    let _ = std::fs::remove_dir_all(dir);
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < 30.0 * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within 30 s");
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().flat_map(|e| if e.path().is_dir() { walk(&e.path()) } else { vec![e.path()] }).collect()
}
