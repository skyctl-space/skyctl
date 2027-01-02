//! The guide camera reads a box around the star (stage 7 of the PHD2 parity plan): the engine applies the rule of
//! `skyctl_tracking::phd2::subframe` through the camera thread. Closed loop on the simulators and the wall clock: every wait is for a condition.
use super::super::*;
use skyctl_core::{sim::SimSky, Vec2};
use skyctl_tracking::starguide::StarCalibration;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{what}: not within {secs} s; guide = {:?}, camera = {:?}", h.status.borrow().guide.as_ref().map(|g| (g.state, g.stars, g.pulses, g.error_px)), h.status.borrow().guide_camera.as_ref().map(|c| (c.frames, c.subframe.as_ref().map(|s| (s.width, s.height)))));
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-subframe-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sim_calibration() -> StarCalibration {
    let a = 20f64.to_radians();
    let rate = skyctl_core::sim::PX_PER_SIDEREAL * crate::simguidecam::GUIDE_PX_PER_MAIN_PX * star_guide::STAR_GUIDE_SPEED;
    StarCalibration { ra_dir: Vec2::new(a.cos(), a.sin()), dec_dir: Vec2::new(-a.sin(), a.cos()), ra_rate: rate, dec_rate: rate, dec_deg: 0.0 }
}

