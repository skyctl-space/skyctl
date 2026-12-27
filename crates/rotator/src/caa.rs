//! ZWO CAA (Camera Angle Adjuster, a camera rotator) through ZWO's `libCAA` (SDK V1.6.1), opened with `dlopen` at run time and never linked
//! (ADR 0014, ADR 0043, ADR 0045). Written from `CAA_API.h`; **never run on a real CAA**.
//!
//! * The CAA is a USB HID device (03c3:1f20) that the library reads through `/dev/hidraw*`: without the udev rule (the package installs one) it is
//!   found and cannot be opened. Like `libEFWFilter` the library uses `libudev` without listing it, so `libudev.so.1` is loaded first and made global.
//! * Angles are degrees, `float` in the library. `CAAGetDegree`/`CAAMoveTo` work in the library's own frame ("degree"), which `CAACurDegree` can
//!   shift ("set as current degree"); this driver **never calls `CAACurDegree`**, so the frame is the factory one and the sky angle offset the owner
//!   sets is kept by the app (per serial number), not written into the device. Whether the factory frame is the mechanical angle is on the hardware
//!   checklist. `CAAMoveTo` takes 0 to 360 (`CAA_ERROR_OUT_RANGE` outside); `CAAGetMaxDegree` is the upper end limit (`CAAMinDegree` is declared in the header but libCAA 1.6.1 does not export it as a C function: the lower limit is taken as 0).
//! * `CAAMove` (relative) is not used: the header gives its argument a "step value between 0 and MaxStep", which does not say how the other way is
//!   asked for. `move_by` is the default one of the trait: read the angle, move to the sum.
//! * `CAAIsMoving` also says whether the CAA is turned by its hand control ("can't be stopped by calling CAAStop").
//! * The serial number (`CAAGetSerialNumber`, 8 bytes) is the identity. The SDK id of a device changes when it is plugged in again (as the EFW's
//!   does: the engine finds the rotator again by its serial number, `engine/rotator.rs`).
//! * Every call is made one at a time (the SDK is not documented as thread-safe) and inside a panic guard.

use libloading::Library;
use skyctl_core::{Error, Result, Rotator, RotatorDriver, RotatorInfo, RotatorState};
use std::os::raw::{c_char, c_int};
use std::sync::{Arc, Mutex, OnceLock};

const DRIVER: &str = "caa";
const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "ZWO's rotator library (libCAA.so) was not found: the copy that ships with SkyCtl (/opt/skyctl/lib) is missing, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Download ZWO's CAA SDK for Linux, copy lib/x64/libCAA.so (or lib/armv8) to /opt/skyctl/lib or set SKYCTL_CAA_LIB to its path, then restart the app" } else { "ZWO's rotator library (libCAA) was not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_CAA_LIB to the library's path, then restart SkyCtl." };

/// `CAA_INFO`: `int ID; char Name[64]; int MaxStep;`
#[repr(C)]
struct CaaInfo {
    id: c_int,
    name: [c_char; 64],
    max_step: c_int,
}

type FnNum = unsafe extern "C" fn() -> c_int;
type FnIndex = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnId = unsafe extern "C" fn(c_int) -> c_int;
type FnInfo = unsafe extern "C" fn(c_int, *mut CaaInfo) -> c_int;
type FnGetFloat = unsafe extern "C" fn(c_int, *mut f32) -> c_int;
type FnSetFloat = unsafe extern "C" fn(c_int, f32) -> c_int;
/// `CAAIsMoving(int ID, bool *pbVal, bool *pbHandControl)`
type FnMoving = unsafe extern "C" fn(c_int, *mut bool, *mut bool) -> c_int;
type FnGetBool = unsafe extern "C" fn(c_int, *mut bool) -> c_int;
type FnSetBool = unsafe extern "C" fn(c_int, bool) -> c_int;
/// `CAAGetSerialNumber(int ID, CAA_SN *pSN)`: `CAA_SN` is `CAA_ID`, `unsigned char id[8]`.
type FnSerial = unsafe extern "C" fn(c_int, *mut [u8; 8]) -> c_int;
/// `CAAGetFirmwareVersion(int ID, unsigned char *major, *minor, *build)`
type FnFirmware = unsafe extern "C" fn(c_int, *mut u8, *mut u8, *mut u8) -> c_int;
/// `CAAGetType(int ID, CAA_TYPE *pCAAType)`: `CAA_TYPE` is `char type[16]`.
type FnType = unsafe extern "C" fn(c_int, *mut [c_char; 16]) -> c_int;

