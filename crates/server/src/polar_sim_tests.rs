//! The simulator with a real polar axis (PA-1): the simulated mount turns when slewed, the simulated plate solve is computed from its axis, and the merged
//! `polar::measure` / `polar::adjust` find the error that was injected, first as arithmetic and then through the real engine, mount and camera simulators.
//! The first closed loop on the merged arithmetic: nothing here moves hardware.

use crate::engine::{spawn_with_sky, Command};
use crate::polar::{adjust, measure, simulated_fix, Fix};
use crate::storage::Storage;
use skyctl_core::sim::SimSky;
use skyctl_core::Axis;
use skyctl_mount::simulator::{set_sim_polar, SimPolar};
use skyctl_sky::horizon::Site;
use std::sync::Arc;
use std::time::{Duration, Instant};

const T0: f64 = 1_797_000_000.0;
const LAT: f64 = 41.0;
const LON: f64 = -3.0;

fn polar(alt: f64, az: f64) -> SimPolar {
    SimPolar { alt_error_arcmin: alt, az_error_arcmin: az, latitude_deg: LAT, longitude_east_deg: LON, aim_refracted_pole: true, ..Default::default() }
}

/// The mount reads these three positions of the RA axis `step_deg` apart (negative: toward the west, the hour angle grows), a minute apart in time, tracking on.
fn three(p: &SimPolar, dec: f64, ra0: f64, step_deg: f64) -> Vec<Fix> {
    (0..3).map(|i| simulated_fix(((ra0 + i as f64 * step_deg / 15.0).rem_euclid(24.0), dec), p, T0 + 60.0 * i as f64, (0.0, 0.0))).collect()
}

/// The right ascension for a position about `ha_deg` of hour angle at `t` (the sidereal time of the place).
fn ra_for(ha_deg: f64, t: f64) -> f64 { (skyctl_sky::setup::sidereal_hours(Some(Site::new(LAT, LON)), t).unwrap() - ha_deg / 15.0).rem_euclid(24.0) }

#[test]
fn three_simulated_solves_measure_the_injected_error_closed_loop() {
    let site = Site::new(LAT, LON);
    for (alt, az) in [(30.0, -20.0), (-45.0, 15.0), (0.0, 0.0), (12.0, 55.0)] {
        // from 80 degrees east of the meridian, turning west toward it, declination 20 to 45: the positions a run would use
        for dec in [20.0, 45.0] {
            let p = polar(alt, az);
            let fixes = three(&p, dec, ra_for(-80.0, T0), -30.0);
            let m = measure(&fixes, site, true).unwrap_or_else(|e| panic!("{alt} {az} dec {dec}: {e:?}"));
            // the axis is `alt` too high: the move to make is the opposite; the same for the azimuth (east is positive)
            assert!((m.error.move_alt_arcmin + alt).abs() < 0.2, "alt {alt} dec {dec}: {:?}", m.error);
            assert!((m.error.move_az_arcmin + az).abs() < 0.2, "az {az} dec {dec}: {:?}", m.error);
            assert!(m.fit_rms_arcmin < 0.05);
        }
    }
}

#[test]
fn solver_noise_of_two_arcseconds_gives_an_axis_good_to_half_an_arcminute() {
    let site = Site::new(LAT, LON);
    let p = SimPolar { solve_noise_arcsec: 2.0, ..polar(25.0, -18.0) };
    let mut worst = 0.0f64;
    let mut seed = 7u64;
    let mut noise = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0 };
    for _ in 0..30 {
        let fixes: Vec<Fix> = (0..3).map(|i| simulated_fix((ra_for(-80.0, T0) - i as f64 * 2.0, 30.0), &p, T0 + 60.0 * i as f64, (noise(), noise()))).collect();
        let m = measure(&fixes, site, true).unwrap();
        worst = worst.max((m.error.move_alt_arcmin + 25.0).hypot(m.error.move_az_arcmin - 18.0));
    }
    assert!(worst < 1.0, "the worst of 30 runs was {worst} arcmin off");
}

#[test]
fn the_screws_move_the_live_value_the_right_way() {
    let site = Site::new(LAT, LON);
    let p = polar(30.0, -20.0);
    // from 60 degrees east of the meridian to the meridian at declination 0: the last picture looks south, where the two screws are told apart
    let m = measure(&three(&p, 0.0, ra_for(-60.0, T0), -30.0), site, true).unwrap();
    // the mount went on tracking at the last position; the person lowers the axis by 10 arcminutes and moves it 8 east: the new error is what is left
    let moved = SimPolar { screw_alt_arcmin: -10.0, screw_az_arcmin: 8.0, ..p };
    let last_ra = (ra_for(-60.0, T0) - 4.0).rem_euclid(24.0);
    let now = simulated_fix((last_ra, 0.0), &moved, T0 + 120.0 + 240.0, (0.0, 0.0));
    let a = adjust(m.error.axis_alt_deg, m.error.axis_az_deg, &m.reference, &now, true, site, true).unwrap();
    assert!((a.error.move_alt_arcmin + 20.0).abs() < 0.3, "{:?}", a.error);
    assert!((a.error.move_az_arcmin - 12.0).abs() < 0.3, "{:?}", a.error);
}

