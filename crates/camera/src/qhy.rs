//! QHY cameras through the vendor library `libqhyccd`, loaded at run time (ADR 0055). **Never run on a real QHY camera**: written from the SDK 26.07.28 header
//! (`vendor/qhy/include/`), QHY's own samples and INDI's `indi-qhy` driver (behaviour only), and tested against a fake library (`tests/qhy_fake_library.rs`).
//!
//! Like the other vendor drivers the library is opened with `dlopen` (via `libloading`), never linked: the build works with no SDK and a missing one gives a
//! friendly error. The `.deb` ships `libqhyccd.so` in `/opt/skyctl/lib` (ADR 0043 and 0054). Search order, first hit wins: `SKYCTL_QHY_LIB` (a full path), the
//! bundled copy, then the system's names (QHY's own `install.sh` puts `libqhyccd.so.20` in `/usr/local/lib`, INDI's `libqhy` package in `/usr/lib/<triplet>`).
//!
//! What sets QHY apart, and what this file does about it:
//!
//! * **Firmware.** A QHY USB camera starts as a blank loader (USB vendor 1618, a loader product id) and shows up as a camera only after a firmware image is
//!   uploaded. `OSXInitQHYCCDFirmware(folder)` of the library does that from our process (the name is misleading: the code uses libusb and runs on Linux), so
//!   [`ensure_ready`] calls it when a loader is on the bus and fewer cameras are listed than loaders. The firmware folder is the package's `qhy-firmware`, else
//!   the system's `/lib/firmware/qhy`. A udev rule with `fxload` is the fallback for a model where this does not work (docs/reference/hardware.md).
//! * **A cooler that may start by itself.** QHY's library has a setting (`disable_auto_cooler` in its `qhyccd.ini`, default `false`) about a cooler the SDK may
//!   handle on its own after connecting. SkyCtl leaves the library's default behaviour alone (the owner's decision of 2026-12-14, ADR 0055): it ships no
//!   `qhyccd.ini` and starts the library normally. The driver writes no cooler parameter on open, and after every open it READS the
//!   cooler state and logs it ([`open_report`]), so a tester can say what the default does. The cooler is controlled ONLY when the USER turns it on or sets a target
//!   in the app (stage B): the driver then writes the user's target (`CONTROL_COOLER`) and re-sends THAT target about once a second while the user has the cooler on (the SDK's
//!   regulation loop needs it; the engine's loop, the capture waits and the temperature read do it, no thread), sends it again after a re-initialisation ONLY IF the user
//!   has the cooler on, and switches it off at once (`CONTROL_MANULPWM` 0) when the user says so (ADR 0055, addendum).
//! * **Call order.** The stream mode and the read mode are set BEFORE `InitQHYCCD`, and `InitQHYCCD` resets every parameter, so a change of mode re-applies all of them.
//!
//! Capture: live (streaming) mode for exposures up to one second, single-frame mode above (the mode is set before `InitQHYCCD`, so crossing the limit re-initialises
//! the camera). Changing a setting stops the stream first; the next `capture` re-arms (as the ZWO driver does, ADR 0014: no frame with stale settings).
//! Stage A (ADR 0055) was the uncooled planetary cameras; stage B adds the user's cooler control, the read modes and the wheel on the camera's own port.

use libloading::Library;
use skyctl_core::camera::*;
use skyctl_core::{BayerPattern, Error, Frame, PixelFormat, Result};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod wheel;
pub use wheel::QhyWheelDriver;
use std::time::{Duration, Instant};

const DRIVER: &str = "qhy";
/// USB vendor id of QHY's cameras, in the loader state and as cameras.
pub const QHY_USB_VENDOR: u16 = 0x1618;

const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "QHY SDK (libqhyccd) not found. The SkyCtl package ships it in /opt/skyctl/lib (a package built without it, a developer build or another CPU architecture has none): \
install INDI's libqhy package (on Ubuntu: sudo add-apt-repository ppa:mutlaqja/ppa && sudo apt install libqhy), or download QHY's SDK for Linux (qhyccd.com, Downloads), copy its libqhyccd.so.20 for this computer \
to /usr/local/lib and run sudo ldconfig, or set SKYCTL_QHY_LIB to the full path of the file, then restart the app: sudo systemctl restart skyctl. Do NOT run the install.sh of QHY's SDK (it replaces the system's fxload)" } else { "QHY SDK (libqhyccd) not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture QHY's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_QHY_LIB to the full path of the library, then restart SkyCtl." };

const OK: u32 = 0;
const ERR: u32 = 0xFFFF_FFFF;

/// `CONTROL_ID` of `qhyccdstruct.h` (SDK 26.07.28), numbered by position: a test reads the vendored header and checks every one.
pub(crate) mod ctl {
    pub const GAIN: i32 = 6;
    pub const OFFSET: i32 = 7;
    pub const EXPOSURE: i32 = 8;
    pub const SPEED: i32 = 9;
    pub const TRANSFERBIT: i32 = 10;
    pub const USBTRAFFIC: i32 = 12;
    pub const CURTEMP: i32 = 14;
    pub const CURPWM: i32 = 15;
    pub const MANULPWM: i32 = 16;
    pub const COOLER: i32 = 18;
    pub const CFWPORT: i32 = 17;
    pub const CAM_COLOR: i32 = 20;
    pub const CAM_BIN1X1MODE: i32 = 21;
    pub const CAM_BIN2X2MODE: i32 = 22;
    pub const CAM_BIN3X3MODE: i32 = 23;
    pub const CAM_BIN4X4MODE: i32 = 24;
    pub const CAM_8BITS: i32 = 34;
    pub const CAM_16BITS: i32 = 35;
    pub const CFWSLOTSNUM: i32 = 44;
    pub const OUTPUT_ACTUAL_BITS: i32 = 55;
    pub const OUTPUT_ALIGNMENT: i32 = 56;
    pub const CAM_BIN6X6MODE: i32 = 75;
    pub const CAM_BIN8X8MODE: i32 = 76;
    pub const HEATINGBOARD: i32 = 94;
}

const CTRL_USB_TRAFFIC: &str = "usb_traffic";
const CTRL_USB_SPEED: &str = "usb_speed";

/// The SDK's cooler regulation loop is in the library and wants a call about once a second (QHY's temperature manual). The call is the USER's own target, re-sent only
/// while the user has the cooler on in the app (ADR 0055, addendum: the keep-alive is not the app changing the cooler).
const COOLER_KEEPALIVE: Duration = Duration::from_secs(1);
/// The range of the cooler target when the SDK does not say (an ASSUMPTION: QHY's cooled cameras cool about 30 to 45 degrees below the air). A range the SDK reports is
/// used instead, within `COOLER_RANGE_LIMITS`.
const COOLER_RANGE_FALLBACK: (f64, f64) = (-50.0, 30.0);
const COOLER_RANGE_LIMITS: (f64, f64) = (-100.0, 50.0);

/// Live mode up to this exposure, single-frame mode above.
const LIVE_MAX_EXPOSURE_US: f64 = 1_000_000.0;

/// USB product ids of the loader state (the camera has no firmware yet), from the `fxload` rules of QHY's `85-qhyccd.rules` (SDK 26.07.28, vendor 1618).
pub(crate) const LOADER_IDS: [u16; 104] = [
    0x0174, 0x0178, 0x0185, 0x0200, 0x0224, 0x0259, 0x0290, 0x0334, 0x0342, 0x0344, 0x0410, 0x0412, 0x0415, 0x0432, 0x0462, 0x0482, 0x0485, 0x0568, 0x0585, 0x0587, 0x0662, 0x0678, 0x0715,
    0x0768, 0x0901, 0x0920, 0x0930, 0x0940, 0x1000, 0x1002, 0x1110, 0x1200, 0x1500, 0x1600, 0x1610, 0x1620, 0x1622, 0x1630, 0x1632, 0x1650, 0x1670, 0x2020, 0x2850, 0x2950, 0x296c, 0x4022,
    0x4040, 0x4042, 0x4200, 0x4202, 0x6000, 0x6002, 0x6004, 0x6060, 0x6062, 0x6740, 0x6940, 0x6952, 0x8140, 0x8300, 0x8310, 0x8320, 0x8322, 0x9000, 0x9701, 0xa814, 0xb285, 0xb618, 0xc128,
    0xc12a, 0xc163, 0xc165, 0xc167, 0xc174, 0xc178, 0xc183, 0xc192, 0xc224, 0xc247, 0xc253, 0xc268, 0xc26c, 0xc290, 0xc294, 0xc296, 0xc367, 0xc369, 0xc413, 0xc461, 0xc487, 0xc492, 0xc530,
    0xc533, 0xc550, 0xc585, 0xc600, 0xc661, 0xc676, 0xc811, 0xc990, 0xc992, 0xd183, 0xd991, 0xe991,
];

// ------------------------------------------------------------------ pure helpers (tested without a library)

/// The colour pattern of `IsQHYCCDControlAvailable(CAM_COLOR)`: `BAYER_ID` of `qhyccdstruct.h` (GB = 1, GR, BG, RG), anything else is a mono camera.
pub(crate) fn bayer_from_id(id: u32) -> Option<BayerPattern> {
    match id {
        1 => Some(BayerPattern::Gbrg),
        2 => Some(BayerPattern::Grbg),
        3 => Some(BayerPattern::Bggr),
        4 => Some(BayerPattern::Rggb),
        _ => None,
    }
}

/// The multiples a region must have, in sensor pixels, at binning `bin`: the SDK takes it in BINNED pixels (INDI divides by the bin), and the app's rule is an even
/// corner, an even height and a width that is a multiple of 4 binned pixels, at least 64 x 64 binned (a conservative guess until a camera shows what it takes).
pub(crate) fn roi_limits_for(bin: u32) -> RoiLimits {
    let b = bin.max(1);
    RoiLimits { step_x: 2 * b, step_y: 2 * b, step_w: 4 * b, step_h: 2 * b, min_w: 64 * b, min_h: 64 * b }
}

/// The whole sensor as a region the camera takes at `bin` (rounded down to the steps).
pub(crate) fn full_roi(sensor: (u32, u32), bin: u32) -> Roi {
    let lim = roi_limits_for(bin);
    Roi { x: 0, y: 0, width: sensor.0 / lim.step_w * lim.step_w, height: sensor.1 / lim.step_h * lim.step_h }
}

/// `SetQHYCCDResolution` takes x, y, width and height in binned pixels.
pub(crate) fn binned_region(roi: Roi, bin: u32) -> (u32, u32, u32, u32) {
    let b = bin.max(1);
    (roi.x / b, roi.y / b, roi.width / b, roi.height / b)
}

/// Where the sensor's bits sit in a 16-bit word the SDK gives for a sensor of fewer bits (12 on an IMX585): left alone, shifted, or not yet known.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Align {
    /// The value fills the low bits (`0..2^bits`): it needs shifting up to use the 16 bits.
    Low,
    /// The value already sits in the high bits (the low bits are zero).
    High,
}

/// Decides from the pixels themselves where `bits` valid bits sit in a 16-bit little-endian frame. The SDK's `OutputDataAlignment` is not documented, so it is read for the
/// log only. `None`: not decidable (a dark frame, or the data uses all 16 bits), leave the frame as it is.
pub(crate) fn judge_alignment(data: &[u8], bits: u32) -> Option<Align> {
    if bits == 0 || bits >= 16 {
        return None;
    }
    let n = data.len() / 2;
    if n == 0 {
        return None;
    }
    // some 4096 pixels spread over the frame
    let step = (n / 4096).max(1);
    let mut all = 0u16;
    let mut i = 0;
    while i < n {
        all |= u16::from_le_bytes([data[2 * i], data[2 * i + 1]]);
        i += step;
    }
    let low_mask = (1u32 << (16 - bits)) - 1;
    if all == 0 {
        None
    } else if all as u32 & low_mask == 0 {
        Some(Align::High)
    } else if (all as u32) < (1u32 << bits) {
        Some(Align::Low)
    } else {
        None
    }
}

