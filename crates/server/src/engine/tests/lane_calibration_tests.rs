use super::super::*;
use skyctl_ring::ipc::{self, Receiver};
use std::os::unix::net::UnixStream;

/// A lane recording with a dark for the disc's exposure only, stacked many times over: no notice is pushed for any stack, and the
/// status says once per lane what its stacks get (docs/project/darks-per-lane, S1).
#[tokio::test]
async fn many_stacks_without_a_dark_are_one_verdict_per_lane_and_no_notices() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = std::env::temp_dir().join(format!("sk-ln-{}", std::process::id()));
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
    // a stacker that answers every burst with "done"
    let reader = sock.try_clone().unwrap();
    std::thread::spawn(move || {
        let mut rx = Receiver::new(reader);
        while let Ok(Some(m)) = rx.recv() {
            let Ok(v) = serde_json::from_slice::<Value>(&m) else { continue };
            if v["t"] == "burst" {
                let done = json!({ "t": "done", "id": v["id"], "ok": true, "output": "stack.fits", "kept": 1, "frames": v["count"], "seconds": 0.1, "scores": [] });
                let _ = ipc::send_text(&sock, &done.to_string(), None);
            }
        }
    });
    until(&h, "the stacker is connected", |s| s.after_burst.stacker_connected).await;
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(&h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::SetControl { id: CTRL_EXPOSURE_US.into(), value: 2000.0 }).await.unwrap();
    h.call(Command::CaptureDarks { name: None, frames: Some(5) }).await.unwrap();
    until(&h, "the dark is saved", |s| s.capture.state == "idle" && s.darks.available).await;
    h.call(Command::SetBuffer { mb: 64 }).await.unwrap();
    h.call(Command::SetAfterBurst { patch: json!({ "mode": "stack_only" }) }).await.unwrap();
    let lane = |name: &str, us: f64| LaneSpec { name: name.into(), exposure_us: us, gain: None, frames: Some(5), seconds: None, mask_disc: false, filter: None };
    let lanes = vec![lane("disc", 2000.0), lane("prominence", 16000.0)];
    h.call(Command::CaptureLanes { name: Some("lanes".into()), kind: None, cycle_interval_s: None, lanes, cycles: Some(6), format: Some("ser".into()), on_full: None, home_when_done: false }).await.unwrap();
    until(&h, "every stack is done", |s| s.capture.state == "idle" && s.after_burst.stacked >= 12).await;
    let s = h.status.borrow().clone();
    let got: Vec<_> = s.calibration.lanes.iter().map(|l| (l.lane.clone().unwrap(), l.dark.problem)).collect();
    assert_eq!(got, vec![("disc".to_string(), None), ("prominence".to_string(), Some("differs"))]);
    let repeated: Vec<_> = s.notices.iter().filter(|n| n.text.contains("without a dark")).collect();
    assert!(repeated.is_empty(), "no notice per stack: {:?}", repeated.iter().map(|n| &n.text).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(dir);
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, what: &str, f: F) {
    let t0 = Instant::now();
    while !f(&h.status.borrow()) {
        assert!(t0.elapsed().as_secs_f64() < 30.0 * test_slack(), "{what}: not within 30 s");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
