//! ToupTek cameras (and the OEM brands built on the same SDK) through the vendor library `libtoupcam`, loaded at run time.
//!
//! Like the ZWO driver (ADR 0014), the library is opened with `dlopen` (via `libloading`), never linked: the driver builds without
//! it, and a missing library gives a friendly error. The `.deb` ships ToupTek's `libtoupcam.so` in `/opt/skyctl/lib` (ADR 0043,
//! addendum for ToupTek, 2026-12-14). Search order, first hit wins: `SKYCTL_TOUPCAM_LIB` (a full path), the bundled copy, then
//! the system's names (the `libtoupcam` package of the INDI third-party drivers, `/usr/local/lib`).
//!
//! Written from `toupcam.h` (SDK 60, as shipped in indi-3rdparty) and INDI's `indi_toupbase` driver; checked against a fake
//! library only. The ToupTek filter wheels (EFW) enumerate through the same library: they are left out of the camera list here and
//! driven by the filter wheel crate.
//!
//! Capture uses the SDK's pull mode: `Toupcam_StartPullModeWithCallback` once, the callback counts `TOUPCAM_EVENT_IMAGE`, and
//! `capture` waits for one and pulls it with `Toupcam_PullImageWithRowPitchV2`. Frames are RAW (`TOUPCAM_OPTION_RAW` = 1): the
//! sensor's own data, mono or a Bayer mosaic. In 16-bit mode the SDK gives the sensor's bit depth (12 bits on the IMX290) in the low
//! bits of each 16-bit word; the driver shifts it up so a 16-bit frame uses the full range, as the ZWO SDK does.
//! Changing a setting stops the stream first; the next `capture` restarts it (like the ZWO and Player One drivers).

use libloading::Library;
use skyctl_core::camera::*;
use skyctl_core::{Error, Frame, PixelFormat, Result};
use std::ffi::{c_char, c_int, c_uint, c_ushort, c_void};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const DRIVER: &str = "toupcam";
const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "ToupTek SDK (libtoupcam) not found. The SkyCtl package ships it in /opt/skyctl/lib (a package built without it, a developer build or another CPU architecture has none): install the libtoupcam package of the INDI drivers (on Ubuntu: sudo add-apt-repository ppa:mutlaqja/ppa && sudo apt install libtoupcam), or download ToupTek's SDK (toupcamsdk, linux/x64 or linux/arm64/glibc) and set SKYCTL_TOUPCAM_LIB to the full path of its libtoupcam.so, then restart the app: sudo systemctl restart skyctl" } else { "ToupTek SDK (libtoupcam) not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture ToupTek's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_TOUPCAM_LIB to the full path of the library, then restart SkyCtl." };

pub(crate) const TOUPCAM_MAX: usize = 128;
// TOUPCAM_FLAG_xxx (toupcam.h)
pub(crate) const FLAG_ROI_HARDWARE: u64 = 0x0000_0008;
pub(crate) const FLAG_MONO: u64 = 0x0000_0010;
pub(crate) const FLAG_TEC: u64 = 0x0000_0080;
pub(crate) const FLAG_GETTEMPERATURE: u64 = 0x0000_0400;
pub(crate) const FLAG_RAW10: u64 = 0x0000_1000;
pub(crate) const FLAG_RAW12: u64 = 0x0000_2000;
pub(crate) const FLAG_RAW14: u64 = 0x0000_4000;
pub(crate) const FLAG_RAW16: u64 = 0x0000_8000;
pub(crate) const FLAG_BLACKLEVEL: u64 = 0x0040_0000;
pub(crate) const FLAG_FAN: u64 = 0x0001_0000;
pub(crate) const FLAG_TEC_ONOFF: u64 = 0x0002_0000;
pub(crate) const FLAG_FILTERWHEEL: u64 = 0x0000_1000_0000_0000;
// TOUPCAM_OPTION_xxx
pub(crate) const OPTION_RAW: u32 = 0x04;
pub(crate) const OPTION_BITDEPTH: u32 = 0x06;
pub(crate) const OPTION_FAN: u32 = 0x07;
pub(crate) const OPTION_TEC: u32 = 0x08;
pub(crate) const OPTION_TECTARGET: u32 = 0x0f;
pub(crate) const OPTION_TEC_VOLTAGE: u32 = 0x20;
pub(crate) const OPTION_TEC_VOLTAGE_MAX: u32 = 0x21;
pub(crate) const OPTION_TECTARGET_RANGE: u32 = 0x6d;
pub(crate) const OPTION_TRIGGER: u32 = 0x0b;
pub(crate) const OPTION_BLACKLEVEL: u32 = 0x15;
pub(crate) const OPTION_FILTERWHEEL_SLOT: u32 = 0x48;
pub(crate) const OPTION_FILTERWHEEL_POSITION: u32 = 0x49;
// events
const EVENT_IMAGE: u32 = 0x0004;
const EVENT_ERROR: u32 = 0x0080;
const EVENT_DISCONNECTED: u32 = 0x0081;
const EVENT_NOFRAMETIMEOUT: u32 = 0x0082;
// HRESULT
pub(crate) const E_PENDING: i32 = 0x8000_000Au32 as i32;
/// `TOUPCAM_BLACKLEVEL8_MAX`: the black level range at 8 bits; it scales with the bit depth.
const BLACKLEVEL8_MAX: i32 = 31;

const CTRL_GAIN_LABEL: &str = "Gain (%)";

/// A device the library lists (a camera or a filter wheel).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dev {
    pub display: String,
    /// Opaque id for `Toupcam_Open`.
    pub id: String,
    pub flag: u64,
    pub pixel_um: f64,
    /// The first (full) preview resolution.
    pub max_w: u32,
    pub max_h: u32,
}

/// Events the SDK reports through the pull-mode callback, counted until `capture` takes them.
#[derive(Default)]
pub(crate) struct Signal {
    state: Mutex<SigState>,
    cv: Condvar,
}
#[derive(Default)]
struct SigState {
    images: u32,
    /// The last error event (`EVENT_ERROR`, `EVENT_DISCONNECTED`, ...), cleared when the stream restarts.
    error: Option<u32>,
}

