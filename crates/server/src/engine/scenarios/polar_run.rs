//! The polar alignment RUN (PA-3, engine/polar.rs), on the simulated mount with a polar axis (PA-1), the simulated camera (the star scene) and the
//! simulated solve: the whole run converges on the injected error, a failed solve is tried again and then fails with a key, Stop motion in the middle
//! of a turn stops and nothing goes on by itself, a refused start changes nothing, nothing else moves the mount during a run, the live loop follows the
//! screws, a start near the pole works. Tested on simulators only; no golden files; nothing waits for a time.
use super::harness::*;
use super::super::*;
use super::super::polar::{Direction, RunReq};
use crate::polarrun::Mode;

const LAT: f64 = 20.0;

fn now_unix() -> f64 { skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }
fn lon_for(solar_hour: f64) -> f64 { (((solar_hour - now_unix() % 86400.0 / 3600.0) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0 }
fn key_of(e: &str) -> String { crate::msg::lookup(e).map(|(k, _)| k).unwrap_or_else(|| format!("(no key) {e}")) }
fn events(s: &Scn, since: u64, kind: &str) -> Vec<Value> { s.h.journal.since(since, 4000).events.into_iter().filter(|e| e["event"] == kind).collect() }
fn slews(s: &Scn) -> usize { s.mount.entries().iter().filter(|e| e.starts_with("slew ")).count() }

fn start(step_deg: f64, mode: Mode) -> RunReq {
    RunReq { mode, direction: Direction::East, step_deg, tube_side: None, counterweight_down: false, confirm: true, margin_deg: 5.0, settle_s: Some(0.3), idle_stop_s: None, turn_cap_s: None }
}
fn go(r: RunReq) -> Command { Command::PolarStart(Box::new(r)) }

fn polar(s: &Scn) -> Option<Value> { s.h.status.borrow().polar.clone() }
fn state(s: &Scn) -> String { polar(s).map(|p| p["state"].as_str().unwrap_or("?").to_string()).unwrap_or_else(|| "none".into()) }
async fn until_state(s: &Scn, secs: f64, what: &str, want: &'static str) { s.until(secs, what, |st| st.polar.as_ref().is_some_and(|p| p["state"] == want)).await }
fn live_total(s: &Scn) -> f64 { polar(s).and_then(|p| p["live"]["error"]["total_arcmin"].as_f64()).unwrap_or(f64::NAN) }

/// A scenario with a polar axis `alt` / `az` arcminutes off the TRUE pole: the site is at night, the mount tracks and points `ha_deg` of hour angle from the
/// meridian at `dec`, the camera is open on the star scene in Still mode with a short exposure. The lock is taken BEFORE the scenario.
async fn ready(name: &'static str, ha_deg: f64, dec: f64, alt: f64, az: f64, noise: f64) -> (Scn, std::sync::MutexGuard<'static, ()>, f64) {
    let g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    crate::polar::set_sim_fail_solves(0);
    crate::platesolve::set_sim_delay_ms(0); // a test that failed may have left its delay
    let s = Scn::start(name).await;
    let lon = lon_for(23.0);
    s.ok(Command::SetSite { latitude: LAT, longitude: lon }).await;
    *s.switches.speeds.lock().unwrap() = Some(vec![1.0, 8.0, 60.0, 256.0, 720.0]);
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetControl { id: "sim_scene".into(), value: 4.0 }).await;
    s.ok(Command::SetControl { id: "exposure_us".into(), value: 100_000.0 }).await;
    s.first_picture().await;
    s.ok(Command::SetManualExposure { enabled: true }).await;
    s.connect_sim_mount().await;
    skyctl_mount::simulator::set_sim_polar(Some(skyctl_mount::simulator::SimPolar { for_sky: Some(s.sky.id()), latitude_deg: LAT, longitude_east_deg: lon, alt_error_arcmin: alt, az_error_arcmin: az, solve_noise_arcsec: noise, ..Default::default() }));
    let ra = (skyctl_tracking::solar::local_sidereal_hours(now_unix(), lon) - ha_deg / 15.0).rem_euclid(24.0);
    skyctl_mount::simulator::set_sim_pointing(&s.sky, ra, dec);
    s.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
    s.until(15.0, "the position", |st| st.mount.as_ref().is_some_and(|m| m.tracking && m.pointing.as_ref().is_some_and(|p| (p.ra_hours - ra).abs() < 0.01))).await;
    (s, g, ra)
}

fn done(s: Scn) { skyctl_mount::simulator::set_sim_polar(None); crate::polar::set_sim_fail_solves(0); s.discard(); }

/// Moves the simulated "screws" to these values (arcminutes up and east of where the axis stood when the run began).
fn screws(alt: f64, az: f64) {
    let mut p = skyctl_mount::simulator::sim_polar().expect("a simulated axis");
    p.screw_alt_arcmin = alt;
    p.screw_az_arcmin = az;
    skyctl_mount::simulator::set_sim_polar(Some(p));
}

/// The whole run: three pictures with two turns of the box, the fit, the live loop that follows the screws, the idle stop and its resume, the way back
/// to the first picture, three new pictures the other way, and a finish. Everything the page needs is in `status.polar`.
#[tokio::test]
async fn a_whole_run_finds_the_injected_error_and_the_live_loop_follows_the_screws() {
    let (s, _g, ra0) = ready("polar-run-whole", -15.0, -20.0, 30.0, 20.0, 2.0).await;
    let a = s.h.journal.head();
    let mut req = start(8.0, Mode::Box);
    // "nothing changed for this long" is wall time, the one thing in this test that a slow machine does not stretch: the steps between the first live
    // picture and the screws took more than 15 s on a loaded one and the loop stopped by itself before the test looked at it
    req.idle_stop_s = Some(15.0 * test_slack());
    let first = s.ok(go(req)).await;
    assert_eq!(first["mode"], "box");
    until_state(&s, 40.0, "the first turn", "turning").await;
    assert_eq!(polar(&s).unwrap()["points"].as_array().unwrap().len(), 1);
    until_state(&s, 60.0, "the live loop", "adjusting").await;
    // the simulated sky moves the star field with the mount's slews: put the field back in the picture (a real camera has no such thing to do)
    s.sky.recentre();
    let p = polar(&s).unwrap();
    // three solved pictures, each timed at the middle of its exposure, two turns that went the right way
    assert_eq!(p["points"].as_array().unwrap().len(), 3, "{p}");
    for pt in p["points"].as_array().unwrap() { assert!(pt["mid_unix"].as_f64().unwrap() > 1.0e9 && pt["exposure_s"].as_f64().unwrap() > 0.0, "{pt}"); }
    assert_eq!(events(&s, a, "polar_turn_done").len(), 2);
    // the measurement finds the injected error (the axis 30 high and 20 east of the pole: the move is 30 down and 20 west) within 1.5 arcminutes
    let e = &p["measurement"]["error"];
    assert!((e["move_alt_arcmin"].as_f64().unwrap() + 30.0).abs() < 1.5 && (e["move_az_arcmin"].as_f64().unwrap() + 20.0).abs() < 1.5, "{e}");
    assert!((e["total_arcmin"].as_f64().unwrap() - (30.0f64.powi(2) + 20.0f64.powi(2)).sqrt()).abs() < 1.5, "{e}");
    // the mount tracks again after the turns, and the record of the move is gone
    assert!(s.mount.entries().iter().rev().find(|x| x.starts_with("set_tracking")).is_some_and(|x| x == "set_tracking true"), "{:?}", s.mount.entries());
    assert!(s.ok(Command::TestIntent).await["set"].is_null());
    // the live value is there at once and has its numbers: words, the bullseye, and the cross-hair of a solved picture
    let live_n = |s: &Scn| polar(s).unwrap()["live"]["at_unix"].as_f64().unwrap();
    s.until(30.0, "a live update", |st| st.polar.as_ref().is_some_and(|p| p["overlay"].is_object())).await;
    let p = polar(&s).unwrap();
    assert_eq!(p["live"]["words"]["alt"], "lower");
    assert_eq!(p["live"]["words"]["az"], "west");
    assert!(p["live"]["bullseye"]["total_arcmin"].is_number(), "{p}");
    let o = &p["overlay"];
    assert!(o["star_px"].is_array() && o["target_px"].is_array() && o["inside"].is_boolean() && o["distance_arcmin"].as_f64().unwrap() > 20.0 && o["paused"].is_null(), "{o}");
    assert!(p["live"]["updates"] == "on" && p["reason"].is_null());
    // the screws move the axis onto the pole: the live value follows within 1.5 arcminutes, the right way
    let t0 = live_n(&s);
    screws(-30.0, -20.0);
    s.until(60.0, "the live value follows the screws", |st| st.polar.as_ref().is_some_and(|p| p["live"]["error"]["total_arcmin"].as_f64().is_some_and(|t| t < 1.5) && p["live"]["at_unix"].as_f64().unwrap() > t0)).await;
    assert!(live_total(&s) < 1.5);
    // nothing changes any more: the updates stop by themselves, then Pause and Resume work
    s.until(90.0, "the idle stop", |st| st.polar.as_ref().is_some_and(|p| p["live"]["updates"] == "idle_stopped")).await;
    let t1 = live_n(&s);
    s.ok(Command::PolarUpdates { on: true }).await;
    s.until(30.0, "updates again", |st| st.polar.as_ref().is_some_and(|p| p["live"]["updates"] == "on" && p["live"]["at_unix"].as_f64().unwrap() > t1)).await;
    // pressed while a picture is being solved (made to take a second), which is how a loaded machine meets it
    s.ok(Command::SimSolveDelay { seconds: 1.0 }).await;
    let solving = |st: &Status| st.solve.as_ref().is_some_and(|v| v.phase == "solving");
    // one solve may already be running at its old speed: let it end, the next one is slow
    s.until(30.0, "a solve ends", |st| !solving(st)).await;
    s.until(30.0, "a slow solve runs", |st| solving(st)).await;
    s.ok(Command::PolarUpdates { on: false }).await;
    assert_eq!(polar(&s).unwrap()["live"]["updates"], "paused");
    assert!(polar(&s).unwrap()["overlay"]["paused"]["key"] == "polar.overlay.paused");
    // paused: the picture on its way does not move the number, and no new one is asked for
    let (n0, t2) = (events(&s, a, "plate_solve").len(), live_n(&s));
    s.until(30.0, "the solve on its way ends", |st| !solving(st)).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert_eq!(live_n(&s), t2);
    s.ok(Command::SimSolveDelay { seconds: 0.0 }).await;
    assert!(events(&s, a, "plate_solve").len() <= n0 + 1);
    s.ok(Command::PolarUpdates { on: true }).await;
    // three new pictures, back along the arc the other way (ground just covered, so the rule about the meridian is not asked again)
    let e = s.cmd(Command::PolarMeasureAgain { confirm: false }).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.run.confirm", "{e}");
    let (ra_end, _) = (s.h.status.borrow().mount.as_ref().unwrap().pointing.as_ref().unwrap().ra_hours, 0);
    let b = s.h.journal.head();
    s.ok(Command::PolarMeasureAgain { confirm: true }).await;
    s.until(40.0, "turning again", |st| st.polar.as_ref().is_some_and(|p| p["state"] == "turning" || p["state"] == "failed")).await;
    assert_eq!(state(&s), "turning", "{}", polar(&s).unwrap()["reason"]);
    assert_eq!(polar(&s).unwrap()["settings"]["direction"], "west");
    assert!(events(&s, b, "polar_turn_started").iter().any(|e| e["detail"]["direction"] == "west"));
    // Stop motion: the turn stops and the run waits; the way back is the box's turn the other way, by what it turned
    s.until(30.0, "the mount turns", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| ((p.ra_hours - ra_end + 12.0).rem_euclid(24.0) - 12.0) * 15.0 < -1.0)).await;
    s.ok(Command::MountStop).await;
    until_state(&s, 30.0, "stopped", "stopped").await;
    s.until(10.0, "the turn counted", |st| st.polar.as_ref().is_some_and(|p| p["turned_deg"].as_f64().unwrap() > 0.5)).await;
    let e = s.cmd(Command::PolarReturn { confirm: false }).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.run.confirm", "{e}");
    s.ok(Command::PolarReturn { confirm: true }).await;
    s.until(60.0, "back", |st| st.polar.as_ref().is_some_and(|p| p["state"] == "done" || p["state"] == "failed")).await;
    assert_eq!(state(&s), "done", "{}", polar(&s).unwrap()["reason"]);
    s.until(15.0, "the reading is back", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| ((p.ra_hours - ra_end + 12.0).rem_euclid(24.0) - 12.0).abs() * 15.0 < 1.5)).await;
    assert!(s.ok(Command::TestIntent).await["set"].is_null());
    let _ = ra0;
    s.ok(Command::PolarFinish).await;
    assert_eq!(state(&s), "none", "Finish leaves a finished run");
    assert!(s.ok(Command::TestIntent).await["set"].is_null());
    // PA-5: the run kept its settings and ONE result (Done then Finish does not save twice), in UTC, with no place
    let saved = crate::polarsaved::load(s.storage.config_file(), None);
    assert_eq!(saved.settings, Some(crate::polarsaved::Settings { direction: "east".into(), step_deg: 8.0 }));
    assert_eq!(saved.results.len(), 1, "{:?}", saved.results);
    assert!(saved.results[0].total_arcmin < 5.0 && saved.results[0].at_utc.ends_with('Z'), "{:?}", saved.results[0]);
    done(s);
}