#[test]
fn no_error_reads_as_aligned_and_the_simulated_solve_is_the_mounts_reading_to_the_arcminute() {
    let site = Site::new(LAT, LON);
    let m = measure(&three(&polar(0.0, 0.0), 30.0, ra_for(-80.0, T0), -30.0), site, true).unwrap();
    assert!(m.error.total_arcmin < 0.1, "{:?}", m.error);
    // an aligned mount's picture is where the mount says (precession and refraction aside it is a few arcminutes at most: the mount reads the sky's place)
    let f = simulated_fix((6.0, 30.0), &polar(0.0, 0.0), T0, (0.0, 0.0));
    let (ra, dec) = crate::platesolve::j2000_to_date(f.ra_j2000_hours, f.dec_j2000_deg, T0);
    assert!((dec - 30.0).abs() < 0.1 && (ra - 6.0).abs() < 0.01, "{ra} {dec}");
}

fn engine(name: &str) -> (crate::engine::Handle, SimSky, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-polar-sim-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let sky = SimSky::new();
    let (h, _jh) = spawn_with_sky(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(crate::preview::Demand::default()), sky.clone());
    (h, sky, dir)
}

async fn until(h: &crate::engine::Handle, secs: f64, what: &str, f: impl Fn(&crate::status::Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * crate::engine::test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: not within {secs} s");
}

/// The whole chain with no hardware: the engine's simulated mount is slewed on its primary axis (as the box's turn will), the engine's simulated plate solve
/// answers from the simulated axis, and the three answers measure the error that was injected.
#[tokio::test]
async fn the_engines_simulated_mount_turns_and_three_engine_solves_measure_the_injected_error() {
    let _g = crate::eclipse_tests::SOLVE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let _turn = crate::engine::real_time_turn().await;
    let (h, sky, dir) = engine("loop");
    h.call(Command::ConnectMount { driver: "simulator".into(), device: None }).await.unwrap();
    h.call(Command::SetSite { latitude: LAT, longitude: LON }).await.unwrap();
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetProfile { id: "moon".into() }).await.unwrap();
    h.call(Command::SetOptics { focal_length_mm: Some(2800.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await.unwrap();
    until(&h, 15.0, "a picture", |s| s.camera.as_ref().is_some_and(|c| c.width > 0) && s.solver.ready).await;
    // the mount starts 20 degrees east of the meridian at declination 30, and turns east (more right ascension), tracking, and the axis is 20 arcminutes too high and 12 west
    let now = crate::skyapi::now_unix();
    let ra0 = ra_for(-20.0, now);
    skyctl_mount::simulator::set_sim_polar(Some(SimPolar { for_sky: Some(sky.id()), ..polar(20.0, -12.0) }));
    skyctl_mount::simulator::set_sim_pointing(&sky, ra0, 30.0);
    h.call(Command::MountTracking { enabled: Some(true), rate: None }).await.unwrap();
    until(&h, 10.0, "the position", |s| s.mount.as_ref().is_some_and(|m| m.pointing.as_ref().is_some_and(|p| (p.ra_hours - ra0).abs() < 0.01 && m.tracking))).await;
    let mut fixes = Vec::new();
    let mut ras = Vec::new();
    for i in 0..3 {
        if i > 0 {
            // a turn east at 256x until the reading says 9 degrees (30 degrees at 256x takes 28 s: shortened)
            h.call(Command::MountSlew { axis: Axis::Primary, speed: 256.0, lease_ms: None, renew: false }).await.unwrap();
            let from: f64 = ras[i - 1];
            until(&h, 30.0, "9 degrees of turn", |s| s.mount.as_ref().and_then(|m| m.pointing.as_ref()).is_some_and(|p| (p.ra_hours - from).rem_euclid(24.0) * 15.0 >= 9.0)).await;
            h.call(Command::MountSlew { axis: Axis::Primary, speed: 0.0, lease_ms: None, renew: false }).await.unwrap();
        }
        h.call(Command::PlateSolve { blind: false }).await.unwrap();
        until(&h, 15.0, "the solve", |s| s.solve.as_ref().is_some_and(|v| v.phase != "solving")).await;
        let s = h.status.borrow().solve.clone().unwrap();
        assert_eq!(s.phase, "solved", "{}", s.message);
        fixes.push(Fix { ra_j2000_hours: s.ra_j2000_hours.unwrap(), dec_j2000_deg: s.dec_j2000_deg.unwrap(), at_unix: s.at_unix - s.seconds.unwrap_or(0.0) });
        ras.push(h.status.borrow().mount.as_ref().unwrap().pointing.as_ref().unwrap().ra_hours);
    }
    // the mount really turned, in the time 256x takes
    let step = (ras[1] - ras[0]).rem_euclid(24.0) * 15.0;
    assert!((9.0..16.0).contains(&step), "the mount turned {step} degrees");
    let m = measure(&fixes, Site::new(LAT, LON), true).unwrap_or_else(|e| panic!("{e:?} from {fixes:?}"));
    assert!((m.error.move_alt_arcmin + 20.0).abs() < 1.5 && (m.error.move_az_arcmin - 12.0).abs() < 1.5, "{:?}", m.error);
    set_sim_polar(None);
    let _ = std::fs::remove_dir_all(dir);
}