impl Signal {
    pub(crate) fn event(&self, ev: u32) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match ev {
            EVENT_IMAGE => s.images = s.images.saturating_add(1),
            EVENT_ERROR | EVENT_DISCONNECTED | EVENT_NOFRAMETIMEOUT => s.error = Some(ev),
            _ => return,
        }
        self.cv.notify_all();
    }
    fn reset(&self) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *s = SigState::default();
    }
    /// Waits for a frame: `Ok(true)` one is ready (and counted off), `Ok(false)` the time ran out, `Err(ev)` the SDK reported an error.
    fn wait(&self, timeout: Duration) -> std::result::Result<bool, u32> {
        let deadline = Instant::now() + timeout;
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(e) = s.error {
                return Err(e);
            }
            if s.images > 0 {
                s.images -= 1;
                return Ok(true);
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(false);
            }
            s = self.cv.wait_timeout(s, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

/// The SDK calls we use. `h` is the opaque handle `Toupcam_Open` returned; errors are the raw HRESULT.
pub(crate) trait Sdk: Send + Sync {
    fn enumerate(&self) -> Vec<Dev>;
    fn open(&self, id: &str) -> std::result::Result<usize, i32>;
    fn close(&self, h: usize);
    fn put_option(&self, h: usize, opt: u32, v: i32) -> std::result::Result<(), i32>;
    fn get_option(&self, h: usize, opt: u32) -> std::result::Result<i32, i32>;
    /// The device's serial number (32 characters), `Err` when the library or the device has none.
    fn serial(&self, h: usize) -> std::result::Result<String, i32>;
    fn auto_expo(&self, h: usize, on: bool) -> std::result::Result<(), i32>;
    fn expo_range(&self, h: usize) -> std::result::Result<(u32, u32, u32), i32>;
    fn get_expo(&self, h: usize) -> std::result::Result<u32, i32>;
    fn put_expo(&self, h: usize, us: u32) -> std::result::Result<(), i32>;
    fn gain_range(&self, h: usize) -> std::result::Result<(u16, u16, u16), i32>;
    fn get_gain(&self, h: usize) -> std::result::Result<u16, i32>;
    fn put_gain(&self, h: usize, g: u16) -> std::result::Result<(), i32>;
    /// FourCC and bits per pixel of the RAW data.
    fn raw_format(&self, h: usize) -> std::result::Result<(u32, u32), i32>;
    /// A zero size means the whole sensor.
    fn put_roi(&self, h: usize, x: u32, y: u32, w: u32, ht: u32) -> std::result::Result<(), i32>;
    fn temperature(&self, h: usize) -> std::result::Result<i16, i32>;
    fn start_pull(&self, h: usize, sig: &Arc<Signal>) -> std::result::Result<(), i32>;
    fn stop(&self, h: usize);
    /// Pulls the oldest frame into `buf`; returns its size.
    fn pull(&self, h: usize, buf: &mut [u8], bits: i32) -> std::result::Result<(u32, u32), i32>;
}

pub(crate) fn code_text(c: i32) -> &'static str {
    match c as u32 {
        0x8000_ffff => "unexpected (not allowed while the camera runs?)",
        0x8000_4001 => "not supported on this model",
        0x8007_000e => "out of memory",
        0x8007_0057 => "invalid argument (value out of range?)",
        0x8000_4003 => "invalid pointer",
        0x8000_4005 => "generic failure",
        0x8007_0005 if cfg!(windows) => "permission denied (is another program using the camera?)",
        0x8007_0005 => if cfg!(target_os = "linux") { "permission denied (is the udev rule of libtoupcam installed?)" } else { "permission denied (is another program using the camera?)" },
        0x8001_010e => "called from the wrong thread",
        0x8007_001f => "device not functioning (cable, USB port, power?)",
        0x8007_00aa => "busy (is another program using it?)",
        0x8000_000a => "no frame available yet",
        0x8001_011f => "timeout",
        _ => "unknown error",
    }
}

pub(crate) fn err(what: &str, c: i32) -> Error {
    Error::Camera(format!("ToupTek {what}: {} (0x{:08x})", code_text(c), c as u32))
}

fn cstr(a: &[c_char]) -> String {
    let b: Vec<u8> = a.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

// ------------------------------------------------------------------ the real library

/// The character of the SDK's model names, device ids and version: `wchar_t` in toupcam.h on Windows ("we always use UNICODE"), `char` elsewhere.
#[cfg(windows)]
type Tchar = u16;
#[cfg(not(windows))]
type Tchar = c_char;

#[cfg(windows)]
fn tstr(a: &[Tchar]) -> String {
    let n = a.iter().position(|c| *c == 0).unwrap_or(a.len());
    String::from_utf16_lossy(&a[..n]).trim().to_string()
}
#[cfg(not(windows))]
fn tstr(a: &[Tchar]) -> String { cstr(a) }

/// A NUL-terminated copy of `s` in the SDK's characters; `None` when it holds a NUL.
fn to_tchars(s: &str) -> Option<Vec<Tchar>> {
    if s.contains('\0') {
        return None;
    }
    #[cfg(windows)]
    return Some(s.encode_utf16().chain([0]).collect());
    #[cfg(not(windows))]
    Some(s.bytes().chain([0]).map(|b| b as c_char).collect())
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawResolution {
    width: c_uint,
    height: c_uint,
}

#[repr(C)]
struct RawModelV2 {
    name: *const Tchar,
    flag: u64,
    maxspeed: c_uint,
    preview: c_uint,
    still: c_uint,
    maxfanspeed: c_uint,
    ioctrol: c_uint,
    xpixsz: f32,
    ypixsz: f32,
    res: [RawResolution; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawDeviceV2 {
    displayname: [Tchar; 64],
    id: [Tchar; 64],
    model: *const RawModelV2,
}

#[repr(C)]
#[derive(Default)]
struct RawFrameInfoV2 {
    width: c_uint,
    height: c_uint,
    flag: c_uint,
    seq: c_uint,
    timestamp: u64,
}

type Handle = *mut c_void;
type EventCb = unsafe extern "C" fn(c_uint, *mut c_void);
type FnEnum = unsafe extern "C" fn(*mut RawDeviceV2) -> c_uint;
type FnOpen = unsafe extern "C" fn(*const Tchar) -> Handle;
type FnClose = unsafe extern "C" fn(Handle);
type FnPutOpt = unsafe extern "C" fn(Handle, c_uint, c_int) -> c_int;
type FnSerial = unsafe extern "C" fn(Handle, *mut c_char) -> c_int;
type FnGetOpt = unsafe extern "C" fn(Handle, c_uint, *mut c_int) -> c_int;
type FnPutInt = unsafe extern "C" fn(Handle, c_int) -> c_int;
type FnRange32 = unsafe extern "C" fn(Handle, *mut c_uint, *mut c_uint, *mut c_uint) -> c_int;
type FnGet32 = unsafe extern "C" fn(Handle, *mut c_uint) -> c_int;
type FnPut32 = unsafe extern "C" fn(Handle, c_uint) -> c_int;
type FnRange16 = unsafe extern "C" fn(Handle, *mut c_ushort, *mut c_ushort, *mut c_ushort) -> c_int;
type FnGet16 = unsafe extern "C" fn(Handle, *mut c_ushort) -> c_int;
type FnPut16 = unsafe extern "C" fn(Handle, c_ushort) -> c_int;
type FnRawFormat = unsafe extern "C" fn(Handle, *mut c_uint, *mut c_uint) -> c_int;
type FnRoi = unsafe extern "C" fn(Handle, c_uint, c_uint, c_uint, c_uint) -> c_int;
type FnTemp = unsafe extern "C" fn(Handle, *mut i16) -> c_int;
type FnStartPull = unsafe extern "C" fn(Handle, EventCb, *mut c_void) -> c_int;
type FnStop = unsafe extern "C" fn(Handle) -> c_int;
type FnPull = unsafe extern "C" fn(Handle, *mut c_void, c_int, c_int, *mut RawFrameInfoV2) -> c_int;

struct RealSdk {
    _lib: Library,
    /// `Toupcam_Version()` (for example `60.32226.20260808`), when the library has it.
    version: Option<String>,
    /// The file that was loaded (from `/proc/self/maps`, else the name it was opened by).
    path: String,
    enum_v2: FnEnum,
    open: FnOpen,
    close: FnClose,
    put_option: FnPutOpt,
    get_option: FnGetOpt,
    /// `Toupcam_get_SerialNumber`: missing from old libraries, so optional.
    serial: Option<FnSerial>,
    auto_expo: FnPutInt,
    expo_range: FnRange32,
    get_expo: FnGet32,
    put_expo: FnPut32,
    gain_range: FnRange16,
    get_gain: FnGet16,
    put_gain: FnPut16,
    raw_format: FnRawFormat,
    put_roi: FnRoi,
    temperature: FnTemp,
    start_pull: FnStartPull,
    stop: FnStop,
    pull: FnPull,
    /// The signals handed to the SDK as callback context, kept alive while a handle may still call back.
    signals: Mutex<Vec<(usize, Arc<Signal>)>>,
}

unsafe extern "C" fn on_event(ev: c_uint, ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: ctx is the pointer of an `Arc<Signal>` kept in `RealSdk::signals` until the handle is stopped and closed.
    let sig = unsafe { &*(ctx as *const Signal) };
    sig.event(ev);
}

fn hr(c: c_int) -> std::result::Result<(), i32> {
    // S_FALSE (1) is a success too ("nothing to change")
    if c >= 0 { Ok(()) } else { Err(c) }
}

/// The library names to try, in order: the override (`SKYCTL_TOUPCAM_LIB`), the copy that ships with SkyCtl (`/opt/skyctl/lib`, or `lib/`
/// beside the binary), then the system's names. The macOS name only on macOS: on Linux a `.dylib` can never load, and as the last name tried its
/// error ("libtoupcam.dylib: cannot open shared object file") was the one reported.
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

fn candidates_in(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    let over = over.filter(|p| !p.trim().is_empty());
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["toupcam.dll"], &["toupcam.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") { &["libtoupcam.dylib"] } else { &["libtoupcam.so", "libtoupcam.so.60", "libtoupcam.so.57", "libtoupcam.so.1"] };
    skyctl_core::vendorlib::candidates(over, dirs, &["libtoupcam.so"], system)
}

impl RealSdk {
    fn load() -> std::result::Result<RealSdk, String> {
        let names = candidate_names(std::env::var("SKYCTL_TOUPCAM_LIB").ok());
        // the FIRST failure is the one said: the override, else libtoupcam.so (the later names are fallbacks, and their errors hid the real one)
        let mut first = String::new();
        for n in &names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => {
                    let s = Self::bind(l, n)?;
                    log::info!("ToupTek SDK {} loaded from {}{}", s.version.as_deref().unwrap_or("(version unknown)"), s.path, skyctl_core::vendorlib::origin_note(&s.path));
                    return Ok(s);
                }
                Err(e) => {
                    if first.is_empty() { first = e.to_string(); }
                }
            }
        }
        if cfg!(windows) {
            let tried: Vec<(String, String)> = names.iter().map(|n| (n.clone(), first.clone())).collect();
            return Err(skyctl_core::vendorlib::windows_load_error("ToupTek's camera library", "toupcam.dll", "ToupTek's SDK (toupcamsdk, win/x64)", "SKYCTL_TOUPCAM_LIB", None, &tried, |p| std::path::Path::new(p).is_file()));
        }
        Err(format!("{INSTALL_HINT} ({first})"))
    }

    fn bind(lib: Library, name: &str) -> std::result::Result<RealSdk, String> {
        type FnVersion = unsafe extern "C" fn() -> *const Tchar;
        // SAFETY: `const char* Toupcam_Version()` (`const wchar_t*` on Windows) in toupcam.h, a static string.
        let version = unsafe { lib.get::<FnVersion>(b"Toupcam_Version\0") }.ok().and_then(|f| {
            let p = unsafe { f() };
            if p.is_null() {
                return None;
            }
            // SAFETY: NUL-terminated (a version string of a few dozen characters).
            let len = (0..64).take_while(|i| unsafe { *p.add(*i) } != 0).count();
            Some(tstr(unsafe { std::slice::from_raw_parts(p, len) })).filter(|v| !v.is_empty())
        });
        let path = loaded_path("toupcam").unwrap_or_else(|| name.to_string());
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match toupcam.h (the strings are `Tchar`; `__stdcall` on 64-bit Windows is the one C convention).
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }
                    .map_err(|e| format!("{} is missing {} (too old?): {e}", if cfg!(windows) { "toupcam.dll" } else { "libtoupcam" }, $n))?
            };
        }
        Ok(RealSdk {
            enum_v2: sym!("Toupcam_EnumV2", FnEnum),
            open: sym!("Toupcam_Open", FnOpen),
            close: sym!("Toupcam_Close", FnClose),
            put_option: sym!("Toupcam_put_Option", FnPutOpt),
            get_option: sym!("Toupcam_get_Option", FnGetOpt),
            // SAFETY: char sn[32] in toupcam.h.
            serial: unsafe { lib.get::<FnSerial>(b"Toupcam_get_SerialNumber\0") }.ok().map(|f| *f),
            auto_expo: sym!("Toupcam_put_AutoExpoEnable", FnPutInt),
            expo_range: sym!("Toupcam_get_ExpTimeRange", FnRange32),
            get_expo: sym!("Toupcam_get_ExpoTime", FnGet32),
            put_expo: sym!("Toupcam_put_ExpoTime", FnPut32),
            gain_range: sym!("Toupcam_get_ExpoAGainRange", FnRange16),
            get_gain: sym!("Toupcam_get_ExpoAGain", FnGet16),
            put_gain: sym!("Toupcam_put_ExpoAGain", FnPut16),
            raw_format: sym!("Toupcam_get_RawFormat", FnRawFormat),
            put_roi: sym!("Toupcam_put_Roi", FnRoi),
            temperature: sym!("Toupcam_get_Temperature", FnTemp),
            start_pull: sym!("Toupcam_StartPullModeWithCallback", FnStartPull),
            stop: sym!("Toupcam_Stop", FnStop),
            pull: sym!("Toupcam_PullImageWithRowPitchV2", FnPull),
            signals: Mutex::new(Vec::new()),
            version,
            path,
            _lib: lib,
        })
    }

    fn h(h: usize) -> Handle { h as Handle }
}

