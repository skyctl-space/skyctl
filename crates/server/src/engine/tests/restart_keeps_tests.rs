//! #771: a restart of the service keeps the binning and the region, Still mode, "power off when done" and the tracker's anchor, and puts them back.
//! A restart here is a new engine on the same settings file (the engine of the run before is stopped first, as a package install stops it).

use super::super::*;

fn start(dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    std::fs::create_dir_all(dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

fn fresh(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skyctl-restart-keeps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

/// The restart: the engine stops (its last words are written) and a new one starts on the same files.
fn restart(h: Handle, jh: std::thread::JoinHandle<()>, dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    drop(h);
    jh.join().unwrap();
    start(dir)
}

async fn open(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    until(h, 15.0, "a first picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
}

fn has_notice(h: &Handle, key: &str) -> bool { h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some(key)) }

fn cfg(dir: &std::path::Path) -> serde_json::Map<String, Value> { crate::config::read(&dir.join("cfg.json")) }

#[tokio::test]
async fn binning_the_region_and_still_mode_come_back_after_a_restart() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("camera");
    let (h, jh) = start(&dir);
    open(&h).await;
    h.call(Command::SetBinning { bin: 2 }).await.unwrap();
    until(&h, 15.0, "a binned picture", |s| s.camera.as_ref().is_some_and(|c| c.binning == 2 && c.width > 0)).await;
    h.call(Command::SetRoi { fraction: Some(0.5), region: None }).await.unwrap();
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    let before = h.status.borrow().roi.clone().unwrap();
    assert!(before.width < before.sensor_width, "a region is set");
    let (h, jh) = restart(h, jh, &dir);
    // nothing is applied before a camera is open
    assert!(h.status.borrow().camera.is_none());
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    {
        let s = h.status.borrow();
        let cam = s.camera.as_ref().unwrap();
        assert_eq!(cam.binning, 2, "the binning is back");
        assert!(cam.manual_exposure, "Still mode is back");
        let r = s.roi.as_ref().unwrap();
        assert_eq!((r.x, r.y, r.width, r.height), (before.x, before.y, before.width, before.height), "the region is back");
    }
    // put back once: a person's change is then kept as the person made it (Video, full frame, unbinned), and the next restart keeps that
    h.call(Command::SetManualExposure { enabled: false }).await.unwrap();
    h.call(Command::SetBinning { bin: 1 }).await.unwrap();
    let (h, jh) = restart(h, jh, &dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    {
        let s = h.status.borrow();
        let cam = s.camera.as_ref().unwrap();
        assert_eq!(cam.binning, 1);
        assert!(!cam.manual_exposure);
        let r = s.roi.as_ref().unwrap();
        assert_eq!((r.width, r.height), (r.sensor_width, r.sensor_height));
    }
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn what_was_kept_for_another_camera_is_not_put_on_this_one() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("other-camera");
    let (h, jh) = start(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
    until(&h, 15.0, "a picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    h.call(Command::SetBinning { bin: 2 }).await.unwrap();
    h.call(Command::SetManualExposure { enabled: true }).await.unwrap();
    let (h, jh) = restart(h, jh, &dir);
    open(&h).await; // sim0, not sim_cooled
    {
        let s = h.status.borrow();
        let cam = s.camera.as_ref().unwrap();
        assert_eq!(cam.binning, 1, "another camera's binning is not used");
        assert!(!cam.manual_exposure);
    }
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn power_off_when_done_stays_armed_across_a_restart_and_says_so() {
    let dir = fresh("power");
    let (h, jh) = start(&dir);
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    until(&h, 5.0, "armed", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "armed")).await;
    let armed = cfg(&dir)["power_off_armed"]["armed_unix"].as_u64().expect("the record is on disk");
    let (h, jh) = restart(h, jh, &dir);
    until(&h, 10.0, "armed again", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "armed")).await;
    assert!(has_notice(&h, "notice.restart_power_off_still_armed"), "the restart says it");
    assert_eq!(cfg(&dir)["power_off_armed"]["armed_unix"].as_u64(), Some(armed), "the 24 hours do not start over");
    // switched off by the person: not armed after the next restart either
    h.call(Command::SetPowerOff { enabled: false }).await.unwrap();
    assert!(cfg(&dir).get("power_off_armed").is_none());
    let (h, jh) = restart(h, jh, &dir);
    open(&h).await;
    assert!(h.status.borrow().power_off.is_none());
    assert!(!has_notice(&h, "notice.restart_power_off_still_armed"));
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn power_off_is_not_kept_across_a_recording_or_after_its_day() {
    let dir = fresh("power-recording");
    std::fs::create_dir_all(&dir).unwrap();
    let now = unix_now();
    // armed while a recording was running (the restart stopped it): not armed, and it says why
    crate::config::set(&dir.join("cfg.json"), "power_off_armed", json!({ "armed_unix": now - 60, "recording": true })).unwrap();
    let (h, jh) = start(&dir);
    until(&h, 10.0, "the notice", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.restart_power_off_not_kept"))).await;
    assert!(h.status.borrow().power_off.is_none());
    assert!(cfg(&dir).get("power_off_armed").is_none());
    drop(h);
    jh.join().unwrap();
    // armed more than a day ago: the 24 hours are over, nothing is armed and nothing is said
    crate::config::set(&dir.join("cfg.json"), "power_off_armed", json!({ "armed_unix": now - 25 * 3600, "recording": false })).unwrap();
    let (h, jh) = start(&dir);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(h.status.borrow().power_off.is_none());
    assert!(h.status.borrow().notices.is_empty());
    assert!(cfg(&dir).get("power_off_armed").is_none());
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// What was restored is armed like any other: a recording that is stopped afterwards disarms it, and nothing powers off.
#[tokio::test]
async fn a_restored_power_off_is_still_cancelled_by_a_stopped_recording() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("power-stop");
    let (h, jh) = start(&dir);
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    let (h, jh) = restart(h, jh, &dir);
    until(&h, 10.0, "armed again", |s| s.power_off.is_some()).await;
    open(&h).await;
    h.call(Command::CaptureBursts { name: Some("restored".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    until(&h, 10.0, "recording", |s| s.capture.state != "idle").await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 15.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(h.status.borrow().power_off.is_none(), "a stopped recording disarms it");
    assert!(cfg(&dir).get("power_off_armed").is_none(), "and a restart does not bring it back");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!powered_off(&dir), "no power-off after a stop");
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_anchor_is_put_back_where_it_was_held() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("anchor");
    let (h, jh) = start(&dir);
    open(&h).await;
    let (w, ht) = { let s = h.status.borrow(); let c = s.camera.as_ref().unwrap(); (c.width as f64, c.height as f64) };
    let (ax, ay) = (w * 0.5, ht * 0.5);
    h.call(Command::StartTracking { mode: "anchor".into(), x: Some(ax), y: Some(ay), radius: None }).await.unwrap();
    until(&h, 10.0, "the anchor", |s| s.tracking.as_ref().is_some_and(|t| t.mode == "anchor")).await;
    // the record is written every 20 seconds
    let t0 = Instant::now();
    while cfg(&dir).get("resume").and_then(|r| r.get("anchor")).is_none() {
        assert!(t0.elapsed().as_secs_f64() < 40.0 * test_slack(), "the tracking record was not written");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    // the anchor follows its patch of the picture (the simulated Sun drifts 15 px a second), so the place kept is the one of the last save
    let kept = cfg(&dir)["resume"]["anchor"].clone();
    let (kx, ky) = (kept["x"].as_f64().unwrap(), kept["y"].as_f64().unwrap());
    assert!(kx > 0.0 && kx < w && ky > 0.0 && ky < ht, "the kept place is in the picture: {kx} {ky}");
    let (h, jh) = restart(h, jh, &dir);
    open(&h).await;
    until(&h, 20.0, "the anchor is back", |s| s.tracking.as_ref().is_some_and(|t| t.mode == "anchor")).await;
    {
        let s = h.status.borrow();
        let t = s.tracking.as_ref().unwrap();
        assert!((t.x - kx).abs() < 100.0 && (t.y - ky).abs() < 100.0, "at the place it held: {} {} against {kx} {ky}", t.x, t.y);
    }
    // stopped by the person: not put back by the next restart
    h.call(Command::StopTracking).await.unwrap();
    let (h, jh) = restart(h, jh, &dir);
    open(&h).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(h.status.borrow().tracking.is_none());
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A held place that is outside the picture (the frame is not the one it was held in) is not put back, and a notice says so.
#[tokio::test]
async fn an_anchor_outside_the_picture_is_not_put_back() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("anchor-outside");
    std::fs::create_dir_all(&dir).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    crate::config::set(&dir.join("cfg.json"), "resume", resume_to_json("anchor", None, None, Some((90_000.0, 10.0)), now)).unwrap();
    let (h, jh) = start(&dir);
    open(&h).await;
    until(&h, 20.0, "the notice", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.restart_held_place_outside_picture"))).await;
    assert!(h.status.borrow().tracking.is_none());
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

// ---- "power off when done" across a restart in the middle of a run that starts again by itself (#771, the owner's decision of 2026-12-31)

/// What a restart in the middle of a recording leaves: the arm (with a recording running), the plan of a short sequence, and auto-resume on or off.
fn seed_running(dir: &std::path::Path, auto_resume: bool, armed_ago_s: u64, bursts: u32) {
    std::fs::create_dir_all(dir).unwrap();
    let cfg = dir.join("cfg.json");
    let now = unix_now();
    crate::config::set(&cfg, "sequence_resume", json!({ "enabled": auto_resume, "delay_s": 0.5 })).unwrap();
    crate::config::set(&cfg, "power_off_armed", json!({ "armed_unix": now - armed_ago_s, "recording": true })).unwrap();
    let plan = crate::seqplan::Plan {
        version: crate::seqplan::new_version(),
        spec: ResumeSpec::Bursts { name: Some("armedrun".into()), frames: None, seconds: Some(0.5), interval_s: Some(1.0), bursts: Some(bursts), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None, until_stopped: false },
        lanes_dir: None, burst_no: 1, bursts_total: Some(bursts), started_unix: now - 600, last_burst_unix: now - 20, alive_unix: now - 20, resumes: vec![],
    };
    crate::seqplan::save(&crate::seqplan::path(&cfg), &plan).unwrap();
}

fn powered_off(dir: &std::path::Path) -> bool { POWER_OFF_FROM.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p.starts_with(dir)) }

async fn until_resumed(h: &Handle) { until(h, 30.0, "the run started again", |s| s.capture.last_resume.is_some() && s.capture.state != "idle").await; }

fn notice_text(h: &Handle, part: &str) -> bool { h.status.borrow().notices.iter().any(|n| n.text.contains(part)) }

#[tokio::test]
async fn a_restart_in_a_run_that_starts_again_and_finishes_powers_the_box_off() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("power-resumed-finish");
    seed_running(&dir, true, 600, 3);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "armed for the resumed run", |s| s.power_off.as_ref().is_some_and(|p| p.phase == "armed")).await;
    assert!(has_notice(&h, "notice.restart_power_off_armed_for_resume"), "the screen says the arm is still on");
    assert!(!powered_off(&dir), "nothing powers off for the restart itself");
    open(&h).await;
    until_resumed(&h).await;
    assert!(h.status.borrow().power_off.is_some(), "still armed while the resumed run goes");
    until(&h, 40.0, "the resumed run finished and the countdown began", |s| s.capture.state == "idle" && s.power_off.as_ref().is_some_and(|p| p.phase != "armed")).await;
    let t0 = Instant::now();
    while !powered_off(&dir) {
        assert!(t0.elapsed().as_secs_f64() < 30.0 * test_slack(), "the box never powered off");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(cfg(&dir).get("power_off_armed").is_none());
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_resumed_run_that_is_stopped_leaves_the_box_on_and_says_so() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("power-resumed-stop");
    seed_running(&dir, true, 600, 100);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "armed for the resumed run", |s| s.power_off.is_some()).await;
    open(&h).await;
    until_resumed(&h).await;
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 15.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(h.status.borrow().power_off.is_none(), "a stopped run disarms it");
    assert!(notice_text(&h, "stopped or failed before it finished by itself"), "and says why");
    assert!(cfg(&dir).get("power_off_armed").is_none(), "a restart does not bring it back");
    tokio::time::sleep(Duration::from_secs(4)).await; // longer than the countdown
    assert!(!powered_off(&dir));
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_resumed_run_whose_camera_drops_and_is_not_resumed_again_leaves_the_box_on() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("power-resumed-fail");
    seed_running(&dir, true, 600, 100);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "armed for the resumed run", |s| s.power_off.is_some()).await;
    open(&h).await;
    until_resumed(&h).await;
    h.call(Command::SimCameraDrop).await.unwrap(); // the camera drops: the sequence waits to start again, and the arm waits with it (ADR 0034, second addendum of 2026-12-31)
    assert!(h.status.borrow().power_off.is_some(), "kept while the run can start again");
    h.call(Command::CancelSequenceResume).await.unwrap(); // it does not start again: the run is given up
    until(&h, 15.0, "disarmed", |s| s.power_off.is_none()).await;
    until(&h, 10.0, "the notice", |s| s.notices.iter().any(|n| n.text.contains("stopped or failed before it finished by itself"))).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!powered_off(&dir));
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn without_auto_resume_the_arm_is_dropped_with_a_notice() {
    let dir = fresh("power-no-resume");
    seed_running(&dir, false, 600, 3);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "the notice", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.restart_power_off_not_kept"))).await;
    assert!(h.status.borrow().power_off.is_none());
    assert!(!has_notice(&h, "notice.restart_power_off_armed_for_resume"));
    assert!(cfg(&dir).get("power_off_armed").is_none(), "and a second restart does not bring it back");
    open(&h).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(h.status.borrow().capture.last_resume.is_none(), "nothing started again");
    assert!(!powered_off(&dir));
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A resume that is cancelled while it waits (here: the person's Cancel) takes the arm with it, and says so.
#[tokio::test]
async fn a_resume_that_is_cancelled_while_it_waits_drops_the_arm() {
    let dir = fresh("power-resume-cancelled");
    seed_running(&dir, true, 600, 100);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "armed for the resumed run", |s| s.power_off.is_some() && s.capture.resume_pending.is_some()).await;
    h.call(Command::CancelSequenceResume).await.unwrap();
    until(&h, 10.0, "the arm is dropped", |s| s.power_off.is_none()).await;
    assert!(has_notice(&h, "notice.restart_power_off_not_kept"));
    assert!(cfg(&dir).get("power_off_armed").is_none());
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// The 24 hours are counted from the first arm: a restart does not start them over, and they run out in the middle of the resumed run.
#[tokio::test]
async fn the_24_hours_running_out_during_a_resumed_run_leave_the_box_on() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("power-resumed-24h");
    seed_running(&dir, true, 24 * 3600 - 2, 100);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "armed for the resumed run", |s| s.power_off.is_some()).await;
    open(&h).await;
    until_resumed(&h).await;
    until(&h, 20.0, "the 24 hours ran out", |s| s.power_off.is_none()).await;
    assert!(notice_text(&h, "armed for 24 hours"));
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 15.0, "stopped", |s| s.capture.state == "idle").await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!powered_off(&dir));
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A clean restart (not a crash) in the middle of a recording keeps the arm on file: the shutdown ends the run but is not a stop by the person.
#[tokio::test]
async fn a_clean_restart_in_the_middle_of_a_recording_keeps_the_arm_for_the_run_that_starts_again() {
    let _turn = crate::engine::real_time_turn().await;
    let dir = fresh("power-clean-restart");
    std::fs::create_dir_all(&dir).unwrap();
    crate::config::set(&dir.join("cfg.json"), "sequence_resume", json!({ "enabled": true, "delay_s": 0.5 })).unwrap();
    let (h, jh) = start(&dir);
    open(&h).await;
    h.call(Command::SetPowerOff { enabled: true }).await.unwrap();
    h.call(Command::CaptureBursts { name: Some("armedrun".into()), frames: None, seconds: Some(0.5), interval_s: Some(1.0), bursts: Some(100), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    until(&h, 10.0, "recording", |s| s.capture.state != "idle").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (h, jh) = restart(h, jh, &dir);
    until(&h, 10.0, "armed for the resumed run", |s| s.power_off.is_some()).await;
    assert!(has_notice(&h, "notice.restart_power_off_armed_for_resume"));
    open(&h).await;
    until_resumed(&h).await;
    assert!(h.status.borrow().power_off.is_some());
    h.call(Command::CaptureStop).await.unwrap();
    until(&h, 15.0, "stopped", |s| s.capture.state == "idle").await;
    assert!(!powered_off(&dir));
    drop(h);
    jh.join().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
