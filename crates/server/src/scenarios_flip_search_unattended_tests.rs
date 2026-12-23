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
    // a path under /Volumes is a drive on macOS, and a drive's folder must exist (tests only)
    #[cfg(not(target_os = "linux"))]
    if dir.starts_with("/Volumes") { let _ = std::fs::create_dir_all(dir.join("data")); }
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    crate::engine::fix_the_sky_clock(&sky); // the Sun's place and the sidereal time do not depend on the date and the hour the test runs at
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky.clone());
    Rig { h, sky, dir, _turn }
}

fn now() -> f64 { skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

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
async fn a_flip_waits_for_the_target_to_come_back_while_it_centres() {
    let r = start().await;
    r.up().await;
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0));
    r.until(60.0, "centring", |s| s.flip.as_ref().is_some_and(|f| f.phase == "centring" || f.phase == "nudging")).await;
    r.until(15.0, "the guider has its target", |s| s.guiding.target.is_some()).await;
    let (tx, ty) = r.h.status.borrow().guiding.target.unwrap();
    r.sky.nudge(Vec2::new(3000.0, 0.0)); // the target goes out of view (a cloud, a limb arc too thin to fit)
    r.until(20.0, "the tracker loses it", |s| s.tracking.as_ref().is_some_and(|t| t.lost)).await;
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < 22.0 {
        assert!(r.h.status.borrow().flip.is_some(), "the flip gave up after {:.0} s: {:?}", t0.elapsed().as_secs_f64(), r.h.status.borrow().last_flip);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // The cloud passes and the Sun is back at its framing. The simulated Sun drifts about 1.5 px a second while nothing guides it, and the guider's
    // turned-over calibration in the simulator (which never turns the picture) cannot take out an error of tens of pixels before it stops itself
    // after three divergences: a push back as big as the push out would bring the Sun back off by an amount that grows with how long the test waited
    // (a loaded machine waits longer). The test is about the flip waiting, not about that.
    let (fw, fh) = { let s = r.h.status.borrow(); let c = s.camera.as_ref().unwrap(); (c.width as f64, c.height as f64) };
    r.sky.nudge(Vec2::new(tx - fw / 2.0, ty - fh / 2.0) - r.sky.offset());
    let l = r.finished(180.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done"), "{l}");
    assert_eq!(r.h.status.borrow().guiding.state, "guiding", "guiding went on by itself");
}

/// A framing error too large for guide pulses is corrected by a Go to by the amount the picture shows, then the guider finishes it: the target ends
/// within the tolerance, and that is recorded (target, achieved, error).
#[tokio::test]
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
async fn the_answer_resume_goes_on_at_once() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    r.h.call(Command::TestFlipFraming { limit_s: 3.0, ask_s: 600.0, tolerance_px: 0.001, cloud_patience_s: 900.0 }).await.unwrap();
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0));
    r.until(60.0, "the flip asks", |s| s.flip_ask.is_some()).await;
    assert!(r.h.call(Command::FlipAnswer { answer: "later".into(), recording: None }).await.is_err());
    r.h.call(Command::FlipAnswer { answer: "resume".into(), recording: None }).await.unwrap();
    let l = r.finished(30.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done, but"), "{l}");
    assert_eq!(r.events(since, "flip_answered")[0]["detail"]["answer"], json!("resume"));
    assert!(r.h.call(Command::FlipAnswer { answer: "resume".into(), recording: None }).await.is_err(), "nothing is asked any more");
}

impl Rig {
    /// The Sun far outside the frame, a position recorded before, then a flip: the search has to look for it.
    async fn flip_with_the_sun_gone(&self) -> u64 {
        let since = self.h.journal.head();
        self.h.call(Command::StartFlip { record_only: true, restore: false }).await.unwrap();
        self.sky.nudge(Vec2::new(1300.0, 0.0));
        self.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
        since
    }
    async fn answer(&self, a: &str, recording: Option<&str>) -> Result<Value, String> {
        self.h.call(Command::FlipAnswer { answer: a.into(), recording: recording.map(String::from) }).await.map_err(|e| e.to_string())
    }
}

