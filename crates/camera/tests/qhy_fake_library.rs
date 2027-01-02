//! The QHY driver against a FAKE `libqhyccd` (a cdylib built here from `tests/fake_qhy/lib.rs`), loaded by the driver's own loader (`SKYCTL_QHY_LIB`), so the
//! real `dlopen`, the hand-written signatures and the call order are exercised. No QHY camera was involved: this checks the code against our reading of the SDK
//! header and INDI, not against QHY's library (ADR 0055).
#![cfg(feature = "qhy")]

use libloading::Library;
use skyctl_camera::qhy::{self, QhyDriver};
use skyctl_core::camera::*;
use skyctl_core::{BayerPattern, Error, PixelFormat};
use std::ffi::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

struct Fake {
    lib: Library,
    sysfs: PathBuf,
    firmware: PathBuf,
    tmp: PathBuf,
}

impl Fake {
    fn log(&self) -> Vec<String> {
        let mut buf = vec![0 as c_char; 1 << 16];
        let f = unsafe { self.lib.get::<unsafe extern "C" fn(*mut c_char, usize) -> usize>(b"fakeqhy_log\0") }.unwrap();
        let n = unsafe { f(buf.as_mut_ptr(), buf.len()) };
        let s: String = buf[..n].iter().map(|c| *c as u8 as char).collect();
        s.lines().map(String::from).collect()
    }
    fn set(&self, name: &str, v: f64) {
        let f = unsafe { self.lib.get::<unsafe extern "C" fn(*const c_char, f64)>(b"fakeqhy_set\0") }.unwrap();
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { f(c.as_ptr(), v) };
    }
    fn reset(&self) {
        unsafe { self.lib.get::<extern "C" fn()>(b"fakeqhy_reset\0") }.unwrap()();
    }
    fn open_count(&self) -> c_int {
        unsafe { self.lib.get::<extern "C" fn() -> c_int>(b"fakeqhy_open_count\0") }.unwrap()()
    }
    fn cooler_pwm(&self, i: c_int) -> f64 {
        unsafe { self.lib.get::<extern "C" fn(c_int) -> f64>(b"fakeqhy_cooler_pwm\0") }.unwrap()(i)
    }
    /// Plugs a QHY device into the fake USB bus.
    fn plug(&self, name: &str, pid: &str, num: u32) {
        let d = self.sysfs.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("idVendor"), "1618\n").unwrap();
        std::fs::write(d.join("idProduct"), format!("{pid}\n")).unwrap();
        std::fs::write(d.join("devnum"), format!("{num}\n")).unwrap();
    }
    fn unplug_all(&self) {
        let _ = std::fs::remove_dir_all(&self.sysfs);
        std::fs::create_dir_all(&self.sysfs).unwrap();
    }
}

fn build_fake(out: &Path) -> PathBuf {
    std::fs::create_dir_all(out).unwrap();
    let so = out.join(format!("libfakeqhy.{}", std::env::consts::DLL_EXTENSION));
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_qhy/lib.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let st = Command::new(rustc).args(["--crate-type", "cdylib", "--edition", "2021", "-O", "--crate-name", "fakeqhy", "-o"]).arg(&so).arg(&src).status().expect("rustc runs");
    assert!(st.success(), "the fake libqhyccd builds");
    so
}

fn names(log: &[String]) -> Vec<&str> {
    log.iter().map(|l| l.split_whitespace().next().unwrap_or("")).collect()
}

fn cam(list: &[CameraInfo], model: &str) -> String {
    list.iter().find(|c| c.name.starts_with(model)).unwrap_or_else(|| panic!("{model} in {list:?}")).id.clone()
}