impl Sdk for RealSdk {
    fn enumerate(&self) -> Vec<Dev> {
        // SAFETY: RawDeviceV2 is plain data with a pointer; all-zero is valid and the SDK fills at most TOUPCAM_MAX entries.
        let mut arr: Vec<RawDeviceV2> = vec![unsafe { std::mem::zeroed() }; TOUPCAM_MAX];
        let n = (unsafe { (self.enum_v2)(arr.as_mut_ptr()) } as usize).min(TOUPCAM_MAX);
        arr.iter()
            .take(n)
            .map(|d| {
                // SAFETY: the SDK documents `model` as valid for the whole process.
                let m = unsafe { d.model.as_ref() };
                Dev {
                    display: tstr(&d.displayname),
                    id: tstr(&d.id),
                    flag: m.map_or(0, |m| m.flag),
                    pixel_um: m.map_or(0.0, |m| m.xpixsz as f64),
                    max_w: m.map_or(0, |m| m.res[0].width),
                    max_h: m.map_or(0, |m| m.res[0].height),
                }
            })
            .collect()
    }
    fn open(&self, id: &str) -> std::result::Result<usize, i32> {
        let c = to_tchars(id).ok_or(0x8007_0057u32 as i32)?;
        let h = unsafe { (self.open)(c.as_ptr()) };
        if h.is_null() { Err(0x8000_4005u32 as i32) } else { Ok(h as usize) }
    }
    fn close(&self, h: usize) {
        unsafe { (self.close)(Self::h(h)) };
        self.signals.lock().unwrap_or_else(|e| e.into_inner()).retain(|(k, _)| *k != h);
    }
    fn put_option(&self, h: usize, opt: u32, v: i32) -> std::result::Result<(), i32> {
        hr(unsafe { (self.put_option)(Self::h(h), opt, v) })
    }
    fn get_option(&self, h: usize, opt: u32) -> std::result::Result<i32, i32> {
        let mut v: c_int = 0;
        hr(unsafe { (self.get_option)(Self::h(h), opt, &mut v) })?;
        Ok(v)
    }
    fn serial(&self, h: usize) -> std::result::Result<String, i32> {
        let f = self.serial.ok_or(0x8000_4001u32 as i32)?;
        let mut sn = [0 as c_char; 33];
        hr(unsafe { f(Self::h(h), sn.as_mut_ptr()) })?;
        Ok(cstr(&sn))
    }
    fn auto_expo(&self, h: usize, on: bool) -> std::result::Result<(), i32> {
        hr(unsafe { (self.auto_expo)(Self::h(h), on as c_int) })
    }
    fn expo_range(&self, h: usize) -> std::result::Result<(u32, u32, u32), i32> {
        let (mut a, mut b, mut c) = (0, 0, 0);
        hr(unsafe { (self.expo_range)(Self::h(h), &mut a, &mut b, &mut c) })?;
        Ok((a, b, c))
    }
    fn get_expo(&self, h: usize) -> std::result::Result<u32, i32> {
        let mut v = 0;
        hr(unsafe { (self.get_expo)(Self::h(h), &mut v) })?;
        Ok(v)
    }
    fn put_expo(&self, h: usize, us: u32) -> std::result::Result<(), i32> { hr(unsafe { (self.put_expo)(Self::h(h), us) }) }
    fn gain_range(&self, h: usize) -> std::result::Result<(u16, u16, u16), i32> {
        let (mut a, mut b, mut c) = (0, 0, 0);
        hr(unsafe { (self.gain_range)(Self::h(h), &mut a, &mut b, &mut c) })?;
        Ok((a, b, c))
    }
    fn get_gain(&self, h: usize) -> std::result::Result<u16, i32> {
        let mut v = 0;
        hr(unsafe { (self.get_gain)(Self::h(h), &mut v) })?;
        Ok(v)
    }
    fn put_gain(&self, h: usize, g: u16) -> std::result::Result<(), i32> { hr(unsafe { (self.put_gain)(Self::h(h), g) }) }
    fn raw_format(&self, h: usize) -> std::result::Result<(u32, u32), i32> {
        let (mut f, mut b) = (0, 0);
        hr(unsafe { (self.raw_format)(Self::h(h), &mut f, &mut b) })?;
        Ok((f, b))
    }
    fn put_roi(&self, h: usize, x: u32, y: u32, w: u32, ht: u32) -> std::result::Result<(), i32> {
        hr(unsafe { (self.put_roi)(Self::h(h), x, y, w, ht) })
    }
    fn temperature(&self, h: usize) -> std::result::Result<i16, i32> {
        let mut t: i16 = 0;
        hr(unsafe { (self.temperature)(Self::h(h), &mut t) })?;
        Ok(t)
    }
    fn start_pull(&self, h: usize, sig: &Arc<Signal>) -> std::result::Result<(), i32> {
        let mut keep = self.signals.lock().unwrap_or_else(|e| e.into_inner());
        keep.retain(|(k, _)| *k != h);
        keep.push((h, sig.clone()));
        let ctx = Arc::as_ptr(sig) as *mut c_void;
        hr(unsafe { (self.start_pull)(Self::h(h), on_event, ctx) })
    }
    fn stop(&self, h: usize) { unsafe { (self.stop)(Self::h(h)) }; }
    fn pull(&self, h: usize, buf: &mut [u8], bits: i32) -> std::result::Result<(u32, u32), i32> {
        let mut info = RawFrameInfoV2::default();
        // rowPitch -1: rows packed with no padding
        hr(unsafe { (self.pull)(Self::h(h), buf.as_mut_ptr() as *mut c_void, bits, -1, &mut info) })?;
        Ok((info.width, info.height))
    }
}

/// The loaded library (or the reason it could not be loaded), shared by the cameras and the filter wheels.
pub(crate) fn sdk() -> std::result::Result<Arc<dyn Sdk>, String> {
    match real() {
        Ok(s) => Ok(s.clone() as Arc<dyn Sdk>),
        Err(e) => Err(e.clone()),
    }
}

