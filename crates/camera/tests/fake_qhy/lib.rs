//! A fake `libqhyccd`: a cdylib with the exported C functions SkyCtl's QHY driver calls, built by `tests/qhy_fake_library.rs` and loaded through the
//! driver's real loader. It lists two cameras, enforces the call order the real library needs (the stream mode is set BEFORE `InitQHYCCD`, which forgets every
//! parameter; no parameter, geometry or frame call before it), can pretend its cooler runs after InitQHYCCD (a knob), hands frames out only after a few "not ready" answers, and errors where the real one would.
//! Test knobs and the log of every call are exported as `fakeqhy_*`.
#![allow(clippy::missing_safety_doc)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const OK: u32 = 0;
const ERR: u32 = 0xFFFF_FFFF;

// CONTROL_ID (qhyccdstruct.h)
const GAIN: c_int = 6;
const OFFSET: c_int = 7;
const EXPOSURE: c_int = 8;
const SPEED: c_int = 9;
const TRANSFERBIT: c_int = 10;
const USBTRAFFIC: c_int = 12;
const CURTEMP: c_int = 14;
const CURPWM: c_int = 15;
const MANULPWM: c_int = 16;
const COOLER: c_int = 18;
const CAM_COLOR: c_int = 20;
const BIN1: c_int = 21;
const BIN2: c_int = 22;
const BIN3: c_int = 23;
const BIN4: c_int = 24;
const CAM_8BITS: c_int = 34;
const CAM_16BITS: c_int = 35;
const ACTUAL_BITS: c_int = 55;
const ALIGNMENT: c_int = 56;
const HEATING: c_int = 94;
const CFWPORT: c_int = 17;
const CFWSLOTS: c_int = 44;

struct Cam {
    id: &'static str,
    model: &'static str,
    /// BAYER_ID, 0 = mono.
    color: u32,
    cooled: bool,
    w: u32,
    h: u32,
    /// The read modes: name and the frame size each gives (empty: the camera lists none). A mode takes effect at InitQHYCCD.
    modes: Vec<(&'static str, u32, u32)>,
    /// The camera has a CFW port, and a wheel with this many slots is plugged into it (0: none).
    cfw_port: bool,
    cfw_slots: u32,
    cfw_pos: u32,
    cfw_target: Option<(u32, Instant)>,
    read: usize,
    pending_read: usize,
    base: (u32, u32),
    actual_bits: u32,
    open: bool,
    pending_mode: u8,
    mode: Option<u8>,
    inited: bool,
    bin: u32,
    roi: (u32, u32, u32, u32),
    bits: u32,
    params: HashMap<c_int, f64>,
    live: bool,
    exposing: Option<(Instant, f64)>,
    polls: u32,
    frames: u64,
}

struct State {
    resource: bool,
    cams: Vec<Cam>,
    log: Vec<String>,
    needs_firmware: bool,
    /// The upload "works" but no camera ever comes up.
    never: bool,
    firmware_done: bool,
    not_ready_polls: u32,
    unplugged: bool,
    align_high: bool,
    force_pwm: f64,
    /// The camera has no anti-dew heater control.
    no_heater: bool,
    /// The camera lists no read modes at all.
    no_read_modes: bool,
    /// InitQHYCCD fails when this read mode is pending (-1: never).
    bad_read_mode: i32,
    /// A write of the cooler target fails.
    fail_cooler: bool,
    /// IsQHYCCDCFWPlugged says no this many times first.
    cfw_plug_after: u32,
    /// A turn takes this long, and a wheel that never arrives (a stuck one) when negative.
    cfw_turn_ms: f64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn mk(id: &'static str, model: &'static str, color: u32, cooled: bool, w: u32, h: u32, bits: u32) -> Cam {
    Cam {
        id, model, color, cooled, w, h, modes: vec![], cfw_port: false, cfw_slots: 0, cfw_pos: 0, cfw_target: None, read: 0, pending_read: 0, base: (w, h), actual_bits: bits, open: false, pending_mode: 0, mode: None, inited: false, bin: 1, roi: (0, 0, w, h), bits: 8, params: HashMap::new(),
        live: false, exposing: None, polls: 0, frames: 0,
    }
}

fn fresh() -> State {
    let mut cams = vec![
        // an uncooled colour planetary camera (12 bit, one read mode) and a cooled mono one (16 bit, three read modes, the third with a smaller frame)
        mk("QHY5III585C-1111111111111111", "QHY5III585C", 4, false, 640, 480, 12),
        mk("QHY268M-2222222222222222", "QHY268M", 0, true, 800, 600, 16),
    ];
    cams[1].cfw_port = true;
    cams[0].modes = vec![("STANDARD MODE", 640, 480)];
    cams[1].modes = vec![("PHOTOGRAPHIC DSO MODE", 800, 600), ("HIGH GAIN MODE", 800, 600), ("EXTENDED FULL WELL", 400, 300)];
    State {
        resource: false,
        cams,
        log: vec![],
        needs_firmware: false,
        never: false,
        firmware_done: false,
        not_ready_polls: 3,
        unplugged: false,
        align_high: false,
        force_pwm: 0.0,
        no_heater: false,
        no_read_modes: false,
        bad_read_mode: -1,
        fail_cooler: false,
        cfw_plug_after: 0,
        cfw_turn_ms: 300.0,
    }
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(fresh))
}

fn cam(s: &mut State, h: *mut c_void) -> Option<&mut Cam> {
    let i = (h as usize).checked_sub(1)?;
    s.cams.get_mut(i).filter(|c| c.open)
}

fn say(s: &mut State, line: String) { s.log.push(line); }

fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

unsafe fn put(dst: *mut c_char, s: &str) {
    for (i, b) in s.bytes().enumerate() { *dst.add(i) = b as c_char; }
    *dst.add(s.len()) = 0;
}

/// The cooler target the SDK holds after an `InitQHYCCD` (bits of an f64; 15.0 until a test sets it).
static STORED_TARGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x402E000000000000);

