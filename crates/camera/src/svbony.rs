//! SVBONY cameras through the vendor SDK (`libSVBCameraSDK`), loaded at run time (ADR 0014).
//!
//! The library is opened with `dlopen` (via `libloading`), never linked: the driver builds without the SDK, and a missing library gives a friendly
//! error. The declarations below are our own, for the entry points we call. **Never run on a real SVBONY camera**: built from the SDK's header and
//! from reading how INDI's driver behaves, and tested against a fake library (`tests/svbony_fake_library.rs`).
//!
//! What the SDK needs, and what the driver does about it (`docs/project/svbony-cameras-proposal-2026-12-24.md`, section 4):
//! - The SDK keeps settings by itself: at open the defaults are restored and auto-save is switched off.
//! - A gain may not take until an exposure has been set: the exposure is written once at open.
//! - The fan of a cooled camera stops when the camera mode changes, so the mode is chosen at open and never changed. A cooled camera that can be
//!   triggered stays in soft-trigger mode (one trigger per frame, long exposures included); every other camera streams video.
//! - A frame may be held back over a stop and start: after a restart the first frame is not delivered (video) or whatever is waiting is drained
//!   before the next trigger (soft trigger), and a silence of the exposure plus 7 s restarts the capture once before it is an error.
//!
//! The library for x86-64 calls libusb without naming it as a dependency, so libusb is loaded (globally) first.

use libloading::Library;
use skyctl_core::camera::*;
use skyctl_core::{BayerPattern, Error, Frame, PixelFormat, Result};
use std::ffi::{c_char, c_float, c_int, c_long, c_uchar};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const DRIVER: &str = "svbony";
/// On Windows the loader cannot tell a missing file from a missing dependency (both are "module not found"), so one message names all the causes.
const WINDOWS_HINT: &str = "SVBONY camera SDK (SVBCameraSDK.dll) not found or could not be loaded. Put SVBONY's 64-bit SVBCameraSDK.dll next to the program (or in a lib folder beside it, or name it in SKYCTL_SVBONY_LIB), install the Microsoft Visual C++ Redistributable for x64 from https://aka.ms/vc14/vc_redist.x64.exe (the DLL needs VCOMP140.DLL) and SVBONY's Windows camera driver";
const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "SVBONY camera SDK (libSVBCameraSDK) not found: the copy that ships with SkyCtl (/opt/skyctl/lib) is missing. Reinstall skyctl-driver-svbony, install the package libsvbony of the INDI drivers or SVBONY's SDK from svbony.com, or set SKYCTL_SVBONY_LIB to the path of the library, then restart the app: sudo systemctl restart skyctl" } else { "SVBONY camera SDK (libSVBCameraSDK) not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture SVBONY's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_SVBONY_LIB to the full path of the library, then restart SkyCtl." };

// SVB_CONTROL_TYPE (SVBCameraSDK.h, counted from the enum)
const SVB_GAIN: c_int = 0;
const SVB_EXPOSURE: c_int = 1;
const SVB_FRAME_SPEED_MODE: c_int = 8;
const SVB_BLACK_LEVEL: c_int = 13;
const SVB_COOLER_ENABLE: c_int = 14;
const SVB_TARGET_TEMPERATURE: c_int = 15; // tenths of a degree
const SVB_CURRENT_TEMPERATURE: c_int = 16; // tenths of a degree
const SVB_COOLER_POWER: c_int = 17;
// SVB_IMG_TYPE
const IMG_RAW8: c_int = 0;
const IMG_RAW16: c_int = 4;
const IMG_Y8: c_int = 5;
const IMG_Y16: c_int = 9;
const IMG_END: c_int = -1;
// SVB_CAMERA_MODE
const MODE_NORMAL: c_int = 0;
const MODE_TRIG_SOFT: c_int = 1;
// SVB_ERROR_CODE
const SVB_SUCCESS: c_int = 0;
const SVB_ERROR_TIMEOUT: c_int = 11;

const CTRL_FRAME_SPEED: &str = "frame_speed";

/// How long past the exposure no frame may come before the capture is restarted (INDI restarts after about 7 s).
const SILENCE: Duration = Duration::from_secs(7);
/// The wait for one stale frame while draining after a restart in soft-trigger mode.
const DRAIN_MS: c_int = 100;

#[repr(C)]
struct RawInfo {
    name: [c_char; 32],
    serial: [c_char; 32],
    port: [c_char; 32],
    device_id: u32,
    camera_id: c_int,
    _slack: [u8; 128],
}

#[repr(C)]
struct RawProperty {
    max_height: c_long,
    max_width: c_long,
    is_color: c_int,
    bayer: c_int,
    bins: [c_int; 16],
    formats: [c_int; 8],
    bit_depth: c_int,
    is_trigger: c_int,
    _slack: [u8; 128],
}

#[repr(C)]
struct RawPropertyEx {
    pulse_guide: c_int,
    control_temp: c_int,
    unused: [c_int; 64],
    _slack: [u8; 128],
}

#[repr(C)]
struct RawCaps {
    name: [c_char; 64],
    description: [c_char; 128],
    max: c_long,
    min: c_long,
    default: c_long,
    auto_supported: c_int,
    writable: c_int,
    control_type: c_int,
    unused: [u8; 32],
    _slack: [u8; 64],
}