/// The library, loaded once for the whole process.
fn real() -> &'static std::result::Result<Arc<RealSdk>, String> {
    SDK_CELL.get_or_init(|| RealSdk::load().map(Arc::new))
}

static SDK_CELL: OnceLock<std::result::Result<Arc<RealSdk>, String>> = OnceLock::new();

/// What is known without loading anything: `None` while the library has not been opened yet (the status must not be what loads a 70 MB library).
pub fn sdk_status_if_loaded() -> Option<SdkStatus> {
    Some(match SDK_CELL.get()? {
        Ok(s) => SdkStatus { version: s.version.clone(), path: Some(s.path.clone()), error: None },
        Err(e) => SdkStatus { version: None, path: None, error: Some(e.clone()) },
    })
}

/// What the self-test and the status bar say about the ToupTek SDK.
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

/// Why libtoupcam could not be loaded, or `None` when it was.
pub fn sdk_error() -> Option<String> { real().as_ref().err().cloned() }

/// The full path of a loaded library whose file name contains `part` (Linux: `/proc/self/maps`).
fn loaded_path(part: &str) -> Option<String> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    maps.lines().filter_map(|l| l.split_whitespace().nth(5)).find(|p| p.rsplit('/').next().is_some_and(|f| f.contains(part)) && p.starts_with('/')).map(String::from)
}

/// The filter wheels the library lists, for the filter wheel driver.
pub fn filter_wheels() -> std::result::Result<Vec<(String, String)>, String> {
    let s = sdk()?;
    Ok(wheels_of(&s.enumerate()))
}

pub(crate) fn wheels_of(devs: &[Dev]) -> Vec<(String, String)> {
    devs.iter().filter(|d| d.flag & FLAG_FILTERWHEEL != 0).map(|d| (d.id.clone(), d.display.clone())).collect()
}

// ------------------------------------------------------------------ driver

pub struct ToupcamDriver;

impl CameraDriver for ToupcamDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        match sdk() {
            Ok(s) => Ok(cameras_of(&s.enumerate())),
            Err(e) => {
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::warn!("ToupTek driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        let s = sdk().map_err(Error::Camera)?;
        Ok(Box::new(open_with(s, id)?))
    }
}

/// The cameras among the devices (the filter wheels are left out), named by their model; two of a kind get a number.
fn cameras_of(devs: &[Dev]) -> Vec<CameraInfo> {
    let cams: Vec<&Dev> = devs.iter().filter(|d| d.flag & FLAG_FILTERWHEEL == 0).collect();
    cams.iter()
        .map(|d| {
            let same = cams.iter().filter(|o| o.display == d.display).count();
            let nth = cams.iter().take_while(|o| o.id != d.id).filter(|o| o.display == d.display).count() + 1;
            let name = if same > 1 { format!("{} ({nth})", d.display) } else { d.display.clone() };
            CameraInfo { driver: DRIVER.into(), id: d.id.clone(), name }
        })
        .collect()
}

/// The deepest RAW bit depth the model lists.
fn max_raw_bits(flag: u64) -> u32 {
    if flag & FLAG_RAW16 != 0 { 16 } else if flag & FLAG_RAW14 != 0 { 14 } else if flag & FLAG_RAW12 != 0 { 12 } else if flag & FLAG_RAW10 != 0 { 10 } else { 8 }
}

fn open_with(s: Arc<dyn Sdk>, id: &str) -> Result<ToupCam> {
    let devs = s.enumerate();
    let dev = devs
        .iter()
        .find(|d| d.id == id && d.flag & FLAG_FILTERWHEEL == 0)
        .cloned()
        .ok_or_else(|| Error::NotFound(format!("ToupTek camera {id}")))?;
    let info = cameras_of(&devs).into_iter().find(|c| c.id == id).expect("listed above");
    let h = s.open(id).map_err(|c| err("open (is another program using the camera?)", c))?;
    let setup = (|| -> Result<u32> {
        // RAW sensor data, video (free-running) mode, no automatic exposure, 16 bits when the sensor has more than 8
        s.put_option(h, OPTION_RAW, 1).map_err(|c| err("RAW mode", c))?;
        s.put_option(h, OPTION_TRIGGER, 0).map_err(|c| err("video mode", c))?;
        let _ = s.auto_expo(h, false);
        let deep = max_raw_bits(dev.flag) > 8;
        if deep {
            s.put_option(h, OPTION_BITDEPTH, 1).map_err(|c| err("16-bit mode", c))?;
        }
        let _ = s.put_roi(h, 0, 0, 0, 0);
        Ok(if deep { 16 } else { 8 })
    })();
    match setup {
        Ok(bits) => {
            let roi = Roi { x: 0, y: 0, width: dev.max_w, height: dev.max_h };
            let mut cam = ToupCam { sdk: s, h, dev, info, bits16: bits == 16, raw_bits: 8, fourcc: 0, streaming: false, roi, sig: Arc::new(Signal::default()) };
            cam.read_format();
            Ok(cam)
        }
        Err(e) => {
            s.close(h);
            Err(e)
        }
    }
}

struct ToupCam {
    sdk: Arc<dyn Sdk>,
    h: usize,
    dev: Dev,
    info: CameraInfo,
    bits16: bool,
    /// The bits the sensor delivers in the mode now (12 on the IMX290 in 16-bit mode, 8 in 8-bit mode).
    raw_bits: u32,
    fourcc: u32,
    streaming: bool,
    roi: Roi,
    sig: Arc<Signal>,
}

const fn fourcc(s: &[u8; 4]) -> u32 { (s[0] as u32) | (s[1] as u32) << 8 | (s[2] as u32) << 16 | (s[3] as u32) << 24 }

impl ToupCam {
    fn read_format(&mut self) {
        if let Ok((f, b)) = self.sdk.raw_format(self.h) {
            self.fourcc = f;
            self.raw_bits = b.clamp(8, 16);
        } else {
            self.raw_bits = if self.bits16 { max_raw_bits(self.dev.flag) } else { 8 };
        }
        if !self.bits16 {
            self.raw_bits = 8;
        }
    }

    fn bayer_pattern(&self) -> Option<skyctl_core::BayerPattern> {
        use skyctl_core::BayerPattern as B;
        if self.dev.flag & FLAG_MONO != 0 {
            return None;
        }
        match self.fourcc {
            f if f == fourcc(b"RGGB") => Some(B::Rggb),
            f if f == fourcc(b"BGGR") => Some(B::Bggr),
            f if f == fourcc(b"GRBG") => Some(B::Grbg),
            f if f == fourcc(b"GBRG") => Some(B::Gbrg),
            _ => None,
        }
    }

    fn stop_stream(&mut self) {
        if self.streaming {
            self.sdk.stop(self.h);
            self.streaming = false;
        }
    }