/// Shifts a low-aligned frame up so a `bits`-bit sensor uses the full 16-bit range (as the ZWO and ToupTek drivers do).
pub(crate) fn shift_up(data: &mut [u8], bits: u32) {
    let shift = 16 - bits.clamp(1, 16);
    if shift == 0 {
        return;
    }
    for px in data.chunks_exact_mut(2) {
        let v = u16::from_le_bytes([px[0], px[1]]) << shift;
        px.copy_from_slice(&v.to_le_bytes());
    }
}

/// A USB device as far as the firmware step needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UsbId {
    /// The folder name under `/sys/bus/usb/devices` (`1-2`).
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    /// Changes when the device re-enumerates.
    pub devnum: u32,
}

/// Every device of vendor 1618 under `dir`.
pub(crate) fn qhy_usb_devices(dir: &Path) -> Vec<UsbId> {
    let hex = |p: &Path, f: &str| std::fs::read_to_string(p.join(f)).ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok());
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let (Some(vendor), Some(product)) = (hex(&p, "idVendor"), hex(&p, "idProduct")) else { continue };
        if vendor != QHY_USB_VENDOR {
            continue;
        }
        let devnum = std::fs::read_to_string(p.join("devnum")).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        out.push(UsbId { name: e.file_name().to_string_lossy().into_owned(), vendor, product, devnum });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The devices that are waiting for firmware.
pub(crate) fn loaders(devs: &[UsbId]) -> Vec<&UsbId> {
    devs.iter().filter(|d| LOADER_IDS.contains(&d.product)).collect()
}

/// Where the USB devices are listed: `/sys/bus/usb/devices`, or the folder named by `SKYCTL_USB_SYSFS` (a hook for the tests, which cannot plug anything in).
pub fn usb_sysfs() -> PathBuf {
    std::env::var_os("SKYCTL_USB_SYSFS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/sys/bus/usb/devices"))
}

/// True when a QHY device (USB vendor 1618) is on the bus. Without a bus listing (Windows) it says yes, so the library is asked.
pub fn qhy_usb_present() -> bool {
    bus_now().is_none_or(|d| !d.is_empty())
}

/// The QHY devices on the bus now: from sysfs on Linux (or the folder of `SKYCTL_USB_SYSFS`), from the IOKit registry on a Mac. `None` where
/// the bus cannot be listed.
fn bus_now() -> Option<Vec<UsbId>> {
    #[cfg(target_os = "macos")]
    if std::env::var_os("SKYCTL_USB_SYSFS").is_none() {
        return Some(mac_ids(&skyctl_core::macusb::devices()));
    }
    let d = usb_sysfs();
    d.is_dir().then(|| qhy_usb_devices(&d))
}

/// The registry's devices as the firmware step knows them: the socket is the name, and the registry entry (new at each enumeration) the device number.
#[cfg(target_os = "macos")]
fn mac_ids(devs: &[skyctl_core::macusb::MacUsbDevice]) -> Vec<UsbId> {
    devs.iter()
        .filter(|d| d.vendor == QHY_USB_VENDOR)
        .map(|d| UsbId { name: format!("{:08x}", d.location), vendor: d.vendor, product: d.product, devnum: d.entry as u32 })
        .collect()
}

/// The folders the firmware may be in, in the order they are tried: `SKYCTL_QHY_FIRMWARE`, the package's `qhy-firmware` (beside the binary, then in
/// `/opt/skyctl/lib`), QHY's own `/lib/firmware/qhy` and the one of INDI's package.
pub(crate) fn firmware_candidates(over: Option<String>, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = over.filter(|o| !o.trim().is_empty()).map(PathBuf::from).into_iter().collect();
    v.extend(dirs.iter().map(|d| d.join("qhy-firmware")));
    v.push(PathBuf::from("/lib/firmware/qhy"));
    v.push(PathBuf::from("/usr/lib/firmware/qhy"));
    v
}

/// The first of `cands` that holds firmware (an `.img` or `.HEX` file).
pub(crate) fn firmware_dir_in(cands: &[PathBuf]) -> Option<PathBuf> {
    cands.iter().find(|d| {
        std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.ends_with(".img") || n.ends_with(".hex")
        })
    })
    .cloned()
}

fn firmware_dir() -> Option<PathBuf> {
    firmware_dir_in(&firmware_candidates(std::env::var("SKYCTL_QHY_FIRMWARE").ok(), &skyctl_core::vendorlib::bundled_dirs()))
}

// ------------------------------------------------------------------ the real library

type Handle = *mut c_void;
type FnVoidU32 = unsafe extern "C" fn() -> u32;
type FnU32Id = unsafe extern "C" fn(u32, *mut c_char) -> u32;
type FnModel = unsafe extern "C" fn(*mut c_char, *mut c_char) -> u32;
type FnOpen = unsafe extern "C" fn(*mut c_char) -> Handle;
type FnH = unsafe extern "C" fn(Handle) -> u32;
type FnHU8 = unsafe extern "C" fn(Handle, u8) -> u32;
type FnHU32 = unsafe extern "C" fn(Handle, u32) -> u32;
type FnHU32U32 = unsafe extern "C" fn(Handle, u32, u32) -> u32;
type FnHBool = unsafe extern "C" fn(Handle, bool) -> u32;
type FnHCtl = unsafe extern "C" fn(Handle, c_int) -> u32;
type FnSetParam = unsafe extern "C" fn(Handle, c_int, f64) -> u32;
type FnGetParam = unsafe extern "C" fn(Handle, c_int) -> f64;
type FnRange = unsafe extern "C" fn(Handle, c_int, *mut f64, *mut f64, *mut f64) -> u32;
type FnResolution = unsafe extern "C" fn(Handle, u32, u32, u32, u32) -> u32;
type FnFrame = unsafe extern "C" fn(Handle, *mut u32, *mut u32, *mut u32, *mut u32, *mut u8) -> u32;
type FnChip = unsafe extern "C" fn(Handle, *mut f64, *mut f64, *mut u32, *mut u32, *mut f64, *mut f64, *mut u32) -> u32;
type FnArea = unsafe extern "C" fn(Handle, *mut u32, *mut u32, *mut u32, *mut u32) -> u32;
type FnVersion = unsafe extern "C" fn(*mut u32, *mut u32, *mut u32, *mut u32) -> u32;
type FnFirmware = unsafe extern "C" fn(*mut c_char) -> u32;
type FnGetU32 = unsafe extern "C" fn(Handle, *mut u32) -> u32;
type FnReadName = unsafe extern "C" fn(Handle, u32, *mut c_char) -> u32;
type FnReadRes = unsafe extern "C" fn(Handle, u32, *mut u32, *mut u32) -> u32;
type FnCfwSend = unsafe extern "C" fn(Handle, *mut c_char, u32) -> u32;
type FnCfwStatus = unsafe extern "C" fn(Handle, *mut c_char) -> u32;
type FnLastError = unsafe extern "C" fn() -> *mut c_char;
type FnBoolVoid = unsafe extern "C" fn(bool);

pub(crate) struct Api {
    _lib: Library,
    /// `26.07.28` (year, month, day of the SDK's release), when the library says.
    pub version: Option<String>,
    /// The four numbers `GetQHYCCDSDKVersion` gives, as `26.7.28.15`.
    pub build: Option<String>,
    pub path: String,
    lock: Mutex<()>,
    init_resource: FnVoidU32,
    scan: FnVoidU32,
    get_id: FnU32Id,
    get_model: FnModel,
    open: FnOpen,
    close: FnH,
    set_stream_mode: FnHU8,
    init: FnH,
    is_available: FnHCtl,
    set_param: FnSetParam,
    get_param: FnGetParam,
    range: FnRange,
    set_resolution: FnResolution,
    mem_length: FnH,
    begin_live: FnH,
    live_frame: FnFrame,
    stop_live: FnH,
    exp_single: FnH,
    single_frame: FnFrame,
    cancel: FnH,
    set_bin: FnHU32U32,
    set_bits: FnHU32,
    chip_info: FnChip,
    effective_area: FnArea,
    debayer: Option<FnHBool>,
    firmware: Option<FnFirmware>,
    last_error: Option<FnLastError>,
    cfw_plugged: Option<FnH>,
    cfw_send: Option<FnCfwSend>,
    cfw_status: Option<FnCfwStatus>,
    read_mode_count: Option<FnGetU32>,
    read_mode_name: Option<FnReadName>,
    read_mode_res: Option<FnReadRes>,
    set_read_mode: Option<FnHU32>,
    get_read_mode: Option<FnGetU32>,
}

fn cstr(a: &[c_char]) -> String {
    let b: Vec<u8> = a.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

/// The names to try, in order: the override, the bundled copy, the system's names (the macOS name only on macOS).
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

pub(crate) fn candidates_in(over: Option<String>, dirs: &[PathBuf]) -> Vec<String> {
    let over = over.filter(|p| !p.trim().is_empty());
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["qhyccd.dll"], &["qhyccd.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") { &["libqhyccd.dylib"] } else { &["libqhyccd.so.20", "libqhyccd.so"] };
    skyctl_core::vendorlib::candidates(over, dirs, &["libqhyccd.so"], system)
}

/// The full path of a loaded library whose file name contains `part` (Linux: `/proc/self/maps`).
fn loaded_path(part: &str) -> Option<String> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    maps.lines().filter_map(|l| l.split_whitespace().nth(5)).find(|p| p.rsplit('/').next().is_some_and(|f| f.contains(part)) && p.starts_with('/')).map(String::from)
}