// The C `long` is 4 bytes on Windows and 8 on 64-bit Linux: the layouts the header gives, checked at compile time for whatever is being built.
const _: () = {
    use std::mem::offset_of;
    let long = std::mem::size_of::<c_long>();
    assert!(offset_of!(RawInfo, camera_id) == 100);
    assert!(offset_of!(RawProperty, max_width) == long);
    assert!(offset_of!(RawProperty, is_color) == 2 * long);
    assert!(offset_of!(RawProperty, bins) == 2 * long + 8);
    assert!(offset_of!(RawProperty, formats) == 2 * long + 72);
    assert!(offset_of!(RawProperty, is_trigger) == 2 * long + 108);
    assert!(offset_of!(RawPropertyEx, control_temp) == 4);
    assert!(offset_of!(RawCaps, max) == 192);
    assert!(offset_of!(RawCaps, writable) == 192 + 3 * long + 4);
    assert!(offset_of!(RawCaps, control_type) == 192 + 3 * long + 8);
};

#[derive(Clone, Debug)]
struct Caps {
    control_type: c_int,
    min: i64,
    max: i64,
    default: i64,
    writable: bool,
}

#[derive(Clone, Debug)]
struct Prop {
    max_w: u32,
    max_h: u32,
    is_color: bool,
    bayer: c_int,
    bins: Vec<u32>,
    formats: Vec<c_int>,
    bit_depth: c_int,
    is_trigger: bool,
}

fn code_text(c: c_int) -> &'static str {
    match c {
        1 => "invalid index (no camera connected)",
        2 => "invalid camera id",
        3 => "invalid control type",
        4 => "camera not open",
        5 => "camera removed (unplugged?)",
        8 => "invalid image size",
        9 => "unsupported image format",
        10 => "start position outside the sensor",
        11 => "timeout waiting for a frame",
        12 => "stop capture first",
        13 => "buffer too small",
        14 => "video mode active",
        15 => "exposure in progress",
        16 => "general error (value out of range?)",
        17 => "invalid mode",
        _ => "unknown error",
    }
}

fn err(what: &str, c: c_int) -> Error {
    Error::Camera(format!("SVBONY {what}: {} (code {c})", code_text(c)))
}

fn rc(what: &str, c: c_int) -> Result<()> {
    if c == SVB_SUCCESS { Ok(()) } else { Err(err(what, c)) }
}

fn cstr(a: &[c_char]) -> String {
    let b: Vec<u8> = a.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

// ------------------------------------------------------------------ the library

type FnVoidInt = unsafe extern "C" fn() -> c_int;
type FnInfo = unsafe extern "C" fn(*mut RawInfo, c_int) -> c_int;
type FnProp = unsafe extern "C" fn(c_int, *mut RawProperty) -> c_int;
type FnPropEx = unsafe extern "C" fn(c_int, *mut RawPropertyEx) -> c_int;
type FnId = unsafe extern "C" fn(c_int) -> c_int;
type FnIdInt = unsafe extern "C" fn(c_int, c_int) -> c_int;
type FnIdPtr = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnCaps = unsafe extern "C" fn(c_int, c_int, *mut RawCaps) -> c_int;
type FnGet = unsafe extern "C" fn(c_int, c_int, *mut c_long, *mut c_int) -> c_int;
type FnSet = unsafe extern "C" fn(c_int, c_int, c_long, c_int) -> c_int;
type FnRoi = unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int, c_int) -> c_int;
type FnData = unsafe extern "C" fn(c_int, *mut c_uchar, c_long, c_int) -> c_int;
type FnPixel = unsafe extern "C" fn(c_int, *mut c_float) -> c_int;
type FnText = unsafe extern "C" fn() -> *const c_char;
type FnFirmware = unsafe extern "C" fn(c_int, *mut c_char) -> c_int;
type FnUpgrade = unsafe extern "C" fn(c_int, *mut c_int, *mut c_char) -> c_int;

struct Sdk {
    // Keeps the shared objects mapped for as long as the function pointers below live.
    _lib: Library,
    _usb: Option<Library>,
    num: FnVoidInt,
    info: FnInfo,
    property: FnProp,
    property_ex: FnPropEx,
    open: FnId,
    close: FnId,
    num_controls: FnIdPtr,
    caps: FnCaps,
    get: FnGet,
    set: FnSet,
    output_type: FnIdInt,
    roi: FnRoi,
    mode: FnIdInt,
    start: FnId,
    stop: FnId,
    data: FnData,
    trigger: FnId,
    dropped: FnIdPtr,
    restore_defaults: FnId,
    auto_save: FnIdInt,
    pixel_size: FnPixel,
    firmware: Option<FnFirmware>,
    upgrade: Option<FnUpgrade>,
    version: Option<String>,
    path: String,
    /// The SDK is not documented as thread-safe; serialise all calls but the blocking frame read.
    lock: Mutex<()>,
}

fn real() -> &'static std::result::Result<Arc<Sdk>, String> {
    static SDK: OnceLock<std::result::Result<Arc<Sdk>, String>> = OnceLock::new();
    SDK.get_or_init(|| {
        Sdk::load_from(&candidate_names(std::env::var("SKYCTL_SVBONY_LIB").ok())).map(|s| {
            log::info!("SVBONY SDK {} loaded from {}{}", s.version.as_deref().unwrap_or("(version unknown)"), s.path, skyctl_core::vendorlib::origin_note(&s.path));
            Arc::new(s)
        })
    })
}