    /// The black level range at the bit depth now: 0..31 at 8 bits, times 2^(bits - 8) above.
    fn black_max(&self) -> i32 { BLACKLEVEL8_MAX << (self.raw_bits.saturating_sub(8)) }
}

impl Drop for ToupCam {
    fn drop(&mut self) {
        self.stop_stream();
        self.sdk.close(self.h);
    }
}

impl Camera for ToupCam {
    fn info(&self) -> CameraInfo { self.info.clone() }
    fn halt_stream(&mut self) { self.stop_stream() }
    fn bayer(&self) -> Option<skyctl_core::BayerPattern> { self.bayer_pattern() }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let h = self.h;
        let mut out = Vec::new();
        let (emin, emax, _) = self.sdk.expo_range(h).map_err(|c| err("exposure range", c))?;
        let e = self.sdk.get_expo(h).map_err(|c| err("exposure", c))?;
        out.push(ControlDesc { id: CTRL_EXPOSURE_US.into(), label: "Exposure".into(), min: emin as f64, max: emax as f64, step: 1.0, value: e as f64, unit: Some("µs".into()), log: true });
        let (gmin, gmax, _) = self.sdk.gain_range(h).map_err(|c| err("gain range", c))?;
        let g = self.sdk.get_gain(h).map_err(|c| err("gain", c))?;
        out.push(ControlDesc { id: CTRL_GAIN.into(), label: CTRL_GAIN_LABEL.into(), min: gmin as f64, max: gmax as f64, step: 1.0, value: g as f64, unit: Some("%".into()), log: false });
        if self.dev.flag & FLAG_BLACKLEVEL != 0 {
            if let Ok(b) = self.sdk.get_option(h, OPTION_BLACKLEVEL) {
                out.push(ControlDesc { id: CTRL_OFFSET.into(), label: "Offset".into(), min: 0.0, max: self.black_max() as f64, step: 1.0, value: b as f64, unit: None, log: false });
            }
        }
        if max_raw_bits(self.dev.flag) > 8 {
            out.push(ControlDesc { id: CTRL_HIGH_BIT_DEPTH.into(), label: "16-bit output".into(), min: 0.0, max: 1.0, step: 1.0, value: self.bits16 as i32 as f64, unit: None, log: false });
        }
        Ok(out)
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        let h = self.h;
        match id {
            CTRL_EXPOSURE_US => {
                let (min, max, _) = self.sdk.expo_range(h).map_err(|c| err("exposure range", c))?;
                self.stop_stream();
                self.sdk.put_expo(h, (value.round().max(0.0) as u32).clamp(min, max)).map_err(|c| err("exposure", c))
            }
            CTRL_GAIN => {
                let (min, max, _) = self.sdk.gain_range(h).map_err(|c| err("gain range", c))?;
                self.stop_stream();
                self.sdk.put_gain(h, (value.round().max(0.0) as u32).clamp(min as u32, max as u32) as u16).map_err(|c| err("gain", c))
            }
            CTRL_OFFSET => {
                if self.dev.flag & FLAG_BLACKLEVEL == 0 {
                    return Err(Error::Unsupported("offset on this camera".into()));
                }
                self.stop_stream();
                self.sdk.put_option(h, OPTION_BLACKLEVEL, (value.round() as i32).clamp(0, self.black_max())).map_err(|c| err("offset", c))
            }
            CTRL_HIGH_BIT_DEPTH => {
                let want16 = value >= 0.5 && max_raw_bits(self.dev.flag) > 8;
                self.stop_stream();
                // the black level is counted in the bits of the mode: keep the same level when the depth changes
                let old_bits = self.raw_bits;
                let black = self.sdk.get_option(h, OPTION_BLACKLEVEL).ok();
                self.sdk.put_option(h, OPTION_BITDEPTH, want16 as i32).map_err(|c| err("bit depth", c))?;
                self.bits16 = want16;
                self.read_format();
                if let (Some(b), true) = (black, self.dev.flag & FLAG_BLACKLEVEL != 0) {
                    let scaled = if self.raw_bits >= old_bits { b << (self.raw_bits - old_bits) } else { b >> (old_bits - self.raw_bits) };
                    let _ = self.sdk.put_option(h, OPTION_BLACKLEVEL, scaled.clamp(0, self.black_max()));
                }
                Ok(())
            }
            _ => Err(Error::Invalid(format!("unknown control {id}"))),
        }
    }

    fn sensor_size(&self) -> Option<(u32, u32)> { Some((self.dev.max_w, self.dev.max_h)) }

    fn pixel_size_um(&self) -> Option<f64> { (self.dev.pixel_um > 0.0).then_some(self.dev.pixel_um) }

    fn roi(&self) -> Option<Roi> { Some(self.roi) }

    /// `Toupcam_put_Roi`: even corner and size, at least 8 x 8 (16 x 16 here, the app's own minimum).
    fn roi_limits(&self) -> RoiLimits { RoiLimits { step_x: 2, step_y: 2, step_w: 2, step_h: 2, min_w: 16, min_h: 16 } }

    fn set_roi(&mut self, roi: Roi) -> Result<()> {
        if self.dev.flag & FLAG_ROI_HARDWARE == 0 {
            // the SDK crops in software then, which does not raise the frame rate; still useful for smaller files
            log::info!("ToupTek {}: no hardware region of interest, the SDK crops in software", self.info.name);
        }
        let (mw, mh) = (self.dev.max_w, self.dev.max_h);
        let (x, y, w, h) = (roi.x / 2 * 2, roi.y / 2 * 2, roi.width / 2 * 2, roi.height / 2 * 2);
        if w < 8 || h < 8 || x + w > mw || y + h > mh {
            return Err(Error::Invalid("region outside the sensor".into()));
        }
        self.stop_stream();
        let full = x == 0 && y == 0 && w == mw && h == mh;
        let r = if full { self.sdk.put_roi(self.h, 0, 0, 0, 0) } else { self.sdk.put_roi(self.h, x, y, w, h) };
        r.map_err(|c| err("region of interest", c))?;
        self.roi = Roi { x, y, width: w, height: h };
        Ok(())
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        if !self.streaming {
            self.sig.reset();
            self.sdk.start_pull(self.h, &self.sig).map_err(|c| err("start capture", c))?;
            self.streaming = true;
        }
        match self.sig.wait(timeout) {
            Ok(true) => {}
            // the exposure is still running: not a failure, the stream stays armed
            Ok(false) => return Err(Error::Timeout),
            Err(ev) => {
                self.stop_stream();
                let what = if ev == EVENT_DISCONNECTED { "camera disconnected" } else if ev == EVENT_NOFRAMETIMEOUT { "no frame came (timeout)" } else { "camera error" };
                return Err(Error::Camera(format!("ToupTek {what} (event 0x{ev:04x})")));
            }
        }
        let bpp = if self.bits16 { 2 } else { 1 };
        let mut buf = vec![0u8; self.roi.width as usize * self.roi.height as usize * bpp];
        let (w, h) = match self.sdk.pull(self.h, &mut buf, if self.bits16 { 16 } else { 8 }) {
            Ok(wh) => wh,
            // counted but already gone (a flush): wait for the next one
            Err(c) if c == E_PENDING => return Err(Error::Timeout),
            Err(c) => {
                self.stop_stream();
                return Err(err("pull image", c));
            }
        };
        let n = w as usize * h as usize * bpp;
        if w == 0 || h == 0 || n > buf.len() {
            return Err(Error::Camera(format!("ToupTek frame of {w} x {h} does not match the region {} x {}", self.roi.width, self.roi.height)));
        }
        buf.truncate(n);
        if self.bits16 && self.raw_bits < 16 {
            let shift = 16 - self.raw_bits;
            for px in buf.chunks_exact_mut(2) {
                let v = u16::from_le_bytes([px[0], px[1]]) << shift;
                px.copy_from_slice(&v.to_le_bytes());
            }
        }
        let pf = if self.bits16 { PixelFormat::Mono16 } else { PixelFormat::Mono8 };
        let mut f = Frame::new(w, h, pf, buf);
        f.bayer = self.bayer_pattern();
        Ok(f)
    }

    fn temperature_c(&mut self) -> Option<f64> {
        if self.dev.flag & FLAG_GETTEMPERATURE == 0 {
            return None;
        }
        // tenths of a degree
        self.sdk.temperature(self.h).ok().map(|t| t as f64 / 10.0)
    }

    /// The thermoelectric cooler (TOUPCAM_FLAG_TEC), read with `Toupcam_get_Option` and never written from here until the person asks (like QHY and ZWO, ADR 0055).
    /// The power is the TEC voltage over its maximum, which is the closest thing the SDK gives to a power ratio; a camera that answers neither says none.
    fn cooler(&mut self) -> Option<CoolerStatus> {
        if self.dev.flag & FLAG_TEC == 0 {
            return None;
        }
        let opt = |o: u32| self.sdk.get_option(self.h, o).ok();
        // a camera whose TEC cannot be switched (no TEC_ONOFF flag) is always on
        let on = if self.dev.flag & FLAG_TEC_ONOFF != 0 { opt(OPTION_TEC).map_or(false, |v| v != 0) } else { true };
        // tenths of a degree, whole degrees on the screen
        let target_c = opt(OPTION_TECTARGET).filter(|t| *t > -2730).map(|t| (t as f64 / 10.0).round());
        let (lo, hi) = match opt(OPTION_TECTARGET_RANGE) {
            Some(v) => (((v & 0xffff) as u16 as i16) as f64 / 10.0, (((v >> 16) & 0xffff) as u16 as i16) as f64 / 10.0),
            None => (-40.0, 30.0),
        };
        let power_pct = if on {
            match (opt(OPTION_TEC_VOLTAGE), opt(OPTION_TEC_VOLTAGE_MAX)) {
                (Some(v), Some(m)) if m > 0 => Some((v as f64 / m as f64 * 100.0).clamp(0.0, 100.0).round()),
                _ => None,
            }
        } else {
            Some(0.0)
        };
        let fan = (self.dev.flag & FLAG_FAN != 0).then(|| opt(OPTION_FAN).map_or(false, |v| v != 0));
        Some(CoolerStatus { on, target_c, target_min_c: Some(lo.min(hi)), target_max_c: Some(lo.max(hi)), power_pct, fan, heater: None })
    }

