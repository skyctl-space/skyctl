//! ZWO EAF focuser through ZWO's `libEAFFocuser` (the libasi package ships it), opened with `dlopen` at run time and never linked or bundled.
//!
//! Two things the library does not say:
//! * it needs `libudev` symbols it does not list as a dependency, so `libudev.so.1` is loaded first and made global;
//! * it talks to the EAF through `/dev/hidraw*` (the EAF is a HID device), which only root may open until a udev rule says otherwise (the
//!   package installs one for USB vendor 03c3, product 1f10). Without it `EAFOpen` answers "removed" (4) and every call after it "closed" (9).

use libloading::Library;
use skyctl_core::{Error, Focuser, FocuserDriver, FocuserInfo, FocuserSettings, FocuserState, Result};
use std::os::raw::{c_char, c_float, c_int, c_uchar};
use std::sync::{Arc, Mutex};

const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "ZWO's EAF library (libEAFFocuser.so) was not found: the copy that ships with SkyCtl (/opt/skyctl/lib) is missing, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Install the libasi package or set SKYCTL_EAF_LIB to the library's path" } else { "ZWO's EAF library (libEAFFocuser) was not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_EAF_LIB to the library's path, then restart SkyCtl." };

#[repr(C)]
struct EafInfo {
    id: c_int,
    name: [c_char; 64],
    max_step: c_int,
}

type FnVoidInt = unsafe extern "C" fn() -> c_int;
type FnIndex = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnId = unsafe extern "C" fn(c_int) -> c_int;
type FnInfo = unsafe extern "C" fn(c_int, *mut EafInfo) -> c_int;
type FnSetInt = unsafe extern "C" fn(c_int, c_int) -> c_int;
type FnGetInt = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnSetBool = unsafe extern "C" fn(c_int, bool) -> c_int;
type FnGetBool = unsafe extern "C" fn(c_int, *mut bool) -> c_int;
type FnMoving = unsafe extern "C" fn(c_int, *mut bool, *mut bool) -> c_int;
type FnTemp = unsafe extern "C" fn(c_int, *mut c_float) -> c_int;
type FnFirmware = unsafe extern "C" fn(c_int, *mut c_uchar, *mut c_uchar, *mut c_uchar) -> c_int;

struct Sdk {
    _lib: Library,
    _udev: Option<Library>,
    num: FnVoidInt,
    get_id: FnIndex,
    open: FnId,
    close: FnId,
    info: FnInfo,
    mv: FnSetInt,
    stop: FnId,
    moving: FnMoving,
    position: FnGetInt,
    reset_position: FnSetInt,
    temp: FnTemp,
    set_beep: FnSetBool,
    get_beep: FnGetBool,
    set_max: FnSetInt,
    get_max: FnGetInt,
    set_backlash: FnSetInt,
    get_backlash: FnGetInt,
    set_reverse: FnSetBool,
    get_reverse: FnGetBool,
    firmware: FnFirmware,
    /// The SDK is not documented as thread-safe: all calls go one at a time.
    lock: Mutex<()>,
}

/// `EAF_ERROR_CODE` in words.
fn why(code: c_int) -> &'static str {
    match code {
        1 => "invalid index",
        2 => "invalid id",
        3 => "invalid value",
        4 if cfg!(windows) => "the focuser could not be opened (is it plugged in, and is another program using it?)",
        4 => if cfg!(target_os = "linux") { "the focuser could not be opened (is the udev rule for it installed, and is it plugged in?)" } else { "the focuser could not be opened (is it plugged in?)" },
        5 => "the focuser is moving",
        6 => "the focuser is in an error state",
        7 => "general error",
        8 => "not supported",
        9 => "the focuser is not open",
        10 => "the focuser is at its limit",
        _ => "unknown error",
    }
}

