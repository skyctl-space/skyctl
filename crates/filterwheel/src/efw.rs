//! ZWO EFW filter wheel through ZWO's `libEFWFilter` (the libasi package ships it, as it does `libEAFFocuser`), opened with `dlopen` at run time
//! and never linked or bundled (ADR 0014, ADR 0038). Written from `EFW_filter.h`; **never run on a real wheel**.
//!
//! * The EFW is a HID device that the library reads through `/dev/hidraw*`: without the udev rule (the package installs one) it is found
//!   and cannot be opened (`EFWOpen` says "removed", 4).
//! * Like `libEAFFocuser` the library uses `libudev` without listing it, so `libudev.so.1` is loaded first and made global.
//! * `EFWGetPosition` answers -1 while the wheel turns: that is `position() == None`. A wheel that never answers anything else is reported
//!   stuck by the engine after 15 s (`engine/wheel.rs`), as the ToupTek one is: nothing here times out.
//! * The wheel turns the shortest way unless it is set to "unidirectional" (`EFWSetDirection`); the setting lives in the wheel. This driver
//!   leaves it as it finds it and writes the direction it found to the log (the `FilterWheel` trait has no direction yet).
//! * Every call is made one at a time (the SDK is not documented as thread-safe) and inside a panic guard.

use libloading::Library;
use skyctl_core::{Error, FilterWheel, FilterWheelDriver, FilterWheelInfo, Result};
use std::os::raw::{c_char, c_int};
use std::sync::{Arc, Mutex, OnceLock};

const DRIVER: &str = "efw";
const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "ZWO's filter wheel library (libEFWFilter.so) was not found: the copy that ships with SkyCtl (/opt/skyctl/lib) is missing, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Install the package libasi (Ubuntu: multiverse, Debian: non-free) or set SKYCTL_EFW_LIB to the library's path, then restart the app" } else { "ZWO's filter wheel library (libEFWFilter) was not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture ZWO's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_EFW_LIB to the library's path, then restart SkyCtl." };

#[repr(C)]
struct EfwInfo {
    id: c_int,
    name: [c_char; 64],
    slot_num: c_int,
}

type FnNum = unsafe extern "C" fn() -> c_int;
type FnIndex = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnId = unsafe extern "C" fn(c_int) -> c_int;
type FnInfo = unsafe extern "C" fn(c_int, *mut EfwInfo) -> c_int;
type FnGetInt = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnSetInt = unsafe extern "C" fn(c_int, c_int) -> c_int;
/// `EFWGetSerialNumber(int ID, EFW_SN *pSN)`: `EFW_SN` is 8 bytes.
type FnSerial = unsafe extern "C" fn(c_int, *mut [u8; 8]) -> c_int;
type FnGetBool = unsafe extern "C" fn(c_int, *mut bool) -> c_int;

/// The functions of the library that are used (the table the tests replace).
#[derive(Clone, Copy)]
struct Api {
    num: FnNum,
    get_id: FnIndex,
    open: FnId,
    close: FnId,
    info: FnInfo,
    position: FnGetInt,
    set_position: FnSetInt,
    direction: FnGetBool,
    /// Missing from old libraries, so optional.
    serial: Option<FnSerial>,
}

struct Sdk {
    api: Api,
    _lib: Option<Library>,
    _udev: Option<Library>,
    /// One call at a time.
    lock: Mutex<()>,
}

/// `EFW_ERROR_CODE` in words.
fn why(code: c_int) -> &'static str {
    match code {
        1 => "invalid index",
        2 => "invalid id",
        3 => "invalid value",
        4 if cfg!(windows) => "the wheel could not be opened or was unplugged (is it plugged in, and is another program using it?)",
        4 => if cfg!(target_os = "linux") { "the wheel could not be opened or was unplugged (is the udev rule installed, and is it plugged in?)" } else { "the wheel could not be opened or was unplugged (is it plugged in?)" },
        5 => "the wheel is turning",
        6 => "the wheel is in an error state",
        7 => "general error",
        8 => "not supported",
        9 => "the wheel is not open",
        _ => "unknown error",
    }
}