    /// The target first, then the switches (the same order as the other drivers). The target is sent in tenths of a degree, brought into the camera's own range.
    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        if self.dev.flag & FLAG_TEC == 0 {
            return Err(Error::Unsupported("cooler on this camera".into()));
        }
        if let Some(t) = req.target_c.filter(|t| t.is_finite()) {
            let (lo, hi) = self.cooler().map_or((-400, 300), |c| ((c.target_min_c.unwrap_or(-40.0) * 10.0) as i32, (c.target_max_c.unwrap_or(30.0) * 10.0) as i32));
            let tenths = ((t * 10.0).round() as i32).clamp(lo, hi);
            self.sdk.put_option(self.h, OPTION_TECTARGET, tenths).map_err(|c| err("cooler target", c))?;
        }
        if let Some(on) = req.on {
            if self.dev.flag & FLAG_TEC_ONOFF == 0 && !on {
                return Err(Error::Unsupported("switching this camera's cooler off".into()));
            }
            if self.dev.flag & FLAG_TEC_ONOFF != 0 {
                self.sdk.put_option(self.h, OPTION_TEC, on as i32).map_err(|c| err("cooler switch", c))?;
            }
        }
        if let Some(fan) = req.fan {
            if self.dev.flag & FLAG_FAN == 0 {
                return Err(Error::Unsupported("the fan of this camera".into()));
            }
            // -1 is the model's own default speed
            self.sdk.put_option(self.h, OPTION_FAN, if fan { -1 } else { 0 }).map_err(|c| err("cooler fan", c))?;
        }
        if req.heater.is_some() {
            return Err(Error::Unsupported("an anti-dew heater on this camera".into()));
        }
        Ok(())
    }
}


// ------------------------------------------------------------------ filter wheels (ToupTek EFW) on the same library

/// `OPTION_EEPROMCFG` (INDI's `indi_toupwheel`, not in toupcam.h): answers when the wheel keeps its slot count in itself.
const OPTION_EEPROMCFG: u32 = 0x1002;

/// The ToupTek EFW and the OEM wheels on the same SDK. Written from toupcam.h and INDI's `indi_toupwheel`; never run on a real wheel.
pub struct ToupWheelDriver;

impl skyctl_core::FilterWheelDriver for ToupWheelDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<skyctl_core::FilterWheelInfo>> {
        match sdk() {
            Ok(s) => Ok(wheel_infos(&s.enumerate())),
            Err(e) => {
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::warn!("ToupTek filter wheel driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn skyctl_core::FilterWheel>> {
        let s = sdk().map_err(Error::Camera)?;
        Ok(Box::new(open_wheel(s, id)?))
    }
}

fn wheel_infos(devs: &[Dev]) -> Vec<skyctl_core::FilterWheelInfo> {
    let w = wheels_of(devs);
    let many = w.len() > 1;
    w.iter()
        .enumerate()
        .map(|(i, (id, _))| skyctl_core::FilterWheelInfo {
            driver: DRIVER.into(),
            id: id.clone(),
            name: if many { format!("ToupTek EFW ({})", i + 1) } else { "ToupTek EFW".into() },
        })
        .collect()
}

pub(crate) struct ToupWheel {
    sdk: Arc<dyn Sdk>,
    h: usize,
    name: String,
    slots: u32,
    /// The serial number the library gave, when it did.
    serial: Option<String>,
}

/// Opens the wheel and resets it (position -1), as INDI does on every connection: the wheel finds its reference and the position reads
/// "turning" until it has. The slot count is the one the wheel keeps in its memory when it has one, 5 otherwise (the engine then sets the
/// one the user chose).
pub(crate) fn open_wheel(s: Arc<dyn Sdk>, id: &str) -> Result<ToupWheel> {
    let info = wheel_infos(&s.enumerate()).into_iter().find(|w| w.id == id).ok_or_else(|| Error::NotFound(format!("ToupTek filter wheel {id}")))?;
    let h = s.open(id).map_err(|c| err("open filter wheel (is another program using it?)", c))?;
    let mut slots = 5;
    if s.get_option(h, OPTION_EEPROMCFG).is_ok() {
        if let Ok(n) = s.get_option(h, OPTION_FILTERWHEEL_SLOT) {
            if [5, 7, 8].contains(&n) { slots = n as u32; }
        }
    }
    let setup = (|| -> Result<()> {
        s.put_option(h, OPTION_FILTERWHEEL_SLOT, slots as i32).map_err(|c| err("filter wheel slot count", c))?;
        s.put_option(h, OPTION_FILTERWHEEL_POSITION, -1).map_err(|c| err("filter wheel reset", c))?;
        Ok(())
    })();
    if let Err(e) = setup {
        s.close(h);
        return Err(e);
    }
    // all zeros, all f or empty means the device has none
    let serial = s.serial(h).ok().map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && !x.chars().all(|c| c == '0' || c == 'f' || c == 'F'));
    Ok(ToupWheel { sdk: s, h, name: info.name, slots, serial })
}

impl Drop for ToupWheel {
    fn drop(&mut self) { self.sdk.close(self.h); }
}

impl skyctl_core::FilterWheel for ToupWheel {
    fn name(&self) -> String { self.name.clone() }
    fn identity(&self) -> Option<String> { self.serial.as_ref().map(|s| format!("toupcam-{s}")) }
    fn slots(&self) -> u32 { self.slots }
    fn slot_choices(&self) -> Vec<u32> { vec![5, 7, 8] }
    fn set_slots(&mut self, n: u32) -> Result<()> {
        if ![5, 7, 8].contains(&n) {
            return Err(Error::Invalid(format!("a ToupTek EFW has 5, 7 or 8 slots, not {n}")));
        }
        self.sdk.put_option(self.h, OPTION_FILTERWHEEL_SLOT, n as i32).map_err(|c| err("filter wheel slot count", c))?;
        self.slots = n;
        Ok(())
    }
    fn position(&mut self) -> Result<Option<u32>> {
        let v = self.sdk.get_option(self.h, OPTION_FILTERWHEEL_POSITION).map_err(|c| err("filter wheel position", c))?;
        Ok(if v < 0 { None } else { Some(v as u32) })
    }
    fn move_to(&mut self, slot: u32) -> Result<()> {
        if slot >= self.slots {
            return Err(Error::Invalid(format!("slot {} does not exist on a {}-slot wheel", slot + 1, self.slots)));
        }
        // bit 8 clear: turn clockwise, as INDI does by default
        self.sdk.put_option(self.h, OPTION_FILTERWHEEL_POSITION, slot as i32).map_err(|c| err("filter wheel move", c))
    }
}

#[cfg(test)]
mod name_tests {
    #[cfg(not(windows))] // pins the Unix library names
    #[test]
    fn the_override_comes_first_and_linux_never_tries_the_macos_name() {
        let n = super::candidate_names(Some("/opt/sdk/libtoupcam.so".into()));
        assert_eq!(n[0], "/opt/sdk/libtoupcam.so");
        if cfg!(target_os = "linux") {
            assert_eq!(n[1], "libtoupcam.so");
            assert!(!n.iter().any(|x| x.ends_with(".dylib")), "{n:?}");
        }
        assert_eq!(super::candidate_names(Some("  ".into()))[0], if cfg!(target_os = "macos") { "libtoupcam.dylib" } else { "libtoupcam.so" }, "a blank override is none");
    }

