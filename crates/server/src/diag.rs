//! `skyctl-server --diag-cameras`: a camera self-test that runs in its own process, so a driver that crashes takes down only the test.
//!
//! It prints one line per step, *before* the step starts and again when it ends, flushing every line: if the process dies in a vendor
//! library the last line says where. `skyctl-diag` runs it (with the app stopped, because a camera can be open in one process only)
//! and puts the output in the bundle people send us. Nothing here changes a camera setting that outlives the process, and the cooler is
//! only read.

use skyctl_core::camera::{CTRL_EXPOSURE_US, CTRL_GAIN};
use skyctl_core::sim::SimSky;
use std::io::Write;
use std::time::{Duration, Instant};

fn say(line: String) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

/// `--diag-libraries` (Windows and macOS): one line for each maker's library, `library <dll>: loaded ...` or `library <dll>: NOT LOADED: <why>`.
#[cfg(any(windows, target_os = "macos"))]
pub fn libraries() {
    // the file's name on this system: `X.dll` on Windows, `libX.dylib` on a Mac
    let name = |dll: &str, mac: &str| if cfg!(windows) { dll.to_string() } else { mac.to_string() };
    let line = |dll: String, error: Option<String>| match error {
        None => say(format!("library {dll}: loaded")),
        Some(e) => say(format!("library {dll}: NOT LOADED: {e}")),
    };
    #[cfg(feature = "asi")]
    line(name("ASICamera2.dll", "libASICamera2.dylib"), skyctl_camera::asi::sdk_error());
    #[cfg(feature = "playerone")]
    line(name("PlayerOneCamera.dll", "libPlayerOneCamera.dylib"), skyctl_camera::playerone::sdk_error());
    #[cfg(feature = "toupcam")]
    line(name("toupcam.dll", "libtoupcam.dylib"), skyctl_camera::toupcam::sdk_error());
    #[cfg(feature = "qhy")]
    line(name("qhyccd.dll", "libqhyccd.dylib"), skyctl_camera::qhy::sdk_error());
    #[cfg(feature = "svbony")]
    line(name("SVBCameraSDK.dll", "libSVBCameraSDK.dylib"), skyctl_camera::svbony::sdk_error());
    #[cfg(feature = "efw")]
    line(name("EFW_filter.dll", "libEFWFilter.dylib"), skyctl_filterwheel::efw::sdk_error());
    #[cfg(feature = "playerone-wheel")]
    line(name("PlayerOnePW.dll", "libPlayerOnePW.dylib"), skyctl_filterwheel::playerone::sdk_error());
    #[cfg(feature = "eaf")]
    line(name("EAF_focuser.dll", "libEAFFocuser.dylib"), skyctl_focuser::eaf::sdk_error());
    #[cfg(feature = "caa")]
    line(name("CAA_SRC.dll", "libCAA.dylib"), skyctl_rotator::caa::sdk_error());
    // what Windows sees on the USB bus, and whether it has a driver for it (never a serial number)
    #[cfg(windows)]
    for dev in crate::platform::devices::usb_devices() {
        say(format!("usb device {:04x}:{:04x} \"{}\"{}", dev.vendor, dev.product_id, dev.product, if dev.no_driver { " NO DRIVER" } else { "" }));
    }
}

/// The USB devices present: from `sys` on Linux, from Windows itself there.
fn bus_devices(sys: &std::path::Path) -> Vec<crate::sdkcheck::UsbDevice> {
    #[cfg(windows)]
    {
        let _ = sys;
        crate::platform::devices::usb_devices()
    }
    #[cfg(not(windows))]
    crate::sdkcheck::usb_devices(sys)
}

