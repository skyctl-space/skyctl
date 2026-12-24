//! A fake `libSVBCameraSDK`: a cdylib with the exported C functions SkyCtl's SVBONY driver calls, built by `tests/svbony_fake_library.rs` and loaded through
//! the driver's real loader. It lists three cameras (colour, mono, cooled colour) and behaves as INDI's driver says the real one can: a gain set before any
//! exposure is lost, a frame is held back over a stop and start in soft-trigger mode, no ROI or mode change while capturing. It knows nothing about the real
//! library beyond the header's signatures. Test knobs and the log of every call are exported as `fakesvb_*`.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_float, c_int, c_long, c_uchar, CStr};
use std::sync::Mutex;

const OK: c_int = 0;
const INVALID_INDEX: c_int = 1;
const INVALID_ID: c_int = 2;
const CLOSED: c_int = 4;
const REMOVED: c_int = 5;
const TIMEOUT: c_int = 11;
const SEQUENCE: c_int = 12;
const BUFFER: c_int = 13;
const GENERAL: c_int = 16;

const GAIN: c_int = 0;
const EXPOSURE: c_int = 1;
const FRAME_SPEED: c_int = 8;
const BLACK_LEVEL: c_int = 13;
const COOLER_ENABLE: c_int = 14;
const TARGET_TEMP: c_int = 15;
const CUR_TEMP: c_int = 16;
const COOLER_POWER: c_int = 17;

#[repr(C)]
pub struct Info {
    name: [c_char; 32],
    serial: [c_char; 32],
    port: [c_char; 32],
    device_id: u32,
    camera_id: c_int,
}

#[repr(C)]
pub struct Property {
    max_height: c_long,
    max_width: c_long,
    is_color: c_int,
    bayer: c_int,
    bins: [c_int; 16],
    formats: [c_int; 8],
    bit_depth: c_int,
    is_trigger: c_int,
}

#[repr(C)]
pub struct PropertyEx {
    pulse_guide: c_int,
    control_temp: c_int,
    unused: [c_int; 64],
}

#[repr(C)]
pub struct Caps {
    name: [c_char; 64],
    description: [c_char; 128],
    max: c_long,
    min: c_long,
    default: c_long,
    auto_supported: c_int,
    writable: c_int,
    control_type: c_int,
    unused: [u8; 32],
}

struct Cam {
    id: c_int,
    model: &'static str,
    color: bool,
    bayer: c_int,
    cooled: bool,
    w: u32,
    h: u32,
    open: bool,
    values: [i64; 20],
    exposure_set: bool,
    img: c_int,
    roi: (u32, u32, u32, u32),
    bin: u32,
    mode: c_int,
    capturing: bool,
    triggered: bool,
    held: bool,
    frames: u8,
}

struct State {
    cams: Vec<Cam>,
    log: Vec<String>,
    silent: bool,
    data_error: c_int,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn fresh() -> State {
    let cam = |id, model, color, bayer, cooled, w, h| Cam {
        id, model, color, bayer, cooled, w, h, open: false, values: [0; 20], exposure_set: false, img: 0, roi: (0, 0, w, h), bin: 1,
        mode: 0, capturing: false, triggered: false, held: false, frames: 0,
    };
    State {
        // ids are not the indices, so a driver that confuses them fails
        cams: vec![cam(7, "SVBONY SV705C", true, 2, false, 320, 240), cam(8, "SVBONY SV305M Pro", false, 0, false, 320, 240), cam(9, "SVBONY SV605CC", true, 0, true, 200, 200)],
        log: Vec::new(),
        silent: false,
        data_error: 0,
    }
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(fresh))
}

fn cam(id: c_int, call: String, f: impl FnOnce(&mut Cam) -> c_int) -> c_int {
    with(|s| {
        s.log.push(call);
        let Some(c) = s.cams.iter_mut().find(|c| c.id == id) else { return INVALID_ID };
        if !c.open { return CLOSED; }
        f(c)
    })
}

unsafe fn put(dst: &mut [c_char], s: &str) {
    for (i, d) in dst.iter_mut().enumerate() {
        *d = s.as_bytes().get(i).copied().unwrap_or(0) as c_char;
    }
}