fn fail(what: &str, code: c_int) -> Error {
    Error::Camera(format!("filter wheel {what}: {} (code {code})", why(code)))
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() { (*s).to_string() } else if let Some(s) = p.downcast_ref::<String>() { s.clone() } else { "unknown panic".into() }
}

/// A panic inside a call into the library becomes an error (the engine then takes its ordinary dropped-device path).
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| Err(Error::Camera(format!("ZWO EFW SDK: {}", panic_text(p.as_ref())))))
}

/// The library file names to try: the override, the copy that ships with SkyCtl, then the Linux names (the macOS one only on macOS).
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

fn candidates_in(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["EFW_filter.dll"], &["EFW_filter.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") { &["libEFWFilter.dylib", "libEFWFilter.so", "libEFWFilter.so.1"] } else { &["libEFWFilter.so", "libEFWFilter.so.1"] };
    skyctl_core::vendorlib::candidates(over, dirs, &["libEFWFilter.so"], system)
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
        return skyctl_core::vendorlib::windows_load_error("ZWO's filter wheel library", "EFW_filter.dll", "ZWO's EFW SDK for Windows", "SKYCTL_EFW_LIB", Some("the Microsoft Visual C++ 2008 Redistributable (x64), from https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe"), tried, |p| std::path::Path::new(p).is_file());
    }
    let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
    if tried.iter().all(|(n, e)| is_not_found(n, e)) {
        format!("{INSTALL_HINT} (tried {all})")
    } else {
        format!(
            "ZWO's filter wheel library (libEFWFilter) was found but could not be loaded: {all}. This usually means the file is for another architecture, \
             needs a library that is not installed (libstdc++, libudev), or is too old: if it is not the copy bundled with SkyCtl, remove it or unset SKYCTL_EFW_LIB"
        )
    }
}

impl Sdk {
    fn load() -> std::result::Result<Sdk, String> {
        // libEFWFilter uses libudev without declaring it
        let udev = ["libudev.so.1", "libudev.so"].iter().find_map(|n| {
            #[cfg(unix)]
            { unsafe { libloading::os::unix::Library::open(Some(*n), libloading::os::unix::RTLD_NOW | libloading::os::unix::RTLD_GLOBAL) }.ok().map(Library::from) }
            #[cfg(not(unix))]
            { let _ = n; None }
        });
        Self::load_from(&candidate_names(std::env::var("SKYCTL_EFW_LIB").ok()), udev)
    }

