//! The dead-man lease of a held pad move (issue #446), through the real engine and the mock mount of `stopwatch::test_support`.

use crate::engine::{spawn, Command, Handle};
use crate::storage::Storage;
use crate::stopwatch::test_support::*;
use skyctl_core::Axis;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn engine(name: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-lease-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(crate::preview::Demand::default()));
    (h, dir)
}

async fn connect(h: &Handle, name: &str, script: Script) -> Arc<Mutex<Script>> {
    let s = Arc::new(Mutex::new(script));
    let driver = format!("test-mount-{name}");
    put(&driver, Box::new(Stubborn(s.clone())));
    h.call(Command::ConnectMount { driver, device: None }).await.unwrap();
    s
}

fn press(axis: Axis, lease_ms: Option<u64>) -> Command { Command::MountSlew { axis, speed: 8.0, lease_ms, renew: false } }
fn renew(axis: Axis, speed: f64) -> Command { Command::MountSlew { axis, speed, lease_ms: Some(400), renew: true } }
fn release(axis: Axis) -> Command { Command::MountSlew { axis, speed: 0.0, lease_ms: None, renew: false } }
fn expired(h: &Handle) -> usize { h.status.borrow().notices.iter().filter(|n| n.text.contains("the page stopped answering")).count() }

fn events(dir: &std::path::Path, name: &str) -> Vec<serde_json::Value> {
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else if p.file_name().is_some_and(|n| n == "events.jsonl") { out.push(p) }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    let mut out = Vec::new();
    for f in files {
        for l in std::fs::read_to_string(f).unwrap_or_default().lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(l) {
                if v["event"] == name { out.push(v) }
            }
        }
    }
    out
}