/// What the self-test and the diagnostics say about the SDK.
pub struct SdkStatus {
    pub version: Option<String>,
    pub path: Option<String>,
    /// Why it could not be loaded.
    pub error: Option<String>,
}

pub fn sdk_status() -> SdkStatus {
    match real() {
        Ok(s) => SdkStatus { version: s.version.clone(), path: Some(s.path.clone()), error: None },
        Err(e) => SdkStatus { version: None, path: None, error: Some(e.clone()) },
    }
}

/// Why the SVBONY SDK could not be loaded (the result of the first try is kept for the life of the process), or None when it loaded.
pub fn sdk_error() -> Option<String> {
    real().as_ref().err().cloned()
}

/// True when an SVBONY device (USB vendor f266) is on the bus (Linux: read from sysfs; macOS: the IOKit registry; elsewhere unknown, so false).
pub fn svbony_usb_present() -> bool {
    #[cfg(target_os = "macos")]
    if skyctl_core::macusb::present(0xf266) {
        return true;
    }
    std::fs::read_dir("/sys/bus/usb/devices").is_ok_and(|d| {
        d.flatten().any(|e| std::fs::read_to_string(e.path().join("idVendor")).is_ok_and(|v| v.trim().eq_ignore_ascii_case("f266")))
    })
}

/// The library file names to try, in order: the override first, then the copy that ships with SkyCtl (`/opt/skyctl/lib`, or `lib/` beside the
/// binary), then the system names (INDI's package installs `libSVBCameraSDK.so.1`).
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

fn candidates_in(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["SVBCameraSDK.dll"], &["SVBCameraSDK.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") {
        &["libSVBCameraSDK.dylib"]
    } else {
        &["libSVBCameraSDK.so", "libSVBCameraSDK.so.1"]
    };
    skyctl_core::vendorlib::candidates(over, dirs, &["libSVBCameraSDK.so"], system)
}

/// True when the loader's message says the file `name` itself does not exist (as opposed to one that exists and cannot be loaded).
fn is_not_found(name: &str, e: &str) -> bool {
    let l = e.to_lowercase();
    e.starts_with(&format!("{name}: cannot open shared object file"))
        || (l.contains("no such file") && l.contains(&name.to_lowercase()) && !l.contains("wrong architecture") && !l.contains("incompatible") && !l.contains("mach-o"))
}

fn load_error(tried: &[(String, String)]) -> String {
    let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
    if cfg!(windows) {
        return format!("{WINDOWS_HINT} (tried {all})");
    }
    if tried.iter().all(|(n, e)| is_not_found(n, e)) {
        format!("{INSTALL_HINT} (tried {all})")
    } else {
        format!("SVBONY SDK found but could not be loaded: {all}. This usually means the file is for another architecture or needs a library that is not installed (libusb-1.0-0, libstdc++6)")
    }
}

/// libusb, made visible to every library loaded after it: SVBONY's x86-64 library uses it without naming it.
#[cfg(target_os = "linux")]
fn preload_usb() -> Option<Library> {
    use libloading::os::unix::{Library as Unix, RTLD_GLOBAL, RTLD_NOW};
    // SAFETY: the system's libusb; loading it runs its initialisers.
    unsafe { Unix::open(Some("libusb-1.0.so.0"), RTLD_NOW | RTLD_GLOBAL) }.ok().map(Library::from)
}

#[cfg(not(target_os = "linux"))]
fn preload_usb() -> Option<Library> {
    None
}

/// Loads a library with every symbol resolved now, so a missing dependency is an error here and not a crash at the first call.
fn open_library(name: &str) -> std::result::Result<Library, libloading::Error> {
    // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
    #[cfg(unix)]
    let lib = unsafe { libloading::os::unix::Library::open(Some(name), libloading::os::unix::RTLD_NOW) }.map(Library::from);
    #[cfg(not(unix))]
    let lib = unsafe { Library::new(name) };
    lib
}

/// The path of the mapped library: from the process's memory map on Linux, else the name that was loaded.
fn loaded_path(name: &str) -> String {
    #[cfg(target_os = "linux")]
    if let Ok(maps) = std::fs::read_to_string("/proc/self/maps") {
        for line in maps.lines() {
            if let Some(path) = line.split_whitespace().nth(5) {
                if path.rsplit('/').next().is_some_and(|f| f.starts_with("libSVBCameraSDK")) {
                    return path.to_string();
                }
            }
        }
    }
    name.to_string()
}

impl Sdk {
    fn load_from(names: &[String]) -> std::result::Result<Sdk, String> {
        let usb = preload_usb();
        let mut tried: Vec<(String, String)> = Vec::new();
        for n in names {
            match open_library(n) {
                Ok(l) => return Self::bind(l, usb, n),
                Err(e) => {
                    // the Windows loader keeps the system's reason ("os error 126", "os error 193") in the source only
                    let why = std::error::Error::source(&e).map_or_else(|| e.to_string(), |s| format!("{e}: {s}"));
                    tried.push((n.clone(), why));
                }
            }
        }
        Err(load_error(&tried))
    }

