//! ZWO ASI cameras through the vendor SDK (`libASICamera2`), loaded at run time (ADR 0014).
//!
//! The library is opened with `dlopen` (via `libloading`), never linked: the driver builds
//! without the SDK, and a missing library gives a friendly error. The `.deb` ships ZWO's library in `/opt/skyctl/lib/`
//! (ADR 0043), looked for after the `SKYCTL_ASI_LIB` override and before the system's (a distro `libasi`). Only the handful of
//! entry points we need are declared here.
//!
//! Capture uses the SDK's video mode: `ASIStartVideoCapture` once, then `ASIGetVideoData` per frame.
//! Changing a setting stops the stream first; the next `capture` restarts it (like the Player One driver).
//!
//! The SDK logic sits behind the small [`Sdk`] trait so the driver can be unit-tested with a fake.

use libloading::Library;
use skyctl_core::camera::*;
use skyctl_core::{Error, Frame, PixelFormat, Result};
use std::ffi::{c_char, c_int, c_long, c_uchar};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const DRIVER: &str = "asi";
const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "ZWO ASI SDK (libASICamera2) not found: the copy that ships with SkyCtl (/opt/skyctl/lib) is missing, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover), and no system copy exists. \
Install the package `libasi` (it is in the section that is off by default: Ubuntu \"multiverse\", Debian \"non-free\"). \
Ubuntu: sudo apt install software-properties-common && sudo add-apt-repository multiverse && sudo apt update && sudo apt install libasi. \
Debian 12: sudo sed -i -E '/^deb /{/non-free( |$)/!s/$/ non-free/}' /etc/apt/sources.list && sudo apt update && sudo apt install libasi. \
Debian 13: sudo sed -i 's/^Components: .*/Components: main contrib non-free non-free-firmware/' /etc/apt/sources.list.d/debian.sources && sudo apt update && sudo apt install libasi. \
Or set SKYCTL_ASI_LIB to the path of ZWO's libASICamera2.so. Then restart the app: sudo systemctl restart skyctl" } else { "ZWO ASI SDK (libASICamera2) not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_ASI_LIB to the path of ZWO's libASICamera2 library, then restart SkyCtl." };

// ASI_CONTROL_TYPE values (ASICamera2.h)
const ASI_GAIN: c_int = 0;
const ASI_EXPOSURE: c_int = 1;
const ASI_OFFSET: c_int = 5;
const ASI_BANDWIDTHOVERLOAD: c_int = 6;
const ASI_TEMPERATURE: c_int = 8;
// Cooler controls: counted from the enum in ASICamera2.h (GAIN = 0, ..., HIGH_SPEED_MODE = 14, then these).
const ASI_COOLER_POWER_PERC: c_int = 15;
const ASI_TARGET_TEMP: c_int = 16; // whole degrees, not times ten
const ASI_COOLER_ON: c_int = 17;
const ASI_FAN_ON: c_int = 19;
const ASI_ANTI_DEW_HEATER: c_int = 21;
// ASI_IMG_TYPE
const IMG_RAW8: c_int = 0;
const IMG_RAW16: c_int = 2;
// ASI_ERROR_CODE
const ASI_SUCCESS: c_int = 0;
const ASI_ERROR_TIMEOUT: c_int = 11;

const CTRL_USB_BANDWIDTH: &str = "usb_bandwidth";

#[repr(C)]
#[derive(Clone, Copy)]
struct RawInfo {
    name: [c_char; 64],
    camera_id: c_int,
    max_height: c_long,
    max_width: c_long,
    is_color: c_int,
    bayer: c_int,
    bins: [c_int; 16],
    formats: [c_int; 8],
    pixel_size: f64,
    mechanical_shutter: c_int,
    st4: c_int,
    is_cooler: c_int,
    usb3_host: c_int,
    usb3_camera: c_int,
    elec_per_adu: f32,
    bit_depth: c_int,
    is_trigger: c_int,
    unused: [u8; 16],
    /// Slack in case a newer SDK writes a larger struct than 1.27.
    _slack: [u8; 128],
}

