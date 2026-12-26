//! The camera thread against the frame ledger (PR 27a): the same recordings, with the camera on the engine thread and on a camera thread of its own,
//! must give the same ledger. Every frame the camera delivered reaches the job, in order, with a fate; the counts that the rules fix are the same.
//!
//! These run in every environment, whatever `SKYCTL_CAMERA_THREAD` says: they choose the mode themselves. (CI runs the whole suite twice, with the camera
//! thread, the default, and with `SKYCTL_CAMERA_THREAD=0`: every golden has to be the same.)

use super::harness::{check_golden, Scn};
use super::ledger;
use super::super::*;

fn lane(name: &str, exposure_us: f64, gain: f64, mask_disc: bool) -> LaneSpec {
    LaneSpec { name: name.into(), exposure_us, gain: Some(gain), frames: Some(4), seconds: None, mask_disc, filter: None }
}

/// Three bursts of four frames, once in each mode: the ledger properties hold, and the summary is the golden of the existing scenario in both.
async fn bursts_in(threaded: bool) -> String {
    let s = Scn::start_in_mode(if threaded { "camthread-bursts-on" } else { "camthread-bursts-off" }, threaded).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    s.ok(Command::CaptureBursts { name: Some("ledger".into()), frames: Some(4), seconds: None, interval_s: Some(1.0), bursts: Some(3), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.until(120.0, "the three bursts are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    let rows = s.frames.rows();
    let broken = ledger::check(&rows);
    let summary = ledger::summary(&rows);
    s.discard();
    assert!(broken.is_empty(), "threaded={threaded}: the frame ledger's properties do not hold:\n{}", broken.join("\n"));
    summary
}

#[tokio::test]
async fn camthread_bursts_have_the_same_ledger_in_both_modes() {
    let off = bursts_in(false).await;
    let on = bursts_in(true).await;
    assert_eq!(off, on, "the frame ledger of three bursts differs between the engine thread and the camera thread");
    if let Some(m) = check_golden("ledger-bursts", "frames.txt", &on) { panic!("{m}") }
}

/// Lanes (three exposures and gains, one masked, two cycles): each lane change skips the frames in flight, in both modes alike.
async fn lanes_in(threaded: bool) -> String {
    let s = Scn::start_in_mode(if threaded { "camthread-lanes-on" } else { "camthread-lanes-off" }, threaded).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    let lanes = vec![lane("disc", 2000.0, 100.0, false), lane("mid", 20_000.0, 120.0, false), lane("prom", 100_000.0, 150.0, true)];
    s.ok(Command::CaptureLanes { name: Some("ledger".into()), kind: None, cycle_interval_s: None, lanes, cycles: Some(2), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.until(120.0, "the lanes are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    let rows = s.frames.rows();
    let broken = ledger::check(&rows);
    let summary = ledger::summary(&rows);
    s.discard();
    assert!(broken.is_empty(), "threaded={threaded}: the frame ledger's properties do not hold:\n{}", broken.join("\n"));
    summary
}

#[tokio::test]
async fn camthread_lanes_have_the_same_ledger_in_both_modes() {
    let off = lanes_in(false).await;
    let on = lanes_in(true).await;
    assert_eq!(off, on, "the frame ledger of a lane recording differs between the engine thread and the camera thread");
}
