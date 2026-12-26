//! A night by hand on the simulators (the deep-sky gap list, 2026-12-17): Still mode, a Go to a catalogue object, then a sequence of FITS
//! frames. No golden files: the test asserts the folder's name, the count and the cards stacking tools read.
use super::harness::*;
use std::path::{Path, PathBuf};
use super::super::*;
use super::super::goto_point::{GotoReq, GotoWhat};

fn fits_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { out.extend(fits_files(&p)) } else if p.extension().is_some_and(|x| x == "fits") && !p.to_string_lossy().contains("calibration") { out.push(p) }
        }
    }
    out.sort();
    out
}

/// The 80-character cards of the primary header, up to END.
fn cards(p: &Path) -> Vec<String> {
    let b = std::fs::read(p).unwrap();
    b.chunks(80).map(|c| String::from_utf8_lossy(c).trim_end().to_string()).take_while(|c| c != "END").collect()
}

fn card<'a>(cards: &'a [String], key: &str) -> Option<&'a str> {
    cards.iter().find(|c| c.starts_with(&format!("{key:<8}="))).map(|c| c[10..].split('/').next().unwrap().trim().trim_matches('\'').trim())
}

#[tokio::test]
async fn a_night_by_hand_names_the_folder_and_the_cards_for_the_target() {
    let s = Scn::start("night-by-hand").await;
    s.ok(Command::SetSite { latitude: 20.0, longitude: -100.0 }).await;
    s.ok(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await;
    s.ok(Command::SetProfile { id: "other".into() }).await;
    s.ok(Command::SetOptics { focal_length_mm: Some(1000.0), focal_multiplier: 1.0, pixel_size_um: None, binning: 1 }).await;
    s.first_picture().await;
    s.ok(Command::SetManualExposure { enabled: true }).await;
    s.ok(Command::SetControl { id: "exposure_us".into(), value: 200_000.0 }).await;
    s.connect_sim_mount().await;
    // the server resolves `dso:M 31` to this point and passes its name (the route is tested in gotoapi.rs); below the horizon is allowed so that the test does not depend on the hour
    let what = GotoWhat::Point { ra_hours: 0.712, dec_deg: 41.27, name: Some("M 31".into()), user: false };
    s.ok(Command::MountGotoSky(Box::new(GotoReq { what, check_only: false, allow_unsynced_clock: true, allow_below_horizon: true, allow_near_sun: false, ticket: None, cards: vec![] }))).await;
    s.until(60.0, "the Go to is done", |st| st.goto.is_none()).await;
    s.until(30.0, "the mount's position is known", |st| st.mount.as_ref().is_some_and(|m| m.pointing.is_some())).await;
    s.ok(Command::CaptureBursts { name: None, frames: Some(3), seconds: None, interval_s: None, bursts: None, format: Some("fits".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await;
    s.until(60.0, "the sequence is saved", |st| st.capture.state == "idle" && st.capture.last_file.is_some()).await;
    let files = fits_files(&s.dir.join("data"));
    assert_eq!(files.len(), 3, "{files:?}");
    let folder = files[0].parent().unwrap().parent().unwrap().file_name().unwrap().to_string_lossy().to_string();
    assert!(folder.starts_with("M-31_"), "the folder is named for the target: {folder}");
    for f in &files {
        let c = cards(f);
        assert_eq!(card(&c, "OBJECT"), Some("M 31"), "{f:?}");
        assert_eq!(card(&c, "IMAGETYP"), Some("Light Frame"));
        assert_eq!(card(&c, "XBINNING"), Some("1"));
        assert_eq!(card(&c, "FOCALLEN"), Some("1000.0"));
        assert!(card(&c, "OBJCTRA").is_some_and(|v| v.starts_with("00 4")), "RA near 0h43: {c:?}");
        assert!(card(&c, "OBJCTDEC").is_some_and(|v| v.starts_with("+41")), "{c:?}");
        let ra: f64 = card(&c, "RA").unwrap().parse().unwrap();
        assert!((ra - 10.68).abs() < 1.0, "RA in degrees: {ra}");
        assert!(card(&c, "DEC").is_some() && card(&c, "OFFSET").is_some() && card(&c, "EXPTIME").is_some());
    }
    s.discard();
}
