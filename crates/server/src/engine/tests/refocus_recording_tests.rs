use super::super::*;
use super::super::refocus::tests::{TEST_BURSTS, TEST_MINUTE_MS, TEST_POINTS};
use std::sync::atomic::Ordering;

// Refocus during a recording (D7), played on the simulators with one "minute" of a second and a three-point run, so that "every 5 minutes" is 5 s.
// The hold-back rules, the softer trigger and the failure counting are proven without the engine in `refocus::tests`.

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-refocus-rec-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    (spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default())).0, dir)
}

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let s = h.status.borrow();
    panic!("{what}: not within {secs} s; capture {:?}, refocus {:?}, notices {:?}", s.capture.state, s.focuser.as_ref().map(|f| (f.refocus.state, f.refocus.hold)), s.notices.iter().map(|n| n.key.clone()).collect::<Vec<_>>());
}

fn bursts(n: u32) -> Command {
    Command::CaptureBursts { name: Some("rf".into()), frames: None, seconds: Some(1.0), interval_s: Some(3.0), bursts: Some(n), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }
}

async fn rig(name: &str) -> (Handle, std::path::PathBuf, tokio::sync::MutexGuard<'static, ()>) {
    TEST_MINUTE_MS.store(1000, Ordering::Relaxed);
    TEST_POINTS.store(3, Ordering::Relaxed);
    TEST_BURSTS.store(1, Ordering::Relaxed);
    let (h, dir) = engine(name);
    let t0 = Instant::now();
    loop {
        match h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await {
            Ok(_) => break,
            Err(e) if e.contains("still writing") && t0.elapsed().as_secs() < 20 => tokio::time::sleep(Duration::from_millis(100)).await,
            Err(e) => panic!("opening the camera: {e}"),
        }
    }
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let g = crate::seq_tests::FOCUS_TURN.lock().await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    h.call(Command::FocuserMove { to: Some(4290), by: None }).await.unwrap();
    until(&h, 20.0, "the focuser is there", |s| s.focuser.as_ref().is_some_and(|f| f.position == 4290 && !f.moving)).await;
    until(&h, 20.0, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    (h, dir, g)
}

fn notes(dir: &std::path::Path) -> Vec<Value> {
    fn walk(d: &std::path::Path, out: &mut Vec<Value>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out); }
            else if p.extension().is_some_and(|x| x == "json") {
                if let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.get("details").cloned()).filter(|d| d.get("burst").is_some()) { out.push(v); }
            }
        }
    }
    let mut v = vec![];
    walk(&dir.join("data"), &mut v);
    v.sort_by_key(|v| v["burst"].as_u64());
    v
}