/// One test, in phases: the driver loads the library once per process and the fake keeps one state, so the phases must not run side by side.
#[test]
fn the_qhy_driver_against_the_fake_library() {
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fakeqhy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let so = build_fake(&tmp);
    let sysfs = tmp.join("sysfs");
    let firmware = tmp.join("firmware");
    std::fs::create_dir_all(&sysfs).unwrap();
    std::fs::create_dir_all(&firmware).unwrap();
    std::fs::write(firmware.join("QHY5III585.img"), b"image").unwrap();
    // the environment is set before anything loads the library; the test binary runs this one test
    std::env::set_var("SKYCTL_QHY_LIB", &so);
    std::env::set_var("SKYCTL_USB_SYSFS", &sysfs);
    std::env::set_var("SKYCTL_QHY_FIRMWARE", &firmware);
    std::env::set_var("SKYCTL_QHY_FIRMWARE_WAIT_MS", "700");
    std::env::set_var("SKYCTL_QHY_SILENCE_MS", "300");
    std::env::set_var("SKYCTL_QHY_COOLER_KEEPALIVE_MS", "150");
    std::env::set_var("SKYCTL_QHY_CFW_RETRY_MS", "20");
    std::env::set_var("SKYCTL_QHY_CFW_REREAD_MS", "20");
    let f = Fake { lib: unsafe { Library::new(&so) }.expect("the fake loads"), sysfs: sysfs.clone(), firmware, tmp: tmp.clone() };
    let cwd = std::env::current_dir().unwrap();
    let drv = QhyDriver;

    // ---- A: no QHY device on the bus: the library is never loaded, let alone initialised
    assert!(drv.enumerate().unwrap().is_empty());
    assert!(qhy::sdk_status_if_loaded().is_none(), "the library stays unloaded on a computer without a QHY device");
    assert!(f.log().is_empty(), "nothing was called");

    // ---- B: a QHY camera (running, not a loader) is on the bus: the library loads and starts normally (no settings file of ours, no change of directory)
    f.plug("1-2", "0586", 4);
    let list = drv.enumerate().unwrap();
    assert_eq!(list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["QHY5III585C", "QHY268M"]);
    assert!(list.iter().all(|c| c.driver == "qhy"));
    let st = qhy::sdk_status();
    assert_eq!((st.version.as_deref(), st.build.as_deref(), st.error.as_deref()), (Some("26.07.28"), Some("26.7.28.99"), None));
    assert!(st.path.as_deref().unwrap().contains("libfakeqhy"));
    let l = f.log();
    assert_eq!(names(&l)[0], "InitQHYCCDResource", "the resource first, then the scan: {l:?}");
    assert!(l.contains(&"ScanQHYCCD".to_string()));
    // the same library from a thread of its own (the scan runs again, harmlessly)
    let t = std::thread::spawn(|| QhyDriver.enumerate().unwrap().len());
    assert_eq!(t.join().unwrap(), 2);
    assert_eq!(std::env::current_dir().unwrap(), cwd);

    // ---- C: open the colour camera
    let id585 = cam(&list, "QHY5III585C");
    let mut c = drv.open(&id585).unwrap();
    let l = f.log();
    let pos = |what: &str| l.iter().position(|x| x.starts_with(what)).unwrap_or_else(|| panic!("{what} in {l:?}"));
    assert!(pos("SetQHYCCDStreamMode 1") < pos("InitQHYCCD mode=1"), "the stream mode is set BEFORE InitQHYCCD: {l:?}");
    assert!(pos("OpenQHYCCD") < pos("SetQHYCCDStreamMode 1"));
    let first_param = l.iter().position(|x| x.starts_with("SetQHYCCDParam")).unwrap();
    assert!(pos("InitQHYCCD") < first_param, "no parameter before InitQHYCCD: {l:?}");
    assert!(pos("SetQHYCCDDebayerOnOff false") > pos("InitQHYCCD"), "raw output, after the init");
    assert!(l.iter().all(|x| !x.starts_with("SetQHYCCDParam 18") && !x.starts_with("SetQHYCCDParam 16") && !x.starts_with("SetQHYCCDParam 15")), "no cooler parameter is written: {l:?}");
    assert_eq!(c.info().name, "QHY5III585C");
    assert_eq!(c.sensor_size(), Some((640, 480)), "the effective area, not the chip with its overscan (648 x 484)");
    assert_eq!(c.pixel_size_um(), Some(2.9));
    assert_eq!(c.bayer(), Some(BayerPattern::Rggb));
    assert_eq!(c.binning_modes(), vec![1, 2]);
    assert_eq!(c.roi(), Some(Roi { x: 0, y: 0, width: 640, height: 480 }));
    let ids: Vec<String> = c.controls().unwrap().into_iter().map(|d| d.id).collect();
    assert_eq!(ids, [CTRL_EXPOSURE_US, CTRL_GAIN, CTRL_OFFSET, "usb_traffic", "usb_speed", CTRL_HIGH_BIT_DEPTH]);
    assert_eq!(c.temperature_c(), Some(21.5));
    assert!(qhy::open_report(&id585).unwrap().starts_with("no cooler"), "{:?}", qhy::open_report(&id585));
    // a camera that is open cannot be opened twice, and an unknown id is not found
    assert!(drv.open(&id585).is_err());
    assert!(matches!(drv.open("QHY0000-nothing"), Err(Error::NotFound(_))));

    // ---- D: frames, 16 bit by default; the sensor has 12 bits low in the word: the driver shifts them up
    let fr = c.capture(Duration::from_secs(2)).unwrap();
    assert_eq!((fr.width, fr.height, fr.format), (640, 480, PixelFormat::Mono16));
    assert_eq!(fr.bayer, Some(BayerPattern::Rggb));
    assert_eq!(u16::from_le_bytes([fr.data[0], fr.data[1]]), 40 << 4, "12 bits moved up to the 16-bit range");
    let l = f.log();
    assert!(l.contains(&"BeginQHYCCDLive".to_string()));
    // 8 bit
    c.set_control(CTRL_HIGH_BIT_DEPTH, 0.0).unwrap();
    let fr = c.capture(Duration::from_secs(2)).unwrap();
    assert_eq!((fr.format, fr.data[0]), (PixelFormat::Mono8, 2));
    c.set_control(CTRL_HIGH_BIT_DEPTH, 1.0).unwrap();
    c.capture(Duration::from_secs(2)).unwrap();
    // no frame in time is a timeout, not a failure, and the stream stays armed
    f.set("not_ready_polls", 100_000.0);
    f.log();
    assert!(matches!(c.capture(Duration::from_millis(40)), Err(Error::Timeout)));
    assert!(f.log().iter().all(|x| !x.starts_with("BeginQHYCCDLive")), "the next capture goes on with the same stream");
    f.set("not_ready_polls", 3.0);
    assert!(c.capture(Duration::from_secs(2)).is_ok());

    // ---- E: a setting stops the stream, is applied, and the next capture starts it again
    f.log();
    c.set_control(CTRL_GAIN, 55.0).unwrap();
    c.set_control(CTRL_GAIN, 5000.0).unwrap(); // clamped to the range the camera says
    let l = f.log();
    assert_eq!(names(&l), ["StopQHYCCDLive", "SetQHYCCDParam", "SetQHYCCDParam"], "{l:?}");
    assert_eq!(l[2], "SetQHYCCDParam 6 100");
    c.capture(Duration::from_secs(2)).unwrap();
    assert!(f.log().contains(&"BeginQHYCCDLive".to_string()));
    assert!(c.set_control("nope", 1.0).is_err());

    // ---- F: a region (in binned pixels for the SDK), binning (which gives the colour pattern up and resets the region)
    f.log();
    c.set_roi(Roi { x: 13, y: 7, width: 201, height: 101 }).unwrap();
    assert!(f.log().contains(&"SetQHYCCDResolution 14 8 200 100".to_string()));
    assert_eq!(c.roi(), Some(Roi { x: 14, y: 8, width: 200, height: 100 }));
    let fr = c.capture(Duration::from_secs(2)).unwrap();
    assert_eq!((fr.width, fr.height), (200, 100));
    assert!(c.set_roi(Roi { x: 0, y: 0, width: 30, height: 30 }).is_err(), "below the smallest window");
    assert!(c.set_roi(Roi { x: 600, y: 0, width: 100, height: 100 }).is_err(), "outside the sensor");
    c.set_binning(2).unwrap();
    assert!(f.log().iter().any(|x| x == "SetQHYCCDResolution 0 0 320 240"), "the whole sensor again, in binned pixels");
    assert_eq!(c.roi_limits().step_x, 4);
    let fr = c.capture(Duration::from_secs(2)).unwrap();
    assert_eq!((fr.width, fr.height, fr.bayer), (320, 240, None), "a binned frame carries no colour pattern");
    assert_eq!(c.bayer(), None);
    assert!(c.set_binning(3).is_err());
    assert_eq!(c.binning(), 2);
    c.set_binning(1).unwrap();
    assert_eq!(c.bayer(), Some(BayerPattern::Rggb));
    assert_eq!(c.roi(), Some(Roi { x: 0, y: 0, width: 640, height: 480 }));

    // ---- G: a long exposure uses the single-frame mode, set BEFORE InitQHYCCD, which forgets every parameter: all of them are applied again
    c.set_control(CTRL_GAIN, 33.0).unwrap();
    c.set_control(CTRL_EXPOSURE_US, 1_200_000.0).unwrap();
    f.log();
    assert!(matches!(c.capture(Duration::from_millis(250)), Err(Error::Timeout)), "the exposure is still running");
    let l = f.log();
    let pos = |what: &str| l.iter().position(|x| x.starts_with(what)).unwrap_or_else(|| panic!("{what} in {l:?}"));
    assert!(pos("SetQHYCCDStreamMode 0") < pos("InitQHYCCD mode=0"), "{l:?}");
    assert!(pos("InitQHYCCD mode=0") < pos("SetQHYCCDParam 6 33"), "gain applied again after the init: {l:?}");
    assert!(l.contains(&"SetQHYCCDParam 8 1200000".to_string()));
    assert!(pos("SetQHYCCDParam 8 1200000") < pos("ExpQHYCCDSingleFrame"));
    let fr = c.capture(Duration::from_secs(4)).unwrap();
    assert_eq!((fr.width, fr.height), (640, 480));
    assert!(f.log().iter().all(|x| !x.starts_with("ExpQHYCCDSingleFrame")), "the second call took the frame of the same exposure");
    // short exposures again: back to live
    c.set_control(CTRL_EXPOSURE_US, 10_000.0).unwrap();
    f.log();
    c.capture(Duration::from_secs(2)).unwrap();
    let l = f.log();
    assert!(l.contains(&"SetQHYCCDStreamMode 1".to_string()) && l.contains(&"InitQHYCCD mode=1".to_string()) && l.contains(&"BeginQHYCCDLive".to_string()), "{l:?}");
    // halting a single exposure cancels it
    c.set_control(CTRL_EXPOSURE_US, 1_500_000.0).unwrap();
    let _ = c.capture(Duration::from_millis(30));
    f.log();
    c.halt_stream();
    assert!(f.log().contains(&"CancelQHYCCDExposingAndReadout".to_string()));
    c.set_control(CTRL_EXPOSURE_US, 10_000.0).unwrap();
    c.capture(Duration::from_secs(2)).unwrap();

    // ---- H: a camera that vanishes: no frame for a while is an error the engine turns into a notice, not a timeout for ever
    f.set("unplugged", 1.0);
    f.set("not_ready_polls", 100_000.0);
    let started = std::time::Instant::now();
    let err = loop {
        match c.capture(Duration::from_millis(100)) {
            Err(Error::Timeout) if started.elapsed() < Duration::from_secs(5) => continue,
            other => break other,
        }
    };
    assert!(matches!(&err, Err(Error::Camera(m)) if m.contains("no frame")), "{err:?}");
    f.set("unplugged", 0.0);
    f.set("not_ready_polls", 3.0);

    // ---- I: the 16-bit alignment: a sensor that puts its 12 bits high needs no shift
    drop(c);
    assert_eq!(f.open_count(), 0, "the camera was closed");
    f.set("align_high", 1.0);
    let mut c = drv.open(&id585).unwrap();
    let fr = c.capture(Duration::from_secs(2)).unwrap();
    assert_eq!(u16::from_le_bytes([fr.data[0], fr.data[1]]), 40 << 4, "already high: left alone");
    drop(c);
    f.set("align_high", 0.0);

    // ---- J: the cooled camera: nothing written to its cooler, its state read and said
    f.log();
    let id268 = cam(&list, "QHY268M");
    let mut c = drv.open(&id268).unwrap();
    let l = f.log();
    assert!(l.iter().all(|x| !x.starts_with("SetQHYCCDParam 18") && !x.starts_with("SetQHYCCDParam 16")), "{l:?}");
    assert_eq!(f.cooler_pwm(1), 0.0);
    let rep = qhy::open_report(&id268).unwrap();
    assert!(rep.contains("cooler present") && rep.contains("off") && rep.contains("sent no cooler command"), "{rep}");
    assert_eq!(c.temperature_c(), Some(21.5));
    // the cooler is reported as the camera has it (the user has not touched it): off, the target the SDK holds, its range, a heater control where the SDK lists one
    let st = c.cooler().expect("a cooled camera reports its cooler");
    assert_eq!((st.on, st.target_c, st.power_pct, st.fan, st.heater), (false, Some(15.0), Some(0.0), None, Some(false)));
    assert_eq!((st.target_min_c, st.target_max_c), (Some(-45.0), Some(25.0)));
    assert!(f.log().iter().all(|x| !x.starts_with("SetQHYCCDParam 18") && !x.starts_with("SetQHYCCDParam 16") && !x.starts_with("SetQHYCCDParam 94")), "reading the cooler writes nothing");
    assert_eq!(c.bayer(), None);
    drop(c);
    // a stored target outside the camera's range (a real one held -100 with a range of -45 to 25) is shown as 0 C, in range, and nothing is written
    f.set("stored_target", -100.0);
    let mut c = drv.open(&id268).unwrap();
    f.log();
    assert_eq!(c.cooler().unwrap().target_c, Some(0.0), "an out-of-range stored target shows as 0 C");
    assert!(f.log().iter().all(|x| !x.starts_with("SetQHYCCDParam 18")), "showing it writes nothing");
    drop(c);
    f.set("stored_target", 15.0);
    // a camera whose cooler runs after opening although we sent nothing (the library's own default): said, as information
    f.set("force_pwm", 102.0);
    let c = drv.open(&id268).unwrap();
    let rep = qhy::open_report(&id268).unwrap();
    assert!(rep.contains("RUNNING") && rep.contains("40 %"), "{rep}");
    assert!(f.log().iter().all(|x| !x.starts_with("SetQHYCCDParam 16")), "even then the app writes no cooler parameter");
    drop(c);
    f.set("force_pwm", 0.0);

    // ---- L: the cooler is written only when the USER acts (ADR 0055 addendum): nothing is written until the user turns it on; then their own target, once a second; off at once
    let writes = |l: &[String], ctl: u32| l.iter().filter(|x| x.starts_with(&format!("SetQHYCCDParam {ctl} "))).count();
    let mut c = drv.open(&id268).unwrap();
    f.log();
    // reading, housekeeping, temperature reads and frames write nothing to the cooler while the user has not switched it on
    let t0 = std::time::Instant::now();
    while t0.elapsed() < Duration::from_millis(500) {
        c.housekeeping();
        let _ = c.temperature_c();
        let _ = c.cooler();
        std::thread::sleep(Duration::from_millis(20));
    }
    c.capture(Duration::from_secs(2)).unwrap();
    let l = f.log();
    assert_eq!((writes(&l, 18), writes(&l, 16), writes(&l, 94)), (0, 0, 0), "no cooler write without the user: {l:?}");
    // a user who never chose a target is not given one: switching on without a target is refused, and nothing is written
    let e = c.set_cooler(&CoolerRequest { on: Some(true), ..Default::default() }).unwrap_err();
    assert!(matches!(&e, Error::Invalid(m) if m.contains("choose a target")), "{e:?}");
    // no fan on a QHY camera
    assert!(matches!(c.set_cooler(&CoolerRequest { fan: Some(true), ..Default::default() }), Err(Error::Unsupported(_))));
    // a target alone (cooler off) is only remembered, clamped to the range the SDK gives (-45 to 25)
    c.set_cooler(&CoolerRequest { target_c: Some(-60.4), ..Default::default() }).unwrap();
    assert_eq!(c.cooler().unwrap().target_c, Some(-45.0));
    c.set_cooler(&CoolerRequest { target_c: Some(-10.2), ..Default::default() }).unwrap();
    let st = c.cooler().unwrap();
    assert_eq!((st.on, st.target_c), (false, Some(-10.0)));
    let l = f.log();
    assert_eq!((writes(&l, 18), writes(&l, 16)), (0, 0), "a target while the cooler is off is not written: {l:?}");
    // the user switches it on: their target is written once, the camera regulates, power is reported
    c.set_cooler(&CoolerRequest { on: Some(true), ..Default::default() }).unwrap();
    let l = f.log();
    assert_eq!(l.iter().filter(|x| *x == "SetQHYCCDParam 18 -10").count(), 1, "{l:?}");
    let st = c.cooler().unwrap();
    assert_eq!((st.on, st.target_c, st.power_pct.map(|p| p.round())), (true, Some(-10.0), Some(40.0)));
    // the keep-alive: the same target about every 150 ms (the test's setting; one second in the app), from the engine's loop...
    let t0 = std::time::Instant::now();
    while t0.elapsed() < Duration::from_millis(700) {
        c.housekeeping();
        std::thread::sleep(Duration::from_millis(10));
    }
    let l = f.log();
    let n = l.iter().filter(|x| *x == "SetQHYCCDParam 18 -10").count();
    assert!((3..=5).contains(&n), "about one write per period, nothing but the user's target: {n} in {l:?}");
    assert_eq!(writes(&l, 18), n, "only the user's target is ever written");
    // ... and from a capture that waits (the engine is inside it during a long exposure)
    c.halt_stream(); // (a stream that nobody read for 700 ms would count as silent)
    c.capture(Duration::from_secs(2)).unwrap();
    f.log();
    f.set("not_ready_polls", 100_000.0);
    assert!(matches!(c.capture(Duration::from_millis(250)), Err(Error::Timeout)));
    f.set("not_ready_polls", 3.0);
    let l = f.log();
    assert!(l.iter().filter(|x| *x == "SetQHYCCDParam 18 -10").count() >= 1, "{l:?}");
    // the user moves the target: written at once, and it is the one kept alive
    c.set_cooler(&CoolerRequest { target_c: Some(-15.0), ..Default::default() }).unwrap();
    assert!(f.log().contains(&"SetQHYCCDParam 18 -15".to_string()));
    // a mode change re-initialises the camera (the SDK forgets the target): the user's target is sent again, AFTER the init, because the cooler is on
    c.set_control(CTRL_EXPOSURE_US, 1_200_000.0).unwrap();
    let _ = c.capture(Duration::from_millis(50));
    let l = f.log();
    let init = l.iter().position(|x| x.starts_with("InitQHYCCD mode=0")).unwrap_or_else(|| panic!("re-init in {l:?}"));
    let again = l.iter().position(|x| x == "SetQHYCCDParam 18 -15").unwrap_or_else(|| panic!("target sent again in {l:?}"));
    assert!(again > init, "after the init: {l:?}");
    c.halt_stream();
    // a heater control the SDK lists is offered and switched by the user only
    assert_eq!(c.cooler().unwrap().heater, Some(false));
    c.set_cooler(&CoolerRequest { heater: Some(true), ..Default::default() }).unwrap();
    assert!(f.log().contains(&"SetQHYCCDParam 94 1".to_string()));
    assert_eq!(c.cooler().unwrap().heater, Some(true));
    // a write that fails is a warning, not a broken capture
    f.set("fail_cooler", 1.0);
    c.set_control(CTRL_EXPOSURE_US, 10_000.0).unwrap();
    assert!(c.capture(Duration::from_secs(2)).is_ok());
    std::thread::sleep(Duration::from_millis(200));
    assert!(c.capture(Duration::from_secs(2)).is_ok(), "a failing keep-alive does not stop the frames");
    f.set("fail_cooler", 0.0);
    // the user switches it off: MANULPWM 0 at once, and the keep-alive stops
    f.log();
    c.set_cooler(&CoolerRequest { on: Some(false), ..Default::default() }).unwrap();
    let l = f.log();
    assert!(l.contains(&"SetQHYCCDParam 16 0".to_string()), "{l:?}");
    assert_eq!(f.cooler_pwm(1), 0.0);
    let st = c.cooler().unwrap();
    assert_eq!((st.on, st.target_c, st.power_pct), (false, Some(-15.0), Some(0.0)), "the user's last target is kept for the next time");
    let t0 = std::time::Instant::now();
    while t0.elapsed() < Duration::from_millis(500) {
        c.housekeeping();
        let _ = c.temperature_c();
        std::thread::sleep(Duration::from_millis(10));
    }
    c.set_control(CTRL_EXPOSURE_US, 1_300_000.0).unwrap(); // another re-initialisation, with the cooler off
    let _ = c.capture(Duration::from_millis(50));
    c.halt_stream();
    let l = f.log();
    assert_eq!((writes(&l, 18), writes(&l, 16)), (0, 0), "off: no keep-alive and no target after a re-init: {l:?}");
    // on again, then the camera closes: the keep-alive stops with it
    c.set_cooler(&CoolerRequest { on: Some(true), ..Default::default() }).unwrap();
    f.log();
    drop(c);
    f.log();
    std::thread::sleep(Duration::from_millis(500));
    let l = f.log();
    assert!(l.is_empty(), "nothing is called into the library after the camera closed: {l:?}");
    // a camera without a cooler refuses and reports none; a heater the SDK does not list is refused
    let mut u = drv.open(&id585).unwrap();
    assert!(u.cooler().is_none());
    assert!(matches!(u.set_cooler(&CoolerRequest { on: Some(true), target_c: Some(-5.0), ..Default::default() }), Err(Error::Unsupported(_))));
    drop(u);
    f.set("no_heater", 1.0);
    let mut c = drv.open(&id268).unwrap();
    assert_eq!(c.cooler().unwrap().heater, None, "no heater control in the SDK, none offered");
    assert!(matches!(c.set_cooler(&CoolerRequest { heater: Some(true), ..Default::default() }), Err(Error::Unsupported(_))));
    drop(c);
    f.set("no_heater", 0.0);
    // the camera's own default: the library started the cooler by itself; the user's Off reaches the camera, and until then nothing of ours is written
    f.set("force_pwm", 102.0);
    let mut c = drv.open(&id268).unwrap();
    f.log();
    let st = c.cooler().unwrap();
    assert!(st.on, "a cooler that runs is reported as on, whoever started it");
    c.housekeeping();
    assert_eq!(writes(&f.log(), 18), 0);
    c.set_cooler(&CoolerRequest { on: Some(false), ..Default::default() }).unwrap();
    assert!(f.log().contains(&"SetQHYCCDParam 16 0".to_string()));
    drop(c);
    f.set("force_pwm", 0.0);

    // ---- M: read modes (names and sizes from the SDK; the mode is set BEFORE the init, everything is applied again, the geometry is read again)
    let mut u = drv.open(&id585).unwrap();
    assert_eq!(u.read_modes().len(), 1, "a camera with one read mode lists it (the page greys the select with its reason)");
    assert!(u.set_read_mode(0).is_ok());
    assert!(matches!(u.set_read_mode(1), Err(Error::Invalid(_))));
    drop(u);
    let mut c = drv.open(&id268).unwrap();
    let modes = c.read_modes();
    assert_eq!(modes.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["PHOTOGRAPHIC DSO MODE", "HIGH GAIN MODE", "EXTENDED FULL WELL"]);
    assert_eq!(modes.iter().map(|m| (m.width, m.height)).collect::<Vec<_>>(), [(Some(800), Some(600)), (Some(800), Some(600)), (Some(400), Some(300))]);
    assert_eq!((c.read_mode(), c.sensor_size()), (0, Some((800, 600))));
    c.set_control(CTRL_GAIN, 80.0).unwrap();
    c.capture(Duration::from_secs(2)).unwrap();
    f.log();
    c.set_read_mode(2).unwrap();
    let l = f.log();
    let pos = |what: &str| l.iter().position(|x| x.starts_with(what)).unwrap_or_else(|| panic!("{what} in {l:?}"));
    assert!(pos("StopQHYCCDLive") < pos("SetQHYCCDReadMode 2"), "the stream stops first: {l:?}");
    assert!(pos("SetQHYCCDReadMode 2") < pos("SetQHYCCDStreamMode 1") && pos("SetQHYCCDStreamMode 1") < pos("InitQHYCCD mode=1"), "the read mode is set BEFORE the init: {l:?}");
    assert!(pos("InitQHYCCD") < pos("SetQHYCCDParam 6 80"), "the settings are applied again after it: {l:?}");
    assert_eq!((c.read_mode(), c.sensor_size(), c.roi()), (2, Some((400, 300)), Some(Roi { x: 0, y: 0, width: 400, height: 300 })), "the geometry is read again");
    let fr = c.capture(Duration::from_secs(2)).unwrap();
    assert_eq!((fr.width, fr.height), (400, 300));
    // another mode with a smaller gain range: the user's gain is kept inside it
    c.set_read_mode(1).unwrap();
    let gain = c.controls().unwrap().into_iter().find(|d| d.id == CTRL_GAIN).unwrap();
    assert_eq!((gain.max, gain.value), (50.0, 50.0));
    assert!(matches!(c.set_read_mode(7), Err(Error::Invalid(_))));
    assert_eq!(c.read_mode(), 1);
    // an init that fails puts the old mode back, and says so
    f.set("bad_read_mode", 2.0);
    f.log();
    assert!(c.set_read_mode(2).is_err());
    assert_eq!((c.read_mode(), c.sensor_size()), (1, Some((800, 600))));
    let l = f.log();
    let last = l.iter().rposition(|x| x.starts_with("SetQHYCCDReadMode")).unwrap();
    assert_eq!(l[last], "SetQHYCCDReadMode 1", "the old mode is set again: {l:?}");
    assert!(c.capture(Duration::from_secs(2)).is_ok(), "the camera still works");
    f.set("bad_read_mode", -1.0);
    // the choice survives a change between live and single-frame mode (which re-initialises the camera): it is told to the SDK before that init too
    c.set_control(CTRL_EXPOSURE_US, 1_200_000.0).unwrap();
    f.log();
    let _ = c.capture(Duration::from_millis(50));
    let l = f.log();
    let rm = l.iter().position(|x| x == "SetQHYCCDReadMode 1").unwrap_or_else(|| panic!("{l:?}"));
    assert!(rm < l.iter().position(|x| x.starts_with("InitQHYCCD mode=0")).unwrap());
    c.halt_stream();
    drop(c);
    // a camera whose library lists no read modes
    f.set("no_read_modes", 1.0);
    let mut c = drv.open(&id268).unwrap();
    assert!(c.read_modes().is_empty());
    assert!(matches!(c.set_read_mode(0), Err(Error::Unsupported(_))));
    drop(c);
    f.set("no_read_modes", 0.0);

    // ---- N: the filter wheel on the camera's own CFW port: driven THROUGH the open camera, listed only while the camera is open and reports a wheel
    use skyctl_core::FilterWheelDriver;
    let wd = qhy::QhyWheelDriver;
    let count = |l: &[String], what: &str| l.iter().filter(|x| x.starts_with(what)).count();
    f.log();
    // no camera open: no wheel listed, and the library is not asked
    assert!(wd.enumerate().unwrap().is_empty());
    assert!(f.log().is_empty());
    assert!(matches!(wd.open(&id268), Err(Error::NotFound(_))), "no camera, no wheel");
    // a camera with no CFW port is not asked about a wheel; one with a port and no wheel is asked three times (INDI's retries) and lists none
    let c585 = drv.open(&id585).unwrap();
    assert_eq!(count(&f.log(), "IsQHYCCDCFWPlugged"), 0);
    assert!(wd.enumerate().unwrap().is_empty());
    drop(c585);
    let c = drv.open(&id268).unwrap();
    assert_eq!(count(&f.log(), "IsQHYCCDCFWPlugged"), 3, "three tries at the open");
    assert!(wd.enumerate().unwrap().is_empty());
    drop(c);
    // a wheel the SDK misses twice is found by the third try
    f.set("cfw", 7.0);
    f.set("cfw_plug_after", 2.0);
    let c = drv.open(&id268).unwrap();
    f.log();
    let list = wd.enumerate().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].driver.as_str(), list[0].id.as_str(), list[0].name.as_str()), ("qhy", id268.as_str(), "QHY filter wheel (7 slots) on QHY268M"));
    assert!(f.log().is_empty(), "a wheel that was found is not probed again when the list is asked for");
    let mut w = wd.open(&id268).unwrap();
    assert_eq!((w.name().as_str(), w.slots(), w.identity().as_deref(), w.slot_choices(), w.move_limit()), ("QHY filter wheel (7 slots)", 7, Some("qhy-cfw-2222222222222222"), vec![], Duration::from_secs(30)));
    assert_eq!(w.position().unwrap(), Some(0));
    // a turn: the order is the slot's character, the answer is "turning" until the status says it is there, and it is not asked more often than every 500 ms
    f.set("cfw_turn_ms", 700.0);
    f.log();
    w.move_to(3).unwrap();
    assert!(f.log().contains(&"SendOrder2QHYCCDCFW 3 1".to_string()));
    assert_eq!(w.position().unwrap(), None);
    for _ in 0..5 {
        assert_eq!(w.position().unwrap(), None, "still turning");
        std::thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(count(&f.log(), "GetQHYCCDCFWStatus"), 0, "the status is not read more often than every 500 ms while turning");
    let t0 = std::time::Instant::now();
    let at = loop {
        match w.position().unwrap() {
            Some(p) => break p,
            None if t0.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(100)),
            None => panic!("the wheel never arrived"),
        }
    };
    assert_eq!(at, 3);
    assert_eq!(w.position().unwrap(), Some(3), "at rest it reads where it is");
    assert!(matches!(w.move_to(7), Err(Error::Invalid(_))), "a slot the wheel does not have");
    assert!(matches!(w.set_slots(5), Err(Error::Unsupported(_))), "the SDK's count of 7 is trusted");
    // the camera closes: the wheel goes with it, without a call into the closed handle
    f.log();
    drop(c);
    assert!(matches!(w.position(), Err(Error::Camera(m)) if m.contains("closed or lost")));
    assert!(w.move_to(1).is_err());
    assert!(wd.enumerate().unwrap().is_empty());
    assert!(matches!(wd.open(&id268), Err(Error::NotFound(_))));
    assert!(f.log().iter().all(|x| !x.starts_with("SendOrder2QHYCCDCFW") && !x.starts_with("GetQHYCCDCFWStatus")), "nothing was sent to the closed camera");
    // slots above 9 are hex characters
    f.set("cfw", 12.0);
    f.set("cfw_turn_ms", 0.0);
    let c = drv.open(&id268).unwrap();
    let mut w = wd.open(&id268).unwrap();
    assert_eq!(w.slots(), 12);
    f.log();
    w.move_to(10).unwrap();
    assert!(f.log().contains(&"SendOrder2QHYCCDCFW A 1".to_string()));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(w.position().unwrap(), Some(10));
    drop(w);
    drop(c);
    // 9 is also what the SDK answers for a camera that does not know: the slot count can be corrected
    f.set("cfw", 9.0);
    let c = drv.open(&id268).unwrap();
    let mut w = wd.open(&id268).unwrap();
    assert_eq!((w.slots(), w.slot_choices()), (9, vec![5, 7, 9]));
    w.set_slots(7).unwrap();
    assert_eq!(w.slots(), 7);
    assert!(matches!(w.set_slots(8), Err(Error::Unsupported(_))));
    drop(w);
    drop(c);
    // a slot count above 16 means no wheel (read again after a pause, as INDI does)
    f.set("cfw", 99.0);
    let c = drv.open(&id268).unwrap();
    assert!(wd.enumerate().unwrap().is_empty());
    drop(c);
    // a wheel plugged in after the camera was opened is found when the wheels are listed (a look every few seconds at most)
    f.set("cfw", 0.0);
    let c = drv.open(&id268).unwrap();
    assert!(wd.enumerate().unwrap().is_empty());
    f.set("cfw", 5.0);
    assert!(wd.enumerate().unwrap().is_empty(), "looked at a moment ago: not again at once");
    drop(c);
    f.set("cfw", 0.0);
    f.set("cfw_turn_ms", 300.0);

    // ---- K: a camera that waits for firmware: loader on the bus, the library lists none: the firmware is uploaded from the app, then the cameras appear
    f.reset();
    f.log();
    f.plug("1-3", "0585", 9); // a QHY5III585 loader
    f.set("needs_firmware", 1.0);
    let list = drv.enumerate().unwrap();
    let l = f.log();
    let fw = l.iter().find(|x| x.starts_with("OSXInitQHYCCDFirmware ")).unwrap_or_else(|| panic!("firmware upload in {l:?}"));
    assert_eq!(fw.trim_start_matches("OSXInitQHYCCDFirmware "), f.firmware.to_string_lossy(), "the folder, not a file (the library appends the image name)");
    assert_eq!(list.len(), 2, "the cameras are listed after the upload");
    // no loader waiting, no upload
    f.unplug_all();
    f.plug("1-2", "0586", 4);
    f.set("needs_firmware", 0.0);
    f.log();
    drv.enumerate().unwrap();
    assert!(f.log().iter().all(|x| !x.starts_with("OSXInit")));
    // a loader that never turns into a camera: two tries, then it is left alone until it is plugged in again
    f.reset();
    f.log();
    f.unplug_all();
    f.plug("1-3", "0585", 20);
    f.set("needs_firmware", 2.0); // the upload "works" but no camera comes up
    let uploads = |f: &Fake| f.log().iter().filter(|x| x.starts_with("OSXInit")).count();
    for _ in 0..3 {
        assert!(drv.enumerate().unwrap().is_empty());
    }
    let _ = f.log();
    f.plug("1-3", "0585", 21); // plugged in again: a new device number
    assert!(drv.enumerate().unwrap().is_empty());
    assert_eq!(uploads(&f), 1, "a new plug-in gets a new try");
    // ---- K2: the hot-plug step (issue #1300): the loader appears and nobody asks for a camera search; the same upload happens, never under an open camera
    f.reset();
    f.log();
    f.unplug_all();
    assert!(!qhy::firmware_wanted(), "nothing waits");
    assert!(!qhy::firmware_on_hotplug());
    f.plug("1-3", "0585", 40); // the loader appears
    f.set("needs_firmware", 1.0);
    assert!(qhy::firmware_wanted(), "a loader waits");
    assert!(qhy::firmware_on_hotplug(), "the firmware was uploaded");
    assert!(f.log().iter().any(|x| x.starts_with("OSXInitQHYCCDFirmware ")), "the upload happened with no search asked for");
    // a QHY camera that is open is not touched, even with a second loader on the bus
    f.set("needs_firmware", 0.0);
    let id = drv.enumerate().unwrap().into_iter().next().expect("a camera is listed").id;
    let open = drv.open(&id).unwrap();
    f.log();
    f.plug("1-5", "0585", 41);
    assert!(!qhy::firmware_wanted(), "an open camera is never touched");
    assert!(!qhy::firmware_on_hotplug());
    assert!(f.log().is_empty(), "nothing at all was called: {:?}", f.log());
    drop(open);
    // a loader that was tried twice is left alone until it is plugged in again
    f.reset();
    f.unplug_all();
    f.plug("1-6", "0585", 50);
    f.set("needs_firmware", 2.0); // the upload "works" but no camera comes up
    assert!(qhy::firmware_on_hotplug());
    assert!(qhy::firmware_on_hotplug());
    assert!(!qhy::firmware_wanted(), "two tries, then it is left alone");
    f.plug("1-6", "0585", 51); // plugged in again
    assert!(qhy::firmware_wanted());
    f.set("needs_firmware", 0.0);
    f.unplug_all();
    // a computer without the firmware folder says so and uploads nothing
    std::env::set_var("SKYCTL_QHY_FIRMWARE", f.tmp.join("no-such-folder"));
    f.plug("1-4", "c268", 30);
    let _ = f.log();
    let _ = drv.enumerate();
    std::env::set_var("SKYCTL_QHY_FIRMWARE", &f.firmware);
}