/// The defaults `InitQHYCCD` puts back.
fn defaults(c: &mut Cam) {
    c.params.clear();
    c.params.insert(EXPOSURE, 20_000.0);
    c.params.insert(GAIN, 10.0);
    c.params.insert(OFFSET, 5.0);
    c.params.insert(USBTRAFFIC, 30.0);
    c.params.insert(SPEED, 1.0);
    c.params.insert(CURTEMP, 21.5);
    c.params.insert(CURPWM, 0.0);
    c.params.insert(COOLER, f64::from_bits(STORED_TARGET.load(std::sync::atomic::Ordering::Relaxed)));
    c.bin = 1;
    c.roi = (0, 0, c.w, c.h);
    c.bits = 8;
    c.live = false;
    c.exposing = None;
}

// ------------------------------------------------------------------ test knobs

#[no_mangle]
pub extern "C" fn fakeqhy_reset() {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut n = fresh();
    // the library was started once per process and stays started
    if let Some(old) = g.as_ref() { n.resource = old.resource; }
    *g = Some(n);
}

#[no_mangle]
pub unsafe extern "C" fn fakeqhy_set(name: *const c_char, v: f64) {
    let n = text(name);
    with(|s| match n.as_str() {
        "needs_firmware" => { s.needs_firmware = v != 0.0; s.never = v == 2.0; s.firmware_done = false; }
        "not_ready_polls" => s.not_ready_polls = v as u32,
        "unplugged" => s.unplugged = v != 0.0,
        "align_high" => s.align_high = v != 0.0,
        // a camera whose cooler the SDK starts by itself at InitQHYCCD (assumed behaviour of the library default)
        "force_pwm" => s.force_pwm = v,
        "no_heater" => s.no_heater = v != 0.0,
        "no_read_modes" => s.no_read_modes = v != 0.0,
        "bad_read_mode" => s.bad_read_mode = v as i32,
        "fail_cooler" => s.fail_cooler = v != 0.0,
        // the target the SDK holds for the 268M's cooler before anybody touched it (a real miniCam8M held -100, outside its range)
        "stored_target" => STORED_TARGET.store(v.to_bits(), std::sync::atomic::Ordering::Relaxed),
        // a wheel with this many slots in the 268M's CFW port (0: none, 99: the SDK answers nonsense)
        "cfw" => { s.cams[1].cfw_slots = v as u32; s.cams[1].cfw_pos = 0; s.cams[1].cfw_target = None; }
        "cfw_plug_after" => s.cfw_plug_after = v as u32,
        "cfw_turn_ms" => s.cfw_turn_ms = v,
        _ => {}
    });
}