/// A solve that finds nothing is tried again (the third time with twice the exposure), then the run FAILS with a key and waits; the camera has its
/// exposure back; Continue tries the picture again and the run goes on.
#[tokio::test]
async fn a_failed_solve_is_retried_then_fails_with_a_key_and_continue_tries_again() {
    let (s, _g, _) = ready("polar-run-fail", -15.0, -20.0, 10.0, 5.0, 0.0).await;
    let before = slews(&s);
    crate::polar::set_sim_fail_solves(3);
    let a = s.h.journal.head();
    s.ok(go(start(8.0, Mode::Box))).await;
    until_state(&s, 40.0, "failed", "failed").await;
    let p = polar(&s).unwrap();
    assert_eq!(p["reason"]["key"], "polar.solve.no_solve", "{p}");
    assert!(p["reason"]["text"].as_str().unwrap().contains("three tries"));
    assert_eq!(events(&s, a, "polar_point").iter().filter(|e| e["detail"]["solved"] == false).count(), 3);
    // the third try had twice the exposure, and it is back as it was
    let us: Vec<f64> = events(&s, a, "exposure").iter().map(|e| e["detail"]["us"].as_f64().unwrap()).collect();
    assert_eq!(us, vec![200_000.0, 100_000.0], "{us:?}");
    assert_eq!(slews(&s), before, "no turn was asked for");
    // nothing goes on by itself
    let n = events(&s, a, "plate_solve").len();
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    assert_eq!((state(&s), events(&s, a, "plate_solve").len()), ("failed".to_string(), n));
    // Continue is the picture again; the run goes to the first turn
    s.ok(Command::PolarContinue).await;
    until_state(&s, 40.0, "the first turn", "turning").await;
    assert_eq!(polar(&s).unwrap()["points"].as_array().unwrap().len(), 1);
    s.ok(Command::MountStop).await;
    until_state(&s, 20.0, "stopped", "stopped").await;
    s.ok(Command::PolarFinish).await;
    done(s);
}