/// The functions of the library that are used (the table the tests replace).
#[derive(Clone, Copy)]
struct Api {
    num: FnNum,
    get_id: FnIndex,
    open: FnId,
    close: FnId,
    info: FnInfo,
    move_to: FnSetFloat,
    stop: FnId,
    is_moving: FnMoving,
    get_degree: FnGetFloat,
    /// The header declares `CAAMinDegree(int, float*)` but libCAA 1.6.1 exports only a C++ `CAAMinDegree(int, float)` (a setter): it is optional, and the lowest angle is then 0.
    min_degree: Option<FnGetFloat>,
    max_degree: FnGetFloat,
    get_reverse: FnGetBool,
    set_reverse: FnSetBool,
    /// Missing from old libraries, so optional.
    serial: Option<FnSerial>,
    firmware: Option<FnFirmware>,
    kind: Option<FnType>,
}

struct Sdk {
    api: Api,
    _lib: Option<Library>,
    _udev: Option<Library>,
    /// One call at a time.
    lock: Mutex<()>,
}

/// `CAA_ERROR_CODE` in words.
fn why(code: c_int) -> &'static str {
    match code {
        1 => "invalid index",
        2 => "invalid id",
        3 => "invalid value",
        4 if cfg!(windows) => "the rotator could not be opened or was unplugged (is it plugged in, and is another program using it?)",
        4 => if cfg!(target_os = "linux") { "the rotator could not be opened or was unplugged (is the udev rule installed, and is it plugged in?)" } else { "the rotator could not be opened or was unplugged (is it plugged in?)" },
        5 => "the rotator is moving",
        6 => "the rotator is in an error state",
        7 => "general error",
        8 => "not supported",
        9 => "the rotator is not open",
        10 => "the angle is outside 0 to 360",
        11 => "the angle is beyond a limit",
        12 => "the rotator is stalled (blocked: is the cable or the camera in the way?)",
        13 => "the rotator did not answer in time",
        14 => "invalid length",
        _ => "unknown error",
    }
}

fn fail(what: &str, code: c_int) -> Error {
    Error::Rotator(format!("{what}: {} (code {code})", why(code)))
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() { (*s).to_string() } else if let Some(s) = p.downcast_ref::<String>() { s.clone() } else { "unknown panic".into() }
}

/// A panic inside a call into the library becomes an error (the engine then takes its ordinary dropped-device path).
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| Err(Error::Rotator(format!("ZWO CAA SDK: {}", panic_text(p.as_ref())))))
}

/// The library file names to try: the override, the copy that ships with SkyCtl, then the Linux names (the macOS one only on macOS).
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

