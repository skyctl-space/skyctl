//! The packages the helper may touch and the versions it may name (ADR 0098, decision 4): a fixed list of packages, a version that matches the Debian
//! grammar AND is listed by `apt-cache madison` (the signed index) or is the version of a kept installer whose recorded sha-256 still matches. Never a
//! path, a URL or a free word from the request.

use crate::error::{HelperError, Result};
use crate::sys::Ctx;
use std::time::Duration;

/// The packages of SkyCtl: the app, one package per vendor library (ADR 0090) and the colour sky picture (ADR 0089).
pub const PACKAGES: &[&str] = &["skyctl", "skyctl-driver-zwo", "skyctl-driver-toupcam", "skyctl-driver-qhy", "skyctl-driver-playerone", "skyctl-driver-svbony", "skyctl-sky-colour"];

pub fn is_package(p: &str) -> bool {
    PACKAGES.contains(&p)
}

/// The Debian version grammar, cut to what a release of SkyCtl uses: digits, letters, `.`, `+`, `~`, `-`, an optional epoch; it starts with a digit.
pub fn is_version(v: &str) -> bool {
    !v.is_empty() && v.len() <= 64 && v.as_bytes()[0].is_ascii_digit() && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'~' | b'-' | b':')) && !v.contains("..")
}

/// The version the app writes (`1.0.0-beta4`) as Debian writes it (`1.0.0~beta4-1`), and the other way.
pub fn deb_of_app(v: &str) -> String {
    match v.split_once('-') {
        Some((a, b)) if !b.chars().all(|c| c.is_ascii_digit()) => format!("{a}~{b}-1"),
        Some(_) => v.to_string(),
        None => format!("{v}-1"),
    }
}

pub fn app_of_deb(v: &str) -> String {
    let v = v.rsplit_once('-').map(|(a, rev)| if rev.chars().all(|c| c.is_ascii_digit()) { a } else { v }).unwrap_or(v);
    v.replace('~', "-")
}

/// `(package, version)` of every SkyCtl package that is installed.
pub fn installed(ctx: &Ctx) -> Vec<(String, String)> {
    let mut args = vec!["-W", "-f=${Package} ${Version} ${db:Status-Abbrev}\n"];
    args.extend(PACKAGES.iter().copied());
    let o = ctx.runner.run("dpkg-query", &args, Duration::from_secs(20));
    o.stdout
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let (p, v, st) = (it.next()?, it.next()?, it.next()?);
            // `ii`: installed and configured; `hi`: the same, held (a pinned set is still installed)
            (is_package(p) && (st.starts_with("ii") || st.starts_with("hi")) && is_version(v)).then(|| (p.to_string(), v.to_string()))
        })
        .collect()
}

/// The versions of one package the repository lists (`apt-cache madison`, from the lists the last `refresh` wrote).
pub fn madison(ctx: &Ctx, package: &str) -> Vec<String> {
    if !is_package(package) {
        return Vec::new();
    }
    let o = ctx.runner.run("apt-cache", &["madison", package], Duration::from_secs(20));
    o.stdout
        .lines()
        .filter(|l| !l.contains("/var/lib/dpkg"))
        .filter_map(|l| l.split('|').nth(1).map(|v| v.trim().to_string()))
        .filter(|v| is_version(v))
        .collect()
}

/// A target of an install: the package is on the list and the version is one the repository lists.
pub fn check_target(ctx: &Ctx, package: &str, version: &str) -> Result<()> {
    if !is_package(package) {
        return Err(HelperError::invalid("package", "not a package of SkyCtl"));
    }
    if !is_version(version) {
        return Err(HelperError::invalid("version", "not a version"));
    }
    if madison(ctx, package).iter().any(|v| v == version) {
        Ok(())
    } else {
        Err(HelperError::new("unknown_version", "the repository does not list that version"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_written_both_ways() {
        assert_eq!(deb_of_app("1.0.0-beta4"), "1.0.0~beta4-1");
        assert_eq!(deb_of_app("1.0.2"), "1.0.2-1");
        assert_eq!(app_of_deb("1.0.0~beta4-1"), "1.0.0-beta4");
        assert_eq!(app_of_deb("1.0.2-1"), "1.0.2");
    }

    #[test]
    fn only_the_debian_grammar_passes() {
        assert!(is_version("1.0.0~beta4-1") && is_version("0.30.1-1"));
        for bad in ["", "-1", "1.0 0", "1.0;rm", "1.0\n", "$(x)", "../1.0", "1..0", &"1".repeat(65)] {
            assert!(!is_version(bad), "{bad:?}");
        }
        assert!(is_package("skyctl-driver-zwo") && !is_package("openssh-server") && !is_package("skyctl; ls"));
    }
}