/// Runs the test and returns the process exit code: 0 when every camera that was found could be opened and gave frames.
pub fn run() -> i32 {
    say(format!("diag-cameras version={} os={} arch={}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    let mut problems = 0;
    let mut found = 0;
    for driver in skyctl_camera::drivers(SimSky::new()) {
        let name = driver.name();
        if name == "simulator" {
            continue;
        }
        say(format!("driver {name}: listing cameras ..."));
        let t = Instant::now();
        let list = match driver.enumerate() {
            Ok(l) => l,
            Err(e) => {
                say(format!("driver {name}: LISTING FAILED: {e}"));
                problems += 1;
                continue;
            }
        };
        say(format!("driver {name}: {} camera(s) listed in {} ms", list.len(), t.elapsed().as_millis()));
        #[cfg(feature = "asi")]
        if name == "asi" {
            let st = skyctl_camera::asi::sdk_status();
            match (&st.error, &st.path) {
                (Some(e), _) => say(format!("driver asi: ZWO SDK NOT LOADED: {e}")),
                (None, p) => say(format!(
                    "driver asi: ZWO SDK {} loaded from {}{}",
                    st.version.as_deref().unwrap_or("(version unknown)"),
                    p.as_deref().unwrap_or("?"),
                    skyctl_core::vendorlib::origin_note(p.as_deref().unwrap_or(""))
                )),
            }
            if st.error.is_some() && list.is_empty() && skyctl_camera::asi::zwo_usb_present() {
                say("driver asi: PROBLEM: a ZWO device is plugged in but the ZWO SDK could not be loaded, so no ZWO camera can be listed (the line above says why and what to do)".to_string());
                problems += 1;
            }
            if st.error.is_none() && list.is_empty() && skyctl_camera::asi::zwo_usb_present() {
                say(format!(
                    "driver asi: a ZWO device is on the USB bus but SDK {} lists 0 cameras: the SDK may be too old for this model (newer cameras are unknown to an old SDK); if this is not the copy bundled with SkyCtl, remove it or unset SKYCTL_ASI_LIB",
                    st.version.as_deref().unwrap_or("(version unknown)")
                ));
                problems += 1;
            }
        }
        #[cfg(feature = "toupcam")]
        if name == "toupcam" {
            let st = skyctl_camera::toupcam::sdk_status();
            match (&st.error, &st.path) {
                (Some(e), _) => say(format!("driver toupcam: ToupTek SDK NOT LOADED: {e}")),
                (None, p) => say(format!(
                    "driver toupcam: ToupTek SDK {} loaded from {}{}",
                    st.version.as_deref().unwrap_or("(version unknown)"),
                    p.as_deref().unwrap_or("?"),
                    skyctl_core::vendorlib::origin_note(p.as_deref().unwrap_or(""))
                )),
            }
            let on_bus = bus_devices(std::path::Path::new("/sys/bus/usb/devices")).iter().any(|d| d.vendor == crate::sdkcheck::TOUPTEK);
            if st.error.is_some() && on_bus {
                say("driver toupcam: PROBLEM: a ToupTek device (USB vendor 0547) is plugged in but libtoupcam could not be loaded, so no ToupTek camera or filter wheel can be listed (the line above says why and what to do)".to_string());
                problems += 1;
            }
        }
        #[cfg(feature = "qhy")]
        if name == "qhy" {
            // loading the library starts nothing: the SDK is only initialised when a QHY device is on the bus (the listing above)
            let st = skyctl_camera::qhy::sdk_status();
            match (&st.error, &st.path) {
                (Some(e), _) => say(format!("driver qhy: QHY SDK NOT LOADED: {e}")),
                (None, p) => say(format!(
                    "driver qhy: QHY SDK {} ({}) loaded from {}{}",
                    st.version.as_deref().unwrap_or("(version unknown)"),
                    st.build.as_deref().unwrap_or("build unknown"),
                    p.as_deref().unwrap_or("?"),
                    skyctl_core::vendorlib::origin_note(p.as_deref().unwrap_or(""))
                )),
            }
            let on_bus = bus_devices(&skyctl_camera::qhy::usb_sysfs()).iter().any(|d| d.vendor == crate::sdkcheck::QHY);
            say(format!("driver qhy: a QHY device (USB vendor 1618) is {} on the USB bus; the SDK is started only when one is", if on_bus { "ON" } else { "not" }));
            if st.error.is_some() && on_bus {
                say("driver qhy: PROBLEM: a QHY device (USB vendor 1618) is plugged in but libqhyccd could not be loaded, so no QHY camera can be listed (the line above says why and what to do)".to_string());
                problems += 1;
            }
            if on_bus && list.is_empty() && st.error.is_none() {
                say("driver qhy: a QHY device is on the USB bus but the SDK lists 0 cameras: a camera that waits for its firmware is loaded by the app (see the log line 'QHY: uploading firmware'); if that did not happen, see the manual (Hardware, QHY)".to_string());
                problems += 1;
            }
        }
        #[cfg(feature = "svbony")]
        if name == "svbony" {
            let st = skyctl_camera::svbony::sdk_status();
            match (&st.error, &st.path) {
                (Some(e), _) => say(format!("driver svbony: SVBONY SDK NOT LOADED: {e}")),
                (None, p) => say(format!(
                    "driver svbony: SVBONY SDK {} loaded from {}{}",
                    st.version.as_deref().unwrap_or("(version unknown)"),
                    p.as_deref().unwrap_or("?"),
                    skyctl_core::vendorlib::origin_note(p.as_deref().unwrap_or(""))
                )),
            }
            let on_bus = if cfg!(windows) { bus_devices(std::path::Path::new("")).iter().any(|d| d.vendor == crate::sdkcheck::SVBONY) } else { skyctl_camera::svbony::svbony_usb_present() };
            if st.error.is_some() && on_bus {
                say("driver svbony: PROBLEM: an SVBONY device (USB vendor f266) is plugged in but libSVBCameraSDK could not be loaded, so no SVBONY camera can be listed (the line above says why and what to do)".to_string());
                problems += 1;
            }
            if on_bus && list.is_empty() && st.error.is_none() {
                say("driver svbony: an SVBONY device is on the USB bus but the SDK lists 0 cameras: the SDK may not know this model".to_string());
                problems += 1;
            }
        }
        for info in list {
            found += 1;
            say(format!("camera {name}/{}: \"{}\": opening ...", info.id, info.name));
            let t = Instant::now();
            let mut cam = match driver.open(&info.id) {
                Ok(c) => c,
                Err(e) => {
                    say(format!("camera {name}/{}: OPEN FAILED: {e}", info.id));
                    problems += 1;
                    continue;
                }
            };
            say(format!("camera {name}/{}: opened in {} ms", info.id, t.elapsed().as_millis()));
            #[cfg(feature = "qhy")]
            if name == "qhy" {
                // what the cooler (if there is one) did on its own when the camera opened: read, never written
                say(format!("camera {name}/{}: {}", info.id, skyctl_camera::qhy::open_report(&info.id).unwrap_or_else(|| "no cooler report".into())));
            }
            if let Some((w, h)) = cam.sensor_size() {
                say(format!("camera {name}/{}: sensor {w} x {h}, pixel {:?} um, bayer {:?}, binning modes {:?}", info.id, cam.pixel_size_um(), cam.bayer(), cam.binning_modes()));
            }
            match cam.controls() {
                Ok(cs) => {
                    for c in &cs {
                        say(format!("camera {name}/{}: control {} = {} (range {} to {}, step {})", info.id, c.id, c.value, c.min, c.max, c.step));
                    }
                }
                Err(e) => {
                    say(format!("camera {name}/{}: CONTROLS FAILED: {e}", info.id));
                    problems += 1;
                }
            }
            say(format!("camera {name}/{}: temperature {:?} C, cooler {:?}", info.id, cam.temperature_c(), cam.cooler()));
            // a short exposure at the lowest gain: harmless on any target, enough to prove the pipe works
            for (id, v) in [(CTRL_EXPOSURE_US, 20_000.0), (CTRL_GAIN, 0.0)] {
                if let Err(e) = cam.set_control(id, v) {
                    say(format!("camera {name}/{}: could not set {id}: {e}", info.id));
                }
            }
            let mut got = 0;
            let started = Instant::now();
            for n in 1..=10 {
                say(format!("camera {name}/{}: frame {n} ...", info.id));
                match cam.capture(Duration::from_secs(5)) {
                    Ok(f) => {
                        got += 1;
                        say(format!("camera {name}/{}: frame {n} ok {} x {} {:?}, {} bytes", info.id, f.width, f.height, f.format, f.data.len()));
                    }
                    Err(e) => {
                        say(format!("camera {name}/{}: FRAME {n} FAILED: {e}", info.id));
                        problems += 1;
                        break;
                    }
                }
            }
            let secs = started.elapsed().as_secs_f64().max(0.001);
            say(format!("camera {name}/{}: {got} of 10 frames in {:.1} s ({:.1} fps)", info.id, secs, got as f64 / secs));
            say(format!("camera {name}/{}: closing ...", info.id));
            drop(cam);
            say(format!("camera {name}/{}: closed", info.id));
        }
    }
    say(format!("diag-cameras done: {found} camera(s), {problems} problem(s)"));
    i32::from(problems > 0)
}
