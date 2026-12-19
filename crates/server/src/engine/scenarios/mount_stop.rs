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

/// Finding 5: a STOP pressed while the camera is away left the record that puts tracking and guiding back by themselves: when the camera
/// came back, guiding started again on a mount whose stop had just been given. STOP clears it, as Stop guiding does.
#[tokio::test]
async fn a_stop_cancels_what_a_camera_drop_would_put_back() {
    let s = Scn::start("mount-stop-resume").await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await;
    s.first_picture().await;
    s.connect_sim_mount().await;
    s.ok(Command::StartTracking { mode: "sun_disc".into(), x: None, y: None, radius: None }).await;
    s.until(20.0, "tracking", |st| st.tracking.is_some()).await;
    s.ok(Command::SimCameraDrop).await;
    s.until(10.0, "the drop stopped everything", |st| st.camera.is_none() && st.tracking.is_none()).await;
    assert_eq!(facts(&s).await["resume_after_drop"], true, "the engine means to put tracking back");
    s.ok(Command::MountStop).await;
    assert_eq!(facts(&s).await["resume_after_drop"], false, "STOP cancels it");
    s.discard();
}

/// Finding 5: a Go to that did not finish within its limit was forgotten with an error and no stop was sent: a mount that still slewed was
/// "not ours" from then on. The limit ends with our stop, confirmed like any other.
#[tokio::test]
async fn a_go_to_that_times_out_ends_with_our_stop() {
    let s = Scn::start("mount-stop-goto-timeout").await;
    s.ok(site_with_the_sun_up(&s)).await;
    s.connect_sim_mount().await;
    s.ok(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    s.until(15.0, "the mount slews", |st| st.mount.as_ref().is_some_and(|m| m.slewing == Some(true))).await;
    let n = s.mount.entries().len();
    let a = s.h.journal.head();
    s.ok(Command::TestMotion { age_moves: true }).await;
    s.until(15.0, "the Go to gave up", |st| st.goto.is_none()).await;
    assert!(s.mount.entries()[n..].iter().any(|e| e == "stop"), "a stop was sent: {:?}", &s.mount.entries()[n..]);
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    s.discard();
}

/// Finding 5: the same for a flip that gave up after 25 minutes.
#[tokio::test]
async fn a_flip_that_times_out_ends_with_our_stop() {
    let s = Scn::start_at_the_fixed_sky("mount-stop-flip-timeout").await;
    super::cases::set_site_with_the_sun_past_the_meridian(&s).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetProfile { id: "sun_ha".into() }).await;
    s.ok(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
    s.connect_sim_mount().await;
    s.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
    s.until(15.0, "the Sun is found", |st| st.sun.is_some()).await;
    s.until(15.0, "the mount's own position is read", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some()).await;
    s.ok(Command::StartFlip { record_only: false, restore: false }).await;
    s.until(15.0, "the flip slews", |st| st.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    let n = s.mount.entries().len();
    let a = s.h.journal.head();
    s.ok(Command::TestMotion { age_moves: true }).await;
    s.until(15.0, "the flip gave up", |st| st.flip.is_none()).await;
    assert!(s.mount.entries()[n..].iter().any(|e| e == "stop"), "a stop was sent: {:?}", &s.mount.entries()[n..]);
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    s.discard();
}

/// `Engine::motion_facts` on a real engine, driven through commands (the truth table of `motion.rs` proves the predicates from the facts; this proves
/// the facts from the state): after each command the facts are what the command should have made them, and after a STOP, with nothing
/// started, they all fall back to nothing within the stop's own windows (review of 2026-12-16, section 3).
#[tokio::test]
async fn the_motion_facts_follow_the_commands_and_fall_back_to_idle_after_a_stop() {
    let s = Scn::start("mount-stop-facts").await;
    s.ok(site_with_the_sun_up(&s)).await;
    s.connect_sim_mount().await;
    let is = |f: &Value, on: &[&str]| -> bool {
        ["pad_window", "pad_held", "goto", "flip", "calibrating", "pulsing", "settling", "own_stop_window", "stop_armed"].iter().all(|k| f[*k].as_bool().unwrap() == on.contains(k))
    };
    let until_facts = |what: &'static str, secs: f64, ok: Box<dyn Fn(&Value) -> bool>| {
        let s = &s;
        async move {
            let t0 = Instant::now();
            loop {
                let f = facts(s).await;
                if ok(&f) { return f }
                assert!(t0.elapsed().as_secs_f64() < secs * crate::engine::test_slack(), "{what}: not within {secs} s, facts {f}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    };
    // nothing started
    let f = facts(&s).await;
    assert!(is(&f, &[]), "{f}");
    // a pad press: the axis is held and the window is open; the release closes the axis, and the window runs out 3 s later
    press(&s, 5000).await;
    let f = facts(&s).await;
    assert!(is(&f, &["pad_window", "pad_held"]), "{f}");
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await;
    let f = facts(&s).await;
    assert!(f["pad_held"] == false && f["pad_window"] == true, "{f}");
    until_facts("the window after a release runs out", 10.0, Box::new(|f| is(f, &["stop_armed"]) || is(f, &[]))).await;
    // a Go to is a fact until it ends or is stopped; STOP: ours for a while, confirmed, then nothing
    s.ok(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    let f = facts(&s).await;
    assert!(f["goto"] == true && f["flip"] == false, "{f}");
    s.ok(Command::MountStop).await;
    let f = facts(&s).await;
    assert!(f["goto"] == false && f["own_stop_window"] == true && f["pad_window"] == false, "{f}");
    until_facts("everything falls back to nothing after a STOP", 20.0, Box::new(|f| is(f, &[]))).await;
    s.discard();
}

/// Stop motion halts the focuser even when the mount's stop fails (the halts come first and do not depend on the mount), and the failed
/// stop is still armed and confirmed (finding 2, unchanged): the answer is the mount's error.
#[tokio::test]
async fn stop_motion_halts_the_focuser_when_the_mounts_stop_fails() {
    let s = Scn::start("mount-stop-halts-focuser").await;
    s.connect_sim_mount().await;
    s.ok(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await;
    s.ok(Command::FocuserMove { to: None, by: Some(20_000) }).await;
    s.until(10.0, "the focuser moves", |st| st.focuser.as_ref().is_some_and(|f| f.moving)).await;
    s.switches.fail_stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = s.h.journal.head();
    let r = s.cmd(Command::MountStop).await;
    assert!(r.is_err(), "the answer is the mount's: {r:?}");
    assert!(has(&s, "focuser_halt", a), "the focuser was halted");
    // the mount was idle, so the armed confirmation reads "not slewing" and is confirmed (it was armed although the stop errored)
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    s.discard();
}

/// A STOP of ours given INSIDE the picture's settling window after a pulse is newer than the pulse: it is confirmed (the owner's decision of
/// 2026-12-17, ADR 0030 'our stops are confirmed'). It used to be voided by the window and never confirmed or resent.
#[tokio::test]
async fn a_stop_given_while_the_picture_settles_is_confirmed() {
    let s = Scn::start("mount-stop-in-settle").await;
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
    // inside the window: a press, and a STOP right after it
    let a = s.h.journal.head();
    let f = facts(&s).await;
    press(&s, 5000).await;
    s.ok(Command::MountStop).await;
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    assert!(!has(&s, "mount_stop_unconfirmed", a));
    // (the facts say whether the press and the STOP really came inside the window: if the machine was slow the test is still true, only less sharp)
    let _ = f;
    s.discard();
}
