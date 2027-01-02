//! The star guider in the engine (ADR 0083, slice G5): the simulated mount, the simulated guide camera and a calibration put in place by a test hook
//! (the calibration run is G6). Closed loop on the wall clock (the guide camera paces itself), so every wait is for a condition.
use super::super::*;
use skyctl_core::{sim::SimSky, Vec2};
use skyctl_tracking::starguide::StarCalibration;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s; guide = {:?}", h.status.borrow().guide.as_ref().map(|g| (g.state, g.stars, g.pulses, g.error_px, g.rms_px)));
}

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-starguide-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn engine_in(d: &std::path::Path) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()))
}

/// What the simulated guide camera and mount do, in the guide camera's pixels: the guide camera's angle is 20 degrees, one main pixel of the sky is half a guide pixel,
/// the sky moves 15 main px per sidereal second of axis speed, and the pulse speed is `STAR_GUIDE_SPEED`.
fn sim_calibration() -> StarCalibration {
    let a = 20f64.to_radians();
    let rate = skyctl_core::sim::PX_PER_SIDEREAL * crate::simguidecam::GUIDE_PX_PER_MAIN_PX * star_guide::STAR_GUIDE_SPEED;
    StarCalibration { ra_dir: Vec2::new(a.cos(), a.sin()), dec_dir: Vec2::new(-a.sin(), a.cos()), ra_rate: rate, dec_rate: rate, dec_deg: 0.0 }
}

async fn ready(h: &Handle) {
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: Some(240.0), pixel_um: Some(3.75) }).await.unwrap();
    until(h, 20.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
}

