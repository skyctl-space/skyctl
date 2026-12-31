use super::super::*;

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-power-test-{name}-{}", std::process::id()));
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

/// The simulated camera open and a recording that runs for a long time (it is stopped by the test or by the rule).
async fn recording(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let t0 = Instant::now();
    loop {
        match h.call(Command::CaptureBursts { name: Some("power".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await {
            Ok(_) => return,
            Err(e) if e.contains("no frame received yet") && t0.elapsed().as_secs() < 15 => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(e) => panic!("starting the recording: {e}"),
        }
    }
}

async fn battery(h: &Handle, percent: f64, charging: bool, on_ac: bool) {
    h.call(Command::SimPower { battery_percent: Some(percent), charging, on_ac, undervoltage: false, input_v: None, can_sleep: true, has_lid: true, clear: false }).await.unwrap();
}

fn notices(h: &Handle) -> String { h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>().join(" | ") }

#[tokio::test]
async fn a_nearly_empty_battery_stops_and_flushes_a_recording_but_only_while_it_discharges() {
    let (h, dir) = engine("battery");
    recording(&h).await;
    until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
    // on the mains, at 3 percent, however many readings: nothing happens
    for _ in 0..5 { battery(&h, 3.0, true, true).await; }
    // a computer that reports 3 percent but is plugged in and not "charging" (a full-power adapter): still the mains
    for _ in 0..5 { battery(&h, 3.0, false, true).await; }
    assert_ne!(h.status.borrow().capture.state, "idle", "the mains protects the recording");
    // discharging above the level: nothing
    for _ in 0..5 { battery(&h, 40.0, false, false).await; }
    assert_ne!(h.status.borrow().capture.state, "idle");
    let warnings = notices(&h);
    assert!(!warnings.contains("flushed"), "{warnings}");
    // discharging at 4 percent: two readings are not enough, the third stops it
    battery(&h, 4.0, false, false).await;
    battery(&h, 4.0, false, false).await;
    assert_ne!(h.status.borrow().capture.state, "idle", "two readings are not enough");
    battery(&h, 4.0, false, false).await;
    until(&h, 20.0, "the recording is stopped", |s| s.capture.state == "idle").await;
    assert!(notices(&h).contains("stopped and flushed"), "{}", notices(&h));
    assert_eq!(h.status.borrow().power.low_battery_action, Some("stopped"));
    // plugged in again: the state clears, and a new fall can stop a new recording
    battery(&h, 4.0, true, true).await;
    assert_eq!(h.status.borrow().power.low_battery_action, None);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_low_battery_stop_can_be_switched_off_and_a_scheduled_power_off_is_cancelled_when_power_returns() {
    let (h, dir) = engine("battery-off");
    recording(&h).await;
    until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
    h.call(Command::SetPowerSettings { patch: json!({ "low_battery_stop": false }) }).await.unwrap();
    for _ in 0..6 { battery(&h, 2.0, false, false).await; }
    assert_ne!(h.status.borrow().capture.state, "idle", "switched off: the recording goes on");
    // switched on with a power-off: the stop, then the power-off is scheduled (20 s), and power coming back cancels it
    h.call(Command::SetPowerSettings { patch: json!({ "low_battery_stop": true, "low_battery_poweroff": true }) }).await.unwrap();
    for _ in 0..3 { battery(&h, 2.0, false, false).await; }
    until(&h, 20.0, "stopped", |s| s.capture.state == "idle").await;
    assert_eq!(h.status.borrow().power.low_battery_action, Some("poweroff"));
    assert!(notices(&h).contains("powers off in 20 seconds"));
    let before = power_offs_of(&dir);
    battery(&h, 2.0, true, true).await;
    assert_eq!(h.status.borrow().power.low_battery_action, None);
    assert!(notices(&h).contains("will not be powered off"), "{}", notices(&h));
    assert_eq!(power_offs_of(&dir), before, "nothing was powered off");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_battery_is_warned_about_at_15_and_10_percent_once_each() {
    let (h, dir) = engine("battery-warn");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    battery(&h, 30.0, false, false).await;
    assert!(!notices(&h).contains("The battery is at"));
    battery(&h, 15.0, false, false).await;
    battery(&h, 14.0, false, false).await;
    let n = h.status.borrow().notices.iter().filter(|n| n.text.contains("The battery is at 15%")).count();
    assert_eq!(n, 1, "once: {}", notices(&h));
    battery(&h, 10.0, false, false).await;
    assert!(notices(&h).contains("The battery is at 10%"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_under_voltage_is_said_once_per_episode_counted_and_can_stop_a_recording_when_asked() {
    let (h, dir) = engine("undervoltage");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let uv = |on: bool, v: Option<f64>| Command::SimPower { battery_percent: None, charging: false, on_ac: false, undervoltage: on, input_v: v, can_sleep: false, has_lid: false, clear: false };
    h.call(uv(true, Some(4.5))).await.unwrap();
    h.call(uv(true, Some(4.4))).await.unwrap();
    let p = h.status.borrow().power.clone();
    assert_eq!(p.undervoltage_events, 1, "one episode");
    assert_eq!(p.lowest_input_v, Some(4.4));
    assert!(p.pi.as_ref().is_some_and(|x| x.undervoltage_now));
    assert_eq!(h.status.borrow().notices.iter().filter(|n| n.text.contains("too weak")).count(), 1, "said once");
    h.call(uv(false, Some(5.1))).await.unwrap();
    h.call(uv(true, Some(4.6))).await.unwrap();
    assert_eq!(h.status.borrow().power.undervoltage_events, 2, "a new episode");
    h.call(uv(false, None)).await.unwrap();
    // the stop is off by default: a recording is not touched by an under-voltage
    recording(&h).await;
    until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
    h.call(uv(true, None)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    h.call(uv(true, None)).await.unwrap();
    assert_ne!(h.status.borrow().capture.state, "idle", "by default only a warning");
    // asked for: after a second of continuous under-voltage the recording is stopped and flushed
    h.call(Command::SetPowerSettings { patch: json!({ "undervoltage_stop_s": 1.0 }) }).await.unwrap();
    h.call(uv(false, None)).await.unwrap();
    h.call(uv(true, None)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1300)).await;
    h.call(uv(true, None)).await.unwrap();
    until(&h, 20.0, "stopped by the under-voltage", |s| s.capture.state == "idle").await;
    assert!(notices(&h).contains("as you asked"), "{}", notices(&h));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_computer_is_kept_awake_where_it_can_sleep_and_by_the_chosen_mode() {
    let (h, dir) = engine("awake");
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let hw = |can_sleep: bool, lid: bool| Command::SimPower { battery_percent: None, charging: false, on_ac: false, undervoltage: false, input_v: None, can_sleep, has_lid: lid, clear: false };
    // the default mode: only while something is busy
    h.call(hw(true, true)).await.unwrap();
    assert!(!h.status.borrow().power.awake_held, "idle: not held");
    recording(&h).await;
    until(&h, 20.0, "the recording runs", |s| s.capture.state != "idle").await;
    h.call(hw(true, true)).await.unwrap();
    assert!(h.status.borrow().power.awake_held, "recording on a machine that can sleep: held");
    // a Raspberry Pi: nothing could sleep, nothing is held, whatever the mode
    h.call(Command::SetPowerSettings { patch: json!({ "keep_awake": "always" }) }).await.unwrap();
    h.call(hw(false, false)).await.unwrap();
    assert!(!h.status.borrow().power.awake_held, "nothing to prevent");
    h.call(Command::CaptureStop).await.unwrap();
    // always: held even idle; never: released
    h.call(hw(true, false)).await.unwrap();
    assert!(h.status.borrow().power.awake_held, "always, on a machine without a lid that can sleep");
    h.call(Command::SetPowerSettings { patch: json!({ "keep_awake": "never" }) }).await.unwrap();
    assert!(!h.status.borrow().power.awake_held);
    // refusals
    assert!(h.call(Command::SetPowerSettings { patch: json!({ "keep_awake": "sometimes" }) }).await.is_err());
    assert!(h.call(Command::SetPowerSettings { patch: json!({ "nonsense": 1 }) }).await.unwrap_err().contains("not a power setting"));
    assert!(h.call(Command::SetPowerSettings { patch: json!({ "low_battery_percent": 0 }) }).await.is_err());
    // the hook is for the simulated camera only (the capture must have finished flushing before the camera closes)
    until(&h, 30.0, "the capture is idle", |s| s.capture.state == "idle").await;
    h.call(Command::CloseCamera).await.unwrap();
    assert!(h.call(hw(true, true)).await.unwrap_err().contains("simulated camera"));
    let _ = std::fs::remove_dir_all(dir);
}

/// The power-offs of THIS engine (its settings file is under `dir`): the process-wide counter also counts the engines of the tests beside this one.
fn power_offs_of(dir: &std::path::Path) -> usize { POWER_OFF_FROM.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|p| p.starts_with(dir)).count() }
