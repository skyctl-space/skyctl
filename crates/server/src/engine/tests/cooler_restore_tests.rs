use super::super::*;
use super::super::cooler_restore::is_service_restart;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s");
}

fn dir_for(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skyctl-cooler-restore-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(dir: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

/// Stops the engine the way the service stops (its last handle goes away: the engine shuts down and writes its stop record) and waits for it.
fn stop(h: Handle, jh: std::thread::JoinHandle<()>) {
    drop(h);
    jh.join().unwrap();
}

fn cooler(h: &Handle) -> (bool, Option<f64>) {
    h.status.borrow().camera.as_ref().map(|c| (c.cooler.on, c.cooler.target_c)).unwrap()
}

async fn open_cooled(h: &Handle) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await.unwrap();
}

async fn switch(h: &Handle, on: bool, target_c: Option<f64>) {
    h.call(Command::SetCooler { req: skyctl_core::CoolerRequest { on: Some(on), target_c, fan: None, heater: None } }).await.unwrap();
}

#[tokio::test]
async fn a_cooler_that_was_on_comes_back_after_a_restart_of_the_service() {
    let dir = dir_for("back");
    let (h, jh) = start(&dir);
    open_cooled(&h).await;
    switch(&h, true, Some(-5.0)).await;
    assert_eq!(cooler(&h), (true, Some(-5.0)));
    stop(h, jh);
    let (h, _jh) = start(&dir);
    open_cooled(&h).await;
    until(&h, 10.0, "the cooler is on again", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
    assert_eq!(cooler(&h), (true, Some(-5.0)));
    let n = h.status.borrow().notices.iter().find(|n| n.key.as_deref() == Some("notice.the_cooler_was_switched_back_on_at")).cloned().expect("one notice");
    assert!(n.text.contains("-5"), "{}", n.text);
    // once: the person switches it off, the camera opens again in the same run, and it stays off
    switch(&h, false, None).await;
    open_cooled(&h).await;
    assert!(!cooler(&h).0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_cooler_the_person_switched_off_stays_off_after_a_restart() {
    let dir = dir_for("off");
    let (h, jh) = start(&dir);
    open_cooled(&h).await;
    switch(&h, true, Some(-5.0)).await;
    switch(&h, false, None).await;
    stop(h, jh);
    let (h, _jh) = start(&dir);
    open_cooled(&h).await;
    assert!(!cooler(&h).0, "off by the person: nothing is switched on");
    assert!(h.status.borrow().notices.iter().all(|n| n.key.as_deref() != Some("notice.the_cooler_was_switched_back_on_at")));
    let _ = std::fs::remove_dir_all(&dir);
}

fn skipped(h: &Handle) -> Vec<Value> {
    h.journal.since(0, 1000).events.into_iter().filter(|e| e["event"] == "cooler_restore_skipped").map(|e| e["detail"].clone()).collect()
}

#[tokio::test]
async fn a_stop_record_older_than_the_window_or_from_another_boot_restores_nothing_and_says_why() {
    for (name, stopped, reason) in [
        ("stale", Some(json!({ "at": unix_now() - 901, "boot": cooler_restore::boot_id() })), "stopped_too_long_ago"),
        ("reboot", Some(json!({ "at": unix_now(), "boot": "another-boot" })), "another_boot"),
        ("crash", None, "no_stop_record"), // a crash, or systemd's kill at the end of TimeoutStopSec: the engine's shutdown never ran
    ] {
        let dir = dir_for(name);
        let (h, jh) = start(&dir);
        open_cooled(&h).await;
        switch(&h, true, Some(-5.0)).await;
        stop(h, jh);
        match stopped {
            Some(v) => crate::config::set(&dir.join("cfg.json"), "cooler_stopped", v).unwrap(),
            None => { crate::config::update(&dir.join("cfg.json"), |m| { m.remove("cooler_stopped"); }).unwrap(); }
        }
        let (h, _jh) = start(&dir);
        open_cooled(&h).await;
        assert!(!cooler(&h).0, "{name}: the sensor stays as the power cycle left it");
        let s = skipped(&h);
        assert_eq!(s.len(), 1, "{name}: one event says why ({s:?})");
        assert_eq!(s[0]["reason"], reason, "{name}");
        assert_eq!(s[0]["camera"], "simulator/sim_cooled", "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The box of 2026-12-22: a cooler on, the service restarted by a package install, the cooler off afterwards and nothing in the events. A clean stop
/// says that it kept the cooler, and a start that puts nothing back says why; a restart that puts it back says nothing of a skip.
#[tokio::test]
async fn a_clean_stop_says_it_kept_the_cooler_and_a_camera_that_is_not_the_cooled_one_is_named() {
    let dir = dir_for("named");
    let (h, jh) = start(&dir);
    open_cooled(&h).await;
    switch(&h, true, Some(-5.0)).await;
    stop(h, jh);
    // the stop record is on file (the engine's shutdown ran); the event line is written by the log's own thread, so it is waited for
    assert!(crate::config::read(&dir.join("cfg.json")).get("cooler_stopped").is_some());
    let t0 = Instant::now();
    let recorded = loop {
        let n = events_on_disk(&dir, "cooler_stop_recorded");
        if !n.is_empty() || t0.elapsed() > Duration::from_secs_f64(5.0 * test_slack()) { break n; }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(recorded.len(), 1, "the clean stop is in the events");
    assert_eq!(recorded[0]["detail"]["saved"], json!(["simulator/sim_cooled"]));
    // the next start opens a camera with no cooler first: the record waits, and the event names the camera that was cooled
    let (h, _jh) = start(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    let s = skipped(&h);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0]["reason"], "camera_has_no_cooler");
    assert_eq!(s[0]["kept_for"], json!(["simulator/sim_cooled"]));
    // then the cooled camera, still within the window: put back, and no skip
    open_cooled(&h).await;
    until(&h, 10.0, "the cooler is on again", |s| s.camera.as_ref().is_some_and(|c| c.cooler.on)).await;
    assert_eq!(skipped(&h).len(), 1, "nothing more is skipped");
    assert_eq!(h.journal.since(0, 1000).events.iter().filter(|e| e["event"] == "cooler_restored").count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

fn events_on_disk(dir: &std::path::Path, name: &str) -> Vec<Value> {
    fn find(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { find(&p, out) } else if p.file_name().is_some_and(|n| n == "events.jsonl") { out.push(p) }
        }
    }
    let mut files = vec![];
    find(dir, &mut files);
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok())
        .flat_map(|t| t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>())
        .filter(|v| v["event"] == name).collect()
}

#[tokio::test]
async fn a_camera_without_a_cooler_is_left_alone() {
    let dir = dir_for("none");
    let (h, jh) = start(&dir);
    open_cooled(&h).await;
    switch(&h, true, Some(-5.0)).await;
    stop(h, jh);
    let (h, _jh) = start(&dir);
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    assert!(!h.status.borrow().camera.as_ref().unwrap().cooler.available);
    assert!(h.status.borrow().notices.iter().all(|n| n.key.as_deref() != Some("notice.the_cooler_was_switched_back_on_at")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_stop_record_is_judged_by_time_and_boot() {
    let rec = json!({ "at": 1_000_000, "boot": "b1" });
    assert!(is_service_restart(Some(&rec), 1_000_300, "b1"));
    assert!(is_service_restart(Some(&rec), 1_000_900, "b1"));
    assert!(!is_service_restart(Some(&rec), 1_000_901, "b1"), "over 15 minutes");
    assert!(!is_service_restart(Some(&rec), 1_000_300, "b2"), "another boot of the computer");
    assert!(!is_service_restart(Some(&rec), 999_000, "b1"), "a record from the future");
    assert!(!is_service_restart(None, 1_000_300, "b1"));
    assert!(!is_service_restart(Some(&json!({ "boot": "b1" })), 1_000_300, "b1"));
}

fn restart_notices(h: &Handle) -> usize {
    h.status.borrow().notices.iter().filter(|n| n.key.as_deref() == Some("notice.restart_left_cooler_off")).count()
}

async fn session_log(h: &Handle, enabled: bool) {
    h.call(Command::SetSessionLog { enabled, frame_every_s: None }).await.unwrap();
}

#[tokio::test]
async fn a_session_log_that_was_on_stays_on_after_a_restart_and_one_switched_off_stays_off() {
    let dir = dir_for("log");
    let (h, jh) = start(&dir);
    session_log(&h, true).await;
    stop(h, jh);
    let (h, jh) = start(&dir);
    until(&h, 10.0, "the log is on again", |s| s.session_log.enabled && s.session_log.file.is_some()).await;
    session_log(&h, false).await;
    stop(h, jh);
    let (h, _jh) = start(&dir);
    open_cooled(&h).await;
    assert!(!h.status.borrow().session_log.enabled, "off by the person: it stays off");
    assert_eq!(restart_notices(&h), 0, "the cooler was never on");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_cooler_that_is_not_put_back_is_named_once_and_one_that_is_put_back_is_not() {
    for (name, stopped_ago, said) in [("notice-off", 901, 1), ("notice-restored", 1, 0)] {
        let dir = dir_for(name);
        let (h, jh) = start(&dir);
        open_cooled(&h).await;
        switch(&h, true, Some(-5.0)).await;
        stop(h, jh);
        crate::config::set(&dir.join("cfg.json"), "cooler_stopped", json!({ "at": unix_now() - stopped_ago, "boot": cooler_restore::boot_id() })).unwrap();
        let (h, jh) = start(&dir);
        open_cooled(&h).await;
        if said == 1 {
            until(&h, 10.0, "the notice", |s| s.notices.iter().any(|n| n.key.as_deref() == Some("notice.restart_left_cooler_off"))).await;
        }
        assert_eq!(restart_notices(&h), said, "{name}");
        assert_eq!(cooler(&h).0, said == 0, "{name}: only the restore of ADR 0040 switches the cooler on");
        stop(h, jh);
        if said == 1 {
            let (h, _jh) = start(&dir);
            open_cooled(&h).await;
            assert_eq!(restart_notices(&h), 0, "{name}: said once");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[tokio::test]
async fn nothing_is_said_about_the_cooler_after_a_reboot_or_when_the_person_switched_it_off() {
    let dir = dir_for("notice-none");
    let (h, jh) = start(&dir);
    open_cooled(&h).await;
    switch(&h, true, Some(-5.0)).await;
    stop(h, jh);
    crate::config::set(&dir.join("cfg.json"), "cooler_on_before_restart", json!({ "boot": "another-boot" })).unwrap();
    crate::config::set(&dir.join("cfg.json"), "cooler_stopped", json!({ "at": unix_now(), "boot": "another-boot" })).unwrap();
    let (h, jh) = start(&dir);
    open_cooled(&h).await;
    assert_eq!(restart_notices(&h), 0, "a reboot");
    switch(&h, true, Some(-5.0)).await;
    switch(&h, false, None).await;
    stop(h, jh);
    let (h, _jh) = start(&dir);
    open_cooled(&h).await;
    assert_eq!(restart_notices(&h), 0, "off by the person");
    let _ = std::fs::remove_dir_all(&dir);
}
