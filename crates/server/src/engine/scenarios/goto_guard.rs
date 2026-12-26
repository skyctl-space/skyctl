//! The Go to of the sky (ADR 0070, I2): the Sun guard for every source, the one-use ticket, and a `check_only` that moves nothing.
//! No golden files: each test asserts what it is about, against the ledger of what the engine sent to the simulated mount.
use super::harness::*;
use super::super::*;
use super::super::goto_point::{self, GotoReq, GotoWhat};

fn now_unix() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

/// A site (latitude 20) where it is `solar_hour` o'clock by the Sun now, so the Sun is up at 11 and down at 23.
async fn site_at(s: &Scn, solar_hour: f64) {
    let utc_h = now_unix() % 86400.0 / 3600.0;
    let lon = (((solar_hour - utc_h) * 15.0 + 180.0).rem_euclid(360.0)) - 180.0;
    s.ok(Command::SetSite { latitude: 20.0, longitude: lon }).await;
}

/// A point the given number of degrees (in declination) from where the Sun is now; the Sun's place is of date, the point is J2000, so a
/// few tenths of a degree of precession stay inside the margins the tests use.
fn point_from_sun(deg: f64) -> (f64, f64) {
    let (ra, dec) = skyctl_tracking::solar::sun_equatorial(now_unix());
    (ra, if dec + deg < 85.0 { dec + deg } else { dec - deg })
}

fn req(what: GotoWhat) -> GotoReq { GotoReq { what, check_only: false, allow_unsynced_clock: true, allow_below_horizon: false, allow_near_sun: false, ticket: None, cards: vec![] } }
fn point((ra, dec): (f64, f64)) -> GotoWhat { GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: Some("Test point".into()), user: false } }
fn gotos(s: &Scn) -> usize { s.mount.entries().iter().filter(|e| *e == "goto").count() }
fn key_of(e: &str) -> String { crate::msg::lookup(e).map(|(k, _)| k).unwrap_or_else(|| format!("(no key) {e}")) }

async fn started(name: &'static str, solar_hour: f64) -> Scn {
    guard_for_test_default();
    let s = Scn::start(name).await;
    site_at(&s, solar_hour).await;
    s.connect_sim_mount().await;
    s
}

fn guard_for_test_default() { goto_point::guard_for_test(15.0); }

/// R2: a point is refused within 15 degrees of the Sun while it is up, accepted beyond; with the Sun down it is accepted.
#[tokio::test]
async fn a_point_near_the_sun_is_refused_whatever_it_is_called() {
    let s = started("goto-guard-point", 11.0).await;
    let near = s.cmd(Command::MountGotoSky(Box::new(req(point(point_from_sun(12.0)))))).await;
    let e = near.expect_err("12 degrees from the Sun, which is up");
    assert_eq!(key_of(&e), "error.goto.point_near_the_sun", "{e}");
    assert_eq!(gotos(&s), 0, "nothing was sent to the mount");
    s.ok(Command::MountGotoSky(Box::new(req(point(point_from_sun(40.0)))))).await;
    assert_eq!(gotos(&s), 1, "40 degrees from the Sun goes");
    s.until(40.0, "the Go to is done", |st| st.goto.is_none()).await;
    s.discard();
    // the Sun down: the same place is not guarded (it is below the horizon, so the person says so)
    let s = started("goto-guard-point-night", 23.0).await;
    let mut r = req(point(point_from_sun(12.0)));
    r.allow_below_horizon = true;
    s.ok(Command::MountGotoSky(Box::new(r))).await;
    assert_eq!(gotos(&s), 1);
    s.discard();
}

