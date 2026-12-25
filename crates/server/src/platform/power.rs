//! Keeping the computer awake while a recording, tracking or guiding runs (logind's inhibitor lock on Linux). A power request is held by a
//! handle and goes with it, so it never outlives the program. It cannot stop what the person or Windows Update decide: closing a laptop's lid
//! or restarting still wins.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Power::{PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest};
use windows_sys::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};

pub struct AwakeRequest(#[allow(dead_code)] OwnedHandle);

pub fn keep_awake(why: &str) -> Result<AwakeRequest, String> {
    let mut text = super::wide(why);
    let context = REASON_CONTEXT { Version: 0 /* POWER_REQUEST_CONTEXT_VERSION */, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, Reason: REASON_CONTEXT_0 { SimpleReasonString: text.as_mut_ptr() } };
    // SAFETY: the context and its string live for the call, which copies them.
    let h = unsafe { PowerCreateRequest(&context) };
    if h == INVALID_HANDLE_VALUE || h.is_null() {
        return Err(format!("Windows refused to keep the computer awake: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: a new handle that nothing else owns.
    let h = unsafe { OwnedHandle::from_raw_handle(h) };
    if unsafe { PowerSetRequest(h.as_raw_handle(), PowerRequestSystemRequired) } == 0 {
        return Err(format!("Windows refused to keep the computer awake: {}", std::io::Error::last_os_error()));
    }
    Ok(AwakeRequest(h))
}
