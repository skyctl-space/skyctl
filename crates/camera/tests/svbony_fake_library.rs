//! The SVBONY driver against a FAKE `libSVBCameraSDK` (a cdylib built here from `tests/fake_svbony/lib.rs`), loaded by the driver's own loader
//! (`SKYCTL_SVBONY_LIB`), so the real `dlopen`, the hand-written signatures and the call order are exercised. No SVBONY camera was involved: this checks the
//! code against our reading of the SDK header and INDI, not against SVBONY's library.
#![cfg(feature = "svbony")]

use libloading::Library;
use skyctl_camera::svbony::{self, SvbonyDriver};
use skyctl_core::camera::*;
use skyctl_core::{BayerPattern, Error, Frame, PixelFormat};
use std::ffi::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const T: Duration = Duration::from_millis(200);

struct Fake {
    lib: Library,
}

impl Fake {
    /// The calls since the last time, one per line.
    fn log(&self) -> Vec<String> {
        let mut buf = vec![0 as c_char; 1 << 18];
        let f = unsafe { self.lib.get::<unsafe extern "C" fn(*mut c_char, usize) -> usize>(b"fakesvb_log\0") }.unwrap();
        let n = unsafe { f(buf.as_mut_ptr(), buf.len()) };
        let s: String = buf[..n].iter().map(|c| *c as u8 as char).collect();
        s.lines().map(String::from).collect()
    }
    fn set(&self, name: &str, v: c_int) {
        let f = unsafe { self.lib.get::<unsafe extern "C" fn(*const c_char, c_int)>(b"fakesvb_set\0") }.unwrap();
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { f(c.as_ptr(), v) };
    }
}

fn build_fake(out: &Path) -> PathBuf {
    std::fs::create_dir_all(out).unwrap();
    let so = out.join(format!("libfakesvbony.{}", std::env::consts::DLL_EXTENSION));
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_svbony/lib.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let st = Command::new(rustc).args(["--crate-type", "cdylib", "--edition", "2021", "-O", "--crate-name", "fakesvbony", "-o"]).arg(&so).arg(&src).status().expect("rustc runs");
    assert!(st.success(), "the fake libSVBCameraSDK builds");
    so
}

/// A frame, waiting through the timeouts as the engine does.
fn frame(cam: &mut Box<dyn Camera>) -> Result<Frame, Error> {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        match cam.capture(T) {
            Err(Error::Timeout) => assert!(Instant::now() < end, "no frame and no error"),
            r => return r,
        }
    }
}

fn has(log: &[String], line: &str) -> bool {
    log.iter().any(|l| l == line)
}

fn at(log: &[String], line: &str) -> usize {
    log.iter().position(|l| l == line).unwrap_or_else(|| panic!("{line} in {log:?}"))
}

