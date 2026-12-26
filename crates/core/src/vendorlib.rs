//! Where the vendor libraries (ZWO's `libASICamera2`, `libEFWFilter`, `libEAFFocuser`) are looked for (ADR 0043).
//!
//! The `.deb` ships ZWO's libraries in a private folder, `/opt/skyctl/lib/` (never in the system library path, no `ldconfig`, so they cannot
//! clash with a distro's `libasi`). The drivers `dlopen` them at run time (ADR 0014). The search order, first hit wins:
//!
//! 1. the environment override (`SKYCTL_ASI_LIB` and friends), a full path, always first;
//! 2. the bundled copy: `lib/` next to the running binary, then the fixed `/opt/skyctl/lib/`;
//! 3. the plain names, left to the system's loader (a distro `libasi`, `/usr/local/lib`, `LD_LIBRARY_PATH`).
//!
//! Only bundled files that exist are listed, so a developer build without the folder simply falls through to the system names.

use std::path::{Path, PathBuf};

/// The fixed install folder of the package.
pub const BUNDLED_DIR: &str = "/opt/skyctl/lib";

/// The folders that hold bundled libraries: `lib/` beside `exe` first (a package, or a build tree that staged them), then `fixed`.
pub fn bundled_dirs_for(exe: Option<&Path>, fixed: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(d) = exe.and_then(|e| e.parent()) {
        v.push(d.join("lib"));
        // a macOS app bundle keeps them in `Contents/Resources/lib`: code signing refuses data files beside the program (QHY's firmware)
        if cfg!(target_os = "macos") && d.ends_with("Contents/MacOS") {
            if let Some(contents) = d.parent() {
                v.push(contents.join("Resources").join("lib"));
            }
        }
    }
    if !v.iter().any(|d| d == fixed) {
        v.push(fixed.to_path_buf());
    }
    v
}

/// [`bundled_dirs_for`] for this process.
pub fn bundled_dirs() -> Vec<PathBuf> {
    // the resolved path, so a symlink to the binary still finds the folder next to the real file
    let exe = std::env::current_exe().ok().map(|e| std::fs::canonicalize(&e).unwrap_or(e));
    bundled_dirs_for(exe.as_deref(), Path::new(BUNDLED_DIR))
}

/// The names to try in order: the override, every `file` that exists in a bundled `dir` (full paths), then the system `names`.
///
/// On a Mac each bundled `X.so` is looked for as `X.dylib` first (the drivers name Linux's files), and the bundled libusb is loaded here,
/// before the library that needs it.
pub fn candidates(over: Option<String>, dirs: &[PathBuf], files: &[&str], system: &[&str]) -> Vec<String> {
    #[cfg(target_os = "macos")]
    preload_libusb(dirs);
    let mut out: Vec<String> = over.into_iter().filter(|o| !o.is_empty()).collect();
    for d in dirs {
        for f in files {
            let dylib = f.strip_suffix(".so").filter(|_| cfg!(target_os = "macos")).map(|stem| format!("{stem}.dylib"));
            for f in dylib.as_deref().into_iter().chain([*f]) {
                let p = d.join(f);
                if p.is_file() {
                    out.push(p.to_string_lossy().into_owned());
                }
            }
        }
    }
    out.extend(system.iter().map(|s| s.to_string()));
    out
}

/// The name of the libusb shipped beside the makers' libraries on a Mac, which has none of its own (LGPL-2.1, vendor/libusb/).
pub const MAC_LIBUSB: &str = "libusb-1.0.0.dylib";

/// Loads the bundled libusb once and keeps it, its symbols visible to all: several makers' libraries depend on `@rpath/libusb-1.0.0.dylib`,
/// and the loader takes the copy that is already in the process for that name, wherever the binary's own rpaths point.
#[cfg(target_os = "macos")]
fn preload_libusb(dirs: &[PathBuf]) {
    static DONE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let Some(path) = dirs.iter().map(|d| d.join(MAC_LIBUSB)).find(|p| p.is_file()) else { return };
    DONE.get_or_init(|| {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return };
        // SAFETY: loading the libusb that ships with the app; the handle is never closed.
        if unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) }.is_null() {
            log::warn!("the bundled libusb ({}) could not be loaded: camera libraries that need it will not load", path.display());
        }
    });
}