/// Stop motion in the middle of a turn: the turn is stopped and confirmed, tracking is back, the run is `stopped` and does NOT continue; only Continue,
/// Return or Finish go on; Continue takes the next picture where the mount is.
#[tokio::test]
async fn stop_motion_in_the_middle_of_a_turn_leaves_the_run_stopped() {
    let (s, _g, ra0) = ready("polar-run-stop", -15.0, -20.0, 25.0, -10.0, 0.0).await;
    let a = s.h.journal.head();
    s.ok(go(start(12.0, Mode::Box))).await;
    until_state(&s, 40.0, "turning", "turning").await;
    s.until(30.0, "the mount turns", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| (p.ra_hours - ra0).rem_euclid(24.0) * 15.0 > 1.0)).await;
    assert!(polar(&s).unwrap()["turn"]["turned_deg"].as_f64().unwrap() > 0.0);
    s.ok(Command::PolarStop).await;
    until_state(&s, 20.0, "stopped", "stopped").await;
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    s.until_event(15.0, "polar_turn_stopped", a).await;
    assert!(s.mount.entries().iter().rev().find(|x| x.starts_with("set_tracking")).is_some_and(|x| x == "set_tracking true"));
    assert!(s.ok(Command::TestIntent).await["set"].is_null());
    let p = polar(&s).unwrap();
    assert_eq!(p["reason"]["key"], "polar.run.stopped");
    s.until(10.0, "the turn counted", |st| st.polar.as_ref().is_some_and(|p| p["turned_deg"].as_f64().unwrap() > 0.5)).await;
    assert!(polar(&s).unwrap()["turned_deg"].as_f64().unwrap() < 11.5, "{p}");
    // nothing goes on by itself: no new exposure, no new turn, however long we look
    let (n, t) = (events(&s, a, "plate_solve").len(), events(&s, a, "polar_turn_started").len());
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert_eq!((state(&s), events(&s, a, "plate_solve").len(), events(&s, a, "polar_turn_started").len()), ("stopped".to_string(), n, t));
    // the things that make no sense now are refused
    for c in [Command::PolarUpdates { on: true }, Command::PolarMeasureAgain { confirm: true }] {
        assert_eq!(key_of(&s.cmd(c).await.unwrap_err()), "polar.run.not_now");
    }
    // Continue: the next picture where the mount is
    s.ok(Command::PolarContinue).await;
    s.until(30.0, "the second picture", |st| st.polar.as_ref().is_some_and(|p| p["points"].as_array().unwrap().len() == 2)).await;
    s.ok(Command::PolarStop).await;
    s.ok(Command::PolarFinish).await;
    s.ok(Command::PolarFinish).await;
    assert_eq!(state(&s), "none");
    // Finish with no run is not refused either
    s.ok(Command::PolarFinish).await;
    done(s);
}