/// One test, in phases: the driver loads the library once per process and the fake keeps one state, so the phases must not run side by side.
#[test]
fn the_svbony_driver_against_the_fake_library() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fakesvbony-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let so = build_fake(&tmp);
    // set before anything loads the library; the test binary runs this one test
    std::env::set_var("SKYCTL_SVBONY_LIB", &so);
    let fake = Fake { lib: unsafe { Library::new(&so) }.unwrap() };

    // ---- loading and listing
    assert_eq!(svbony::sdk_error(), None);
    assert_eq!(svbony::sdk_status().version.as_deref(), Some("9, 9, 9"));
    let list = SvbonyDriver.enumerate().unwrap();
    assert_eq!(list.iter().map(|c| (c.driver.as_str(), c.id.as_str(), c.name.as_str())).collect::<Vec<_>>(),
        [("svbony", "7", "SVBONY SV705C"), ("svbony", "8", "SVBONY SV305M Pro"), ("svbony", "9", "SVBONY SV605CC")]);
    assert!(SvbonyDriver.open("3").is_err());
    fake.log();

    // ---- the open sequence of a colour camera: defaults, auto-save off, the exposure written, raw 16, video mode
    let mut cam = SvbonyDriver.open("7").unwrap();
    let log = fake.log();
    let order = ["open 7", "restore_defaults", "auto_save 0", "property", "set 1 20000", "image_type 4", "roi 0 0 320 240 1", "mode 0"];
    assert!(order.windows(2).all(|w| at(&log, w[0]) < at(&log, w[1])), "{log:?}");
    assert_eq!(cam.info().name, "SVBONY SV705C");
    assert_eq!(cam.sensor_size(), Some((320, 240)));
    assert!((cam.pixel_size_um().unwrap() - 2.9).abs() < 1e-6);
    assert_eq!(cam.bayer(), Some(BayerPattern::Grbg));
    assert_eq!(cam.binning_modes(), [1], "a colour camera is not binned");
    assert!(cam.set_binning(2).is_err());
    assert!(cam.cooler().is_none());
    assert!(cam.set_cooler(&CoolerRequest { on: Some(true), ..Default::default() }).is_err());
    assert_eq!(cam.temperature_c(), Some(21.5));

    // ---- controls, and the gain takes because an exposure was written at open
    let c = cam.controls().unwrap();
    assert_eq!(c.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), [CTRL_EXPOSURE_US, CTRL_GAIN, CTRL_OFFSET, "frame_speed", CTRL_HIGH_BIT_DEPTH]);
    cam.set_control(CTRL_GAIN, 9999.0).unwrap();
    assert_eq!(cam.controls().unwrap()[1].value, 500.0);
    assert!(matches!(cam.set_control("bogus", 1.0), Err(Error::Invalid(_))));

    // ---- video: started once, a setting change stops it, and the first frame after the restart is thrown away
    let f = frame(&mut cam).unwrap();
    assert_eq!((f.width, f.height, f.format, f.data.len()), (320, 240, PixelFormat::Mono16, 320 * 240 * 2));
    assert_eq!(f.bayer, Some(BayerPattern::Grbg));
    assert_eq!(f.data[0], 1);
    assert_eq!(frame(&mut cam).unwrap().data[0], 2);
    cam.set_control(CTRL_EXPOSURE_US, 1000.0).unwrap();
    assert_eq!(frame(&mut cam).unwrap().data[0], 4, "frame 3 was held back and dropped");
    cam.set_control(CTRL_HIGH_BIT_DEPTH, 0.0).unwrap();
    let f = frame(&mut cam).unwrap();
    assert_eq!((f.format, f.data.len()), (PixelFormat::Mono8, 320 * 240));

    // ---- regions: the size down to 8 x 2, an even corner, the capture stopped first
    cam.set_roi(Roi { x: 13, y: 7, width: 101, height: 55 }).unwrap();
    assert_eq!(cam.roi(), Some(Roi { x: 12, y: 6, width: 96, height: 54 }));
    let f = frame(&mut cam).unwrap();
    assert_eq!((f.width, f.height), (96, 54));
    assert!(cam.set_roi(Roi { x: 300, y: 0, width: 64, height: 64 }).is_err());

    // ---- an error from the SDK is an error, and the next capture starts again
    fake.log();
    fake.set("data_error", 1);
    let e = frame(&mut cam).unwrap_err().to_string();
    assert!(e.contains("removed"), "{e}");
    fake.set("data_error", 0);
    frame(&mut cam).unwrap();
    assert!(has(&fake.log(), "start"));

    // ---- silence: one restart after the exposure plus 7 s, then an error
    fake.set("silent", 1);
    fake.log();
    let t = Instant::now();
    let e = frame(&mut cam).unwrap_err().to_string();
    assert!(e.contains("also after a restart"), "{e}");
    assert!(t.elapsed() >= Duration::from_secs(14), "two silences of 7 s each");
    let log = fake.log();
    assert_eq!(log.iter().filter(|l| *l == "start").count(), 1, "one restart: {}", log.len());
    fake.set("silent", 0);
    frame(&mut cam).unwrap();
    drop(cam);
    assert!(has(&fake.log(), "close 7"));

    // ---- a mono camera: no colour pattern, and it bins
    let mut cam = SvbonyDriver.open("8").unwrap();
    assert_eq!(cam.bayer(), None);
    assert_eq!(cam.binning_modes(), [1, 2]);
    cam.set_binning(2).unwrap();
    let f = frame(&mut cam).unwrap();
    assert_eq!((f.width, f.height, cam.binning()), (160, 120, 2));
    assert_eq!(cam.roi(), Some(Roi { x: 0, y: 0, width: 320, height: 240 }));
    drop(cam);
    fake.log();

    // ---- a cooled camera: soft-trigger mode from the open on, never changed; tenths of a degree
    let mut cam = SvbonyDriver.open("9").unwrap();
    assert!(has(&fake.log(), "mode 1"));
    assert_eq!(frame(&mut cam).unwrap().data[0], 1);
    let c = cam.cooler().unwrap();
    assert_eq!((c.on, c.target_c, c.target_min_c, c.target_max_c, c.fan, c.heater), (false, Some(0.0), Some(-40.0), Some(30.0), None, None));
    fake.log();
    cam.set_cooler(&CoolerRequest { on: Some(true), target_c: Some(-10.4), fan: None, heater: None }).unwrap();
    let log = fake.log();
    assert!(at(&log, "set 15 -100") < at(&log, "set 14 1"), "the target first: {log:?}");
    assert!(!has(&log, "stop"), "a cooler change leaves the capture alone");
    let c = cam.cooler().unwrap();
    assert_eq!((c.on, c.target_c, c.power_pct), (true, Some(-10.0), Some(60.0)));
    assert!(cam.set_cooler(&CoolerRequest { fan: Some(true), ..Default::default() }).is_err());
    // a settings change stops the capture; the frame the camera held back is drained, not delivered
    cam.set_control(CTRL_GAIN, 100.0).unwrap();
    let f = frame(&mut cam).unwrap();
    assert_ne!(f.data[0], 0xEE, "a held-back frame was delivered");
    // one long exposure, one trigger, however many times the engine asks
    fake.set("silent", 1);
    cam.set_control(CTRL_EXPOSURE_US, 60_000_000.0).unwrap();
    fake.log();
    for _ in 0..3 {
        assert!(matches!(cam.capture(Duration::from_millis(20)), Err(Error::Timeout)));
    }
    assert_eq!(fake.log().iter().filter(|l| *l == "trigger").count(), 1);
    // halting aborts it, and the next capture triggers a fresh exposure
    cam.halt_stream();
    fake.set("silent", 0);
    let f = frame(&mut cam).unwrap();
    assert_ne!(f.data[0], 0xEE);
    let log = fake.log();
    assert!(has(&log, "stop") && has(&log, "trigger"), "{log:?}");
    assert!(!log.iter().any(|l| l.starts_with("mode")), "the mode is never changed after the open: {log:?}");
    drop(cam);
    let _ = std::fs::remove_dir_all(&tmp);
}