#[repr(C)]
#[derive(Clone, Copy)]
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

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Prop {
    pub name: String,
    pub id: i32,
    pub max_w: i32,
    pub max_h: i32,
    pub is_color: bool,
    /// ASI_BAYER_PATTERN: 0 RG, 1 BG, 2 GR, 3 GB.
    pub bayer: i32,
    pub pixel_size_um: f64,
    /// `IsCoolerCam`.
    pub is_cooler: bool,
    /// The binning factors the camera lists (1, 2, 3, 4), from the `SupportedBins` field of the SDK's camera info, which ends at the first 0.
    pub bins: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Caps {
    pub control_type: i32,
    pub min: i64,
    pub max: i64,
    pub default: i64,
    pub writable: bool,
}

/// The SDK calls we use. Errors are the raw `ASI_ERROR_CODE`.
pub(crate) trait Sdk: Send + Sync {
    fn num_cameras(&self) -> i32;
    fn property(&self, index: i32) -> std::result::Result<Prop, i32>;
    fn open(&self, id: i32) -> std::result::Result<(), i32>;
    fn init(&self, id: i32) -> std::result::Result<(), i32>;
    fn close(&self, id: i32);
    fn caps(&self, id: i32) -> std::result::Result<Vec<Caps>, i32>;
    fn get_control(&self, id: i32, ctl: i32) -> std::result::Result<i64, i32>;
    fn set_control(&self, id: i32, ctl: i32, v: i64) -> std::result::Result<(), i32>;
    /// `w` and `h` are the size of the frame that comes out, after binning by `bin`.
    fn set_format(&self, id: i32, w: i32, h: i32, bin: i32, img: i32) -> std::result::Result<(), i32>;
    /// Top-left corner of the readout window; must be set after `set_format`, which centres the window.
    fn set_start_pos(&self, id: i32, x: i32, y: i32) -> std::result::Result<(), i32>;
    fn start_video(&self, id: i32) -> std::result::Result<(), i32>;
    fn stop_video(&self, id: i32);
    fn video_data(&self, id: i32, buf: &mut [u8], wait_ms: i32) -> std::result::Result<(), i32>;
}

fn code_text(c: i32) -> &'static str {
    match c {
        1 => "invalid index (no camera connected)",
        2 => "invalid camera id",
        3 => "invalid control type",
        4 => "camera not open",
        5 => "camera removed (unplugged?)",
        8 => "invalid image size",
        9 => "unsupported image format",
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

fn err(what: &str, c: i32) -> Error {
    Error::Camera(format!("ASI {what}: {} (code {c})", code_text(c)))
}

fn cstr(a: &[c_char]) -> String {
    let b: Vec<u8> = a.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

// ------------------------------------------------------------------ the real library

type FnVoidInt = unsafe extern "C" fn() -> c_int;
type FnInfo = unsafe extern "C" fn(*mut RawInfo, c_int) -> c_int;
type FnId = unsafe extern "C" fn(c_int) -> c_int;
type FnNum = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnCaps = unsafe extern "C" fn(c_int, c_int, *mut RawCaps) -> c_int;
type FnGet = unsafe extern "C" fn(c_int, c_int, *mut c_long, *mut c_int) -> c_int;
type FnSet = unsafe extern "C" fn(c_int, c_int, c_long, c_int) -> c_int;
type FnRoi = unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int) -> c_int;
type FnStart = unsafe extern "C" fn(c_int, c_int, c_int) -> c_int;
type FnData = unsafe extern "C" fn(c_int, *mut c_uchar, c_long, c_int) -> c_int;

struct RealSdk {
    // Keeps the shared object mapped for as long as the function pointers below live.
    _lib: Library,
    num: FnVoidInt,
    info: FnInfo,
    open: FnId,
    init: FnId,
    close: FnId,
    num_controls: FnNum,
    caps: FnCaps,
    get: FnGet,
    set: FnSet,
    roi: FnRoi,
    start_pos: FnStart,
    start: FnId,
    stop: FnId,
    data: FnData,
    /// The SDK is not documented as thread-safe; serialise all calls.
    lock: Mutex<()>,
    /// `ASIGetSDKVersion`, when the SDK has it.
    version: Option<String>,
    /// Where the library was loaded from.
    path: String,
}

/// The one loaded library (or why it could not be loaded), shared by all cameras. Loading logs the SDK version once.
fn real() -> &'static std::result::Result<Arc<RealSdk>, String> {
    static SDK: OnceLock<std::result::Result<Arc<RealSdk>, String>> = OnceLock::new();
    SDK.get_or_init(|| {
        RealSdk::load().map(|s| {
            log::info!("ZWO SDK {} loaded from {}{}", s.version.as_deref().unwrap_or("(version unknown)"), s.path, skyctl_core::vendorlib::origin_note(&s.path));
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

/// True when a ZWO device (USB vendor 03c3) is on the bus (Linux: read from sysfs; macOS: the IOKit registry; elsewhere unknown, so false).
pub fn zwo_usb_present() -> bool {
    #[cfg(target_os = "macos")]
    if skyctl_core::macusb::present(0x03c3) {
        return true;
    }
    std::fs::read_dir("/sys/bus/usb/devices").is_ok_and(|d| {
        d.flatten().any(|e| std::fs::read_to_string(e.path().join("idVendor")).is_ok_and(|v| v.trim().eq_ignore_ascii_case("03c3")))
    })
}

/// The library file names to try, in order: the override first, then the copy that ships with SkyCtl (`/opt/skyctl/lib`, or `lib/` beside
/// the binary), then the system names (the macOS name only on macOS: on Linux a `.dylib` can never load and its error used to hide the real one).
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

fn candidates_in(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["ASICamera2.dll"], &["ASICamera2.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") {
        &["libASICamera2.dylib", "libASICamera2.so", "libASICamera2.so.1"]
    } else {
        &["libASICamera2.so", "libASICamera2.so.1"]
    };
    skyctl_core::vendorlib::candidates(over, dirs, &["libASICamera2.so"], system)
}

/// True when the loader's message says the file `name` itself does not exist (as opposed to a file that exists but cannot be
/// loaded: wrong ELF class, a missing dependency, which the loader names instead of the file).
fn is_not_found(name: &str, e: &str) -> bool {
    let l = e.to_lowercase();
    e.starts_with(&format!("{name}: cannot open shared object file"))
        || (l.contains("no such file") && l.contains(&name.to_lowercase()) && !l.contains("wrong architecture") && !l.contains("incompatible") && !l.contains("mach-o"))
}

/// The message for a failed load: the install hint when no candidate exists at all, otherwise what the loader said for every candidate.
fn load_error(tried: &[(String, String)]) -> String {
    if cfg!(windows) {
        return skyctl_core::vendorlib::windows_load_error("ZWO's camera library", "ASICamera2.dll", "ZWO's ASI camera SDK for Windows", "SKYCTL_ASI_LIB", None, tried, |p| std::path::Path::new(p).is_file());
    }
    let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
    if tried.iter().all(|(n, e)| is_not_found(n, e)) {
        format!("{INSTALL_HINT} (tried {all})")
    } else {
        format!(
            "ZWO ASI SDK found but could not be loaded: {all}. This usually means the file is for another architecture, needs a library \
             that is not installed (libusb-1.0-0, libstdc++6), or is too old: when it is not the copy bundled with SkyCtl (/opt/skyctl/lib), \
             remove it or unset SKYCTL_ASI_LIB"
        )
    }
}

/// The path of the mapped library: from the process's memory map on Linux, else the name that was loaded.
fn loaded_path(name: &str) -> String {
    #[cfg(target_os = "linux")]
    if let Ok(maps) = std::fs::read_to_string("/proc/self/maps") {
        for line in maps.lines() {
            if let Some(path) = line.split_whitespace().nth(5) {
                if path.rsplit('/').next().is_some_and(|f| f.starts_with("libASICamera2")) {
                    return path.to_string();
                }
            }
        }
    }
    name.to_string()
}

impl RealSdk {
    fn load() -> std::result::Result<RealSdk, String> {
        Self::load_from(&candidate_names(std::env::var("SKYCTL_ASI_LIB").ok()))
    }

    fn load_from(names: &[String]) -> std::result::Result<RealSdk, String> {
        let mut tried: Vec<(String, String)> = Vec::new();
        for n in names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => return Self::bind(l, n),
                Err(e) => tried.push((n.clone(), e.to_string())),
            }
        }
        Err(load_error(&tried))
    }

    fn bind(lib: Library, name: &str) -> std::result::Result<RealSdk, String> {
        // optional: very old SDKs do not have it
        // SAFETY: the signature matches ASICamera2.h (`char* ASIGetSDKVersion()`).
        let version = unsafe { lib.get::<unsafe extern "C" fn() -> *const c_char>(b"ASIGetSDKVersion\0") }.ok().and_then(|f| {
            let p = unsafe { f() };
            // SAFETY: the SDK returns a pointer to a static NUL-terminated string.
            (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().trim().to_string()).filter(|v| !v.is_empty())
        });
        let path = loaded_path(name);
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match ASICamera2.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| {
                    format!(
                        "ZWO ASI SDK loaded from {path} but it has no function {} ({e}): the SDK is too old for this app (the one bundled with SkyCtl is current: remove the old copy or unset SKYCTL_ASI_LIB)",
                        $n
                    )
                })?
            };
        }
        Ok(RealSdk {
            num: sym!("ASIGetNumOfConnectedCameras", FnVoidInt),
            info: sym!("ASIGetCameraProperty", FnInfo),
            open: sym!("ASIOpenCamera", FnId),
            init: sym!("ASIInitCamera", FnId),
            close: sym!("ASICloseCamera", FnId),
            num_controls: sym!("ASIGetNumOfControls", FnNum),
            caps: sym!("ASIGetControlCaps", FnCaps),
            get: sym!("ASIGetControlValue", FnGet),
            set: sym!("ASISetControlValue", FnSet),
            roi: sym!("ASISetROIFormat", FnRoi),
            start_pos: sym!("ASISetStartPos", FnStart),
            start: sym!("ASIStartVideoCapture", FnId),
            stop: sym!("ASIStopVideoCapture", FnId),
            data: sym!("ASIGetVideoData", FnData),
            lock: Mutex::new(()),
            version,
            path: path.clone(),
            _lib: lib,
        })
    }
}

fn rc(c: c_int) -> std::result::Result<(), i32> {
    if c == ASI_SUCCESS { Ok(()) } else { Err(c) }
}

impl Sdk for RealSdk {
    fn num_cameras(&self) -> i32 {
        let _g = self.lock.lock();
        unsafe { (self.num)() }
    }
    fn property(&self, index: i32) -> std::result::Result<Prop, i32> {
        let _g = self.lock.lock();
        // SAFETY: RawInfo is plain old data; all-zero is valid.
        let mut i: RawInfo = unsafe { std::mem::zeroed() };
        rc(unsafe { (self.info)(&mut i, index) })?;
        Ok(Prop {
            name: cstr(&i.name),
            id: i.camera_id,
            max_w: i.max_width as i32,
            max_h: i.max_height as i32,
            is_color: i.is_color != 0,
            bayer: i.bayer,
            pixel_size_um: i.pixel_size,
            is_cooler: i.is_cooler != 0,
            bins: i.bins.iter().take_while(|b| **b > 0).map(|b| *b as u32).collect(),
        })
    }
    fn open(&self, id: i32) -> std::result::Result<(), i32> {
        let _g = self.lock.lock();
        rc(unsafe { (self.open)(id) })
    }
    fn init(&self, id: i32) -> std::result::Result<(), i32> {
        let _g = self.lock.lock();
        rc(unsafe { (self.init)(id) })
    }
    fn close(&self, id: i32) {
        let _g = self.lock.lock();
        unsafe { (self.close)(id) };
    }
    fn caps(&self, id: i32) -> std::result::Result<Vec<Caps>, i32> {
        let _g = self.lock.lock();
        let mut n: c_int = 0;
        rc(unsafe { (self.num_controls)(id, &mut n) })?;
        let mut v = Vec::new();
        for k in 0..n {
            let mut c: RawCaps = unsafe { std::mem::zeroed() };
            rc(unsafe { (self.caps)(id, k, &mut c) })?;
            v.push(Caps {
                control_type: c.control_type,
                min: c.min as i64,
                max: c.max as i64,
                default: c.default as i64,
                writable: c.writable != 0,
            });
        }
        Ok(v)
    }
    fn get_control(&self, id: i32, ctl: i32) -> std::result::Result<i64, i32> {
        let _g = self.lock.lock();
        let (mut v, mut auto): (c_long, c_int) = (0, 0);
        rc(unsafe { (self.get)(id, ctl, &mut v, &mut auto) })?;
        Ok(v as i64)
    }
    fn set_control(&self, id: i32, ctl: i32, v: i64) -> std::result::Result<(), i32> {
        let _g = self.lock.lock();
        rc(unsafe { (self.set)(id, ctl, v as c_long, 0) })
    }
    fn set_format(&self, id: i32, w: i32, h: i32, bin: i32, img: i32) -> std::result::Result<(), i32> {
        let _g = self.lock.lock();
        rc(unsafe { (self.roi)(id, w, h, bin, img) })
    }
    fn set_start_pos(&self, id: i32, x: i32, y: i32) -> std::result::Result<(), i32> {
        let _g = self.lock.lock();
        rc(unsafe { (self.start_pos)(id, x, y) })
    }
    fn start_video(&self, id: i32) -> std::result::Result<(), i32> {
        let _g = self.lock.lock();
        rc(unsafe { (self.start)(id) })
    }
    fn stop_video(&self, id: i32) {
        let _g = self.lock.lock();
        unsafe { (self.stop)(id) };
    }
    fn video_data(&self, id: i32, buf: &mut [u8], wait_ms: i32) -> std::result::Result<(), i32> {
        // Not under the global lock: this blocks for up to a full exposure.
        rc(unsafe { (self.data)(id, buf.as_mut_ptr(), buf.len() as c_long, wait_ms) })
    }
}

/// The loaded library (or the reason it could not be loaded), shared by all cameras.
fn sdk() -> std::result::Result<Arc<dyn Sdk>, String> {
    match real() {
        Ok(s) => Ok(s.clone() as Arc<dyn Sdk>),
        Err(e) => Err(e.clone()),
    }
}

// ------------------------------------------------------------------ driver

/// Can the ZWO SDK (libASICamera2) be loaded?
/// Why the ZWO SDK could not be loaded (the result of the first try is kept for the life of the process), or None when it loaded.
pub fn sdk_error() -> Option<String> { sdk().err() }


pub struct AsiDriver;

impl CameraDriver for AsiDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        match sdk() {
            Ok(s) => enumerate_with(&*s),
            Err(e) => {
                // Not an error for users without ZWO cameras: say it once, list nothing.
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| {
                    if zwo_usb_present() {
                        log::warn!("a ZWO device is plugged in but the ASI driver is disabled: {e}");
                    } else {
                        log::info!("ASI driver disabled: {e}");
                    }
                });
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        let s = sdk().map_err(Error::Camera)?;
        Ok(Box::new(open_with(s, id)?))
    }
}