/// A refused start changes nothing: nothing is sent to the mount, no state, no exposure, no record, and the reason is a key.
#[tokio::test]
async fn a_refused_start_changes_nothing() {
    let (s, _g, _) = ready("polar-run-refused", -15.0, -20.0, 10.0, 5.0, 0.0).await;
    let (n, a) = (s.mount.entries().len(), s.h.journal.head());
    let no_change = |s: &Scn, why: &str| {
        assert_eq!(s.mount.entries().len(), n, "{why}: nothing was sent to the mount: {:?}", s.mount.entries());
        assert!(polar(s).is_none(), "{why}: no state");
        assert!(events(s, a, "plate_solve").is_empty() && events(s, a, "exposure").is_empty(), "{why}: no exposure, no solve");
    };
    // the person did not confirm the turn
    let mut r = start(8.0, Mode::Box);
    r.confirm = false;
    assert_eq!(key_of(&s.cmd(go(r)).await.unwrap_err()), "polar.run.confirm");
    no_change(&s, "no confirmation");
    // a step the run does not take
    for step in [2.0, 90.0] { assert_eq!(key_of(&s.cmd(go(start(step, Mode::Box))).await.unwrap_err()), "polar.check.bad_step"); }
    // toward the meridian
    let mut r = start(8.0, Mode::Box);
    r.direction = Direction::West;
    assert_eq!(key_of(&s.cmd(go(r)).await.unwrap_err()), "polar.turn.toward_the_meridian");
    // the camera is not in Still mode
    s.ok(Command::SetManualExposure { enabled: false }).await;
    assert_eq!(key_of(&s.cmd(go(start(8.0, Mode::Box))).await.unwrap_err()), "polar.check.not_still");
    s.ok(Command::SetManualExposure { enabled: true }).await;
    // a recording is running
    s.ok(Command::SetManualExposure { enabled: false }).await;
    s.ok(Command::CaptureBursts { name: None, frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(20.0, "a recording runs", |st| st.capture.state != "idle").await;
    assert_eq!(key_of(&s.cmd(go(start(8.0, Mode::Box))).await.unwrap_err()), "polar.check.not_still");
    s.ok(Command::CaptureStop).await;
    s.until(30.0, "the recording is over", |st| st.capture.state == "idle").await;
    s.ok(Command::SetManualExposure { enabled: true }).await;
    no_change(&s, "refusals");
    // a mount that does not state its speeds
    *s.switches.speeds.lock().unwrap() = Some(vec![]);
    assert_eq!(key_of(&s.cmd(go(start(8.0, Mode::Box))).await.unwrap_err()), "polar.turn.no_speed");
    assert_eq!(slews(&s), 0);
    // a camera that is closed
    s.ok(Command::CloseCamera).await;
    assert_eq!(key_of(&s.cmd(go(start(8.0, Mode::Box))).await.unwrap_err()), "polar.check.no_camera");
    assert!(polar(&s).is_none() && events(&s, a, "polar_run").is_empty());
    done(s);
}

/// Nothing else takes the mount, the camera or the solver during a run, and Stop motion and Finish are never refused.
#[tokio::test]
async fn nothing_else_takes_the_mount_during_a_run() {
    let (s, _g, _) = ready("polar-run-busy", -15.0, -20.0, 10.0, 5.0, 0.0).await;
    s.ok(go(start(8.0, Mode::Box))).await;
    let bursts = Command::CaptureBursts { name: None, frames: Some(2), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None };
    until_state(&s, 40.0, "turning", "turning").await;
    for c in [bursts, Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }, Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false },
        Command::MountHome { switched_on_at_home: false }, Command::PlateSolve { blind: false }, Command::Expose, Command::SetManualExposure { enabled: false }, go(start(8.0, Mode::Box))] {
        let e = s.cmd(c).await.unwrap_err();
        assert!(["polar.turn.busy", "polar.run.busy"].contains(&key_of(&e).as_str()), "{e}");
    }
    // between the turn and the next picture, and while adjusting, the run still owns the mount
    until_state(&s, 60.0, "adjusting", "adjusting").await;
    for c in [Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }, Command::PlateSolve { blind: false }] {
        assert_eq!(key_of(&s.cmd(c).await.unwrap_err()), "polar.run.busy");
    }
    s.ok(Command::MountStop).await;
    assert_eq!(state(&s), "adjusting", "Stop motion does not end the live loop: nothing moves");
    s.ok(Command::PolarFinish).await;
    assert_eq!(state(&s), "done");
    // after a finish the mount is free again
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false }).await;
    s.ok(Command::MountStop).await;
    s.ok(Command::PolarFinish).await;
    assert_eq!(state(&s), "none");
    done(s);
}

