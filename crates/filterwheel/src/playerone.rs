//! Player One filter wheel (the Phoenix Wheel) through Player One's `libPlayerOnePW`, opened with `dlopen` at run time and never linked
//! (ADR 0014, ADR 0043, issue #341). Written from `PlayerOnePW.h` (SDK 1.2.3, kept in `vendor/playerone/`); **never run on a real wheel**.
//!
//! * This is the wheel's own library: the camera SDK (`playerone-sdk-sys`, ADR 0006) has nothing to do with it.
//! * The library finds the wheel through `libudev` (its README says so), so `libudev.so.1` is loaded first and made global, as for the
//!   ZWO libraries. Player One's own udev rule opens the device to everyone; the package's rule gives `plugdev` the same.
//! * A wheel has a **handle** (`PWProperties.Handle`), unique among the connected wheels but NOT stable: after a re-plug it can be another
//!   number. The handle is this driver's id; the **serial number** (`PWProperties.SN`, documented as unique) is the identity the engine
//!   uses to find the wheel again (`engine/wheel.rs`, `find_wheel`; ADR 0044).
//! * `POAGetCurrentPosition` answers `PW_ERROR_IS_MOVING` while the wheel turns: that is `position() == None`. A wheel that never answers
//!   anything else is reported stuck by the engine after 15 s: nothing here times out.
//! * Positions run from 0 to `PositionCount - 1`, as in the trait. Opening the wheel does not move it, but the library's changelog says that
//!   the first time a wheel is seen after it is plugged in (the first `POAGetPWCount`) it checks itself and turns to the first position.
//! * The wheel keeps its own direction setting (`POAGetOneWay`); this driver leaves it as it finds it and logs it. The filter aliases, the
//!   focus offsets and the custom name that the wheel stores are not read or written (the names belong to SkyCtl's settings, ADR 0044).
//!   `POAResetPW` (for `PW_ERROR_FIRMWARE_ERROR`) is not called by itself, as it turns the wheel: the error says what to do.
//! * Every call is made one at a time (the SDK is not documented as thread-safe) and inside a panic guard.

use libloading::Library;
use skyctl_core::{Error, FilterWheel, FilterWheelDriver, FilterWheelInfo, Result};
use std::os::raw::{c_char, c_int};
use std::sync::{Arc, Mutex, OnceLock};

const DRIVER: &str = "playerone";
const INSTALL_HINT: &str = if cfg!(target_os = "linux") { "Player One's filter wheel library (libPlayerOnePW.so) was not found: the copy that ships with SkyCtl (/opt/skyctl/lib) is missing, so this build has none for this computer (a developer build, or an architecture Player One's SDK does not cover). Reinstall the package, or download Player One's filter wheel SDK (player-one-astronomy.com, Software, SDK), copy lib/x64 (or lib/arm64 on a Raspberry Pi) libPlayerOnePW.so.1.2.3 to /usr/local/lib as libPlayerOnePW.so and run sudo ldconfig, or set SKYCTL_PLAYERONE_WHEEL_LIB to the library's path, then restart the app" } else { "Player One's filter wheel library (libPlayerOnePW) was not found: SkyCtl ships it with the app, so this build has none for this computer (a developer build, or an architecture Player One's SDK does not cover). Reinstall SkyCtl, or set SKYCTL_PLAYERONE_WHEEL_LIB to the library's path, then restart SkyCtl." };

/// `PWProperties` (136 bytes): name, handle, number of positions, serial number, reserved.
#[repr(C)]
struct PwProperties {
    name: [c_char; 64],
    handle: c_int,
    position_count: c_int,
    sn: [c_char; 32],
    reserved: [c_char; 32],
}

impl PwProperties {
    fn zeroed() -> PwProperties { PwProperties { name: [0; 64], handle: 0, position_count: 0, sn: [0; 32], reserved: [0; 32] } }
}

/// `PWErrors` is a C enum (an `int`); 0 is `PW_OK`.
type FnCount = unsafe extern "C" fn() -> c_int;
type FnProps = unsafe extern "C" fn(c_int, *mut PwProperties) -> c_int;
type FnHandle = unsafe extern "C" fn(c_int) -> c_int;
type FnGetInt = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnSetInt = unsafe extern "C" fn(c_int, c_int) -> c_int;