fn info_of(p: &Prop) -> CameraInfo {
    CameraInfo { driver: DRIVER.into(), id: p.id.to_string(), name: p.name.clone() }
}

fn enumerate_with(s: &dyn Sdk) -> Result<Vec<CameraInfo>> {
    let n = s.num_cameras();
    let mut v = Vec::new();
    for i in 0..n {
        v.push(info_of(&s.property(i).map_err(|c| err("get camera property", c))?));
    }
    Ok(v)
}

fn open_with(s: Arc<dyn Sdk>, id: &str) -> Result<AsiCam> {
    let want: i32 = id.parse().map_err(|_| Error::Invalid(format!("camera id {id}")))?;
    let prop = (0..s.num_cameras())
        .filter_map(|i| s.property(i).ok())
        .find(|p| p.id == want)
        .ok_or_else(|| Error::NotFound(format!("ASI camera {id}")))?;
    s.open(want).map_err(|c| err("open (is another program using the camera?)", c))?;
    let setup = (|| {
        s.init(want).map_err(|c| err("init", c))?;
        s.set_format(want, prop.max_w, prop.max_h, 1, IMG_RAW16).map_err(|c| err("set format", c))?;
        let caps = s.caps(want).map_err(|c| err("controls", c))?;
        // Use the full USB bandwidth by default (the SDK default can throttle USB3 cameras).
        if let Some(b) = caps.iter().find(|c| c.control_type == ASI_BANDWIDTHOVERLOAD && c.writable) {
            let _ = s.set_control(want, ASI_BANDWIDTHOVERLOAD, b.max);
        }
        Ok(caps)
    })();
    match setup {
        Ok(caps) => {
            let roi = Roi { x: 0, y: 0, width: prop.max_w as u32, height: prop.max_h as u32 };
            Ok(AsiCam { sdk: s, prop, caps, bits16: true, streaming: false, roi, bin: 1 })
        }
        Err(e) => {
            s.close(want);
            Err(e)
        }
    }
}