/// By hand: the box moves nothing; after each picture it says what to do and waits for Continue.
#[tokio::test]
async fn by_hand_nothing_moves_and_the_person_says_when() {
    let (s, _g, ra0) = ready("polar-run-hand", -15.0, -20.0, 20.0, -15.0, 0.0).await;
    let before = s.mount.entries().len();
    s.ok(go(start(8.0, Mode::Hand))).await;
    for i in 1..3 {
        until_state(&s, 30.0, "waiting for the hand", "waiting_for_hand").await;
        let p = polar(&s).unwrap();
        assert_eq!(p["reason"]["key"], "polar.run.turn_by_hand");
        assert_eq!(p["points"].as_array().unwrap().len(), i);
        // the person turns the axis (here: the simulated mount is set to the next place), then says so
        skyctl_mount::simulator::set_sim_pointing(&s.sky, (ra0 + 8.0 * i as f64 / 15.0).rem_euclid(24.0), -20.0);
        s.until(10.0, "the new place", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| ((p.ra_hours - ra0 - 8.0 * i as f64 / 15.0 + 12.0).rem_euclid(24.0) - 12.0).abs() < 0.01)).await;
        s.ok(Command::PolarContinue).await;
    }
    until_state(&s, 40.0, "adjusting", "adjusting").await;
    assert!(polar(&s).unwrap()["measurement"]["error"]["total_arcmin"].as_f64().unwrap() > 15.0);
    assert!(!s.mount.entries()[before..].iter().any(|e| e.starts_with("slew ") || e == "stop"), "{:?}", &s.mount.entries()[before..]);
    s.ok(Command::PolarFinish).await;
    s.ok(Command::PolarFinish).await;
    done(s);
}

