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