/// R2 for the bodies: the planets and the Moon get the same guard (a daytime Go to Venus can end beside the Sun), and the Sun itself is not "near" itself.
/// The distance is made 180 degrees so that every body is near, whatever day the test runs on.
#[tokio::test]
async fn a_daytime_go_to_venus_beside_the_sun_is_refused() {
    goto_point::guard_for_test(180.0);
    let s = Scn::start("goto-guard-body").await;
    site_at(&s, 11.0).await;
    s.connect_sim_mount().await;
    for b in ["venus", "moon", "jupiter"] {
        let mut r = req(GotoWhat::Body(b.into()));
        r.allow_below_horizon = true; // the Moon may be down on the day the test runs: the guard is what is asked about
        let e = s.cmd(Command::MountGotoSky(Box::new(r))).await.expect_err(b);
        assert_eq!(key_of(&e), "error.goto.near_the_sun", "{b}: {e}");
    }
    // the old command is guarded too
    let e = s.cmd(Command::MountGoto { target: "mars".into(), allow_unsynced_clock: true, allow_below_horizon: true }).await.expect_err("mars");
    assert_eq!(key_of(&e), "error.goto.near_the_sun", "{e}");
    assert_eq!(gotos(&s), 0);
    s.ok(Command::MountGotoSky(Box::new(req(GotoWhat::Body("sun".into()))))).await;
    assert_eq!(gotos(&s), 1, "the Sun goes through the solar Go to");
    s.discard();
}

/// R4: an override needs the ticket a check_only gave for this very target, once, within its life.
#[tokio::test]
async fn an_override_without_its_ticket_is_refused_and_a_ticket_is_one_use_and_bound() {
    let s = started("goto-guard-ticket", 11.0).await;
    let here = point(point_from_sun(12.0));
    let other = point(point_from_sun(8.0)); // another place, more than an arcminute away
    let mut ask = req(here.clone());
    ask.check_only = true;
    let v = s.ok(Command::MountGotoSky(Box::new(ask.clone()))).await;
    assert_eq!((v["would"].clone(), v["kind"].clone(), v["reason_key"].clone()), (json!("refuse"), json!("sun"), json!("error.goto.point_near_the_sun")), "{v}");
    assert_eq!(v["near_sun"]["expires_s"], 60);
    assert!(v["separation_sun_deg"].as_f64().unwrap() < 15.0);
    let ticket = v["near_sun"]["ticket"].as_str().unwrap().to_string();
    let with = |what: GotoWhat, t: Option<&str>| { let mut r = req(what); r.allow_near_sun = true; r.ticket = t.map(String::from); Command::MountGotoSky(Box::new(r)) };
    // no ticket, a made-up ticket, a ticket for another target: refused, and nothing moved
    for t in [None, Some("made-up")] {
        assert_eq!(key_of(&s.cmd(with(here.clone(), t)).await.unwrap_err()), "error.goto.ticket_invalid");
    }
    assert_eq!(key_of(&s.cmd(with(other, Some(&ticket))).await.unwrap_err()), "error.goto.ticket_invalid", "bound to the target");
    assert_eq!(key_of(&s.cmd(with(here.clone(), Some(&ticket))).await.unwrap_err()), "error.goto.ticket_invalid", "and a try with the wrong target used it up");
    assert_eq!(gotos(&s), 0);
    // a fresh ticket works once
    let v = s.ok(Command::MountGotoSky(Box::new(ask.clone()))).await;
    let ticket = v["near_sun"]["ticket"].as_str().unwrap().to_string();
    s.ok(with(here.clone(), Some(&ticket))).await;
    assert_eq!(gotos(&s), 1);
    s.until(40.0, "the Go to is done", |st| st.goto.is_none()).await;
    assert_eq!(key_of(&s.cmd(with(here, Some(&ticket))).await.unwrap_err()), "error.goto.ticket_invalid", "used once");
    assert_eq!(gotos(&s), 1);
    s.discard();
}

#[tokio::test]
async fn a_ticket_expires() {
    goto_point::ticket_life_for_test(Duration::from_millis(300));
    let s = started("goto-guard-expiry", 11.0).await;
    let here = point(point_from_sun(12.0));
    let mut ask = req(here.clone());
    ask.check_only = true;
    let v = s.ok(Command::MountGotoSky(Box::new(ask))).await;
    let ticket = v["near_sun"]["ticket"].as_str().unwrap().to_string();
    tokio::time::sleep(Duration::from_millis(500)).await; // the ticket's life is shortened for this test: the wait is its own expiry, not a condition of the engine
    let mut r = req(here);
    r.allow_near_sun = true;
    r.ticket = Some(ticket);
    assert_eq!(key_of(&s.cmd(Command::MountGotoSky(Box::new(r))).await.unwrap_err()), "error.goto.ticket_invalid");
    assert_eq!(gotos(&s), 0);
    s.discard();
}

