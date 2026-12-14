//! The QHY driver against a FAKE `libqhyccd` (a cdylib built here from `tests/fake_qhy/lib.rs`), loaded by the driver's own loader (`RUSTFLARE_QHY_LIB`), so the
//! real `dlopen`, the hand-written signatures and the call order are exercised. No QHY camera was involved: this checks the code against our reading of the SDK
//! header and INDI, not against QHY's library (ADR 0055).
#![cfg(feature = "qhy")]

use libloading::Library;
use rustflare_camera::qhy::{self, QhyDriver};
use rustflare_core::camera::*;
use rustflare_core::{BayerPattern, Error, PixelFormat};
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
    fn ini_seen(&self) -> c_int {
        unsafe { self.lib.get::<extern "C" fn() -> c_int>(b"fakeqhy_ini_seen\0") }.unwrap()()
    }
    fn init_cwd(&self) -> String {
        let mut buf = vec![0 as c_char; 4096];
        let f = unsafe { self.lib.get::<unsafe extern "C" fn(*mut c_char, usize) -> usize>(b"fakeqhy_init_cwd\0") }.unwrap();
        let n = unsafe { f(buf.as_mut_ptr(), buf.len()) };
        buf[..n].iter().map(|c| *c as u8 as char).collect()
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
    std::env::set_var("RUSTFLARE_QHY_LIB", &so);
    std::env::set_var("RUSTFLARE_USB_SYSFS", &sysfs);
    std::env::set_var("RUSTFLARE_QHY_FIRMWARE", &firmware);
    std::env::set_var("RUSTFLARE_QHY_FIRMWARE_WAIT_MS", "700");
    std::env::set_var("RUSTFLARE_QHY_SILENCE_MS", "300");
    let f = Fake { lib: unsafe { Library::new(&so) }.expect("the fake loads"), sysfs: sysfs.clone(), firmware, tmp: tmp.clone() };
    let cwd = std::env::current_dir().unwrap();
    let drv = QhyDriver;

    // ---- A: no QHY device on the bus: the library is never loaded, let alone initialised
    assert!(drv.enumerate().unwrap().is_empty());
    assert!(qhy::sdk_status_if_loaded().is_none(), "the library stays unloaded on a computer without a QHY device");
    assert!(f.log().is_empty(), "nothing was called");

    // ---- B: a QHY camera (running, not a loader) is on the bus: the library loads, starts in a thread whose directory holds OUR qhyccd.ini
    f.plug("1-2", "0586", 4);
    let list = drv.enumerate().unwrap();
    assert_eq!(list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["QHY5III585C", "QHY268M"]);
    assert!(list.iter().all(|c| c.driver == "qhy"));
    assert_eq!(f.ini_seen(), 1, "InitQHYCCDResource found qhyccd.ini with disable_auto_cooler=true in its working directory");
    let at_init = f.init_cwd();
    assert!(at_init.contains("rustflare-qhy-"), "the library started in our ini folder: {at_init}");
    assert!(!Path::new(&at_init).exists(), "the folder was removed again");
    assert_eq!(std::env::current_dir().unwrap(), cwd, "this thread's directory is where it was");
    let st = qhy::sdk_status();
    assert_eq!((st.version.as_deref(), st.build.as_deref(), st.error.as_deref()), (Some("26.07.28"), Some("26.7.28.99"), None));
    assert!(st.path.as_deref().unwrap().contains("libfakeqhy"));
    let l = f.log();
    assert_eq!(names(&l)[0], "InitQHYCCDResource", "the resource first, then the scan: {l:?}");
    assert!(l.contains(&"ScanQHYCCD".to_string()));
    // the same library from a thread of its own: the directory of the others is never touched (the scan runs again, harmlessly)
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

    // ---- J: the cooled camera: opened with the cooler off, nothing written to it, and said so
    f.log();
    let id268 = cam(&list, "QHY268M");
    let mut c = drv.open(&id268).unwrap();
    let l = f.log();
    assert!(l.contains(&"InitQHYCCD mode=1 cooler->pwm 0".to_string()), "the SDK saw disable_auto_cooler=true: {l:?}");
    assert!(l.iter().all(|x| !x.starts_with("SetQHYCCDParam 18") && !x.starts_with("SetQHYCCDParam 16")), "{l:?}");
    assert_eq!(f.cooler_pwm(1), 0.0);
    let rep = qhy::open_report(&id268).unwrap();
    assert!(rep.contains("cooler present") && rep.contains("off") && rep.contains("sent no cooler command"), "{rep}");
    assert_eq!(c.temperature_c(), Some(21.5));
    assert!(c.cooler().is_none(), "stage A reads the temperature only: the cooler is not offered");
    assert_eq!(c.bayer(), None);
    drop(c);
    // a camera whose cooler runs after opening although we sent nothing (the SDK started it): said loudly
    f.set("force_pwm", 102.0);
    let c = drv.open(&id268).unwrap();
    let rep = qhy::open_report(&id268).unwrap();
    assert!(rep.contains("RUNNING") && rep.contains("40 %"), "{rep}");
    assert!(f.log().iter().all(|x| !x.starts_with("SetQHYCCDParam 16")), "even then the app writes no cooler parameter");
    drop(c);
    f.set("force_pwm", 0.0);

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
    // a computer without the firmware folder says so and uploads nothing
    std::env::set_var("RUSTFLARE_QHY_FIRMWARE", f.tmp.join("no-such-folder"));
    f.plug("1-4", "c268", 30);
    let _ = f.log();
    let _ = drv.enumerate();
    std::env::set_var("RUSTFLARE_QHY_FIRMWARE", &f.firmware);
}