/// A start near the pole is allowed (D2): the circle may be as small as 0.3 degree. The measurement finds the injected error at Dec 85, 88.6 and 89.5.
#[test]
fn the_measurement_works_near_the_pole() {
    use skyctl_sky::horizon::Site;
    let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let (lon, t0) = (-3.0, 1_797_000_000.0);
    let site = Site::new(LAT, lon);
    for (dec, noise, tol) in [(85.0, 2.0, 1.5), (88.6, 0.0, 0.5), (89.5, 0.0, 0.5)] {
        let p = skyctl_mount::simulator::SimPolar { alt_error_arcmin: 25.0, az_error_arcmin: -18.0, latitude_deg: LAT, longitude_east_deg: lon, solve_noise_arcsec: noise, ..Default::default() };
        let lst = skyctl_sky::setup::sidereal_hours(Some(site), t0).unwrap();
        // three pictures 30 degrees apart in hour angle, counterweight down: the mount at home
        let fixes: Vec<_> = (0..3).map(|i| {
            let ra = (lst - (-60.0 + 30.0 * i as f64) / 15.0).rem_euclid(24.0);
            let (r2, d2) = crate::platesolve::date_to_j2000(ra, dec, t0);
            let _ = (r2, d2);
            crate::polar::simulated_fix((ra, dec), &p, t0 + 60.0 * i as f64, (0.3 * (i as f64 - 1.0), -0.2 * i as f64))
        }).collect();
        let m = crate::polar::measure_aim(&fixes, site, true, false).unwrap_or_else(|e| panic!("dec {dec}: {e:?}"));
        assert!(m.circle_radius_deg < 90.0 - dec + 0.3, "{}", m.circle_radius_deg);
        assert!((m.error.move_alt_arcmin + 25.0).abs() < tol * if dec > 89.0 { 3.0 } else { 1.0 } && (m.error.move_az_arcmin - 18.0).abs() < tol * if dec > 89.0 { 3.0 } else { 1.0 },
            "dec {dec}: {:?} (circle {} degrees)", m.error, m.circle_radius_deg);
    }
    // a circle under 0.3 degree is refused with the hint
    let p = skyctl_mount::simulator::SimPolar { alt_error_arcmin: 25.0, az_error_arcmin: -18.0, latitude_deg: LAT, longitude_east_deg: lon, ..Default::default() };
    let lst = skyctl_sky::setup::sidereal_hours(Some(site), t0).unwrap();
    let fixes: Vec<_> = (0..3).map(|i| crate::polar::simulated_fix(((lst - (-60.0 + 30.0 * i as f64) / 15.0).rem_euclid(24.0), 89.9), &p, t0 + 60.0 * i as f64, (0.0, 0.0))).collect();
    assert_eq!(crate::polar::measure_aim(&fixes, site, true, false).unwrap_err().key, "polar.error.too_near_the_pole");
}