    fn bind(lib: Library, usb: Option<Library>, name: &str) -> std::result::Result<Sdk, String> {
        let path = loaded_path(name);
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match SVBCameraSDK.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }
                    .map_err(|e| format!("SVBONY SDK loaded from {path} but it has no function {} ({e}): the SDK is too old for this app", $n))?
            };
        }
        // SAFETY: `const char* SVBGetSDKVersion()` returns a static NUL-terminated string.
        let version = unsafe { lib.get::<FnText>(b"SVBGetSDKVersion\0") }.ok().and_then(|f| {
            let p = unsafe { f() };
            (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().trim().to_string()).filter(|v| !v.is_empty())
        });
        Ok(Sdk {
            num: sym!("SVBGetNumOfConnectedCameras", FnVoidInt),
            info: sym!("SVBGetCameraInfo", FnInfo),
            property: sym!("SVBGetCameraProperty", FnProp),
            property_ex: sym!("SVBGetCameraPropertyEx", FnPropEx),
            open: sym!("SVBOpenCamera", FnId),
            close: sym!("SVBCloseCamera", FnId),
            num_controls: sym!("SVBGetNumOfControls", FnIdPtr),
            caps: sym!("SVBGetControlCaps", FnCaps),
            get: sym!("SVBGetControlValue", FnGet),
            set: sym!("SVBSetControlValue", FnSet),
            output_type: sym!("SVBSetOutputImageType", FnIdInt),
            roi: sym!("SVBSetROIFormat", FnRoi),
            mode: sym!("SVBSetCameraMode", FnIdInt),
            start: sym!("SVBStartVideoCapture", FnId),
            stop: sym!("SVBStopVideoCapture", FnId),
            data: sym!("SVBGetVideoData", FnData),
            trigger: sym!("SVBSendSoftTrigger", FnId),
            dropped: sym!("SVBGetDroppedFrames", FnIdPtr),
            restore_defaults: sym!("SVBRestoreDefaultParam", FnId),
            auto_save: sym!("SVBSetAutoSaveParam", FnIdInt),
            pixel_size: sym!("SVBGetSensorPixelSize", FnPixel),
            // only logged: an SDK without them still works
            firmware: unsafe { lib.get::<FnFirmware>(b"SVBGetCameraFirmwareVersion\0") }.ok().map(|f| *f),
            upgrade: unsafe { lib.get::<FnUpgrade>(b"SVBIsCameraNeedToUpgrade\0") }.ok().map(|f| *f),
            version,
            path: path.clone(),
            lock: Mutex::new(()),
            _lib: lib,
            _usb: usb,
        })
    }

    fn call<T>(&self, f: impl FnOnce() -> T) -> T {
        let _g = self.lock.lock();
        f()
    }

    /// The connected cameras: id, model and serial number.
    fn list(&self) -> Result<Vec<(c_int, String, String)>> {
        let n = self.call(|| unsafe { (self.num)() });
        (0..n)
            .map(|i| {
                // SAFETY: plain old data; all-zero is valid.
                let mut r: RawInfo = unsafe { std::mem::zeroed() };
                rc("get camera info", self.call(|| unsafe { (self.info)(&mut r, i) }))?;
                Ok((r.camera_id, cstr(&r.name), cstr(&r.serial)))
            })
            .collect()
    }

    fn property(&self, id: c_int) -> Result<Prop> {
        // SAFETY: plain old data; all-zero is valid.
        let mut p: RawProperty = unsafe { std::mem::zeroed() };
        rc("get camera property", self.call(|| unsafe { (self.property)(id, &mut p) }))?;
        Ok(Prop {
            max_w: p.max_width as u32,
            max_h: p.max_height as u32,
            is_color: p.is_color != 0,
            bayer: p.bayer,
            bins: p.bins.iter().take_while(|b| **b > 0).map(|b| *b as u32).collect(),
            formats: p.formats.iter().take_while(|f| **f != IMG_END).copied().collect(),
            bit_depth: p.bit_depth,
            is_trigger: p.is_trigger != 0,
        })
    }

    /// (pulse guide, cooler).
    fn property_ex(&self, id: c_int) -> Result<(bool, bool)> {
        // SAFETY: plain old data; all-zero is valid.
        let mut p: RawPropertyEx = unsafe { std::mem::zeroed() };
        rc("get camera property", self.call(|| unsafe { (self.property_ex)(id, &mut p) }))?;
        Ok((p.pulse_guide != 0, p.control_temp != 0))
    }

    fn all_caps(&self, id: c_int) -> Result<Vec<Caps>> {
        let mut n: c_int = 0;
        rc("controls", self.call(|| unsafe { (self.num_controls)(id, &mut n) }))?;
        (0..n)
            .map(|k| {
                // SAFETY: plain old data; all-zero is valid.
                let mut c: RawCaps = unsafe { std::mem::zeroed() };
                rc("controls", self.call(|| unsafe { (self.caps)(id, k, &mut c) }))?;
                Ok(Caps { control_type: c.control_type, min: c.min as i64, max: c.max as i64, default: c.default as i64, writable: c.writable != 0 })
            })
            .collect()
    }

    fn get_control(&self, id: c_int, ctl: c_int) -> std::result::Result<i64, c_int> {
        let (mut v, mut auto): (c_long, c_int) = (0, 0);
        match self.call(|| unsafe { (self.get)(id, ctl, &mut v, &mut auto) }) {
            SVB_SUCCESS => Ok(v as i64),
            c => Err(c),
        }
    }

    fn set_control(&self, id: c_int, ctl: c_int, v: i64) -> std::result::Result<(), c_int> {
        match self.call(|| unsafe { (self.set)(id, ctl, v as c_long, 0) }) {
            SVB_SUCCESS => Ok(()),
            c => Err(c),
        }
    }

    fn log_camera(&self, id: c_int, p: &Prop, pulse: bool, cooled: bool) {
        let mut fw = [0 as c_char; 128];
        let firmware = self.firmware.filter(|f| self.call(|| unsafe { f(id, fw.as_mut_ptr()) }) == SVB_SUCCESS).map(|_| cstr(&fw));
        log::info!(
            "SVBONY camera {id}: {} x {}, {}-bit, {}, cooler {cooled}, soft trigger {}, ST4 port {pulse} (not used), firmware {}",
            p.max_w, p.max_h, p.bit_depth, if p.is_color { "colour" } else { "mono" }, p.is_trigger, firmware.as_deref().unwrap_or("unknown")
        );
        if let Some(f) = self.upgrade {
            let (mut need, mut min) = (0 as c_int, [0 as c_char; 128]);
            if self.call(|| unsafe { f(id, &mut need, min.as_mut_ptr()) }) == SVB_SUCCESS && need != 0 {
                // reported only: the app never writes firmware
                log::warn!("SVBONY camera {id}: the SDK says its firmware needs an upgrade (at least {}): use SVBONY's tool", cstr(&min));
            }
        }
    }
}