fn candidates_in(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    if cfg!(windows) {
        // ZWO's Windows SDK 1.6.1 names it CAA_SRC.dll
        return skyctl_core::vendorlib::candidates(over, dirs, &["CAA_SRC.dll", "CAA.dll"], &["CAA_SRC.dll", "CAA.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") { &["libCAA.dylib", "libCAA.so", "libCAA.so.1"] } else { &["libCAA.so", "libCAA.so.1"] };
    skyctl_core::vendorlib::candidates(over, dirs, &["libCAA.so"], system)
}

/// True when the loader's words say that the file itself does not exist (as opposed to one that exists and cannot be loaded).
fn is_not_found(name: &str, e: &str) -> bool {
    let l = e.to_lowercase();
    e.starts_with(&format!("{name}: cannot open shared object file"))
        || (l.contains("no such file") && l.contains(&name.to_lowercase()) && !l.contains("wrong architecture") && !l.contains("incompatible") && !l.contains("mach-o"))
}

/// The message for a failed load: the install hint (with every path tried) when no candidate exists, otherwise what the loader said for each.
fn load_error(tried: &[(String, String)]) -> String {
    if cfg!(windows) {
        return skyctl_core::vendorlib::windows_load_error("ZWO's rotator library", "CAA_SRC.dll", "ZWO's CAA SDK for Windows", "SKYCTL_CAA_LIB", Some("the Microsoft Visual C++ 2008 Redistributable (x64), from https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe"), tried, |p| std::path::Path::new(p).is_file());
    }
    let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
    if tried.iter().all(|(n, e)| is_not_found(n, e)) {
        format!("{INSTALL_HINT} (tried {all})")
    } else {
        format!(
            "ZWO's rotator library (libCAA) was found but could not be loaded: {all}. This usually means the file is for another architecture, \
             needs a library that is not installed (libstdc++, libudev), or is too old: if it is not the copy bundled with SkyCtl, remove it or unset SKYCTL_CAA_LIB"
        )
    }
}

impl Sdk {
    fn load() -> std::result::Result<Sdk, String> {
        // libCAA uses libudev without declaring it
        let udev = ["libudev.so.1", "libudev.so"].iter().find_map(|n| {
            #[cfg(unix)]
            { unsafe { libloading::os::unix::Library::open(Some(*n), libloading::os::unix::RTLD_NOW | libloading::os::unix::RTLD_GLOBAL) }.ok().map(Library::from) }
            #[cfg(not(unix))]
            { let _ = n; None }
        });
        Self::load_from(&candidate_names(std::env::var("SKYCTL_CAA_LIB").ok()), udev)
    }

    fn load_from(names: &[String], udev: Option<Library>) -> std::result::Result<Sdk, String> {
        let mut tried: Vec<(String, String)> = Vec::new();
        for n in names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => {
                    log::info!("ZWO rotator library loaded from {n}{}", skyctl_core::vendorlib::origin_note(n));
                    return Self::bind(l, udev);
                }
                Err(e) => tried.push((n.clone(), e.to_string())),
            }
        }
        Err(load_error(&tried))
    }

    fn bind(lib: Library, udev: Option<Library>) -> std::result::Result<Sdk, String> {
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match CAA_API.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| format!("{} is missing {}: {e}", if cfg!(windows) { "CAA_SRC.dll" } else { "libCAA" }, $n))?
            };
        }
        macro_rules! opt {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures match CAA_API.h.
                unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.ok().map(|f| *f)
            };
        }
        let api = Api {
            num: sym!("CAAGetNum", FnNum),
            get_id: sym!("CAAGetID", FnIndex),
            open: sym!("CAAOpen", FnId),
            close: sym!("CAAClose", FnId),
            info: sym!("CAAGetProperty", FnInfo),
            move_to: sym!("CAAMoveTo", FnSetFloat),
            stop: sym!("CAAStop", FnId),
            is_moving: sym!("CAAIsMoving", FnMoving),
            get_degree: sym!("CAAGetDegree", FnGetFloat),
            min_degree: opt!("CAAMinDegree", FnGetFloat),
            max_degree: sym!("CAAGetMaxDegree", FnGetFloat),
            get_reverse: sym!("CAAGetReverse", FnGetBool),
            set_reverse: sym!("CAASetReverse", FnSetBool),
            serial: opt!("CAAGetSerialNumber", FnSerial),
            firmware: opt!("CAAGetFirmwareVersion", FnFirmware),
            kind: opt!("CAAGetType", FnType),
        };
        Ok(Sdk { api, _lib: Some(lib), _udev: udev, lock: Mutex::new(()) })
    }

    /// The rotator's serial number as hex, `None` when the library or the firmware has none (the call fails, or it reads all zeros or all 0xff).
    fn serial(&self, id: c_int) -> Option<String> {
        let f = self.api.serial?;
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut sn = [0u8; 8];
        let code = guard(|| Ok(unsafe { f(id, &mut sn) })).ok()?;
        serial_hex(code, &sn)
    }

    /// Every rotator the library lists: (id, name, MaxStep). `CAAGetNum` refreshes the list: it is called every time.
    fn list(&self) -> Result<Vec<(c_int, String, i32)>> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        guard(|| {
            let n = unsafe { (self.api.num)() };
            let mut out = vec![];
            for i in 0..n.max(0) {
                let mut id: c_int = 0;
                if unsafe { (self.api.get_id)(i, &mut id) } != 0 { continue; }
                let mut info = CaaInfo { id, name: [0; 64], max_step: 0 };
                if unsafe { (self.api.info)(id, &mut info) } != 0 { continue; }
                out.push((id, text_of(&info.name), info.max_step));
            }
            Ok(out)
        })
    }
}

/// The loaded library, or why it is not (tried again on every call until it loads, so installing it needs no restart of the check).
fn sdk() -> std::result::Result<Arc<Sdk>, String> {
    static SDK: Mutex<Option<Arc<Sdk>>> = Mutex::new(None);
    let mut g = SDK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = g.as_ref() { return Ok(s.clone()); }
    let s = Arc::new(Sdk::load()?);
    *g = Some(s.clone());
    Ok(s)
}

