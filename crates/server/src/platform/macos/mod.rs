//! The macOS components of the box (ADR 0094, docs/project/macos-support-proposal-2026-12-25.md): what the server asks of the system, answered
//! the way the Linux code answers it from `/proc`, `/sys`, systemd and libc. Compiled for macOS only; the decisions stay in the shared modules,
//! which have the tests.

pub mod boot;
pub mod memory;
pub mod network;
pub mod power;
pub mod priority;
pub mod stacker;
pub mod storage;

use std::path::{Path, PathBuf};

fn home() -> Option<PathBuf> { std::env::var_os("HOME").map(PathBuf::from) }

/// `~/Library/Application Support/app.skyctl.desktop`: the settings, the logs and the password file of the person who runs the app. The same
/// folder the app's shell gives the server (its identifier), so that `--reset-password` in Terminal resets the app's password.
pub fn app_dir() -> PathBuf { home().map(|h| h.join("Library/Application Support/app.skyctl.desktop")).unwrap_or_else(|| PathBuf::from(".")) }

pub fn default_config_file() -> PathBuf { app_dir().join("skyctl.json") }

/// Recordings go to the person's Pictures until they choose a folder or a drive in Settings (Pictures is not one of the folders macOS asks
/// permission for, as Documents and Desktop are).
pub fn default_data_dir() -> PathBuf { home().map(|h| h.join("Pictures/SkyCtl")).unwrap_or_else(|| PathBuf::from("data")) }

/// Where a file that ships with the program is, for the program at `exe`: in an app bundle `Contents/Resources/<name>` (the program is in
/// `Contents/MacOS`), else `<name>` beside the program.
pub fn shipped_in(exe: &Path, name: &str) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let bundled = (dir.file_name()? == "MacOS").then(|| dir.parent().map(|c| c.join("Resources").join(name))).flatten();
    bundled.filter(|p| p.is_dir()).or_else(|| Some(dir.join(name)))
}

pub fn shipped(name: &str) -> Option<PathBuf> { shipped_in(&std::env::current_exe().ok()?, name) }

/// The web page that ships with the program, or the repository's build when run from a checkout.
pub fn default_web_dir() -> PathBuf { shipped("web").filter(|d| d.join("index.html").exists()).unwrap_or_else(|| PathBuf::from("web/dist")) }

/// Paths need no rewriting on macOS (the Windows component undoes `\\?\`).
#[allow(dead_code)]
pub fn plain(path: &Path) -> PathBuf { path.to_path_buf() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ships_with_the_program_is_found_in_the_bundle_or_beside_it() {
        let d = std::env::temp_dir().join(format!("skyctl-mac-bundle-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Contents/Resources/web")).unwrap();
        assert_eq!(shipped_in(&d.join("Contents/MacOS/skyctl-server"), "web"), Some(d.join("Contents/Resources/web")));
        assert_eq!(shipped_in(&d.join("Contents/MacOS/skyctl-server"), "sky"), Some(d.join("Contents/MacOS/sky")));
        assert_eq!(shipped_in(&d.join("release/skyctl-server"), "web"), Some(d.join("release/web")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// What each component must answer on any Mac, a runner included (the decisions they feed are tested in the shared modules).
    #[test]
    fn the_components_answer_on_this_computer() {
        let m = memory::sample(Some(std::process::id()));
        let (total, available, own) = (m.total_mb.unwrap(), m.available_mb.unwrap(), m.app_rss_mb.unwrap());
        assert!(total > 500 && available > 0 && available <= total && own > 0 && own < total, "{m:?}");
        assert!(m.stacker_rss_mb.unwrap() > 0 && m.stacker_peak_mb >= m.stacker_rss_mb && m.buffer_ceiling_mb.is_some(), "{m:?}");

        std::thread::spawn(|| {
            priority::raise_this_thread().unwrap();
            priority::background_thread();
        }).join().unwrap();

        let id = boot::boot_id();
        assert!(id.len() == 36 && boot::boot_id() == id, "{id:?}");

        power::keep_awake("a test").unwrap();

        assert!(network::adapters().iter().any(|a| a.if_type == 24 && a.addresses.iter().any(|(ip, p)| ip.is_loopback() && *p == 8)), "the loopback interface");

        let mounts = storage::read_mounts();
        assert!(mounts.iter().any(|m| m.point == Path::new("/") && m.device.starts_with("/dev/")), "{mounts:?}");
        assert!(storage::uuid_of(&mounts.iter().find(|m| m.point == Path::new("/")).unwrap().device).is_some());
        assert!(crate::servertz::current().is_some_and(|z| z.name.contains('/') || z.name == "UTC" || z.name == "GMT"));
    }
}