/// Copies the log (one call per line) into `buf` and clears it; returns the length.
#[no_mangle]
pub unsafe extern "C" fn fakeqhy_log(buf: *mut c_char, cap: usize) -> usize {
    with(|s| {
        let t = s.log.join("\n");
        s.log.clear();
        let n = t.len().min(cap.saturating_sub(1));
        for (i, b) in t.bytes().take(n).enumerate() { *buf.add(i) = b as c_char; }
        *buf.add(n) = 0;
        n
    })
}

#[no_mangle]
pub extern "C" fn fakeqhy_open_count() -> c_int { with(|s| s.cams.iter().filter(|c| c.open).count() as c_int) }

#[no_mangle]
pub extern "C" fn fakeqhy_cooler_pwm(index: c_int) -> f64 { with(|s| s.cams.get(index as usize).map_or(-1.0, |c| c.params.get(&CURPWM).copied().unwrap_or(0.0))) }

// ------------------------------------------------------------------ the SDK

#[no_mangle]
pub extern "C" fn GetQHYCCDSDKVersion(y: *mut u32, m: *mut u32, d: *mut u32, sub: *mut u32) -> u32 {
    unsafe { *y = 26; *m = 7; *d = 28; *sub = 99; }
    OK
}

#[no_mangle]
pub extern "C" fn EnableQHYCCDMessage(_on: bool) {}

#[no_mangle]
pub extern "C" fn InitQHYCCDResource() -> u32 {
    with(|s| {
        let line = "InitQHYCCDResource".to_string();
        say(s, line);
        s.resource = true;
    });
    OK
}