// ------------------------------------------------------------------ driver

pub struct SvbonyDriver;

fn infos(list: &[(c_int, String, String)]) -> Vec<CameraInfo> {
    list.iter()
        .map(|(id, model, serial)| {
            let same = list.iter().filter(|o| o.1 == *model).count();
            CameraInfo { driver: DRIVER.into(), id: id.to_string(), name: crate::display_name(model, serial, same) }
        })
        .collect()
}

impl CameraDriver for SvbonyDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        match real() {
            Ok(s) => Ok(infos(&s.list()?)),
            Err(e) => {
                // Not an error for users without SVBONY cameras: say it once, list nothing.
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| {
                    if svbony_usb_present() {
                        log::warn!("an SVBONY device is plugged in but the SVBONY driver is disabled: {e}");
                    } else {
                        log::info!("SVBONY driver disabled: {e}");
                    }
                });
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        let s = real().as_ref().map_err(|e| Error::Camera(e.clone()))?.clone();
        Ok(Box::new(open_with(s, id)?))
    }
}

/// The image types for 16 and 8 bit: raw always first; the luminance types only for a mono camera (on a colour one they are computed by the SDK).
fn image_types(p: &Prop) -> (Option<c_int>, Option<c_int>) {
    let pick = |raw: c_int, y: c_int| {
        if p.formats.contains(&raw) {
            Some(raw)
        } else {
            (!p.is_color && p.formats.contains(&y)).then_some(y)
        }
    };
    (pick(IMG_RAW16, IMG_Y16), pick(IMG_RAW8, IMG_Y8))
}

fn open_with(s: Arc<Sdk>, id: &str) -> Result<SvbonyCam> {
    let want: c_int = id.parse().map_err(|_| Error::Invalid(format!("camera id {id}")))?;
    let list = s.list()?;
    let info = list.iter().position(|c| c.0 == want).map(|i| infos(&list)[i].clone()).ok_or_else(|| Error::NotFound(format!("SVBONY camera {id}")))?;
    rc("open (is another program using the camera?)", s.call(|| unsafe { (s.open)(want) }))?;
    let setup = (|| {
        // a known state: the SDK would otherwise bring back whatever the last program left
        if let Err(e) = rc("restore default settings", s.call(|| unsafe { (s.restore_defaults)(want) })) {
            log::warn!("{e}");
        }
        if let Err(e) = rc("switch auto-save off", s.call(|| unsafe { (s.auto_save)(want, 0) })) {
            log::warn!("{e}");
        }
        let prop = s.property(want)?;
        let (pulse, cooled) = s.property_ex(want)?;
        let caps = s.all_caps(want)?;
        let (hi, lo) = image_types(&prop);
        let img = hi.or(lo).ok_or_else(|| Error::Unsupported("an SVBONY camera without a raw image format".into()))?;
        // the gain may not take before an exposure was set: write the default one back
        let exposure_us = caps.iter().find(|c| c.control_type == SVB_EXPOSURE).map(|c| c.default.clamp(c.min, c.max)).unwrap_or(10_000);
        s.set_control(want, SVB_EXPOSURE, exposure_us).map_err(|c| err("exposure", c))?;
        rc("set image type", s.call(|| unsafe { (s.output_type)(want, img) }))?;
        rc("set format", s.call(|| unsafe { (s.roi)(want, 0, 0, prop.max_w as c_int, prop.max_h as c_int, 1) }))?;
        // chosen once: a mode change stops the fan of a cooled camera
        let soft = cooled && prop.is_trigger;
        rc("set camera mode", s.call(|| unsafe { (s.mode)(want, if soft { MODE_TRIG_SOFT } else { MODE_NORMAL }) }))?;
        let mut pixel: c_float = 0.0;
        let pixel = (s.call(|| unsafe { (s.pixel_size)(want, &mut pixel) }) == SVB_SUCCESS && pixel > 0.0).then_some(pixel as f64);
        s.log_camera(want, &prop, pulse, cooled);
        Ok((prop, caps, cooled, soft, exposure_us, pixel, img))
    })();
    match setup {
        Ok((prop, caps, cooled, soft, exposure_us, pixel, img)) => {
            let roi = Roi { x: 0, y: 0, width: prop.max_w, height: prop.max_h };
            Ok(SvbonyCam {
                sdk: s, id: want, info, prop, caps, cooled, soft, exposure_us, pixel, img, roi, bin: 1,
                streaming: false, started_before: false, skip: 0, pending: false, since: Instant::now(), restarted: false,
            })
        }
        Err(e) => {
            s.call(|| unsafe { (s.close)(want) });
            Err(e)
        }
    }
}

