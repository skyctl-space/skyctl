//! The turn of a polar alignment (PA-2, engine/polar.rs), on the simulated mount with a polar axis (PA-1): it reaches the planned angle, it stops at the
//! time cap, a Stop motion in the middle is confirmed, a refused start sends the mount nothing, and what goes wrong (no motion, the wrong way, the
//! declination moving, a stop that does not take, a lost link) is stopped and said. Tested on simulators only. No golden files.
use super::harness::*;
use super::super::*;
use super::super::polar::TurnReq;
use super::super::polar::Direction;

const LAT: f64 = 20.0;

fn now_unix() -> f64 { skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }
fn lon_for(solar_hour: f64) -> f64 { (((solar_hour - now_unix() % 86400.0 / 3600.0) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0 }
fn key_of(e: &str) -> String { crate::msg::lookup(e).map(|(k, _)| k).unwrap_or_else(|| format!("(no key) {e}")) }
fn req(direction: Direction, deg: f64) -> Command { Command::PolarTurn(Box::new(TurnReq { direction, deg, tube_side: None, counterweight_down: false, margin_deg: 5.0, time_cap_s: None })) }
fn events(s: &Scn, since: u64, kind: &str) -> Vec<Value> { s.h.journal.since(since, 4000).events.into_iter().filter(|e| e["event"] == kind).collect() }
fn slews(s: &Scn) -> usize { s.mount.entries().iter().filter(|e| e.starts_with("slew ")).count() }

/// A scenario with a polar axis: the site is at night (the Sun is down), the mount tracks and points `ha_deg` of hour angle from the meridian at `dec`.
/// The lock is taken BEFORE the scenario (the order of the solve tests: a lock first, then the turn of the wall clock).
async fn ready(name: &'static str, ha_deg: f64, dec: f64, solar_hour: f64) -> (Scn, std::sync::MutexGuard<'static, ()>) {
    let g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let s = Scn::start(name).await;
    let lon = lon_for(solar_hour);
    s.ok(Command::SetSite { latitude: LAT, longitude: lon }).await;
    *s.switches.speeds.lock().unwrap() = Some(vec![1.0, 8.0, 60.0, 256.0, 720.0]);
    s.connect_sim_mount().await;
    skyctl_mount::simulator::set_sim_polar(Some(skyctl_mount::simulator::SimPolar { for_sky: Some(s.sky.id()), latitude_deg: LAT, longitude_east_deg: lon, ..Default::default() }));
    let ra = (skyctl_tracking::solar::local_sidereal_hours(now_unix(), lon) - ha_deg / 15.0).rem_euclid(24.0);
    skyctl_mount::simulator::set_sim_pointing(&s.sky, ra, dec);
    s.ok(Command::MountTracking { enabled: Some(true), rate: None }).await;
    s.until(15.0, "the position", |st| st.mount.as_ref().is_some_and(|m| m.tracking && m.pointing.as_ref().is_some_and(|p| (p.ra_hours - ra).abs() < 0.01))).await;
    (s, g)
}

fn done(s: Scn) { skyctl_mount::simulator::set_sim_polar(None); s.discard(); }

fn reading(s: &Scn) -> (f64, f64) { let p = s.h.status.borrow().mount.as_ref().unwrap().pointing.clone().unwrap(); (p.ra_hours, p.dec_deg) }

/// East at 256x: 6 degrees take about 5.6 s; the turn stops a little short and ends within the overshoot of the plan, declination untouched, tracking on,
/// the record gone, and the next turn is stopped short by what this one overshot.
#[tokio::test]
async fn a_turn_east_reaches_the_planned_angle_and_puts_tracking_back() {
    let (s, _g) = ready("polar-turn-east", -40.0, 30.0, 23.0).await;
    let (ra0, dec0) = reading(&s);
    let a = s.h.journal.head();
    let plan = s.ok(req(Direction::East, 6.0)).await;
    assert_eq!(plan["speed_x"], 256.0);
    assert!(s.mount.entries().iter().any(|e| e == "slew Primary +"), "{:?}", s.mount.entries());
    s.until_event(40.0, "polar_turn_done", a).await;
    let d = events(&s, a, "polar_turn_done")[0]["detail"].clone();
    let turned = d["turned_deg"].as_f64().unwrap();
    assert!((5.0..6.6).contains(&turned), "turned {turned} of 6: {d}");
    // the status reads the mount every few seconds: wait until it shows where the turn ended
    s.until(20.0, "the reading agrees with the count", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| ((p.ra_hours - ra0).rem_euclid(24.0) * 15.0 - turned).abs() < 0.8)).await;
    let (_, dec1) = reading(&s);
    assert!((dec1 - dec0).abs() < 0.05, "the declination is left alone");
    let e = s.mount.entries();
    assert!(e.iter().any(|x| x == "stop"), "our stop was sent: {e:?}");
    assert_eq!(e.iter().rev().find(|x| x.starts_with("set_tracking")).map(String::as_str), Some("set_tracking true"), "tracking is put back last: {e:?}");
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    let i = s.ok(Command::TestIntent).await;
    assert!(i["log"].as_array().unwrap().iter().any(|k| k == "polar_turn") && i["set"].is_null(), "the record was written and is gone: {i}");
    // the next turn is stopped short by what this one overshot
    let b = s.h.journal.head();
    s.ok(req(Direction::East, 6.0)).await;
    let st = events(&s, b, "polar_turn_started")[0]["detail"]["stop_short_deg"].as_f64().unwrap();
    let over = d["overshoot_deg"].as_f64().unwrap();
    assert!((st - over.min(0.6)).abs() < 1e-6, "stop short {st}, overshoot {over}");
    s.ok(Command::MountStop).await;
    done(s);
}

/// West: the primary axis goes the other way (the reading's right ascension falls), and the turn ends in the same way.
#[tokio::test]
async fn a_turn_west_lowers_the_right_ascension() {
    let (s, _g) = ready("polar-turn-west", 30.0, 30.0, 23.0).await;
    let (ra0, _) = reading(&s);
    let a = s.h.journal.head();
    s.ok(req(Direction::West, 3.0)).await;
    assert!(s.mount.entries().iter().any(|e| e == "slew Primary -"));
    s.until_event(30.0, "polar_turn_done", a).await;
    let (ra1, _) = reading(&s);
    let turned = (ra0 - ra1).rem_euclid(24.0) * 15.0;
    assert!((2.0..3.6).contains(&turned), "turned {turned}");
    done(s);
}

/// The time cap: a turn that is not done in time is stopped, said, and its outcome is a failure with a key.
#[tokio::test]
async fn a_turn_that_takes_too_long_is_stopped_at_the_cap() {
    let (s, _g) = ready("polar-turn-cap", -40.0, 30.0, 23.0).await;
    let a = s.h.journal.head();
    s.ok(Command::PolarTurn(Box::new(TurnReq { direction: Direction::East, deg: 30.0, tube_side: None, counterweight_down: false, margin_deg: 5.0, time_cap_s: Some(2.0) }))).await;
    s.until_event(30.0, "polar_turn_failed", a).await;
    let d = events(&s, a, "polar_turn_failed")[0]["detail"].clone();
    assert_eq!(d["key"], "polar.turn.time_cap", "{d}");
    assert!(d["turned_deg"].as_f64().unwrap() < 10.0, "{d}");
    assert!(s.mount.entries().iter().any(|e| e == "stop"));
    s.until(10.0, "the notice", |st| st.notices.iter().any(|n| n.key.as_deref() == Some("polar.turn.time_cap"))).await;
    done(s);
}

/// Stop motion in the middle: the stop is sent and confirmed, the turn ends as stopped (no failure, no notice), tracking is put back, the record is gone.
#[tokio::test]
async fn stop_motion_in_the_middle_of_a_turn_is_confirmed() {
    let (s, _g) = ready("polar-turn-stop", -40.0, 30.0, 23.0).await;
    let (ra0, _) = reading(&s);
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 20.0)).await;
    s.until(30.0, "the mount turns", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| (p.ra_hours - ra0).rem_euclid(24.0) * 15.0 > 1.0)).await;
    s.ok(Command::MountStop).await;
    s.until_event(15.0, "mount_stop_confirmed", a).await;
    s.until_event(15.0, "polar_turn_stopped", a).await;
    assert!(events(&s, a, "polar_turn_failed").is_empty());
    let d = events(&s, a, "polar_turn_stopped")[0]["detail"].clone();
    assert!(d["turned_deg"].as_f64().unwrap() < 19.0, "{d}");
    assert!(s.mount.entries().iter().any(|e| e == "set_tracking true"));
    let i = s.ok(Command::TestIntent).await;
    assert!(i["set"].is_null(), "{i}");
    // the mount is free again: a second stop is harmless and a new turn is accepted
    s.ok(req(Direction::East, 2.0)).await;
    s.ok(Command::MountStop).await;
    done(s);
}