    #[cfg(not(windows))] // pins the Unix library names
    #[test]
    fn override_first_then_the_bundled_copy_then_the_system_names() {
        let d = std::env::temp_dir().join(format!("rf-toupcam-bundled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("libtoupcam.so"), b"x").unwrap();
        let bundled = d.join("libtoupcam.so").to_string_lossy().into_owned();
        let n = super::candidates_in(Some("/opt/sdk/libtoupcam.so".into()), &[d.clone()]);
        assert_eq!(n[0], "/opt/sdk/libtoupcam.so", "the override leads");
        assert_eq!(n[1], bundled, "then the bundled copy");
        assert!(n.len() > 2 && n[2..].iter().all(|x| !x.contains('/')), "then bare names for the system loader: {n:?}");
        // no override: the bundled copy leads; no bundled file: the system names only
        assert_eq!(super::candidates_in(None, &[d.clone()])[0], bundled);
        let none = super::candidates_in(None, &[std::path::PathBuf::from("/nonexistent/lib")]);
        assert!(none.iter().all(|x| !x.contains('/')), "{none:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::fake::*;
    use super::*;
    use skyctl_core::FilterWheel;

    #[test]
    fn opening_resets_the_wheel_and_a_move_reads_turning_until_it_is_there() {
        let f = Fake::new(vec![g290m(), efw()]);
        assert_eq!(wheel_infos(&f.enumerate())[0].name, "ToupTek EFW");
        let mut w = open_wheel(f.clone(), "tp-1-4-9").unwrap();
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_FILTERWHEEL_SLOT), Some(&5));
        // the reset (-1) was sent: the fake turns towards 0xff & -1
        f.state.lock().unwrap().wheel_target = None;
        assert_eq!(w.slots(), 5);
        w.move_to(3).unwrap();
        assert_eq!(w.position().unwrap(), None);
        assert_eq!(w.position().unwrap(), None);
        assert_eq!(w.position().unwrap(), Some(3));
        assert!(w.move_to(5).is_err());
        w.set_slots(7).unwrap();
        w.move_to(6).unwrap();
        assert!(w.set_slots(6).is_err());
        assert!(open_wheel(f.clone(), "tp-1-3-4321").is_err());
        drop(w);
        assert_eq!(f.state.lock().unwrap().closed, vec![2]);
    }

    #[test]
    fn the_identity_is_the_serial_the_library_gives_and_none_without() {
        let f = Fake::new(vec![efw()]);
        assert_eq!(open_wheel(f.clone(), "tp-1-4-9").unwrap().identity(), None, "no serial: not supported");
        f.state.lock().unwrap().serials.insert(1, "TP110826145730ABCD1234FEDC56787".into());
        assert_eq!(open_wheel(f.clone(), "tp-1-4-9").unwrap().identity().as_deref(), Some("toupcam-TP110826145730ABCD1234FEDC56787"));
        f.state.lock().unwrap().serials.insert(1, "00000000000000000000000000000000".into());
        assert_eq!(open_wheel(f, "tp-1-4-9").unwrap().identity(), None, "all zeros is no serial");
    }

    #[test]
    fn a_wheel_that_keeps_its_slot_count_is_believed() {
        let f = Fake::new(vec![efw()]);
        f.state.lock().unwrap().options.insert(OPTION_EEPROMCFG, 1);
        f.state.lock().unwrap().options.insert(OPTION_FILTERWHEEL_SLOT, 8);
        assert_eq!(open_wheel(f, "tp-1-4-9").unwrap().slots(), 8);
    }
}

// ------------------------------------------------------------------ tests with a fake library

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    pub(crate) struct FakeState {
        pub options: HashMap<u32, i32>,
        pub expo: u32,
        pub gain: u16,
        pub roi: (u32, u32, u32, u32),
        pub streaming: bool,
        pub starts: u32,
        pub closed: Vec<usize>,
        pub sig: Option<Arc<Signal>>,
        pub pending_fail: Option<i32>,
        pub pixel: u16,
        /// For the wheel: the position it is moving to and the polls left before it is there.
        pub wheel_target: Option<(i32, u32)>,
        /// Serial numbers by handle (a device without an entry says "not supported").
        pub serials: HashMap<usize, String>,
    }

    pub(crate) struct Fake {
        pub devs: Vec<Dev>,
        pub state: Mutex<FakeState>,
    }

    pub(crate) fn g290m() -> Dev {
        Dev { display: "G3M290M".into(), id: "tp-1-3-4321".into(), flag: FLAG_MONO | FLAG_RAW12 | FLAG_BLACKLEVEL | FLAG_ROI_HARDWARE | FLAG_GETTEMPERATURE, pixel_um: 2.9, max_w: 16, max_h: 12 }
    }
    pub(crate) fn efw() -> Dev {
        Dev { display: "EFW".into(), id: "tp-1-4-9".into(), flag: FLAG_FILTERWHEEL, pixel_um: 0.0, max_w: 0, max_h: 0 }
    }

    impl Fake {
        pub(crate) fn new(devs: Vec<Dev>) -> Arc<Fake> {
            Arc::new(Fake { devs, state: Mutex::new(FakeState { expo: 10_000, gain: 100, pixel: 0x0abc, ..Default::default() }) })
        }
        /// The camera delivers a frame (calls the callback like the SDK's thread).
        pub(crate) fn deliver(&self, ev: u32) {
            let sig = self.state.lock().unwrap().sig.clone();
            if let Some(s) = sig { s.event(ev) }
        }
    }

    impl Sdk for Fake {
        fn enumerate(&self) -> Vec<Dev> { self.devs.clone() }
        fn open(&self, id: &str) -> std::result::Result<usize, i32> {
            self.devs.iter().position(|d| d.id == id).map(|i| i + 1).ok_or(0x8000_4005u32 as i32)
        }
        fn close(&self, h: usize) { self.state.lock().unwrap().closed.push(h) }
        fn put_option(&self, _: usize, opt: u32, v: i32) -> std::result::Result<(), i32> {
            let mut s = self.state.lock().unwrap();
            if s.streaming && (opt == OPTION_BITDEPTH || opt == OPTION_RAW) {
                return Err(0x8000_ffffu32 as i32);
            }
            if opt == OPTION_FILTERWHEEL_POSITION {
                s.wheel_target = Some((v & 0xff, 2));
                return Ok(());
            }
            s.options.insert(opt, v);
            Ok(())
        }
        fn get_option(&self, _: usize, opt: u32) -> std::result::Result<i32, i32> {
            let mut s = self.state.lock().unwrap();
            if opt == OPTION_FILTERWHEEL_POSITION {
                return Ok(match s.wheel_target {
                    Some((p, 0)) => p,
                    Some((p, n)) => { s.wheel_target = Some((p, n - 1)); -1 }
                    None => 0,
                });
            }
            s.options.get(&opt).copied().ok_or(0x8000_4001u32 as i32)
        }
        fn serial(&self, h: usize) -> std::result::Result<String, i32> {
            self.state.lock().unwrap().serials.get(&h).cloned().ok_or(0x8000_4001u32 as i32)
        }
        fn auto_expo(&self, _: usize, _: bool) -> std::result::Result<(), i32> { Ok(()) }
        fn expo_range(&self, _: usize) -> std::result::Result<(u32, u32, u32), i32> { Ok((32, 3_600_000_000, 2000)) }
        fn get_expo(&self, _: usize) -> std::result::Result<u32, i32> { Ok(self.state.lock().unwrap().expo) }
        fn put_expo(&self, _: usize, us: u32) -> std::result::Result<(), i32> { self.state.lock().unwrap().expo = us; Ok(()) }
        fn gain_range(&self, _: usize) -> std::result::Result<(u16, u16, u16), i32> { Ok((100, 5000, 100)) }
        fn get_gain(&self, _: usize) -> std::result::Result<u16, i32> { Ok(self.state.lock().unwrap().gain) }
        fn put_gain(&self, _: usize, g: u16) -> std::result::Result<(), i32> { self.state.lock().unwrap().gain = g; Ok(()) }
        fn raw_format(&self, _: usize) -> std::result::Result<(u32, u32), i32> {
            let s = self.state.lock().unwrap();
            Ok((fourcc(b"YYYY"), if s.options.get(&OPTION_BITDEPTH) == Some(&1) { 12 } else { 8 }))
        }
        fn put_roi(&self, _: usize, x: u32, y: u32, w: u32, h: u32) -> std::result::Result<(), i32> {
            let mut s = self.state.lock().unwrap();
            if s.streaming { return Err(0x8000_ffffu32 as i32); }
            s.roi = (x, y, w, h);
            Ok(())
        }
        fn temperature(&self, _: usize) -> std::result::Result<i16, i32> { Ok(215) }
        fn start_pull(&self, _: usize, sig: &Arc<Signal>) -> std::result::Result<(), i32> {
            let mut s = self.state.lock().unwrap();
            s.streaming = true;
            s.starts += 1;
            s.sig = Some(sig.clone());
            Ok(())
        }
        fn stop(&self, _: usize) { self.state.lock().unwrap().streaming = false }
        fn pull(&self, _: usize, buf: &mut [u8], bits: i32) -> std::result::Result<(u32, u32), i32> {
            let s = self.state.lock().unwrap();
            if let Some(c) = s.pending_fail { return Err(c); }
            let d = &self.devs[0];
            let (w, h) = if s.roi.2 == 0 { (d.max_w, d.max_h) } else { (s.roi.2, s.roi.3) };
            if bits == 16 {
                for px in buf.chunks_exact_mut(2).take((w * h) as usize) { px.copy_from_slice(&s.pixel.to_le_bytes()); }
            } else {
                for b in buf.iter_mut().take((w * h) as usize) { *b = (s.pixel >> 4) as u8; }
            }
            Ok((w, h))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;

    /// Captures one frame, delivered by the fake's callback thread shortly after the stream starts.
    fn grab(f: &Arc<Fake>, cam: &mut ToupCam) -> Result<Frame> {
        let feeder = f.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            feeder.deliver(EVENT_IMAGE);
        });
        let r = cam.capture(Duration::from_secs(2));
        t.join().unwrap();
        r
    }

    fn open_fake() -> (Arc<Fake>, ToupCam) {
        let f = Fake::new(vec![g290m(), efw()]);
        let cam = open_with(f.clone(), "tp-1-3-4321").unwrap();
        (f, cam)
    }

    #[test]
    fn the_filter_wheel_is_not_a_camera_and_two_of_a_kind_are_numbered() {
        let mut second = g290m();
        second.id = "tp-1-5-1".into();
        let list = cameras_of(&[g290m(), efw(), second]);
        assert_eq!(list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["G3M290M (1)", "G3M290M (2)"]);
        assert_eq!(cameras_of(&[g290m(), efw()])[0].name, "G3M290M");
        assert_eq!(wheels_of(&[g290m(), efw()]), vec![("tp-1-4-9".to_string(), "EFW".to_string())]);
        assert!(open_with(Fake::new(vec![efw()]), "tp-1-4-9").is_err());
    }

    #[test]
    fn opens_in_raw_16_bit_video_mode() {
        let (f, cam) = open_fake();
        let s = f.state.lock().unwrap();
        assert_eq!(s.options.get(&OPTION_RAW), Some(&1));
        assert_eq!(s.options.get(&OPTION_TRIGGER), Some(&0));
        assert_eq!(s.options.get(&OPTION_BITDEPTH), Some(&1));
        assert!(cam.bits16);
        assert_eq!(cam.raw_bits, 12);
        assert_eq!(cam.bayer_pattern(), None);
        assert_eq!(cam.pixel_size_um(), Some(2.9));
    }

    #[test]
    fn a_12_bit_frame_is_shifted_to_the_full_16_bit_range() {
        let (f, mut cam) = open_fake();
        let feeder = f.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            feeder.deliver(EVENT_IMAGE);
        });
        let frame = cam.capture(Duration::from_secs(2)).unwrap();
        t.join().unwrap();
        assert_eq!((frame.width, frame.height), (16, 12));
        assert_eq!(frame.format, PixelFormat::Mono16);
        assert_eq!(u16::from_le_bytes([frame.data[0], frame.data[1]]), 0x0abc << 4);
        assert_eq!(f.state.lock().unwrap().starts, 1);
    }