/// The run from the mount at home, near the pole (counterweight down): three pictures, two turns, the error found.
#[tokio::test]
async fn a_run_started_near_the_pole_works() {
    let (s, _g, _) = ready("polar-run-pole", -60.0, 88.6, 18.0, -12.0, 0.0).await;
    // the tube is within 1.4 degrees of the axis: only from home, with the counterweight down
    let mut r = start(10.0, Mode::Box);
    assert_eq!(key_of(&s.cmd(go(r.clone())).await.unwrap_err()), "polar.turn.near_pole_not_home");
    r.counterweight_down = true;
    s.ok(go(r)).await;
    until_state(&s, 120.0, "the live loop", "adjusting").await;
    let e = polar(&s).unwrap()["measurement"]["error"].clone();
    assert!((e["move_alt_arcmin"].as_f64().unwrap() + 18.0).abs() < 1.5 && (e["move_az_arcmin"].as_f64().unwrap() - 12.0).abs() < 1.5, "{e}");
    // the way back from the far end, near the pole too (it is ground the run has been over: no new rule is asked)
    s.ok(Command::PolarReturn { confirm: true }).await;
    s.until(90.0, "back", |st| st.polar.as_ref().is_some_and(|p| p["state"] == "done" || p["state"] == "failed")).await;
    assert_eq!(state(&s), "done", "{}", polar(&s).unwrap()["reason"]);
    s.ok(Command::PolarFinish).await;
    s.ok(Command::PolarFinish).await;
    done(s);
}