/// Guiding on the simulators with a sensor of `sensor`, boxes on or off.
async fn guiding(tag: &str, sensor: Option<(usize, usize)>, subframes: bool) -> (std::path::PathBuf, Handle, std::thread::JoinHandle<()>) {
    let d = dir(tag);
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    let (h, jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), SimSky::new());
    if let Some((w, hh)) = sensor { h.call(Command::TestSimGuideSensor(w, hh)).await.unwrap(); }
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: Some(240.0), pixel_um: Some(3.75) }).await.unwrap();
    until(&h, 30.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    if subframes { h.call(Command::StarGuideSettings(serde_json::from_str(r#"{"subframes":true}"#).unwrap())).await.unwrap(); }
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    (d, h, jh)
}

async fn frames(h: &Handle) -> Vec<(u32, u32, bool)> {
    serde_json::from_value(h.call(Command::TestSimGuideFrames).await.unwrap()).unwrap()
}

fn boxed(s: &Status) -> bool { s.guide_camera.as_ref().is_some_and(|c| c.subframe.is_some()) }

#[tokio::test]
async fn with_boxes_on_the_camera_reads_a_box_at_a_tenth_of_the_bytes_and_the_whole_frame_comes_back_when_guiding_stops() {
    let (d, h, _jh) = guiding("bytes", Some((1280, 960)), true).await;
    assert!(h.status.borrow().guide_camera.as_ref().unwrap().roi_supported, "the simulated camera reports a region of interest");
    until(&h, 60.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 3)).await;
    until(&h, 60.0, "a box is read", boxed).await;
    let g = h.status.borrow().guide_camera.clone().unwrap().subframe.unwrap();
    assert_eq!((g.full_width, g.full_height), (1280, 960));
    assert!(g.width >= 64 && g.width <= 96 && g.height >= 64 && g.height <= 96, "PHD2's square plus the margin, at the driver's limits: {}x{}", g.width, g.height);
    until(&h, 60.0, "a run of box frames", |s| s.guide.as_ref().is_some_and(|g| g.measured >= 40)).await;
    let log = frames(&h).await;
    let first_box = log.iter().position(|f| (f.0, f.1) != (1280, 960)).expect("a box frame");
    let since = &log[first_box..];
    let mean = since.iter().map(|f| f.0 as f64 * f.1 as f64 * 2.0).sum::<f64>() / since.len() as f64;
    let whole = 1280.0 * 960.0 * 2.0;
    eprintln!("{} frames since the first box: {:.0} bytes a frame of {whole}", since.len(), mean);
    assert!(mean * 10.0 <= whole, "a tenth or less: {mean} bytes a frame");
    assert!(since.iter().all(|f| (f.0, f.1) == (1280, 960) || (f.0 <= 120 && f.1 <= 120)), "every frame is the whole sensor or a small box");
    let measured = h.status.borrow().guide.as_ref().unwrap().measured;
    assert!(measured >= 40 && h.status.borrow().guide.as_ref().unwrap().rms_px.unwrap() < 1.0, "the error is held: {:?}", h.status.borrow().guide.as_ref().map(|g| g.rms_px));
    // guiding stops: the camera reads the whole frame again, and the status no longer says a box
    h.call(Command::StarGuideStop).await.unwrap();
    assert!(!boxed(&h.status.borrow()), "the status says no box at once");
    let n = frames(&h).await.len();
    until(&h, 20.0, "frames after the stop", |s| s.guide_camera.as_ref().is_some_and(|c| c.frames > 0)).await;
    for _ in 0..200 { if frames(&h).await.len() >= n + 3 { break; } tokio::time::sleep(Duration::from_millis(50)).await; }
    let after = frames(&h).await;
    assert!(after.len() >= n + 3, "frames go on");
    assert!(after[n + 1..].iter().all(|f| (f.0, f.1) == (1280, 960)), "the region is cleared: {:?}", &after[n..]);
    assert!(h.journal.since(0, 2000).events.iter().any(|e| e["event"] == "guide_subframe_off"), "the journal says it");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_lost_star_is_looked_for_in_the_whole_frame_at_once_and_guiding_resumes_when_it_is_back() {
    let (d, h, _jh) = guiding("lost", Some((640, 480)), true).await;
    until(&h, 60.0, "a box is read", boxed).await;
    until(&h, 60.0, "measured frames in the box", |s| s.guide.as_ref().is_some_and(|g| g.measured >= 10)).await;
    let m0 = h.status.borrow().guide.as_ref().unwrap().measured;
    let n0 = frames(&h).await.len();
    h.call(Command::TestSimGuideBlank(6)).await.unwrap();
    // the empty frames are over when six more have been handed over, whatever the frame being read was when the hook was set
    for _ in 0..400 { if frames(&h).await.iter().filter(|f| f.2).count() >= 6 { break; } tokio::time::sleep(Duration::from_millis(25)).await; }
    let log = frames(&h).await;
    let first_blank = log.iter().position(|f| f.2).expect("empty frames");
    assert!(log[first_blank].0 < 640, "the first empty frame was read in the box: {:?}", log[first_blank]);
    assert!(h.status.borrow().guide_camera.as_ref().unwrap().whole_frame_because.is_some() || boxed(&h.status.borrow()), "while boxes are on, the status says why the whole frame is read");
    assert_eq!((log[first_blank + 1].0, log[first_blank + 1].1), (640, 480), "the frame after the lost one is the whole frame: {:?}", &log[first_blank..first_blank + 3]);
    let last_blank = log.iter().rposition(|f| f.2).unwrap();
    // the star is back in the next frame, read whole because the last one lost it
    let back = last_blank + 1;
    until(&h, 30.0, "the star is measured again and guiding goes on", |s| s.guide.as_ref().is_some_and(|g| g.measured >= m0 + 2 && g.error_px.is_some() && !g.unguided)).await;
    let log = frames(&h).await;
    assert!(log.len() > back, "a frame came after the empty ones");
    assert_eq!((log[back].0, log[back].1), (640, 480), "the frame that finds the star is a whole one");
    let _ = n0;
    // and the box comes back
    until(&h, 30.0, "the box again", boxed).await;
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_dither_in_boxes_settles_and_no_frame_is_ever_another_size() {
    let (d, h, _jh) = guiding("dither", Some((640, 480)), true).await;
    until(&h, 60.0, "a box is read", boxed).await;
    until(&h, 60.0, "measured frames", |s| s.guide.as_ref().is_some_and(|g| g.measured >= 10)).await;
    for i in 1..=3u64 {
        h.call(Command::StarGuideDither { arcsec: 30.0, seed: 7, tolerance_px: Some(1.5), settle_s: Some(1.0), timeout_s: Some(60.0), restart_walk: false, pattern: None, ra_only: false }).await.unwrap();
        until(&h, 90.0, "the dither settles", |s| s.guide.as_ref().and_then(|g| g.dither.as_ref()).is_some_and(|d| d.count as u64 == i && !d.settling)).await;
    }
    assert_eq!(h.status.borrow().guide.as_ref().unwrap().dither.as_ref().unwrap().not_settled, 0, "every dither settled");
    let log = frames(&h).await;
    assert!(log.iter().all(|f| (f.0, f.1) == (640, 480) || (f.0 >= 64 && f.0 <= 120 && f.1 >= 64 && f.1 <= 120)), "whole frames and boxes only");
    assert!(log.iter().filter(|f| f.0 < 640).count() > 20, "boxes were read through the dithers");
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn with_boxes_off_the_camera_reads_the_whole_frame_and_the_switch_is_followed_live() {
    let (d, h, _jh) = guiding("off", Some((640, 480)), false).await;
    until(&h, 60.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 10)).await;
    assert!(!boxed(&h.status.borrow()));
    assert!(frames(&h).await.iter().all(|f| (f.0, f.1) == (640, 480)), "only whole frames");
    // switched on while guiding: a box appears, and switched off again: the whole frame
    h.call(Command::StarGuideSettings(serde_json::from_str(r#"{"subframes":true}"#).unwrap())).await.unwrap();
    until(&h, 60.0, "a box", boxed).await;
    assert_eq!(h.call(Command::StarGuideSettings(Default::default())).await.unwrap()["subframes"], true);
    h.call(Command::StarGuideSettings(serde_json::from_str(r#"{"subframes":false}"#).unwrap())).await.unwrap();
    until(&h, 60.0, "the whole frame again", |s| !boxed(s)).await;
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}
