//! The scenarios. Each plays on the wall clock of the simulators (about 25 frames a second from the simulated camera), so each takes its turn
//! (`Scn::start` holds `real_time_turn()` to the end) and waits for conditions, never for times.
//!
//! Not here yet: the lost-target, dead-reckoning and power-off scenarios the plan lists for later.

use super::harness::*;
use super::super::*;

/// The site where the Sun crossed the meridian ten minutes ago, WHATEVER the time of day (the flip judges what it did by the hour angle: with a
/// fixed longitude a golden recorded in the morning is another run in the afternoon).
async fn set_site_with_the_sun_past_the_meridian(s: &Scn) {
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (sra, _) = skyctl_tracking::solar::sun_equatorial(now());
    let lst0 = skyctl_tracking::solar::local_sidereal_hours(now(), 0.0);
    let lon = ((sra + 10.0 / 60.0 - lst0) * 15.0 + 180.0).rem_euclid(360.0) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
}

/// A Sun session: connect, find the Sun, track, calibrate the guider, hold, stop.
#[tokio::test]
async fn scenarios_sun_session() {
    let mut s = Scn::start("sun-session").await;
    s.sun_session_up_to_tracking().await;
    s.checkpoint("tracking");
    s.ok(Command::Calibrate).await;
    s.until(10.0, "the calibration runs", |st| st.guiding.state == "calibrating").await;
    s.until(120.0, "the calibration finishes", |st| st.guiding.state == "off" && st.guiding.calibration.is_some()).await;
    s.checkpoint("calibrated");
    s.ok(Command::StartGuiding { center: false }).await;
    s.until(30.0, "guiding", |st| st.guiding.state == "guiding").await;
    let since = s.h.journal.head();
    s.until_event(30.0, "guide_correction", since).await; // it holds: at least one correction was made
    s.checkpoint("holding");
    s.ok(Command::StopGuiding).await;
    s.until(10.0, "guiding stops", |st| st.guiding.state == "off").await;
    s.ok(Command::StopTracking).await;
    s.until(10.0, "the tracker stops", |st| st.tracking.is_none()).await;
    s.checkpoint("stopped");
    s.finish().await;
}