struct SvbonyCam {
    sdk: Arc<Sdk>,
    id: c_int,
    info: CameraInfo,
    prop: Prop,
    caps: Vec<Caps>,
    cooled: bool,
    /// Soft-trigger mode (cooled cameras), else video mode.
    soft: bool,
    exposure_us: i64,
    pixel: Option<f64>,
    img: c_int,
    /// The readout window in sensor pixels.
    roi: Roi,
    bin: u32,
    streaming: bool,
    /// The capture was started once: a later start is a restart, after which an old frame may still be waiting.
    started_before: bool,
    /// Frames to throw away (video mode, after a restart).
    skip: u32,
    /// Soft-trigger mode: a trigger was sent and its frame has not come.
    pending: bool,
    /// When the frame we wait for was asked for (start, trigger or the last frame).
    since: Instant,
    /// The one restart after a silence was used.
    restarted: bool,
}

impl SvbonyCam {
    fn cap(&self, ctl: c_int) -> Option<&Caps> {
        self.caps.iter().find(|c| c.control_type == ctl)
    }

    fn bayer_pattern(&self) -> Option<BayerPattern> {
        if !self.prop.is_color {
            return None;
        }
        Some(match self.prop.bayer { 1 => BayerPattern::Bggr, 2 => BayerPattern::Grbg, 3 => BayerPattern::Gbrg, _ => BayerPattern::Rggb })
    }

    fn bits16(&self) -> bool {
        self.img == IMG_RAW16 || self.img == IMG_Y16
    }

    fn stop_stream(&mut self) {
        if self.streaming {
            let (s, id) = (&self.sdk, self.id);
            let mut dropped: c_int = 0;
            if s.call(|| unsafe { (s.dropped)(id, &mut dropped) }) == SVB_SUCCESS && dropped > 0 {
                log::info!("SVBONY camera {id}: {dropped} frames dropped since the capture started");
            }
            s.call(|| unsafe { (s.stop)(id) });
            self.streaming = false;
            self.pending = false;
        }
    }

    /// Reads one frame into `buf`. Not under the global lock: it blocks for up to `wait_ms`.
    fn read(&self, buf: &mut [u8], wait_ms: c_int) -> c_int {
        unsafe { (self.sdk.data)(self.id, buf.as_mut_ptr(), buf.len() as c_long, wait_ms) }
    }

    /// Starts the capture if it is stopped and, in soft-trigger mode, asks for a frame if none is on its way.
    fn arm(&mut self, buf: &mut [u8]) -> Result<()> {
        let (s, id) = (self.sdk.clone(), self.id);
        if !self.streaming {
            rc("start video capture", s.call(|| unsafe { (s.start)(id) }))?;
            self.streaming = true;
            self.since = Instant::now();
            if self.started_before {
                if self.soft {
                    // whatever is waiting belongs to an exposure before the stop
                    for _ in 0..2 {
                        if self.read(buf, DRAIN_MS) != SVB_SUCCESS { break; }
                    }
                } else {
                    self.skip = 1;
                }
            }
            self.started_before = true;
        }
        if self.soft && !self.pending {
            rc("trigger", s.call(|| unsafe { (s.trigger)(id) }))?;
            self.pending = true;
            self.since = Instant::now();
        }
        Ok(())
    }

    /// Writes the window and the binning (the capture must be stopped). `w` and `h` are sizes of the binned frame, `x` and `y` in binned pixels.
    fn set_window(&self, x: u32, y: u32, w: u32, h: u32, bin: u32) -> Result<()> {
        let (s, id) = (&self.sdk, self.id);
        rc("set region", s.call(|| unsafe { (s.roi)(id, x as c_int, y as c_int, w as c_int, h as c_int, bin as c_int) }))
    }
}

impl Drop for SvbonyCam {
    fn drop(&mut self) {
        self.stop_stream();
        let (s, id) = (&self.sdk, self.id);
        s.call(|| unsafe { (s.close)(id) });
    }
}