impl Api {
    fn load() -> std::result::Result<Api, String> {
        let names = candidate_names(std::env::var("SKYCTL_QHY_LIB").ok());
        // the FIRST failure is the one said: the override, else the bundled copy (the later names are fallbacks, and their errors would hide the real one)
        let mut first = String::new();
        for n in &names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => {
                    let a = Self::bind(l, n)?;
                    log::info!("QHY SDK {} loaded from {}{}", a.build.as_deref().or(a.version.as_deref()).unwrap_or("(version unknown)"), a.path, skyctl_core::vendorlib::origin_note(&a.path));
                    return Ok(a);
                }
                Err(e) => {
                    if first.is_empty() {
                        first = e.to_string();
                    }
                }
            }
        }
        if cfg!(windows) {
            let tried: Vec<(String, String)> = names.iter().map(|n| (n.clone(), first.clone())).collect();
            return Err(skyctl_core::vendorlib::windows_load_error("QHY's camera library", "qhyccd.dll", "QHY's SDK for 64-bit Windows", "SKYCTL_QHY_LIB", None, &tried, |p| std::path::Path::new(p).is_file()));
        }
        Err(format!("{INSTALL_HINT} ({first})"))
    }

    fn bind(lib: Library, name: &str) -> std::result::Result<Api, String> {
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match qhyccd.h (SDK 26.07.28); `STDCALL` is empty on Linux.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| format!("{} is missing {} (too old?): {e}", if cfg!(windows) { "qhyccd.dll" } else { "libqhyccd" }, $n))?
            };
        }
        macro_rules! opt {
            ($n:literal, $t:ty) => {
                // SAFETY: as above.
                unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.ok().map(|f| *f)
            };
        }
        let (mut y, mut m, mut d, mut s) = (0u32, 0u32, 0u32, 0u32);
        let (mut version, mut build) = (None, None);
        if let Some(f) = opt!("GetQHYCCDSDKVersion", FnVersion) {
            // SAFETY: four u32 out-parameters.
            if unsafe { f(&mut y, &mut m, &mut d, &mut s) } == OK && y > 0 {
                version = Some(format!("{y:02}.{m:02}.{d:02}"));
                build = Some(format!("{y}.{m}.{d}.{s}"));
            }
        }
        let path = loaded_path("qhyccd").unwrap_or_else(|| name.to_string());
        // the SDK prints a lot of messages to the terminal by default
        if let Some(f) = opt!("EnableQHYCCDMessage", FnBoolVoid) {
            // SAFETY: `void EnableQHYCCDMessage(bool)`.
            unsafe { f(false) };
        }
        let api = Api {
            version,
            build,
            path,
            lock: Mutex::new(()),
            init_resource: sym!("InitQHYCCDResource", FnVoidU32),
            scan: sym!("ScanQHYCCD", FnVoidU32),
            get_id: sym!("GetQHYCCDId", FnU32Id),
            get_model: sym!("GetQHYCCDModel", FnModel),
            open: sym!("OpenQHYCCD", FnOpen),
            close: sym!("CloseQHYCCD", FnH),
            set_stream_mode: sym!("SetQHYCCDStreamMode", FnHU8),
            init: sym!("InitQHYCCD", FnH),
            is_available: sym!("IsQHYCCDControlAvailable", FnHCtl),
            set_param: sym!("SetQHYCCDParam", FnSetParam),
            get_param: sym!("GetQHYCCDParam", FnGetParam),
            range: sym!("GetQHYCCDParamMinMaxStep", FnRange),
            set_resolution: sym!("SetQHYCCDResolution", FnResolution),
            mem_length: sym!("GetQHYCCDMemLength", FnH),
            begin_live: sym!("BeginQHYCCDLive", FnH),
            live_frame: sym!("GetQHYCCDLiveFrame", FnFrame),
            stop_live: sym!("StopQHYCCDLive", FnH),
            exp_single: sym!("ExpQHYCCDSingleFrame", FnH),
            single_frame: sym!("GetQHYCCDSingleFrame", FnFrame),
            cancel: sym!("CancelQHYCCDExposingAndReadout", FnH),
            set_bin: sym!("SetQHYCCDBinMode", FnHU32U32),
            set_bits: sym!("SetQHYCCDBitsMode", FnHU32),
            chip_info: sym!("GetQHYCCDChipInfo", FnChip),
            effective_area: sym!("GetQHYCCDEffectiveArea", FnArea),
            debayer: opt!("SetQHYCCDDebayerOnOff", FnHBool),
            firmware: opt!("OSXInitQHYCCDFirmware", FnFirmware),
            last_error: opt!("GetQHYCCDLastError", FnLastError),
            cfw_plugged: opt!("IsQHYCCDCFWPlugged", FnH),
            cfw_send: opt!("SendOrder2QHYCCDCFW", FnCfwSend),
            cfw_status: opt!("GetQHYCCDCFWStatus", FnCfwStatus),
            read_mode_count: opt!("GetQHYCCDNumberOfReadModes", FnGetU32),
            read_mode_name: opt!("GetQHYCCDReadModeName", FnReadName),
            read_mode_res: opt!("GetQHYCCDReadModeResolution", FnReadRes),
            set_read_mode: opt!("SetQHYCCDReadMode", FnHU32),
            get_read_mode: opt!("GetQHYCCDReadMode", FnGetU32),
            _lib: lib,
        };
        Ok(api)
    }

    fn g(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn last_error_text(&self) -> String {
        let Some(f) = self.last_error else { return String::new() };
        // SAFETY: returns a static NUL-terminated string or null.
        let p = unsafe { f() };
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().trim().to_string() }
    }

    /// `InitQHYCCDResource`, once per process, called normally.
    fn init_resource(&self) -> std::result::Result<(), String> {
        static RESOURCE: OnceLock<std::result::Result<(), String>> = OnceLock::new();
        RESOURCE
            .get_or_init(|| {
                let rc = {
                    let _g = self.g();
                    // SAFETY: `uint32_t InitQHYCCDResource(void)`.
                    unsafe { (self.init_resource)() }
                };
                if rc == OK { Ok(()) } else { Err(format!("InitQHYCCDResource failed ({rc:#x})")) }
            })
            .clone()
    }

    /// The cameras the library lists now: (id, model).
    fn scan(&self) -> Vec<(String, String)> {
        let _g = self.g();
        // SAFETY: `uint32_t ScanQHYCCD(void)`; the id and model buffers are far larger than anything the SDK writes (64 characters).
        let n = unsafe { (self.scan)() };
        let n = if n == ERR { 0 } else { n.min(64) };
        let mut out = vec![];
        for i in 0..n {
            let mut id = [0 as c_char; 256];
            if unsafe { (self.get_id)(i, id.as_mut_ptr()) } != OK {
                continue;
            }
            let mut model = [0 as c_char; 256];
            let _ = unsafe { (self.get_model)(id.as_mut_ptr(), model.as_mut_ptr()) };
            let (id, model) = (cstr(&id), cstr(&model));
            let model = if model.is_empty() { id.split('-').next().unwrap_or(&id).to_string() } else { model };
            if !id.is_empty() {
                out.push((id, model));
            }
        }
        out
    }

    fn upload_firmware(&self, dir: &Path) -> Option<u32> {
        let f = self.firmware?;
        let c = CString::new(dir.to_string_lossy().as_bytes()).ok()?;
        let _g = self.g();
        // SAFETY: `uint32_t OSXInitQHYCCDFirmware(char *path)`: reads the string, appends "/<image>.img" to it in its own buffer of 2 KiB.
        Some(unsafe { f(c.as_ptr() as *mut c_char) })
    }

    /// The read modes of an opened camera as the SDK lists them (empty when the library or the camera has none): name and the resolution the mode gives.
    fn read_modes(&self, h: usize) -> Vec<ReadMode> {
        let (Some(count), Some(name)) = (self.read_mode_count, self.read_mode_name) else { return vec![] };
        let _g = self.g();
        let mut n = 0u32;
        // SAFETY: handle from OpenQHYCCD; one u32 out-parameter.
        if unsafe { count(h as Handle, &mut n) } != OK || n == 0 || n > 32 {
            return vec![];
        }
        (0..n)
            .map(|i| {
                let mut buf = [0 as c_char; 256];
                let ok = unsafe { name(h as Handle, i, buf.as_mut_ptr()) } == OK;
                let (mut w, mut ht) = (0u32, 0u32);
                let res = self.read_mode_res.is_some_and(|f| unsafe { f(h as Handle, i, &mut w, &mut ht) } == OK) && w > 0 && ht > 0;
                let nm = if ok { cstr(&buf) } else { String::new() };
                ReadMode { name: if nm.is_empty() { format!("Mode {i}") } else { nm }, width: res.then_some(w), height: res.then_some(ht) }
            })
            .collect()
    }

    fn avail(&self, h: usize, c: i32) -> bool {
        let _g = self.g();
        // SAFETY: handle from OpenQHYCCD.
        unsafe { (self.is_available)(h as Handle, c) == OK }
    }
    fn avail_code(&self, h: usize, c: i32) -> u32 {
        let _g = self.g();
        unsafe { (self.is_available)(h as Handle, c) }
    }
    fn set(&self, h: usize, c: i32, v: f64) -> std::result::Result<(), u32> {
        let _g = self.g();
        let rc = unsafe { (self.set_param)(h as Handle, c, v) };
        if rc == OK { Ok(()) } else { Err(rc) }
    }
    fn get(&self, h: usize, c: i32) -> f64 {
        let _g = self.g();
        unsafe { (self.get_param)(h as Handle, c) }
    }
    /// (min, max, step), `None` when the camera does not say.
    fn range(&self, h: usize, c: i32) -> Option<(f64, f64, f64)> {
        let _g = self.g();
        let (mut a, mut b, mut s) = (0.0, 0.0, 0.0);
        let rc = unsafe { (self.range)(h as Handle, c, &mut a, &mut b, &mut s) };
        (rc == OK && b >= a).then_some((a, b, s))
    }
    fn call(&self, f: impl FnOnce() -> u32) -> std::result::Result<(), u32> {
        let _g = self.g();
        let rc = f();
        if rc == OK { Ok(()) } else { Err(rc) }
    }
    fn frame(&self, live: bool, h: usize, buf: &mut [u8]) -> std::result::Result<(u32, u32, u32, u32), u32> {
        let _g = self.g();
        let (mut w, mut ht, mut bpp, mut ch) = (0u32, 0u32, 0u32, 0u32);
        let f = if live { self.live_frame } else { self.single_frame };
        // SAFETY: `buf` is at least `GetQHYCCDMemLength` bytes (the caller sizes it); the four out-parameters are u32.
        let rc = unsafe { f(h as Handle, &mut w, &mut ht, &mut bpp, &mut ch, buf.as_mut_ptr()) };
        if rc == OK { Ok((w, ht, bpp, ch)) } else { Err(rc) }
    }
}

static API: OnceLock<std::result::Result<Arc<Api>, String>> = OnceLock::new();

fn api() -> std::result::Result<Arc<Api>, String> {
    API.get_or_init(|| Api::load().map(Arc::new)).clone()
}

/// What the self-test and the status bar say about the QHY SDK.
pub struct SdkStatus {
    /// `26.07.28`.
    pub version: Option<String>,
    /// `26.7.28.15`.
    pub build: Option<String>,
    pub path: Option<String>,
    /// Why it could not be loaded.
    pub error: Option<String>,
}

fn status_of(r: &std::result::Result<Arc<Api>, String>) -> SdkStatus {
    match r {
        Ok(a) => SdkStatus { version: a.version.clone(), build: a.build.clone(), path: Some(a.path.clone()), error: None },
        Err(e) => SdkStatus { version: None, build: None, path: None, error: Some(e.clone()) },
    }
}

/// Loads the library if it is not loaded yet.
pub fn sdk_status() -> SdkStatus {
    status_of(&API.get_or_init(|| Api::load().map(Arc::new)).clone())
}

/// What is known without loading anything (the status must not be what loads a library): `None` until the cameras were listed once.
pub fn sdk_status_if_loaded() -> Option<SdkStatus> {
    API.get().map(status_of)
}

/// Why libqhyccd could not be loaded, or `None` when it was. Loads it.
pub fn sdk_error() -> Option<String> {
    sdk_status().error
}

// ------------------------------------------------------------------ listing, firmware, the driver

/// A time in milliseconds from the environment (a hook for the tests, which cannot wait ten seconds), else `default_ms`.
fn hook_ms(var: &str, default_ms: u64) -> Duration {
    Duration::from_millis(std::env::var(var).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default_ms))
}

/// The cameras of the last scan (kept while a camera is open: the SDK is not asked to scan under an open handle).
static LISTING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
/// Cameras that are open now.
static OPEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// How often a firmware upload was tried for a loader (sysfs name and device number): two tries, then it is left alone until it is plugged in again.
static FW_TRIES: Mutex<Vec<(String, u32, u32)>> = Mutex::new(Vec::new());
/// The cooler state read right after each camera opened (id -> one line): shown by `--diag-cameras`.
static OPEN_REPORTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// A camera that is open, as the filter wheel on its own CFW port needs it (ADR 0055, stage B): that wheel is reachable ONLY through the open camera's handle, so the
/// camera registers a link here when it opens and the wheel driver lists and drives wheels through it. The link outlives the camera object only as a flag: closing the
/// camera clears `alive` BEFORE the handle is closed, and a wheel call checks it under the library's lock, so a wheel never calls into a closed handle.
pub(crate) struct CamLink {
    api: Arc<Api>,
    h: usize,
    id: String,
    model: String,
    alive: AtomicBool,
    /// What was found about the wheel (detected when the camera opened, and again when the wheels are listed and none was found).
    cfw: Mutex<CfwInfo>,
}