/// Connect and disconnect: the camera and the mount come and go, and the status says so at each step.
#[tokio::test]
async fn scenarios_connect() {
    let mut s = Scn::start("connect").await;
    s.checkpoint("nothing");
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.until(15.0, "a first picture", |st| st.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    s.connect_sim_mount().await;
    s.until(15.0, "the mount is read", |st| st.mount.is_some()).await;
    s.checkpoint("connected");
    s.ok(Command::CloseCamera).await;
    s.ok(Command::DisconnectMount).await;
    s.until(10.0, "all closed", |st| st.camera.is_none() && st.mount.is_none()).await;
    s.checkpoint("closed");
    s.finish().await;
}

/// A Go to: an exact landing is not sent again, a mount that stops 45 arcminutes short is, and the Sun is looked at once and never twice.
#[tokio::test]
async fn scenarios_goto() {
    let mut s = Scn::start("goto").await;
    // a site where the Sun is up whatever the time (about eleven in the morning by the Sun now)
    let utc_h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() % 86400.0 / 3600.0;
    let lon = (((11.0 - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
    s.connect_sim_mount().await;
    let landed = |st: &Status| st.goto.is_none() && st.mount.as_ref().is_some_and(|m| m.slewing != Some(true) && m.tracking);
    s.ok(Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    s.until(40.0, "the first Go to is done", landed).await;
    s.checkpoint("landed");
    skyctl_mount::simulator::set_sim_goto_shortfall(&s.sky, 0.05, 0.0); // 0.05 hour is 45 arcminutes of right ascension
    s.ok(Command::MountGoto { target: "moon".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    s.until(10.0, "the Go to says where it goes", |st| st.goto.as_ref().is_some_and(|g| g.distance_deg.is_some())).await;
    s.checkpoint("going");
    s.until(40.0, "the second Go to is done", landed).await;
    s.ok(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await;
    s.until(40.0, "the Go to the Sun is done", landed).await;
    s.finish().await;
}

/// A recording of three bursts of three frames: the files, the notes, the states in between.
#[tokio::test]
async fn scenarios_bursts() {
    let mut s = Scn::start("bursts").await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.until(15.0, "a first picture", |st| st.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    s.ok(Command::CaptureBursts { name: Some("scenario".into()), frames: Some(3), seconds: None, interval_s: Some(1.0), bursts: Some(3), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.checkpoint("recording");
    s.until(120.0, "the three bursts are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    s.checkpoint("done");
    s.finish().await;
}

/// A meridian flip that finds the Sun where the turned-over picture shows it (the simulated mount does not turn the picture, so the scenario
/// mirrors the Sun during the slew as a real mount would): the flip turns the recording rotation on, a second flip turns it back.
#[tokio::test]
async fn scenarios_flip_finds_the_sun() {
    let mut s = Scn::start("flip-finds-the-sun").await;
    set_site_with_the_sun_past_the_meridian(&s).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetProfile { id: "sun_ha".into() }).await;
    s.ok(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
    s.connect_sim_mount().await;
    s.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
    s.ok(Command::SetFlipRotation { rotate_recordings: Some(true), rotate_live: Some(true) }).await;
    s.until(15.0, "the Sun is found", |st| st.sun.is_some()).await;
    // off centre, so that a turned-over picture is distinguishable from one that did not turn
    s.sky.nudge(skyctl_core::Vec2::new(200.0, 100.0));
    s.until(20.0, "the Sun model follows the nudge", |st| st.sun.is_some_and(|p| (p.pos.x - 840.0).abs() < 60.0 && (p.pos.y - 580.0).abs() < 60.0)).await;
    s.until(15.0, "the mount's own position is read", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some()).await;
    s.checkpoint("before");
    for (mirror, active) in [(skyctl_core::Vec2::new(-400.0, -200.0), true), (skyctl_core::Vec2::new(400.0, 200.0), false)] {
        s.ok(Command::StartFlip { record_only: false, restore: false }).await;
        s.until(15.0, "the flip slews", |st| st.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
        s.sky.nudge(mirror); // the turned-over picture shows the Sun mirrored
        s.until(60.0, "the flip is finished", |st| st.flip.is_none() && st.flip_rotation.active == active && st.last_flip.as_ref().and_then(|l| l.get("turned_over")).and_then(|v| v.as_bool()).unwrap_or(false)).await;
        s.checkpoint(if active { "turned" } else { "back" });
    }
    s.finish().await;
}

/// A camera that drops while tracking and recording: the recording is aborted and says so, the tracker is stopped, and when the camera is open again the tracker starts again by itself.
#[tokio::test]
async fn scenarios_camera_drop() {
    let mut s = Scn::start("camera-drop").await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await;
    s.until(15.0, "a first picture", |st| st.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    s.ok(Command::StartTracking { mode: "sun_disc".into(), x: None, y: None, radius: None }).await;
    s.until(20.0, "tracking", |st| st.tracking.is_some()).await;
    s.ok(Command::CaptureBursts { name: Some("drop".into()), frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await;
    s.until(20.0, "the recording runs", |st| st.capture.state != "idle" && st.capture.done > 2).await;
    s.checkpoint("recording");
    s.ok(Command::SimCameraDrop).await;
    s.until(10.0, "the drop stopped everything", |st| st.camera.is_none() && st.tracking.is_none() && st.capture.state == "idle").await;
    s.checkpoint("dropped");
    // the camera is connected again (by the reconnect loop on a real system): tracking follows without anyone asking
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await;
    s.until(30.0, "tracking again", |st| st.tracking.is_some()).await;
    s.checkpoint("recovered");
    // a stop by the person is final
    s.ok(Command::SimCameraDrop).await;
    s.ok(Command::StopTracking).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await;
    s.until(15.0, "a first picture again", |st| st.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    assert!(s.h.status.borrow().tracking.is_none(), "a stopped tracker stays stopped");
    s.finish().await;
}

/// The stops we send are confirmed (ADR 0030): a mount that drops the first stop is sent `:Q#` again, a mount that never obeys is tried three more
/// times and then reported, and nothing more is sent to it.
#[tokio::test]
async fn scenarios_stop_confirm() {
    use crate::stopwatch::test_support::*;
    let mut s = Scn::start("stop-confirm").await;
    let script = Arc::new(Mutex::new(Script::default()));
    s.connect_mount(Box::new(Stubborn(script.clone()))).await;
    // phase 1: a release the mount ignores once
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: None, renew: false }).await;
    script.lock().unwrap().ignore = 1;
    let since = s.h.journal.head();
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await;
    s.until_event(20.0, "mount_stop_confirmed", since).await;
    s.checkpoint("confirmed");
    // phase 2: a mount that never obeys
    { let mut m = script.lock().unwrap(); m.slewing = true; m.ignore = u32::MAX; }
    let since = s.h.journal.head();
    s.ok(Command::MountStop).await;
    s.until_event(20.0, "mount_stop_unconfirmed", since).await;
    s.until(5.0, "the notice says to stop it by hand", |st| st.notices.iter().any(|n| n.text.contains("Stop it by hand"))).await;
    s.checkpoint("unconfirmed");
    s.finish().await;
}

/// A held pad move whose lease runs out: that axis only is stopped, with an event and a notice; the other axis keeps moving until it is released.
#[tokio::test]
async fn scenarios_pad_lease() {
    use crate::stopwatch::test_support::*;
    use skyctl_core::Axis;
    let mut s = Scn::start("pad-lease").await;
    let script = Arc::new(Mutex::new(Script::default()));
    s.connect_mount(Box::new(Stubborn(script.clone()))).await;
    s.ok(Command::MountSlew { axis: Axis::Primary, speed: 8.0, lease_ms: Some(400), renew: false }).await;
    s.ok(Command::MountSlew { axis: Axis::Secondary, speed: 8.0, lease_ms: Some(5000), renew: false }).await;
    s.checkpoint("held");
    s.until_event(10.0, "pad_lease_expired", 0).await;
    s.until(10.0, "the primary axis is stopped", |_| script.lock().unwrap().axis_speed[0] == 0.0).await;
    assert_eq!(script.lock().unwrap().axis_speed[1], 1.0, "the other axis keeps moving");
    s.until(10.0, "the notice", |st| st.notices.iter().any(|n| n.text.contains("the page stopped answering"))).await;
    s.checkpoint("expired");
    s.ok(Command::MountSlew { axis: Axis::Secondary, speed: 0.0, lease_ms: None, renew: false }).await;
    s.until_event(20.0, "mount_stop_confirmed", 0).await;
    s.finish().await;
}

/// Darks and flats: each is kept as its master and the frames are gone once the master is saved and read back (ADR 0033).
#[tokio::test]
async fn scenarios_masters() {
    let mut s = Scn::start("masters").await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.until(15.0, "a first picture", |st| st.camera.as_ref().is_some_and(|c| c.width > 0)).await;
    s.ok(Command::CaptureDarks { name: Some("scenario".into()), frames: 3 }).await;
    s.until(60.0, "the dark master is saved", |st| st.capture.state == "idle" && st.darks.available).await;
    s.checkpoint("dark");
    s.ok(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await; // the simulator's flat field
    s.ok(Command::CaptureFlats { name: Some("scenario".into()), frames: 3, level: Some(0.5) }).await;
    s.until(120.0, "the flat master is saved", |st| st.capture.state == "idle" && st.flats.available).await;
    s.checkpoint("flat");
    s.finish().await;
}

/// The guider gives up: its pulses reach the mount the wrong way round (a calibration that no longer holds) while the picture is pushed off the
/// target, the Sun leaves the frame, and the guider stops (the tracker says the target is lost) instead of chasing it.
#[tokio::test]
async fn scenarios_guiding_gives_up() {
    let mut s = Scn::start("guiding-gives-up").await;
    s.sun_session_up_to_tracking().await;
    s.ok(Command::Calibrate).await;
    s.until(120.0, "the calibration finishes", |st| st.guiding.state == "off" && st.guiding.calibration.is_some()).await;
    s.ok(Command::StartGuiding { center: false }).await;
    s.until(30.0, "guiding", |st| st.guiding.state == "guiding").await;
    s.checkpoint("guiding");
    // from now on every pulse reaches the mount the wrong way round, and the picture is pushed off the target
    s.switches.invert_guide.store(true, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..40 {
        if s.h.status.borrow().guiding.state != "guiding" { break }
        s.sky.nudge(skyctl_core::Vec2::new(30.0, 30.0));
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    s.until(120.0, "the guider gives up", |st| st.guiding.state == "off").await;
    s.checkpoint("gave_up");
    s.finish().await;
}

/// The flip scenarios of the search (#473): a tracked Sun, a flip under way, the light reference settled as after a minute of running (so the pushed-out
/// Sun is judged DARK), the Sun pushed out of the frame. `limits` are the search's own (whole search, dark without a break), shortened for the test.
async fn flip_with_the_sun_out_of_frame(name: &'static str, limits: (Option<f64>, Option<f64>)) -> Scn {
    let s = Scn::start(name).await;
    set_site_with_the_sun_past_the_meridian(&s).await;
    s.sun_session_up_to_tracking().await;
    s.ok(Command::TestFlipSearch { total_s: limits.0, dark_s: limits.1, settle_light_reference: true }).await;
    // The Sun is pushed out BEFORE the flip starts, and the picture judged dark: then no frame of the flip ever shows the Sun, whatever the speed of
    // the machine. (Pushed out while the flip slews, the engine saw it or not before the push, and "did the picture turn over" was judged or not:
    // the flip's calibration sentence, its flip rotation and the notice then differed between a Mac and the CI runner.)
    s.sky.nudge(skyctl_core::Vec2::new(1300.0, 0.0)); // the Sun is far outside the frame
    let t0 = Instant::now();
    loop {
        let r = s.ok(Command::TestFlipSearch { total_s: None, dark_s: None, settle_light_reference: false }).await;
        if r["dark"] == serde_json::json!(true) { break }
        assert!(t0.elapsed().as_secs_f64() < 30.0 * test_slack(), "the empty picture is judged dark: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    s.ok(Command::StartFlip { record_only: false, restore: false }).await;
    s.until(15.0, "the flip slews", |st| st.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    s
}

/// A flip that misses the Sun looks round the aim, in the dark, a step at a time, and goes on when the tracker finds it.
#[tokio::test]
async fn scenarios_flip_search_finds_the_sun_in_the_dark() {
    let mut s = flip_with_the_sun_out_of_frame("flip-search-finds", (None, None)).await;
    // the search is pinned, not how the flip ends once the Sun is back (the last look races with the tracker finding it again)
    s.scrub_flip_outcome = true;
    // and the status keys that say how it ended or what the tracker thought at that moment (the same race)
    s.drop_status = vec!["last_flip", "flip_rotation", "tracking", "notices", "error", "error_key", "error_params"];
    s.until(60.0, "the search starts in the dark", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    s.until(60.0, "the third look", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.detail.starts_with("step 3 of"))).await;
    s.checkpoint("searching");
    s.sky.nudge(skyctl_core::Vec2::new(-1300.0, 0.0)); // the mount has come round to where the Sun is
    s.until(60.0, "the search leaves", |st| st.flip.as_ref().is_none_or(|f| f.phase != "searching")).await;
    s.until(120.0, "the flip is finished", |st| st.flip.is_none() && st.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    s.checkpoint("found");
    s.finish().await;
}

/// The search gives up (the picture stays dark for the dark limit, or the whole search passes the total limit): a plain result, the mount goes
/// back to the aim and holds, and tracks again.
async fn a_search_that_gives_up(name: &'static str, limits: (Option<f64>, Option<f64>)) {
    let mut s = flip_with_the_sun_out_of_frame(name, limits).await;
    // the status's last error text is the tracker's reason for losing the Sun ("the picture went dark" or "no usable limb arc"), which it had
    // judged or not yet when the checkpoint is taken: left out of THIS scenario only
    s.drop_status = vec!["error", "error_key", "error_params"];
    s.until(60.0, "the search starts in the dark", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    s.until(120.0, "the flip is finished", |st| st.flip.is_none() && st.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    s.until(120.0, "the mount is back at the aim and tracks", |st| st.mount.as_ref().is_some_and(|m| m.tracking && m.slewing != Some(true))).await;
    s.checkpoint("gave_up");
    s.finish().await;
}

#[tokio::test]
async fn scenarios_flip_search_gives_up_when_it_stays_dark() { a_search_that_gives_up("flip-search-dark-limit", (None, Some(6.0))).await }

#[tokio::test]
async fn scenarios_flip_search_gives_up_at_its_total_limit() { a_search_that_gives_up("flip-search-total-limit", (Some(6.0), None)).await }