impl Camera for SvbonyCam {
    fn info(&self) -> CameraInfo { self.info.clone() }
    fn bayer(&self) -> Option<BayerPattern> { self.bayer_pattern() }
    fn halt_stream(&mut self) { self.stop_stream() }
    fn pixel_size_um(&self) -> Option<f64> { self.pixel }
    fn sensor_size(&self) -> Option<(u32, u32)> { Some((self.prop.max_w, self.prop.max_h)) }
    fn roi(&self) -> Option<Roi> { Some(self.roi) }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let mut out = Vec::new();
        for (cid, label, ctl, unit, log) in [
            (CTRL_EXPOSURE_US, "Exposure", SVB_EXPOSURE, Some("µs"), true),
            (CTRL_GAIN, "Gain", SVB_GAIN, None, false),
            (CTRL_OFFSET, "Offset", SVB_BLACK_LEVEL, None, false),
            (CTRL_FRAME_SPEED, "Frame speed", SVB_FRAME_SPEED_MODE, None, false),
        ] {
            let Some(c) = self.cap(ctl).filter(|c| c.writable) else { continue };
            let v = self.sdk.get_control(self.id, ctl).map_err(|e| err(label, e))?;
            out.push(ControlDesc { id: cid.into(), label: label.into(), min: c.min as f64, max: c.max as f64, step: 1.0, value: v as f64, unit: unit.map(String::from), log });
        }
        if let (Some(_), Some(_)) = image_types(&self.prop) {
            out.push(ControlDesc { id: CTRL_HIGH_BIT_DEPTH.into(), label: "16-bit output".into(), min: 0.0, max: 1.0, step: 1.0, value: self.bits16() as i32 as f64, unit: None, log: false });
        }
        Ok(out)
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        if id == CTRL_HIGH_BIT_DEPTH {
            let (hi, lo) = image_types(&self.prop);
            let img = if value >= 0.5 { hi } else { lo }.ok_or_else(|| Error::Unsupported("this bit depth on this camera".into()))?;
            self.stop_stream();
            let (s, cam) = (&self.sdk, self.id);
            rc("set image type", s.call(|| unsafe { (s.output_type)(cam, img) }))?;
            self.img = img;
            return Ok(());
        }
        let ctl = match id {
            CTRL_EXPOSURE_US => SVB_EXPOSURE,
            CTRL_GAIN => SVB_GAIN,
            CTRL_OFFSET => SVB_BLACK_LEVEL,
            CTRL_FRAME_SPEED => SVB_FRAME_SPEED_MODE,
            _ => return Err(Error::Invalid(format!("unknown control {id}"))),
        };
        let c = self.cap(ctl).filter(|c| c.writable).ok_or_else(|| Error::Unsupported(format!("control {id} on this camera")))?;
        let v = (value.round() as i64).clamp(c.min, c.max);
        self.stop_stream(); // settings apply with the capture stopped; capture() restarts it
        self.sdk.set_control(self.id, ctl, v).map_err(|e| err(id, e))?;
        if ctl == SVB_EXPOSURE {
            self.exposure_us = v;
        }
        Ok(())
    }

    fn roi_limits(&self) -> RoiLimits { let b = self.bin; RoiLimits { step_x: 2 * b, step_y: 2 * b, step_w: 8 * b, step_h: 2 * b, min_w: 64 * b, min_h: 64 * b } }

    /// Binning on a mono camera only: nobody has checked whether SVBONY's binning keeps the colour pattern.
    fn binning_modes(&self) -> Vec<u32> {
        if self.prop.is_color || self.prop.bins.is_empty() { vec![1] } else { self.prop.bins.clone() }
    }

    fn binning(&self) -> u32 { self.bin }

    fn set_binning(&mut self, bin: u32) -> Result<()> {
        if !self.binning_modes().contains(&bin) {
            return Err(Error::Invalid(format!("binning {bin} is not available on this camera (it takes {:?})", self.binning_modes())));
        }
        self.stop_stream();
        let (w, h) = (self.prop.max_w / bin / 8 * 8, self.prop.max_h / bin / 2 * 2);
        self.set_window(0, 0, w, h, bin)?;
        self.bin = bin;
        self.roi = Roi { x: 0, y: 0, width: w * bin, height: h * bin };
        Ok(())
    }

    /// Width a multiple of 8, height a multiple of 2 (the SDK's own words), an even corner so the colours keep their places.
    fn set_roi(&mut self, roi: Roi) -> Result<()> {
        let b = self.bin;
        let (w, h) = (roi.width / b / 8 * 8, roi.height / b / 2 * 2);
        let (x, y) = (roi.x / b / 2 * 2, roi.y / b / 2 * 2);
        if w == 0 || h == 0 || (x + w) * b > self.prop.max_w || (y + h) * b > self.prop.max_h {
            return Err(Error::Invalid("region outside the sensor".into()));
        }
        self.stop_stream();
        self.set_window(x, y, w, h, b)?;
        self.roi = Roi { x: x * b, y: y * b, width: w * b, height: h * b };
        Ok(())
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        let (w, h) = (self.roi.width / self.bin, self.roi.height / self.bin);
        let (pf, bpp) = if self.bits16() { (PixelFormat::Mono16, 2) } else { (PixelFormat::Mono8, 1) };
        let mut buf = vec![0u8; w as usize * h as usize * bpp];
        self.arm(&mut buf)?;
        let asked = Instant::now();
        loop {
            let left = timeout.saturating_sub(asked.elapsed());
            match self.read(&mut buf, left.as_millis().min(c_int::MAX as u128) as c_int) {
                SVB_SUCCESS if self.skip > 0 => {
                    self.skip -= 1;
                    self.since = Instant::now();
                    if asked.elapsed() >= timeout { return Err(Error::Timeout); }
                }
                SVB_SUCCESS => {
                    self.pending = false;
                    self.restarted = false;
                    self.since = Instant::now();
                    let mut f = Frame::new(w, h, pf, buf);
                    f.bayer = self.bayer_pattern();
                    return Ok(f);
                }
                SVB_ERROR_TIMEOUT => {
                    let allowed = Duration::from_micros(self.exposure_us.max(0) as u64) + SILENCE;
                    if self.since.elapsed() < allowed {
                        return Err(Error::Timeout); // the exposure is still running: not a failure
                    }
                    self.stop_stream(); // the next call starts it again
                    if !self.restarted {
                        self.restarted = true;
                        log::warn!("SVBONY camera {}: no frame for {:.0} s: restarting the capture", self.id, allowed.as_secs_f64());
                        return Err(Error::Timeout);
                    }
                    self.restarted = false;
                    return Err(Error::Camera(format!("SVBONY: no frame from the camera for {:.0} s, also after a restart of the capture", allowed.as_secs_f64())));
                }
                c => {
                    self.stop_stream(); // re-arm on the next call
                    return Err(err("get video data", c));
                }
            }
        }
    }

    fn temperature_c(&mut self) -> Option<f64> {
        self.cap(SVB_CURRENT_TEMPERATURE)?;
        self.sdk.get_control(self.id, SVB_CURRENT_TEMPERATURE).ok().map(|v| v as f64 / 10.0)
    }

    /// The cooler of a camera that says it controls its temperature and offers a writable switch. The SDK has no fan or heater control.
    fn cooler(&mut self) -> Option<CoolerStatus> {
        if !self.cooled || !self.cap(SVB_COOLER_ENABLE).is_some_and(|c| c.writable) {
            return None;
        }
        let get = |ctl: c_int| self.cap(ctl).and_then(|_| self.sdk.get_control(self.id, ctl).ok());
        let target = self.cap(SVB_TARGET_TEMPERATURE);
        Some(CoolerStatus {
            on: get(SVB_COOLER_ENABLE).is_some_and(|v| v != 0),
            target_c: get(SVB_TARGET_TEMPERATURE).map(|v| (v as f64 / 10.0).round()),
            target_min_c: target.map(|c| (c.min as f64 / 10.0).ceil()),
            target_max_c: target.map(|c| (c.max as f64 / 10.0).floor()),
            power_pct: get(SVB_COOLER_POWER).map(|v| v as f64),
            fan: None,
            heater: None,
        })
    }

    /// Changes the cooler without touching the capture or the camera mode (either could stop the fan).
    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        if self.cooler().is_none() {
            return Err(Error::Unsupported("cooler on this camera".into()));
        }
        if req.fan.is_some() || req.heater.is_some() {
            return Err(Error::Unsupported("fan or anti-dew heater on this camera".into()));
        }
        let target = match req.target_c {
            Some(t) => {
                let c = self.cap(SVB_TARGET_TEMPERATURE).filter(|c| c.writable).ok_or_else(|| Error::Unsupported("target temperature on this camera".into()))?;
                Some((t.round() as i64 * 10).clamp(c.min, c.max))
            }
            None => None,
        };
        // the target first, so a cooler switched on does not first chase an old target
        if let Some(t) = target {
            self.sdk.set_control(self.id, SVB_TARGET_TEMPERATURE, t).map_err(|e| err("target temperature", e))?;
        }
        if let Some(on) = req.on {
            self.sdk.set_control(self.id, SVB_COOLER_ENABLE, on as i64).map_err(|e| err("cooler", e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_tried_are_the_override_the_bundled_copy_and_the_system_names() {
        let n = candidates_in(Some("/x/lib.so".into()), &[]);
        assert_eq!(n[0], "/x/lib.so");
        if cfg!(windows) {
            assert!(n.contains(&"SVBCameraSDK.dll".to_string()));
        } else if !cfg!(target_os = "macos") {
            assert!(n.contains(&"libSVBCameraSDK.so.1".to_string()));
        }
    }

    #[test]
    fn a_missing_library_gives_the_install_hint_and_a_broken_one_says_why() {
        let e = Sdk::load_from(&["libSVBCameraSDK-absent.so".to_string()]).err().unwrap();
        assert!(e.contains("not found") && e.contains("SKYCTL_SVBONY_LIB"), "{e}");
        if cfg!(windows) { return; }
        let e = load_error(&[("libSVBCameraSDK.so".into(), "libSVBCameraSDK.so: wrong ELF class: ELFCLASS32".into())]);
        assert!(e.contains("could not be loaded") && e.contains("wrong ELF class"), "{e}");
    }

    #[test]
    fn luminance_formats_are_for_mono_cameras_only() {
        let p = |is_color, formats: &[c_int]| Prop { max_w: 8, max_h: 8, is_color, bayer: 0, bins: vec![1], formats: formats.to_vec(), bit_depth: 12, is_trigger: false };
        assert_eq!(image_types(&p(true, &[IMG_Y8, IMG_Y16, IMG_RAW8, IMG_RAW16])), (Some(IMG_RAW16), Some(IMG_RAW8)));
        assert_eq!(image_types(&p(true, &[IMG_Y8, IMG_Y16])), (None, None));
        assert_eq!(image_types(&p(false, &[IMG_Y8, IMG_Y16])), (Some(IMG_Y16), Some(IMG_Y8)));
    }
}
