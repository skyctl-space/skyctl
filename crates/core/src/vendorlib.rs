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
pub fn candidates(over: Option<String>, dirs: &[PathBuf], files: &[&str], system: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = over.into_iter().filter(|o| !o.is_empty()).collect();
    for d in dirs {
        for f in files {
            let p = d.join(f);
            if p.is_file() {
                out.push(p.to_string_lossy().into_owned());
            }
        }
    }
    out.extend(system.iter().map(|s| s.to_string()));
    out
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
    fn a_folder_without_the_file_adds_nothing_and_the_system_names_remain() {
        let d = tmp("empty");
        let c = candidates(None, &[d.clone(), PathBuf::from("/nonexistent/lib")], &["libX.so"], &["libX.so"]);
        assert_eq!(c, vec!["libX.so".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bundled_is_recognised_by_folder() {
        let dirs = vec![PathBuf::from("/opt/skyctl/lib")];
        assert!(is_bundled("/opt/skyctl/lib/libASICamera2.so", &dirs));
        assert!(!is_bundled("/usr/lib/aarch64-linux-gnu/libASICamera2.so.1", &dirs));
        assert!(!is_bundled("/opt/skyctl/library/libX.so", &dirs));
    }
}