impl Sdk {
    fn load() -> std::result::Result<Sdk, String> {
        if let Some(why) = needs_newer_macos() {
            return Err(why);
        }
        // libEAFFocuser uses libudev without declaring it
        let udev = ["libudev.so.1", "libudev.so"].iter().find_map(|n| {
            #[cfg(unix)]
            { unsafe { libloading::os::unix::Library::open(Some(*n), libloading::os::unix::RTLD_NOW | libloading::os::unix::RTLD_GLOBAL) }.ok().map(Library::from) }
            #[cfg(not(unix))]
            { let _ = n; None }
        });
        let names = candidate_names(std::env::var("SKYCTL_EAF_LIB").ok(), &skyctl_core::vendorlib::bundled_dirs());
        let mut last = String::new();
        for n in &names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => {
                    log::info!("ZWO EAF library loaded from {n}{}", skyctl_core::vendorlib::origin_note(n));
                    return Self::bind(l, udev);
                }
                Err(e) => last = format!("{n}: {e}"),
            }
        }
        if cfg!(windows) {
            let tried: Vec<(String, String)> = names.iter().map(|n| (n.clone(), last.clone())).collect();
            return Err(skyctl_core::vendorlib::windows_load_error("ZWO's focuser library", "EAF_focuser.dll", "ZWO's EAF SDK for Windows", "SKYCTL_EAF_LIB", None, &tried, |p| std::path::Path::new(p).is_file()));
        }
        Err(format!("{INSTALL_HINT} ({last})"))
    }

    fn bind(lib: Library, udev: Option<Library>) -> std::result::Result<Sdk, String> {
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match EAF_focuser.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| format!("{} is missing {}: {e}", if cfg!(windows) { "EAF_focuser.dll" } else { "libEAFFocuser" }, $n))?
            };
        }
        Ok(Sdk {
            num: sym!("EAFGetNum", FnVoidInt),
            get_id: sym!("EAFGetID", FnIndex),
            open: sym!("EAFOpen", FnId),
            close: sym!("EAFClose", FnId),
            info: sym!("EAFGetProperty", FnInfo),
            mv: sym!("EAFMove", FnSetInt),
            stop: sym!("EAFStop", FnId),
            moving: sym!("EAFIsMoving", FnMoving),
            position: sym!("EAFGetPosition", FnGetInt),
            reset_position: sym!("EAFResetPostion", FnSetInt), // sic: ZWO's spelling
            temp: sym!("EAFGetTemp", FnTemp),
            set_beep: sym!("EAFSetBeep", FnSetBool),
            get_beep: sym!("EAFGetBeep", FnGetBool),
            set_max: sym!("EAFSetMaxStep", FnSetInt),
            get_max: sym!("EAFGetMaxStep", FnGetInt),
            set_backlash: sym!("EAFSetBacklash", FnSetInt),
            get_backlash: sym!("EAFGetBacklash", FnGetInt),
            set_reverse: sym!("EAFSetReverse", FnSetBool),
            get_reverse: sym!("EAFGetReverse", FnGetBool),
            firmware: sym!("EAFGetFirmwareVersion", FnFirmware),
            _lib: lib,
            _udev: udev,
            lock: Mutex::new(()),
        })
    }

    fn check(&self, what: &str, code: c_int) -> Result<()> {
        if code == 0 { Ok(()) } else { Err(Error::Focuser(format!("{what}: {} (code {code})", why(code)))) }
    }
}

/// The oldest macOS ZWO's Apple silicon EAF library loads on (its build's minimum, SDK 1.8.5).
pub const MAC_MIN_MAJOR: u32 = 27;