/// The SDK version a vendor's driver package says it holds (ADR 0090): the first line of `<slug>.sdk-version` in a bundled folder (`toupcam`, `qhy`, ...). The driver packages are
/// updated without the app, so what the About block names is read from the installed package, not from the manifest the app was built with. `None` where there is no such file
/// (a build tree that staged the libraries by hand): the caller falls back to the manifest.
pub fn installed_sdk_version(dirs: &[PathBuf], slug: &str) -> Option<String> {
    for d in dirs {
        if let Ok(t) = std::fs::read_to_string(d.join(format!("{slug}.sdk-version"))) {
            let v = t.lines().next().unwrap_or("").trim();
            if !v.is_empty() && v.len() <= 40 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+') {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// What to say when a maker's library did not load on Windows, from what the loader said for each name tried: it is another
/// architecture's file, or the file is there and something it needs is not (Windows says "the specified module could not be found" for
/// that too), or it is not there at all. `redistributable` names what the maker's DLL is known to need beside Windows itself.
pub fn windows_load_error(what: &str, dll: &str, from: &str, var: &str, redistributable: Option<&str>, tried: &[(String, String)], exists: impl Fn(&str) -> bool) -> String {
    let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
    if tried.iter().any(|(_, e)| e.contains("os error 193")) {
        return format!("{what} ({dll}) was found but is not a 64-bit library: use the x64 copy from {from} (tried {all})");
    }
    if tried.iter().any(|(n, _)| exists(n)) {
        let need = redistributable.map_or_else(|| "a Windows component it needs is missing".to_string(), |r| format!("it needs {r}: install it"));
        return format!("{what} ({dll}) was found but could not be loaded: {need} (tried {all})");
    }
    format!("{what} ({dll}) was not found: put the 64-bit {dll} from {from} in the lib folder next to skyctl-server.exe, or set {var} to it, then restart SkyCtl (tried {all})")
}

/// True when `path` lies in one of the bundled folders.
pub fn is_bundled(path: &str, dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|d| Path::new(path).starts_with(d))
}

/// A note for the log and `--diag-cameras`: whether `path` is the copy that ships with SkyCtl.
pub fn origin_note(path: &str) -> &'static str {
    if is_bundled(path, &bundled_dirs()) { " (bundled with SkyCtl)" } else { " (not the bundled copy)" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-vendorlib-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_driver_package_names_its_sdk_version() {
        let d = tmp("sdkver");
        assert_eq!(installed_sdk_version(&[d.clone()], "toupcam"), None);
        std::fs::write(d.join("toupcam.sdk-version"), "60.33015.20261024\n").unwrap();
        assert_eq!(installed_sdk_version(&[d.clone()], "toupcam").as_deref(), Some("60.33015.20261024"));
        std::fs::write(d.join("qhy.sdk-version"), "<script>\n").unwrap();
        assert_eq!(installed_sdk_version(&[d.clone()], "qhy"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_folder_beside_the_binary_comes_before_the_fixed_one() {
        let d = bundled_dirs_for(Some(Path::new("/opt/skyctl/skyctl-server")), Path::new("/opt/skyctl/lib"));
        assert_eq!(d, vec![PathBuf::from("/opt/skyctl/lib")]); // the same folder once
        let d = bundled_dirs_for(Some(Path::new("/home/me/build/skyctl-server")), Path::new("/opt/skyctl/lib"));
        assert_eq!(d, vec![PathBuf::from("/home/me/build/lib"), PathBuf::from("/opt/skyctl/lib")]);
        assert_eq!(bundled_dirs_for(None, Path::new("/x")), vec![PathBuf::from("/x")]);
    }

    #[test]
    fn in_a_mac_app_the_libraries_are_in_its_resources() {
        let d = bundled_dirs_for(Some(Path::new("/Applications/SkyCtl.app/Contents/MacOS/skyctl-server")), Path::new("/opt/skyctl/lib"));
        assert_eq!(d.contains(&PathBuf::from("/Applications/SkyCtl.app/Contents/Resources/lib")), cfg!(target_os = "macos"), "{d:?}");
    }

    #[test]
    fn override_first_then_bundled_then_system() {
        let (a, b) = (tmp("a"), tmp("b"));
        std::fs::write(a.join("libX.so"), b"x").unwrap();
        std::fs::write(b.join("libX.so"), b"x").unwrap();
        let c = candidates(Some("/my/libX.so".into()), &[a.clone(), b.clone()], &["libX.so"], &["libX.so", "libX.so.1"]);
        assert_eq!(
            c,
            vec![
                "/my/libX.so".to_string(),
                a.join("libX.so").to_string_lossy().into_owned(),
                b.join("libX.so").to_string_lossy().into_owned(),
                "libX.so".into(),
                "libX.so.1".into()
            ]
        );
        // no override: the bundled copy leads
        let c = candidates(None, &[a.clone()], &["libX.so"], &["libX.so"]);
        assert_eq!(c[0], a.join("libX.so").to_string_lossy());
        assert_eq!(c.len(), 2);
        // an empty override is no override
        assert_eq!(candidates(Some(String::new()), &[], &["libX.so"], &["libX.so"]), vec!["libX.so".to_string()]);
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn a_bundled_dylib_is_found_under_the_linux_name_on_a_mac_only() {
        let d = tmp("dylib");
        std::fs::write(d.join("libX.dylib"), b"x").unwrap();
        let c = candidates(None, &[d.clone()], &["libX.so"], &["libX.dylib"]);
        let want = if cfg!(target_os = "macos") { vec![d.join("libX.dylib").to_string_lossy().into_owned(), "libX.dylib".into()] } else { vec!["libX.dylib".to_string()] };
        assert_eq!(c, want);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_without_the_file_adds_nothing_and_the_system_names_remain() {
        let d = tmp("empty");
        let c = candidates(None, &[d.clone(), PathBuf::from("/nonexistent/lib")], &["libX.so"], &["libX.so"]);
        assert_eq!(c, vec!["libX.so".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_windows_load_failure_says_which_of_three_things_it_is() {
        let t = |e: &str| vec![("C:\\sky\\lib\\X.dll".to_string(), e.to_string())];
        let say = |e: &str, there: bool, need: Option<&str>| windows_load_error("ZWO's X library", "X.dll", "ZWO's X SDK", "SKYCTL_X_LIB", need, &t(e), |_| there);
        let missing = say("LoadLibraryExW failed: The specified module could not be found. (os error 126)", false, None);
        assert!(missing.contains("was not found") && missing.contains("lib folder") && missing.contains("SKYCTL_X_LIB"), "{missing}");
        let dependency = say("The specified module could not be found. (os error 126)", true, Some("the Visual C++ 2008 Redistributable (x64)"));
        assert!(dependency.contains("could not be loaded") && dependency.contains("2008") && !dependency.contains("not found:"), "{dependency}");
        let wrong = say("X.dll is not a valid Win32 application. (os error 193)", true, None);
        assert!(wrong.contains("not a 64-bit library"), "{wrong}");
    }

    #[test]
    fn bundled_is_recognised_by_folder() {
        let dirs = vec![PathBuf::from("/opt/skyctl/lib")];
        assert!(is_bundled("/opt/skyctl/lib/libASICamera2.so", &dirs));
        assert!(!is_bundled("/usr/lib/aarch64-linux-gnu/libASICamera2.so.1", &dirs));
        assert!(!is_bundled("/opt/skyctl/library/libX.so", &dirs));
    }
}