/// R3/R4: a check_only sends the mount nothing at all, whatever it answers.
#[tokio::test]
async fn a_check_only_never_moves() {
    let s = started("goto-guard-check-only", 11.0).await;
    let before = s.mount.entries();
    for what in [point(point_from_sun(40.0)), point(point_from_sun(12.0)), GotoWhat::Body("jupiter".into()), GotoWhat::Body("sun".into())] {
        let mut r = req(what);
        r.check_only = true;
        r.allow_below_horizon = true;
        let v = s.ok(Command::MountGotoSky(Box::new(r))).await;
        assert!(v["would"].is_string() && v["ra_hours"].is_number() && v["separation_sun_deg"].is_number() && v["alt_deg"].is_number(), "{v}");
    }
    let after = s.mount.entries();
    assert_eq!(before.len(), after.len(), "a check_only sent {:?}", &after[before.len()..]);
    assert!(s.h.status.borrow().goto.is_none());
    // the far point would go, with the kind the page words
    let mut r = req(point(point_from_sun(40.0)));
    r.check_only = true;
    let v = s.ok(Command::MountGotoSky(Box::new(r))).await;
    assert_eq!(v["would"], "go", "{v}");
    assert!(v["kind"] == "trackoff" || v["kind"] == "ok" || v["kind"] == "leave", "{v}");
    s.discard();
}

/// Issue #677: a flip is said by `check_only` where the driver knows it, next to the sky distance, and is left out where it does not.
#[tokio::test]
async fn a_check_only_says_the_flip_and_the_axis_turn_where_the_mount_knows_them() {
    let s = started("goto-guard-flip", 11.0).await;
    let mut r = req(point(point_from_sun(40.0)));
    r.check_only = true;
    let v = s.ok(Command::MountGotoSky(Box::new(r.clone()))).await;
    assert!(v.get("flip").is_none() && v.get("axis_turn").is_none(), "the simulator does not know: {v}");
    *s.switches.preview.lock().unwrap() = Some(skyctl_core::GotoPreview { ra_axis_deg: 177.04, dec_axis_deg: 119.96, flip: true });
    let v = s.ok(Command::MountGotoSky(Box::new(r))).await;
    assert_eq!((v["flip"].as_bool(), v["axis_turn"]["ra_deg"].as_f64(), v["axis_turn"]["dec_deg"].as_f64()), (Some(true), Some(177.0), Some(120.0)), "{v}");
    assert_eq!(v["would"], "go", "{v}");
    s.discard();
}

/// The name of a Go to a coordinate is in `status.goto.name`.
#[tokio::test]
async fn the_name_of_a_point_is_in_the_goto_status() {
    let s = started("goto-guard-name", 11.0).await;
    s.ok(Command::MountGotoSky(Box::new(req(point(point_from_sun(40.0)))))).await;
    s.until(10.0, "the status says where it goes", |st| st.goto.as_ref().is_some_and(|g| g.target == "point" && g.name.as_deref() == Some("Test point"))).await;
    s.discard();
}

// ---- forbidden positions of an optical setup (issue #430) ----

async fn save_limits(s: &Scn, limits: Value) { s.ok(Command::SaveSetup { name: "Newton".into(), body: json!({ "limits": limits }) }).await; }

/// A far point whose altitude is between 8 and 80 degrees (so a limit above or below it can be chosen), and that altitude.
async fn mid_point(s: &Scn) -> (GotoWhat, f64) {
    for d in [40.0, 30.0, 50.0, 60.0, 25.0] {
        let what = point(point_from_sun(d));
        let mut r = req(what.clone());
        r.check_only = true;
        r.allow_below_horizon = true;
        let alt = s.ok(Command::MountGotoSky(Box::new(r))).await["alt_deg"].as_f64().unwrap();
        if (8.0..80.0).contains(&alt) { return (what, alt); }
    }
    panic!("no point at a middle altitude today");
}

