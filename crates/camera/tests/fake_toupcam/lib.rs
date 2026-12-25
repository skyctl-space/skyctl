//! A fake `libtoupcam` for `toupcam_fake_library.rs`: one mono camera. As `toupcam.h` says, names, ids and the version are `wchar_t` on
//! Windows and `char` elsewhere, which is what this library is here to check.
#![allow(non_snake_case)]

use std::ffi::{c_char, c_int, c_uint, c_ushort, c_void};

#[cfg(windows)]
pub type Tchar = u16;
#[cfg(not(windows))]
pub type Tchar = c_char;

#[repr(C)]
pub struct Resolution {
    width: c_uint,
    height: c_uint,
}

#[repr(C)]
pub struct Model {
    name: *const Tchar,
    flag: u64,
    maxspeed: c_uint,
    preview: c_uint,
    still: c_uint,
    maxfanspeed: c_uint,
    ioctrol: c_uint,
    xpixsz: f32,
    ypixsz: f32,
    res: [Resolution; 16],
}

#[repr(C)]
pub struct Device {
    displayname: [Tchar; 64],
    id: [Tchar; 64],
    model: *const Model,
}

const NAME: &str = "Fake ASTRO 290M";
const ID: &str = "fake-id-1";

fn put(dst: &mut [Tchar], s: &str) {
    for (d, c) in dst.iter_mut().zip(s.bytes().chain([0])) {
        *d = c as Tchar;
    }
}

#[no_mangle]
pub extern "system" fn Toupcam_Version() -> *const Tchar {
    let mut v = [0 as Tchar; 32];
    put(&mut v, "9.9.9");
    Box::leak(Box::new(v)).as_ptr()
}

#[no_mangle]
pub unsafe extern "system" fn Toupcam_EnumV2(arr: *mut Device) -> c_uint {
    let mut name = [0 as Tchar; 64];
    put(&mut name, NAME);
    let mut res: [Resolution; 16] = std::mem::zeroed();
    res[0] = Resolution { width: 64, height: 48 };
    // mono, 12-bit
    let model = Box::leak(Box::new(Model { name: Box::leak(Box::new(name)).as_ptr(), flag: 0x10 | 0x2000, maxspeed: 0, preview: 1, still: 0, maxfanspeed: 0, ioctrol: 0, xpixsz: 2.9, ypixsz: 2.9, res }));
    let d = &mut *arr;
    put(&mut d.displayname, NAME);
    put(&mut d.id, ID);
    d.model = model;
    1
}

#[no_mangle]
pub unsafe extern "system" fn Toupcam_Open(id: *const Tchar) -> *mut c_void {
    let got: String = (0..64).map(|i| *id.add(i)).take_while(|c| *c != 0).map(|c| c as u8 as char).collect();
    if got == ID { 1 as *mut c_void } else { std::ptr::null_mut() }
}

#[no_mangle]
pub extern "system" fn Toupcam_Close(_h: *mut c_void) {}
#[no_mangle]
pub extern "system" fn Toupcam_put_Option(_h: *mut c_void, _o: c_uint, _v: c_int) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_Option(_h: *mut c_void, _o: c_uint, v: *mut c_int) -> c_int {
    *v = 0;
    0
}
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_SerialNumber(_h: *mut c_void, sn: *mut c_char) -> c_int {
    for (i, b) in b"FAKE123\0".iter().enumerate() {
        *sn.add(i) = *b as c_char;
    }
    0
}
#[no_mangle]
pub extern "system" fn Toupcam_put_AutoExpoEnable(_h: *mut c_void, _on: c_int) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_ExpTimeRange(_h: *mut c_void, min: *mut c_uint, max: *mut c_uint, def: *mut c_uint) -> c_int {
    (*min, *max, *def) = (20, 1_000_000, 100);
    0
}
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_ExpoTime(_h: *mut c_void, us: *mut c_uint) -> c_int {
    *us = 100;
    0
}
#[no_mangle]
pub extern "system" fn Toupcam_put_ExpoTime(_h: *mut c_void, _us: c_uint) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_ExpoAGainRange(_h: *mut c_void, min: *mut c_ushort, max: *mut c_ushort, def: *mut c_ushort) -> c_int {
    (*min, *max, *def) = (100, 5000, 100);
    0
}
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_ExpoAGain(_h: *mut c_void, g: *mut c_ushort) -> c_int {
    *g = 100;
    0
}
#[no_mangle]
pub extern "system" fn Toupcam_put_ExpoAGain(_h: *mut c_void, _g: c_ushort) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_RawFormat(_h: *mut c_void, fourcc: *mut c_uint, bits: *mut c_uint) -> c_int {
    (*fourcc, *bits) = (0, 12);
    0
}
#[no_mangle]
pub extern "system" fn Toupcam_put_Roi(_h: *mut c_void, _x: c_uint, _y: c_uint, _w: c_uint, _ht: c_uint) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "system" fn Toupcam_get_Temperature(_h: *mut c_void, t: *mut i16) -> c_int {
    *t = 215;
    0
}
#[no_mangle]
pub unsafe extern "system" fn Toupcam_StartPullModeWithCallback(_h: *mut c_void, cb: unsafe extern "system" fn(c_uint, *mut c_void), ctx: *mut c_void) -> c_int {
    cb(4, ctx); // one image is ready
    0
}
#[no_mangle]
pub extern "system" fn Toupcam_Stop(_h: *mut c_void) -> c_int { 0 }

#[repr(C)]
pub struct FrameInfo {
    width: c_uint,
    height: c_uint,
    flag: c_uint,
    seq: c_uint,
    timestamp: u64,
}

#[no_mangle]
pub unsafe extern "system" fn Toupcam_PullImageWithRowPitchV2(_h: *mut c_void, data: *mut c_void, bits: c_int, _pitch: c_int, info: *mut FrameInfo) -> c_int {
    std::ptr::write_bytes(data as *mut u8, 0x5a, 64 * 48 * if bits > 8 { 2 } else { 1 });
    ((*info).width, (*info).height) = (64, 48);
    0
}
