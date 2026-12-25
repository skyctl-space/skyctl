//! An alt-az mount (the simulator's alt-az mode): no meridian flip, no star guiding, and a guiding calibration of its own kind that survives the
//! meridian. The equatorial behaviour is what every other engine test (and the golden scenarios) holds.
use super::super::*;
use skyctl_core::sim::SimSky;
use super::park_tests::noon_longitude;

fn start(dir: &std::path::Path, sky: SimSky) -> (Handle, std::thread::JoinHandle<()>) {
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()), sky)
}

fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skyctl-altaz-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cfg.json"), r#"{"test_keep_sim_calibration":true}"#).unwrap();
    dir
}

/// An alt-az simulated mount that points at the Sun (as after a Go to).
fn alt_az_sky() -> SimSky {
    let sky = SimSky::new();
    skyctl_mount::simulator::set_sim_alt_az(&sky);
    let (ra, dec) = skyctl_tracking::solar::sun_equatorial(unix_now_f64());
    skyctl_mount::simulator::set_sim_pointing(&sky, ra, dec);
    sky
}

async fn until<F: Fn(&Status) -> bool>(h: &Handle, secs: f64, what: &str, f: F) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}: not within {secs} s; notices {:?}", h.status.borrow().notices.iter().map(|n| n.text.clone()).collect::<Vec<_>>());
}

/// Camera, site (the Sun two hours past the meridian, or nearly overhead with `zenith`), mount, tracking on the Sun.
async fn set_up(h: &Handle, zenith: bool) {
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "sun_ha".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(242.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    let (latitude, longitude) = if zenith {
        let dec = skyctl_tracking::solar::sun_equatorial(unix_now_f64()).1;
        (dec + 2.0, noon_longitude())
    } else {
        (10.0, (noon_longitude() + 30.0 + 180.0).rem_euclid(360.0) - 180.0)
    };
    h.call(Command::SetSite { latitude, longitude }).await.unwrap();
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(h, 15.0, "the Sun is found", |s| s.sun.is_some()).await;
    h.call(Command::StartTracking { mode: "limb".into(), x: None, y: None, radius: None }).await.unwrap();
    until(h, 15.0, "the tracker runs", |s| s.tracking.as_ref().is_some_and(|t| !t.lost)).await;
    until(h, 15.0, "the mount says alt-az", |s| s.mount.as_ref().is_some_and(|m| m.alt_az == Some(true))).await;
}

#[tokio::test]
async fn an_altaz_mount_has_no_meridian_flip_and_no_star_guiding() {
    let _turn = crate::engine::real_time_turn().await;
    let d = dir("refusals");
    let (h, _jh) = start(&d, alt_az_sky());
    set_up(&h, false).await;
    for c in [
        Command::SetAutoFlip { enabled: true, record_min: 5.0, flip_min: 1.0 },
        Command::StartFlip { record_only: false, restore: false },
        Command::StartFlip { record_only: true, restore: false },
    ] {
        let e = h.call(c).await.expect_err("no flip on alt-az");
        assert!(e.contains("no meridian flip"), "{e}");
    }
    // switching it off is always possible
    h.call(Command::SetAutoFlip { enabled: false, record_min: 5.0, flip_min: 1.0 }).await.unwrap();
    assert_eq!(h.status.borrow().auto_flip.stage, "off");
    let e = h.call(Command::PointingOffset { learn: true, clear: false }).await.expect_err("no offset without a side of the pier");
    assert!(e.contains("alt-az"), "{e}");
    let _ = std::fs::remove_dir_all(d);
}

#[tokio::test]
async fn an_altaz_calibration_is_marked_saved_without_a_side_and_restored() {
    let _turn = crate::engine::real_time_turn().await;
    let d = dir("restore");
    let cfg = d.join("cfg.json");
    let (h, jh) = start(&d, alt_az_sky());
    set_up(&h, false).await;
    h.call(Command::Calibrate).await.unwrap();
    until(&h, 90.0, "calibrated", |s| s.guiding.state == "off" && s.guiding.calibration.is_some()).await;
    drop(h);
    jh.join().unwrap();
    let saved = crate::config::read(&cfg).remove("guiding_calibration").expect("saved");
    assert!(saved["side"].is_null(), "{saved}");
    let altitude = saved["calibration"]["altaz"]["altitude_deg"].as_f64().expect("the altitude is kept");
    assert!((20.0..80.0).contains(&altitude), "{altitude}");

    let (h, _jh) = start(&d, alt_az_sky());
    set_up(&h, false).await;
    until(&h, 30.0, "restored", |s| s.guiding.calibration.is_some()).await;
    h.call(Command::StartGuiding { center: false }).await.unwrap();
    let _ = std::fs::remove_dir_all(d);
}

#[tokio::test]
async fn near_the_zenith_an_altaz_mount_is_not_calibrated() {
    let _turn = crate::engine::real_time_turn().await;
    let d = dir("zenith");
    let (h, _jh) = start(&d, alt_az_sky());
    set_up(&h, true).await;
    let e = h.call(Command::Calibrate).await.expect_err("the keyhole");
    assert!(e.contains("zenith"), "{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// A mount like a Celestron in alt-az: tracking and the pad only, the rate on its hand control.
#[tokio::test]
async fn a_mount_without_guide_pulses_is_for_tracking_only() {
    let _turn = crate::engine::real_time_turn().await;
    let d = dir("trackingonly");
    let sky = alt_az_sky();
    skyctl_mount::simulator::set_sim_tracking_only(&sky);
    let (h, _jh) = start(&d, sky);
    set_up(&h, false).await;
    until(&h, 15.0, "said in the status", |s| s.mount.as_ref().is_some_and(|m| m.no_guide_pulses && m.rate_on_hand_control)).await;
    let e = h.call(Command::Calibrate).await.expect_err("no calibration");
    assert!(e.contains("guide pulses"), "{e}");
    let e = h.call(Command::MountTracking { enabled: None, rate: Some(TrackingRate::Lunar) }).await.expect_err("the rate is not set from here");
    assert!(e.contains("hand control"), "{e}");
    // tracking itself still switches off and on
    h.call(Command::MountTracking { enabled: Some(false), rate: None }).await.unwrap();
    h.call(Command::MountTracking { enabled: Some(true), rate: Some(TrackingRate::Solar) }).await.unwrap();
    let _ = std::fs::remove_dir_all(d);
}
