//! The unattended meridian flip on the simulators (ADR 0079): the jump between the two sides is learned and used, the target is given time to come
//! back, a large framing error is corrected by a Go to, a framing that is not reached is asked about and then gone on from, and a recording paused
//! for a flip carries on with the same names. Real-time tests: each waits for conditions (never for times) and takes `real_time_turn()`.
//! Simulator only: the simulated mount never turns the picture, so a turned-over flip is played by mirroring the Sun during the slew.

use crate::engine::{spawn_with_sky, Command, Handle};
use crate::preview;
use crate::status::Status;
use crate::storage::Storage;
use serde_json::{json, Value};
use skyctl_core::sim::SimSky;
use skyctl_core::Vec2;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Rig { h: Handle, sky: SimSky, dir: std::path::PathBuf, _turn: tokio::sync::SemaphorePermit<'static> }

impl Drop for Rig { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

async fn start() -> Rig {
    let _turn = crate::engine::real_time_turn().await;
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("skyctl-flipun-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    Rig { h, sky, dir, _turn }
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

impl Rig {
    async fn until(&self, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs * crate::engine::test_slack() {
            if f(&self.h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        let s = self.h.status.borrow();
        panic!("{what}: not within {secs} s (sun {:?}, tracking {:?}, guiding {} {:?}, flip {:?}, last flip {:?}, error {:?})", s.sun.map(|l| (l.pos.x, l.pos.y, l.radius)), s.tracking.as_ref().map(|t| (t.x, t.y, t.lost)), s.guiding.state, s.guiding.error_px, s.flip.as_ref().map(|f| (f.phase, f.elapsed_s)), s.last_flip.as_ref().and_then(|l| l.get("result").cloned()), s.error);
    }
    async fn event(&self, secs: f64, kind: &str, since: u64) -> Value {
        let t0 = Instant::now();
        loop {
            if let Some(e) = self.h.journal.since(since, 4000).events.into_iter().find(|e| e["event"] == kind) { return e; }
            assert!(t0.elapsed().as_secs_f64() < secs * crate::engine::test_slack(), "no `{kind}` event within {secs} s");
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    }
    fn events(&self, since: u64, kind: &str) -> Vec<Value> { self.h.journal.since(since, 4000).events.into_iter().filter(|e| e["event"] == kind).collect() }
    /// A Sun session as the owner's: the site where the Sun crossed the meridian ten minutes ago, tracked and calibrated, the mount pointing at the Sun.
    async fn up(&self) {
        let h = &self.h;
        let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now());
        let lst0 = skyctl_tracking::solar::local_sidereal_hours(now(), 0.0);
        let lon = ((sra + 10.0 / 60.0 - lst0) * 15.0 + 180.0).rem_euclid(360.0) - 180.0;
        h.call(Command::SetSite { latitude: 20.0, longitude: lon }).await.unwrap();
        h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
        h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
        h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
        h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
        self.until(15.0, "the Sun is found", |s| s.sun.is_some()).await;
        h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
        self.until(15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
        h.call(Command::Calibrate).await.unwrap();
        self.until(120.0, "the calibration finishes", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
        skyctl_mount::simulator::set_sim_pointing(&self.sky, sra, sdec);
        self.until(30.0, "the mount reports it points at the Sun", |s| s.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| (p.ra_hours - sra).abs() < 0.01 && p.age_s < 5.0)).await;
        // the Sun is framed off the middle, as the owner frames a limb
        self.sky.nudge(Vec2::new(200.0, 100.0));
        self.until(20.0, "the Sun model follows", |s| s.sun.is_some_and(|p| (p.pos.x - 840.0).abs() < 60.0 && (p.pos.y - 580.0).abs() < 60.0)).await;
    }
    async fn finished(&self, secs: f64) -> Value {
        self.until(secs, "the flip is finished", |s| s.flip.is_none() && s.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
        self.h.status.borrow().last_flip.clone().unwrap()
    }
}

/// The jump between the two sides is learned when the target is steady at its framing after a flip that turned the mount over, kept, and used by the
/// next flip as `recorded position + jump`; the first flip, with none known, invented nothing.
#[tokio::test]
#[ignore = "slow (about a minute each, real time): run with --ignored when the flip changes"]
async fn the_flip_jump_is_learned_after_a_flip_and_aims_the_next_one() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    // the simulated mount lands 0.004 h and 0.5 degrees from where it is sent: that is the jump to learn
    skyctl_mount::simulator::set_sim_goto_shortfall(&r.sky, 0.004, 0.5);
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0)); // the turned-over picture shows the Sun mirrored
    let l = r.finished(120.0).await;
    assert!(l["turned_over"] == json!(true) && l["result"].as_str().unwrap().starts_with("done"), "{l}");
    assert!(r.events(since, "flip_jump_used").is_empty(), "with no jump known the flip aims where the mount was");
    let learned = r.event(60.0, "flip_jump_learned", since).await["detail"].clone();
    let (jra, jdec) = (learned["jump"][0].as_f64().unwrap(), learned["jump"][1].as_f64().unwrap());
    assert!((jdec - 0.5).abs() < 0.05, "{learned}");
    let want_ra = 0.004 * 15.0 * skyctl_tracking::solar::sun_equatorial(now()).1.to_radians().cos();
    assert!((jra - want_ra).abs() < 0.03, "{learned} wanted {want_ra}");
    r.until(10.0, "the Aim tab's number", |s| s.mount.as_ref().and_then(|m| m.flip_jump.as_ref()).is_some_and(|j| (j.ddec_deg - jdec).abs() < 1e-9 && j.n == 1)).await;
    // kept for the next session: the file says so
    let cfg = crate::config::read(&r.dir.join("cfg.json"));
    assert!(cfg.get("flip_jumps").and_then(|v| v.as_object()).is_some_and(|m| m.len() == 1), "{cfg:?}");
    // the next flip uses it
    let since2 = r.h.journal.head();
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    let used = r.event(15.0, "flip_jump_used", since2).await["detail"].clone();
    assert!((used["ddec_deg"].as_f64().unwrap() - jdec).abs() < 1e-9, "{used}");
    let pre_dec = r.h.status.borrow().last_flip.as_ref().and_then(|l| l.pointer("/pre/dec_deg")).and_then(|v| v.as_f64()).unwrap();
    assert!((used["aim_dec_deg"].as_f64().unwrap() - (pre_dec + jdec)).abs() < 0.02, "{used} from {pre_dec}");
}

/// The tracker flickering while the target is brought back (lost for 20 seconds, then found) does not end the flip: it waits and finishes.
#[tokio::test]
#[ignore = "slow (about a minute each, real time): run with --ignored when the flip changes"]
async fn a_flip_waits_for_the_target_to_come_back_while_it_centres() {
    let r = start().await;
    r.up().await;
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0));
    r.until(60.0, "centring", |s| s.flip.as_ref().is_some_and(|f| f.phase == "centring" || f.phase == "nudging")).await;
    r.sky.nudge(Vec2::new(3000.0, 0.0)); // the target goes out of view (a cloud, a limb arc too thin to fit)
    r.until(20.0, "the tracker loses it", |s| s.tracking.as_ref().is_some_and(|t| t.lost)).await;
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < 22.0 {
        assert!(r.h.status.borrow().flip.is_some(), "the flip gave up after {:.0} s: {:?}", t0.elapsed().as_secs_f64(), r.h.status.borrow().last_flip);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    r.sky.nudge(Vec2::new(-3000.0, 0.0));
    let l = r.finished(180.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done"), "{l}");
    assert_eq!(r.h.status.borrow().guiding.state, "guiding", "guiding went on by itself");
}

/// A framing error too large for guide pulses is corrected by a Go to by the amount the picture shows, then the guider finishes it: the target ends
/// within the tolerance, and that is recorded (target, achieved, error).
#[tokio::test]
#[ignore = "slow (about a minute each, real time): run with --ignored when the flip changes"]
async fn a_large_framing_error_is_corrected_by_a_go_to_and_recorded() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    let scale = r.h.status.borrow().optics.scale_arcsec_per_px.unwrap();
    let k = 3600.0 / scale;
    // after the flip's Go to the Sun shows 300 px to the right of its framing: work out the sky error that does that on the simulated axes
    let (p, q) = skyctl_core::sim::axis_dirs();
    let d = Vec2::new(200.0 + 300.0, 100.0);
    let (e, n) = (-(d.x * p.x + d.y * p.y) / k, -(d.x * q.x + d.y * q.y) / k);
    skyctl_mount::simulator::set_sim_goto_error_oriented(&r.sky, e, n, k);
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    let l = r.finished(240.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done"), "{l}");
    let nudge = r.event(5.0, "flip_nudge", since).await["detail"].clone();
    assert!(nudge["error_px"].as_f64().unwrap() > 200.0, "{nudge}");
    assert!(l["total_s"].as_f64().unwrap() < 120.0, "converged in well under the old four minutes: {l}");
    let err = l["framing"]["error_px"].as_f64().unwrap();
    assert!(err <= 30.0, "{l}");
    assert!(l["framing"]["target"].is_array() && l["framing"]["achieved"].is_array(), "{l}");
}

/// A framing that is not reached asks the owner (numbers, 60 s) and goes on by itself at the best framing with a warning that says how far off.
#[tokio::test]
#[ignore = "slow (about a minute each, real time): run with --ignored when the flip changes"]
async fn a_framing_that_is_not_reached_asks_and_then_goes_on_by_itself() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    // a tolerance no guider reaches, and a short limit and a short wait, so the test does not need minutes
    r.h.call(Command::TestFlipFraming { limit_s: 3.0, ask_s: 4.0, tolerance_px: 0.001, cloud_patience_s: 900.0 }).await.unwrap();
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0));
    r.until(60.0, "the flip asks", |s| s.flip_ask.is_some()).await;
    {
        let s = r.h.status.borrow();
        let a = s.flip_ask.as_ref().unwrap();
        assert!(a.px > 0.0 && a.remaining_s <= 4.0, "{}", a.px);
    }
    // the owner does not answer: the flip goes on, and says how far off
    let l = r.finished(60.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done, but"), "{l}");
    assert!(r.h.status.borrow().notices.iter().any(|n| n.text.contains("px from its framing")), "the warning names the distance");
    assert_eq!(r.events(since, "flip_answered")[0]["detail"]["answer"], json!("timeout"));
    assert!(l["framing"]["asked"] == json!(true) && l["framing"]["error_px"].is_number(), "{l}");
}

/// The answer `resume` goes on at once, without the timeout.
#[tokio::test]
#[ignore = "slow (about a minute each, real time): run with --ignored when the flip changes"]
async fn the_answer_resume_goes_on_at_once() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    r.h.call(Command::TestFlipFraming { limit_s: 3.0, ask_s: 600.0, tolerance_px: 0.001, cloud_patience_s: 900.0 }).await.unwrap();
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0));
    r.until(60.0, "the flip asks", |s| s.flip_ask.is_some()).await;
    assert!(r.h.call(Command::FlipAnswer { answer: "later".into() }).await.is_err());
    r.h.call(Command::FlipAnswer { answer: "resume".into() }).await.unwrap();
    let l = r.finished(30.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done, but"), "{l}");
    assert_eq!(r.events(since, "flip_answered")[0]["detail"]["answer"], json!("resume"));
    assert!(r.h.call(Command::FlipAnswer { answer: "resume".into() }).await.is_err(), "nothing is asked any more");
}

/// The picture was dark when the flip began (cloud): the flip still goes on the clock, but its search does not move the mount about in the dark; after
/// the patience it stops waiting and says so, and the recording stays paused for the person.
#[tokio::test]
#[ignore = "slow (about a minute each, real time): run with --ignored when the flip changes"]
async fn a_flip_that_begins_in_cloud_does_not_search_and_gives_up_waiting_after_the_patience() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    r.h.call(Command::TestFlipSearch { total_s: None, dark_s: None, settle_light_reference: true }).await.unwrap();
    r.h.call(Command::TestFlipFraming { limit_s: 360.0, ask_s: 60.0, tolerance_px: 30.0, cloud_patience_s: 4.0 }).await.unwrap();
    r.sky.nudge(Vec2::new(1300.0, 0.0)); // the picture goes dark (here: the Sun is out of the frame, which the light test cannot tell from cloud)
    let t0 = Instant::now();
    loop {
        let v = r.h.call(Command::TestFlipSearch { total_s: None, dark_s: None, settle_light_reference: false }).await.unwrap();
        if v["dark"] == json!(true) { break; }
        assert!(t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack(), "the empty picture is judged dark");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    let l = r.finished(120.0).await;
    assert!(l["result"].as_str().unwrap().contains("dark when the flip began"), "{l}");
    assert!(r.events(since, "flip_search_started").is_empty(), "no search in the dark: the mount was not moved about");
    assert!(!r.events(since, "flip_cloud_gave_up").is_empty());
}