#[derive(Default, Clone, Copy)]
pub(crate) struct CfwInfo {
    /// Slots the wheel reported (1 to 16), when a wheel was found.
    slots: Option<u32>,
    /// The SDK answered 9: that is also what it answers for a camera that does not know (QHY's page), so the user may correct the count.
    ambiguous: bool,
    /// The last time the port was probed without finding a wheel.
    probed: Option<Instant>,
}

/// The cameras that are open now, with their links.
static LINKS: Mutex<Vec<Arc<CamLink>>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The firmware step and the scan: makes sure the library is initialised, uploads firmware to a camera that waits for it (a loader on the bus and fewer cameras
/// listed than loaders), and returns the cameras. Waits at most about 8 s for a camera to come up after an upload (vendor call without a deadline, ADR 0052).
fn ensure_ready(a: &Api) -> Result<Vec<(String, String)>> {
    let _search = lock(&SEARCH); // one search or firmware step at a time: a hot-plug upload and a camera search never overlap
    ensure_ready_locked(a)
}

/// A search or a firmware step is running (held by `ensure_ready` and by the hot-plug step).
static SEARCH: Mutex<()> = Mutex::new(());

/// Is a QHY device waiting for its firmware, and may the app upload it now? True when a loader (USB vendor 1618, a loader product id) is on the bus
/// whose upload has been tried less than twice since it was plugged in, and no QHY camera is open (the SDK is never asked to scan under an open handle).
/// It reads only the bus listing, never the library.
pub fn firmware_wanted() -> bool {
    if !lock(&OPEN).is_empty() {
        return false;
    }
    let Some(devs) = bus_now() else { return false };
    let tries = lock(&FW_TRIES);
    loaders(&devs).iter().any(|d| tries.iter().find(|t| t.0 == d.name && t.1 == d.devnum).is_none_or(|t| t.2 < 2))
}

/// The firmware step for a camera that was just plugged in (the Cypress loader appeared), without anybody asking for a camera search: the same upload and
/// scan as `GET /api/cameras`. It does nothing when a search is running (it holds `SEARCH`), when a QHY camera is open (it is not touched) or when no
/// loader waits. Takes up to about 8 s; the server calls it on a thread of its own. Returns whether it uploaded.
pub fn firmware_on_hotplug() -> bool {
    let _search = match SEARCH.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::WouldBlock) => return false,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
    };
    if !firmware_wanted() {
        return false;
    }
    let Ok(a) = api() else { return false };
    let before = lock(&FW_TRIES).iter().map(|t| t.2).sum::<u32>();
    if ensure_ready_locked(&a).is_err() {
        return false;
    }
    lock(&FW_TRIES).iter().map(|t| t.2).sum::<u32>() > before
}

fn ensure_ready_locked(a: &Api) -> Result<Vec<(String, String)>> {
    a.init_resource().map_err(Error::Camera)?;
    if !lock(&OPEN).is_empty() {
        return Ok(lock(&LISTING).clone());
    }
    let mut list = a.scan();
    let devs = bus_now().unwrap_or_default();
    let waiting: Vec<UsbId> = loaders(&devs).into_iter().cloned().collect();
    if waiting.len() > list.len() {
        let eligible: Vec<&UsbId> = {
            let mut tries = lock(&FW_TRIES);
            waiting
                .iter()
                .filter(|d| match tries.iter_mut().find(|t| t.0 == d.name && t.1 == d.devnum) {
                    Some(t) if t.2 >= 2 => false,
                    Some(t) => { t.2 += 1; true }
                    None => { tries.push((d.name.clone(), d.devnum, 1)); true }
                })
                .collect()
        };
        if !eligible.is_empty() {
            match firmware_dir() {
                None => log::warn!(
                    "QHY: {} camera(s) wait for firmware (USB 1618:{:04x}) and no firmware folder was found (the package's /opt/skyctl/lib/qhy-firmware, SKYCTL_QHY_FIRMWARE, or /lib/firmware/qhy): install the firmware, see the manual (Hardware, QHY)",
                    waiting.len(),
                    waiting[0].product
                ),
                Some(dir) => {
                    log::info!("QHY: uploading firmware from {} to {} camera(s) that wait for it (USB 1618:{:04x})", dir.display(), eligible.len(), eligible[0].product);
                    match a.upload_firmware(&dir) {
                        None => log::warn!("QHY: this libqhyccd has no OSXInitQHYCCDFirmware: the firmware must come from a udev rule (see the manual, Hardware, QHY)"),
                        Some(rc) => {
                            log::info!("QHY: the firmware upload returned {rc:#x}");
                            let end = Instant::now() + hook_ms("SKYCTL_QHY_FIRMWARE_WAIT_MS", 8000);
                            while Instant::now() < end {
                                std::thread::sleep(Duration::from_millis(250));
                                list = a.scan();
                                if list.len() >= waiting.len() {
                                    break;
                                }
                            }
                            if list.len() < waiting.len() {
                                log::warn!("QHY: {} camera(s) still wait for firmware after the upload (see the manual, Hardware, QHY, for the udev and fxload route)", waiting.len() - list.len());
                            }
                        }
                    }
                }
            }
        }
    }
    *lock(&LISTING) = list.clone();
    Ok(list)
}

pub struct QhyDriver;