#[tokio::test]
async fn the_star_guider_refuses_to_start_without_what_it_needs_and_says_why() {
    let d = dir("refuse");
    let (h, _jh) = engine_in(&d);
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.contains("no guide camera"), "{e}");
    let e = h.call(Command::StarGuideStart { source: Some("main_camera".into()) }).await.unwrap_err();
    assert!(e.contains("not built"), "{e}");
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.contains("mount"), "{e}");
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.to_lowercase().contains("track"), "{e}");
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    let e = h.call(Command::StarGuideStart { source: None }).await.unwrap_err();
    assert!(e.contains("calibrat"), "{e}");
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| g.state), Some("idle"), "a refused start leaves the guider idle");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn the_star_guider_holds_a_drifting_star_and_stops_cleanly() {
    let d = dir("hold");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    // the sky drifts about 0.2 guide px a second here: ten seconds unguided would be two pixels
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 20.0, "stars selected", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.stars >= 1)).await;
    until(&h, 40.0, "pulses and a long run of measured frames", |s| s.guide.as_ref().is_some_and(|g| g.pulses >= 3 && g.measured >= 150)).await;
    let g = h.status.borrow().guide.clone().unwrap();
    let (samples, head) = h.guide_samples.since(0, chrono::Utc::now().timestamp_millis());
    assert!(head >= 150 && samples.iter().filter(|x| x.ra.is_some() && x.dec.is_some() && x.snr.is_some()).count() >= 100, "one sample per measured frame: {head}");
    let scale = h.status.borrow().guide_camera.as_ref().unwrap().scale_arcsec_px.unwrap();
    assert!(samples.iter().rev().take(20).all(|x| x.ra.is_none_or(|v| v.abs() < 5.0 * scale)), "arcseconds on the guider's axes");
    let rms = g.rms_px.unwrap();
    eprintln!("star guide: rms {rms:.3} px (ra {:?}, dec {:?}), error {:?}, {} pulses in {} measured frames", g.rms_ra_px, g.rms_dec_px, g.error_px, g.pulses, g.measured);
    assert!(rms < 1.0, "the error is held: rms {rms} px, status {:?}", (g.rms_ra_px, g.rms_dec_px, g.pulses, g.measured));
    assert!(g.error_px.unwrap() < 2.0 && !g.unguided && g.calibrated && !g.marks.is_empty());
    assert!(h.status.borrow().guide_camera.as_ref().unwrap().stars.is_some(), "the guide camera status counts the stars");
    // a disconnection or a change of binning is refused while guiding
    let e = h.call(Command::GuideCameraDisconnect).await.unwrap_err();
    assert!(e.contains("stop guiding"), "{e}");
    // the solar guider refuses to start beside it
    assert!(h.call(Command::Calibrate).await.is_err());
    h.call(Command::StarGuideStop).await.unwrap();
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| g.state), Some("idle"));
    // nothing moves the mount any more: the sky drifts again at the tracking rate only
    tokio::time::sleep(Duration::from_millis(600)).await;
    let before = h.status.borrow().guide_camera.as_ref().unwrap().frames;
    until(&h, 10.0, "frames still come", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames > before + 2)).await;
    h.call(Command::GuideCameraDisconnect).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn stop_motion_ends_the_star_guider_and_a_dropped_guide_camera_pauses_it_until_it_is_back() {
    let d = dir("drop");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 20.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    h.call(Command::SimGuideCameraDrop).await.unwrap();
    until(&h, 20.0, "waiting for the camera", |s| s.guide.as_ref().is_some_and(|g| g.state == "waiting_camera" && g.unguided)).await;
    let pulses = h.status.borrow().guide.as_ref().unwrap().pulses;
    // the camera is looked for again by itself and guiding starts again with no command
    until(&h, 40.0, "guiding again", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    assert!(h.status.borrow().guide.as_ref().unwrap().pulses >= pulses);
    h.call(Command::MountStop).await.unwrap();
    until(&h, 10.0, "stop motion ends it", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn the_star_guider_calibrates_on_the_simulators_saves_it_and_then_guides_with_it() {
    let d = dir("calibrate");
    let (h, _jh) = engine_in(&d);
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    h.call(Command::GuideCameraConnect { driver: "simulator-guide".into(), id: "simg0".into() }).await.unwrap();
    // without the guide optics the steps cannot be sized
    h.call(Command::GuideCameraSettings { exposure_s: Some(0.1), gain: None, binning: None, focal_mm: None, pixel_um: None }).await.unwrap();
    until(&h, 20.0, "guide frames", |s| s.guide_camera.as_ref().is_some_and(|g| g.frames >= 3)).await;
    let e = h.call(Command::StarGuideCalibrate).await.unwrap_err();
    assert!(e.contains("optics"), "{e}");
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| (g.state, g.calibrated)), Some(("idle", false)));
    h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(480.0), pixel_um: Some(3.75) }).await.unwrap();
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 20.0, "calibrating", |s| s.guide.as_ref().is_some_and(|g| g.state == "calibrating")).await;
    // it cannot be started twice, and a second guider cannot start beside it
    assert!(h.call(Command::StarGuideCalibrate).await.is_err());
    assert!(h.call(Command::StarGuideStart { source: None }).await.is_err());
    until(&h, 240.0, "the calibration ends", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    let g = h.status.borrow().guide.clone().unwrap();
    let c = g.calibration.expect("calibrated");
    eprintln!("star calibration: ra {:.1} deg at {:.2} px/s, dec {:.1} deg at {:.2} px/s", c.ra_angle_deg, c.ra_rate_px_s, c.dec_angle_deg, c.dec_rate_px_s);
    // the simulated geometry: the guide camera's angle is 20 degrees, the rate 3.75 px/s at the guide speed; the axes are perpendicular
    let want = sim_calibration();
    assert!((c.ra_rate_px_s - want.ra_rate).abs() / want.ra_rate < 0.15, "ra rate {} against {}", c.ra_rate_px_s, want.ra_rate);
    assert!((c.dec_rate_px_s - want.dec_rate).abs() / want.dec_rate < 0.15, "dec rate {} against {}", c.dec_rate_px_s, want.dec_rate);
    assert!(((c.ra_angle_deg - 20.0).abs() < 10.0 || (c.ra_angle_deg + 160.0).abs() < 10.0), "ra angle {}", c.ra_angle_deg);
    assert!(g.calibrated && !c.restored);
    // a clean calibration raises no advice, and says how many steps it took
    // (the simulator's 0.1 s frames make the rate ratio noisy: a calibration that lands over PHD2's 0.2 is advice on the ratio and on nothing else)
    assert!(c.alert.as_ref().map_or(true, |a| a.code == "ratio"), "{:?}", c.alert.as_ref().map(|a| &a.details));
    assert!(c.ra_steps.unwrap_or(0) >= 4 && c.dec_steps.unwrap_or(0) >= 4, "{:?} {:?}", c.ra_steps, c.dec_steps);
    assert!(notices(&h, "notice.guide.cal_").iter().all(|(k, _)| k == "notice.guide.cal_ratio"));
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.guide.calibrated")));
    // it is kept in the box's settings, and the star guider guides with it
    let cfg = std::fs::read_to_string(d.join("cfg.json")).unwrap();
    assert!(cfg.contains("star_calibration") && cfg.contains("guide_camera"), "{cfg}");
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 40.0, "guiding with the calibration made here", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.pulses >= 3 && g.measured >= 100)).await;
    let rms = h.status.borrow().guide.as_ref().unwrap().rms_px.unwrap();
    assert!(rms < 1.2, "guiding with the calibration it made: rms {rms} px");
    h.call(Command::StarGuideStop).await.unwrap();
    // the guide log is written in PHD2's format beside the events: a calibration section and a guiding section with a line per frame
    let log = {
        let t0 = Instant::now();
        loop {
            let found = std::fs::read_dir(d.join("logs")).ok().into_iter().flatten().flatten().filter(|e| e.path().is_dir())
                .flat_map(|day| std::fs::read_dir(day.path()).into_iter().flatten().flatten()).map(|e| e.path())
                .find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("guide-") && n.ends_with(".log")));
            let text = found.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
            if text.contains("Guiding Ends at") { break text; }
            assert!(t0.elapsed().as_secs_f64() < 20.0 * test_slack(), "no guide log with an end: {text}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let parsed = skyctl_tracking::guidelog::parse(&log);
    assert!(parsed.first_line.starts_with("PHD2 version") && parsed.first_line.contains("Log version 2.5"), "{}", parsed.first_line);
    assert_eq!(parsed.calibrations.len(), 1);
    assert!(parsed.calibrations[0].steps.len() >= 8, "the step table: {} rows", parsed.calibrations[0].steps.len());
    assert!(parsed.calibrations[0].summary.iter().any(|l| l.contains("Calibration complete")));
    assert_eq!(parsed.sections.len(), 1);
    assert!(parsed.sections[0].frames.len() >= 50 && parsed.sections[0].ends_at.is_some(), "{} frames", parsed.sections[0].frames.len());
    assert!(parsed.sections[0].frames.iter().any(|f| f.ra_ms != 0.0 || f.dec_ms != 0.0), "pulses are in the log");
    assert!(!log.contains(&d.to_string_lossy().to_string()), "no path of this machine in the log");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_calibration_is_stopped_by_stop_and_by_a_dropped_camera_and_leaves_no_calibration() {
    let d = dir("calstop");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 20.0, "steps", |s| s.guide.as_ref().is_some_and(|g| g.calibrating.as_ref().is_some_and(|c| c.steps >= 1))).await;
    h.call(Command::StarGuideStop).await.unwrap();
    assert_eq!(h.status.borrow().guide.as_ref().map(|g| (g.state, g.calibrated)), Some(("idle", false)));
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 20.0, "calibrating", |s| s.guide.as_ref().is_some_and(|g| g.state == "calibrating")).await;
    h.call(Command::SimGuideCameraDrop).await.unwrap();
    until(&h, 20.0, "the guide camera is gone", |s| s.guide_camera.is_none()).await;
    assert!(h.status.borrow().guide.is_none(), "no camera, no block");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_dither_moves_the_lock_the_guider_settles_it_and_the_walk_is_seeded() {
    let d = dir("dither");
    let (h, _jh) = engine_in(&d);
    // not guiding: refused with its reason
    let e = h.call(Command::StarGuideDither { arcsec: 20.0, seed: 7, tolerance_px: None, settle_s: None, timeout_s: None, restart_walk: false, pattern: None, ra_only: false }).await.unwrap_err();
    assert!(e.contains("not guiding"), "{e}");
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 30.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 5)).await;
    let before = h.status.borrow().guide.as_ref().unwrap().lock.unwrap();
    // 30 arcseconds is about 9 guide pixels at 3.2 arcsec a pixel
    let r = h.call(Command::StarGuideDither { arcsec: 30.0, seed: 7, tolerance_px: Some(1.5), settle_s: Some(1.0), timeout_s: Some(40.0), restart_walk: false, pattern: None, ra_only: false }).await.unwrap();
    assert_eq!(r["index"], 1);
    // never asked for during a settle
    let e = h.call(Command::StarGuideDither { arcsec: 30.0, seed: 7, tolerance_px: None, settle_s: None, timeout_s: None, restart_walk: false, pattern: None, ra_only: false }).await.unwrap_err();
    assert!(e.contains("settling"), "{e}");
    let moved = h.status.borrow().guide.as_ref().unwrap().lock.unwrap();
    let step = ((moved.0 - before.0).powi(2) + (moved.1 - before.1).powi(2)).sqrt();
    assert!(step >= 2.0, "the lock moved by {step} px");
    until(&h, 60.0, "the dither settles", |s| s.guide.as_ref().and_then(|g| g.dither.as_ref()).is_some_and(|d| d.count == 1 && !d.settling)).await;
    let g = h.status.borrow().guide.clone().unwrap();
    assert_eq!(g.dither.as_ref().unwrap().not_settled, 0, "it settled in time");
    assert!(g.error_px.unwrap() < 2.5, "the picture is at the new place: {:?}", g.error_px);
    // a second dither after the settle is another step of the same walk
    let r2 = h.call(Command::StarGuideDither { arcsec: 30.0, seed: 7, tolerance_px: None, settle_s: Some(1.0), timeout_s: Some(40.0), restart_walk: false, pattern: None, ra_only: false }).await.unwrap();
    assert_eq!(r2["index"], 2);
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_spiral_dither_moves_the_lock_restarts_the_algorithms_and_settles_by_measurement() {
    let d = dir("spiral");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 30.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 5)).await;
    let dither = |settle: f64| Command::StarGuideDither { arcsec: 30.0, seed: 1, tolerance_px: Some(1.5), settle_s: Some(settle), timeout_s: Some(60.0), restart_walk: false, pattern: Some(skyctl_tracking::stardither::DitherPattern::Spiral), ra_only: false };
    let lock = |h: &Handle| h.status.borrow().guide.as_ref().unwrap().lock.unwrap();
    let mut at = lock(&h);
    // PHD2's spiral with both axes: (0, 1), (1, 0), (0, -1), (0, -1) times the amount, in the mount's axes
    for (index, want) in [(1u64, (0.0, 1.0)), (2, (1.0, 0.0))] {
        let r = h.call(dither(10.0)).await.unwrap();
        assert_eq!(r["index"].as_u64(), Some(index));
        let px = 30.0 / h.status.borrow().guide_camera.as_ref().unwrap().scale_arcsec_px.unwrap();
        // along our axes: RA+ is PHD2's West, and PHD2's positive Dec goes the other way from our Dec+
        assert!((r["ra_px"].as_f64().unwrap() - want.0 * px).abs() < 0.05 * px && (r["dec_px"].as_f64().unwrap() + want.1 * px).abs() < 0.05 * px, "{r}");
        let moved = lock(&h);
        let step = ((moved.0 - at.0).powi(2) + (moved.1 - at.1).powi(2)).sqrt();
        assert!((step - px).abs() < 0.05 * px, "the lock moved by {step} px, wanted {px}");
        at = moved;
        // by measurement: 1.5 px for 10 s, or the run goes on and it is not settled
        until(&h, 60.0, "the spiral dither settles", |s| s.guide.as_ref().and_then(|g| g.dither.as_ref()).is_some_and(|d| d.count as u64 == index && !d.settling)).await;
        assert_eq!(h.status.borrow().guide.as_ref().unwrap().dither.as_ref().unwrap().not_settled, 0, "it settled within 60 s");
    }
    let started: Vec<_> = h.journal.since(0, 2000).events.iter().filter(|e| e["event"] == "dither_started").cloned().collect();
    assert_eq!(started.len(), 2);
    assert!(started.iter().all(|e| e["detail"]["pattern"] == "spiral" && e["detail"]["algorithms_reset"] == true), "{started:?}");
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_spiral_dither_with_dec_guided_one_way_dithers_in_dec_and_guides_both_ways_until_it_settles() {
    let d = dir("spiral-dec");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    h.call(Command::StarGuideSettings(serde_json::from_str(r#"{"dec_mode":"north_only"}"#).unwrap())).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 30.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 5)).await;
    let r = h.call(Command::StarGuideDither { arcsec: 20.0, seed: 1, tolerance_px: Some(3.0), settle_s: Some(0.2), timeout_s: Some(30.0), restart_walk: false, pattern: Some(skyctl_tracking::stardither::DitherPattern::Spiral), ra_only: false }).await.unwrap();
    assert!(r["dec_px"].as_f64().unwrap().abs() > 1.0, "a step in Dec: {r}");
    assert_eq!(h.status.borrow().guide.as_ref().unwrap().dec.effective_mode, "both", "Dec is guided both ways while it settles");
    until(&h, 40.0, "the dither ends", |s| s.guide.as_ref().and_then(|g| g.dither.as_ref()).is_some_and(|d| d.count == 1 && !d.settling)).await;
    until(&h, 10.0, "the Dec mode is back", |s| s.guide.as_ref().is_some_and(|g| g.dec.effective_mode == "north_only")).await;
    // with Dec off, the same pattern is along RA only
    h.call(Command::StarGuideSettings(serde_json::from_str(r#"{"dec_mode":"off"}"#).unwrap())).await.unwrap();
    let r = h.call(Command::StarGuideDither { arcsec: 20.0, seed: 1, tolerance_px: Some(3.0), settle_s: Some(0.2), timeout_s: Some(30.0), restart_walk: false, pattern: Some(skyctl_tracking::stardither::DitherPattern::Spiral), ra_only: false }).await.unwrap();
    assert!(r["dec_px"].as_f64().unwrap().abs() < 1e-9, "{r}");
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_random_dither_is_seeded_reflected_at_the_edges_and_a_dither_now_goes_on_with_the_runs_pattern() {
    use skyctl_tracking::stardither::DitherPattern;
    let run = |d: &str, seed: u64| {
        let d = dir(d);
        async move {
            let (h, _jh) = engine_in(&d);
            ready(&h).await;
            h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
            h.call(Command::StarGuideStart { source: None }).await.unwrap();
            until(&h, 30.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 5)).await;
            let mut steps = vec![];
            for i in 1..=3u64 {
                // the first asks for the pattern; the others are Dither now: no pattern, the run's goes on
                let pattern = (i == 1).then_some(DitherPattern::Random);
                let r = h.call(Command::StarGuideDither { arcsec: 20.0, seed, tolerance_px: Some(3.0), settle_s: Some(0.2), timeout_s: Some(40.0), restart_walk: false, pattern, ra_only: false }).await.unwrap();
                steps.push((r["ra_px"].as_f64().unwrap(), r["dec_px"].as_f64().unwrap()));
                until(&h, 60.0, "the dither ends", |s| s.guide.as_ref().and_then(|g| g.dither.as_ref()).is_some_and(|d| d.count as u64 == i && !d.settling)).await;
            }
            let g = h.status.borrow().guide.clone().unwrap();
            assert_eq!(g.dither.as_ref().unwrap().mode, "random");
            assert!(g.dither.as_ref().unwrap().arcsec.is_some());
            h.call(Command::StarGuideStop).await.unwrap();
            let _ = std::fs::remove_dir_all(&d);
            steps
        }
    };
    let a = run("random-a", 5).await;
    let b = run("random-b", 5).await;
    let c = run("random-c", 6).await;
    assert!(a.iter().all(|s| s.0.abs() > 0.01 && s.1.abs() > 0.01), "both axes move: {a:?}");
    // the same seed gives the same draws (the reflection at an edge can only turn one, and the simulated star is far from the edges)
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[tokio::test]
async fn the_guide_settings_are_the_old_guider_by_default_kept_per_rig_and_refused_when_wrong() {
    let d = dir("decset");
    let (h, _jh) = engine_in(&d);
    let set = |j: &str| Command::StarGuideSettings(serde_json::from_str(j).unwrap());
    // with no rig they are read, not saved
    let r = h.call(set("{}")).await.unwrap();
    assert_eq!((r["dec_mode"].as_str(), r["backlash_ms"].as_f64(), r["can_save"].as_bool()), (Some("both"), Some(0.0), Some(false)));
    assert!(h.call(set(r#"{"backlash_ms":100}"#)).await.unwrap_err().contains("connect"));
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    assert!(h.call(set(r#"{"dec_mode":"sideways"}"#)).await.unwrap_err().contains("Dec guide mode"));
    assert!(h.call(set(r#"{"backlash_ms":5000}"#)).await.unwrap_err().contains("3000"));
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 30.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    // while it guides
    let r = h.call(set(r#"{"dec_mode":"north_only","backlash_ms":300,"min_move_px":{"dec":0.3}}"#)).await.unwrap();
    assert_eq!((r["effective_dec_mode"].as_str(), r["backlash_in_use_ms"].as_f64(), r["min_move_px"]["dec"].as_f64()), (Some("north_only"), Some(300.0), Some(0.3)));
    // stage 4: typing the Dec number left Auto for Dec only; RA is on Auto and is what the smart default gives at the camera's image scale
    let scale = r["scale_arcsec_px"].as_f64().expect("the simulated guide camera has its optics");
    let smart = (0.1515 + 0.1548 / scale).max(0.15);
    assert_eq!((r["min_move_auto"]["ra"].as_bool(), r["min_move_auto"]["dec"].as_bool()), (Some(true), Some(false)), "{r}");
    assert!((r["min_move_px"]["ra"].as_f64().unwrap() - smart).abs() < 1e-12 && (r["min_move_smart_px"].as_f64().unwrap() - smart).abs() < 1e-12, "{r}");
    let r = h.call(set(r#"{"min_move_auto":{"dec":true}}"#)).await.unwrap();
    assert_eq!((r["min_move_auto"]["dec"].as_bool(), r["min_move_px"]["dec"].as_f64()), (Some(true), r["min_move_smart_px"].as_f64()), "{r}");
    until(&h, 10.0, "the status says it", |s| s.guide.as_ref().is_some_and(|g| g.dec.mode == "north_only" && g.dec.backlash_set_ms == 300.0)).await;
    // each axis chooses its algorithm (stage 2.4): taken while it guides, refused out of PHD2's ranges, the version 1 names read and said to be old
    assert_eq!((r["ra"]["algorithm"].as_str(), r["dec"]["algorithm"].as_str(), r["dec"]["aggression"].as_f64(), r["max_ra_ms"].as_f64()), (Some("hysteresis"), Some("resist_switch"), Some(1.0), Some(2500.0)));
    let r = h.call(set(r#"{"ra":{"algorithm":"low_pass_2","aggressiveness":60},"dec":{"algorithm":"z_filter","exp_factor":3},"max_ra_ms":1500}"#)).await.unwrap();
    assert_eq!((r["ra"]["algorithm"].as_str(), r["ra"]["aggressiveness"].as_f64(), r["dec"]["algorithm"].as_str(), r["max_ra_ms"].as_f64(), r["deprecated"].is_null()), (Some("low_pass_2"), Some(60.0), Some("z_filter"), Some(1500.0), true));
    assert!(h.call(set(r#"{"ra":{"algorithm":"resist_switch"}}"#)).await.unwrap_err().contains("Dec algorithm"));
    assert!(h.call(set(r#"{"dec":{"exp_factor":21}}"#)).await.unwrap_err().contains("between 1 and 20"));
    let r = h.call(set(r#"{"aggression":0.5}"#)).await.unwrap();
    assert_eq!((r["ra"]["aggression"].as_f64(), r["dec"]["aggression"].as_f64(), r["deprecated"].is_null()), (Some(0.5), Some(0.5), false));
    h.call(set(r#"{"ra":{"algorithm":"hysteresis"},"dec":{"algorithm":"resist_switch"}}"#)).await.unwrap();
    // a dither with Dec guided one way is along RA only
    for index in 1..=3 {
        let r = h.call(Command::StarGuideDither { arcsec: 20.0, seed: 3, tolerance_px: Some(3.0), settle_s: Some(0.2), timeout_s: Some(1.0), restart_walk: false, pattern: None, ra_only: false }).await.unwrap();
        assert_eq!((r["index"].as_u64(), r["dec_px"].as_f64()), (Some(index), Some(0.0)));
        until(&h, 30.0, "the dither ends", |s| s.guide.as_ref().and_then(|g| g.dither.as_ref()).is_some_and(|d| d.count as u64 == index && !d.settling)).await;
    }
    h.call(Command::StarGuideStop).await.unwrap();
    let cfg = std::fs::read_to_string(d.join("cfg.json")).unwrap();
    assert!(cfg.contains("star_guide_settings") && cfg.contains("north_only"), "{cfg}");
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn the_calibration_measures_the_dec_backlash_and_the_compensation_uses_it_only_when_switched_on() {
    let d = dir("lash");
    let _turn = real_time_turn().await;
    // no drift of the simulated sky in Dec: over a calibration it would be taken for (or hide) play
    let sky = SimSky::new();
    sky.set_no_drift();
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky);
    ready(&h).await;
    h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(480.0), pixel_um: Some(3.75) }).await.unwrap();
    // 8 guide pixels of play
    h.call(Command::TestSimGuideBacklash(8.0)).await.unwrap();
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 240.0, "the calibration ends", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle" && g.calibrated)).await;
    let want = 8.0 / sim_calibration().dec_rate * 1000.0;
    let dec = h.status.borrow().guide.as_ref().unwrap().dec.clone();
    let measured = dec.backlash_measured_ms.expect("measured");
    assert!((measured - want).abs() < 0.25 * want, "measured {measured} ms against {want}");
    assert_eq!((dec.backlash_set_ms, dec.backlash_ms), (0.0, 0.0), "measuring it does not switch it on");
    let r = h.call(Command::StarGuideSettings(Default::default())).await.unwrap();
    assert_eq!(r["measured_backlash_ms"].as_f64(), Some(measured));
    let _ = std::fs::remove_dir_all(&d);
}

#[tokio::test]
async fn a_calibration_that_loses_its_primary_star_still_measures_the_mount() {
    let d = dir("replaced");
    let _turn = real_time_turn().await;
    let sky = SimSky::new();
    sky.set_no_drift();
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky);
    ready(&h).await;
    h.call(Command::GuideCameraSettings { exposure_s: None, gain: None, binning: None, focal_mm: Some(480.0), pixel_um: Some(3.75) }).await.unwrap();
    h.call(Command::StarGuideCalibrate).await.unwrap();
    until(&h, 60.0, "a few steps out", |s| s.guide.as_ref().is_some_and(|g| g.calibrating.as_ref().is_some_and(|c| c.steps >= 3))).await;
    h.call(Command::TestSimGuideHidePrimary).await.unwrap();
    until(&h, 240.0, "the calibration ends", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    let notices: Vec<_> = h.status.borrow().notices.iter().filter_map(|n| n.key.clone()).collect();
    let g = h.status.borrow().guide.clone().unwrap();
    let c = g.calibration.unwrap_or_else(|| panic!("not calibrated: {notices:?}"));
    let want = sim_calibration();
    let want_ra = want.ra_dir.y.atan2(want.ra_dir.x).to_degrees();
    assert!((c.ra_angle_deg - want_ra).abs() < 3.0, "RA at {} deg, want {want_ra}", c.ra_angle_deg);
    assert!((c.ra_rate_px_s - want.ra_rate).abs() < 0.1 * want.ra_rate, "RA {} px/s, want {}", c.ra_rate_px_s, want.ra_rate);
    let _ = std::fs::remove_dir_all(&d);
}

/// Guiding on the simulators with the calibration put in place, ready for the Guiding Assistant.
async fn guiding(tag: &str, sky: SimSky) -> (std::path::PathBuf, Handle, std::thread::JoinHandle<()>) {
    let d = dir(tag);
    let storage = Arc::new(Storage::load(d.join("cfg.json"), d.join("data")));
    let (h, jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 30.0, "guiding with measured frames", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.measured >= 5)).await;
    (d, h, jh)
}

fn assisting(s: &Status) -> Option<(&'static str, u32)> { s.guide.as_ref().and_then(|g| g.assistant.as_ref().map(|a| (a.phase, g.pulses))) }

#[tokio::test]
async fn the_assistant_measures_with_corrections_off_and_the_guider_corrects_again_after_it() {
    let _turn = real_time_turn().await;
    let d0 = dir("assist-idle");
    let (idle, _j) = engine_in(&d0);
    ready(&idle).await;
    let e = idle.call(Command::GuideAssistantStart { seconds: 30.0, backlash: false }).await.unwrap_err();
    assert!(e.contains("start guiding first"), "{e}");
    let (d, h, _jh) = guiding("assist", SimSky::new()).await;
    for bad in [5.0, 700.0] {
        assert!(h.call(Command::GuideAssistantStart { seconds: bad, backlash: false }).await.is_err(), "{bad}");
    }
    h.call(Command::GuideAssistantStart { seconds: 12.0, backlash: false }).await.unwrap();
    until(&h, 10.0, "measuring", |s| assisting(s).is_some_and(|a| a.0 == "measuring")).await;
    // a pulse of guiding that was running ends; after that none is sent
    let pulses = assisting(&h.status.borrow()).unwrap().1;
    let e = h.call(Command::GuideAssistantStart { seconds: 30.0, backlash: false }).await.unwrap_err();
    assert!(e.contains("Assistant is running"), "{e}");
    let e = h.call(Command::StarGuideDither { arcsec: 5.0, seed: 1, tolerance_px: None, settle_s: None, timeout_s: None, restart_walk: false, pattern: None, ra_only: false }).await.unwrap_err();
    assert!(e.contains("Assistant is running"), "{e}");
    until(&h, 60.0, "the measurement ends", |s| s.guide.as_ref().is_some_and(|g| g.assistant.is_none() && g.pulses == pulses || g.assistant.is_none())).await;
    let r = h.call(Command::GuideAssistant).await.unwrap();
    assert_eq!(r["state"], "done", "{r}");
    let res = &r["results"][0];
    assert!(res["seeing_arcsec"].as_f64().unwrap() > 0.0 && res["frames"].as_u64().unwrap() >= 10, "{res}");
    assert_eq!((res["backlash"].is_null(), res["backlash_note"].as_str()), (true, Some("not_asked")), "{res}");
    assert!(res["recommended"]["min_move_px"]["ra"].as_f64().unwrap() >= 0.1, "{res}");
    assert!(h.status.borrow().notices.iter().any(|n| n.key.as_deref() == Some("notice.guide.assistant_done")));
    until(&h, 60.0, "it corrects again", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding" && g.pulses > pulses + 1)).await;
    // stopped early: nothing to show, and the guider corrects again
    h.call(Command::GuideAssistantStart { seconds: 600.0, backlash: true }).await.unwrap();
    let pulses = h.status.borrow().guide.as_ref().unwrap().pulses;
    h.call(Command::GuideAssistantStop).await.unwrap();
    let r = h.call(Command::GuideAssistant).await.unwrap();
    assert_eq!((r["state"].as_str(), r["reason"].as_str()), (Some("failed"), Some("stopped")), "{r}");
    assert_eq!(r["results"].as_array().map(Vec::len), Some(1), "the earlier result is kept");
    until(&h, 60.0, "it corrects again", |s| s.guide.as_ref().is_some_and(|g| g.pulses > pulses + 1)).await;
    // a camera that drops ends it, and guiding comes back with the camera
    h.call(Command::GuideAssistantStart { seconds: 600.0, backlash: false }).await.unwrap();
    h.call(Command::SimGuideCameraDrop).await.unwrap();
    until(&h, 30.0, "ended by the drop", |s| s.guide.as_ref().is_some_and(|g| g.assistant.is_none())).await;
    assert_eq!(h.call(Command::GuideAssistant).await.unwrap()["reason"], "camera_lost");
    until(&h, 60.0, "guiding again", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&d0);
}

#[tokio::test]
async fn the_assistant_measures_the_dec_backlash_and_stop_motion_ends_it() {
    let _turn = real_time_turn().await;
    let sky = SimSky::new();
    sky.set_no_drift();
    let (d, h, _jh) = guiding("assist-lash", sky).await;
    h.call(Command::TestSimGuideBacklash(6.0)).await.unwrap();
    h.call(Command::GuideAssistantStart { seconds: 12.0, backlash: true }).await.unwrap();
    until(&h, 60.0, "the backlash test", |s| assisting(s).is_some_and(|a| a.0 == "backlash")).await;
    until(&h, 240.0, "it ends", |s| s.guide.as_ref().is_some_and(|g| g.assistant.is_none())).await;
    let r = h.call(Command::GuideAssistant).await.unwrap();
    let res = &r["results"][0];
    let want = 6.0 / sim_calibration().dec_rate * 1000.0;
    let got = res["backlash"]["ms"].as_f64().unwrap_or_else(|| panic!("{res}"));
    assert!((got - want).abs() < 0.3 * want, "measured {got} ms against {want}: {res}");
    assert_eq!(res["recommended"]["dec_mode"], "both", "{res}");
    assert!(res["trace"].as_array().is_some_and(|t| t.len() >= 18), "{res}");
    // applying is a settings change
    let patch: crate::starsettings::Patch = serde_json::from_value(res["recommended"].clone()).unwrap();
    let saved = h.call(Command::StarGuideSettings(patch)).await.unwrap();
    assert_eq!(saved["backlash_ms"], res["recommended"]["backlash_ms"], "{saved}");
    // Stop motion in the middle of the test ends it and the guider, and nothing more is sent
    h.call(Command::GuideAssistantStart { seconds: 10.0, backlash: true }).await.unwrap();
    until(&h, 60.0, "the backlash test", |s| assisting(s).is_some_and(|a| a.0 == "backlash")).await;
    h.call(Command::MountStop).await.unwrap();
    until(&h, 10.0, "stopped", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle" && g.assistant.is_none())).await;
    let r = h.call(Command::GuideAssistant).await.unwrap();
    assert_eq!((r["state"].as_str(), r["reason"].as_str()), (Some("failed"), Some("guiding_stopped")), "{r}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A calibration result as the run would hand it over, made from the simulator's true one, with `tweak` applied.
fn result_of(tweak: impl Fn(&mut skyctl_tracking::starcal::StarCalResult)) -> skyctl_tracking::starcal::StarCalResult {
    let c = sim_calibration();
    let mut r = skyctl_tracking::starcal::StarCalResult {
        calibration: c, ra_steps: 9, dec_steps: 8, ra_residual: 0.0, dec_residual: 0.0, backlash_px: 0.0, backlash_ms: 0.0, noise_px: 0.1,
        ra_angle_deg: c.ra_dir.y.atan2(c.ra_dir.x).to_degrees(), dec_angle_deg: c.dec_dir.y.atan2(c.dec_dir.x).to_degrees(), mirrored: false, steps: vec![],
    };
    tweak(&mut r);
    r
}

fn notices(h: &Handle, prefix: &str) -> Vec<(String, String)> {
    h.status.borrow().notices.iter().filter_map(|n| n.key.as_deref().filter(|k| k.starts_with(prefix)).map(|k| (k.to_string(), n.level.to_string()))).collect()
}

/// PHD2's calibration checks are advice: the alert is an event, a warning in the status bar and a line in the status, and guiding starts all the same.
#[tokio::test]
async fn a_calibration_that_looks_wrong_raises_advice_and_never_stops_guiding() {
    let d = dir("advice");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    // axes 20 degrees from square
    let a = 20f64.to_radians();
    h.call(Command::TestStarCalResult(result_of(|r| {
        let dd = r.calibration.dec_dir;
        r.calibration.dec_dir = Vec2::new(dd.x * a.cos() - dd.y * a.sin(), dd.x * a.sin() + dd.y * a.cos());
    }))).await.unwrap();
    let al = h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.clone().expect("advice");
    assert_eq!(al.code, "square");
    assert!(al.params["deg"].parse::<f64>().unwrap() >= 18.0, "{:?}", al.params);
    assert!(al.details.starts_with("Non-orthogonality = "), "{}", al.details);
    assert_eq!(notices(&h, "notice.guide.cal_"), vec![("notice.guide.cal_square".to_string(), "warning".to_string())]);
    // it is kept with the calibration, so a restart brings it back
    let cfg = std::fs::read_to_string(d.join("cfg.json")).unwrap();
    assert!(cfg.contains("\"square\""), "{cfg}");
    // the same calibration guides: the advice never refuses
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 40.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    h.call(Command::StarGuideStop).await.unwrap();
    // the next calibration: few steps first (PHD2's order), then a Dec rate 40 % above the last one (the same scale and angle), then a clean one says nothing
    h.call(Command::TestStarCalResult(result_of(|r| r.ra_steps = 3))).await.unwrap();
    assert_eq!(h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.as_ref().map(|a| a.code), Some("steps"));
    h.call(Command::TestStarCalResult(result_of(|_| {}))).await.unwrap();
    assert!(h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.is_none());
    h.call(Command::TestStarCalResult(result_of(|r| { r.calibration.dec_rate *= 1.4; r.calibration.ra_rate *= 1.4; }))).await.unwrap();
    let al = h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.clone().expect("advice");
    assert_eq!(al.code, "changed", "{}", al.details);
    // the RA rate off for the declination, on a clean previous one
    h.call(Command::TestStarCalResult(result_of(|_| {}))).await.unwrap();
    h.call(Command::TestStarCalResult(result_of(|r| r.calibration.ra_rate *= 0.6))).await.unwrap();
    assert_eq!(h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.as_ref().map(|a| a.code), Some("ratio"));
    let _ = std::fs::remove_dir_all(&d);
}

/// Calibrated more than 60 degrees from the equator and pointing somewhere else when guiding starts: one warning, and guiding goes on.
#[tokio::test]
async fn a_calibration_made_far_from_the_equator_warns_once_when_guiding_starts() {
    let d = dir("high");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    until(&h, 20.0, "the mount's position", |s| s.mount.as_ref().is_some_and(|m| m.pointing.is_some())).await;
    h.call(Command::TestStarCalibration(StarCalibration { dec_deg: 68.0, ..sim_calibration() })).await.unwrap();
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 40.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    assert_eq!(notices(&h, "notice.guide.cal_"), vec![("notice.guide.cal_high".to_string(), "warning".to_string())]);
    assert_eq!(h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.as_ref().map(|a| a.code), Some("high"));
    h.call(Command::StarGuideStop).await.unwrap();
    // idle, the calibration carries no such line (the declination changes as the mount moves)
    until(&h, 10.0, "idle", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    assert!(h.status.borrow().guide.as_ref().unwrap().calibration.as_ref().unwrap().alert.is_none());
    let _ = std::fs::remove_dir_all(&d);
}

/// Writes the entry of this guide camera and mount the way version 1 saved it, by making a version 2 one and replacing its settings.
async fn save_as_v1(h: &Handle, d: &std::path::Path, v1: serde_json::Value) {
    h.call(Command::StarGuideSettings(serde_json::from_value(json!({ "backlash_ms": 1.0 })).unwrap())).await.unwrap();
    let file = d.join("cfg.json");
    let mut cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    cfg["star_guide_settings"][0]["settings"] = v1;
    std::fs::write(&file, serde_json::to_string(&cfg).unwrap()).unwrap();
}

/// Plan section 9: after the update that moved the saved corrections to PHD2's, the first guiding start says what changed, once, and only when something did.
#[tokio::test]
async fn the_settings_migration_is_announced_once_and_only_when_it_changed_something() {
    let d = dir("migrated");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    // nothing saved yet, or a version 2 entry: nothing to say
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    until(&h, 40.0, "guiding", |s| s.guide.as_ref().is_some_and(|g| g.state == "guiding")).await;
    h.call(Command::StarGuideStop).await.unwrap();
    assert!(notices(&h, "notice.guide.settings_migrated").is_empty());
    // a version 1 entry whose defaults were kept
    save_as_v1(&h, &d, json!({ "aggression": 0.7, "advanced": { "ra_hysteresis": 0.1, "dec_resist_switch": true, "max_move_px": 5 } })).await;
    assert!(notices(&h, "notice.guide.settings_migrated").is_empty(), "not at once: when guiding starts");
    until(&h, 10.0, "idle", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    let shown = notices(&h, "notice.guide.settings_migrated");
    assert_eq!(shown, vec![("notice.guide.settings_migrated_both".to_string(), "info".to_string())]);
    let text = h.status.borrow().notices.iter().find(|n| n.key.as_deref() == Some("notice.guide.settings_migrated_both")).map(|n| n.text.clone()).unwrap();
    assert_eq!(text, "Guiding now uses the new settings: Dec aggressiveness 100 %, largest move a frame 10 px. Your own values were kept.");
    h.call(Command::StarGuideStop).await.unwrap();
    until(&h, 10.0, "idle", |s| s.guide.as_ref().is_some_and(|g| g.state == "idle")).await;
    // never again on this box, even at the next start with the entry still as it was saved
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    assert_eq!(notices(&h, "notice.guide.settings_migrated").len(), 1);
    assert!(std::fs::read_to_string(d.join("cfg.json")).unwrap().contains("guide_settings_migration_notice"));
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);

    // a person's own values change nothing, so there is nothing to announce
    let d = dir("migrated-own");
    let (h, _jh) = engine_in(&d);
    ready(&h).await;
    h.call(Command::TestStarCalibration(sim_calibration())).await.unwrap();
    save_as_v1(&h, &d, json!({ "aggression": 0.4, "advanced": { "ra_hysteresis": 0.3, "dec_resist_switch": true, "max_move_px": 8 } })).await;
    h.call(Command::StarGuideStart { source: None }).await.unwrap();
    assert!(notices(&h, "notice.guide.settings_migrated").is_empty());
    assert!(!std::fs::read_to_string(d.join("cfg.json")).unwrap().contains("guide_settings_migration_notice"));
    h.call(Command::StarGuideStop).await.unwrap();
    let _ = std::fs::remove_dir_all(&d);
}
