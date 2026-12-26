//! An id of "this time the computer is up", as `/proc/sys/kernel/random/boot_id` is on Linux: macOS's `kern.bootsessionuuid`.

/// The id, or an empty string when the system does not answer (as where Linux has no boot id).
pub fn boot_id() -> String {
    let mut buf = [0u8; 64];
    let mut len = buf.len();
    // SAFETY: a terminated name, and a buffer with its length.
    let r = unsafe { libc::sysctlbyname(c"kern.bootsessionuuid".as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    if r != 0 {
        return String::new();
    }
    String::from_utf8_lossy(&buf[..len.min(buf.len())]).trim_end_matches('\0').trim().to_string()
}