#[tokio::test]
async fn a_target_under_the_setups_lowest_altitude_is_refused_and_check_only_says_so_and_moves_nothing() {
    let s = started("goto-limits-alt", 11.0).await;
    let (what, alt) = mid_point(&s).await;
    // no setup, no limit
    let mut r = req(what.clone());
    r.check_only = true;
    assert_eq!(s.ok(Command::MountGotoSky(Box::new(r.clone()))).await["would"], "go");
    save_limits(&s, json!({ "min_altitude_deg": alt + 3.0 })).await;
    let before = s.mount.entries();
    let v = s.ok(Command::MountGotoSky(Box::new(r.clone()))).await;
    assert_eq!((v["would"].clone(), v["kind"].clone(), v["reason_key"].clone()), (json!("refuse"), json!("limit"), json!("error.goto.limit_target_altitude")), "{v}");
    assert_eq!(s.mount.entries().len(), before.len(), "a check_only sent the mount something");
    let e = s.cmd(Command::MountGotoSky(Box::new(req(what.clone())))).await.expect_err("under the limit");
    assert_eq!(key_of(&e), "error.goto.limit_target_altitude", "{e}");
    assert!(e.contains("Newton"), "{e}");
    assert_eq!(gotos(&s), 0, "nothing was sent to the mount");
    // the old body command is judged too: the Sun is far under 85 degrees
    save_limits(&s, json!({ "min_altitude_deg": 85.0 })).await;
    let e = s.cmd(Command::MountGoto { target: "sun".into(), allow_unsynced_clock: true, allow_below_horizon: false }).await.expect_err("sun");
    assert_eq!(key_of(&e), "error.goto.limit_target_altitude", "{e}");
    assert_eq!(gotos(&s), 0);
    // under the limit by the other side: goes
    save_limits(&s, json!({ "min_altitude_deg": alt - 3.0 })).await;
    s.ok(Command::MountGotoSky(Box::new(req(what)))).await;
    assert_eq!(gotos(&s), 1);
    s.discard();
}

#[tokio::test]
async fn an_hour_angle_range_refuses_a_target_outside_it_and_limits_survive_a_resave() {
    let s = started("goto-limits-ha", 11.0).await;
    let (what, _) = mid_point(&s).await;
    // a range that cannot hold the target whatever its hour angle is: a sliver of 0.01 h far from it is found by trying both halves of the sky
    let mut refused = false;
    for (a, b) in [(-12.0, -11.0), (11.0, 12.0), (-0.5, 0.5), (5.0, 6.0), (-6.0, -5.0)] {
        save_limits(&s, json!({ "ha_min_hours": a, "ha_max_hours": b })).await;
        if let Err(e) = s.cmd(Command::MountGotoSky(Box::new(req(what.clone())))).await {
            assert_eq!(key_of(&e), "error.goto.limit_target_hour_angle", "{e}");
            refused = true;
            break;
        }
        s.until(40.0, "the Go to is done", |st| st.goto.is_none()).await;
    }
    assert!(refused, "one of the slivers must exclude the target");
    // saving the setup again without a word of limits keeps them
    s.ok(Command::SaveSetup { name: "Newton".into(), body: json!({ "notes": "renamed notes" }) }).await;
    let l = s.ok(Command::ListSetups).await;
    assert!(l["setups"][0]["limits"]["ha_min_hours"].is_number(), "{l}");
    // and null clears them
    s.ok(Command::SaveSetup { name: "Newton".into(), body: json!({ "limits": null }) }).await;
    let l = s.ok(Command::ListSetups).await;
    assert!(l["setups"][0].get("limits").is_none(), "{l}");
    // a wrong range is refused when saving
    let e = s.cmd(Command::SaveSetup { name: "Newton".into(), body: json!({ "limits": { "ha_min_hours": 3.0, "ha_max_hours": -3.0 } }) }).await.expect_err("wrong range");
    assert!(e.contains("hour angle"), "{e}");
    s.discard();
}