/// The person pauses the search at any time: the mount stops, the flip needs them (`paused_by_user`), they search again, then abort the flip while
/// it runs: every move stops and the flip does not start again.
#[tokio::test]
async fn the_search_can_be_paused_searched_again_and_the_flip_aborted() {
    let r = start().await;
    r.up().await;
    let since = r.flip_with_the_sun_gone().await;
    r.until(60.0, "the search looks", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching" && f.can_pause_search)).await;
    assert!(r.h.status.borrow().flip_abortable);
    r.answer("pause_search", None).await.unwrap();
    r.until(20.0, "the flip needs the person", |s| s.flip.is_none() && s.flip_help.is_some()).await;
    {
        let s = r.h.status.borrow();
        let h = s.flip_help.as_ref().unwrap();
        assert_eq!(h.reason, "paused_by_user");
        assert!(h.actions.contains(&"search_again") && h.actions.contains(&"keep_waiting") && h.actions.contains(&"abort"), "{:?}", h.actions);
        assert_eq!(s.guiding.state, "off");
    }
    assert!(!r.events(since, "flip_needs_you").is_empty());
    assert!(r.answer("flip_again", None).await.is_err(), "the mount turned over: flip_again is not offered");
    r.answer("search_again", None).await.unwrap();
    r.until(20.0, "the flip runs again", |s| s.flip.is_some() && s.flip_help.is_none()).await;
    r.answer("abort", Some("leave_paused")).await.unwrap();
    r.until(20.0, "the flip is aborted", |s| s.flip.is_none() && s.flip_help.is_none()).await;
    assert!(!r.events(since, "flip_aborted").is_empty());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(r.h.status.borrow().flip.is_none(), "an aborted flip does not start again");
    assert!(r.answer("abort", None).await.is_err(), "nothing is left to abort");
}

/// A search that ends without the target goes to needs-you with `search_failed`; Keep waiting looks again with the cloud patience as the new limit.
#[tokio::test]
async fn a_search_that_fails_asks_and_keep_waiting_looks_again() {
    let r = start().await;
    r.up().await;
    r.h.call(Command::TestFlipSearch { total_s: Some(3.0), dark_s: None, settle_light_reference: true }).await.unwrap();
    r.h.call(Command::TestFlipFraming { limit_s: 360.0, ask_s: 60.0, tolerance_px: 30.0, cloud_patience_s: 600.0 }).await.unwrap();
    let since = r.flip_with_the_sun_gone().await;
    r.until(90.0, "the search failed and the flip needs the person", |s| s.flip.is_none() && s.flip_help.as_ref().is_some_and(|h| h.reason == "search_failed" || h.reason == "cloud_wait")).await;
    r.answer("keep_waiting", None).await.unwrap();
    r.until(20.0, "it looks again", |s| s.flip.is_some() && s.flip_help.is_none()).await;
    r.until(60.0, "the search has the long patience: it is still looking after the short limit", |s| s.flip.as_ref().is_some_and(|f| f.phase == "searching")).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(r.h.status.borrow().flip.is_some(), "3 s was the first limit; the long patience applies now");
    assert!(!r.events(since, "flip_answered").is_empty());
    r.answer("abort", Some("end")).await.unwrap();
    r.until(20.0, "aborted", |s| s.flip.is_none()).await;
}

/// The flip of 2026-12-22 replayed (ZWO AM3): the search found the Sun 622 px from its framing, and the Go to that was to correct it went 0.137 degrees
/// the wrong way in declination (the direction of a Dec Go to on the far side is not verified on a mount whose Dec guide command follows the pier).
/// On such a mount the nudge is skipped, said so, and the guider's large-error centring brings the 622 px back in long moves through the calibration,
/// on the side the mount was on (`turned` false) and after a flip that turned the picture over (`turned` true: the RA guide direction reverses, the
/// Dec one does not, as on the AM3).
async fn the_nudge_is_skipped_and_the_centring_brings_622_px_back(turned: bool) {
    let r = start().await;
    skyctl_mount::simulator::set_sim_dec_follows_pier(&r.sky);
    r.up().await;
    let since = r.h.journal.head();
    let (fw, fh) = { let s = r.h.status.borrow(); let c = s.camera.as_ref().unwrap(); (c.width as f64, c.height as f64) };
    let centre = Vec2::new(fw / 2.0, fh / 2.0);
    r.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
    r.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    let pre = centre + r.sky.offset();
    // 622 px from the framing, on the side away from the other candidate framing (so the picture says which way it turned)
    let (framing, e) = if turned { (Vec2::new(fw - pre.x, fh - pre.y), Vec2::new(-311.0, 539.0)) } else { (pre, Vec2::new(311.0, -539.0)) };
    if turned { r.sky.set_guide_turn(-1.0, 1.0); }
    r.sky.nudge(framing + e - centre - r.sky.offset());
    let skipped = r.event(60.0, "flip_nudge_skipped", since).await["detail"].clone();
    assert_eq!(skipped["why"], json!("dec_guide_follows_pier"), "{skipped}");
    assert!(skipped["error_px"].as_f64().unwrap() > 500.0, "{skipped}");
    assert!(skipped["text"].as_str().unwrap().contains("not verified"), "{skipped}");
    let started = r.event(30.0, "guide_centring", since).await["detail"].clone();
    assert_eq!(started["what"], json!("started"), "{started}");
    let t0 = Instant::now();
    let l = r.finished(240.0).await;
    assert!(l["result"].as_str().unwrap().starts_with("done"), "{l}");
    assert_eq!(l["turned_over"], json!(turned), "{l}");
    assert!(r.events(since, "flip_nudge").is_empty(), "no Go to was sent to correct the framing");
    let centring = r.events(since, "guide_centring");
    assert!(centring.iter().any(|e| e["detail"]["what"] == json!("done")), "{centring:?}");
    assert!(!centring.iter().any(|e| e["detail"]["what"] == json!("wrong_way")), "{centring:?}");
    // the routine guider walked the 2026-12-22 error back at 2.3 px a second (about 4.5 minutes for 622 px); the centring takes well under 2
    assert!(t0.elapsed().as_secs_f64() < 150.0 * crate::engine::test_slack(), "took {:.0} s", t0.elapsed().as_secs_f64());
    assert!(l["framing"]["error_px"].as_f64().unwrap() <= 30.0, "{l}");
}

#[tokio::test]
async fn a_dec_follows_pier_mount_skips_the_nudge_and_centres_622_px_on_its_own_side() {
    the_nudge_is_skipped_and_the_centring_brings_622_px_back(false).await;
}

#[tokio::test]
async fn a_dec_follows_pier_mount_skips_the_nudge_and_centres_622_px_after_a_turned_over_flip() {
    the_nudge_is_skipped_and_the_centring_brings_622_px_back(true).await;
}

impl Rig {
    /// A flip that turns the mount over (the Sun mirrored during the slew, as the turned picture shows it), to its end.
    async fn turned_flip(&self, mirror: Vec2) -> Value {
        self.h.call(Command::StartFlip { record_only: false, restore: false }).await.unwrap();
        self.until(15.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
        self.sky.nudge(mirror);
        self.until(120.0, "the flip is finished", |s| s.flip.is_none() && s.last_flip.as_ref().and_then(|l| l.get("result")).is_some()).await;
        self.h.status.borrow().last_flip.clone().unwrap()
    }
}

/// Focus after a flip, the owner's case: the automatic flip pauses a running recording, turns the mount over, frames the Sun again, THEN the
/// autofocus runs round the focuser's position (the simulated telescope is sharpest at 4300; the focuser starts at 4200): a baseline where it
/// starts, the sweep, the check, and only after it ends does the recording go on, with the focuser near 4300. Focus assist is switched off
/// again. (The simulated focuser blurs only its own engine's simulated sky, so tests running side by side do not disturb the sweep.)
#[tokio::test]
async fn the_automatic_flip_focuses_after_the_sun_is_framed_and_before_the_recording_goes_on() {
    let r = start().await;
    r.up().await;
    let h = &r.h;
    // the mount three minutes short of its own meridian (the site of `up`: the Sun crossed ten minutes ago, the flip goes by the mount)
    let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now());
    let lon = ((sra + 10.0 / 60.0 - skyctl_tracking::solar::local_sidereal_hours(now(), 0.0)) * 15.0 + 180.0).rem_euclid(360.0) - 180.0;
    let lst = || skyctl_tracking::solar::local_sidereal_hours(now(), lon);
    skyctl_mount::simulator::set_sim_pointing(&r.sky, (lst() + 3.0 / 60.0).rem_euclid(24.0), sdec);
    r.until(15.0, "the mount is short of its meridian", |s| s.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| p.minutes_to_meridian.is_some_and(|m| m > 1.0 && m < 5.0))).await;
    h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    h.call(Command::FocuserMove { to: Some(4200), by: None }).await.unwrap();
    r.until(20.0, "the focuser is at 4200", |s| s.focuser.as_ref().is_some_and(|f| f.position == 4200 && !f.moving)).await;
    assert!(h.status.borrow().flip_autofocus.enabled && h.status.borrow().flip_autofocus.focuser, "on by default with a focuser");
    h.call(Command::SetAutoFlip { enabled: true, record_min: 5.0, flip_min: 1.0 }).await.unwrap();
    r.until(20.0, "the position is recorded", |s| s.auto_flip.stage == "recorded").await;
    let since = h.journal.head();
    h.call(Command::CaptureBursts { name: Some("flipaf".into()), frames: Some(3), seconds: None, interval_s: Some(4.0), bursts: Some(500), format: Some("ser".into()), on_full: Some("drop".into()), home_when_done: false, filter: None }).await.unwrap();
    r.until(20.0, "the recording runs", |s| s.capture.state != "idle").await;
    // past the meridian: the flip starts; the turned-over picture shows the Sun mirrored
    skyctl_mount::simulator::set_sim_pointing(&r.sky, (lst() - 3.0 / 60.0).rem_euclid(24.0), sdec);
    r.until(60.0, "the flip slews", |s| s.flip.as_ref().is_some_and(|f| f.phase == "slewing")).await;
    r.sky.nudge(Vec2::new(-400.0, -200.0));
    r.until(150.0, "the focus after the flip starts", |s| s.flip_autofocus.running).await;
    {
        let s = h.status.borrow();
        let af = s.focuser.as_ref().and_then(|f| f.autofocus.clone()).expect("the sweep shows in the focuser's status");
        assert!(af.after_flip && af.state == "running" && af.start == 4200, "{} {}", af.state, af.message);
        assert!(s.flip.is_none(), "the flip itself has ended: the focus comes after it");
        assert_eq!(s.capture.state, "idle", "the recording waits for the focus");
        assert!(s.last_flip.as_ref().and_then(|l| l["result"].as_str()).is_some_and(|t| t.starts_with("done")), "{:?}", s.last_flip);
        assert!(s.auto_flip.message.contains("Focusing before the recording goes on"), "{}", s.auto_flip.message);
    }
    r.until(300.0, "the recording goes on after the focus", |s| !s.flip_autofocus.running && s.capture.state != "idle").await;
    let (l, pos, focus_on) = { let s = h.status.borrow(); (s.last_flip.clone().unwrap(), s.focuser.as_ref().map(|f| f.position), s.focus.enabled) };
    let af = &l["autofocus"];
    assert_eq!(af["state"], "done", "{af}");
    assert!((af["to"].as_i64().unwrap() - 4300).abs() <= 60 && pos.is_some_and(|p| (p as i64 - 4300).abs() <= 60), "went to the sharpest place: {af} {pos:?}");
    assert!(!focus_on, "focus assist was off before the flip and is off again");
    // the order: paused, flip done, the baseline, the sweep, the check, the end, then the recording; never one measurement acted on
    let names = ["capture_paused", "flip_done", "flip_autofocus_start", "autofocus_baseline", "autofocus_verify", "autofocus_end", "flip_autofocus_end", "capture_resumed"];
    let ev: Vec<String> = h.journal.since(since, 4000).events.into_iter().filter_map(|e| e["event"].as_str().filter(|n| names.contains(n)).map(String::from)).collect();
    let at = |n: &str| ev.iter().position(|e| e == n).unwrap_or_else(|| panic!("no {n} in {ev:?}"));
    for w in ["capture_paused", "flip_done", "flip_autofocus_start", "autofocus_baseline", "autofocus_end", "flip_autofocus_end", "capture_resumed"].windows(2) {
        assert!(at(w[0]) < at(w[1]), "{} before {}: {ev:?}", w[0], w[1]);
    }
    assert!(at("autofocus_verify") < at("autofocus_end"), "{ev:?}");
    assert!(h.status.borrow().notices.iter().any(|n| n.text.starts_with("Focus after the flip")), "a status-bar message says what it did");
    h.call(Command::CaptureStop).await.unwrap();
    h.call(Command::CloseFocuser).await.unwrap();
}