struct AsiCam {
    sdk: Arc<dyn Sdk>,
    prop: Prop,
    caps: Vec<Caps>,
    bits16: bool,
    streaming: bool,
    /// The readout window now (the whole sensor until a region of interest is set).
    roi: Roi,
    /// Binning: the frame is the region (in sensor pixels) divided by this.
    bin: u32,
}

impl AsiCam {
    fn bayer_pattern(&self) -> Option<skyctl_core::BayerPattern> {
        use skyctl_core::BayerPattern as B;
        // A binned colour frame keeps its Bayer pattern: measured on an ASI533MC Pro, the four Bayer phases keep their own levels at every binning
        // and the noise of one pixel falls as 1/N, so the camera averages the N x N pixels of the SAME colour. Treating it as monochrome showed the
        // colour pattern as a fabric texture.
        if !self.prop.is_color {
            return None;
        }
        Some(match self.prop.bayer { 1 => B::Bggr, 2 => B::Grbg, 3 => B::Gbrg, _ => B::Rggb })
    }

    fn stop_stream(&mut self) {
        if self.streaming {
            self.sdk.stop_video(self.prop.id);
            self.streaming = false;
        }
    }
    fn cap(&self, ctl: i32) -> Option<&Caps> {
        self.caps.iter().find(|c| c.control_type == ctl)
    }
}

impl Drop for AsiCam {
    fn drop(&mut self) {
        self.stop_stream();
        self.sdk.close(self.prop.id);
    }
}

impl Camera for AsiCam {
    fn halt_stream(&mut self) { self.stop_stream() }
    fn bayer(&self) -> Option<skyctl_core::BayerPattern> { self.bayer_pattern() }