/// The functions of the library that are used (the table the tests replace).
#[derive(Clone, Copy)]
struct Api {
    count: FnCount,
    props: FnProps,
    open: FnHandle,
    close: FnHandle,
    position: FnGetInt,
    goto: FnSetInt,
    one_way: FnGetInt,
}

struct Sdk {
    api: Api,
    _lib: Option<Library>,
    _udev: Option<Library>,
    /// One call at a time.
    lock: Mutex<()>,
}

/// `PWErrors` in words.
fn why(code: c_int) -> &'static str {
    match code {
        1 => "invalid index",
        2 => "invalid handle",
        3 => "invalid argument",
        4 => "the wheel is not open",
        5 => "the wheel was not found (unplugged?)",
        6 => "the wheel is turning",
        7 => "invalid pointer",
        8 if cfg!(windows) => "the operation failed (the wheel was unplugged, or it was asked too often)",
        8 => if cfg!(target_os = "linux") { "the operation failed (the wheel was unplugged, or it was asked too often; is the udev rule installed?)" } else { "the operation failed (the wheel was unplugged, or it was asked too often)" },
        9 => "firmware error: the filter and the hole may not be lined up; Player One's software can reset the wheel",
        _ => "unknown error",
    }
}

fn fail(what: &str, code: c_int) -> Error {
    Error::Camera(format!("Player One filter wheel {what}: {} (code {code})", why(code)))
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() { (*s).to_string() } else if let Some(s) = p.downcast_ref::<String>() { s.clone() } else { "unknown panic".into() }
}

/// A panic inside a call into the library becomes an error (the engine then takes its ordinary dropped-device path).
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| Err(Error::Camera(format!("Player One filter wheel SDK: {}", panic_text(p.as_ref())))))
}

/// The library file names to try: the override, the copy that ships with SkyCtl, then the system names.
fn candidate_names(over: Option<String>) -> Vec<String> {
    candidates_in(over, &skyctl_core::vendorlib::bundled_dirs())
}

fn candidates_in(over: Option<String>, dirs: &[std::path::PathBuf]) -> Vec<String> {
    // the SDK's own file is libPlayerOnePW.so.1.2.3 with links .so, .so.1 and .so.1.2: the system names cover them
    if cfg!(windows) {
        return skyctl_core::vendorlib::candidates(over, dirs, &["PlayerOnePW.dll"], &["PlayerOnePW.dll"]);
    }
    let system: &[&str] = if cfg!(target_os = "macos") { &["libPlayerOnePW.dylib", "libPlayerOnePW.1.dylib"] } else { &["libPlayerOnePW.so", "libPlayerOnePW.so.1"] };
    skyctl_core::vendorlib::candidates(over, dirs, &["libPlayerOnePW.so"], system)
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
        return skyctl_core::vendorlib::windows_load_error("Player One's filter wheel library", "PlayerOnePW.dll", "Player One's filter wheel SDK for Windows", "SKYCTL_PLAYERONE_WHEEL_LIB", None, tried, |p| std::path::Path::new(p).is_file());
    }
    let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
    if tried.iter().all(|(n, e)| is_not_found(n, e)) {
        format!("{INSTALL_HINT} (tried {all})")
    } else {
        format!(
            "Player One's filter wheel library (libPlayerOnePW) was found but could not be loaded: {all}. This usually means the file is for another architecture, \
             needs a library that is not installed (libstdc++, libudev), or is too old: if it is not the copy bundled with SkyCtl, remove it or unset SKYCTL_PLAYERONE_WHEEL_LIB"
        )
    }
}

