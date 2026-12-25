//! A fake `PlayerOneCamera` library for the tests of `src/playerone_dll.rs`: one cooled colour camera, id 7. Not a simulator: only what the
//! driver calls. An exposure of 666 us "unplugs" the camera.
#![allow(non_snake_case)]

use std::ffi::{c_char, c_int, c_long, c_uchar};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy)]
pub union Value {
    int: c_long,
    float: f64,
    boolean: c_int,
}

#[repr(C)]
pub struct Props {
    model: [c_char; 256],
    user_id: [c_char; 16],
    camera_id: c_int,
    max_width: c_int,
    max_height: c_int,
    bit_depth: c_int,
    is_color: c_int,
    has_st4: c_int,
    has_cooler: c_int,
    usb3: c_int,
    bayer: c_int,
    pixel_size: f64,
    serial: [c_char; 64],
    sensor: [c_char; 32],
    local_path: [c_char; 256],
    bins: [c_int; 8],
    formats: [c_int; 8],
    hard_bin: c_int,
    pid: c_int,
    reserved: [c_char; 248],
}

#[repr(C)]
pub struct Attributes {
    auto: c_int,
    writable: c_int,
    readable: c_int,
    config: c_int,
    value_type: c_int,
    max: Value,
    min: Value,
    default: Value,
    name: [c_char; 64],
    description: [c_char; 128],
    reserved: [c_char; 64],
}

struct State {
    open: bool,
    exposing: bool,
    exposure: c_long,
    gain: c_long,
    cooler: c_int,
    target: c_long,
    size: (c_int, c_int),
    start: (c_int, c_int),
    bin: c_int,
    format: c_int,
}

static STATE: Mutex<State> = Mutex::new(State { open: false, exposing: false, exposure: 100, gain: 0, cooler: 0, target: 0, size: (640, 480), start: (0, 0), bin: 1, format: 0 });

const NOT_OPENED: c_int = 5;
const NOT_FOUND: c_int = 6;

fn put(dst: &mut [c_char], s: &str) {
    for (d, b) in dst.iter_mut().zip(s.bytes()) {
        *d = b as c_char;
    }
}

fn with(id: c_int, f: impl FnOnce(&mut State) -> c_int) -> c_int {
    let mut s = STATE.lock().unwrap();
    if id != 7 {
        return 2;
    }
    if !s.open {
        return NOT_OPENED;
    }
    if s.exposure == 666 {
        return NOT_FOUND;
    }
    f(&mut s)
}

#[no_mangle]
pub extern "C" fn POAGetSDKVersion() -> *const c_char { b"9.9.9\0".as_ptr() as *const c_char }
#[no_mangle]
pub extern "C" fn POAGetErrorString(e: c_int) -> *const c_char {
    let s: &[u8] = if e == NOT_FOUND { b"device not found\0" } else { b"error\0" };
    s.as_ptr() as *const c_char
}
#[no_mangle]
pub extern "C" fn POAGetCameraCount() -> c_int { 1 }
#[no_mangle]
pub unsafe extern "C" fn POAGetCameraProperties(i: c_int, p: *mut Props) -> c_int {
    if i != 0 {
        return 1;
    }
    let p = &mut *p;
    put(&mut p.model, "Fake-C Pro");
    put(&mut p.serial, "FAKE0001");
    p.camera_id = 7;
    p.max_width = 640;
    p.max_height = 480;
    p.bit_depth = 12;
    p.is_color = 1;
    p.has_cooler = 1;
    p.bayer = 2; // GR
    p.pixel_size = 2.9;
    p.bins = [1, 2, 0, 0, 0, 0, 0, 0];
    0
}
#[no_mangle]
pub extern "C" fn POAOpenCamera(id: c_int) -> c_int {
    if id != 7 {
        return 2;
    }
    STATE.lock().unwrap().open = true;
    0
}
#[no_mangle]
pub extern "C" fn POAInitCamera(id: c_int) -> c_int { with(id, |_| 0) }
#[no_mangle]
pub extern "C" fn POACloseCamera(_id: c_int) -> c_int {
    let mut s = STATE.lock().unwrap();
    s.open = false;
    s.exposing = false;
    0
}
#[no_mangle]
pub unsafe extern "C" fn POAGetConfigAttributesByConfigID(id: c_int, config: c_int, a: *mut Attributes) -> c_int {
    with(id, |_| {
        let a = &mut *a;
        let (min, max): (c_long, c_long) = match config {
            0 => (10, 2_000_000_000),
            1 => (0, 500),
            7 => (0, 100),
            17 => (-50, 30),
            _ => return 3,
        };
        a.min.int = min;
        a.max.int = max;
        a.writable = 1;
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn POASetConfig(id: c_int, config: c_int, v: Value, _auto: c_int) -> c_int {
    with(id, |s| {
        match config {
            0 => s.exposure = v.int,
            1 => s.gain = v.int,
            17 => s.target = v.int,
            18 => s.cooler = v.boolean,
            _ => {}
        }
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn POAGetConfig(id: c_int, config: c_int, v: *mut Value, auto: *mut c_int) -> c_int {
    with(id, |s| {
        let v = &mut *v;
        match config {
            0 => v.int = s.exposure,
            1 => v.int = s.gain,
            3 => v.float = -4.5,
            16 => v.int = 37,
            17 => v.int = s.target,
            18 => v.boolean = s.cooler,
            _ => v.int = 0,
        }
        *auto = 0;
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn POAGetImageStartPos(id: c_int, x: *mut c_int, y: *mut c_int) -> c_int {
    with(id, |s| {
        (*x, *y) = s.start;
        0
    })
}
#[no_mangle]
pub extern "C" fn POASetImageStartPos(id: c_int, x: c_int, y: c_int) -> c_int {
    with(id, |s| {
        if x + s.size.0 > 640 / s.bin || y + s.size.1 > 480 / s.bin {
            return 7;
        }
        s.start = (x, y);
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn POAGetImageSize(id: c_int, w: *mut c_int, h: *mut c_int) -> c_int {
    with(id, |s| {
        (*w, *h) = s.size;
        0
    })
}
#[no_mangle]
pub extern "C" fn POASetImageSize(id: c_int, w: c_int, h: c_int) -> c_int {
    with(id, |s| {
        if s.exposing {
            return 11;
        }
        s.size = (w, h);
        0
    })
}
#[no_mangle]
pub extern "C" fn POASetImageBin(id: c_int, bin: c_int) -> c_int {
    with(id, |s| {
        s.bin = bin;
        s.size = (640 / bin, 480 / bin);
        s.start = (0, 0);
        0
    })
}
#[no_mangle]
pub extern "C" fn POASetImageFormat(id: c_int, f: c_int) -> c_int {
    with(id, |s| {
        s.format = f;
        0
    })
}
#[no_mangle]
pub extern "C" fn POAStartExposure(id: c_int, _single: c_int) -> c_int {
    with(id, |s| {
        s.exposing = true;
        0
    })
}
#[no_mangle]
pub extern "C" fn POAStopExposure(id: c_int) -> c_int {
    with(id, |s| {
        s.exposing = false;
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn POAImageReady(id: c_int, ready: *mut c_int) -> c_int {
    with(id, |s| {
        *ready = s.exposing as c_int;
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn POAGetImageData(id: c_int, buf: *mut c_uchar, len: c_long, _timeout: c_int) -> c_int {
    with(id, |s| {
        let need = s.size.0 as c_long * s.size.1 as c_long * if s.format == 1 { 2 } else { 1 };
        if len < need {
            return 10;
        }
        std::ptr::write_bytes(buf, 0x5a, need as usize);
        0
    })
}