#[no_mangle]
pub extern "C" fn ScanQHYCCD() -> u32 {
    with(|s| {
        say(s, "ScanQHYCCD".into());
        if !s.resource { return ERR; }
        if s.unplugged || (s.needs_firmware && !s.firmware_done) { return 0; }
        s.cams.len() as u32
    })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDId(i: u32, id: *mut c_char) -> u32 {
    with(|s| match s.cams.get(i as usize) { Some(c) => { put(id, c.id); OK } None => ERR })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDModel(id: *mut c_char, model: *mut c_char) -> u32 {
    let want = text(id);
    with(|s| match s.cams.iter().find(|c| c.id == want) { Some(c) => { put(model, c.model); OK } None => ERR })
}

#[no_mangle]
pub unsafe extern "C" fn OSXInitQHYCCDFirmware(path: *mut c_char) -> u32 {
    let p = text(path);
    with(|s| {
        say(s, format!("OSXInitQHYCCDFirmware {p}"));
        s.firmware_done = !s.never;
    });
    OK
}

#[no_mangle]
pub unsafe extern "C" fn OpenQHYCCD(id: *mut c_char) -> *mut c_void {
    let want = text(id);
    with(|s| {
        say(s, format!("OpenQHYCCD {want}"));
        match s.cams.iter().position(|c| c.id == want) {
            Some(i) if !s.cams[i].open && !s.unplugged => { s.cams[i].open = true; s.cams[i].inited = false; s.cams[i].mode = None; (i + 1) as *mut c_void }
            _ => std::ptr::null_mut(),
        }
    })
}

#[no_mangle]
pub extern "C" fn CloseQHYCCD(h: *mut c_void) -> u32 {
    with(|s| {
        say(s, "CloseQHYCCD".into());
        match cam(s, h) { Some(c) => { c.open = false; c.live = false; OK } None => ERR }
    })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDStreamMode(h: *mut c_void, mode: u8) -> u32 {
    with(|s| {
        say(s, format!("SetQHYCCDStreamMode {mode}"));
        match cam(s, h) { Some(c) => { c.pending_mode = mode; OK } None => ERR }
    })
}

#[no_mangle]
pub extern "C" fn InitQHYCCD(h: *mut c_void) -> u32 {
    with(|s| {
        let force = s.force_pwm;
        let bad = s.bad_read_mode;
        let line;
        let r = match cam(s, h) {
            None => { line = "InitQHYCCD (no handle)".to_string(); ERR }
            Some(c) if bad >= 0 && c.pending_read as i32 == bad => { line = format!("InitQHYCCD failed in read mode {}", c.pending_read); ERR }
            Some(c) => {
                c.read = c.pending_read;
                if let Some((_, w, ht)) = c.modes.get(c.read) { c.w = *w; c.h = *ht; } else { c.w = c.base.0; c.h = c.base.1; }
                c.mode = Some(c.pending_mode);
                c.inited = true;
                defaults(c);
                let mut note = String::new();
                if c.cooled {
                    if force > 0.0 {
                        c.params.insert(CURPWM, force);
                        note = " cooler->FORCED".into();
                    }
                }
                line = format!("InitQHYCCD mode={}{note}", c.pending_mode);
                OK
            }
        };
        say(s, line);
        r
    })
}

fn available(c: &Cam, ctl: c_int, no_heater: bool) -> u32 {
    match ctl {
        HEATING => if c.cooled && !no_heater { OK } else { ERR },
        MANULPWM => if c.cooled { OK } else { ERR },
        GAIN | OFFSET | EXPOSURE | USBTRAFFIC | SPEED | TRANSFERBIT | CURTEMP | BIN1 | BIN2 | CAM_8BITS | CAM_16BITS | ACTUAL_BITS | ALIGNMENT => OK,
        BIN3 | BIN4 => ERR,
        COOLER | CURPWM => if c.cooled { OK } else { ERR },
        CFWPORT => if c.cfw_port { OK } else { ERR },
        CAM_COLOR => if c.color != 0 { c.color } else { ERR },
        _ => ERR,
    }
}

#[no_mangle]
pub extern "C" fn IsQHYCCDControlAvailable(h: *mut c_void, ctl: c_int) -> u32 {
    with(|s| { let nh = s.no_heater; match cam(s, h) { Some(c) => available(c, ctl, nh), None => ERR } })
}

#[no_mangle]
pub extern "C" fn GetQHYCCDParamMinMaxStep(h: *mut c_void, ctl: c_int, min: *mut f64, max: *mut f64, step: *mut f64) -> u32 {
    with(|s| {
        let Some(c) = cam(s, h) else { return ERR };
        if !c.inited { return ERR; }
        let (a, b, st) = match ctl {
            EXPOSURE => (30.0, 3_600_000_000.0, 1.0),
            GAIN => (0.0, if c.read == 1 { 50.0 } else { 100.0 }, 1.0),
            OFFSET => (0.0, 255.0, 1.0),
            USBTRAFFIC => (0.0, 60.0, 1.0),
            SPEED => (0.0, 2.0, 1.0),
            COOLER => (-45.0, 25.0, 1.0),
            HEATING => (0.0, 1.0, 1.0),
            _ => return ERR,
        };
        unsafe { *min = a; *max = b; *step = st; }
        OK
    })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDParam(h: *mut c_void, ctl: c_int, v: f64) -> u32 {
    with(|s| {
        let line = format!("SetQHYCCDParam {ctl} {v}");
        say(s, line);
        let fail_cooler = s.fail_cooler;
        let Some(c) = cam(s, h) else { return ERR };
        // the real library refuses parameters before InitQHYCCD
        if !c.inited { return ERR; }
        if ctl == COOLER && fail_cooler { return ERR; }
        c.params.insert(ctl, v);
        // the regulation loop: a target starts the cooler (about 40 % power), the manual power is what it says
        if ctl == COOLER { c.params.insert(CURPWM, 102.0); }
        if ctl == MANULPWM { c.params.insert(CURPWM, v); }
        OK
    })
}

#[no_mangle]
pub extern "C" fn GetQHYCCDParam(h: *mut c_void, ctl: c_int) -> f64 {
    with(|s| {
        let Some(c) = cam(s, h) else { return ERR as f64 };
        match ctl {
            ACTUAL_BITS => c.actual_bits as f64,
            ALIGNMENT => if s.align_high { 1.0 } else { 0.0 },
            CFWSLOTS => if c.cfw_slots > 0 { c.cfw_slots as f64 } else { ERR as f64 },
            _ => c.params.get(&ctl).copied().unwrap_or(ERR as f64),
        }
    })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDDebayerOnOff(h: *mut c_void, on: bool) -> u32 {
    with(|s| {
        say(s, format!("SetQHYCCDDebayerOnOff {on}"));
        match cam(s, h) { Some(c) if c.inited => OK, _ => ERR }
    })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDBitsMode(h: *mut c_void, bits: u32) -> u32 {
    with(|s| {
        say(s, format!("SetQHYCCDBitsMode {bits}"));
        match cam(s, h) { Some(c) if c.inited && (bits == 8 || bits == 16) => { c.bits = bits; OK } _ => ERR }
    })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDBinMode(h: *mut c_void, bx: u32, by: u32) -> u32 {
    with(|s| {
        say(s, format!("SetQHYCCDBinMode {bx} {by}"));
        match cam(s, h) {
            Some(c) if c.inited && bx == by && (bx == 1 || bx == 2) => { c.bin = bx; c.roi = (0, 0, c.w / bx, c.h / bx); OK }
            _ => ERR,
        }
    })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDResolution(h: *mut c_void, x: u32, y: u32, w: u32, ht: u32) -> u32 {
    with(|s| {
        say(s, format!("SetQHYCCDResolution {x} {y} {w} {ht}"));
        let Some(c) = cam(s, h) else { return ERR };
        let (bw, bh) = (c.w / c.bin, c.h / c.bin);
        // the real one wants a window inside the binned sensor; the steps are the app's assumption, so they are enforced here too
        if !c.inited || w == 0 || ht == 0 || x + w > bw || y + ht > bh || x % 2 != 0 || y % 2 != 0 || w % 4 != 0 || ht % 2 != 0 { return ERR; }
        c.roi = (x, y, w, ht);
        OK
    })
}

#[no_mangle]
pub extern "C" fn GetQHYCCDMemLength(h: *mut c_void) -> u32 {
    with(|s| match cam(s, h) { Some(c) if c.inited => c.roi.2 * c.roi.3 * (c.bits / 8), _ => ERR })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDChipInfo(h: *mut c_void, cw: *mut f64, ch: *mut f64, iw: *mut u32, ih: *mut u32, pw: *mut f64, ph: *mut f64, bpp: *mut u32) -> u32 {
    with(|s| match cam(s, h) {
        Some(c) if c.inited => {
            *cw = c.w as f64 * 0.0029;
            *ch = c.h as f64 * 0.0029;
            // the chip with its overscan is bigger than the effective area
            *iw = c.w + 8;
            *ih = c.h + 4;
            *pw = 2.9;
            *ph = 2.9;
            *bpp = c.actual_bits;
            OK
        }
        _ => ERR,
    })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDEffectiveArea(h: *mut c_void, x: *mut u32, y: *mut u32, w: *mut u32, ht: *mut u32) -> u32 {
    with(|s| match cam(s, h) {
        Some(c) if c.inited => { *x = 0; *y = 0; *w = c.w; *ht = c.h; OK }
        _ => ERR,
    })
}

#[no_mangle]
pub extern "C" fn BeginQHYCCDLive(h: *mut c_void) -> u32 {
    with(|s| {
        say(s, "BeginQHYCCDLive".into());
        match cam(s, h) {
            // live needs stream mode 1 at the last InitQHYCCD
            Some(c) if c.inited && c.mode == Some(1) => { c.live = true; c.polls = 0; OK }
            _ => ERR,
        }
    })
}

fn fill(c: &mut Cam, high: bool, buf: *mut u8) -> (u32, u32, u32) {
    let (w, h) = (c.roi.2, c.roi.3);
    c.frames += 1;
    let bpp = c.bits;
    for y in 0..h {
        for x in 0..w {
            let v = ((x + 3 * y) % 4000 + 40) as u16;
            let i = (y * w + x) as usize;
            unsafe {
                if bpp == 16 {
                    let v = if c.actual_bits < 16 && high { v << (16 - c.actual_bits) } else { v };
                    let b = v.to_le_bytes();
                    *buf.add(2 * i) = b[0];
                    *buf.add(2 * i + 1) = b[1];
                } else {
                    *buf.add(i) = (v >> 4) as u8;
                }
            }
        }
    }
    (w, h, bpp)
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDLiveFrame(h: *mut c_void, w: *mut u32, ht: *mut u32, bpp: *mut u32, ch: *mut u32, buf: *mut u8) -> u32 {
    with(|s| {
        let (high, ready_after, unplugged) = (s.align_high, s.not_ready_polls, s.unplugged);
        let Some(c) = cam(s, h) else { return ERR };
        if !c.live || unplugged { return ERR; }
        c.polls += 1;
        if c.polls <= ready_after { return ERR; }
        c.polls = 0;
        let (fw, fh, fb) = fill(c, high, buf);
        *w = fw; *ht = fh; *bpp = fb; *ch = 1;
        OK
    })
}

#[no_mangle]
pub extern "C" fn StopQHYCCDLive(h: *mut c_void) -> u32 {
    with(|s| {
        say(s, "StopQHYCCDLive".into());
        match cam(s, h) { Some(c) => { c.live = false; OK } None => ERR }
    })
}

#[no_mangle]
pub extern "C" fn ExpQHYCCDSingleFrame(h: *mut c_void) -> u32 {
    with(|s| {
        say(s, "ExpQHYCCDSingleFrame".into());
        match cam(s, h) {
            Some(c) if c.inited && c.mode == Some(0) => {
                if c.exposing.is_some() { return (-6i32) as u32; }
                c.exposing = Some((Instant::now(), c.params.get(&EXPOSURE).copied().unwrap_or(0.0)));
                OK
            }
            _ => ERR,
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDSingleFrame(h: *mut c_void, w: *mut u32, ht: *mut u32, bpp: *mut u32, ch: *mut u32, buf: *mut u8) -> u32 {
    let (wait, high) = with(|s| {
        let high = s.align_high;
        match cam(s, h) {
            Some(c) => match c.exposing { Some((t, us)) => (Some(Duration::from_secs_f64(us / 1e6).saturating_sub(t.elapsed())), high), None => (None, high) },
            None => (None, high),
        }
    });
    let Some(wait) = wait else { return ERR };
    std::thread::sleep(wait);
    with(|s| {
        let Some(c) = cam(s, h) else { return ERR };
        c.exposing = None;
        let (fw, fh, fb) = fill(c, high, buf);
        *w = fw; *ht = fh; *bpp = fb; *ch = 1;
        OK
    })
}

#[no_mangle]
pub extern "C" fn CancelQHYCCDExposingAndReadout(h: *mut c_void) -> u32 {
    with(|s| {
        say(s, "CancelQHYCCDExposingAndReadout".into());
        match cam(s, h) { Some(c) => { c.exposing = None; OK } None => ERR }
    })
}

#[no_mangle]
pub extern "C" fn GetQHYCCDLastError() -> *mut c_char {
    static MSG: &[u8] = b"fake qhy error\0";
    MSG.as_ptr() as *mut c_char
}

#[no_mangle]
pub extern "C" fn GetQHYCCDNumberOfReadModes(h: *mut c_void, n: *mut u32) -> u32 {
    with(|s| {
        let none = s.no_read_modes;
        match cam(s, h) { Some(c) => { unsafe { *n = if none { 0 } else { c.modes.len() as u32 }; } OK } None => ERR }
    })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDReadModeName(h: *mut c_void, i: u32, name: *mut c_char) -> u32 {
    with(|s| match cam(s, h).and_then(|c| c.modes.get(i as usize).map(|m| m.0)) { Some(n) => { put(name, n); OK } None => ERR })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDReadModeResolution(h: *mut c_void, i: u32, w: *mut u32, ht: *mut u32) -> u32 {
    with(|s| match cam(s, h).and_then(|c| c.modes.get(i as usize).map(|m| (m.1, m.2))) { Some((a, b)) => { *w = a; *ht = b; OK } None => ERR })
}

#[no_mangle]
pub extern "C" fn SetQHYCCDReadMode(h: *mut c_void, i: u32) -> u32 {
    with(|s| {
        say(s, format!("SetQHYCCDReadMode {i}"));
        match cam(s, h) { Some(c) if (i as usize) < c.modes.len() => { c.pending_read = i as usize; OK } _ => ERR }
    })
}

#[no_mangle]
pub extern "C" fn GetQHYCCDReadMode(h: *mut c_void, i: *mut u32) -> u32 {
    with(|s| match cam(s, h) { Some(c) => { unsafe { *i = c.read as u32; } OK } None => ERR })
}

#[no_mangle]
pub extern "C" fn IsQHYCCDCFWPlugged(h: *mut c_void) -> u32 {
    with(|s| {
        say(s, "IsQHYCCDCFWPlugged".into());
        let miss = s.cfw_plug_after;
        if miss > 0 { s.cfw_plug_after -= 1; return ERR; }
        match cam(s, h) { Some(c) if c.cfw_port && c.cfw_slots > 0 && c.cfw_slots <= 16 => OK, _ => ERR }
    })
}

#[no_mangle]
pub unsafe extern "C" fn SendOrder2QHYCCDCFW(h: *mut c_void, order: *mut c_char, len: u32) -> u32 {
    let ch = *order as u8 as char;
    with(|s| {
        say(s, format!("SendOrder2QHYCCDCFW {ch} {len}"));
        let ms = s.cfw_turn_ms;
        let Some(c) = cam(s, h) else { return ERR };
        let Some(slot) = ch.to_digit(16) else { return ERR };
        if c.cfw_slots == 0 || slot >= c.cfw_slots { return ERR; }
        // a negative turn time is a wheel that never arrives
        let due = if ms < 0.0 { Instant::now() + Duration::from_secs(3600) } else { Instant::now() + Duration::from_secs_f64(ms / 1000.0) };
        c.cfw_target = Some((slot, due));
        OK
    })
}

#[no_mangle]
pub unsafe extern "C" fn GetQHYCCDCFWStatus(h: *mut c_void, status: *mut c_char) -> u32 {
    with(|s| {
        say(s, "GetQHYCCDCFWStatus".into());
        let Some(c) = cam(s, h) else { return ERR };
        if c.cfw_slots == 0 { return ERR; }
        if let Some((t, due)) = c.cfw_target {
            if Instant::now() >= due { c.cfw_pos = t; c.cfw_target = None; }
        }
        // while it turns the status stays the old position (QHY: arrival is current == target)
        let ch = char::from_digit(c.cfw_pos, 16).unwrap().to_ascii_uppercase();
        put(status, &ch.to_string());
        OK
    })
}