/// Without a focuser, or with the option off, the flip ends as before: no autofocus, nothing moves but the mount.
#[tokio::test]
async fn a_flip_without_a_focuser_or_with_the_option_off_does_not_focus() {
    let r = start().await;
    r.up().await;
    let since = r.h.journal.head();
    let l = r.turned_flip(Vec2::new(-400.0, -200.0)).await;
    assert!(l["result"].as_str().unwrap().starts_with("done"), "{l}");
    assert!(r.events(since, "flip_autofocus_skipped").is_empty(), "no focuser: nothing to do and nothing said");
    assert!(r.events(since, "flip_autofocus_start").is_empty() && r.events(since, "autofocus_start").is_empty());
    assert!(l.get("autofocus").is_none() && !r.h.status.borrow().flip_autofocus.running);
    // switched off: kept in the settings, and no run (and nothing said) even with a focuser
    let v = r.h.call(Command::SetFlipAutofocus { enabled: Some(false), span: Some(150) }).await.unwrap();
    assert_eq!(v, json!({ "enabled": false, "span": 150 }));
    assert!(r.h.call(Command::SetFlipAutofocus { enabled: None, span: Some(5) }).await.unwrap_err().contains("20 to 5000"));
    assert_eq!(crate::config::read(&r.dir.join("cfg.json"))["flip_autofocus"], json!({ "enabled": false, "span": 150 }));
    r.h.call(Command::OpenFocuser { driver: "simulator".into(), id: "sim_eaf".into() }).await.unwrap();
    r.until(5.0, "the status says the option is off", |s| !s.flip_autofocus.enabled && s.flip_autofocus.span == 150 && s.flip_autofocus.focuser).await;
    let since = r.h.journal.head();
    let l = r.turned_flip(Vec2::new(400.0, 200.0)).await; // the second turn puts the picture back
    assert!(l["result"].as_str().unwrap().starts_with("done"), "{l}");
    assert!(r.events(since, "flip_autofocus_start").is_empty() && r.events(since, "autofocus_start").is_empty(), "switched off: no autofocus");
    assert!(l.get("autofocus").is_none());
    r.h.call(Command::CloseFocuser).await.unwrap();
}
