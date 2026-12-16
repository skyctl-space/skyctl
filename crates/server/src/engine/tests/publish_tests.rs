use super::super::*;
use crate::power::ntp_test::STARTED_IN_PUBLISH;
use std::sync::atomic::Ordering;

/// `publish` builds the status and starts no process: the clock's answer (`timedatectl`) comes from the power sampler's thread, and a command
/// that needs it at once asks for it itself, outside `publish`.
#[tokio::test]
async fn publish_starts_no_process() {
    // the test sees what it is looking for: a process started by the thread that is inside `publish` is counted
    crate::power::ntp_test::IN_PUBLISH.with(|c| c.set(true));
    let _ = crate::power::read_ntp_synchronized();
    crate::power::ntp_test::IN_PUBLISH.with(|c| c.set(false));
    let before = STARTED_IN_PUBLISH.load(Ordering::SeqCst);
    assert!(before >= 1, "the counter counts a process started inside publish");

    let dir = std::env::temp_dir().join(format!("skyctl-publish-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    // every command ends with a publish, and the engine publishes by itself too: wait for several, the first long after the old one-minute rule
    let seq0 = h.status.borrow().seq;
    for _ in 0..3 { h.call(Command::SetEclipse { mode: None, trace: None }).await.unwrap(); }
    let t0 = Instant::now();
    while h.status.borrow().seq < seq0 + 3 {
        assert!(t0.elapsed().as_secs_f64() < 20.0 * test_slack(), "the engine publishes");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(STARTED_IN_PUBLISH.load(Ordering::SeqCst), before, "publish started a process");
    let _ = std::fs::remove_dir_all(&dir);
}