/// Why the library cannot be used, or `None` when it loads.
pub fn sdk_error() -> Option<String> { sdk().err() }

fn serial_hex(code: c_int, sn: &[u8; 8]) -> Option<String> {
    if code != 0 || sn.iter().all(|b| *b == 0) || sn.iter().all(|b| *b == 0xff) { return None; }
    Some(sn.iter().map(|b| format!("{b:02x}")).collect())
}

fn text_of(raw: &[c_char]) -> String {
    let bytes: Vec<u8> = raw.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

/// "ZWO CAA" from the library's own name ("CAA", or the type "CAA-M54"; "ZWO ..." is kept).
fn display_name(raw: &str) -> String {
    if raw.is_empty() { "ZWO CAA".into() } else if raw.to_lowercase().starts_with("zwo") { raw.into() } else { format!("ZWO {raw}") }
}

fn infos(list: &[(c_int, String, i32)]) -> Vec<RotatorInfo> {
    let many = list.len() > 1;
    list.iter()
        .enumerate()
        .map(|(i, (id, name, _))| RotatorInfo {
            driver: DRIVER.into(),
            id: id.to_string(),
            name: if many { format!("{} ({})", display_name(name), i + 1) } else { display_name(name) },
        })
        .collect()
}

pub struct CaaDriver;

impl RotatorDriver for CaaDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<RotatorInfo>> {
        match sdk() {
            Ok(s) => Ok(infos(&s.list()?)),
            Err(e) => {
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::info!("ZWO rotator driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn Rotator>> {
        let s = sdk().map_err(Error::Rotator)?;
        Ok(Box::new(open_rotator(s, id)?))
    }
}

pub struct Caa {
    sdk: Arc<Sdk>,
    id: c_int,
    name: String,
    serial: Option<String>,
    firmware: Option<String>,
    range: (f64, f64),
}

fn open_rotator(sdk: Arc<Sdk>, id: &str) -> Result<Caa> {
    let n: c_int = id.parse().map_err(|_| Error::NotFound(format!("ZWO rotator {id}")))?;
    // After the rotator was unplugged and plugged in again the library's list is stale and CAAOpen answers "invalid id" until the devices have
    // been counted and asked for again (the EFW and the EAF do the same): list first.
    let list = sdk.list()?;
    let (_, raw, max_step) = list.iter().find(|w| w.0 == n).ok_or_else(|| Error::NotFound(format!("ZWO rotator {id}")))?.clone();
    let (range, firmware, kind) = {
        let _g = sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (sdk.api.open)(n) }))?;
        if code != 0 { return Err(fail("open", code)); }
        guard(|| {
            let float = |f: FnGetFloat| { let mut v = 0f32; (unsafe { f(n, &mut v) } == 0).then_some(v as f64) };
            let top_default = if max_step > 0 { max_step as f64 } else { 360.0 };
            let (lo, hi) = (sdk.api.min_degree.and_then(float).unwrap_or(0.0), float(sdk.api.max_degree).unwrap_or(top_default));
            // a nonsense pair (reads that came back as zeros) is the whole circle
            let range = if hi > lo && hi <= 360.0 && lo >= 0.0 { (lo, hi) } else { (0.0, top_default.clamp(1.0, 360.0)) };
            let firmware = sdk.api.firmware.and_then(|f| {
                let (mut a, mut b, mut c) = (0u8, 0u8, 0u8);
                (unsafe { f(n, &mut a, &mut b, &mut c) } == 0).then(|| format!("{a}.{b}.{c}"))
            });
            let kind = sdk.api.kind.and_then(|f| {
                let mut t = [0 as c_char; 16];
                (unsafe { f(n, &mut t) } == 0).then(|| text_of(&t)).filter(|t| !t.is_empty())
            });
            Ok((range, firmware, kind))
        })?
    };
    let serial = sdk.serial(n);
    let name = display_name(kind.as_deref().unwrap_or(&raw));
    log::info!("ZWO rotator {id}: {name}, range {:.1} to {:.1} degrees, firmware {}, serial {}", range.0, range.1, firmware.as_deref().unwrap_or("not readable"), serial.as_deref().unwrap_or("not readable"));
    Ok(Caa { sdk, id: n, name, serial, firmware, range })
}