#[no_mangle]
pub extern "C" fn SVBGetSDKVersion() -> *const c_char {
    b"9, 9, 9\0".as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn SVBGetNumOfConnectedCameras() -> c_int {
    with(|s| s.cams.len() as c_int)
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetCameraInfo(out: *mut Info, index: c_int) -> c_int {
    with(|s| {
        let Some(c) = s.cams.get(index as usize) else { return INVALID_INDEX };
        let o = &mut *out;
        put(&mut o.name, c.model);
        put(&mut o.serial, &format!("SERIAL000{}", c.id));
        put(&mut o.port, "USB3.0");
        o.camera_id = c.id;
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBOpenCamera(id: c_int) -> c_int {
    with(|s| {
        s.log.push(format!("open {id}"));
        match s.cams.iter_mut().find(|c| c.id == id) {
            Some(c) => { c.open = true; OK }
            None => INVALID_ID,
        }
    })
}

#[no_mangle]
pub extern "C" fn SVBCloseCamera(id: c_int) -> c_int {
    cam(id, format!("close {id}"), |c| { c.open = false; c.capturing = false; OK })
}

#[no_mangle]
pub extern "C" fn SVBRestoreDefaultParam(id: c_int) -> c_int {
    cam(id, "restore_defaults".into(), |c| {
        c.values = [0; 20];
        c.values[GAIN as usize] = 10;
        c.values[EXPOSURE as usize] = 20_000;
        c.values[FRAME_SPEED as usize] = 1;
        c.values[BLACK_LEVEL as usize] = 8;
        c.values[TARGET_TEMP as usize] = 0;
        c.values[CUR_TEMP as usize] = 215;
        c.exposure_set = false;
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBSetAutoSaveParam(id: c_int, enable: c_int) -> c_int {
    cam(id, format!("auto_save {enable}"), |_| OK)
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetCameraProperty(id: c_int, out: *mut Property) -> c_int {
    cam(id, "property".into(), |c| {
        let o = &mut *out;
        o.max_width = c.w as c_long;
        o.max_height = c.h as c_long;
        o.is_color = c.color as c_int;
        o.bayer = c.bayer;
        o.bins[..3].copy_from_slice(&[1, 2, 0]);
        // Y formats first: a colour camera must still be read raw
        o.formats[..5].copy_from_slice(&[5, 9, 0, 4, -1]);
        o.bit_depth = 12;
        o.is_trigger = 1;
        OK
    })
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetCameraPropertyEx(id: c_int, out: *mut PropertyEx) -> c_int {
    cam(id, "property_ex".into(), |c| {
        (*out).pulse_guide = 1;
        (*out).control_temp = c.cooled as c_int;
        OK
    })
}

fn controls(c: &Cam) -> Vec<(c_int, i64, i64, i64, bool)> {
    let mut v = vec![(GAIN, 0, 500, 10, true), (EXPOSURE, 1, 2_000_000_000, 20_000, true), (FRAME_SPEED, 0, 2, 1, true), (BLACK_LEVEL, 0, 255, 8, true), (CUR_TEMP, -500, 1000, 200, false)];
    if c.cooled {
        v.extend([(COOLER_ENABLE, 0, 1, 0, true), (TARGET_TEMP, -400, 300, 0, true), (COOLER_POWER, 0, 100, 0, false)]);
    }
    v
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetNumOfControls(id: c_int, n: *mut c_int) -> c_int {
    cam(id, "num_controls".into(), |c| { *n = controls(c).len() as c_int; OK })
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetControlCaps(id: c_int, index: c_int, out: *mut Caps) -> c_int {
    cam(id, format!("caps {index}"), |c| {
        let Some(&(t, min, max, default, writable)) = controls(c).get(index as usize) else { return INVALID_INDEX };
        let o = &mut *out;
        (o.control_type, o.min, o.max, o.default, o.writable) = (t, min as c_long, max as c_long, default as c_long, writable as c_int);
        OK
    })
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetControlValue(id: c_int, t: c_int, v: *mut c_long, auto: *mut c_int) -> c_int {
    cam(id, format!("get {t}"), |c| { *v = c.values[t as usize] as c_long; *auto = 0; OK })
}

#[no_mangle]
pub extern "C" fn SVBSetControlValue(id: c_int, t: c_int, v: c_long, auto: c_int) -> c_int {
    cam(id, format!("set {t} {v}"), |c| {
        if auto != 0 { return GENERAL; }
        if t == EXPOSURE { c.exposure_set = true; }
        if t == GAIN && !c.exposure_set { return OK; } // lost, as INDI describes
        c.values[t as usize] = v as i64;
        if t == COOLER_ENABLE { c.values[COOLER_POWER as usize] = if v != 0 { 60 } else { 0 }; }
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBSetOutputImageType(id: c_int, img: c_int) -> c_int {
    cam(id, format!("image_type {img}"), |c| {
        if c.capturing { return SEQUENCE; }
        c.img = img;
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBSetROIFormat(id: c_int, x: c_int, y: c_int, w: c_int, h: c_int, bin: c_int) -> c_int {
    cam(id, format!("roi {x} {y} {w} {h} {bin}"), |c| {
        if c.capturing { return SEQUENCE; }
        if w % 8 != 0 || h % 2 != 0 || ((x + w) * bin) as u32 > c.w || ((y + h) * bin) as u32 > c.h { return GENERAL; }
        c.roi = (x as u32, y as u32, w as u32, h as u32);
        c.bin = bin as u32;
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBSetCameraMode(id: c_int, mode: c_int) -> c_int {
    cam(id, format!("mode {mode}"), |c| {
        if c.capturing { return SEQUENCE; }
        c.mode = mode;
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBStartVideoCapture(id: c_int) -> c_int {
    cam(id, "start".into(), |c| { c.capturing = true; OK })
}

#[no_mangle]
pub extern "C" fn SVBStopVideoCapture(id: c_int) -> c_int {
    cam(id, "stop".into(), |c| {
        if c.capturing && c.mode == 1 { c.held = true; }
        c.capturing = false;
        c.triggered = false;
        OK
    })
}

#[no_mangle]
pub extern "C" fn SVBSendSoftTrigger(id: c_int) -> c_int {
    cam(id, "trigger".into(), |c| {
        if !c.capturing || c.mode != 1 { return GENERAL; }
        c.triggered = true;
        OK
    })
}

/// Frames carry a counter in every byte (from 1); a held-back frame carries 0xEE.
#[no_mangle]
pub unsafe extern "C" fn SVBGetVideoData(id: c_int, buf: *mut c_uchar, len: c_long, wait_ms: c_int) -> c_int {
    let (silent, data_error) = with(|s| (s.silent, s.data_error));
    let r = cam(id, "data".into(), |c| {
        if data_error != 0 { return data_error; }
        if !c.capturing { return SEQUENCE; }
        let wide = c.img == 4 || c.img == 9;
        let need = c.roi.2 as usize * c.roi.3 as usize * if wide { 2 } else { 1 };
        if (len as usize) < need { return BUFFER; }
        let value = if c.held {
            c.held = false;
            0xEE
        } else if silent || (c.mode == 1 && !c.triggered) {
            return TIMEOUT;
        } else {
            c.triggered = false;
            c.frames = c.frames.wrapping_add(1);
            c.frames
        };
        std::ptr::write_bytes(buf, value, need);
        OK
    });
    if r == TIMEOUT {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms.clamp(0, 50) as u64));
    }
    r
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetDroppedFrames(id: c_int, n: *mut c_int) -> c_int {
    cam(id, "dropped".into(), |_| { *n = 0; OK })
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetSensorPixelSize(id: c_int, size: *mut c_float) -> c_int {
    cam(id, "pixel_size".into(), |_| { *size = 2.9; OK })
}

#[no_mangle]
pub unsafe extern "C" fn SVBGetCameraFirmwareVersion(id: c_int, out: *mut c_char) -> c_int {
    cam(id, "firmware".into(), |_| { put(std::slice::from_raw_parts_mut(out, 16), "1.0.0"); OK })
}

#[no_mangle]
pub unsafe extern "C" fn SVBIsCameraNeedToUpgrade(id: c_int, need: *mut c_int, _min: *mut c_char) -> c_int {
    cam(id, "upgrade".into(), |_| { *need = 0; OK })
}

#[no_mangle]
pub extern "C" fn fakesvb_reset() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(fresh());
}

#[no_mangle]
pub unsafe extern "C" fn fakesvb_set(name: *const c_char, v: c_int) {
    let name = CStr::from_ptr(name).to_string_lossy().into_owned();
    with(|s| match name.as_str() {
        "silent" => s.silent = v != 0,
        "data_error" => s.data_error = if v != 0 { REMOVED } else { 0 },
        _ => panic!("unknown knob {name}"),
    });
}

#[no_mangle]
pub unsafe extern "C" fn fakesvb_log(out: *mut c_char, len: usize) -> usize {
    with(|s| {
        let text = s.log.join("\n");
        let n = text.len().min(len);
        std::ptr::copy_nonoverlapping(text.as_ptr() as *const c_char, out, n);
        s.log.clear();
        n
    })
}
