//! The installers kept on the computer so going back works with no internet in the field (ADR 0098, decision 6 step 2 and the owner's answer of
//! 2026-12-29): the last three versions of the app that ran and every version marked good, about 27 MB each. `apt-get download` fetches a package from the
//! signed repository (apt checks it); the sha-256 of the file is recorded then and checked again before the file is ever installed, so a file changed on the
//! disk is never used. The colour sky picture (83 MB, rarely changed) is not kept.

use crate::error::Result;
use crate::pkgs::PACKAGES;
use crate::settings::sha_file;
use crate::sys::{Ctx, Paths};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

/// The app versions whose installers are kept besides the ones marked good.
pub const KEEP_LAST: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub package: String,
    pub version: String,
    /// the app version whose set this belongs to
    pub with: String,
    pub file: String,
    pub sha256: String,
    pub at: String,
}

fn index_path(paths: &Paths) -> PathBuf {
    paths.keep_dir().join("index.json")
}

pub fn load(paths: &Paths) -> Vec<Kept> {
    let v: Value = std::fs::read_to_string(index_path(paths)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    v["files"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    Some(Kept {
                        package: e["package"].as_str()?.into(),
                        version: e["version"].as_str()?.into(),
                        with: e["with"].as_str()?.into(),
                        file: e["file"].as_str()?.into(),
                        sha256: e["sha256"].as_str()?.into(),
                        at: e["at"].as_str().unwrap_or_default().into(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn save(paths: &Paths, v: &[Kept]) -> Result<()> {
    let files: Vec<Value> = v.iter().map(|k| json!({"package": k.package, "version": k.version, "with": k.with, "file": k.file, "sha256": k.sha256, "at": k.at})).collect();
    crate::sys::write_atomic_owned(&index_path(paths), &json!({"v": 1, "files": files}).to_string(), 0o600, None)?;
    Ok(())
}

/// The path of a kept installer, only when its file still has the sha-256 recorded when it was downloaded.
pub fn kept_path(paths: &Paths, package: &str, version: &str) -> Option<PathBuf> {
    let k = load(paths).into_iter().find(|k| k.package == package && k.version == version)?;
    // a name from the index is not trusted either: one plain file name
    if k.file.contains('/') || k.file.starts_with('.') {
        return None;
    }
    let p = paths.keep_dir().join(&k.file);
    let md = std::fs::symlink_metadata(&p).ok()?;
    (md.is_file() && sha_file(&p).ok().as_deref() == Some(k.sha256.as_str())).then_some(p)
}

/// Downloads the installers of the set that is running now (the app and its driver packages, not the colour picture) unless they are kept already.
/// Never fatal: offline, the install can still go on (going back to this set then depends on what was kept before).
pub fn keep_set(ctx: &Ctx, set: &[(String, String)]) -> Result<()> {
    let app = set.iter().find(|(p, _)| p == "skyctl").map(|(_, v)| v.clone());
    let Some(app) = app else { return Ok(()) };
    std::fs::create_dir_all(ctx.paths.keep_dir())?;
    let mut idx = load(&ctx.paths);
    for (p, v) in set {
        if p == "skyctl-sky-colour" || !PACKAGES.contains(&p.as_str()) {
            continue;
        }
        if kept_path(&ctx.paths, p, v).is_some() {
            continue;
        }
        let spec = format!("{p}={v}");
        let before: std::collections::BTreeSet<String> = deb_files(&ctx.paths);
        let o = ctx.runner.run_in(&ctx.paths.keep_dir(), "apt-get", &["download", "-o", "Acquire::Retries=0", "-o", "Acquire::http::Timeout=30", "-o", "Acquire::https::Timeout=30", &spec], Duration::from_secs(600));
        if !o.ok() {
            ctx.say(&format!("could not keep {spec} (offline or not in the lists): the install goes on"));
            continue;
        }
        let new = deb_files(&ctx.paths).into_iter().find(|f| !before.contains(f) && f.starts_with(&format!("{p}_")));
        let Some(file) = new else { continue };
        let path = ctx.paths.keep_dir().join(&file);
        if let Ok(sha) = sha_file(&path) {
            idx.retain(|k| !(k.package == *p && k.version == *v));
            idx.push(Kept { package: p.clone(), version: v.clone(), with: app.clone(), file, sha256: sha, at: crate::settings::stamp() });
        }
    }
    save(&ctx.paths, &idx)?;
    Ok(())
}

fn deb_files(paths: &Paths) -> std::collections::BTreeSet<String> {
    std::fs::read_dir(paths.keep_dir()).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".deb")).collect()).unwrap_or_default()
}

/// Keeps the last [`KEEP_LAST`] app versions (by when they were kept) and every version in `good` (Debian versions), with the driver files that belong to
/// them; deletes the rest and any file the index does not list.
pub fn prune(ctx: &Ctx, good: &[String]) -> Result<()> {
    let mut idx = load(&ctx.paths);
    let mut apps: Vec<(String, String)> = idx.iter().filter(|k| k.package == "skyctl").map(|k| (k.at.clone(), k.version.clone())).collect();
    apps.sort();
    let recent: Vec<String> = apps.iter().rev().take(KEEP_LAST).map(|(_, v)| v.clone()).collect();
    let wanted = |with: &str| recent.iter().any(|r| r == with) || good.iter().any(|g| g == with);
    let (keep, drop): (Vec<Kept>, Vec<Kept>) = idx.drain(..).partition(|k| wanted(&k.with));
    for k in &drop {
        if !k.file.contains('/') {
            let _ = std::fs::remove_file(ctx.paths.keep_dir().join(&k.file));
        }
    }
    // a file nobody lists (an interrupted download) goes too
    let listed: std::collections::BTreeSet<&str> = keep.iter().map(|k| k.file.as_str()).collect();
    for f in deb_files(&ctx.paths) {
        if !listed.contains(f.as_str()) {
            let _ = std::fs::remove_file(ctx.paths.keep_dir().join(f));
        }
    }
    save(&ctx.paths, &keep)?;
    ctx.say(&format!("kept installers: {} files for {} versions", keep.len(), keep.iter().filter(|k| k.package == "skyctl").count()));
    Ok(())
}

/// What the app may know: which app versions have a kept installer (the file names and hashes stay with root).
pub fn versions_kept(paths: &Paths) -> Vec<String> {
    let mut v: Vec<String> = load(paths).into_iter().filter(|k| k.package == "skyctl" && kept_path(paths, &k.package, &k.version).is_some()).map(|k| k.version).collect();
    v.sort();
    v.dedup();
    v
}