    #[test]
    fn no_frame_in_time_is_a_timeout_and_an_error_event_stops_the_stream() {
        let (f, mut cam) = open_fake();
        assert!(matches!(cam.capture(Duration::from_millis(20)), Err(Error::Timeout)));
        assert!(cam.streaming);
        f.deliver(EVENT_DISCONNECTED);
        let e = cam.capture(Duration::from_millis(20)).unwrap_err();
        assert!(e.to_string().contains("disconnected"), "{e}");
        assert!(!cam.streaming);
        // the next capture starts a fresh stream with the error cleared
        assert!(grab(&f, &mut cam).is_ok());
    }

    #[test]
    fn controls_and_settings_stop_the_stream_and_clamp() {
        let (f, mut cam) = open_fake();
        f.state.lock().unwrap().options.insert(OPTION_BLACKLEVEL, 64);
        let c = cam.controls().unwrap();
        let ids: Vec<&str> = c.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, [CTRL_EXPOSURE_US, CTRL_GAIN, CTRL_OFFSET, CTRL_HIGH_BIT_DEPTH]);
        assert_eq!(c[2].max, (31 << 4) as f64);
        grab(&f, &mut cam).unwrap();
        cam.set_control(CTRL_GAIN, 99_999.0).unwrap();
        assert!(!cam.streaming);
        assert_eq!(f.state.lock().unwrap().gain, 5000);
        cam.set_control(CTRL_EXPOSURE_US, 5000.0).unwrap();
        assert_eq!(f.state.lock().unwrap().expo, 5000);
        // 8-bit: the black level is rescaled to the same level
        cam.set_control(CTRL_HIGH_BIT_DEPTH, 0.0).unwrap();
        assert_eq!(cam.raw_bits, 8);
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_BLACKLEVEL), Some(&4));
        let fr = grab(&f, &mut cam).unwrap();
        assert_eq!(fr.format, PixelFormat::Mono8);
        assert!(cam.set_control("nope", 1.0).is_err());
    }

    #[test]
    fn a_region_is_even_and_inside_and_the_whole_sensor_resets_it() {
        let (f, mut cam) = open_fake();
        cam.set_roi(Roi { x: 3, y: 1, width: 9, height: 9 }).unwrap();
        assert_eq!(f.state.lock().unwrap().roi, (2, 0, 8, 8));
        let fr = grab(&f, &mut cam).unwrap();
        assert_eq!((fr.width, fr.height), (8, 8));
        assert!(cam.set_roi(Roi { x: 10, y: 0, width: 8, height: 8 }).is_err());
        cam.set_roi(Roi { x: 0, y: 0, width: 16, height: 12 }).unwrap();
        assert_eq!(f.state.lock().unwrap().roi, (0, 0, 0, 0));
    }

    /// A cooled model (TEC with a switch and a fan), its options as the SDK would answer them (the fake of this file; never a real camera).
    fn open_cooled() -> (Arc<Fake>, ToupCam) {
        let mut d = g290m();
        d.flag |= FLAG_TEC | FLAG_TEC_ONOFF | FLAG_FAN;
        let f = Fake::new(vec![d.clone()]);
        {
            let mut s = f.state.lock().unwrap();
            s.options.insert(OPTION_TEC, 0);
            s.options.insert(OPTION_TECTARGET, -100);
            // -40.0 to +30.0 degrees: the low 16 bits are the minimum, the high 16 bits the maximum
            s.options.insert(OPTION_TECTARGET_RANGE, ((300i32) << 16) | (-400i32 & 0xffff));
            s.options.insert(OPTION_TEC_VOLTAGE, 30);
            s.options.insert(OPTION_TEC_VOLTAGE_MAX, 120);
            s.options.insert(OPTION_FAN, 3);
        }
        let cam = open_with(f.clone(), &d.id).unwrap();
        (f, cam)
    }

    #[test]
    fn a_camera_without_a_cooler_flag_has_none_and_refuses_to_set_one() {
        let (f, mut cam) = open_fake();
        assert!(cam.cooler().is_none());
        assert!(cam.set_cooler(&CoolerRequest { on: Some(true), ..Default::default() }).is_err());
        assert!(f.state.lock().unwrap().options.get(&OPTION_TEC).is_none(), "nothing was sent");
    }

    #[test]
    fn the_cooler_is_read_never_written_on_open_and_the_power_is_the_voltage_ratio() {
        let (f, mut cam) = open_cooled();
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_TEC), Some(&0), "opening switched nothing on");
        let c = cam.cooler().unwrap();
        assert!(!c.on);
        assert_eq!((c.target_c, c.target_min_c, c.target_max_c), (Some(-10.0), Some(-40.0), Some(30.0)));
        assert_eq!(c.power_pct, Some(0.0), "off: no power");
        assert_eq!((c.fan, c.heater), (Some(true), None));
        f.state.lock().unwrap().options.insert(OPTION_TEC, 1);
        let c = cam.cooler().unwrap();
        assert!(c.on);
        assert_eq!(c.power_pct, Some(25.0), "3.0 V of 12.0 V");
    }

    #[test]
    fn set_cooler_sends_the_target_in_tenths_inside_the_range_then_the_switch_and_the_fan() {
        let (f, mut cam) = open_cooled();
        cam.set_cooler(&CoolerRequest { on: Some(true), target_c: Some(-15.0), fan: Some(false), heater: None }).unwrap();
        {
            let s = f.state.lock().unwrap();
            assert_eq!((s.options.get(&OPTION_TECTARGET), s.options.get(&OPTION_TEC), s.options.get(&OPTION_FAN)), (Some(&-150), Some(&1), Some(&0)));
        }
        // outside the range it is brought into it (the engine says so; the driver never sends a value the camera would refuse)
        cam.set_cooler(&CoolerRequest { target_c: Some(-80.0), ..Default::default() }).unwrap();
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_TECTARGET), Some(&-400));
        cam.set_cooler(&CoolerRequest { fan: Some(true), ..Default::default() }).unwrap();
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_FAN), Some(&-1), "the model's own speed");
        // off is immediate and sends nothing else
        cam.set_cooler(&CoolerRequest { on: Some(false), ..Default::default() }).unwrap();
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_TEC), Some(&0));
        assert!(cam.set_cooler(&CoolerRequest { heater: Some(true), ..Default::default() }).is_err());
    }

    #[test]
    fn a_tec_without_a_switch_is_always_on_and_cannot_be_switched_off() {
        let mut d = g290m();
        d.flag |= FLAG_TEC;
        let f = Fake::new(vec![d.clone()]);
        f.state.lock().unwrap().options.insert(OPTION_TECTARGET, 50);
        let mut cam = open_with(f.clone(), &d.id).unwrap();
        let c = cam.cooler().unwrap();
        assert!(c.on);
        assert_eq!(c.target_c, Some(5.0));
        assert!(cam.set_cooler(&CoolerRequest { on: Some(false), ..Default::default() }).is_err());
        cam.set_cooler(&CoolerRequest { target_c: Some(2.0), ..Default::default() }).unwrap();
        assert_eq!(f.state.lock().unwrap().options.get(&OPTION_TECTARGET), Some(&20));
    }

    #[test]
    fn closing_stops_and_closes() {
        let (f, cam) = open_fake();
        drop(cam);
        assert_eq!(f.state.lock().unwrap().closed, vec![1]);
    }

    #[test]
    fn temperature_is_in_tenths() {
        let (_f, mut cam) = open_fake();
        assert_eq!(cam.temperature_c(), Some(21.5));
    }
}
