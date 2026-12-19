//! The automatic white balance survives a restart (2026-12-18: the picture came back grey after every restart, the gains were [1,1,1] until the
//! user touched the setting). The last gains are saved with the colour settings and given back to the camera they were measured with, only.

use super::super::*;

fn start(dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    std::fs::create_dir_all(dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

async fn open_and_name(h: &Handle) -> String {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(h, 15.0, "the camera", |s| s.camera.is_some()).await;
    let n = h.status.borrow().camera.as_ref().unwrap().name.clone();
    n
}

#[tokio::test]
async fn the_saved_automatic_gains_come_back_after_a_restart_for_their_camera_only() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = std::env::temp_dir().join(format!("skyctl-awb-restart-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (h, jh) = start(&dir);
    let name = open_and_name(&h).await;
    drop(h);
    jh.join().unwrap();
    // the settings of a session that ended with the gains measured: auto mode, [3.3, 1, 3.3], for this camera
    let colour = |cam: &str| serde_json::json!({ "mode": "auto", "r": 1.0, "b": 1.0, "applied": [3.3, 1.0, 3.3], "camera": cam });
    crate::config::set(&dir.join("cfg.json"), "colour", colour(&name)).unwrap();
    let (h, jh) = start(&dir);
    assert_eq!(h.status.borrow().colour.applied, [1.0; 3], "nothing before a camera is open");
    open_and_name(&h).await;
    until(&h, 15.0, "the saved gains", |s| s.colour.mode == "auto" && s.colour.applied == [3.3, 1.0, 3.3]).await;
    drop(h);
    jh.join().unwrap();
    // gains saved for another camera are never applied to this one
    crate::config::set(&dir.join("cfg.json"), "colour", colour("some other camera")).unwrap();
    let (h, jh) = start(&dir);
    open_and_name(&h).await;
    until(&h, 15.0, "a status after the camera opened", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    assert_eq!(h.status.borrow().colour.applied, [1.0; 3], "another camera's balance is not used");
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