impl Sdk {
    fn load() -> std::result::Result<Sdk, String> {
        // libPlayerOnePW uses libudev; make it available to the library whatever the library lists as needed
        let udev = ["libudev.so.1", "libudev.so"].iter().find_map(|n| {
            #[cfg(unix)]
            { unsafe { libloading::os::unix::Library::open(Some(*n), libloading::os::unix::RTLD_NOW | libloading::os::unix::RTLD_GLOBAL) }.ok().map(Library::from) }
            #[cfg(not(unix))]
            { let _ = n; None }
        });
        Self::load_from(&candidate_names(std::env::var("SKYCTL_PLAYERONE_WHEEL_LIB").ok()), udev)
    }

    fn load_from(names: &[String], udev: Option<Library>) -> std::result::Result<Sdk, String> {
        let mut tried: Vec<(String, String)> = Vec::new();
        for n in names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => {
                    log::info!("Player One filter wheel library loaded from {n}{}", skyctl_core::vendorlib::origin_note(n));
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
                // SAFETY: the signatures match PlayerOnePW.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| format!("{} is missing {}: {e}", if cfg!(windows) { "PlayerOnePW.dll" } else { "libPlayerOnePW" }, $n))?
            };
        }
        let api = Api {
            count: sym!("POAGetPWCount", FnCount),
            props: sym!("POAGetPWProperties", FnProps),
            open: sym!("POAOpenPW", FnHandle),
            close: sym!("POAClosePW", FnHandle),
            position: sym!("POAGetCurrentPosition", FnGetInt),
            goto: sym!("POAGotoPosition", FnSetInt),
            one_way: sym!("POAGetOneWay", FnGetInt),
        };
        Ok(Sdk { api, _lib: Some(lib), _udev: udev, lock: Mutex::new(()) })
    }

    /// Every wheel the library lists.
    fn list(&self) -> Result<Vec<Listed>> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        guard(|| {
            let n = unsafe { (self.api.count)() };
            let mut out = vec![];
            for i in 0..n.max(0) {
                let mut p = PwProperties::zeroed();
                if unsafe { (self.api.props)(i, &mut p) } != 0 { continue; }
                out.push(Listed { handle: p.handle, name: text_of(&p.name), slots: p.position_count.max(0) as u32, serial: text_of(&p.sn) });
            }
            Ok(out)
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Listed {
    handle: c_int,
    name: String,
    slots: u32,
    serial: String,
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

/// A C string in a fixed buffer (stops at the first NUL, or at the end when there is none), trimmed.
fn text_of(raw: &[c_char]) -> String {
    let bytes: Vec<u8> = raw.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

/// "Player One PhoenixWheel" (or "Player One PhoenixWheel [MyPW]" when the owner gave it a custom name) from the library's own name.
fn display_name(raw: &str) -> String {
    if raw.is_empty() { "Player One Phoenix Wheel".into() } else if raw.to_lowercase().starts_with("player one") { raw.into() } else { format!("Player One {raw}") }
}

/// The identity: the serial number, `None` when the library gives none (empty, or only zeros or `f`s).
fn identity_of(serial: &str) -> Option<String> {
    let s = serial.trim();
    if s.is_empty() || s.chars().all(|c| c == '0') || s.chars().all(|c| c == 'f' || c == 'F') { return None; }
    Some(format!("poa-{s}"))
}

fn infos(list: &[Listed]) -> Vec<FilterWheelInfo> {
    let many = list.len() > 1;
    list.iter()
        .enumerate()
        .map(|(i, w)| FilterWheelInfo {
            driver: DRIVER.into(),
            id: w.handle.to_string(),
            name: if many { format!("{} ({})", display_name(&w.name), i + 1) } else { display_name(&w.name) },
        })
        .collect()
}

pub struct PlayerOneWheelDriver;

impl FilterWheelDriver for PlayerOneWheelDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<FilterWheelInfo>> {
        match sdk() {
            Ok(s) => Ok(infos(&s.list()?)),
            Err(e) => {
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::info!("Player One filter wheel driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn FilterWheel>> {
        let s = sdk().map_err(Error::Camera)?;
        Ok(Box::new(open_wheel(s, id)?))
    }
}

pub struct PlayerOneWheel {
    sdk: Arc<Sdk>,
    handle: c_int,
    name: String,
    slots: u32,
    serial: String,
}

fn open_wheel(sdk: Arc<Sdk>, id: &str) -> Result<PlayerOneWheel> {
    let n: c_int = id.parse().map_err(|_| Error::NotFound(format!("Player One filter wheel {id}")))?;
    // list first: the library only knows a wheel's handle after the devices were counted (and a wheel that was plugged in again has a new one)
    let list = sdk.list()?;
    let w = list.iter().find(|w| w.handle == n).ok_or_else(|| Error::NotFound(format!("Player One filter wheel {id}")))?.clone();
    if w.slots == 0 {
        return Err(Error::Camera("the Player One filter wheel reports no positions".into()));
    }
    {
        let _g = sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (sdk.api.open)(n) }))?;
        if code != 0 { return Err(fail("open", code)); }
        let way = guard(|| {
            let mut b: c_int = 0;
            let c = unsafe { (sdk.api.one_way)(n, &mut b) };
            Ok((c == 0).then_some(b != 0))
        })?;
        match way {
            Some(u) => log::info!("Player One filter wheel {id}: {} positions, {} (left as found)", w.slots, if u { "unidirectional" } else { "turns the shortest way" }),
            None => log::info!("Player One filter wheel {id}: {} positions, direction not readable", w.slots),
        }
    }
    log::info!("Player One filter wheel {id}: serial {}", if identity_of(&w.serial).is_some() { w.serial.as_str() } else { "not readable" });
    Ok(PlayerOneWheel { sdk, handle: n, name: display_name(&w.name), slots: w.slots, serial: w.serial })
}

impl Drop for PlayerOneWheel {
    fn drop(&mut self) {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard(|| Ok(unsafe { (self.sdk.api.close)(self.handle) }));
    }
}

impl FilterWheel for PlayerOneWheel {
    fn name(&self) -> String { self.name.clone() }
    fn identity(&self) -> Option<String> { identity_of(&self.serial) }
    fn slots(&self) -> u32 { self.slots }

    fn position(&mut self) -> Result<Option<u32>> {
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let (code, pos) = guard(|| {
            let mut p: c_int = -1;
            let c = unsafe { (self.sdk.api.position)(self.handle, &mut p) };
            Ok((c, p))
        })?;
        match code {
            0 if pos >= 0 && (pos as u32) < self.slots => Ok(Some(pos as u32)),
            0 => Err(Error::Camera(format!("Player One filter wheel position: the library answered {pos} on a {}-position wheel", self.slots))),
            // PW_ERROR_IS_MOVING
            6 => Ok(None),
            c => Err(fail("position", c)),
        }
    }

    fn move_to(&mut self, slot: u32) -> Result<()> {
        if slot >= self.slots {
            return Err(Error::Invalid(format!("slot {} does not exist on a {}-slot wheel", slot + 1, self.slots)));
        }
        let _g = self.sdk.lock.lock().unwrap_or_else(|e| e.into_inner());
        let code = guard(|| Ok(unsafe { (self.sdk.api.goto)(self.handle, slot as c_int) }))?;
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
        /// (handle, name, positions, serial)
        wheels: Vec<(c_int, &'static str, c_int, &'static str)>,
        pos: c_int,
        /// where it goes and how many polls still read "turning"
        turning: Option<(c_int, u32)>,
        never_arrives: bool,
        removed: bool,
        firmware_error: bool,
        opened: Vec<c_int>,
        closed: Vec<c_int>,
        goto_calls: Vec<c_int>,
    }
    static FAKE: Mutex<Option<Fake>> = Mutex::new(None);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn with<T>(f: impl FnOnce(&mut Fake) -> T) -> T { f(FAKE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().unwrap()) }

    fn put(dst: &mut [c_char], s: &str) {
        for (d, b) in dst.iter_mut().zip(s.bytes().chain(std::iter::once(0))) { *d = b as c_char; }
    }

    unsafe extern "C" fn f_count() -> c_int { with(|f| f.wheels.len() as c_int) }
    unsafe extern "C" fn f_props(i: c_int, p: *mut PwProperties) -> c_int {
        with(|f| match f.wheels.get(i as usize) {
            Some(w) if i >= 0 => {
                (*p).handle = w.0;
                (*p).position_count = w.2;
                put(&mut (*p).name, w.1);
                put(&mut (*p).sn, w.3);
                0
            }
            _ => 1,
        })
    }
    unsafe extern "C" fn f_open(h: c_int) -> c_int {
        with(|f| if f.removed { 5 } else if f.wheels.iter().any(|w| w.0 == h) { f.opened.push(h); 0 } else { 2 })
    }
    unsafe extern "C" fn f_close(h: c_int) -> c_int { with(|f| { f.closed.push(h); 0 }) }
    unsafe extern "C" fn f_position(_h: c_int, p: *mut c_int) -> c_int {
        with(|f| {
            if f.removed { return 8; }
            if f.firmware_error { return 9; }
            if let Some((to, left)) = f.turning {
                if f.never_arrives || left > 0 {
                    f.turning = Some((to, left.saturating_sub(1)));
                    return 6;
                }
                f.pos = to;
                f.turning = None;
            }
            *p = f.pos;
            0
        })
    }
    unsafe extern "C" fn f_goto(_h: c_int, to: c_int) -> c_int {
        with(|f| {
            f.goto_calls.push(to);
            if f.turning.is_some() { return 6; }
            f.turning = Some((to, 2));
            0
        })
    }
    unsafe extern "C" fn f_one_way(_h: c_int, b: *mut c_int) -> c_int { *b = 1; 0 }

    fn fake_sdk() -> Arc<Sdk> {
        let api = Api { count: f_count, props: f_props, open: f_open, close: f_close, position: f_position, goto: f_goto, one_way: f_one_way };
        Arc::new(Sdk { api, _lib: None, _udev: None, lock: Mutex::new(()) })
    }

    fn setup(f: Fake) -> (std::sync::MutexGuard<'static, ()>, Arc<Sdk>) {
        let g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        *FAKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        (g, fake_sdk())
    }

    #[test]
    fn the_properties_struct_has_the_size_and_offsets_of_the_header() {
        // char Name[64]; int Handle; int PositionCount; char SN[32]; char Reserved[32];
        assert_eq!(std::mem::size_of::<PwProperties>(), 136);
        let p = PwProperties::zeroed();
        let base = &p as *const _ as usize;
        assert_eq!(&p.handle as *const _ as usize - base, 64);
        assert_eq!(&p.position_count as *const _ as usize - base, 68);
        assert_eq!(&p.sn as *const _ as usize - base, 72);
        assert_eq!(&p.reserved as *const _ as usize - base, 104);
    }

    #[test]
    fn it_lists_wheels_by_name_and_numbers_two_of_the_same_model() {
        let (_g, s) = setup(Fake { wheels: vec![(1, "PhoenixWheel", 7, "SN-A")], ..Default::default() });
        let i = infos(&s.list().unwrap());
        assert_eq!((i[0].driver.as_str(), i[0].id.as_str(), i[0].name.as_str()), ("playerone", "1", "Player One PhoenixWheel"));
        with(|f| f.wheels.push((2, "PhoenixWheel [Mine]", 5, "SN-B")));
        let i = infos(&s.list().unwrap());
        assert_eq!((i[0].name.as_str(), i[1].name.as_str(), i[1].id.as_str()), ("Player One PhoenixWheel (1)", "Player One PhoenixWheel [Mine] (2)", "2"));
        assert_eq!(display_name(""), "Player One Phoenix Wheel");
        assert_eq!(display_name("Player One PW"), "Player One PW");
    }

    #[test]
    fn it_opens_reports_the_slots_turns_and_arrives_and_closes_on_drop() {
        let (_g, s) = setup(Fake { wheels: vec![(3, "PhoenixWheel", 7, "SN-A")], pos: 0, ..Default::default() });
        let mut w = open_wheel(s, "3").unwrap();
        assert_eq!((w.name().as_str(), w.slots()), ("Player One PhoenixWheel", 7));
        assert_eq!(w.position().unwrap(), Some(0));
        w.move_to(4).unwrap();
        assert_eq!(w.position().unwrap(), None);
        assert_eq!(w.position().unwrap(), None);
        assert_eq!(w.position().unwrap(), Some(4));
        // the last slot is slot 7 on the screen, 6 here; 7 does not exist and the library is never asked
        assert!(w.move_to(7).is_err());
        assert_eq!(with(|f| f.goto_calls.clone()), vec![4]);
        assert!(w.move_to(6).is_ok());
        // a second move while it turns is refused by the library and said
        assert!(w.move_to(2).unwrap_err().to_string().contains("turning"));
        drop(w);
        with(|f| {
            assert_eq!(f.opened, vec![3]);
            assert_eq!(f.closed, vec![3]);
        });
    }

    #[test]
    fn the_identity_is_the_serial_and_none_when_it_reads_nothing() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "PhoenixWheel", 5, "A1B2C3D4")], ..Default::default() });
        assert_eq!(open_wheel(s.clone(), "0").unwrap().identity().as_deref(), Some("poa-A1B2C3D4"));
        with(|f| f.wheels[0].3 = "");
        assert_eq!(open_wheel(s.clone(), "0").unwrap().identity(), None, "empty: no identity, the engine falls back");
        with(|f| f.wheels[0].3 = "0000000000000000");
        assert_eq!(open_wheel(s.clone(), "0").unwrap().identity(), None, "all zeros");
        with(|f| f.wheels[0].3 = "FFFFFFFF");
        assert_eq!(open_wheel(s, "0").unwrap().identity(), None, "all f");
    }

    #[test]
    fn after_a_replug_the_handle_changes_and_the_serial_stays_so_the_wheel_is_found_by_it() {
        let (_g, s) = setup(Fake { wheels: vec![(1, "PhoenixWheel", 5, "SN-A")], ..Default::default() });
        let before = open_wheel(s.clone(), "1").unwrap().identity();
        // unplugged and plugged in again: another handle, same serial; the old handle is "not found" for the driver
        with(|f| f.wheels = vec![(4, "PhoenixWheel", 5, "SN-A")]);
        assert!(matches!(open_wheel(s.clone(), "1"), Err(Error::NotFound(_))));
        let ids: Vec<String> = infos(&s.list().unwrap()).into_iter().map(|i| i.id).collect();
        assert_eq!(ids, vec!["4"]);
        let after = open_wheel(s.clone(), &ids[0]).unwrap();
        assert_eq!(after.identity(), before);
        // a second wheel does not take over the identity
        with(|f| f.wheels.push((5, "PhoenixWheel", 5, "SN-B")));
        assert_ne!(open_wheel(s, "5").unwrap().identity(), before);
    }

    #[test]
    fn a_wheel_that_never_arrives_reads_turning_for_ever_and_the_engine_calls_it_stuck() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "PhoenixWheel", 5, "S")], never_arrives: true, ..Default::default() });
        let mut w = open_wheel(s, "0").unwrap();
        w.move_to(1).unwrap();
        for _ in 0..50 {
            assert_eq!(w.position().unwrap(), None);
        }
    }

    #[test]
    fn open_errors_are_said_in_words_and_an_unknown_wheel_is_not_found() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "PhoenixWheel", 5, "S")], removed: true, ..Default::default() });
        assert!(matches!(open_wheel(s.clone(), "9"), Err(Error::NotFound(_))));
        assert!(matches!(open_wheel(s.clone(), "x"), Err(Error::NotFound(_))));
        let e = open_wheel(s.clone(), "0").err().unwrap().to_string();
        assert!(e.contains("not found") && e.contains("code 5"), "{e}");
        with(|f| {
            f.removed = false;
            f.wheels[0].2 = 0;
        });
        assert!(open_wheel(s, "0").is_err(), "no positions");
    }

    #[test]
    fn a_wheel_that_drops_off_the_bus_or_fails_is_an_error_and_a_panic_in_the_library_is_one_too() {
        let (_g, s) = setup(Fake { wheels: vec![(0, "PhoenixWheel", 5, "S")], ..Default::default() });
        let mut w = open_wheel(s, "0").unwrap();
        with(|f| f.removed = true);
        assert!(w.position().unwrap_err().to_string().contains("unplugged"));
        with(|f| { f.removed = false; f.firmware_error = true; });
        assert!(w.position().unwrap_err().to_string().contains("firmware error"));
        with(|f| f.firmware_error = false);
        assert_eq!(w.position().unwrap(), Some(0));
        // a position outside the wheel is an error, not a slot
        with(|f| f.pos = 9);
        assert!(w.position().unwrap_err().to_string().contains("answered 9"));
        // (a panic cannot cross the C ABI of the fake table, so the guard is tried on its own: every call into the library goes through it)
        let e = guard::<()>(|| panic!("PW: not open")).unwrap_err().to_string();
        assert!(e.contains("Player One filter wheel SDK: PW: not open"), "{e}");
        assert_eq!(guard(|| Ok(3)).unwrap(), 3);
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_override_leads_and_the_dll_follows() {
        assert_eq!(candidates_in(Some("over.dll".into()), &[]), vec!["over.dll".to_string(), "PlayerOnePW.dll".to_string()]);
    }

    #[cfg(not(windows))] // the names of the Unix libraries; the Windows one is pinned below
    #[test]
    fn a_missing_library_lists_every_path_tried_with_the_install_hint() {
        let names = vec!["/nonexistent/libPlayerOnePW.so".to_string(), "libPlayerOnePW-not-here.so".to_string()];
        let e = Sdk::load_from(&names, None).err().unwrap();
        assert!(e.contains("not found") && e.contains("SKYCTL_PLAYERONE_WHEEL_LIB") && e.contains("/nonexistent/libPlayerOnePW.so") && e.contains("libPlayerOnePW-not-here.so"), "{e}");
        // a file that exists and is not a library is "found but could not be loaded", with no install hint
        let f = std::env::temp_dir().join(format!("rf-pw-{}.so", std::process::id()));
        std::fs::write(&f, b"not a library").unwrap();
        let e = Sdk::load_from(&[f.to_string_lossy().into()], None).err().unwrap();
        let _ = std::fs::remove_file(&f);
        assert!(e.contains("could not be loaded") && !e.contains("was not found"), "{e}");
        let c = candidate_names(Some("/x/libPlayerOnePW.so".into()));
        assert_eq!(c[0], "/x/libPlayerOnePW.so");
        let system: [&str; 2] = if cfg!(target_os = "macos") { ["libPlayerOnePW.dylib", "libPlayerOnePW.1.dylib"] } else { ["libPlayerOnePW.so", "libPlayerOnePW.so.1"] };
        assert!(system.iter().all(|s| c.iter().any(|n| n == s)), "{c:?}");
    }

    #[cfg(not(windows))] // the names of the Unix libraries; the Windows one is pinned below
    #[test]
    fn the_search_order_is_override_then_bundled_then_system() {
        let d = std::env::temp_dir().join(format!("rf-pw-bundled-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("libPlayerOnePW.so"), b"x").unwrap();
        let c = candidates_in(Some("/x/over.so".into()), &[d.clone()]);
        assert_eq!(c[0], "/x/over.so");
        assert_eq!(c[1], d.join("libPlayerOnePW.so").to_string_lossy());
        assert_eq!(c[2], if cfg!(target_os = "macos") { "libPlayerOnePW.dylib" } else { "libPlayerOnePW.so" });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_driver_without_the_library_lists_nothing_and_refuses_to_open() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("SKYCTL_PLAYERONE_WHEEL_LIB", "/nonexistent/libPlayerOnePW.so");
        // (a machine that really has libPlayerOnePW installed loads it: only test where it does not)
        if sdk().is_err() {
            assert!(PlayerOneWheelDriver.enumerate().unwrap().is_empty());
            assert!(PlayerOneWheelDriver.open("0").is_err());
            assert!(sdk_error().unwrap().contains("/nonexistent/libPlayerOnePW.so"));
        }
        std::env::remove_var("SKYCTL_PLAYERONE_WHEEL_LIB");
    }
}