impl Drop for Caa {
    fn drop(&mut self) {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard(|| Ok(unsafe { (self.sdk.api.close)(self.id) }));
    }
}

impl Rotator for Caa {
    fn name(&self) -> String { self.name.clone() }
    fn identity(&self) -> Option<String> { self.serial.as_ref().map(|s| format!("caa-{s}")) }
    fn firmware(&self) -> Option<String> { self.firmware.clone() }
    fn range(&self) -> (f64, f64) { self.range }

    fn state(&mut self) -> Result<RotatorState> {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        // "moving" first, then the angle: a rotator that says it is not moving has stopped, so the angle read after it is where it stopped
        let (code_d, deg, code_m, moving, hand) = guard(|| {
            let (mut m, mut h) = (false, false);
            let cm = unsafe { (self.sdk.api.is_moving)(self.id, &mut m, &mut h) };
            let mut d = 0f32;
            let cd = unsafe { (self.sdk.api.get_degree)(self.id, &mut d) };
            Ok((cd, d, cm, m, h))
        })?;
        if code_d != 0 { return Err(fail("position", code_d)); }
        if code_m != 0 { return Err(fail("moving", code_m)); }
        Ok(RotatorState { angle_deg: deg as f64, moving, hand_control: hand })
    }

    fn move_to(&mut self, deg: f64) -> Result<()> {
        let (lo, hi) = self.range;
        // a hair of room for the float rounding of what the position reported
        if !deg.is_finite() || deg < lo - 0.05 || deg > hi + 0.05 {
            return Err(Error::Invalid(format!("{deg:.1} degrees is outside the rotator's range, {lo:.1} to {hi:.1}")));
        }
        let to = deg.clamp(lo, hi) as f32;
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (self.sdk.api.move_to)(self.id, to) }))?;
        if code != 0 { return Err(fail("move", code)); }
        Ok(())
    }

    fn halt(&mut self) -> Result<()> {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (self.sdk.api.stop)(self.id) }))?;
        if code != 0 { return Err(fail("stop", code)); }
        Ok(())
    }

    fn reverse(&mut self) -> Result<Option<bool>> {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let (code, v) = guard(|| {
            let mut b = false;
            let c = unsafe { (self.sdk.api.get_reverse)(self.id, &mut b) };
            Ok((c, b))
        })?;
        if code != 0 { return Err(fail("direction", code)); }
        Ok(Some(v))
    }

    fn set_reverse(&mut self, on: bool) -> Result<()> {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (self.sdk.api.set_reverse)(self.id, on) }))?;
        if code != 0 { return Err(fail("set direction", code)); }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state of the pretend library; its functions below are the table's entries. One test at a time uses it.
    #[derive(Default)]
    struct Fake {
        devices: Vec<(c_int, &'static str, c_int)>,
        deg: f32,
        /// where it goes and how many polls still read "moving"
        moving: Option<(f32, u32)>,
        never_arrives: bool,
        hand: bool,
        removed: bool,
        stalled: bool,
        reverse: bool,
        range: (f32, f32),
        opened: Vec<c_int>,
        closed: Vec<c_int>,
        moves: Vec<f32>,
        stops: u32,
        /// serial number answered (`None`: the call fails "not supported")
        serial: Option<[u8; 8]>,
    }
    static FAKE: Mutex<Option<Fake>> = Mutex::new(None);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn with<T>(f: impl FnOnce(&mut Fake) -> T) -> T { f(FAKE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().unwrap()) }

    unsafe extern "C" fn f_num() -> c_int { with(|f| f.devices.len() as c_int) }
    unsafe extern "C" fn f_id(i: c_int, id: *mut c_int) -> c_int {
        with(|f| match f.devices.get(i as usize) { Some(w) => { *id = w.0; 0 } None => 1 })
    }
    unsafe extern "C" fn f_info(id: c_int, info: *mut CaaInfo) -> c_int {
        with(|f| match f.devices.iter().find(|w| w.0 == id) {
            Some(w) => {
                (*info).id = id;
                (*info).max_step = w.2;
                for (d, s) in (*info).name.iter_mut().zip(w.1.bytes().chain(std::iter::once(0))) { *d = s as c_char; }
                0
            }
            None => 2,
        })
    }
    unsafe extern "C" fn f_open(id: c_int) -> c_int {
        with(|f| if f.removed { 4 } else if f.devices.iter().any(|w| w.0 == id) { f.opened.push(id); 0 } else { 2 })
    }
    unsafe extern "C" fn f_close(id: c_int) -> c_int { with(|f| { f.closed.push(id); 0 }) }
    unsafe extern "C" fn f_move(_id: c_int, to: f32) -> c_int {
        with(|f| {
            if f.removed { return 4; }
            if f.stalled { return 12; }
            if to < 0.0 || to > 360.0 { return 10; }
            f.moves.push(to);
            f.moving = Some((to, 2));
            0
        })
    }
    unsafe extern "C" fn f_stop(_id: c_int) -> c_int {
        with(|f| { f.stops += 1; f.moving = None; 0 })
    }
    unsafe extern "C" fn f_is_moving(_id: c_int, m: *mut bool, h: *mut bool) -> c_int {
        with(|f| {
            if f.removed { return 4; }
            *h = f.hand;
            if let Some((to, left)) = f.moving {
                if f.never_arrives || left > 0 {
                    f.moving = Some((to, left.saturating_sub(1)));
                    *m = true;
                    return 0;
                }
                f.deg = to;
                f.moving = None;
            }
            *m = false;
            0
        })
    }
    unsafe extern "C" fn f_degree(_id: c_int, p: *mut f32) -> c_int {
        with(|f| if f.removed { 4 } else { *p = f.deg; 0 })
    }
    unsafe extern "C" fn f_min(_id: c_int, p: *mut f32) -> c_int { with(|f| { *p = f.range.0; 0 }) }
    unsafe extern "C" fn f_max(_id: c_int, p: *mut f32) -> c_int { with(|f| { *p = f.range.1; 0 }) }
    unsafe extern "C" fn f_get_rev(_id: c_int, b: *mut bool) -> c_int { with(|f| { *b = f.reverse; 0 }) }
    unsafe extern "C" fn f_set_rev(_id: c_int, b: bool) -> c_int { with(|f| { f.reverse = b; 0 }) }
    unsafe extern "C" fn f_serial(_id: c_int, sn: *mut [u8; 8]) -> c_int {
        with(|f| match f.serial { Some(s) => { *sn = s; 0 } None => 8 })
    }
    unsafe extern "C" fn f_fw(_id: c_int, a: *mut u8, b: *mut u8, c: *mut u8) -> c_int { *a = 1; *b = 2; *c = 3; 0 }
    unsafe extern "C" fn f_type(_id: c_int, t: *mut [c_char; 16]) -> c_int {
        for (d, s) in (*t).iter_mut().zip(b"CAA-M54\0".iter()) { *d = *s as c_char; }
        0
    }

    fn fake_sdk() -> Arc<Sdk> {
        let api = Api {
            num: f_num, get_id: f_id, open: f_open, close: f_close, info: f_info, move_to: f_move, stop: f_stop, is_moving: f_is_moving, get_degree: f_degree,
            min_degree: Some(f_min), max_degree: f_max, get_reverse: f_get_rev, set_reverse: f_set_rev, serial: Some(f_serial), firmware: Some(f_fw), kind: Some(f_type),
        };
        Arc::new(Sdk { api, _lib: None, _udev: None, lock: Mutex::new(()) })
    }

    fn setup(mut f: Fake) -> (std::sync::MutexGuard<'static, ()>, Arc<Sdk>) {
        let g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        if f.range == (0.0, 0.0) { f.range = (0.0, 360.0); }
        *FAKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        (g, fake_sdk())
    }

    #[test]
    fn it_lists_rotators_by_name_and_numbers_two() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], ..Default::default() });
        let i = infos(&s.list().unwrap());
        assert_eq!((i[0].driver.as_str(), i[0].id.as_str(), i[0].name.as_str()), ("caa", "0", "ZWO CAA"));
        with(|f| f.devices.push((1, "ZWO CAA", 360)));
        let i = infos(&s.list().unwrap());
        assert_eq!((i[0].name.as_str(), i[1].name.as_str(), i[1].id.as_str()), ("ZWO CAA (1)", "ZWO CAA (2)", "1"));
        assert_eq!(display_name(""), "ZWO CAA");
    }

    #[test]
    fn it_opens_reports_the_range_moves_arrives_halts_and_closes_on_drop() {
        let (_g, s) = setup(Fake { devices: vec![(3, "CAA", 360)], deg: 10.0, serial: Some([1, 2, 3, 4, 5, 6, 7, 8]), ..Default::default() });
        let mut r = open_rotator(s, "3").unwrap();
        assert_eq!((r.name().as_str(), r.range(), r.firmware().as_deref()), ("ZWO CAA-M54", (0.0, 360.0), Some("1.2.3")));
        assert_eq!(r.identity().as_deref(), Some("caa-0102030405060708"));
        let st = r.state().unwrap();
        assert_eq!((st.angle_deg, st.moving, st.hand_control), (10.0, false, false));
        r.move_to(120.5).unwrap();
        assert!(r.state().unwrap().moving);
        assert!(r.state().unwrap().moving);
        let st = r.state().unwrap();
        assert_eq!((st.angle_deg, st.moving), (120.5, false));
        // out of range is refused before it is sent
        assert!(matches!(r.move_to(361.0), Err(Error::Invalid(_))) && matches!(r.move_to(-2.0), Err(Error::Invalid(_))) && r.move_to(f64::NAN).is_err());
        // a move by an amount is the position plus it
        r.move_by(-20.5).unwrap();
        r.halt().unwrap();
        with(|f| {
            assert_eq!(f.moves, vec![120.5, 100.0]);
            assert_eq!(f.stops, 1);
        });
        drop(r);
        with(|f| {
            assert_eq!(f.opened, vec![3]);
            assert_eq!(f.closed, vec![3]);
        });
    }

    #[test]
    fn the_limits_the_library_reports_are_the_range_and_nonsense_is_the_whole_circle() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], range: (10.0, 350.0), ..Default::default() });
        let mut r = open_rotator(s.clone(), "0").unwrap();
        assert_eq!(r.range(), (10.0, 350.0));
        assert!(r.move_to(5.0).is_err() && r.move_to(355.0).is_err());
        assert!(r.move_to(10.0).is_ok() && r.move_to(350.0).is_ok());
        with(|f| f.range = (200.0, 100.0));
        assert_eq!(open_rotator(s, "0").unwrap().range(), (0.0, 360.0));
    }

    #[test]
    fn the_direction_is_read_and_set_and_hand_control_is_reported() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], ..Default::default() });
        let mut r = open_rotator(s, "0").unwrap();
        assert_eq!(r.reverse().unwrap(), Some(false));
        r.set_reverse(true).unwrap();
        assert_eq!(r.reverse().unwrap(), Some(true));
        with(|f| f.hand = true);
        assert!(r.state().unwrap().hand_control);
    }

    #[test]
    fn the_identity_is_the_serial_as_hex_and_none_when_the_call_fails_or_reads_nothing() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], serial: Some([0x12, 0xab, 0, 0, 0, 0, 0x01, 0xff]), ..Default::default() });
        assert_eq!(open_rotator(s.clone(), "0").unwrap().identity().as_deref(), Some("caa-12ab0000000001ff"));
        with(|f| f.serial = None);
        assert_eq!(open_rotator(s.clone(), "0").unwrap().identity(), None, "the call fails: no identity, the engine falls back");
        with(|f| f.serial = Some([0; 8]));
        assert_eq!(open_rotator(s.clone(), "0").unwrap().identity(), None, "all zeros");
        with(|f| f.serial = Some([0xff; 8]));
        assert_eq!(open_rotator(s, "0").unwrap().identity(), None, "all ff");
        // a library without the symbols that are optional
        let mut api = fake_sdk().api;
        api.serial = None;
        api.firmware = None;
        api.kind = None;
        api.min_degree = None; // ZWO's 1.6.1 library does not export it
        let sdk = Arc::new(Sdk { api, _lib: None, _udev: None, lock: Mutex::new(()) });
        assert_eq!(sdk.serial(0), None);
        let r = open_rotator(sdk, "0").unwrap();
        assert_eq!((r.name().as_str(), r.firmware(), r.range()), ("ZWO CAA", None, (0.0, 360.0)));
    }

    #[test]
    fn a_stall_a_wrong_angle_and_an_unplugged_rotator_are_said_in_words() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], ..Default::default() });
        let mut r = open_rotator(s, "0").unwrap();
        with(|f| f.stalled = true);
        let e = r.move_to(10.0).unwrap_err().to_string();
        assert!(e.contains("stalled") && e.contains("code 12"), "{e}");
        with(|f| { f.stalled = false; f.removed = true; });
        assert!(r.state().unwrap_err().to_string().contains("unplugged"));
        with(|f| f.removed = false);
        assert_eq!(r.state().unwrap().angle_deg, 0.0);
    }

    #[test]
    fn a_rotator_that_never_arrives_reads_moving_for_ever_and_the_engine_calls_it_stuck() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], never_arrives: true, ..Default::default() });
        let mut r = open_rotator(s, "0").unwrap();
        r.move_to(90.0).unwrap();
        for _ in 0..50 {
            assert!(r.state().unwrap().moving);
        }
    }

    #[test]
    fn open_errors_are_said_in_words_and_an_unknown_rotator_is_not_found() {
        let (_g, s) = setup(Fake { devices: vec![(0, "CAA", 360)], removed: true, ..Default::default() });
        assert!(matches!(open_rotator(s.clone(), "9"), Err(Error::NotFound(_))));
        assert!(matches!(open_rotator(s.clone(), "x"), Err(Error::NotFound(_))));
        let e = open_rotator(s, "0").err().unwrap().to_string();
        let hint = if cfg!(target_os = "linux") { "udev rule" } else { "plugged in" }; // the udev rule is Linux only
        assert!(e.contains(hint) && e.contains("code 4"), "{e}");
    }

    #[test]
    fn a_panic_in_the_library_is_an_error() {
        // (a panic cannot cross the C ABI of the fake table, so the guard is tried on its own: every call into the library goes through it)
        let e = guard::<()>(|| panic!("CAA: not open")).unwrap_err().to_string();
        assert!(e.contains("ZWO CAA SDK: CAA: not open"), "{e}");
        assert_eq!(guard(|| Ok(3)).unwrap(), 3);
    }

    #[cfg(not(windows))] // pins the Unix library names, the Unix loader's words and the Linux install hint
    #[test]
    fn a_missing_library_lists_every_path_tried_with_the_install_hint() {
        let names = vec!["/nonexistent/libCAA.so".to_string(), "libCAA-not-here.so".to_string()];
        let e = Sdk::load_from(&names, None).err().unwrap();
        assert!(e.contains("not found") && e.contains("SKYCTL_CAA_LIB") && e.contains("/nonexistent/libCAA.so") && e.contains("libCAA-not-here.so"), "{e}");
        // a file that exists and is not a library is "found but could not be loaded", with no install hint
        let f = std::env::temp_dir().join(format!("rf-caa-{}.so", std::process::id()));
        std::fs::write(&f, b"not a library").unwrap();
        let e = Sdk::load_from(&[f.to_string_lossy().into()], None).err().unwrap();
        let _ = std::fs::remove_file(&f);
        assert!(e.contains("could not be loaded") && !e.contains("was not found"), "{e}");
        let c = candidate_names(Some("/x/libCAA.so".into()));
        assert_eq!(c[0], "/x/libCAA.so");
        assert!(c.iter().any(|n| n == "libCAA.so"));
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_override_leads_and_the_dll_is_looked_for_beside_the_app() {
        let d = std::env::temp_dir().join(format!("skyctl-dll-CAA-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("CAA_SRC.dll"), b"x").unwrap();
        let c = candidates_in(Some("over.dll".into()), &[d.clone()]);
        assert_eq!(c, vec!["over.dll".to_string(), d.join("CAA_SRC.dll").to_string_lossy().into_owned(), "CAA_SRC.dll".to_string(), "CAA.dll".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(not(windows))] // the names of the Unix libraries; the Windows ones are pinned below
    #[test]
    fn the_search_order_is_override_then_bundled_then_system() {
        let d = std::env::temp_dir().join(format!("rf-caa-bundled-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("libCAA.so"), b"x").unwrap();
        let c = candidates_in(Some("/x/over.so".into()), &[d.clone()]);
        assert_eq!(c[0], "/x/over.so");
        assert_eq!(c[1], d.join("libCAA.so").to_string_lossy());
        assert_eq!(c[2], if cfg!(target_os = "macos") { "libCAA.dylib" } else { "libCAA.so" });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_driver_without_the_library_lists_nothing_and_refuses_to_open() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("SKYCTL_CAA_LIB", "/nonexistent/libCAA.so");
        // (a machine that really has libCAA installed loads it: only test where it does not)
        if sdk().is_err() {
            assert!(CaaDriver.enumerate().unwrap().is_empty());
            assert!(CaaDriver.open("0").is_err());
            assert!(sdk_error().unwrap().contains("/nonexistent/libCAA.so"));
        }
        std::env::remove_var("SKYCTL_CAA_LIB");
    }
}
