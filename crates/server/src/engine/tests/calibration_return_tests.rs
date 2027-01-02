use super::super::*;
use skyctl_core::sim::SimSky;

fn jsonl_files(dir: &std::path::Path, want: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    fn find(d: &std::path::Path, want: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { find(&p, want, out) } else if p.file_name().is_some_and(|n| want(&n.to_string_lossy())) { out.push(p) }
        }
    }
    let mut files = Vec::new();
    find(dir, want, &mut files);
    files
}

fn lines_of(files: Vec<PathBuf>) -> Vec<Value> {
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>()).collect()
}

fn events_named(dir: &std::path::Path, name: &str) -> Vec<Value> {
    lines_of(jsonl_files(dir, &|n| n == "events.jsonl")).into_iter().filter(|v| v["event"] == name).collect()
}

fn session_lines(dir: &std::path::Path) -> Vec<Value> {
    lines_of(jsonl_files(dir, &|n| n.starts_with("session_") && n.ends_with(".jsonl")))
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

/// #434: a calibration whose target disappears (cloud over a planet) ends after a bounded time with a plain message and a
/// `calibration_failed` event, instead of waiting for ever; the mount is stopped and the message says the target was not back.
#[tokio::test]
async fn a_calibration_that_loses_its_target_ends_after_a_bounded_time_with_a_message() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let dir = std::env::temp_dir().join(format!("skyctl-callost-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    until(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    h.call(Command::Calibrate).await.unwrap();
    until(&h, 10.0, "the calibration runs", |s| s.guiding.state == "calibrating").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    h.call(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await.unwrap(); // the target is gone for good
    let lost_at = Instant::now();
    until(&h, 60.0, "the calibration ends", |s| s.guiding.state == "off").await;
    let waited = lost_at.elapsed().as_secs_f64();
    assert!(waited < 45.0, "the calibration waited {waited:.0} s without its target");
    let failed = events_named(&dir, "calibration_failed");
    assert_eq!(failed.len(), 1, "calibration_failed: {failed:?}");
    let why = failed[0]["detail"]["why"].as_str().unwrap_or("");
    assert!(why.contains("lost") && why.contains("not back"), "{why}");
    assert_eq!(failed[0]["detail"]["kept_calibration"], json!(false));
    let notes: String = h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>().join(" | ");
    assert!(notes.contains("lost"), "{notes}");
    assert!(h.status.borrow().guiding.calibration.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// #434: what counts as lost. A blink (a few seconds between measurements, even a few of them in a row) is ridden out; a calibration
/// that has been fed nothing for `CAL_LOST_LIMIT` is over, however the loss came about (a tracker that fails, one that is held, a model
/// that only predicts), and the limit is measured from the last measurement, not from a loss that may begin again and again.
#[test]
fn a_calibration_is_lost_only_after_the_limit_without_a_measurement() {
    let t0 = Instant::now();
    let at = |s: u64| t0 + Duration::from_secs(s);
    assert!(!calibration_blind(t0, at(5)), "a blink of 5 s");
    assert!(!calibration_blind(at(20), at(40)), "a measurement at 20 s restarts the count");
    // a flickering target: found for a frame every 10 s never adds up
    let mut fed = t0;
    for s in (10..200).step_by(10) {
        assert!(!calibration_blind(fed, at(s)), "flicker at {s} s");
        fed = at(s);
    }
    assert!(!calibration_blind(t0, t0 + CAL_LOST_LIMIT - Duration::from_millis(1)));
    assert!(calibration_blind(t0, t0 + CAL_LOST_LIMIT));
}

/// #437: setting the same rate again, or switching tracking on again with it, refreshes the time of the app's own record of the rate.
#[tokio::test]
async fn setting_the_same_rate_again_refreshes_the_time_of_the_rate_record() {
    let dir = std::env::temp_dir().join(format!("skyctl-rate-refresh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("cfg.json");
    let storage = Arc::new(Storage::load(cfg.clone(), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    until(&h, 10.0, "the mount", |s| s.mount.is_some()).await;
    let record_at = || crate::config::read(&cfg).get("mount_rates").and_then(|m| m.get("Simulated mount")).and_then(|r| r.get("at")).and_then(|a| a.as_i64());
    h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap();
    until(&h, 10.0, "the rate is recorded", |_| record_at().is_some()).await;
    let old = chrono::Utc::now().timestamp() - 3000;
    let _ = crate::config::set(&cfg, "mount_rates", json!({ "Simulated mount": { "rate": TrackingRate::Lunar, "at": old } }));
    h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.unwrap(); // the same rate again
    until(&h, 10.0, "the time of the record moves on", |_| record_at().is_some_and(|a| a > old + 2000)).await;
    // and tracking switched on again with it, after a stop
    h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
    let old2 = chrono::Utc::now().timestamp() - 3000;
    let _ = crate::config::set(&cfg, "mount_rates", json!({ "Simulated mount": { "rate": TrackingRate::Lunar, "at": old2 } }));
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(&h, 10.0, "the time moves on again", |_| record_at().is_some_and(|a| a > old2 + 2000)).await;
}

/// Every `event(...)` goes through the journal (ADR 0054): the engine's event is in the ring with a seq, the same line on the disk carries the
/// same seq and the epoch, the status says where the journal ends, and a client that was at the seq before gets that one event and no other.
#[tokio::test]
async fn an_engine_event_is_journalled_with_its_seq_and_the_disk_line_carries_it() {
    let dir = std::env::temp_dir().join(format!("skyctl-journal-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    // the box id is random, made once and kept in the settings file (never a serial number)
    assert!(h.journal.box_id().starts_with("b_"));
    assert_eq!(crate::config::read(&dir.join("cfg.json")).get("box_id").and_then(|v| v.as_str()), Some(h.journal.box_id()));
    let before = h.journal.head();
    h.call(Command::SetGuideParams { window_s: 10.0, deadband_px: 2.0, gain: 0.5, speed: 0.5, fast_speed: 0.9, fast_above_px: 20.0, pause_while_recording: Some(true) }).await.unwrap();
    let page = h.journal.since(before, 100);
    let mine: Vec<_> = page.events.iter().filter(|e| e["event"] == "guide_params_set").collect();
    assert_eq!(mine.len(), 1, "exactly the event that happened since the client's position: {:?}", page.events);
    assert!(page.gap.is_none());
    let seq = mine[0]["seq"].as_u64().unwrap();
    let mut s = Status::default();
    h.mark_stall(&mut s);
    assert!(s.event_head >= seq && s.epoch == h.journal.epoch() && s.server_time_unix_ms > 0);
    // the long memory: the disk line is the same event, with the same seq and epoch
    let t0 = Instant::now();
    loop {
        let disk = events_named(&dir, "guide_params_set");
        if let Some(l) = disk.first() {
            assert_eq!(l["seq"].as_u64(), Some(seq));
            assert_eq!(l["epoch"], h.journal.epoch());
            assert!(l.get("exposure_us").is_some() && l.get("mount_tracking").is_some(), "the disk format is as before, with seq and epoch added");
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "the event reached the disk");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The calibration through the real engine on the simulators: it moves out on both axes, brings the target back with equal and opposite
/// pulses, says so in the event log, and the mount is stopped at the end. While a recording runs the session log keeps writing the
/// tracker's position (the Saturn session of 2026-12-07 had none after 02:43).
#[tokio::test]
async fn the_calibration_returns_the_target_and_the_session_log_survives_a_recording() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let dir = std::env::temp_dir().join(format!("skyctl-calret-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    until(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    h.call(Command::SetSessionLog { enabled: true, frame_every_s: None }).await.unwrap();
    let before = sky.offset();
    h.call(Command::Calibrate).await.unwrap();
    until(&h, 120.0, "calibration finishes", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let after = sky.offset();
    let moved_back = ((after.x - before.x).powi(2) + (after.y - before.y).powi(2)).sqrt();
    assert!(moved_back < 25.0, "the simulated Sun ended {moved_back:.1} px from where the calibration began");
    let returning = events_named(&dir, "calibration_returning");
    let done = events_named(&dir, "calibration_done");
    assert_eq!(returning.len(), 1, "calibration_returning");
    assert_eq!(done.len(), 1, "calibration_done");
    assert_eq!(done[0]["detail"]["returned"], json!(true), "{}", done[0]);
    assert!(done[0]["detail"]["moved_px"][0].as_f64().unwrap() > 5.0);
    // the residual needs three pictures in the settling window: a slow machine may not have them, and then it is null (not measured), not wrong
    if let Some(r) = done[0]["detail"]["residual_px"].as_f64() { assert!(r < 25.0, "the target came back to within {r:.1} px"); }
    assert!(h.status.borrow().error.is_none(), "{:?}", h.status.borrow().error);

    // a recording runs: the session log still gets its line a second, with the tracker's position
    let n0 = session_lines(&dir).len();
    h.call(Command::CaptureBursts { name: Some("slog".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    // the log gets a line a second (the file is flushed every few lines): wait for three lines of the recording instead of timing six seconds
    let t_rec = Instant::now();
    loop {
        let during = session_lines(&dir).iter().skip(n0).filter(|l| l["capture"] != json!("idle")).count();
        if during >= 3 || t_rec.elapsed().as_secs_f64() > 60.0 * test_slack() { break; }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_ne!(h.status.borrow().capture.state, "idle");
    h.call(Command::SetSessionLog { enabled: false, frame_every_s: None }).await.unwrap(); // flushes
    let lines = session_lines(&dir);
    h.call(Command::CaptureStop).await.unwrap();
    let during: Vec<&Value> = lines.iter().skip(n0).filter(|l| l["capture"] != json!("idle")).collect();
    assert!(during.len() >= 3, "{} session lines during the recording", during.len());
    assert!(during.iter().all(|l| l["tracker"]["x"].as_f64().is_some()), "the tracker's position is missing in a line");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Pause corrections while recording" through the real engine on the simulators: with it on, no guide pulse starts while a burst is
/// being captured, the corrections come in the gaps, and the session log says which is which (`capturing`, `burst`). The status
/// counts both. Setting it persists, and the API field is optional (an older client keeps the setting).
#[tokio::test]
async fn pausing_corrections_while_recording_sends_them_between_bursts_and_the_session_log_says_so() {
    let _turn = crate::engine::real_time_turn().await; // at most two real-time tests at once (docs/project/development.md, Flaky tests)
    let dir = std::env::temp_dir().join(format!("skyctl-pause-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(&h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    until(&h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    h.call(Command::Calibrate).await.unwrap();
    until(&h, 120.0, "calibration finishes", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
    let gp = h.status.borrow().guide_params.clone();
    assert!(!gp.pause_while_recording, "off by default");
    let set = |pause: Option<bool>| Command::SetGuideParams { window_s: gp.window_s, deadband_px: gp.deadband_px, gain: gp.gain, speed: gp.speed, fast_speed: gp.fast_speed, fast_above_px: gp.fast_above_px, pause_while_recording: pause };
    h.call(set(Some(true))).await.unwrap();
    assert!(h.status.borrow().guide_params.pause_while_recording);
    h.call(set(None)).await.unwrap(); // a client that does not know the field leaves it alone
    assert!(h.status.borrow().guide_params.pause_while_recording);
    assert!(std::fs::read_to_string(dir.join("cfg.json")).unwrap().contains("\"pause_while_recording\": true"));
    h.call(Command::SetSessionLog { enabled: true, frame_every_s: None }).await.unwrap();
    h.call(Command::StartGuiding { center: false }).await.unwrap();
    // a push off the target now and then makes the guider work; bursts of 3 s every 12 s
    h.call(Command::CaptureBursts { name: Some("pause".into()), frames: None, seconds: Some(3.0), interval_s: Some(12.0), bursts: None, format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
    // push the Sun 25 px off the target every 6 s (at any moment of a burst or a gap) until a correction has been sent between bursts
    let t0 = Instant::now();
    let mut n = 0u32;
    while h.status.borrow().guiding.pulses_between < 1 || n < 4 {
        assert!(t0.elapsed().as_secs_f64() < 240.0 * test_slack(), "no correction was sent between bursts within {:.0} s", 240.0 * test_slack());
        sky.nudge(Vec2::new(if n % 2 == 0 { 25.0 } else { -25.0 }, 0.0));
        n += 1;
        tokio::time::sleep(Duration::from_secs(6)).await;
    }
    let st = h.status.borrow().guiding.clone();
    h.call(Command::SetSessionLog { enabled: false, frame_every_s: None }).await.unwrap(); // flushes
    h.call(Command::CaptureStop).await.unwrap();
    let pulses: Vec<Value> = session_lines(&dir).iter().flat_map(|l| l["pulses"].as_array().cloned().unwrap_or_default()).collect();
    assert!(pulses.iter().all(|p| p["capturing"].is_boolean()), "every pulse says whether frames were captured: {pulses:?}");
    let started: Vec<&Value> = pulses.iter().filter(|p| p["p"].as_f64() != Some(0.0) || p["s"].as_f64() != Some(0.0)).collect();
    assert!(!started.is_empty(), "the guider sent no pulse in 75 s: {pulses:?}");
    assert!(started.iter().all(|p| p["capturing"] == json!(false)), "a pulse started while a burst was captured: {started:?}");
    assert!(started.iter().all(|p| p["burst"].as_u64().is_some()), "the burst number is logged");
    assert_eq!(st.pulses_capturing, 0, "counts {} {} {} {}", st.pulses_capturing, st.pulses_between, st.pulses_held, st.pulses_forced);
    assert!(st.pulses_between >= 1 && st.pulses_forced == 0, "counts {} {} {} {}", st.pulses_capturing, st.pulses_between, st.pulses_held, st.pulses_forced);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The setting "real-length pulses" (issue #540): off by default and absent from the status then, kept in the settings file, left alone by a
/// save of the other guiding numbers, and read again by a new engine. (What the pulses then are is the tracking crate's closed-loop tests; the
/// engine applies them over a USB link only, and the simulator has none.)
#[tokio::test]
async fn real_length_pulses_are_a_kept_setting_that_the_other_guiding_numbers_leave_alone() {
    let dir = std::env::temp_dir().join(format!("skyctl-realpulses-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    {
        let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), SimSky::new());
        assert!(!h.status.borrow().guide_params.real_pulses, "off by default");
        h.call(Command::SetGuideRealPulses { enabled: true }).await.unwrap();
        assert!(h.status.borrow().guide_params.real_pulses);
        let gp = h.status.borrow().guide_params.clone();
        h.call(Command::SetGuideParams { window_s: gp.window_s, deadband_px: 4.0, gain: gp.gain, speed: gp.speed, fast_speed: gp.fast_speed, fast_above_px: gp.fast_above_px, pause_while_recording: None }).await.unwrap();
        assert!(h.status.borrow().guide_params.real_pulses, "a save of the other numbers turned it off");
        assert!(std::fs::read_to_string(dir.join("cfg.json")).unwrap().contains("\"real_pulses\": true"));
    }
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), SimSky::new());
    assert!(h.status.borrow().guide_params.real_pulses && h.status.borrow().guide_params.deadband_px == 4.0, "not read again at start");
    h.call(Command::SetGuideRealPulses { enabled: false }).await.unwrap();
    assert!(!h.status.borrow().guide_params.real_pulses);
    let _ = std::fs::remove_dir_all(&dir);
}