    fn load_from(names: &[String], udev: Option<Library>) -> std::result::Result<Sdk, String> {
        let mut tried: Vec<(String, String)> = Vec::new();
        for n in names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => {
                    log::info!("ZWO filter wheel library loaded from {n}{}", skyctl_core::vendorlib::origin_note(n));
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
                // SAFETY: the signatures match EFW_filter.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| format!("{} is missing {}: {e}", if cfg!(windows) { "EFW_filter.dll" } else { "libEFWFilter" }, $n))?
            };
        }
        let api = Api {
            num: sym!("EFWGetNum", FnNum),
            get_id: sym!("EFWGetID", FnIndex),
            open: sym!("EFWOpen", FnId),
            close: sym!("EFWClose", FnId),
            info: sym!("EFWGetProperty", FnInfo),
            position: sym!("EFWGetPosition", FnGetInt),
            set_position: sym!("EFWSetPosition", FnSetInt),
            direction: sym!("EFWGetDirection", FnGetBool),
            // SAFETY: the signature matches EFW_filter.h.
            serial: unsafe { lib.get::<FnSerial>(b"EFWGetSerialNumber\0") }.ok().map(|f| *f),
        };
        Ok(Sdk { api, _lib: Some(lib), _udev: udev, lock: Mutex::new(()) })
    }

    /// The wheel's serial number as hex, `None` when the library or the firmware has none (the call fails, or it reads all zeros or all 0xff).
    /// A wheel without one has no identity (the engine then falls back to `driver/name`).
    fn serial(&self, id: c_int) -> Option<String> {
        let f = self.api.serial?;
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut sn = [0u8; 8];
        let code = guard(|| Ok(unsafe { f(id, &mut sn) })).ok()?;
        serial_hex(code, &sn)
    }

    /// Every wheel the library lists: (id, name, slots).
    fn list(&self) -> Result<Vec<(c_int, String, u32)>> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        guard(|| {
            let n = unsafe { (self.api.num)() };
            let mut out = vec![];
            for i in 0..n.max(0) {
                let mut id: c_int = 0;
                if unsafe { (self.api.get_id)(i, &mut id) } != 0 { continue; }
                let mut info = EfwInfo { id, name: [0; 64], slot_num: 0 };
                if unsafe { (self.api.info)(id, &mut info) } != 0 { continue; }
                out.push((id, name_of(&info.name), info.slot_num.max(0) as u32));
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

/// Why the library cannot be used, or `None` when it loads (the bus check in the server asks every few seconds).
pub fn sdk_error() -> Option<String> { sdk().err() }

fn serial_hex(code: c_int, sn: &[u8; 8]) -> Option<String> {
    if code != 0 || sn.iter().all(|b| *b == 0) || sn.iter().all(|b| *b == 0xff) { return None; }
    Some(sn.iter().map(|b| format!("{b:02x}")).collect())
}

fn name_of(raw: &[c_char; 64]) -> String {
    let bytes: Vec<u8> = raw.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

/// "ZWO EFW" from the library's own name ("EFW", or "ZWO EFW" on some versions).
fn display_name(raw: &str) -> String {
    if raw.is_empty() { "ZWO EFW".into() } else if raw.to_lowercase().starts_with("zwo") { raw.into() } else { format!("ZWO {raw}") }
}

fn infos(list: &[(c_int, String, u32)]) -> Vec<FilterWheelInfo> {
    let many = list.len() > 1;
    list.iter()
        .enumerate()
        .map(|(i, (id, name, _))| FilterWheelInfo {
            driver: DRIVER.into(),
            id: id.to_string(),
            name: if many { format!("{} ({})", display_name(name), i + 1) } else { display_name(name) },
        })
        .collect()
}

pub struct EfwDriver;

impl FilterWheelDriver for EfwDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<FilterWheelInfo>> {
        match sdk() {
            Ok(s) => Ok(infos(&s.list()?)),
            Err(e) => {
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::info!("ZWO filter wheel driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn FilterWheel>> {
        let s = sdk().map_err(Error::Camera)?;
        Ok(Box::new(open_wheel(s, id)?))
    }
}

pub struct Efw {
    sdk: Arc<Sdk>,
    id: c_int,
    name: String,
    slots: u32,
    serial: Option<String>,
}

fn open_wheel(sdk: Arc<Sdk>, id: &str) -> Result<Efw> {
    let n: c_int = id.parse().map_err(|_| Error::NotFound(format!("ZWO filter wheel {id}")))?;
    // After the wheel was unplugged and plugged in again the library's list is stale and EFWOpen answers "invalid id" until the devices have
    // been counted and asked for again (the EAF does the same): list first.
    let list = sdk.list()?;
    let (_, raw, slots) = list.iter().find(|w| w.0 == n).ok_or_else(|| Error::NotFound(format!("ZWO filter wheel {id}")))?.clone();
    if slots == 0 {
        return Err(Error::Camera("the ZWO filter wheel reports no slots".into()));
    }
    {
        let _g = sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (sdk.api.open)(n) }))?;
        if code != 0 { return Err(fail("open", code)); }
        let uni = guard(|| {
            let mut b = false;
            let c = unsafe { (sdk.api.direction)(n, &mut b) };
            Ok((c == 0).then_some(b))
        })?;
        match uni {
            Some(u) => log::info!("ZWO filter wheel {id}: {slots} slots, {} (left as found)", if u { "unidirectional" } else { "turns the shortest way" }),
            None => log::info!("ZWO filter wheel {id}: {slots} slots, direction not readable"),
        }
    }
    let serial = sdk.serial(n);
    log::info!("ZWO filter wheel {id}: serial {}", serial.as_deref().unwrap_or("not readable"));
    Ok(Efw { sdk, id: n, name: display_name(&raw), slots, serial })
}

impl Drop for Efw {
    fn drop(&mut self) {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard(|| Ok(unsafe { (self.sdk.api.close)(self.id) }));
    }
}

impl FilterWheel for Efw {
    fn name(&self) -> String { self.name.clone() }
    fn identity(&self) -> Option<String> { self.serial.as_ref().map(|s| format!("efw-{s}")) }
    fn slots(&self) -> u32 { self.slots }

    fn position(&mut self) -> Result<Option<u32>> {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let (code, pos) = guard(|| {
            let mut p: c_int = -1;
            let c = unsafe { (self.sdk.api.position)(self.id, &mut p) };
            Ok((c, p))
        })?;
        if code != 0 { return Err(fail("position", code)); }
        // -1: turning
        Ok(if pos < 0 { None } else { Some(pos as u32) })
    }

    fn move_to(&mut self, slot: u32) -> Result<()> {
        if slot >= self.slots {
            return Err(Error::Invalid(format!("slot {} does not exist on a {}-slot wheel", slot + 1, self.slots)));
        }
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (self.sdk.api.set_position)(self.id, slot as c_int) }))?;
        if code != 0 { return Err(fail("move", code)); }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state of the pretend library; its functions below are the table's entries. One test at a time uses it.
    #[derive(Default)]
    struct Fake {
        wheels: Vec<(c_int, &'static str, c_int)>,
        pos: c_int,
        /// where it goes and how many polls still read "turning"
        turning: Option<(c_int, u32)>,
        never_arrives: bool,
        removed: bool,
        opened: Vec<c_int>,
        closed: Vec<c_int>,
        /// serial number answered (`None`: the call fails "not supported")
        serial: Option<[u8; 8]>,
    }
    static FAKE: Mutex<Option<Fake>> = Mutex::new(None);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn with<T>(f: impl FnOnce(&mut Fake) -> T) -> T { f(FAKE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().unwrap()) }

    unsafe extern "C" fn f_num() -> c_int { with(|f| f.wheels.len() as c_int) }
    unsafe extern "C" fn f_id(i: c_int, id: *mut c_int) -> c_int {
        with(|f| match f.wheels.get(i as usize) { Some(w) => { *id = w.0; 0 } None => 1 })
    }
    unsafe extern "C" fn f_info(id: c_int, info: *mut EfwInfo) -> c_int {
        with(|f| match f.wheels.iter().find(|w| w.0 == id) {
            Some(w) => {
                (*info).id = id;
                (*info).slot_num = w.2;
                for (d, s) in (*info).name.iter_mut().zip(w.1.bytes().chain(std::iter::once(0))) { *d = s as c_char; }
                0
            }
            None => 2,
        })
    }
    unsafe extern "C" fn f_open(id: c_int) -> c_int {
        with(|f| if f.removed { 4 } else if f.wheels.iter().any(|w| w.0 == id) { f.opened.push(id); 0 } else { 2 })
    }
    unsafe extern "C" fn f_close(id: c_int) -> c_int { with(|f| { f.closed.push(id); 0 }) }
    unsafe extern "C" fn f_position(_id: c_int, p: *mut c_int) -> c_int {
        with(|f| {
            if f.removed { return 4; }
            if let Some((to, left)) = f.turning {
                if f.never_arrives || left > 0 {
                    f.turning = Some((to, left.saturating_sub(1)));
                    *p = -1;
                    return 0;
                }
                f.pos = to;
                f.turning = None;
            }
            *p = f.pos;
            0
        })
    }
    unsafe extern "C" fn f_set(_id: c_int, to: c_int) -> c_int {
        with(|f| {
            if f.turning.is_some() { return 5; }
            f.turning = Some((to, 2));
            0
        })
    }
    unsafe extern "C" fn f_serial(_id: c_int, sn: *mut [u8; 8]) -> c_int {
        with(|f| match f.serial { Some(s) => { *sn = s; 0 } None => 8 })
    }
    unsafe extern "C" fn f_dir(_id: c_int, b: *mut bool) -> c_int { *b = true; 0 }

    fn fake_sdk() -> Arc<Sdk> {
        let api = Api { num: f_num, get_id: f_id, open: f_open, close: f_close, info: f_info, position: f_position, set_position: f_set, direction: f_dir, serial: Some(f_serial) };
        Arc::new(Sdk { api, _lib: None, _udev: None, lock: Mutex::new(()) })
    }

    fn setup(f: Fake) -> (std::sync::MutexGuard<'static, ()>, Arc<Sdk>) {
        let g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        *FAKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        (g, fake_sdk())
    }

    #[test]
    fn it_lists_wheels_by_name_and_numbers_two_of_the_same_model() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "EFW", 7)], ..Default::default() });
        let i = infos(&s.list().unwrap());
        assert_eq!((i[0].driver.as_str(), i[0].id.as_str(), i[0].name.as_str()), ("efw", "0", "ZWO EFW"));
        with(|f| f.wheels.push((1, "ZWO EFW", 5)));
        let i = infos(&s.list().unwrap());
        assert_eq!((i[0].name.as_str(), i[1].name.as_str(), i[1].id.as_str()), ("ZWO EFW (1)", "ZWO EFW (2)", "1"));
        assert_eq!(display_name(""), "ZWO EFW");
    }

    #[test]
    fn it_opens_reports_the_slots_turns_and_arrives_and_closes_on_drop() {
        let (_g, s) = setup(Fake { wheels: vec![(3, "EFW", 7)], pos: 0, ..Default::default() });
        let mut w = open_wheel(s, "3").unwrap();
        assert_eq!((w.name().as_str(), w.slots()), ("ZWO EFW", 7));
        assert_eq!(w.position().unwrap(), Some(0));
        w.move_to(4).unwrap();
        assert_eq!(w.position().unwrap(), None);
        assert_eq!(w.position().unwrap(), None);
        assert_eq!(w.position().unwrap(), Some(4));
        assert!(w.move_to(7).is_err());
        assert!(w.move_to(1).is_ok());
        // a second move while it turns is refused by the library and said
        assert!(w.move_to(2).unwrap_err().to_string().contains("turning"));
        drop(w);
        with(|f| {
            assert_eq!(f.opened, vec![3]);
            assert_eq!(f.closed, vec![3]);
        });
    }

    #[test]
    fn the_identity_is_the_serial_as_hex_and_none_when_the_call_fails_or_reads_nothing() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "EFW", 5)], serial: Some([0x12, 0xab, 0, 0, 0, 0, 0x01, 0xff]), ..Default::default() });
        assert_eq!(open_wheel(s.clone(), "0").unwrap().identity().as_deref(), Some("efw-12ab0000000001ff"));
        with(|f| f.serial = None);
        assert_eq!(open_wheel(s.clone(), "0").unwrap().identity(), None, "the call fails: no identity, the engine falls back");
        with(|f| f.serial = Some([0; 8]));
        assert_eq!(open_wheel(s.clone(), "0").unwrap().identity(), None, "all zeros");
        with(|f| f.serial = Some([0xff; 8]));
        assert_eq!(open_wheel(s, "0").unwrap().identity(), None, "all ff");
        // a library without the symbol
        let mut api = fake_sdk().api;
        api.serial = None;
        let sdk = Arc::new(Sdk { api, _lib: None, _udev: None, lock: Mutex::new(()) });
        assert_eq!(sdk.serial(0), None);
    }

    #[test]
    fn a_wheel_that_never_arrives_reads_turning_for_ever_and_the_engine_calls_it_stuck() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "EFW", 5)], never_arrives: true, ..Default::default() });
        let mut w = open_wheel(s, "0").unwrap();
        w.move_to(1).unwrap();
        for _ in 0..50 {
            assert_eq!(w.position().unwrap(), None);
        }
    }

    #[test]
    fn open_errors_are_said_in_words_and_an_unknown_wheel_is_not_found() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "EFW", 5)], removed: true, ..Default::default() });
        assert!(matches!(open_wheel(s.clone(), "9"), Err(Error::NotFound(_))));
        assert!(matches!(open_wheel(s.clone(), "x"), Err(Error::NotFound(_))));
        let e = open_wheel(s.clone(), "0").err().unwrap().to_string();
        let hint = if cfg!(target_os = "linux") { "udev rule" } else { "plugged in" }; // the udev rule is Linux only
        assert!(e.contains(hint) && e.contains("code 4"), "{e}");
        with(|f| {
            f.removed = false;
            f.wheels[0].2 = 0;
        });
        assert!(open_wheel(s, "0").is_err());
    }

    #[test]
    fn a_wheel_that_drops_off_the_bus_is_an_error_and_a_panic_in_the_library_is_one_too() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "EFW", 5)], ..Default::default() });
        let mut w = open_wheel(s, "0").unwrap();
        with(|f| f.removed = true);
        assert!(w.position().unwrap_err().to_string().contains("unplugged"));
        with(|f| f.removed = false);
        assert_eq!(w.position().unwrap(), Some(0));
        // (a panic cannot cross the C ABI of the fake table, so the guard is tried on its own: every call into the library goes through it)
        let e = guard::<()>(|| panic!("EFW: not open")).unwrap_err().to_string();
        assert!(e.contains("ZWO EFW SDK: EFW: not open"), "{e}");
        assert_eq!(guard(|| Ok(3)).unwrap(), 3);
    }

    #[cfg(not(windows))] // pins the Unix library names, the Unix loader's words and the Linux install hint
    #[test]
    fn a_missing_library_lists_every_path_tried_with_the_install_hint() {
        let names = vec!["/nonexistent/libEFWFilter.so".to_string(), "libEFWFilter-not-here.so".to_string()];
        let e = Sdk::load_from(&names, None).err().unwrap();
        assert!(e.contains("not found") && e.contains(if cfg!(target_os = "linux") { "libasi" } else { "Reinstall SkyCtl" }) && e.contains("/nonexistent/libEFWFilter.so") && e.contains("libEFWFilter-not-here.so"), "{e}");
        // a file that exists and is not a library is "found but could not be loaded", with no install hint
        let f = std::env::temp_dir().join(format!("rf-efw-{}.so", std::process::id()));
        std::fs::write(&f, b"not a library").unwrap();
        let e = Sdk::load_from(&[f.to_string_lossy().into()], None).err().unwrap();
        let _ = std::fs::remove_file(&f);
        assert!(e.contains("could not be loaded") && !e.contains("was not found"), "{e}");
        let c = candidate_names(Some("/x/libEFWFilter.so".into()));
        assert_eq!(c[0], "/x/libEFWFilter.so");
        assert!(c.iter().any(|n| n == "libEFWFilter.so"));
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_override_leads_and_the_dll_is_looked_for_beside_the_app() {
        let d = std::env::temp_dir().join(format!("skyctl-dll-EFW_filter-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("EFW_filter.dll"), b"x").unwrap();
        let c = candidates_in(Some("over.dll".into()), &[d.clone()]);
        assert_eq!(c, vec!["over.dll".to_string(), d.join("EFW_filter.dll").to_string_lossy().into_owned(), "EFW_filter.dll".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(not(windows))] // the names of the Unix libraries; the Windows ones are pinned below
    #[test]
    fn the_search_order_is_override_then_bundled_then_system() {
        let d = std::env::temp_dir().join(format!("rf-efw-bundled-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("libEFWFilter.so"), b"x").unwrap();
        let c = candidates_in(Some("/x/over.so".into()), &[d.clone()]);
        assert_eq!(c[0], "/x/over.so");
        assert_eq!(c[1], d.join("libEFWFilter.so").to_string_lossy());
        assert_eq!(c[2], if cfg!(target_os = "macos") { "libEFWFilter.dylib" } else { "libEFWFilter.so" });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_driver_without_the_library_lists_nothing_and_refuses_to_open() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("SKYCTL_EFW_LIB", "/nonexistent/libEFWFilter.so");
        // (a machine that really has libEFWFilter installed loads it: only test where it does not)
        if sdk().is_err() {
            assert!(EfwDriver.enumerate().unwrap().is_empty());
            assert!(EfwDriver.open("0").is_err());
            assert!(sdk_error().unwrap().contains("/nonexistent/libEFWFilter.so"));
        }
        std::env::remove_var("SKYCTL_EFW_LIB");
    }
}