/// The pictures of a night object carry its name and the cards stacking tools sort by: a Go to to a named point, then a FITS single and a sequence.
#[tokio::test]
async fn pictures_after_a_go_to_carry_the_target_and_the_stacking_cards() {
    let s = started("goto-fits-cards", 23.0).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetProfile { id: "other".into() }).await;
    s.ok(Command::SetOptics { focal_length_mm: Some(480.0), focal_multiplier: 1.0, pixel_size_um: Some(3.76), binning: 1 }).await;
    s.first_picture().await;
    let goto = GotoReq { allow_below_horizon: true, ..req(point(point_from_sun(90.0))) };
    s.ok(Command::MountGotoSky(Box::new(goto))).await;
    s.until(40.0, "the Go to is done", |st| st.goto.is_none()).await;
    s.ok(Command::CaptureSingle { name: None, format: Some("fits".into()) }).await;
    s.until(20.0, "the single is saved", |st| st.capture.phase == "saved").await;
    let header = |rel: String| String::from_utf8_lossy(&std::fs::read(s.dir.join("data").join(rel)).unwrap()[..2880]).to_string();
    let h = header(s.h.status.borrow().capture.last_file.clone().unwrap());
    for c in ["OBJECT  = 'Test point'", "IMAGETYP= 'Light Frame'", "OFFSET  =", "XBINNING=                    1", "XPIXSZ  =                3.760", "FOCALLEN=                480.0"] {
        assert!(h.contains(c), "{c} missing in {h}");
    }
    assert!(!h.contains("SITE") && !h.contains("OBSGEO"), "no place in the file: {h}");
    s.ok(Command::CaptureBursts { name: None, frames: Some(2), seconds: None, interval_s: None, bursts: None, format: Some("fits".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(30.0, "the sequence is written", |st| st.capture.state == "idle" && st.capture.stopping.is_none() && st.capture.last_file.as_ref().is_some_and(|f| f.contains("seq_"))).await;
    let folder = s.h.status.borrow().capture.last_file.clone().unwrap();
    let dir = s.dir.join("data").join(&folder);
    let first = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "fits")).unwrap();
    let h = String::from_utf8_lossy(&std::fs::read(first).unwrap()[..2880]).to_string();
    assert!(h.contains("OBJECT  = 'Test point'") && h.contains("IMAGETYP= 'Light Frame'"), "{h}");
}

/// A Go to to something that is not the tracked body ends the picture tracker with a notice; the mount's own tracking is left alone. A Go to the
/// same body leaves the tracker as it is.
#[tokio::test]
async fn a_go_to_elsewhere_stops_the_tracker_and_the_same_body_keeps_it() {
    let s = started("goto-stops-tracker", 11.0).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim_cooled".into() }).await;
    s.first_picture().await;
    s.ok(Command::StartTracking { mode: "sun_disc".into(), x: None, y: None, radius: None }).await;
    s.until(20.0, "the tracker runs", |st| st.tracking.is_some()).await;
    let stops = |s: &Scn| s.mount.entries().iter().filter(|e| e.as_str() == "set_tracking false").count();
    let before = stops(&s);
    // the same body: the tracker stays
    s.ok(Command::MountGotoSky(Box::new(req(GotoWhat::Body("sun".into()))))).await;
    assert!(s.h.status.borrow().tracking.is_some(), "going to the Sun keeps the Sun's tracker");
    assert!(s.h.status.borrow().notices.iter().all(|n| n.key.as_deref() != Some("notice.tracking_stopped_for_goto")));
    s.until(40.0, "the Go to is done", |st| st.goto.is_none()).await;
    // elsewhere: the tracker and guiding end, with a notice
    s.ok(Command::MountGotoSky(Box::new(req(point(point_from_sun(40.0)))))).await;
    s.until(10.0, "the tracker is off", |st| st.tracking.is_none() && st.guiding.state == "off").await;
    let notice = s.h.status.borrow().notices.iter().find(|n| n.key.as_deref() == Some("notice.tracking_stopped_for_goto")).cloned();
    assert!(notice.is_some_and(|n| n.text.contains("Tracking of the Sun stopped") && n.text.contains("Test point")), "the notice names both");
    assert_eq!(stops(&s), before, "the mount's own tracking was not switched off by us");
    s.until(40.0, "the Go to is done", |st| st.goto.is_none()).await;
    s.discard();
}
