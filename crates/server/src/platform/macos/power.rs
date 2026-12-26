//! Keeping the Mac awake while a recording, tracking or guiding runs (logind's inhibitor lock on Linux): an IOKit power assertion, which goes
//! with the value or with the program, so it never outlives it. It cannot stop what the person decides: closing a MacBook's lid still puts it to
//! sleep unless it runs with the lid closed (on power, with an external display).

use std::ffi::{c_char, c_void, CString};

type CFStringRef = *const c_void;
const UTF8: u32 = 0x0800_0100;
const ASSERTION_ON: u32 = 255;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(alloc: *const c_void, c_str: *const c_char, encoding: u32) -> CFStringRef;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(assertion_type: CFStringRef, level: u32, name: CFStringRef, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

struct CfString(CFStringRef);

impl CfString {
    fn new(s: &str) -> Option<CfString> {
        let c = CString::new(s).ok()?;
        // SAFETY: a terminated UTF-8 string; the result is released by Drop.
        let r = unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) };
        (!r.is_null()).then_some(CfString(r))
    }
}

impl Drop for CfString {
    fn drop(&mut self) {
        // SAFETY: created above and released once.
        unsafe { CFRelease(self.0) }
    }
}

pub struct AwakeRequest(u32);

impl Drop for AwakeRequest {
    fn drop(&mut self) {
        // SAFETY: the id of an assertion this value made.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

pub fn keep_awake(why: &str) -> Result<AwakeRequest, String> {
    let (Some(kind), Some(name)) = (CfString::new("PreventUserIdleSystemSleep"), CfString::new(&format!("SkyCtl: {why}"))) else {
        return Err("macOS refused to keep the computer awake".into());
    };
    let mut id = 0u32;
    // SAFETY: both strings live for the call, and the id is written on success.
    match unsafe { IOPMAssertionCreateWithName(kind.0, ASSERTION_ON, name.0, &mut id) } {
        0 => Ok(AwakeRequest(id)),
        e => Err(format!("macOS refused to keep the computer awake (error {e:#x})")),
    }
}