async fn wait_for<F: Fn() -> bool>(secs: u64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        if f() { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

#[tokio::test]
async fn a_press_with_a_lease_and_no_renewal_is_stopped_with_a_notice_and_an_event() {
    let (h, dir) = engine("expire");
    let m = connect(&h, "expire", Script::default()).await;
    let t0 = Instant::now();
    h.call(press(Axis::Primary, Some(500))).await.unwrap();
    assert_eq!(m.lock().unwrap().axis_speed[0], 1.0);
    wait_for(5, "the lease runs out", || m.lock().unwrap().axis_speed[0] == 0.0).await;
    assert!(t0.elapsed() < Duration::from_millis(500 + 600), "lease plus a tick: {:?}", t0.elapsed());
    assert!(t0.elapsed() >= Duration::from_millis(450), "not before the lease: {:?}", t0.elapsed());
    wait_for(5, "the notice", || expired(&h) == 1).await;
    // the event goes to the session log on its own thread: wait for it, the notice may come first
    wait_for(10, "the event reaches the log", || !events(&dir, "pad_lease_expired").is_empty()).await;
    let ev = events(&dir, "pad_lease_expired");
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0]["detail"]["axis"], "primary");
    assert_eq!(ev[0]["detail"]["lease_s"], 0.5);
    assert!(ev[0]["detail"]["silent_s"].as_f64().unwrap() >= 0.5);
    // a stop of ours, confirmed like the release: the mock obeys at once
    wait_for(10, "the stop is confirmed", || !events(&dir, "mount_stop_confirmed").is_empty()).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn renewals_keep_the_move_going_for_three_leases_and_do_not_restart_it() {
    let (h, dir) = engine("renew");
    let m = connect(&h, "renew", Script::default()).await;
    h.call(press(Axis::Primary, Some(400))).await.unwrap();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(1300) {
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(h.call(renew(Axis::Primary, 8.0)).await.unwrap()["renewed"], true);
        assert_eq!(m.lock().unwrap().axis_speed[0], 1.0, "still moving at {:?}", t0.elapsed());
    }
    {
        let s = m.lock().unwrap();
        assert_eq!(s.slews, 1, "a renewal is not a new move");
        assert_eq!(s.stops, 0);
    }
    assert_eq!(expired(&h), 0);
    // the renewals stop: it stops
    wait_for(5, "it stops after the last renewal", || m.lock().unwrap().axis_speed[0] == 0.0).await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_release_stops_at_once_and_says_nothing() {
    let (h, dir) = engine("release");
    let m = connect(&h, "release", Script::default()).await;
    h.call(press(Axis::Primary, Some(400))).await.unwrap();
    h.call(release(Axis::Primary)).await.unwrap();
    assert_eq!(m.lock().unwrap().axis_speed[0], 0.0);
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(expired(&h), 0);
    assert!(events(&dir, "pad_lease_expired").is_empty());
    assert_eq!(m.lock().unwrap().stops, 1, "no second stop from the lease");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn two_axes_have_separate_leases_and_the_other_keeps_moving() {
    let (h, dir) = engine("two");
    let m = connect(&h, "two", Script::default()).await;
    h.call(press(Axis::Primary, Some(300))).await.unwrap();
    h.call(press(Axis::Secondary, Some(5000))).await.unwrap();
    wait_for(5, "the primary lease runs out", || m.lock().unwrap().axis_speed[0] == 0.0).await;
    assert_eq!(m.lock().unwrap().axis_speed[1], 1.0, "the secondary axis keeps moving");
    // the watch resends nothing while the other axis moves
    m.lock().unwrap().ignore = u32::MAX;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(m.lock().unwrap().stop_agains, 0);
    assert_eq!(m.lock().unwrap().axis_speed[1], 1.0);
    assert_eq!(expired(&h), 1);
    h.call(release(Axis::Secondary)).await.unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn without_a_lease_nothing_expires() {
    let (h, dir) = engine("none");
    let m = connect(&h, "none", Script::default()).await;
    h.call(press(Axis::Primary, None)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(3500)).await;
    assert_eq!(m.lock().unwrap().axis_speed[0], 1.0, "the old behaviour: it runs until it is stopped");
    assert_eq!(expired(&h), 0);
    assert_eq!(m.lock().unwrap().stops, 0);
    h.call(release(Axis::Primary)).await.unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_lease_outside_the_range_is_refused_and_a_release_ignores_it() {
    let (h, dir) = engine("range");
    let m = connect(&h, "range", Script::default()).await;
    assert!(h.call(press(Axis::Primary, Some(199))).await.is_err());
    assert!(h.call(press(Axis::Primary, Some(5001))).await.is_err());
    assert_eq!(m.lock().unwrap().slews, 0);
    h.call(press(Axis::Primary, Some(200))).await.unwrap();
    h.call(Command::MountSlew { axis: Axis::Primary, speed: 0.0, lease_ms: Some(1), renew: false }).await.unwrap();
    assert_eq!(m.lock().unwrap().axis_speed[0], 0.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_expiry_starts_nothing_and_the_stop_button_cancels_the_lease() {
    let (h, dir) = engine("stop");
    let m = connect(&h, "stop", Script::default()).await;
    h.call(press(Axis::Primary, Some(300))).await.unwrap();
    h.call(Command::MountStop).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1000)).await;
    {
        let s = m.lock().unwrap();
        assert_eq!(s.slews, 1, "nothing is started by the lease");
        assert_eq!(s.stops, 1, "the lease sends no stop after STOP");
    }
    assert_eq!(expired(&h), 0);
    assert!(h.status.borrow().goto.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_expiry_where_the_zero_speed_command_fails_still_clears_the_pad_and_reports() {
    let (h, dir) = engine("fail");
    let m = connect(&h, "fail", Script { fail_zero: true, ..Default::default() }).await;
    h.call(press(Axis::Primary, Some(300))).await.unwrap();
    wait_for(5, "the notice", || expired(&h) == 1).await;
    // the event goes to the session log on its own thread: wait for it, the notice may come first
    wait_for(10, "the event reaches the log", || !events(&dir, "pad_lease_expired").is_empty()).await;
    let ev = events(&dir, "pad_lease_expired");
    assert_eq!(ev.len(), 1);
    assert!(ev[0]["detail"]["error"].as_str().unwrap().contains("did not answer"), "{ev:?}");
    // the pad flag is cleared: the stop watch then resends :Q# (the mock obeys it)
    wait_for(10, "the stop watch resends", || m.lock().unwrap().stop_agains >= 1).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(expired(&h), 1, "reported once");
    let _ = std::fs::remove_dir_all(dir);
}

/// A renewal never starts a move: after a release, a STOP or an expiry, or with another speed, it answers `renewed: false` and sends nothing.
#[tokio::test]
async fn a_renewal_after_a_release_a_stop_or_an_expiry_moves_nothing() {
    let (h, dir) = engine("stale");
    let m = connect(&h, "stale", Script::default()).await;
    // never started
    assert_eq!(h.call(renew(Axis::Primary, 8.0)).await.unwrap()["renewed"], false);
    // after a release
    h.call(press(Axis::Primary, Some(400))).await.unwrap();
    h.call(release(Axis::Primary)).await.unwrap();
    assert_eq!(h.call(renew(Axis::Primary, 8.0)).await.unwrap()["renewed"], false);
    // after STOP
    h.call(press(Axis::Primary, Some(400))).await.unwrap();
    h.call(Command::MountStop).await.unwrap();
    assert_eq!(h.call(renew(Axis::Primary, 8.0)).await.unwrap()["renewed"], false);
    // after an expiry
    h.call(press(Axis::Primary, Some(300))).await.unwrap();
    wait_for(5, "the lease runs out", || m.lock().unwrap().axis_speed[0] == 0.0).await;
    assert_eq!(h.call(renew(Axis::Primary, 8.0)).await.unwrap()["renewed"], false);
    let s = m.lock().unwrap();
    assert_eq!(s.slews, 3, "only the three presses reached the mount");
    assert_eq!(s.axis_speed[0], 0.0);
    drop(s);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_renewal_with_another_speed_does_not_change_the_speed() {
    let (h, dir) = engine("speed");
    let m = connect(&h, "speed", Script::default()).await;
    h.call(press(Axis::Primary, Some(2000))).await.unwrap();
    assert_eq!(h.call(renew(Axis::Primary, 20.0)).await.unwrap()["renewed"], false);
    assert_eq!(m.lock().unwrap().slews, 1, "nothing was sent to the mount");
    assert_eq!(h.call(renew(Axis::Secondary, 8.0)).await.unwrap()["renewed"], false, "another axis has no lease");
    h.call(release(Axis::Primary)).await.unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