/// On a Mac older than [`MAC_MIN_MAJOR`], why there is no EAF; `None` elsewhere, and when `SKYCTL_EAF_LIB` names another library.
pub fn needs_newer_macos() -> Option<String> {
    #[cfg(target_os = "macos")]
    if std::env::var_os("SKYCTL_EAF_LIB").is_none() {
        static MAJOR: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
        return too_old((*MAJOR.get_or_init(mac_major))?);
    }
    None
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn too_old(major: u32) -> Option<String> {
    (major < MAC_MIN_MAJOR).then(|| format!("ZWO's EAF library needs macOS {MAC_MIN_MAJOR} or later (this Mac runs macOS {major}): update macOS, or use another focuser"))
}

/// The major number of the running macOS (`kern.osproductversion`).
#[cfg(target_os = "macos")]
fn mac_major() -> Option<u32> {
    let mut buf = [0u8; 32];
    let mut len = buf.len();
    // SAFETY: a NUL-terminated name, and a buffer with its length.
    let rc = unsafe { libc::sysctlbyname(c"kern.osproductversion".as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    if rc != 0 {
        return None;
    }
    std::str::from_utf8(&buf[..len.min(buf.len())]).ok()?.trim_end_matches('\0').split('.').next()?.parse().ok()
}

/// The library names to try: the override, the copy that ships with SkyCtl, then the system's.
fn candidate_names(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["EAF_focuser.dll"], &["EAF_focuser.dll"]);
    }
    skyctl_core::vendorlib::candidates(over, dirs, &["libEAFFocuser.so"], &["libEAFFocuser.so", "libEAFFocuser.so.1", "libEAFFocuser.dylib"])
}

fn sdk() -> Result<Arc<Sdk>> {
    static SDK: Mutex<Option<Arc<Sdk>>> = Mutex::new(None);
    let mut g = SDK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = g.as_ref() { return Ok(s.clone()); }
    let s = Arc::new(Sdk::load().map_err(Error::Focuser)?);
    *g = Some(s.clone());
    Ok(s)
}

/// Why libEAFFocuser could not be loaded, or `None` when it was. Loads it.
pub fn sdk_error() -> Option<String> { sdk().err().map(|e| e.to_string()) }

pub struct EafDriver;

impl FocuserDriver for EafDriver {
    fn name(&self) -> &'static str { "eaf" }

    fn enumerate(&self) -> Result<Vec<FocuserInfo>> {
        let sdk = sdk()?;
        let _g = sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let n = unsafe { (sdk.num)() };
        let mut list = vec![];
        for i in 0..n.max(0) {
            let mut id: c_int = 0;
            if unsafe { (sdk.get_id)(i, &mut id) } != 0 { continue; }
            let mut info = EafInfo { id, name: [0; 64], max_step: 0 };
            let name = if unsafe { (sdk.info)(id, &mut info) } == 0 {
                let bytes: Vec<u8> = info.name.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
                String::from_utf8_lossy(&bytes).trim().to_string()
            } else { String::new() };
            list.push(FocuserInfo { driver: "eaf".into(), id: id.to_string(), name: if name.is_empty() { "ZWO EAF".into() } else { format!("ZWO {name}") } });
        }
        Ok(list)
    }

    fn open(&self, id: &str) -> Result<Box<dyn Focuser>> {
        let sdk = sdk()?;
        let n: c_int = id.parse().map_err(|_| Error::NotFound(format!("focuser {id}")))?;
        {
            let _g = sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
            // After the focuser was unplugged and plugged in again (or lost its power) the library's list of devices is stale and EAFOpen answers "invalid id"
            // until the devices have been counted and asked for their ids again (seen after the camera it hangs from lost power)
            let count = unsafe { (sdk.num)() };
            for i in 0..count.max(0) {
                let mut tmp: c_int = 0;
                unsafe { (sdk.get_id)(i, &mut tmp) };
            }
            sdk.check("EAFOpen", unsafe { (sdk.open)(n) })?;
        }
        let mut f = Eaf { sdk: sdk.clone(), id: n, hardware_max: 65_000, name: "ZWO EAF".into(), firmware: None };
        // the hardware limit and the name the library gives
        {
            let _g = sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut info = EafInfo { id: n, name: [0; 64], max_step: 0 };
            if unsafe { (sdk.info)(n, &mut info) } == 0 {
                if info.max_step > 0 { f.hardware_max = info.max_step as u32; }
                let bytes: Vec<u8> = info.name.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
                let name = String::from_utf8_lossy(&bytes).trim().to_string();
                if !name.is_empty() { f.name = format!("ZWO {name}"); }
            }
            let (mut ma, mut mi, mut bu) = (0u8, 0u8, 0u8);
            if unsafe { (sdk.firmware)(n, &mut ma, &mut mi, &mut bu) } == 0 { f.firmware = Some(format!("{ma}.{mi}.{bu}")); }
        }
        Ok(Box::new(f))
    }
}

pub struct Eaf {
    sdk: Arc<Sdk>,
    id: c_int,
    hardware_max: u32,
    name: String,
    firmware: Option<String>,
}

impl Eaf {
    fn call<T>(&self, f: impl FnOnce(&Sdk, c_int) -> T) -> T {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        f(&self.sdk, self.id)
    }
}

impl Drop for Eaf {
    fn drop(&mut self) {
        let _ = self.call(|s, id| unsafe { (s.close)(id) });
    }
}

impl Focuser for Eaf {
    fn name(&self) -> String { self.name.clone() }
    fn firmware(&self) -> Option<String> { self.firmware.clone() }
    fn hardware_max_step(&self) -> u32 { self.hardware_max }

    fn state(&mut self) -> Result<FocuserState> {
        let (mut pos, mut moving, mut hand, mut t): (c_int, bool, bool, c_float) = (0, false, false, 0.0);
        let (rp, rm, rt) = self.call(|s, id| unsafe { ((s.position)(id, &mut pos), (s.moving)(id, &mut moving, &mut hand), (s.temp)(id, &mut t)) });
        self.sdk.check("EAFGetPosition", rp)?;
        self.sdk.check("EAFIsMoving", rm)?;
        // a missing temperature probe reads as an absurd value (or an error): it is "none", not a number
        let temperature_c = (rt == 0 && t > -60.0 && t < 100.0).then_some(t as f64);
        Ok(FocuserState { position: pos.max(0) as u32, moving, hand_control: hand, temperature_c })
    }

    fn move_to(&mut self, step: u32) -> Result<()> {
        let max = self.settings()?.max_step;
        if step > max { return Err(Error::Invalid(format!("{step} is beyond the maximum position {max}"))); }
        let r = self.call(|s, id| unsafe { (s.mv)(id, step as c_int) });
        self.sdk.check("EAFMove", r)
    }

    fn halt(&mut self) -> Result<()> {
        let r = self.call(|s, id| unsafe { (s.stop)(id) });
        self.sdk.check("EAFStop", r)
    }

    fn settings(&mut self) -> Result<FocuserSettings> {
        let (mut max, mut back, mut rev, mut beep) = (0 as c_int, 0 as c_int, false, false);
        let r = self.call(|s, id| unsafe { [(s.get_max)(id, &mut max), (s.get_backlash)(id, &mut back), (s.get_reverse)(id, &mut rev), (s.get_beep)(id, &mut beep)] });
        for (what, c) in ["EAFGetMaxStep", "EAFGetBacklash", "EAFGetReverse", "EAFGetBeep"].iter().zip(r) { self.sdk.check(what, c)?; }
        Ok(FocuserSettings { max_step: max.max(0) as u32, backlash: back.max(0) as u32, reverse: rev, beep })
    }

    fn set_settings(&mut self, want: &FocuserSettings) -> Result<()> {
        if want.max_step == 0 || want.max_step > self.hardware_max { return Err(Error::Invalid(format!("the maximum position is 1 to {}", self.hardware_max))); }
        if want.backlash > 999 { return Err(Error::Invalid("the backlash is 0 to 999 steps".into())); }
        let have = self.settings()?;
        // only what changed is written: the focuser keeps these in its own memory
        if have.max_step != want.max_step { let r = self.call(|s, id| unsafe { (s.set_max)(id, want.max_step as c_int) }); self.sdk.check("EAFSetMaxStep", r)?; }
        if have.backlash != want.backlash { let r = self.call(|s, id| unsafe { (s.set_backlash)(id, want.backlash as c_int) }); self.sdk.check("EAFSetBacklash", r)?; }
        if have.reverse != want.reverse { let r = self.call(|s, id| unsafe { (s.set_reverse)(id, want.reverse) }); self.sdk.check("EAFSetReverse", r)?; }
        if have.beep != want.beep { let r = self.call(|s, id| unsafe { (s.set_beep)(id, want.beep) }); self.sdk.check("EAFSetBeep", r)?; }
        Ok(())
    }

    fn set_position(&mut self, position: u32) -> Result<()> {
        if self.state()?.moving { return Err(Error::Focuser("it is moving: stop it first".into())); }
        let r = self.call(|s, id| unsafe { (s.reset_position)(id, position as c_int) });
        self.sdk.check("EAFResetPostion", r)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_older_mac_is_told_which_macos_the_eaf_needs() {
        let why = super::too_old(26).expect("26 is too old");
        assert!(why.contains("macOS 27") && why.contains("macOS 26"), "{why}");
        assert_eq!(super::too_old(27), None);
        assert_eq!(super::too_old(28), None);
    }

    use super::*;

    #[cfg(windows)]
    #[test]
    fn on_windows_the_override_leads_and_the_dll_is_looked_for_beside_the_app() {
        let d = std::env::temp_dir().join(format!("skyctl-dll-EAF_focuser-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("EAF_focuser.dll"), b"x").unwrap();
        let c = candidate_names(Some("over.dll".into()), &[d.clone()]);
        assert_eq!(c, vec!["over.dll".to_string(), d.join("EAF_focuser.dll").to_string_lossy().into_owned(), "EAF_focuser.dll".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(not(windows))] // the names of the Unix libraries; the Windows ones are pinned below
    #[test]
    fn the_search_order_is_override_then_bundled_then_system() {
        let d = std::env::temp_dir().join(format!("rf-eaf-bundled-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("libEAFFocuser.so"), b"x").unwrap();
        let c = candidate_names(Some("/x/over.so".into()), &[d.clone()]);
        assert_eq!(c[0], "/x/over.so");
        assert_eq!(c[1], d.join("libEAFFocuser.so").to_string_lossy());
        assert_eq!(c[2], "libEAFFocuser.so");
        // no bundled file: override, then the system names
        assert_eq!(candidate_names(None, &[std::path::PathBuf::from("/nonexistent")])[0], "libEAFFocuser.so");
        let _ = std::fs::remove_dir_all(&d);
    }
}
