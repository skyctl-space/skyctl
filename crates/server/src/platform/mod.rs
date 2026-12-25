//! The Windows components of the box (ADR 0094, docs/project/windows-support-proposal-2026-12-24.md): what the server asks of the system,
//! answered the way the Linux code answers it from `/proc`, `/sys`, systemd and libc. Compiled for Windows only; the decisions stay in the
//! shared modules, which have the tests.

pub mod boot;
pub mod devices;
pub mod diag;
pub mod memory;
pub mod network;
pub mod power;
pub mod priority;
pub mod stacker;
pub mod storage;

use std::path::{Path, PathBuf};

/// `%LOCALAPPDATA%\app.skyctl.desktop`: the settings, the logs and the password file of the person who runs the app. The same folder the
/// Windows app gives the server (its identifier), so that `--reset-password` in a command prompt resets the app's password.
/// (`%LOCALAPPDATA%\SkyCtl` is where the app is installed.)
pub fn app_dir() -> PathBuf { std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("app.skyctl.desktop")).unwrap_or_else(|| PathBuf::from(".")) }

pub fn default_config_file() -> PathBuf { app_dir().join("skyctl.json") }

/// Recordings go to the person's Pictures until they choose a folder or a drive in Settings.
pub fn default_data_dir() -> PathBuf { std::env::var_os("USERPROFILE").map(|d| PathBuf::from(d).join("Pictures").join("SkyCtl")).unwrap_or_else(|| PathBuf::from("data")) }

/// The web page next to the program (`web\`), or the repository's build when run from a checkout.
pub fn default_web_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("web")));
    beside.filter(|d| d.join("index.html").exists()).unwrap_or_else(|| PathBuf::from("web/dist"))
}

/// `canonicalize` answers with the `\\?\C:\...` spelling, which the drive list and the person do not use.
pub fn plain(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// A terminated UTF-16 string for the system's calls.
pub(crate) fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What each Windows component must answer on any Windows computer, the runner included (the decisions they feed are tested in the shared modules).
    #[test]
    fn the_components_answer_on_this_computer() {
        let m = memory::sample(Some(std::process::id()));
        let (total, available, own) = (m.total_mb.unwrap(), m.available_mb.unwrap(), m.app_rss_mb.unwrap());
        assert!(total > 500 && available > 0 && available <= total && own > 0 && own < total, "{m:?}");
        assert!(m.stacker_private_mb.unwrap() > 0 && m.buffer_ceiling_mb.is_some(), "{m:?}");

        std::thread::spawn(|| {
            priority::raise_this_thread().unwrap();
            priority::background_thread();
        }).join().unwrap();

        let id = boot::boot_id();
        assert!(id.len() == 32 && boot::boot_id() == id, "{id:?}");

        power::keep_awake("a test").unwrap();

        let adapters = network::adapters();
        assert!(adapters.iter().any(|a| a.if_type == 24 && a.addresses.iter().any(|(ip, p)| ip.is_loopback() && *p == 8)), "the loopback adapter: {}", adapters.len());
        // a runner has a network and a firewall with Windows' own rules; both are read as any person could
        assert!(!network::profiles().is_empty(), "the network list");
        let firewall = network::firewall().expect("the firewall's rules");
        assert!(firewall.rules.iter().any(|r| r.allow), "{}", firewall.rules.len());

        let (size, free) = storage::space(&std::env::temp_dir()).unwrap();
        assert!(free > 0 && free <= size);
        for d in storage::read_mounts() {
            assert!(storage::uuid_of(&d.device).is_some() && d.point.to_string_lossy().ends_with('\\'), "{d:?}");
        }
        assert_eq!(storage::uuid_of("//?/Volume{0a1b-22}/").as_deref(), Some("0a1b-22"));
        assert_eq!(plain(std::path::Path::new(r"\\?\C:\x")), PathBuf::from(r"C:\x"));
        assert!(crate::servertz::current().is_some_and(|z| z.name.contains('/') || z.name == "UTC"));
    }
}