/// A refused start sends the mount nothing and writes nothing down: no speed stated, no mount, the wrong side of the meridian, the Sun in the way, a
/// capture running, a pad move of ours.
#[tokio::test]
async fn a_refused_turn_changes_nothing() {
    // no mount
    let g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let s = Scn::start("polar-turn-refused-nomount").await;
    let e = s.cmd(req(Direction::East, 6.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.check.no_mount", "{e}");
    s.discard();
    drop(g);
    // a mount that does not state its speeds
    let (s, _g) = ready("polar-turn-refused", -40.0, 30.0, 23.0).await;
    *s.switches.speeds.lock().unwrap() = Some(vec![]);
    let e = s.cmd(req(Direction::East, 6.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.turn.no_speed", "{e}");
    *s.switches.speeds.lock().unwrap() = Some(vec![60.0, 256.0]);
    // toward the meridian (east of it, turning west)
    let e = s.cmd(req(Direction::West, 6.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.turn.toward_the_meridian", "{e}");
    // more than a half turn
    let e = s.cmd(req(Direction::East, 200.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.turn.bad_angle", "{e}");
    // a pad move of ours owns the mount
    s.ok(Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false }).await;
    let n = slews(&s);
    let e = s.cmd(req(Direction::East, 6.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.check.moving", "{e}");
    assert_eq!(slews(&s), n, "nothing was sent");
    s.ok(Command::MountStop).await;
    let before = s.mount.entries().len();
    // the Sun in the way: it is up (15 o'clock by the Sun), 45 degrees west of the meridian, and the mount looks at it
    s.ok(Command::SetSite { latitude: LAT, longitude: lon_for(15.0) }).await;
    let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now_unix());
    skyctl_mount::simulator::set_sim_pointing(&s.sky, sra, sdec + 3.0);
    s.until(15.0, "the mount looks at the Sun", |st| st.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| (p.ra_hours - sra).abs() < 0.05)).await;
    let before = before.max(s.mount.entries().len());
    let e = s.cmd(req(Direction::West, 6.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.turn.sun", "{e}");
    assert_eq!(s.mount.entries().len(), before, "nothing was sent to the mount: {:?}", s.mount.entries());
    let i = s.ok(Command::TestIntent).await;
    assert!(!i["log"].as_array().unwrap().iter().any(|k| k == "polar_turn") && i["set"].is_null(), "no record: {i}");
    done(s);
}

/// A recording running: the turn is refused, and during a turn a recording, a Go to and a pad move are refused (and nothing else takes the mount).
#[tokio::test]
async fn nothing_else_takes_the_mount_during_a_turn_and_a_recording_blocks_one() {
    let (s, _g) = ready("polar-turn-owner", -40.0, 30.0, 23.0).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.first_picture().await;
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 20.0)).await;
    let bursts = Command::CaptureBursts { name: None, frames: Some(2), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None };
    for c in [bursts, Command::MountGoto { target: "jupiter".into(), allow_unsynced_clock: true, allow_below_horizon: true }, Command::MountSlew { axis: skyctl_core::Axis::Primary, speed: 8.0, lease_ms: Some(5000), renew: false }, Command::MountHome { switched_on_at_home: false }] {
        let e = s.cmd(c).await.unwrap_err();
        assert_eq!(key_of(&e), "polar.turn.busy", "{e}");
    }
    let e = s.cmd(req(Direction::East, 5.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.turn.busy", "{e}");
    s.ok(Command::MountStop).await;
    s.until_event(15.0, "polar_turn_stopped", a).await;
    // a recording running refuses the turn
    s.ok(Command::CaptureBursts { name: None, frames: Some(1_000_000), seconds: None, interval_s: None, bursts: Some(1), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(20.0, "a recording runs", |st| st.capture.state != "idle").await;
    let n = slews(&s);
    let e = s.cmd(req(Direction::East, 6.0)).await.unwrap_err();
    assert_eq!(key_of(&e), "polar.check.capturing", "{e}");
    assert_eq!(slews(&s), n);
    s.ok(Command::CaptureStop).await;
    done(s);
}

/// A clutch that is open: the mount does not move, it is stopped after the 5 seconds and the turn fails with a reason.
#[tokio::test]
async fn a_mount_that_does_not_move_is_stopped() {
    let (s, _g) = ready("polar-turn-nomotion", -40.0, 30.0, 23.0).await;
    s.switches.ignore_slew.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 6.0)).await;
    s.until_event(40.0, "polar_turn_failed", a).await;
    assert_eq!(events(&s, a, "polar_turn_failed")[0]["detail"]["key"], "polar.turn.no_motion");
    assert!(s.mount.entries().iter().any(|e| e == "stop"));
    done(s);
}

/// East and west swapped: the reading goes the other way, the turn is stopped after 2 seconds.
#[tokio::test]
async fn a_mount_that_turns_the_wrong_way_is_stopped() {
    let (s, _g) = ready("polar-turn-wrongway", -40.0, 30.0, 23.0).await;
    s.switches.invert_slew.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 6.0)).await;
    s.until_event(30.0, "polar_turn_failed", a).await;
    assert_eq!(events(&s, a, "polar_turn_failed")[0]["detail"]["key"], "polar.turn.wrong_way");
    done(s);
}

/// The declination moves with the turn: stopped at once.
#[tokio::test]
async fn a_turn_that_moves_the_declination_is_stopped() {
    let (s, _g) = ready("polar-turn-dec", -40.0, 30.0, 23.0).await;
    s.switches.drag_dec.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 20.0)).await;
    s.until_event(30.0, "polar_turn_failed", a).await;
    assert_eq!(events(&s, a, "polar_turn_failed")[0]["detail"]["key"], "polar.turn.dec_moved");
    done(s);
}

/// A stop the mount does not obey: it is resent (ADR 0030), and the turn says the stop was not confirmed.
#[tokio::test]
async fn a_stop_that_does_not_take_is_resent_and_then_reported() {
    let (s, _g) = ready("polar-turn-stuck", -40.0, 30.0, 23.0).await;
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 20.0)).await;
    s.switches.report_slewing.store(true, std::sync::atomic::Ordering::SeqCst);
    s.ok(Command::MountStop).await;
    s.until_event(30.0, "polar_turn_failed", a).await;
    assert_eq!(events(&s, a, "polar_turn_failed")[0]["detail"]["key"], "polar.turn.stop_unconfirmed");
    assert!(s.mount.entries().iter().any(|e| e == "stop_again"), "{:?}", s.mount.entries());
    s.switches.report_slewing.store(false, std::sync::atomic::Ordering::SeqCst);
    done(s);
}

/// The link goes during a turn: the turn ends as failed and the record does not stay.
#[tokio::test]
async fn a_lost_link_ends_the_turn_with_a_reason() {
    let (s, _g) = ready("polar-turn-link", -40.0, 30.0, 23.0).await;
    let a = s.h.journal.head();
    s.ok(req(Direction::East, 20.0)).await;
    s.switches.link_dead.store(true, std::sync::atomic::Ordering::SeqCst);
    s.until_event(30.0, "polar_turn_failed", a).await;
    assert_eq!(events(&s, a, "polar_turn_failed")[0]["detail"]["key"], "polar.turn.link_lost");
    s.switches.link_dead.store(false, std::sync::atomic::Ordering::SeqCst);
    done(s);
}

/// A kill in the middle of a turn (simulated by the record the dead process left): the next start sends our stop and confirms it.
#[tokio::test]
async fn a_start_after_a_kill_during_a_turn_stops_the_mount() {
    let rec = json!({ "kind": "polar_turn", "bounded": false, "mount": null, "since_unix": 1 }).to_string();
    let s = Scn::start_with("polar-turn-kill", |d| std::fs::write(d.join("motion-intent.json"), &rec).unwrap()).await;
    let since = s.h.journal.head();
    s.connect_sim_mount().await;
    let e = s.h.journal.since(since, 4000).events.into_iter().find(|e| e["event"] == "motion_intent_recovered").expect("the record was found");
    assert_eq!(e["detail"]["kind"], "polar_turn");
    assert!(s.mount.entries().iter().any(|e| e == "stop"), "{:?}", s.mount.entries());
    s.discard();
}