/// Every N minutes: between two bursts the recording is paused (its plan kept), the Refocus runs, the recording goes on with the next burst number, and
/// no burst was cut.
#[tokio::test]
async fn the_interval_refocuses_between_two_bursts_pauses_the_recording_and_resumes_it_without_cutting_a_burst() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir, _g) = rig("interval").await;
    assert_eq!(h.status.borrow().focuser.as_ref().unwrap().refocus.state, "off", "off by default");
    assert!(h.call(Command::SetRefocusRecording { enabled: None, trigger: Some("hourly".into()), interval_min: None, softer_pct: None, try_now: None }).await.is_err());
    assert!(h.call(Command::SetRefocusRecording { enabled: None, trigger: None, interval_min: Some(1), softer_pct: None, try_now: None }).await.is_err());
    h.call(Command::SetRefocusRecording { enabled: Some(true), trigger: Some("interval".into()), interval_min: Some(5), softer_pct: None, try_now: None }).await.unwrap();
    assert_eq!(h.status.borrow().focuser.as_ref().unwrap().refocus.state, "idle", "on, no recording");
    h.call(bursts(30)).await.unwrap();
    until(&h, 10.0, "waiting with a time", |s| s.focuser.as_ref().is_some_and(|f| f.refocus.state == "waiting" && f.refocus.next_unix.is_some())).await;
    until(&h, 30.0, "the recording paused for the refocus", |s| s.capture.paused && s.capture.paused_reason.as_deref() == Some("paused for refocus")).await;
    let (burst_at_pause, running) = { let s = h.status.borrow(); (s.capture.burst, s.focuser.as_ref().unwrap().refocus.state) };
    assert_eq!(running, "running");
    until(&h, 90.0, "the Refocus ran", |s| s.focuser.as_ref().and_then(|f| f.autofocus.as_ref()).is_some_and(|a| a.mode == "refocus")).await;
    until(&h, 120.0, "the recording is back", |s| !s.capture.paused && s.capture.state != "idle" && s.notices.iter().any(|n| n.key.as_deref().is_some_and(|k| k.starts_with("notice.refocus_recording_")))).await;
    until(&h, 30.0, "a burst after it", |s| s.capture.burst.is_some_and(|b| Some(b) > burst_at_pause)).await;
    {
        let s = h.status.borrow();
        let f = s.focuser.as_ref().unwrap();
        assert!(f.refocus.last.is_some(), "what it did is kept for the tab");
        assert!(f.autofocus.as_ref().is_some_and(|a| a.mode == "refocus" && !a.after_flip), "the careful run, not a Find focus");
    }
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 30.0, "stopped", |s| s.capture.state == "idle").await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let n = notes(&dir);
    assert!(n.len() >= 2, "{n:?}");
    let numbers: Vec<u64> = n.iter().map(|v| v["burst"].as_u64().unwrap()).collect();
    let mut sorted = numbers.clone();
    sorted.dedup();
    assert_eq!(numbers, sorted, "no burst number twice");
    // the bursts before the pause were whole: none was stopped early (the last one is the Stop's)
    for v in &n[..n.len() - 1] { assert!(v["stopped_early"].is_null(), "a burst was cut: {v:?}"); }
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// When only the last two bursts remain it does not run, and says so once; the recording is never paused.
#[tokio::test]
async fn it_does_not_run_when_only_the_last_bursts_remain() {
    let _turn = crate::engine::real_time_turn().await;
    let (h, dir, _g) = rig("last").await;
    h.call(Command::SetRefocusRecording { enabled: Some(true), trigger: Some("interval".into()), interval_min: Some(5), softer_pct: None, try_now: None }).await.unwrap();
    h.call(bursts(3)).await.unwrap();
    until(&h, 40.0, "said once that it skips", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.refocus_recording_skipped_last"))).await;
    until(&h, 40.0, "the recording is over", |s| s.capture.state == "idle").await;
    let s = h.status.borrow();
    assert_eq!(s.notices.iter().filter(|n| n.key.as_deref() == Some("notice.refocus_recording_skipped_last")).count(), 1);
    assert!(!s.notices.iter().any(|n| n.key.as_deref().is_some_and(|k| k.starts_with("notice.refocus_recording_moved") || k.starts_with("notice.refocus_recording_kept"))), "it never ran");
    drop(s);
    assert_eq!(notes(&dir).len(), 3, "all three bursts were taken, none cut");
    h.call(Command::CloseFocuser).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Off, it never touches a recording; the setting is kept like the other focus settings.
#[tokio::test]
async fn the_setting_is_kept_and_off_never_touches_a_recording() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = std::env::temp_dir().join(format!("skyctl-refocus-rec-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::config::set(&dir.join("cfg.json"), "refocus_recording", json!({ "enabled": true, "trigger": "softer", "interval_min": 90, "softer_pct": 25 })).unwrap();
    let p = refocus::Periodic::load(&dir.join("cfg.json"));
    assert!(p.settings.enabled && p.settings.trigger == refocus::Trigger::Softer && p.settings.interval_min == 90 && p.settings.softer_pct == 25);
    let fresh = refocus::Periodic::load(&dir.join("none.json"));
    assert!(!fresh.settings.enabled && fresh.settings.interval_min == 60 && fresh.settings.softer_pct == 15, "off, 60 minutes, 15 percent by default");
    let _ = std::fs::remove_dir_all(&dir);
}
