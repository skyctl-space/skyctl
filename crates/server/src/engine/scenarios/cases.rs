//! The scenarios. Each plays on the wall clock of the simulators (about 25 frames a second from the simulated camera), so each takes its turn
//! (`Scn::start` holds `real_time_turn()` to the end) and waits for conditions, never for times.
//!
//! Not here yet: the lost-target, dead-reckoning and power-off scenarios the plan lists for later.

use super::harness::*;
use super::super::*;

/// The site where the Sun crossed the meridian ten minutes ago, WHATEVER the time of day (the flip judges what it did by the hour angle: with a
/// fixed longitude a golden recorded in the morning is another run in the afternoon). The scenario starts with `Scn::start_at_the_fixed_sky`: the
/// engine, the simulated mount and the scenario read the sky's clock at one fixed instant (`fix_the_sky_clock`), so the date and the hour do not matter.
pub(super) async fn set_site_with_the_sun_past_the_meridian(s: &Scn) {
    assert!(skyctl_core::clock::thread_offset_s() != 0.0, "a scenario that sets its site by the Sun starts with Scn::start_at_the_fixed_sky");
    let now = || skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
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
    s.first_picture().await;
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
    s.first_picture().await;
    s.ok(Command::CaptureBursts { name: Some("scenario".into()), frames: Some(3), seconds: None, interval_s: Some(1.0), bursts: Some(3), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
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
    let mut s = Scn::start_at_the_fixed_sky("flip-finds-the-sun").await;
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
    s.first_picture().await;
    s.ok(Command::StartTracking { mode: "sun_disc".into(), x: None, y: None, radius: None }).await;
    s.until(20.0, "tracking", |st| st.tracking.is_some()).await;
    s.ok(Command::CaptureBursts { name: Some("drop".into()), frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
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
    s.first_picture().await;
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
    s.first_picture().await;
    s.ok(Command::CaptureDarks { name: Some("scenario".into()), frames: Some(3) }).await;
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
pub(super) async fn flip_with_the_sun_out_of_frame(name: &'static str, limits: (Option<f64>, Option<f64>)) -> Scn {
    let s = Scn::start_at_the_fixed_sky(name).await;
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
    s.ok(Command::TestFlipHoldUntilSighted).await; // the sighting comes before "found" at every speed of the machine
    s.sky.nudge(skyctl_core::Vec2::new(-1300.0, 0.0)); // the mount has come round to where the Sun is
    s.until(60.0, "the search leaves", |st| st.flip.as_ref().is_none_or(|f| f.phase != "searching")).await;
    s.until(120.0, "the flip is finished", |st| st.flip.is_none() && st.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    s.checkpoint("found");
    s.finish().await;
}

/// The looks of a search show slivers of limb, and a free fit through a sliver has any radius: here one learns 341 px for a disc of about 300 (as in CI,
/// where the whole disc was then never fitted again). Once the search has found the target, what was learned during it is forgotten.
#[tokio::test]
async fn scenarios_flip_search_forgets_the_radius_its_looks_learned() {
    let s = flip_with_the_sun_out_of_frame("flip-search-radius", (None, None)).await;
    s.until(60.0, "the search starts", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    // more than the learning keeps, so the simulator's own fits are outvoted
    s.ok(Command::TestSliver { r: 341.0, n: 30 }).await;
    s.until(10.0, "the sliver's radius is learned", |st| st.optics.measured_radius_px == Some(341.0)).await;
    let since = s.h.journal.head();
    s.sky.nudge(skyctl_core::Vec2::new(-1300.0, 0.0)); // the mount has come round to where the Sun is
    s.until_event(120.0, "flip_search_found", since).await;
    s.until(30.0, "the sliver's radius is forgotten", |st| st.optics.measured_radius_px.zip(st.optics.expected_radius_px).is_none_or(|(m, e)| (m / e - 1.0).abs() < 0.05)).await;
}

/// A flip that lands 1.1 degrees off (the simulated Sun is that far from where the mount was sent) is found by the axes of the new pattern in fewer
/// looks than the old grid of 0.35 degrees would have needed, and the offset of the side the mount is on afterwards is learned and said so.
/// Not pinned by a golden (the learning waits for the Sun to be steady, which takes the machine's time).
#[tokio::test]
async fn scenarios_flip_search_finds_an_error_of_1_1_degrees_and_learns_the_side() {
    let s = Scn::start_at_the_fixed_sky("flip-search-error").await;
    set_site_with_the_sun_past_the_meridian(&s).await;
    s.sun_session_up_to_tracking().await;
    s.ok(Command::Calibrate).await;
    s.until(120.0, "the calibration finishes", |st| st.guiding.state == "off" && st.guiding.calibration.is_some()).await;
    s.ok(Command::TestFlipSearch { total_s: None, dark_s: None, settle_light_reference: true }).await;
    let (scale, disc_arcsec) = { let st = s.h.status.borrow(); (st.optics.scale_arcsec_per_px.expect("the optics give a scale"), st.optics.target_radius_arcsec.expect("the disc's radius")) };
    // the simulated mount points where the Sun is (its default is elsewhere in the sky, and an offset of 25 degrees is not an offset)
    let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
    skyctl_mount::simulator::set_sim_pointing(&s.sky, sra, sdec);
    s.until(30.0, "the mount reports it points at the Sun", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| (p.ra_hours - sra).abs() < 0.01 && p.age_s < 5.0)).await;
    // the Sun is 1.1 degrees south of where the flip sends the mount (and the picture shows it that far out of the frame)
    skyctl_mount::simulator::set_sim_goto_error(&s.sky, 0.0, -1.1, 3600.0 / scale);
    let since = s.h.journal.head();
    s.ok(Command::StartFlip { record_only: false, restore: false }).await;
    let t1 = Instant::now();
    let seq = loop {
        if let Some(e) = s.h.journal.since(since, 2000).events.iter().find(|e| e["event"] == "flip_search_found") { break e["seq"].as_u64().unwrap() }
        if t1.elapsed().as_secs_f64() > 90.0 * test_slack() {
            let kinds: Vec<String> = s.h.journal.since(since, 2000).events.iter().filter(|e| !e["event"].as_str().unwrap_or("").starts_with("mount_")).map(|e| e.to_string()).collect();
            let st = s.h.status.borrow();
            panic!("no flip_search_found: events {kinds:?}, flip {:?}, sun {:?}, error {:?}", st.flip.as_ref().map(|f| (f.phase.clone(), f.detail.clone())), st.sun.as_ref().map(|p| p.pos), st.error);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let look = s.h.journal.since(0, 2000).events.into_iter().find(|e| e["seq"].as_u64() == Some(seq)).unwrap()["detail"]["look"].as_u64().unwrap() as usize;
    // the old grid's first look within the reach of the Sun (the disc's radius and half the frame's short side)
    let reach = disc_arcsec / 3600.0 + (960.0 * scale / 3600.0) / 2.0;
    let old = crate::pointing::search_offsets(crate::pointing::SEARCH_STEP_DEG, crate::pointing::SEARCH_RADIUS_DEG).iter().position(|p| p.0.hypot(p.1 + 1.1) <= reach).map(|i| i + 1).unwrap();
    assert!(look < old, "found at look {look}, the old grid needed {old}");
    s.until(180.0, "the flip is finished", |st| st.flip.is_none() && st.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    // the simulated mount cannot tell the app which way its guide commands point on the sky, so an off-centre Sun cannot be corrected for here: the Sun
    // is put in the middle, as the guider (or the owner) does, and the offset of the new side is learned from it and said so
    s.sky.recentre();
    // when the offset is not learned, say what the engine saw: learning needs the Sun found, not lost, within 8 percent of the middle and the mount tracking
    let t2 = Instant::now();
    while !s.h.journal.since(since, 2000).events.iter().any(|e| e["event"] == "pointing_offset_learned") {
        if t2.elapsed().as_secs_f64() > 120.0 * test_slack() {
            let kinds: Vec<String> = s.h.journal.since(since, 2000).events.iter().filter(|e| !e["event"].as_str().unwrap_or("").starts_with("mount_")).map(|e| e.to_string()).collect();
            let st = s.h.status.borrow();
            panic!("no pointing_offset_learned: sun {:?}, tracking {:?}, mount {:?}, guiding {}, flip {:?}, last flip {:?}, error {:?}, events {kinds:?}",
                st.sun.map(|p| (p.pos.x, p.pos.y, p.radius)), st.tracking.as_ref().map(|t| (t.x, t.y, t.lost)), st.mount.as_ref().map(|m| (m.tracking, m.pointing.as_ref().map(|p| (p.ra_hours, p.dec_deg, p.age_s)), m.pointing_offset.is_some())),
                st.guiding.state, st.flip.as_ref().map(|f| (f.phase.clone(), f.detail.clone())), st.last_flip, st.error);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    s.until(60.0, "the flip's record says the offset was learned", |st| st.last_flip.as_ref().is_some_and(|l| l["learned_offset"] == true)).await;
    s.until(10.0, "the flip's summary says it", |st| st.notices.iter().any(|n| n.text.contains("learned the offset of this side"))).await;
    s.until(10.0, "an offset is stored for the side the mount is on", |st| st.mount.as_ref().is_some_and(|m| m.pointing_offset.is_some())).await;
}

/// The flip's message is never empty while an automatic flip is enabled and the crossing is near or past, in the stages of the timeline that can be
/// reached without waiting minutes (past the mount's meridian and not yet recorded, then recorded), and it says which clock it follows when the Sun's
/// and the mount's differ (the Sun here is 10 minutes past its meridian, the mount is placed on its own).
#[tokio::test]
async fn scenarios_the_auto_flip_message_is_never_empty() {
    let s = Scn::start_at_the_fixed_sky("auto-flip-message").await;
    set_site_with_the_sun_past_the_meridian(&s).await; // the Sun is 10 minutes of time past its meridian
    s.sun_session_up_to_tracking().await;
    let now = || skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now());
    let mount_at = |mins_to_meridian: f64| skyctl_mount::simulator::set_sim_pointing(&s.sky, sra + (10.0 + mins_to_meridian) / 60.0, sdec);
    // phase 1: the mount is a few seconds past ITS meridian and does not track, so nothing is recorded and the flip does not start yet
    s.ok(Command::MountTracking { enabled: Some(false), rate: None }).await;
    mount_at(-0.1); // 6 seconds past its meridian
    s.until(30.0, "the mount reports it is at its meridian", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).and_then(|p| p.minutes_to_meridian).is_some_and(|m| m.abs() < 0.5)).await;
    s.ok(Command::SetAutoFlip { enabled: true, record_min: 5.0, flip_min: 1.0 }).await;
    let t1 = Instant::now();
    while !s.h.status.borrow().auto_flip.message.contains("is past the meridian; the mount flips when it reaches its own (about 1 min)") {
        assert!(t1.elapsed().as_secs_f64() < 40.0 * test_slack(), "no message past the meridian: {:?}", s.h.status.borrow().auto_flip);
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let a = s.h.status.borrow().auto_flip.clone();
    assert_eq!((a.stage, a.clock), ("waiting", "mount"), "{a:?}");
    assert!(a.sun_min.is_some_and(|m| m < -5.0) && a.mount_min.is_some_and(|m| m.abs() < 2.0), "{a:?}");
    assert!(a.message.contains("the flip follows the mount's own clock"), "the clocks differ by 10 minutes and the message says which one: {}", a.message);
    // phase 2: the mount is 3 minutes before its meridian and tracks: the position is recorded (never an empty message on the way)
    mount_at(3.0);
    s.until(30.0, "the mount reports it is 3 minutes before its meridian", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).and_then(|p| p.minutes_to_meridian).is_some_and(|m| m > 2.0 && m < 4.0)).await;
    s.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
    let t0 = Instant::now();
    loop {
        { let st = s.h.status.borrow(); assert!(!st.auto_flip.enabled || !st.auto_flip.message.is_empty(), "empty in stage {}", st.auto_flip.stage); if st.auto_flip.stage == "recorded" { break } }
        assert!(t0.elapsed().as_secs_f64() < 60.0 * test_slack(), "the position was not recorded");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let st = s.h.status.borrow();
    assert!(st.auto_flip.message.starts_with("Meridian flip in ") && st.auto_flip.message.contains("position recorded"), "{}", st.auto_flip.message);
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

/// The dark limit (here 2 seconds, a look takes longer) does not cut a search that has not sighted the Sun: dark is the normal state of a search in
/// the dark (2026-12-15: 15 of 88 looks, then "cloud?"). The search goes on past it and ends when the Sun is found.
#[tokio::test]
async fn scenarios_flip_search_dark_limit_does_not_cut_an_unsighted_search() {
    let mut s = flip_with_the_sun_out_of_frame("flip-search-dark-limit", (None, Some(2.0))).await;
    s.scrub_flip_outcome = true;
    s.drop_status = vec!["last_flip", "flip_rotation", "tracking", "notices", "error", "error_key", "error_params"];
    s.until(60.0, "the search starts in the dark", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    s.until(90.0, "the fourth look, past the dark limit", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.detail.starts_with("step 4 of"))).await;
    assert!(s.h.journal.since(0, 2000).events.iter().all(|e| e["event"] != "flip_search_gave_up"), "the dark limit stopped a search that had not sighted the Sun");
    s.ok(Command::TestFlipHoldUntilSighted).await; // the sighting comes before "found" at every speed of the machine
    s.sky.nudge(skyctl_core::Vec2::new(-1300.0, 0.0)); // the mount has come round to where the Sun is
    s.until(60.0, "the search leaves", |st| st.flip.as_ref().is_none_or(|f| f.phase != "searching")).await;
    s.until(120.0, "the flip is finished", |st| st.flip.is_none() && st.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    s.finish().await;
}

/// A cloud after a sighting still stops the search, in the cloud's words: the frame level rises over its floor at one look (a sighting), then the
/// picture stays dark for the dark limit. The level is set by the test hook, so no part of the simulated optics decides it.
#[tokio::test]
async fn scenarios_flip_search_stops_for_a_cloud_after_a_sighting() {
    let mut s = flip_with_the_sun_out_of_frame("flip-search-cloud", (None, Some(3.0))).await;
    s.scrub_flip_outcome = true;
    s.drop_status = vec!["last_flip", "flip_rotation", "tracking", "notices", "error", "error_key", "error_params"];
    s.ok(Command::TestFlipLevel { level: Some(100.0) }).await; // the dark floor
    s.until(60.0, "the search starts in the dark", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    s.until(60.0, "the second look", |st| st.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.detail.starts_with("step 2 of"))).await;
    let since = s.h.journal.head();
    s.ok(Command::TestFlipLevel { level: Some(200.0) }).await; // twice the floor: light
    s.until_event(60.0, "flip_search_sighted", since).await;
    s.ok(Command::TestFlipLevel { level: Some(100.0) }).await; // and gone again, the picture still dark
    s.until(120.0, "the flip is finished", |st| st.flip.is_none() && st.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
    let result = s.h.status.borrow().last_flip.as_ref().and_then(|l| l["result"].as_str().map(String::from)).unwrap();
    assert!(result.contains("was sighted and then the picture stayed dark") && result.contains("cloud"), "{result}");
    let gave = s.h.journal.since(0, 2000).events.into_iter().find(|e| e["event"] == "flip_search_gave_up").expect("gave up");
    assert_eq!(gave["detail"]["why"], "dark");
    s.finish().await;
}

#[tokio::test]
async fn scenarios_flip_search_gives_up_at_its_total_limit() { a_search_that_gives_up("flip-search-total-limit", (Some(6.0), None)).await }

// ---------------------------------------------------------------------------------------------------------------------------------
// The frame ledger (N6): what happened to every frame the camera delivered, for the recording paths. The golden of each of these is
// `frames.txt` alone (`frames_golden`), and `finish` asserts the two properties of `ledger.rs`: every frame that was used was exposed with the
// settings of its lane (or flat, or dark), and the frames of a burst are one unbroken run of the camera's sequence numbers.

fn lane(name: &str, exposure_us: f64, gain: f64, mask_disc: bool, filter: Option<&str>) -> LaneSpec {
    LaneSpec { name: name.into(), exposure_us, gain: Some(gain), frames: Some(4), seconds: None, mask_disc, filter: filter.map(String::from) }
}

/// Three bursts of four frames with a pause between them: no frame is skipped by rule, the four of each are numbered 1 to 4.
#[tokio::test]
async fn scenarios_ledger_bursts() {
    let mut s = Scn::start("ledger-bursts").await;
    s.frames_golden();
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    s.ok(Command::CaptureBursts { name: Some("ledger".into()), frames: Some(4), seconds: None, interval_s: Some(1.0), bursts: Some(3), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.until(120.0, "the three bursts are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    s.finish().await;
}

/// A lane recording (three lanes of different exposures and gains, one masked, two cycles) while the Sun is tracked and the guider holds: each lane
/// change skips two frames and the frames kept were taken at the lane's own settings.
#[tokio::test]
async fn scenarios_ledger_lanes_guide() {
    let mut s = Scn::start("ledger-lanes-guide").await;
    s.frames_golden();
    s.sun_session_up_to_tracking().await;
    s.ok(Command::Calibrate).await;
    s.until(120.0, "the calibration finishes", |st| st.guiding.state == "off" && st.guiding.calibration.is_some()).await;
    s.ok(Command::StartGuiding { center: false }).await;
    s.until(30.0, "guiding", |st| st.guiding.state == "guiding").await;
    let lanes = vec![lane("disc", 2000.0, 100.0, false, None), lane("mid", 20_000.0, 120.0, false, None), lane("prom", 100_000.0, 150.0, true, None)];
    s.ok(Command::CaptureLanes { name: Some("ledger".into()), kind: None, cycle_interval_s: None, lanes, cycles: Some(2), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.until(120.0, "the lanes are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    s.finish().await;
}

/// Darks, then flats (the exposure is searched, then the frames are collected): the frames that were in flight when the exposure changed are
/// skipped, and every frame written was taken at the exposure the run settled on.
#[tokio::test]
async fn scenarios_ledger_flats_darks() {
    let mut s = Scn::start("ledger-flats-darks").await;
    s.frames_golden();
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    s.ok(Command::CaptureDarks { name: Some("ledger".into()), frames: Some(3) }).await;
    s.until(60.0, "the dark master is saved", |st| st.capture.state == "idle" && st.darks.available).await;
    s.ok(Command::SetControl { id: "sim_scene".into(), value: 1.0 }).await; // the simulator's flat field
    s.ok(Command::CaptureFlats { name: Some("ledger".into()), frames: 3, level: Some(0.5) }).await;
    s.until(120.0, "the flat master is saved", |st| st.capture.state == "idle" && st.flats.available).await;
    s.finish().await;
}

/// Two prominence pairs (the disc, then a long exposure after the frames in flight are skipped).
#[tokio::test]
async fn scenarios_ledger_prominence() {
    let mut s = Scn::start("ledger-prominence").await;
    s.frames_golden();
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetProfile { id: "sun_ha".into() }).await;
    s.ok(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
    s.until(15.0, "the Sun is found", |st| st.sun.is_some()).await;
    for (name, factor) in [("one", 8.0), ("two", 16.0)] {
        s.ok(Command::CaptureProminence { name: Some(name.into()), factor }).await;
        s.until(30.0, "the pair is saved", |st| st.capture.state == "idle" && st.capture.last_file.as_ref().is_some_and(|f| f.contains(name))).await;
    }
    s.finish().await;
}

/// KNOWN GAP (found by the frame ledger on main, not fixed here: this pull request changes no behaviour). A lane that sets no gain ("optional gain" in the
/// Record tab) is taken at the gain the PREVIOUS lane left on the camera, not at the gain the camera had when the recording began: with lane `hi` at gain
/// 150 followed by lane `plain` with none, every frame of `plain` is taken at 150 (the camera started at 100, and `restore_lanes` puts 100 back only at the
/// end). `step_capture` sets the gain only `if let Some(g) = spec.gain`. Whether "no gain" should mean "the starting gain" or "leave it as it is" is a
/// decision for the owner; this test states the first reading and fails today. Run it with `--ignored` to see the frames.
#[tokio::test]
#[ignore = "known gap: a lane without a gain keeps the previous lane's gain (see the doc comment and the pull request)"]
async fn scenarios_ledger_a_lane_without_a_gain_is_taken_at_the_starting_gain() {
    let mut s = Scn::start("ledger-lane-without-gain").await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    let mut plain = lane("plain", 20_000.0, 0.0, false, None);
    plain.gain = None;
    let lanes = vec![lane("hi", 2000.0, 150.0, false, None), plain];
    s.ok(Command::CaptureLanes { name: Some("ledger".into()), kind: None, cycle_interval_s: None, lanes, cycles: Some(2), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.until(120.0, "the lanes are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    let broken = super::ledger::check(&s.frames.rows());
    assert!(broken.is_empty(), "the frame ledger's properties do not hold:\n{}", broken.join("\n"));
}

/// A lane recording through the filter wheel: the wheel turns before the first lane and again before the second, and the frames exposed while it
/// turned and settled are skipped as well as the lane change's.
#[tokio::test]
async fn scenarios_ledger_wheel_turn() {
    let mut s = Scn::start("ledger-wheel-turn").await;
    s.frames_golden();
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    s.ok(Command::OpenFilterWheel { driver: "simulator".into(), id: "0".into() }).await;
    s.ok(Command::FilterWheelSettings { names: Some(vec!["L".into(), "Ha".into(), "OIII".into(), "SII".into(), "R".into()]), slots: None }).await;
    let lanes = vec![lane("a", 2000.0, 100.0, false, Some("Ha")), lane("b", 20_000.0, 120.0, false, Some("OIII"))];
    s.ok(Command::CaptureLanes { name: Some("ledger".into()), kind: None, cycle_interval_s: None, lanes, cycles: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false }).await;
    s.until(30.0, "the recording starts", |st| st.capture.state != "idle").await;
    s.until(120.0, "the lanes are saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    s.finish().await;
}
