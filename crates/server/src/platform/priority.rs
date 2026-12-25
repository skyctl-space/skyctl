//! Priorities: the guiding threads are raised, the background ones lowered, as `nice` does on Linux.

use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, SetPriorityClass, SetThreadPriority, ABOVE_NORMAL_PRIORITY_CLASS, THREAD_MODE_BACKGROUND_BEGIN, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_HIGHEST};

/// Raises the calling thread (the engine's or a camera's).
pub fn raise_this_thread() -> Result<(), String> {
    // SAFETY: the pseudo handle of the calling thread and a documented value.
    if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) } != 0 {
        return Ok(());
    }
    Err(format!("the higher priority was refused ({})", std::io::Error::last_os_error()))
}

/// Lowest CPU, disk and memory priority for the calling thread (counting files, thumbnails, the log writer). Never an error.
pub fn background_thread() {
    // SAFETY: as above.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

/// A little below the others (the sky's pool).
pub fn below_normal_thread() {
    // SAFETY: as above.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// The server runs a step above ordinary programs (the unit's `Nice=-5`): somebody may be using the same PC.
pub fn raise_server_process() {
    // SAFETY: the pseudo handle of this process.
    if unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } == 0 {
        log::warn!("the server's priority could not be raised: {}", std::io::Error::last_os_error());
    }
}