impl CameraDriver for QhyDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        // a computer without a QHY device on its bus never touches the library (it is not even loaded)
        if lock(&OPEN).is_empty() && !qhy_usb_present() {
            return Ok(vec![]);
        }
        match api() {
            Ok(a) => Ok(infos_of(&ensure_ready(&a)?)),
            Err(e) => {
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::warn!("QHY driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        let a = api().map_err(Error::Camera)?;
        let list = ensure_ready(&a)?;
        let (_, model) = list.iter().find(|(i, _)| i == id).cloned().ok_or_else(|| Error::NotFound(format!("QHY camera {id}")))?;
        let info = infos_of(&list).into_iter().find(|c| c.id == id).expect("listed above");
        Ok(Box::new(QhyCam::open(a, id, &model, info)?))
    }
}

/// Camera list entries named by their model; two of a kind get the last four characters of their serial number.
fn infos_of(list: &[(String, String)]) -> Vec<CameraInfo> {
    list.iter()
        .map(|(id, model)| {
            let same = list.iter().filter(|(_, m)| m == model).count();
            let serial = id.strip_prefix(model.as_str()).map(|s| s.trim_start_matches('-')).unwrap_or_else(|| id.rsplit('-').next().unwrap_or(""));
            CameraInfo { driver: DRIVER.into(), id: id.clone(), name: crate::display_name(model, serial, same) }
        })
        .collect()
}

/// One line about the cooler as the camera reported it right after opening (nothing was sent), for `--diag-cameras`.
pub fn open_report(id: &str) -> Option<String> {
    lock(&OPEN_REPORTS).iter().find(|(i, _)| i == id).map(|(_, r)| r.clone())
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Mode {
    Live,
    Single,
}

fn mode_for(exposure_us: f64) -> Mode {
    if exposure_us <= LIVE_MAX_EXPOSURE_US { Mode::Live } else { Mode::Single }
}

#[derive(Default, Clone, Copy)]
struct Caps {
    gain: Option<(f64, f64, f64)>,
    offset: Option<(f64, f64, f64)>,
    exposure: Option<(f64, f64, f64)>,
    usb_traffic: Option<(f64, f64, f64)>,
    speed: Option<(f64, f64, f64)>,
    temperature: bool,
    cooler: bool,
    /// `CONTROL_HEATINGBOARD` (the anti-dew heater of some models): its range, only where the SDK lists it.
    heater: Option<(f64, f64, f64)>,
    cooler_range: Option<(f64, f64, f64)>,
    transfer_bit: bool,
    bits8: bool,
    bits16: bool,
    actual_bits: bool,
}

struct QhyCam {
    api: Arc<Api>,
    h: usize,
    info: CameraInfo,
    model: String,
    caps: Caps,
    bayer: Option<BayerPattern>,
    sensor: (u32, u32),
    pixel_um: f64,
    bins: Vec<u32>,
    bin: u32,
    roi: Roi,
    bits16: bool,
    exposure_us: f64,
    gain: f64,
    offset: f64,
    usb_traffic: f64,
    speed: f64,
    mode: Mode,
    /// The live stream is running, or a single exposure was started.
    armed: bool,
    started: Instant,
    mem_len: usize,
    last_ok: Instant,
    align: Option<Align>,
    logged_align: bool,
    /// What the USER asked of the cooler in the app (ADR 0055 addendum). Nothing here is set unless the user acted: a camera starts with `cool_on` false and no target.
    cool_on: bool,
    cool_target: Option<f64>,
    /// When the target was last written to the SDK (the keep-alive's clock).
    cool_sent: Instant,
    cool_period: Duration,
    cool_warned: bool,
    link: Arc<CamLink>,
    /// The camera's read modes (QHY268, 294 and others have several), and the one in use.
    read_modes: Vec<ReadMode>,
    read_mode: usize,
}

fn fail(what: &str, rc: u32, a: &Api) -> Error {
    let last = a.last_error_text();
    Error::Camera(format!("QHY {what} failed ({rc:#x}){}", if last.is_empty() { String::new() } else { format!(": {last}") }))
}

impl QhyCam {
    fn open(a: Arc<Api>, id: &str, model: &str, info: CameraInfo) -> Result<QhyCam> {
        let c = CString::new(id).map_err(|_| Error::Invalid("camera id".into()))?;
        let h = {
            let _g = a.g();
            // SAFETY: `qhyccd_handle *OpenQHYCCD(char *id)`: the SDK only reads the string.
            (unsafe { (a.open)(c.as_ptr() as *mut c_char) }) as usize
        };
        if h == 0 {
            return Err(fail("open (is another program using the camera?)", ERR, &a));
        }
        lock(&OPEN).push(id.to_string());
        let link = Arc::new(CamLink { api: a.clone(), h, id: id.to_string(), model: model.to_string(), alive: AtomicBool::new(true), cfw: Mutex::new(CfwInfo::default()) });
        let mut cam = QhyCam {
            api: a,
            h,
            info,
            model: model.to_string(),
            caps: Caps::default(),
            bayer: None,
            sensor: (0, 0),
            pixel_um: 0.0,
            bins: vec![1],
            bin: 1,
            roi: Roi { x: 0, y: 0, width: 0, height: 0 },
            bits16: false,
            exposure_us: 10_000.0,
            gain: 0.0,
            offset: 0.0,
            usb_traffic: 0.0,
            speed: 0.0,
            mode: Mode::Live,
            armed: false,
            started: Instant::now(),
            mem_len: 0,
            last_ok: Instant::now(),
            align: None,
            logged_align: false,
            cool_on: false,
            cool_target: None,
            cool_sent: Instant::now(),
            cool_period: hook_ms("SKYCTL_QHY_COOLER_KEEPALIVE_MS", COOLER_KEEPALIVE.as_millis() as u64),
            cool_warned: false,
            link: link.clone(),
            read_modes: vec![],
            read_mode: 0,
        };
        // on error the camera is dropped here, which stops and closes it
        cam.setup()?;
        // a wheel on the camera's own port is looked for once, with INDI's three tries; the wheel driver lists it from now on, as long as the camera stays open
        wheel::detect(&cam.link, 3);
        lock(&LINKS).push(cam.link.clone());
        Ok(cam)
    }

    /// The first start: the read modes the camera lists, stream mode, then `InitQHYCCD`, then what the camera can do, then every setting applied.
    fn setup(&mut self) -> Result<()> {
        let (a, h) = (self.api.clone(), self.h);
        let hp = h as Handle;
        // the list of read modes is read before the init (as INDI does); the camera starts in the mode it is in
        self.read_modes = a.read_modes(h);
        if let Some(f) = a.get_read_mode {
            let mut m = 0u32;
            if self.read_modes.len() > 1 && a.call(|| unsafe { f(hp, &mut m) }).is_ok() && (m as usize) < self.read_modes.len() {
                self.read_mode = m as usize;
            }
        }
        a.call(|| unsafe { (a.set_stream_mode)(hp, 1) }).map_err(|rc| fail("stream mode", rc, &a))?;
        self.mode = Mode::Live;
        a.call(|| unsafe { (a.init)(hp) }).map_err(|rc| fail("InitQHYCCD", rc, &a))?;
        self.read_caps(true)?;
        self.apply_all()?;
        self.report_cooler();
        Ok(())
    }

    /// What the camera says about itself after an `InitQHYCCD`: the geometry (the effective area, not the chip with its overscan), the controls with their ranges, the
    /// binning factors. `first`: the camera has just opened, so the values it starts with are read; otherwise (a read mode changed) the user's values stay and are clamped to
    /// the ranges of the new mode, and the region is the whole of the new sensor.
    fn read_caps(&mut self, first: bool) -> Result<()> {
        let (a, h) = (self.api.clone(), self.h);
        let hp = h as Handle;
        let (mut cw, mut ch, mut iw, mut ih, mut pw, mut ph, mut bpp) = (0.0f64, 0.0f64, 0u32, 0u32, 0.0f64, 0.0f64, 0u32);
        let chip_ok = {
            let _g = a.g();
            unsafe { (a.chip_info)(hp, &mut cw, &mut ch, &mut iw, &mut ih, &mut pw, &mut ph, &mut bpp) == OK }
        };
        let (mut ex, mut ey, mut ew, mut eh) = (0u32, 0u32, 0u32, 0u32);
        let area_ok = {
            let _g = a.g();
            unsafe { (a.effective_area)(hp, &mut ex, &mut ey, &mut ew, &mut eh) == OK && ew > 0 && eh > 0 }
        };
        self.sensor = if area_ok { (ew, eh) } else if chip_ok { (iw, ih) } else { return Err(Error::Camera("QHY: the camera does not report its size".into())) };
        self.pixel_um = if chip_ok && pw > 0.0 { pw } else { 0.0 };
        let color = a.avail_code(h, ctl::CAM_COLOR);
        self.bayer = bayer_from_id(color);
        let rg = |c: i32| a.range(h, c);
        let avail = |c: i32| a.avail(h, c);
        self.caps = Caps {
            gain: if avail(ctl::GAIN) { rg(ctl::GAIN) } else { None },
            offset: if avail(ctl::OFFSET) { rg(ctl::OFFSET) } else { None },
            exposure: rg(ctl::EXPOSURE),
            usb_traffic: if avail(ctl::USBTRAFFIC) { rg(ctl::USBTRAFFIC) } else { None },
            speed: if avail(ctl::SPEED) { rg(ctl::SPEED) } else { None },
            temperature: avail(ctl::CURTEMP),
            cooler: avail(ctl::COOLER),
            heater: if avail(ctl::HEATINGBOARD) { rg(ctl::HEATINGBOARD).or(Some((0.0, 1.0, 1.0))) } else { None },
            cooler_range: if avail(ctl::COOLER) { rg(ctl::COOLER) } else { None },
            transfer_bit: avail(ctl::TRANSFERBIT),
            bits8: avail(ctl::CAM_8BITS),
            bits16: avail(ctl::CAM_16BITS),
            actual_bits: avail(ctl::OUTPUT_ACTUAL_BITS),
        };
        self.bins = [(1, ctl::CAM_BIN1X1MODE), (2, ctl::CAM_BIN2X2MODE), (3, ctl::CAM_BIN3X3MODE), (4, ctl::CAM_BIN4X4MODE), (6, ctl::CAM_BIN6X6MODE), (8, ctl::CAM_BIN8X8MODE)]
            .iter()
            .filter(|(b, c)| *b == 1 || avail(*c))
            .map(|(b, _)| *b)
            .collect();
        self.bin = 1;
        self.roi = full_roi(self.sensor, 1);
        self.bits16 = if first { self.caps.bits16 } else { self.bits16 && self.caps.bits16 };
        // the values the camera starts with, or the user's, kept inside the (new) ranges
        let read = |c: i32, r: Option<(f64, f64, f64)>, d: f64| match r {
            Some((lo, hi, _)) => {
                let v = a.get(h, c);
                if v.is_finite() && v >= lo && v <= hi { v } else { d.clamp(lo, hi) }
            }
            None => d,
        };
        let keep = |v: f64, r: Option<(f64, f64, f64)>| r.map_or(v, |(lo, hi, _)| v.clamp(lo, hi));
        if first {
            self.exposure_us = read(ctl::EXPOSURE, self.caps.exposure, 10_000.0);
            self.gain = read(ctl::GAIN, self.caps.gain, 0.0);
            self.offset = read(ctl::OFFSET, self.caps.offset, 0.0);
            self.usb_traffic = read(ctl::USBTRAFFIC, self.caps.usb_traffic, 0.0);
            self.speed = read(ctl::SPEED, self.caps.speed, 0.0);
        } else {
            self.exposure_us = keep(self.exposure_us, self.caps.exposure);
            self.gain = keep(self.gain, self.caps.gain);
            self.offset = keep(self.offset, self.caps.offset);
            self.usb_traffic = keep(self.usb_traffic, self.caps.usb_traffic);
            self.speed = keep(self.speed, self.caps.speed);
        }
        Ok(())
    }

    /// `SetQHYCCDReadMode(i)`, the stream mode, `InitQHYCCD` (in that order: the SDK reads the read mode at the init), then what the camera says is read again and every
    /// setting applied again.
    fn init_in_read_mode(&mut self, i: usize) -> Result<()> {
        let (a, hp) = (self.api.clone(), self.h as Handle);
        if let Some(f) = a.set_read_mode {
            a.call(|| unsafe { f(hp, i as u32) }).map_err(|rc| fail("read mode", rc, &a))?;
        }
        let m = if self.mode == Mode::Live { 1 } else { 0 };
        a.call(|| unsafe { (a.set_stream_mode)(hp, m) }).map_err(|rc| fail("stream mode", rc, &a))?;
        a.call(|| unsafe { (a.init)(hp) }).map_err(|rc| fail("InitQHYCCD", rc, &a))?;
        self.read_caps(false)?;
        self.apply_all()
    }

    /// Everything the camera forgets at `InitQHYCCD`.
    fn apply_all(&mut self) -> Result<()> {
        let (a, h) = (self.api.clone(), self.h);
        let hp = h as Handle;
        if self.bayer.is_some() {
            // raw: the mosaic is the product
            if let Some(f) = a.debayer {
                let _ = a.call(|| unsafe { f(hp, false) });
            }
        }
        self.apply_bits()?;
        a.call(|| unsafe { (a.set_bin)(hp, self.bin, self.bin) }).map_err(|rc| fail("binning", rc, &a))?;
        self.apply_roi()?;
        if let Some(r) = self.caps.exposure { self.exposure_us = self.exposure_us.clamp(r.0, r.1); }
        a.set(h, ctl::EXPOSURE, self.exposure_us).map_err(|rc| fail("exposure", rc, &a))?;
        if self.caps.gain.is_some() { a.set(h, ctl::GAIN, self.gain).map_err(|rc| fail("gain", rc, &a))?; }
        if self.caps.offset.is_some() { a.set(h, ctl::OFFSET, self.offset).map_err(|rc| fail("offset", rc, &a))?; }
        if self.caps.usb_traffic.is_some() { let _ = a.set(h, ctl::USBTRAFFIC, self.usb_traffic); }
        if self.caps.speed.is_some() { let _ = a.set(h, ctl::SPEED, self.speed); }
        // InitQHYCCD forgot the target the user set: it is sent again ONLY IF the user has the cooler on in the app; otherwise nothing is written
        if self.cool_on {
            if let Err(e) = self.send_cooler_target() {
                log::warn!("QHY {}: the cooler's target could not be sent again after the re-initialisation: {e}", self.model);
            }
        }
        Ok(())
    }

    /// The range the cooler target may have: the SDK's (within sane limits), else the assumed one.
    fn cooler_limits(&self) -> (f64, f64) {
        match self.caps.cooler_range {
            Some((lo, hi, _)) if lo < hi && hi > COOLER_RANGE_LIMITS.0 && lo < COOLER_RANGE_LIMITS.1 => (lo.max(COOLER_RANGE_LIMITS.0), hi.min(COOLER_RANGE_LIMITS.1)),
            _ => COOLER_RANGE_FALLBACK,
        }
    }

    /// Writes the user's target (`CONTROL_COOLER`, automatic mode) and starts the keep-alive clock. Only ever called while the user has the cooler on.
    fn send_cooler_target(&mut self) -> Result<()> {
        let Some(t) = self.cool_target.filter(|_| self.cool_on) else { return Ok(()) };
        let a = self.api.clone();
        self.cool_sent = Instant::now();
        a.set(self.h, ctl::COOLER, t).map_err(|rc| fail("cooler target", rc, &a))
    }

    /// The once-a-second call the SDK's regulation loop needs: the user's OWN target again, and only while the user has the cooler on in the app. Called from the
    /// engine's loop, the capture waits and the temperature read; it does nothing otherwise (no thread: it stops when the user switches the cooler off or the camera closes).
    fn cooler_keepalive(&mut self) {
        if !self.cool_on || self.cool_sent.elapsed() < self.cool_period {
            return;
        }
        match self.send_cooler_target() {
            Ok(()) => self.cool_warned = false,
            Err(e) => {
                if !self.cool_warned {
                    self.cool_warned = true;
                    log::warn!("QHY {}: the cooler keep-alive failed: {e}", self.model);
                }
            }
        }
    }

    fn apply_bits(&mut self) -> Result<()> {
        let (a, h) = (self.api.clone(), self.h);
        let bits = if self.bits16 { 16 } else { 8 };
        a.call(|| unsafe { (a.set_bits)(h as Handle, bits) }).map_err(|rc| fail("bit depth", rc, &a))?;
        if self.caps.transfer_bit {
            let _ = a.set(h, ctl::TRANSFERBIT, bits as f64);
        }
        self.align = None;
        Ok(())
    }

    fn apply_roi(&mut self) -> Result<()> {
        let (a, h) = (self.api.clone(), self.h);
        let (x, y, w, ht) = binned_region(self.roi, self.bin);
        a.call(|| unsafe { (a.set_resolution)(h as Handle, x, y, w, ht) }).map_err(|rc| fail("region of interest", rc, &a))
    }

    /// Read-only: what the cooler of this camera reports right after the open. Nothing is sent. A cooler that runs now was switched on by the library's own default
    /// or was already on; the app only says so (an info line) and does not override it.
    fn report_cooler(&mut self) {
        let a = &self.api;
        let temp = if self.caps.temperature { Some(a.get(self.h, ctl::CURTEMP)).filter(|t| t.abs() < 150.0) } else { None };
        let line = if self.caps.cooler {
            let pwm = a.get(self.h, ctl::CURPWM);
            let pct = if pwm.is_finite() && (0.0..=255.0).contains(&pwm) { Some(pwm * 100.0 / 255.0) } else { None };
            let target = a.get(self.h, ctl::COOLER);
            let target = if target.is_finite() && target.abs() < 150.0 { Some(target) } else { None };
            let on = pct.is_some_and(|p| p > 0.5);
            let line = format!(
                "cooler present: power {} ({}), target as the SDK holds it {}, sensor {} C; SkyCtl sent no cooler command",
                pct.map_or("unknown".into(), |p| format!("{p:.0} %")),
                if on { "RUNNING" } else { "off" },
                target.map_or("none".into(), |t| format!("{t:.0} C")),
                temp.map_or("unknown".into(), |t| format!("{t:.1}"))
            );
            if on {
                log::info!("QHY {}: the cooler is running right after opening; SkyCtl sent no cooler command, so the library's own default switched it on, or it was already on. {line}", self.model);
            } else {
                log::info!("QHY {}: {line}", self.model);
            }
            line
        } else {
            let line = format!("no cooler, sensor {} C", temp.map_or("unknown".into(), |t| format!("{t:.1}")));
            log::info!("QHY {}: {line}", self.model);
            line
        };
        let mut r = lock(&OPEN_REPORTS);
        r.retain(|(i, _)| *i != self.info.id);
        r.push((self.info.id.clone(), line));
    }

    fn stop(&mut self) {
        if !self.armed {
            return;
        }
        let (a, hp) = (self.api.clone(), self.h as Handle);
        match self.mode {
            Mode::Live => { let _ = a.call(|| unsafe { (a.stop_live)(hp) }); }
            Mode::Single => { let _ = a.call(|| unsafe { (a.cancel)(hp) }); }
        }
        self.armed = false;
    }

    /// Switches between live and single-frame mode: both are set BEFORE `InitQHYCCD`, which forgets every setting, so everything is applied again.
    fn switch_mode(&mut self, to: Mode) -> Result<()> {
        self.stop();
        let (a, hp) = (self.api.clone(), self.h as Handle);
        let m = if to == Mode::Live { 1 } else { 0 };
        if self.read_modes.len() > 1 {
            // the read mode the user chose stays: it is told to the SDK before every init
            if let Some(f) = a.set_read_mode {
                let i = self.read_mode as u32;
                a.call(|| unsafe { f(hp, i) }).map_err(|rc| fail("read mode", rc, &a))?;
            }
        }
        a.call(|| unsafe { (a.set_stream_mode)(hp, m) }).map_err(|rc| fail("stream mode", rc, &a))?;
        a.call(|| unsafe { (a.init)(hp) }).map_err(|rc| fail("InitQHYCCD", rc, &a))?;
        self.mode = to;
        self.apply_all()
    }

    /// The buffer size for a frame: what the SDK says it needs, never less than the region says.
    fn read_mem_len(&mut self) {
        let (a, hp) = (self.api.clone(), self.h as Handle);
        let m = { let _g = a.g(); unsafe { (a.mem_length)(hp) } };
        let (w, ht, _) = (self.roi.width / self.bin, self.roi.height / self.bin, 0);
        let expect = w as usize * ht as usize * if self.bits16 { 2 } else { 1 };
        self.mem_len = if m == ERR || m == 0 || m > 0x7000_0000 { expect + 4096 } else { (m as usize).max(expect) };
    }

    fn arm(&mut self) -> Result<()> {
        if self.armed {
            return Ok(());
        }
        let want = mode_for(self.exposure_us);
        if want != self.mode {
            self.switch_mode(want)?;
        }
        self.read_mem_len();
        if self.mode == Mode::Live {
            let (a, hp) = (self.api.clone(), self.h as Handle);
            a.call(|| unsafe { (a.begin_live)(hp) }).map_err(|rc| fail("start streaming", rc, &a))?;
            self.armed = true;
        }
        // (single-frame mode is armed by the exposure itself, in `capture_single`)
        self.started = Instant::now();
        self.last_ok = Instant::now();
        Ok(())
    }

    fn make_frame(&mut self, w: u32, ht: u32, bpp: u32, ch: u32, mut buf: Vec<u8>) -> Result<Frame> {
        if ch != 1 || !(bpp == 8 || bpp == 16) || w == 0 || ht == 0 {
            return Err(Error::Camera(format!("QHY frame of {w} x {ht}, {bpp} bits, {ch} channels is not a raw frame")));
        }
        let n = w as usize * ht as usize * (bpp as usize / 8);
        if n > buf.len() {
            return Err(Error::Camera(format!("QHY frame of {n} bytes does not fit the buffer of {} bytes", buf.len())));
        }
        buf.truncate(n);
        if bpp == 16 {
            self.fix_alignment(&mut buf);
            let mut f = Frame::new(w, ht, PixelFormat::Mono16, buf);
            f.bayer = self.frame_bayer();
            Ok(f)
        } else {
            let mut f = Frame::new(w, ht, PixelFormat::Mono8, buf);
            f.bayer = self.frame_bayer();
            Ok(f)
        }
    }

    /// Binned frames of a colour camera mix the colours (not known to keep the pattern), so they carry none.
    fn frame_bayer(&self) -> Option<BayerPattern> {
        if self.bin == 1 { self.bayer } else { None }
    }

    /// 16-bit frames of a sensor with fewer bits: the SDK's word may hold the value low or high (its `OutputDataAlignment` is undocumented), so the first frame with
    /// signal decides from the pixels, and a low-aligned frame is shifted up like the other drivers do.
    fn fix_alignment(&mut self, data: &mut [u8]) {
        if !self.caps.actual_bits {
            return;
        }
        let bits = self.api.get(self.h, ctl::OUTPUT_ACTUAL_BITS);
        if !(1.0..16.0).contains(&bits) {
            return;
        }
        let bits = bits as u32;
        if self.align.is_none() {
            self.align = judge_alignment(data, bits);
            if let (Some(al), false) = (self.align, self.logged_align) {
                self.logged_align = true;
                let sdk = self.api.get(self.h, ctl::OUTPUT_ALIGNMENT);
                log::info!("QHY {}: 16-bit frames hold {bits} bits, {} aligned as judged from the pixels (the SDK's OutputDataAlignment says {sdk})", self.model, if al == Align::Low { "low" } else { "high" });
            }
        }
        if self.align == Some(Align::Low) {
            shift_up(data, bits);
        }
    }

    fn capture_live(&mut self, timeout: Duration) -> Result<Frame> {
        let deadline = Instant::now() + timeout;
        let poll = if self.exposure_us < 50_000.0 { Duration::from_millis(1) } else { Duration::from_millis(5) };
        let mut buf = vec![0u8; self.mem_len];
        loop {
            self.cooler_keepalive();
            match self.api.frame(true, self.h, &mut buf) {
                Ok((w, ht, bpp, ch)) => {
                    self.last_ok = Instant::now();
                    return self.make_frame(w, ht, bpp, ch, buf);
                }
                Err(_) => {
                    // the SDK says "not yet" with an error code until a frame is ready
                    let silent = self.last_ok.elapsed();
                    let limit = hook_ms("SKYCTL_QHY_SILENCE_MS", 10_000) + Duration::from_secs_f64(self.exposure_us * 10.0 / 1e6);
                    if silent > limit {
                        self.stop();
                        return Err(Error::Camera(format!("QHY camera gave no frame for {:.0} s: unplugged, or the USB link hangs", silent.as_secs_f64())));
                    }
                    if Instant::now() >= deadline {
                        return Err(Error::Timeout);
                    }
                    std::thread::sleep(poll);
                }
            }
        }
    }

    fn capture_single(&mut self, timeout: Duration) -> Result<Frame> {
        let deadline = Instant::now() + timeout;
        let (a, hp) = (self.api.clone(), self.h as Handle);
        if !self.armed {
            self.read_mem_len();
            match a.call(|| unsafe { (a.exp_single)(hp) }) {
                Ok(()) => {}
                // -6 (QHYCCD_ERROR_EXPOSING): it is exposing already, wait for it
                Err(rc) if rc as i32 == -6 => {}
                Err(rc) => return Err(fail("start the exposure", rc, &a)),
            }
            self.armed = true;
            self.started = Instant::now();
        }
        // the exposure runs in the camera: wait for its end here (in slices, within the caller's time), then the read-out is the one call that blocks
        let end = self.started + Duration::from_secs_f64(self.exposure_us / 1e6);
        while Instant::now() < end {
            self.cooler_keepalive();
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            std::thread::sleep((end - Instant::now()).min(Duration::from_millis(50)));
        }
        let mut buf = vec![0u8; self.mem_len];
        match a.frame(false, self.h, &mut buf) {
            Ok((w, ht, bpp, ch)) => {
                self.armed = false;
                self.last_ok = Instant::now();
                self.make_frame(w, ht, bpp, ch, buf)
            }
            Err(rc) => {
                self.armed = false;
                Err(fail("read the frame", rc, &a))
            }
        }
    }
}

impl Drop for QhyCam {
    fn drop(&mut self) {
        // the wheel on this camera's port is gone first: nothing may call into the handle once it is closed
        self.link.alive.store(false, Ordering::SeqCst);
        lock(&LINKS).retain(|l| !Arc::ptr_eq(l, &self.link));
        self.stop();
        let (a, hp) = (self.api.clone(), self.h as Handle);
        let _ = a.call(|| unsafe { (a.close)(hp) });
        lock(&OPEN).retain(|i| *i != self.info.id);
    }
}

impl Camera for QhyCam {
    fn info(&self) -> CameraInfo { self.info.clone() }

    fn bayer(&self) -> Option<BayerPattern> { self.frame_bayer() }

    fn halt_stream(&mut self) { self.stop() }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let mut out = vec![];
        let mut add = |id: &str, label: &str, r: Option<(f64, f64, f64)>, v: f64, unit: Option<&str>, log: bool| {
            if let Some((lo, hi, st)) = r {
                out.push(ControlDesc { id: id.into(), label: label.into(), min: lo, max: hi, step: if st > 0.0 { st } else { 1.0 }, value: v.clamp(lo, hi), unit: unit.map(String::from), log });
            }
        };
        add(CTRL_EXPOSURE_US, "Exposure", self.caps.exposure, self.exposure_us, Some("µs"), true);
        add(CTRL_GAIN, "Gain", self.caps.gain, self.gain, None, false);
        add(CTRL_OFFSET, "Offset", self.caps.offset, self.offset, None, false);
        add(CTRL_USB_TRAFFIC, "USB traffic (higher is slower)", self.caps.usb_traffic, self.usb_traffic, None, false);
        add(CTRL_USB_SPEED, "Transfer speed", self.caps.speed, self.speed, None, false);
        if self.caps.bits8 && self.caps.bits16 {
            out.push(ControlDesc { id: CTRL_HIGH_BIT_DEPTH.into(), label: "16-bit output".into(), min: 0.0, max: 1.0, step: 1.0, value: self.bits16 as i32 as f64, unit: None, log: false });
        }
        Ok(out)
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        let h = self.h;
        let a = self.api.clone();
        let clamp = |r: Option<(f64, f64, f64)>, v: f64| -> Option<f64> { r.map(|(lo, hi, _)| v.clamp(lo, hi)) };
        match id {
            CTRL_EXPOSURE_US => {
                let v = clamp(self.caps.exposure, value).ok_or_else(|| Error::Unsupported("exposure on this camera".into()))?;
                self.stop();
                a.set(h, ctl::EXPOSURE, v).map_err(|rc| fail("exposure", rc, &a))?;
                self.exposure_us = v;
                Ok(())
            }
            CTRL_GAIN => {
                let v = clamp(self.caps.gain, value).ok_or_else(|| Error::Unsupported("gain on this camera".into()))?;
                self.stop();
                a.set(h, ctl::GAIN, v).map_err(|rc| fail("gain", rc, &a))?;
                self.gain = v;
                Ok(())
            }
            CTRL_OFFSET => {
                let v = clamp(self.caps.offset, value).ok_or_else(|| Error::Unsupported("offset on this camera".into()))?;
                self.stop();
                a.set(h, ctl::OFFSET, v).map_err(|rc| fail("offset", rc, &a))?;
                self.offset = v;
                Ok(())
            }
            CTRL_USB_TRAFFIC => {
                let v = clamp(self.caps.usb_traffic, value).ok_or_else(|| Error::Unsupported("USB traffic on this camera".into()))?;
                self.stop();
                a.set(h, ctl::USBTRAFFIC, v).map_err(|rc| fail("USB traffic", rc, &a))?;
                self.usb_traffic = v;
                Ok(())
            }
            CTRL_USB_SPEED => {
                let v = clamp(self.caps.speed, value).ok_or_else(|| Error::Unsupported("transfer speed on this camera".into()))?;
                self.stop();
                a.set(h, ctl::SPEED, v).map_err(|rc| fail("transfer speed", rc, &a))?;
                self.speed = v;
                Ok(())
            }
            CTRL_HIGH_BIT_DEPTH => {
                if !(self.caps.bits8 && self.caps.bits16) {
                    return Err(Error::Unsupported("bit depth on this camera".into()));
                }
                self.stop();
                self.bits16 = value >= 0.5;
                self.apply_bits()
            }
            _ => Err(Error::Invalid(format!("unknown control {id}"))),
        }
    }

    fn sensor_size(&self) -> Option<(u32, u32)> { Some(self.sensor) }

    fn pixel_size_um(&self) -> Option<f64> { (self.pixel_um > 0.0).then_some(self.pixel_um) }

    fn roi(&self) -> Option<Roi> { Some(self.roi) }

    fn roi_limits(&self) -> RoiLimits { roi_limits_for(self.bin) }

    fn set_roi(&mut self, roi: Roi) -> Result<()> {
        let fitted = fit_roi(roi, self.sensor, &roi_limits_for(self.bin)).map_err(Error::Invalid)?;
        self.stop();
        let before = self.roi;
        self.roi = fitted;
        if let Err(e) = self.apply_roi() {
            self.roi = before;
            return Err(e);
        }
        Ok(())
    }

    fn read_modes(&self) -> Vec<ReadMode> { self.read_modes.clone() }

    fn read_mode(&self) -> usize { self.read_mode }

    /// `SetQHYCCDReadMode` before a new `InitQHYCCD` (a QHY294 changes its resolution with it): the stream stops, everything is applied again, the geometry and the
    /// ranges are read again and the region is the whole new sensor. On a failure the old mode is put back (as INDI does) and the error returned.
    fn set_read_mode(&mut self, i: usize) -> Result<()> {
        if self.read_modes.is_empty() || self.api.set_read_mode.is_none() {
            return Err(Error::Unsupported("read modes on this camera".into()));
        }
        if i >= self.read_modes.len() {
            return Err(Error::Invalid(format!("this camera has {} read mode(s), not a number {i}", self.read_modes.len())));
        }
        if i == self.read_mode {
            return Ok(());
        }
        self.stop();
        let old = self.read_mode;
        match self.init_in_read_mode(i) {
            Ok(()) => {
                self.read_mode = i;
                log::info!("QHY {}: read mode {} ({}), frame {} x {}", self.model, i, self.read_modes[i].name, self.sensor.0, self.sensor.1);
                Ok(())
            }
            Err(e) => {
                if let Err(e2) = self.init_in_read_mode(old) {
                    log::warn!("QHY {}: the old read mode could not be put back either: {e2}", self.model);
                }
                Err(e)
            }
        }
    }

    fn binning_modes(&self) -> Vec<u32> { self.bins.clone() }

    fn binning(&self) -> u32 { self.bin }

    fn set_binning(&mut self, bin: u32) -> Result<()> {
        if !self.bins.contains(&bin) {
            return Err(Error::Invalid(format!("this camera does not bin {bin} x {bin} (it offers {:?})", self.bins)));
        }
        self.stop();
        let (old_bin, old_roi) = (self.bin, self.roi);
        self.bin = bin;
        self.roi = full_roi(self.sensor, bin);
        let a = self.api.clone();
        let hp = self.h as Handle;
        let r = a.call(|| unsafe { (a.set_bin)(hp, bin, bin) }).map_err(|rc| fail("binning", rc, &a)).and_then(|_| self.apply_roi());
        if r.is_err() {
            self.bin = old_bin;
            self.roi = old_roi;
        }
        r
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        self.arm()?;
        match self.mode {
            Mode::Live => self.capture_live(timeout),
            Mode::Single => self.capture_single(timeout),
        }
    }

    fn housekeeping(&mut self) {
        self.cooler_keepalive();
    }

    /// The cooler as the camera reports it (nothing is written here). `on` is the user's switch, or a cooler that runs (power above zero) whoever started it; the target is
    /// the one the SDK holds while the cooler is on (what regulation uses), else the user's last choice, else what the SDK holds.
    fn cooler(&mut self) -> Option<CoolerStatus> {
        if !self.caps.cooler {
            return None;
        }
        self.cooler_keepalive();
        let (a, h) = (self.api.clone(), self.h);
        let pwm = a.get(h, ctl::CURPWM);
        let power_pct = if pwm.is_finite() && (0.0..=255.0).contains(&pwm) { Some(pwm * 100.0 / 255.0) } else { None };
        let held = Some(a.get(h, ctl::COOLER)).filter(|t| t.is_finite() && t.abs() < 150.0);
        let target_c = if self.cool_on { held.or(self.cool_target) } else { self.cool_target.or(held) };
        let (lo, hi) = self.cooler_limits();
        // a target the SDK holds from before that lies outside the camera's own range (a real miniCam8M held -100 with a range of -50 to 50) is not a
        // target anybody chose: it is shown as 0 C (kept in range), so switching on does not send a value the slider cannot show
        let target_c = target_c.map(|t| if t < lo || t > hi { 0f64.clamp(lo, hi) } else { t });
        let heater = self.caps.heater.map(|(min, max, _)| { let v = a.get(h, ctl::HEATINGBOARD); v > min && v <= max });
        Some(CoolerStatus {
            on: self.cool_on || power_pct.is_some_and(|p| p > 0.5),
            target_c: target_c.map(|t| t.round()),
            target_min_c: Some(lo),
            target_max_c: Some(hi),
            power_pct,
            fan: None,
            heater,
        })
    }

    /// The USER's cooler control (ADR 0055): a target is stored and, if the cooler is on, written; `on` switches the cooler on with that target (a request that
    /// carries none and a user who never chose one is refused: the driver never picks a target) or off at once (`CONTROL_MANULPWM` 0, no gradual warm-up). Nothing is written
    /// for a target while the cooler is off. There is no fan switch on a QHY camera; the anti-dew heater only where the SDK lists `CONTROL_HEATINGBOARD`.
    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        if !self.caps.cooler {
            return Err(Error::Unsupported("cooler on this camera".into()));
        }
        if req.fan.is_some() {
            return Err(Error::Unsupported("fan on this camera".into()));
        }
        if req.heater.is_some() && self.caps.heater.is_none() {
            return Err(Error::Unsupported("anti-dew heater on this camera".into()));
        }
        // validate everything before changing anything
        let (lo, hi) = self.cooler_limits();
        let target = match req.target_c {
            Some(t) if !t.is_finite() => return Err(Error::Invalid("the target temperature is not a number".into())),
            Some(t) => Some(t.round().clamp(lo, hi)),
            None => None,
        };
        if req.on == Some(true) && target.or(self.cool_target).is_none() {
            return Err(Error::Invalid("choose a target temperature first: SkyCtl does not pick one for the cooler".into()));
        }
        let a = self.api.clone();
        if let Some(t) = target {
            self.cool_target = Some(t);
        }
        match req.on {
            Some(true) => {
                self.cool_on = true;
                if let Err(e) = self.send_cooler_target() {
                    self.cool_on = false; // the camera did not take it: the cooler is not on in the app either
                    return Err(e);
                }
            }
            Some(false) => {
                self.cool_on = false; // the keep-alive stops first, whatever the write below says
                a.set(self.h, ctl::MANULPWM, 0.0).map_err(|rc| fail("cooler off", rc, &a))?;
            }
            None if target.is_some() && self.cool_on => self.send_cooler_target()?,
            None => {}
        }
        if let (Some(on), Some((min, max, _))) = (req.heater, self.caps.heater) {
            a.set(self.h, ctl::HEATINGBOARD, if on { max } else { min }).map_err(|rc| fail("anti-dew heater", rc, &a))?;
        }
        Ok(())
    }

    fn temperature_c(&mut self) -> Option<f64> {
        self.cooler_keepalive();
        if !self.caps.temperature {
            return None;
        }
        let t = self.api.get(self.h, ctl::CURTEMP);
        (t.is_finite() && t.abs() < 150.0).then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn colour_ids_map_to_the_patterns_of_the_header() {
        assert_eq!(bayer_from_id(1), Some(BayerPattern::Gbrg));
        assert_eq!(bayer_from_id(2), Some(BayerPattern::Grbg));
        assert_eq!(bayer_from_id(3), Some(BayerPattern::Bggr));
        assert_eq!(bayer_from_id(4), Some(BayerPattern::Rggb));
        // a mono camera answers with the error code, not an id
        assert_eq!(bayer_from_id(0), None);
        assert_eq!(bayer_from_id(ERR), None);
        assert_eq!(bayer_from_id(5), None);
    }

    /// The numbers of `ctl` are those of the enum in the header we ship: a new SDK that renumbers it fails here.
    #[test]
    fn control_ids_are_the_ones_of_the_vendored_header() {
        let h = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../vendor/qhy/include/qhyccdstruct.h")).unwrap();
        let ids = parse_control_ids(&h);
        for (name, n) in [
            ("CONTROL_GAIN", ctl::GAIN), ("CONTROL_OFFSET", ctl::OFFSET), ("CONTROL_EXPOSURE", ctl::EXPOSURE), ("CONTROL_SPEED", ctl::SPEED),
            ("CONTROL_TRANSFERBIT", ctl::TRANSFERBIT), ("CONTROL_USBTRAFFIC", ctl::USBTRAFFIC), ("CONTROL_CURTEMP", ctl::CURTEMP), ("CONTROL_CURPWM", ctl::CURPWM),
            ("CONTROL_MANULPWM", ctl::MANULPWM), ("CONTROL_COOLER", ctl::COOLER), ("CAM_COLOR", ctl::CAM_COLOR), ("CAM_BIN1X1MODE", ctl::CAM_BIN1X1MODE),
            ("CAM_BIN2X2MODE", ctl::CAM_BIN2X2MODE), ("CAM_BIN3X3MODE", ctl::CAM_BIN3X3MODE), ("CAM_BIN4X4MODE", ctl::CAM_BIN4X4MODE), ("CAM_8BITS", ctl::CAM_8BITS),
            ("CAM_16BITS", ctl::CAM_16BITS), ("OutputDataActualBits", ctl::OUTPUT_ACTUAL_BITS), ("OutputDataAlignment", ctl::OUTPUT_ALIGNMENT),
            ("CAM_BIN6X6MODE", ctl::CAM_BIN6X6MODE), ("CONTROL_CFWPORT", ctl::CFWPORT), ("CONTROL_CFWSLOTSNUM", ctl::CFWSLOTSNUM), ("CAM_BIN8X8MODE", ctl::CAM_BIN8X8MODE), ("CONTROL_HEATINGBOARD", ctl::HEATINGBOARD),
        ] {
            assert_eq!(ids.get(name).copied(), Some(n), "{name} in qhyccdstruct.h");
        }
        // the Bayer ids too
        assert!(h.contains("BAYER_GB = 1,") && h.contains("BAYER_GR,") && h.contains("BAYER_BG,") && h.contains("BAYER_RG"));
    }

    /// The members of `enum CONTROL_ID`: numbered by position, `= N` resets the count (comments and the commented-out names are skipped).
    fn parse_control_ids(h: &str) -> HashMap<String, i32> {
        let start = h.find("enum CONTROL_ID").unwrap();
        let body = &h[start..];
        let body = &body[body.find('{').unwrap() + 1..body.find("};").unwrap()];
        // drop /* ... */ and // ... comments
        let mut clean = String::new();
        let mut rest = body;
        while let Some(i) = rest.find("/*") {
            clean.push_str(&rest[..i]);
            rest = &rest[rest[i..].find("*/").map_or(rest.len(), |j| i + j + 2)..];
        }
        clean.push_str(rest);
        let clean: String = clean.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        let mut out = HashMap::new();
        let mut next = 0;
        for item in clean.split(',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            let (name, val) = match item.split_once('=') {
                Some((n, v)) => (n.trim(), Some(v.trim().parse::<i32>().unwrap())),
                None => (item, None),
            };
            if let Some(v) = val { next = v; }
            out.insert(name.to_string(), next);
            next += 1;
        }
        out
    }

    #[test]
    fn the_header_parser_counts_by_position() {
        let ids = parse_control_ids("enum CONTROL_ID\n{\n A = 0, //x\n /*1*/ B,\n /*5*/ C=5,\n D,\n};");
        assert_eq!((ids["A"], ids["B"], ids["C"], ids["D"]), (0, 1, 5, 6));
    }

    #[test]
    fn regions_are_taken_in_binned_pixels_and_rounded_to_the_steps() {
        let lim = roi_limits_for(1);
        assert_eq!((lim.step_x, lim.step_y, lim.step_w, lim.step_h, lim.min_w), (2, 2, 4, 2, 64));
        let lim2 = roi_limits_for(2);
        assert_eq!((lim2.step_x, lim2.step_w, lim2.step_h, lim2.min_w), (4, 8, 4, 128));
        // an IMX585 sized sensor
        assert_eq!(full_roi((3856, 2180), 1), Roi { x: 0, y: 0, width: 3856, height: 2180 });
        assert_eq!(full_roi((3856, 2180), 2), Roi { x: 0, y: 0, width: 3856, height: 2180 });
        assert_eq!(full_roi((3857, 2181), 1), Roi { x: 0, y: 0, width: 3856, height: 2180 }, "odd sizes are rounded down");
        // a request is fitted, then divided by the bin
        let r = fit_roi(Roi { x: 13, y: 7, width: 1001, height: 801 }, (3856, 2180), &roi_limits_for(2)).unwrap();
        assert_eq!(r, Roi { x: 12, y: 8, width: 1000, height: 800 });
        assert_eq!(binned_region(r, 2), (6, 4, 500, 400));
        assert_eq!(binned_region(r, 1), (12, 8, 1000, 800));
        assert!(fit_roi(Roi { x: 0, y: 0, width: 100, height: 100 }, (3856, 2180), &roi_limits_for(2)).unwrap_err().contains("at least"));
        // the region is always inside the sensor, even at the far corner
        let far = fit_roi(Roi { x: 3800, y: 2100, width: 56, height: 80 }, (3856, 2180), &RoiLimits { min_w: 16, min_h: 16, ..roi_limits_for(1) }).unwrap();
        assert!(far.x + far.width <= 3856 && far.y + far.height <= 2180, "{far:?}");
    }

    fn words(v: &[u16]) -> Vec<u8> {
        v.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_alignment_of_a_16_bit_frame_is_judged_from_the_pixels() {
        // 12 valid bits low-aligned: values below 4096 with set low bits
        assert_eq!(judge_alignment(&words(&[0x0abc, 0x0123, 0x0fff, 0x0001]), 12), Some(Align::Low));
        // the same values shifted up by 4: the low four bits are all zero
        assert_eq!(judge_alignment(&words(&[0xabc0, 0x1230, 0xfff0, 0x0010]), 12), Some(Align::High));
        // a dark frame cannot say; a full-range frame is left alone; 16 valid bits is nothing to judge
        assert_eq!(judge_alignment(&words(&[0, 0, 0, 0]), 12), None);
        assert_eq!(judge_alignment(&words(&[0xabcd, 0x1234]), 12), None);
        assert_eq!(judge_alignment(&words(&[0x0abc]), 16), None);
        assert_eq!(judge_alignment(&[], 12), None);
        // 14 bits: two bits to move
        assert_eq!(judge_alignment(&words(&[0x3fff, 0x0001]), 14), Some(Align::Low));
        assert_eq!(judge_alignment(&words(&[0xfffc, 0x0004]), 14), Some(Align::High));
        let mut d = words(&[0x0abc, 0x0001]);
        shift_up(&mut d, 12);
        assert_eq!(d, words(&[0xabc0, 0x0010]));
        let mut same = words(&[0x1234]);
        shift_up(&mut same, 16);
        assert_eq!(same, words(&[0x1234]));
    }

    #[test]
    fn live_mode_up_to_a_second_single_frame_above() {
        assert_eq!(mode_for(1_000.0), Mode::Live);
        assert_eq!(mode_for(1_000_000.0), Mode::Live);
        assert_eq!(mode_for(1_000_001.0), Mode::Single);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-qhy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(not(windows))] // pins the Unix library names
    #[test]
    fn override_first_then_the_bundled_copy_then_the_system_names() {
        let d = tmp("bundled");
        std::fs::write(d.join("libqhyccd.so"), b"x").unwrap();
        let bundled = d.join("libqhyccd.so").to_string_lossy().into_owned();
        let n = candidates_in(Some("/opt/sdk/libqhyccd.so.20".into()), &[d.clone()]);
        assert_eq!(n[0], "/opt/sdk/libqhyccd.so.20", "the override leads");
        assert_eq!(n[1], bundled, "then the bundled copy");
        assert!(n.len() > 2 && n[2..].iter().all(|x| !x.contains('/')), "then bare names for the system loader: {n:?}");
        assert_eq!(candidates_in(None, &[d.clone()])[0], bundled);
        let none = candidates_in(None, &[PathBuf::from("/nonexistent/lib")]);
        assert!(none.iter().all(|x| !x.contains('/')), "{none:?}");
        assert_eq!(candidates_in(Some("  ".into()), &[PathBuf::from("/nonexistent")]), candidates_in(None, &[PathBuf::from("/nonexistent")]), "a blank override is none");
        if cfg!(target_os = "linux") {
            assert!(none.contains(&"libqhyccd.so.20".to_string()) && none.contains(&"libqhyccd.so".to_string()));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn loaders_are_the_devices_of_vendor_1618_with_a_product_id_of_the_rules() {
        let bus = tmp("sysfs");
        let mk = |name: &str, vid: &str, pid: &str, num: u32| {
            let d = bus.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("idVendor"), format!("{vid}\n")).unwrap();
            std::fs::write(d.join("idProduct"), format!("{pid}\n")).unwrap();
            std::fs::write(d.join("devnum"), format!("{num}\n")).unwrap();
        };
        mk("1-1", "1d6b", "0002", 1); // a hub
        mk("1-2", "1618", "0585", 7); // a QHY5III585 waiting for firmware
        mk("1-3", "1618", "0586", 8); // the same kind of camera, running (not in the rules)
        mk("1-4", "1618", "c268", 9); // a QHY268 loader
        let devs = qhy_usb_devices(&bus);
        assert_eq!(devs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["1-2", "1-3", "1-4"]);
        assert_eq!(loaders(&devs).iter().map(|d| d.product).collect::<Vec<_>>(), [0x0585, 0xc268]);
        // the table has every id once, sorted, with the loaders the rules name
        assert!(LOADER_IDS.windows(2).all(|w| w[0] < w[1]));
        assert!(LOADER_IDS.contains(&0x0585) && LOADER_IDS.contains(&0xc268) && LOADER_IDS.contains(&0xc600) && LOADER_IDS.contains(&0x0462));
        let _ = std::fs::remove_dir_all(&bus);
    }

    #[test]
    fn the_loader_table_is_the_one_of_qhys_rules() {
        // the rules file is not in the repository (QHY's SDK is not committed); the count and the ends are pinned so a hand edit shows
        assert_eq!((LOADER_IDS.len(), LOADER_IDS[0], LOADER_IDS[103]), (104, 0x0174, 0xe991));
    }

    #[test]
    fn the_hot_plug_step_does_nothing_while_a_search_holds_the_driver() {
        let _search = lock(&SEARCH);
        assert!(!firmware_on_hotplug(), "a search is in progress: the hot-plug step leaves it alone");
    }

    #[test]
    fn firmware_is_looked_for_in_the_override_the_package_then_the_systems_folders() {
        let c = firmware_candidates(Some("/my/fw".into()), &[PathBuf::from("/opt/skyctl/lib")]);
        assert_eq!(c[0], PathBuf::from("/my/fw"));
        assert_eq!(c[1], PathBuf::from("/opt/skyctl/lib/qhy-firmware"));
        assert!(c.contains(&PathBuf::from("/lib/firmware/qhy")) && c.contains(&PathBuf::from("/usr/lib/firmware/qhy")));
        assert_eq!(firmware_candidates(Some(" ".into()), &[]).len(), 2, "a blank override is none");
        let empty = tmp("fw-empty");
        let full = tmp("fw-full");
        std::fs::write(full.join("QHY268.img"), b"x").unwrap();
        assert_eq!(firmware_dir_in(&[PathBuf::from("/nonexistent"), empty.clone(), full.clone()]), Some(full.clone()), "the first folder that holds an image");
        assert_eq!(firmware_dir_in(&[empty.clone()]), None);
        for p in [empty, full] { let _ = std::fs::remove_dir_all(p); }
    }

    #[test]
    fn two_cameras_of_a_kind_tell_apart_by_the_end_of_their_serial_number() {
        let l = vec![("QHY5III585C-1111111111111111".to_string(), "QHY5III585C".to_string()), ("QHY5III462C-22222222".to_string(), "QHY5III462C".to_string())];
        let i = infos_of(&l);
        assert_eq!(i[0].name, "QHY5III585C");
        assert_eq!(i[1].name, "QHY5III462C");
        assert!(i.iter().all(|c| c.driver == "qhy"));
        let two = vec![("QHY5III585C-AAAA1111".to_string(), "QHY5III585C".to_string()), ("QHY5III585C-BBBB2222".to_string(), "QHY5III585C".to_string())];
        let i = infos_of(&two);
        assert_eq!((i[0].name.as_str(), i[1].name.as_str()), ("QHY5III585C (...1111)", "QHY5III585C (...2222)"));
    }
}