    fn info(&self) -> CameraInfo { info_of(&self.prop) }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let id = self.prop.id;
        let mut out = Vec::new();
        let mut add = |cid: &str, label: &str, ctl: i32, unit: Option<&str>, log: bool, this: &AsiCam| -> Result<()> {
            if let Some(c) = this.cap(ctl) {
                let v = this.sdk.get_control(id, ctl).map_err(|e| err(label, e))?;
                out.push(ControlDesc {
                    id: cid.into(), label: label.into(), min: c.min as f64, max: c.max as f64, step: 1.0,
                    value: v as f64, unit: unit.map(String::from), log,
                });
            }
            Ok(())
        };
        add(CTRL_EXPOSURE_US, "Exposure", ASI_EXPOSURE, Some("µs"), true, self)?;
        add(CTRL_GAIN, "Gain", ASI_GAIN, None, false, self)?;
        add(CTRL_OFFSET, "Offset", ASI_OFFSET, None, false, self)?;
        add(CTRL_USB_BANDWIDTH, "USB bandwidth", ASI_BANDWIDTHOVERLOAD, Some("%"), false, self)?;
        out.push(ControlDesc {
            id: CTRL_HIGH_BIT_DEPTH.into(), label: "16-bit output".into(), min: 0.0, max: 1.0, step: 1.0,
            value: self.bits16 as i32 as f64, unit: None, log: false,
        });
        Ok(out)
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        let ctl = match id {
            CTRL_EXPOSURE_US => ASI_EXPOSURE,
            CTRL_GAIN => ASI_GAIN,
            CTRL_OFFSET => ASI_OFFSET,
            CTRL_USB_BANDWIDTH => ASI_BANDWIDTHOVERLOAD,
            CTRL_HIGH_BIT_DEPTH => -1,
            _ => return Err(Error::Invalid(format!("unknown control {id}"))),
        };
        self.stop_stream(); // settings apply with the stream stopped; capture() restarts it
        let cid = self.prop.id;
        if ctl < 0 {
            let want16 = value >= 0.5;
            let img = if want16 { IMG_RAW16 } else { IMG_RAW8 };
            let b = self.bin.max(1);
            self.sdk.set_format(cid, (self.roi.width / b) as i32, (self.roi.height / b) as i32, b as i32, img).map_err(|c| err("set format", c))?;
            // setting the format re-centres the window: put it back where it was (the SDK counts the start position in binned pixels)
            self.sdk.set_start_pos(cid, (self.roi.x / b) as i32, (self.roi.y / b) as i32).map_err(|c| err("set start position", c))?;
            self.bits16 = want16;
            return Ok(());
        }
        let c = self.cap(ctl).ok_or_else(|| Error::Unsupported(format!("control {id} on this camera")))?;
        let v = (value.round() as i64).clamp(c.min, c.max);
        self.sdk.set_control(cid, ctl, v).map_err(|e| err(id, e))
    }

    fn sensor_size(&self) -> Option<(u32, u32)> { Some((self.prop.max_w as u32, self.prop.max_h as u32)) }

    fn roi_limits(&self) -> RoiLimits { let b = self.bin.max(1); RoiLimits { step_x: 2 * b, step_y: 2 * b, step_w: 8 * b, step_h: 8 * b, min_w: 64 * b, min_h: 64 * b } }

    fn binning_modes(&self) -> Vec<u32> {
        if self.prop.bins.is_empty() { vec![1] } else { self.prop.bins.clone() }
    }

    fn binning(&self) -> u32 { self.bin }

    fn set_binning(&mut self, bin: u32) -> Result<()> {
        if !self.binning_modes().contains(&bin) {
            return Err(Error::Invalid(format!("binning {bin} is not available on this camera (it takes {:?})", self.binning_modes())));
        }
        self.stop_stream();
        self.bin = bin;
        // the whole sensor at the new binning: width and height both a multiple of 8 (the SDK needs 8 and 2), so a square sensor stays square
        let (mw, mh) = (self.prop.max_w as u32, self.prop.max_h as u32);
        let (w, h) = (mw / bin / 8 * 8, mh / bin / 8 * 8);
        let cid = self.prop.id;
        let img = if self.bits16 { IMG_RAW16 } else { IMG_RAW8 };
        self.sdk.set_format(cid, w as i32, h as i32, bin as i32, img).map_err(|c| err("set binning", c))?;
        self.sdk.set_start_pos(cid, 0, 0).map_err(|c| err("set region position", c))?;
        self.roi = Roi { x: 0, y: 0, width: w * bin, height: h * bin };
        Ok(())
    }

    fn roi(&self) -> Option<Roi> { Some(self.roi) }

    /// The SDK wants a width that is a multiple of 8 and a height that is a multiple of 2, a window inside the sensor, and an even corner
    /// (an odd one would swap the colours of a one-shot-colour camera). `ASISetROIFormat` re-centres the window, so the corner is set after it.
    fn set_roi(&mut self, roi: Roi) -> Result<()> {
        let (mw, mh) = (self.prop.max_w as u32, self.prop.max_h as u32);
        // the region is in sensor pixels; the SDK takes the size of the binned frame and a start position in binned pixels
        let b = self.bin.max(1);
        let (w, h) = (roi.width / b / 8 * 8, roi.height / b / 2 * 2);
        let (x, y) = (roi.x / b / 2 * 2, roi.y / b / 2 * 2);
        if w == 0 || h == 0 || (x + w) * b > mw || (y + h) * b > mh {
            return Err(Error::Invalid("region outside the sensor".into()));
        }
        self.stop_stream();
        let cid = self.prop.id;
        let img = if self.bits16 { IMG_RAW16 } else { IMG_RAW8 };
        self.sdk.set_format(cid, w as i32, h as i32, b as i32, img).map_err(|c| err("set region size", c))?;
        self.sdk.set_start_pos(cid, x as i32, y as i32).map_err(|c| err("set region position", c))?;
        self.roi = Roi { x: x * b, y: y * b, width: w * b, height: h * b };
        Ok(())
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        let b = self.bin.max(1) as usize;
        let (w, h) = (self.roi.width as usize / b, self.roi.height as usize / b);
        let (pf, bpp) = if self.bits16 { (PixelFormat::Mono16, 2) } else { (PixelFormat::Mono8, 1) };
        if !self.streaming {
            self.sdk.start_video(self.prop.id).map_err(|c| err("start video capture", c))?;
            self.streaming = true;
        }
        let mut buf = vec![0u8; w * h * bpp];
        match self.sdk.video_data(self.prop.id, &mut buf, timeout.as_millis().min(i32::MAX as u128) as i32) {
            Ok(()) => {
                let mut f = Frame::new(w as u32, h as u32, pf, buf);
                f.bayer = self.bayer_pattern();
                Ok(f)
            }
            // the exposure is still running (a long one outlasts the wait): not a failure, the stream stays armed
            Err(c) if c == ASI_ERROR_TIMEOUT => Err(Error::Timeout),
            Err(c) => {
                self.stop_stream(); // re-arm on the next call
                Err(err("get video data", c))
            }
        }
    }

    fn temperature_c(&mut self) -> Option<f64> {
        self.cap(ASI_TEMPERATURE)?;
        // The SDK reports ten times the temperature.
        self.sdk.get_control(self.prop.id, ASI_TEMPERATURE).ok().map(|v| v as f64 / 10.0)
    }

    fn pixel_size_um(&self) -> Option<f64> {
        (self.prop.pixel_size_um > 0.0).then_some(self.prop.pixel_size_um)
    }

    /// Only a camera that says it is cooled (`IsCoolerCam`) and offers a writable cooler switch has one. The fan and the anti-dew heater
    /// appear only where the SDK lists them. Reading never touches the stream.
    fn cooler(&mut self) -> Option<CoolerStatus> {
        if !self.prop.is_cooler || !self.cap(ASI_COOLER_ON).is_some_and(|c| c.writable) {
            return None;
        }
        let id = self.prop.id;
        let get = |ctl: i32| self.sdk.get_control(id, ctl).ok();
        let target = self.cap(ASI_TARGET_TEMP);
        let flag = |ctl: i32| self.cap(ctl).and_then(|_| get(ctl)).map(|v| v != 0);
        Some(CoolerStatus {
            on: get(ASI_COOLER_ON).is_some_and(|v| v != 0),
            target_c: target.and_then(|_| get(ASI_TARGET_TEMP)).map(|v| v as f64),
            target_min_c: target.map(|c| c.min as f64),
            target_max_c: target.map(|c| c.max as f64),
            power_pct: self.cap(ASI_COOLER_POWER_PERC).and_then(|_| get(ASI_COOLER_POWER_PERC)).map(|v| v as f64),
            fan: flag(ASI_FAN_ON),
            heater: flag(ASI_ANTI_DEW_HEATER),
        })
    }

    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        if self.cooler().is_none() {
            return Err(Error::Unsupported("cooler on this camera".into()));
        }
        let id = self.prop.id;
        // validate everything before changing anything
        let target = match req.target_c {
            Some(t) => {
                let c = self.cap(ASI_TARGET_TEMP).filter(|c| c.writable).ok_or_else(|| Error::Unsupported("target temperature on this camera".into()))?;
                Some((t.round() as i64).clamp(c.min, c.max))
            }
            None => None,
        };
        for (want, ctl, what) in [(req.fan, ASI_FAN_ON, "fan"), (req.heater, ASI_ANTI_DEW_HEATER, "anti-dew heater")] {
            if want.is_some() && !self.cap(ctl).is_some_and(|c| c.writable) {
                return Err(Error::Unsupported(format!("{what} on this camera")));
            }
        }
        // the target first, so a cooler switched on does not first chase an old target
        if let Some(t) = target {
            self.sdk.set_control(id, ASI_TARGET_TEMP, t).map_err(|e| err("target temperature", e))?;
        }
        if let Some(on) = req.on {
            self.sdk.set_control(id, ASI_COOLER_ON, on as i64).map_err(|e| err("cooler", e))?;
        }
        if let Some(f) = req.fan {
            self.sdk.set_control(id, ASI_FAN_ON, f as i64).map_err(|e| err("fan", e))?;
        }
        if let Some(h) = req.heater {
            self.sdk.set_control(id, ASI_ANTI_DEW_HEATER, h as i64).map_err(|e| err("anti-dew heater", e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        state: Mutex<FakeState>,
        color: bool,
        big: bool,
        cooled: bool,
    }
    #[derive(Default)]
    struct FakeState {
        values: HashMap<i32, i64>,
        img: i32,
        streaming: bool,
        starts: u32,
        closed: bool,
        fail_open: bool,
        fail_data: Option<i32>,
        window: (i32, i32, i32, i32),
    }
    impl Sdk for Fake {
        fn num_cameras(&self) -> i32 { 1 }
        fn property(&self, i: i32) -> std::result::Result<Prop, i32> {
            if i != 0 { return Err(1); }
            let (max_w, max_h) = if self.big { (64, 32) } else { (4, 2) };
            Ok(Prop { name: "ZWO ASI174MM Mini".into(), id: 0, max_w, max_h, is_color: self.color, bayer: 0, pixel_size_um: 5.86, is_cooler: self.cooled, bins: vec![1, 2] })
        }
        fn open(&self, _: i32) -> std::result::Result<(), i32> {
            if self.state.lock().unwrap().fail_open { Err(5) } else { Ok(()) }
        }
        fn init(&self, _: i32) -> std::result::Result<(), i32> { Ok(()) }
        fn close(&self, _: i32) { self.state.lock().unwrap().closed = true; }
        fn caps(&self, _: i32) -> std::result::Result<Vec<Caps>, i32> {
            let c = |t, min, max, writable| Caps { control_type: t, min, max, default: min, writable };
            let mut v = vec![c(ASI_GAIN, 0, 510, true), c(ASI_EXPOSURE, 32, 2_000_000_000, true), c(ASI_OFFSET, 0, 80, true),
                    c(ASI_BANDWIDTHOVERLOAD, 40, 100, true), c(ASI_TEMPERATURE, -500, 1000, false)];
            if self.cooled {
                v.extend([c(ASI_COOLER_POWER_PERC, 0, 100, false), c(ASI_TARGET_TEMP, -40, 30, true), c(ASI_COOLER_ON, 0, 1, true),
                          c(ASI_FAN_ON, 0, 1, true), c(ASI_ANTI_DEW_HEATER, 0, 1, true)]);
            }
            Ok(v)
        }
        fn get_control(&self, _: i32, ctl: i32) -> std::result::Result<i64, i32> {
            Ok(*self.state.lock().unwrap().values.get(&ctl).unwrap_or(&if ctl == ASI_TEMPERATURE { 253 } else { 7 }))
        }
        fn set_control(&self, _: i32, ctl: i32, v: i64) -> std::result::Result<(), i32> {
            self.state.lock().unwrap().values.insert(ctl, v);
            Ok(())
        }
        fn set_format(&self, _: i32, w: i32, h: i32, _bin: i32, img: i32) -> std::result::Result<(), i32> {
            let mut s = self.state.lock().unwrap();
            if s.streaming { return Err(12); }
            s.img = img;
            s.window = (0, 0, w, h); // the real library centres the window here
            Ok(())
        }
        fn set_start_pos(&self, _: i32, x: i32, y: i32) -> std::result::Result<(), i32> {
            let mut s = self.state.lock().unwrap();
            if s.streaming { return Err(12); }
            s.window.0 = x;
            s.window.1 = y;
            Ok(())
        }
        fn start_video(&self, _: i32) -> std::result::Result<(), i32> {
            let mut s = self.state.lock().unwrap();
            s.streaming = true;
            s.starts += 1;
            Ok(())
        }
        fn stop_video(&self, _: i32) { self.state.lock().unwrap().streaming = false; }
        fn video_data(&self, _: i32, buf: &mut [u8], _: i32) -> std::result::Result<(), i32> {
            let s = self.state.lock().unwrap();
            if let Some(c) = s.fail_data { return Err(c); }
            for (i, b) in buf.iter_mut().enumerate() { *b = i as u8; }
            Ok(())
        }
    }

    fn cam(f: &Arc<Fake>) -> AsiCam { open_with(f.clone() as Arc<dyn Sdk>, "0").unwrap() }

    #[test]
    fn enumerates_and_reports_pixel_size() {
        let f = Arc::new(Fake::default());
        let l = enumerate_with(&*f).unwrap();
        assert_eq!((l[0].driver.as_str(), l[0].id.as_str()), ("asi", "0"));
        assert_eq!(cam(&f).pixel_size_um(), Some(5.86));
    }

    #[test]
    fn controls_use_standard_ids_and_ranges() {
        let f = Arc::new(Fake::default());
        let c = cam(&f).controls().unwrap();
        let ids: Vec<&str> = c.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, [CTRL_EXPOSURE_US, CTRL_GAIN, CTRL_OFFSET, CTRL_USB_BANDWIDTH, CTRL_HIGH_BIT_DEPTH]);
        assert_eq!(c[0].max, 2_000_000_000.0);
        assert_eq!(c[4].value, 1.0); // opens in 16-bit
        // bandwidth raised to the maximum on open
        assert_eq!(f.state.lock().unwrap().values[&ASI_BANDWIDTHOVERLOAD], 100);
    }

    #[test]
    fn set_control_clamps_and_rejects_unknown() {
        let f = Arc::new(Fake::default());
        let mut c = cam(&f);
        c.set_control(CTRL_GAIN, 9999.0).unwrap();
        assert_eq!(f.state.lock().unwrap().values[&ASI_GAIN], 510);
        assert!(matches!(c.set_control("bogus", 1.0), Err(Error::Invalid(_))));
    }

    #[test]
    fn capture_formats_and_streams_once() {
        let f = Arc::new(Fake::default());
        let mut c = cam(&f);
        let t = Duration::from_millis(10);
        let fr = c.capture(t).unwrap();
        assert_eq!((fr.width, fr.height, fr.format), (4, 2, PixelFormat::Mono16));
        assert_eq!(fr.data.len(), 16);
        c.capture(t).unwrap();
        assert_eq!(f.state.lock().unwrap().starts, 1); // armed once
        // a setting change stops the stream (format change would fail while streaming) and re-arms
        c.set_control(CTRL_HIGH_BIT_DEPTH, 0.0).unwrap();
        let fr = c.capture(t).unwrap();
        assert_eq!((fr.format, fr.data.len()), (PixelFormat::Mono8, 8));
        assert_eq!(f.state.lock().unwrap().starts, 2);
    }

    #[test]
    fn a_square_sensor_stays_square_under_every_binning() {
        let f = Arc::new(Fake { big: true, ..Default::default() });
        let c = cam(&f);
        let (mw, mh) = c.sensor_size().unwrap();
        // the rule used for the whole sensor at a binning: width and height on the same step of 8
        for bin in [1u32, 2, 3, 4] {
            let (w, h) = (mw / bin / 8 * 8, mh / bin / 8 * 8);
            assert!(w > 0 && h > 0);
            if mw == mh { assert_eq!(w, h, "bin {bin}"); }
        }
        assert_eq!((3008u32 / 3 / 8 * 8, 3008u32 / 3 / 8 * 8), (1000, 1000));
    }

    #[test]
    fn a_region_of_interest_is_read_out_and_survives_a_change_of_bit_depth() {
        let f = Arc::new(Fake { big: true, ..Default::default() });
        let mut c = cam(&f);
        assert_eq!(c.sensor_size(), Some((64, 32)));
        assert_eq!(c.roi(), Some(Roi { x: 0, y: 0, width: 64, height: 32 }));
        // the size is rounded down to what the SDK takes (width x8, height x2), the corner to even numbers
        c.set_roi(Roi { x: 13, y: 7, width: 30, height: 15 }).unwrap();
        assert_eq!(c.roi(), Some(Roi { x: 12, y: 6, width: 24, height: 14 }));
        assert_eq!(f.state.lock().unwrap().window, (12, 6, 24, 14));
        let fr = c.capture(Duration::from_millis(5)).unwrap();
        assert_eq!((fr.width, fr.height, fr.data.len()), (24, 14, 24 * 14 * 2));
        // 8-bit again: the window stays where it was (the SDK re-centres it on every format call)
        c.set_control(CTRL_HIGH_BIT_DEPTH, 0.0).unwrap();
        assert_eq!(f.state.lock().unwrap().window, (12, 6, 24, 14));
        assert_eq!(c.capture(Duration::from_millis(5)).unwrap().data.len(), 24 * 14);
        // outside the sensor, or empty
        assert!(c.set_roi(Roi { x: 60, y: 0, width: 24, height: 14 }).is_err());
        assert!(c.set_roi(Roi { x: 0, y: 0, width: 4, height: 14 }).is_err());
        // back to the whole sensor
        c.set_roi(Roi { x: 0, y: 0, width: 64, height: 32 }).unwrap();
        assert_eq!(c.capture(Duration::from_millis(5)).unwrap().width, 64);
    }

    #[test]
    fn binning_divides_the_frame_keeps_regions_in_sensor_pixels_and_refuses_what_the_camera_does_not_list() {
        let f = Arc::new(Fake { big: true, ..Default::default() });
        let mut c = cam(&f);
        assert_eq!((c.binning(), c.binning_modes()), (1, vec![1, 2]));
        c.set_binning(2).unwrap();
        // the whole sensor again: 64 x 32 sensor pixels is a 32 x 16 frame
        assert_eq!(c.roi(), Some(Roi { x: 0, y: 0, width: 64, height: 32 }));
        assert_eq!(f.state.lock().unwrap().window, (0, 0, 32, 16));
        let fr = c.capture(Duration::from_millis(5)).unwrap();
        assert_eq!((fr.width, fr.height, fr.data.len()), (32, 16, 32 * 16 * 2));
        assert_eq!(c.roi_limits().step_w, 16);
        // a region in sensor pixels: the frame is half of it, the start position is in binned pixels
        c.set_roi(Roi { x: 16, y: 8, width: 32, height: 16 }).unwrap();
        assert_eq!(c.roi(), Some(Roi { x: 16, y: 8, width: 32, height: 16 }));
        assert_eq!(f.state.lock().unwrap().window, (8, 4, 16, 8));
        assert_eq!(c.capture(Duration::from_millis(5)).unwrap().width, 16);
        // not a binning the camera lists
        assert!(c.set_binning(3).is_err() && c.binning() == 2);
        c.set_binning(1).unwrap();
        assert_eq!(c.capture(Duration::from_millis(5)).unwrap().width, 64);
    }

    #[test]
    fn timeout_keeps_stream_other_errors_rearm() {
        let f = Arc::new(Fake::default());
        let mut c = cam(&f);
        f.state.lock().unwrap().fail_data = Some(ASI_ERROR_TIMEOUT);
        assert!(matches!(c.capture(Duration::from_millis(1)), Err(Error::Timeout)), "a timeout is the exposure still running");
        assert!(f.state.lock().unwrap().streaming);
        f.state.lock().unwrap().fail_data = Some(5);
        assert!(c.capture(Duration::from_millis(1)).is_err());
        assert!(!f.state.lock().unwrap().streaming);
    }

    #[test]
    fn temperature_is_tenths_of_a_degree() {
        let f = Arc::new(Fake::default());
        assert_eq!(cam(&f).temperature_c(), Some(25.3));
    }

    #[test]
    fn control_numbers_match_the_sdk_header() {
        // ASICamera2.h counts: GAIN 0, EXPOSURE 1, GAMMA 2, WB_R 3, WB_B 4, OFFSET 5, BANDWIDTHOVERLOAD 6, OVERCLOCK 7, TEMPERATURE 8,
        // FLIP 9, AUTO_MAX_GAIN 10, AUTO_MAX_EXP 11, AUTO_TARGET_BRIGHTNESS 12, HARDWARE_BIN 13, HIGH_SPEED_MODE 14, COOLER_POWER_PERC 15,
        // TARGET_TEMP 16, COOLER_ON 17, MONO_BIN 18, FAN_ON 19, PATTERN_ADJUST 20, ANTI_DEW_HEATER 21
        assert_eq!([ASI_TEMPERATURE, ASI_COOLER_POWER_PERC, ASI_TARGET_TEMP, ASI_COOLER_ON, ASI_FAN_ON, ASI_ANTI_DEW_HEATER], [8, 15, 16, 17, 19, 21]);
    }

    #[test]
    fn an_uncooled_camera_has_no_cooler() {
        let f = Arc::new(Fake::default());
        let mut c = cam(&f);
        assert_eq!(c.cooler(), None);
        assert!(matches!(c.set_cooler(&CoolerRequest { on: Some(true), ..Default::default() }), Err(Error::Unsupported(_))));
        // the cooler controls do not leak into the control list
        assert_eq!(c.controls().unwrap().len(), 5);
    }

    #[test]
    fn a_cooled_camera_reports_and_sets_the_cooler() {
        let f = Arc::new(Fake { cooled: true, ..Default::default() });
        let mut c = cam(&f);
        {
            let mut s = f.state.lock().unwrap();
            s.values.insert(ASI_TARGET_TEMP, -10);
            s.values.insert(ASI_COOLER_POWER_PERC, 42);
            s.values.insert(ASI_COOLER_ON, 0);
        }
        let st = c.cooler().unwrap();
        assert_eq!((st.on, st.target_c, st.power_pct, st.fan, st.heater), (false, Some(-10.0), Some(42.0), Some(true), Some(true)));
        assert_eq!((st.target_min_c, st.target_max_c), (Some(-40.0), Some(30.0)));
        // the target is clamped to the range and sent as whole degrees, not times ten
        c.set_cooler(&CoolerRequest { on: Some(true), target_c: Some(-55.4), fan: Some(false), heater: Some(true) }).unwrap();
        {
            let s = f.state.lock().unwrap();
            assert_eq!((s.values[&ASI_TARGET_TEMP], s.values[&ASI_COOLER_ON], s.values[&ASI_FAN_ON], s.values[&ASI_ANTI_DEW_HEATER]), (-40, 1, 0, 1));
        }
        assert!(c.cooler().unwrap().on);
        c.set_cooler(&CoolerRequest { target_c: Some(-12.6), ..Default::default() }).unwrap();
        assert_eq!(f.state.lock().unwrap().values[&ASI_TARGET_TEMP], -13);
        // changing the cooler does not interrupt a running stream
        c.capture(Duration::from_millis(5)).unwrap();
        c.set_cooler(&CoolerRequest { on: Some(false), ..Default::default() }).unwrap();
        assert!(f.state.lock().unwrap().streaming);
        // it does not show among the ordinary controls
        assert_eq!(c.controls().unwrap().len(), 5);
    }

    #[test]
    fn open_errors_and_close_on_drop() {
        let f = Arc::new(Fake::default());
        assert!(matches!(open_with(f.clone(), "x"), Err(Error::Invalid(_))));
        assert!(matches!(open_with(f.clone(), "3"), Err(Error::NotFound(_))));
        f.state.lock().unwrap().fail_open = true;
        assert!(open_with(f.clone(), "0").is_err());
        f.state.lock().unwrap().fail_open = false;
        drop(cam(&f));
        assert!(f.state.lock().unwrap().closed);
        let colour = Arc::new(Fake { color: true, ..Default::default() });
        let mut c = open_with(colour, "0").unwrap();
        assert_eq!(c.bayer(), Some(skyctl_core::BayerPattern::Rggb));
        assert_eq!(c.capture(Duration::from_secs(1)).unwrap().bayer, Some(skyctl_core::BayerPattern::Rggb));
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_override_leads_and_the_dll_is_looked_for_beside_the_app() {
        let d = std::env::temp_dir().join(format!("skyctl-dll-asi-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("ASICamera2.dll"), b"x").unwrap();
        let c = candidates_in(Some("over.dll".into()), &[d.clone()]);
        assert_eq!(c, vec!["over.dll".to_string(), d.join("ASICamera2.dll").to_string_lossy().into_owned(), "ASICamera2.dll".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(not(windows))] // pins the Unix library names, the Unix loader's words and the Linux install hint
    #[test]
    fn linux_never_tries_the_dylib() {
        let n = candidate_names(Some("/x/override.so".into()));
        assert_eq!(n[0], "/x/override.so");
        assert_eq!(n.iter().any(|n| n.ends_with(".dylib")), cfg!(target_os = "macos"));
        assert!(n.iter().any(|n| n == "libASICamera2.so") && n.iter().any(|n| n == "libASICamera2.so.1"));
    }

    #[cfg(not(windows))] // pins the Unix library names, the Unix loader's words and the Linux install hint
    #[test]
    fn the_search_order_is_override_then_bundled_then_system() {
        let d = std::env::temp_dir().join(format!("rf-asi-bundled-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("libASICamera2.so"), b"x").unwrap();
        let bundled = d.join("libASICamera2.so").to_string_lossy().into_owned();
        let n = candidates_in(Some("/x/override.so".into()), &[d.clone()]);
        assert_eq!(&n[..2], &["/x/override.so".to_string(), bundled.clone()]);
        assert!(n[2..].iter().all(|x| !x.contains('/')), "system names come last: {n:?}");
        // without an override the bundled copy leads; without the file the system names alone remain
        assert_eq!(candidates_in(None, &[d.clone()])[0], bundled);
        assert!(candidates_in(None, &[std::path::PathBuf::from("/nonexistent")]).iter().all(|x| !x.contains('/')));
        // the library that is in the bundled folder is loaded in preference to a loadable one of the system: a bad bundled file is reported with its path
        let e = RealSdk::load_from(&candidates_in(None, &[d.clone()])[..1]).err().unwrap();
        assert!(e.contains(&bundled) && e.contains("could not be loaded"), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(not(windows))] // pins the Linux wording; Windows' is tested in skyctl_core::vendorlib
    #[test]
    fn every_candidates_error_is_reported() {
        let dir = std::env::temp_dir().join(format!("rf-asi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("libASICamera2.so");
        std::fs::write(&bad, b"this is not an ELF file").unwrap();
        let (bad, gone) = (bad.to_string_lossy().to_string(), dir.join("nothing.so").to_string_lossy().to_string());
        let e = RealSdk::load_from(&[gone.clone(), bad.clone()]).err().unwrap();
        // found but not loadable: no install hint, both candidates with the loader's words, and what it usually means
        assert!(e.contains("found but could not be loaded"), "{e}");
        assert!(e.contains(&format!("{gone}: ")) && e.contains(&format!("{bad}: ")), "{e}");
        assert!(e.contains("unset SKYCTL_ASI_LIB"), "{e}");
        assert!(!e.contains("sudo apt install"), "{e}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(not(windows))] // pins the Unix library names, the Unix loader's words and the Linux install hint
    #[test]
    fn not_found_at_all_is_the_install_hint() {
        let e = RealSdk::load_from(&["/nonexistent/a.so".into(), "/nonexistent/b.so".into()]).err().unwrap();
        assert!(e.contains("ships") && e.contains("SKYCTL_ASI_LIB"), "{e}"); // "ships with SkyCtl" on Linux, "SkyCtl ships it" elsewhere
        // the apt hint is for Linux only: elsewhere the library is bundled in the app and the hint says to reinstall
        assert_eq!(e.contains("sudo apt install libasi"), cfg!(target_os = "linux"), "{e}");
        assert_eq!(e.contains("Reinstall SkyCtl"), !cfg!(target_os = "linux"), "{e}");
        assert!(e.contains("/nonexistent/a.so: ") && e.contains("/nonexistent/b.so: "), "{e}");
        // a missing dependency names the dependency, not the file: that is "found"
        assert!(!is_not_found("libASICamera2.so", "libusb-1.0.so.0: cannot open shared object file: No such file or directory"));
        assert!(!is_not_found("libASICamera2.so", "libASICamera2.so: wrong ELF class: ELFCLASS32"));
        assert!(is_not_found("libASICamera2.so", "libASICamera2.so: cannot open shared object file: No such file or directory"));
    }

    #[cfg(not(windows))] // pins the Unix library names, the Unix loader's words and the Linux install hint
    #[test]
    fn missing_library_is_friendly() {
        std::env::set_var("SKYCTL_ASI_LIB", "/nonexistent/libASICamera2.so");
        // On a machine with libasi this succeeds; otherwise the message must carry the install hint.
        if let Err(e) = AsiDriver.open("0") {
            let e = e.to_string();
            assert_eq!(e.contains("sudo apt install libasi"), cfg!(target_os = "linux"), "{e}");
            assert_eq!(e.contains("Reinstall SkyCtl"), !cfg!(target_os = "linux"), "{e}");
        }
        assert!(AsiDriver.enumerate().is_ok());
    }
}
