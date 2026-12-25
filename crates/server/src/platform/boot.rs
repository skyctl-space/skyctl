//! An id of "this time the computer is up", as `/proc/sys/kernel/random/boot_id` is on Linux: a value kept in a volatile registry key, which
//! Windows forgets when it restarts (and when the person signs out). The first caller after that makes a new one.

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_BINARY, REG_OPTION_NON_VOLATILE, REG_OPTION_VOLATILE};

fn key(parent: HKEY, path: &str, volatile: u32) -> Option<HKEY> {
    let mut k: HKEY = std::ptr::null_mut();
    let name = super::wide(path);
    // SAFETY: a terminated name; the key is closed by the caller.
    let r = unsafe { RegCreateKeyExW(parent, name.as_ptr(), 0, std::ptr::null(), volatile, KEY_READ | KEY_WRITE, std::ptr::null(), &mut k, std::ptr::null_mut()) };
    (r == ERROR_SUCCESS).then_some(k)
}

fn read_or_make() -> Option<String> {
    let parent = key(HKEY_CURRENT_USER, r"Software\SkyCtl", REG_OPTION_NON_VOLATILE)?;
    let boot = key(parent, "Boot", REG_OPTION_VOLATILE);
    // SAFETY: the keys are open until closed below; the buffer and its length agree.
    unsafe { RegCloseKey(parent) };
    let boot = boot?;
    let value = super::wide("id");
    let mut b = [0u8; 16];
    let mut len = b.len() as u32;
    let found = unsafe { RegQueryValueExW(boot, value.as_ptr(), std::ptr::null(), std::ptr::null_mut(), b.as_mut_ptr(), &mut len) } == ERROR_SUCCESS && len == 16;
    let ok = found || {
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b).is_ok() && unsafe { RegSetValueExW(boot, value.as_ptr(), 0, REG_BINARY, b.as_ptr(), b.len() as u32) } == ERROR_SUCCESS
    };
    unsafe { RegCloseKey(boot) };
    ok.then(|| b.iter().map(|x| format!("{x:02x}")).collect())
}

/// The id, or an empty string when the registry does not answer (as where Linux has no boot id).
pub fn boot_id() -> String {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| read_or_make().unwrap_or_default()).clone()
}
