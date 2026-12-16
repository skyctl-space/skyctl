//! What leaves a mount moving, and what keeps a stop of ours from being confirmed (review of 2026-12-16, findings 1 to 5): tests of the
//! bookkeeping around STOP, the pad and the guider's pulses, on the simulators and on the mock mount of `stopwatch::test_support`.
//! No golden files: each test asserts what it is about, and discards its folder.
use super::harness::*;
use super::super::*;

fn has(s: &Scn, kind: &str, since: u64) -> bool { s.h.journal.since(since, 4000).events.iter().any(|e| e["event"] == kind) }

/// The facts under the five motion predicates now (`Command::TestMotion`).
async fn facts(s: &Scn) -> Value { s.ok(Command::TestMotion { age_moves: false }).await }

async fn press(s: &Scn, lease_ms: u64) { s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(lease_ms), renew: false }).await; }

/// Finding 1: Stop guiding while a pulse was in flight left `guide.pulsing` true for good: the pad's dead-man lease was skipped and a STOP was
/// never confirmed. After a guiding stop in mid-pulse the lease still stops the pad, and a STOP is confirmed.
#[tokio::test]
async fn a_guiding_stop_in_mid_pulse_leaves_no_pulse_behind() {
    let s = Scn::start("mount-stop-mid-pulse").await;
    s.sun_session_up_to_tracking().await;
    s.ok(Command::Calibrate).await;
    s.until(10.0, "the calibration runs", |st| st.guiding.state == "calibrating").await;
    let t0 = Instant::now();
    loop {
        let last = s.mount.entries().iter().rev().find(|e| e.starts_with("guide ")).cloned();
        if last.as_deref().is_some_and(|l| l != "guide 00") { break }
        assert!(t0.elapsed() < Duration::from_secs(60), "no pulse seen");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    s.ok(Command::StopGuiding).await;
    s.until(10.0, "guiding is off", |st| st.guiding.state == "off").await;
    assert_eq!(facts(&s).await["pulsing"], false, "the pulse that was cut short is not still running");
    // the pad's dead-man lease still stops a pad that nobody renews
    let a = s.h.journal.head();
    press(&s, 400).await;
    s.until_event(10.0, "pad_lease_expired", a).await;
    // and a STOP is confirmed
    let b = s.h.journal.head();
    s.ok(Command::MountStop).await;
    s.until_event(10.0, "mount_stop_confirmed", b).await;
    assert!(!has(&s, "mount_stop_unconfirmed", b));
    s.discard();
}

/// Finding 2: a pad release the mount answers with an error returned before anything was armed: the axis stayed "held", no stop was
/// resent, and the mount went on moving unconfirmed. The release is bookkept and confirmed whatever the mount answered.
#[tokio::test]
async fn a_pad_release_the_mount_refuses_is_still_confirmed_by_a_resent_stop() {
    use crate::stopwatch::test_support::*;
    let s = Scn::start("mount-stop-failed-release").await;
    let script = Arc::new(Mutex::new(Script::default()));
    s.connect_mount(Box::new(Stubborn(script.clone()))).await;
    press(&s, 5000).await;
    script.lock().unwrap().fail_zero = true;
    let a = s.h.journal.head();
    let r = s.cmd(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await;
    assert!(r.is_err(), "the release itself is reported as failed: {r:?}");
    assert_eq!(facts(&s).await["pad_held"], false, "the axis is not held any more");
    s.until_event(15.0, "mount_stop_retry", a).await;
    assert!(script.lock().unwrap().stop_agains >= 1, "a stop was resent");
    assert!(!has(&s, "mount_moving_not_ours", a), "the move is ours");
    s.discard();
}

/// Finding 2: a STOP the mount answers with an error left the move "not ours" (a Go to is forgotten before the stop is sent): nothing was
/// resent, the engine wrote mount_moving_not_ours. The stop is armed whatever the mount answered, so it is resent.
#[tokio::test]
async fn a_stop_the_mount_refuses_during_a_go_to_is_resent_and_stays_ours() {
    let s = Scn::start("mount-stop-failed-stop").await;
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
    s.connect_sim_mount().await;
    s.ok(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    s.until(15.0, "the mount slews", |st| st.mount.as_ref().is_some_and(|m| m.slewing == Some(true))).await;
    s.switches.fail_stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = s.h.journal.head();
    let r = s.cmd(Command::MountStop).await;
    assert!(r.is_err(), "the stop itself is reported as failed: {r:?}");
    s.until_event(15.0, "mount_stop_retry", a).await;
    assert!(s.mount.entries().iter().any(|e| e == "stop_again"), "{:?}", s.mount.entries());
    assert!(!has(&s, "mount_moving_not_ours", a), "the move was ours");
    s.discard();
}

fn site_with_the_sun_up(s: &Scn) -> Command {
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let _ = s;
    Command::SetSite { latitude: 20.0, longitude: (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0 }
}

/// Finding 3: the pad's window was set for an hour before the press was even accepted, and STOP never reset it: a Sync was refused for an hour
/// ("the mount is moving"), and "something of ours moves it" stayed true. A press, then STOP: the window is closed.
#[tokio::test]
async fn a_stop_closes_the_pad_window_a_press_opened() {
    let s = Scn::start("mount-stop-pad-window").await;
    s.connect_sim_mount().await;
    press(&s, 5000).await;
    let f = facts(&s).await;
    assert_eq!((f["pad_held"].clone(), f["pad_window"].clone()), (json!(true), json!(true)));
    s.ok(Command::MountStop).await;
    let f = facts(&s).await;
    assert_eq!((f["pad_held"].clone(), f["pad_window"].clone()), (json!(false), json!(false)), "a STOP ends the pad's window");
    s.discard();
}

/// Finding 3: a press that is refused (here: a Go to runs) leaves no window behind.
#[tokio::test]
async fn a_refused_pad_press_leaves_no_window() {
    let s = Scn::start("mount-stop-refused-press").await;
    s.ok(site_with_the_sun_up(&s)).await;
    s.connect_sim_mount().await;
    s.ok(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    let r = s.cmd(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false }).await;
    assert!(r.is_err(), "a press during a Go to is refused");
    let f = facts(&s).await;
    assert_eq!((f["pad_held"].clone(), f["pad_window"].clone()), (json!(false), json!(false)), "a refused press opens no window");
    s.ok(Command::MountStop).await;
    s.discard();
}

/// Finding 4: the release of a pad axis was sent into a running Go to (the lease expiry guards against it, the release did not): one axis of
/// the slew could be cut. With a Go to running the release only clears the pad's state.
#[tokio::test]
async fn a_pad_release_is_not_sent_into_a_running_go_to() {
    let s = Scn::start("mount-stop-release-in-goto").await;
    s.ok(site_with_the_sun_up(&s)).await;
    s.connect_sim_mount().await;
    press(&s, 5000).await;
    s.ok(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    let n = s.mount.entries().len();
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await;
    let sent: Vec<String> = s.mount.entries()[n..].to_vec();
    assert!(!sent.iter().any(|e| e.starts_with("slew ")), "no pad command reached the mount during the Go to: {sent:?}");
    assert_eq!(facts(&s).await["pad_held"], false, "the axis is released all the same");
    s.ok(Command::MountStop).await;
    s.discard();
}
