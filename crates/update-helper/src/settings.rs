//! The copies of the settings (ADR 0098, decision 6 step 1 and decision 7). Before every install the helper copies the app's state folder (without the
//! recordings, the logs, the update history and the big caches) into `/var/lib/skyctl-updates/settings/<version>-<time>/`, named after the version being
//! LEFT, root's and closed (0700). Going back puts back the newest copy named after the version going back to (the one taken when that version was left), or
//! keeps today's files. A manifest of names, sizes and hashes (and, for `skyctl.json`, one hash per section) is also written where the app can read it
//! (`copies.json`: no contents), so the page can say what going back would undo.

use crate::error::{HelperError, Result};
use crate::sys::{Ctx, Paths};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Folders of the state folder that are never copied: recordings (`captures`), logs, the update history (outside every copy, so a restore never loses a
/// note), and what is big and can be fetched again.
pub const SKIP: &[&str] = &["captures", "logs", "updates", "sky", "cache", "tmp"];
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;
const MAX_DEPTH: usize = 8;
/// The copies kept: the newest of them (an install makes one each time).
pub const KEEP_COPIES: usize = 20;

pub fn sha_file(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `20261230T031500Z`, from the clock (UTC; no time library in the helper).
pub fn stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    stamp_of(secs)
}

pub fn stamp_of(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn safe_version(v: &str) -> String {
    v.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '~' | '+') { c } else { '_' }).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct CopyInfo {
    pub name: String,
    pub version: String,
    pub taken_at: String,
}

fn sections(text: &str) -> Option<Map<String, Value>> {
    let v: Value = serde_json::from_str(text).ok()?;
    let o = v.as_object()?;
    Some(o.iter().map(|(k, v)| (k.clone(), Value::String(hex(&Sha256::digest(v.to_string().as_bytes()))))).collect())
}

struct Walk<'a> {
    files: Vec<(PathBuf, u64)>,
    total: u64,
    root: &'a Path,
}

fn walk(w: &mut Walk, dir: &Path, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(()) };
    let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let rel = p.strip_prefix(w.root).unwrap_or(&p).to_path_buf();
        let top = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
        if depth == 0 && SKIP.contains(&top.as_str()) {
            continue;
        }
        let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            walk(w, &p, depth + 1)?;
        } else if md.is_file() && md.len() <= MAX_FILE && md.nlink() == 1 {
            w.total += md.len();
            if w.total > MAX_TOTAL {
                return Err(HelperError::new("settings_too_big", "the settings folder is too large to copy"));
            }
            w.files.push((rel, md.len()));
        }
    }
    Ok(())
}

/// Copies the settings of the version being left. Returns the copy's name. A state folder that does not exist is an empty copy (a new box).
pub fn take_copy(ctx: &Ctx, version_left: &str) -> Result<String> {
    let src = ctx.paths.app_state();
    let name = format!("{}-{}", safe_version(version_left), stamp());
    let dest = ctx.paths.settings_dir().join(&name);
    std::fs::create_dir_all(&dest)?;
    std::fs::set_permissions(ctx.paths.state_dir(), std::fs::Permissions::from_mode(0o755)).ok();
    std::fs::set_permissions(ctx.paths.settings_dir(), std::fs::Permissions::from_mode(0o700))?;
    std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o700))?;
    let mut w = Walk { files: Vec::new(), total: 0, root: &src };
    walk(&mut w, &src, 0)?;
    let mut files = Map::new();
    for (rel, size) in &w.files {
        let from = src.join(rel);
        let to = dest.join("files").join(rel);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        // a file that vanished or changed while we read is skipped: the copy is of what could be read
        if std::fs::copy(&from, &to).is_err() {
            continue;
        }
        let sha = sha_file(&to)?;
        let mut entry = json!({"size": size, "sha256": sha});
        if rel.as_os_str() == "skyctl.json" {
            if let Some(s) = std::fs::read_to_string(&to).ok().as_deref().and_then(sections) {
                entry["sections"] = Value::Object(s);
            }
        }
        files.insert(rel.to_string_lossy().to_string(), entry);
    }
    let manifest = json!({"version": version_left, "taken_at": stamp(), "files": files});
    std::fs::write(dest.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap_or_default())?;
    prune(ctx)?;
    write_index(ctx)?;
    ctx.say(&format!("settings copied to {name} ({} files)", files.len()));
    Ok(name)
}

pub fn list(paths: &Paths) -> Vec<CopyInfo> {
    let Ok(rd) = std::fs::read_dir(paths.settings_dir()) else { return Vec::new() };
    let mut v: Vec<CopyInfo> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let m: Value = serde_json::from_str(&std::fs::read_to_string(e.path().join("manifest.json")).ok()?).ok()?;
            Some(CopyInfo { name, version: m["version"].as_str()?.to_string(), taken_at: m["taken_at"].as_str()?.to_string() })
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

fn prune(ctx: &Ctx) -> Result<()> {
    let all = list(&ctx.paths);
    if all.len() > KEEP_COPIES {
        let mut by_time = all;
        by_time.sort_by(|a, b| a.taken_at.cmp(&b.taken_at));
        let n = by_time.len() - KEEP_COPIES;
        for c in by_time.iter().take(n) {
            let _ = std::fs::remove_dir_all(ctx.paths.settings_dir().join(&c.name));
        }
    }
    Ok(())
}

/// `copies.json`: for each copy its version, time and the manifest's files (names, sizes, hashes), world-readable, no contents.
pub fn write_index(ctx: &Ctx) -> Result<()> {
    let mut out = Vec::new();
    for c in list(&ctx.paths) {
        let m: Value = std::fs::read_to_string(ctx.paths.settings_dir().join(&c.name).join("manifest.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        out.push(json!({"name": c.name, "version": c.version, "taken_at": c.taken_at, "files": m["files"]}));
    }
    let kept = crate::keep::versions_kept(&ctx.paths);
    let text = serde_json::to_string(&json!({"v": 1, "copies": out, "kept": kept})).unwrap_or_default();
    crate::sys::write_atomic_owned(&ctx.paths.copies_index(), &text, 0o644, None)?;
    Ok(())
}

/// The newest copy that was taken when `version` was left, if any.
pub fn newest_of(paths: &Paths, version: &str) -> Option<CopyInfo> {
    list(paths).into_iter().filter(|c| c.version == version).max_by(|a, b| a.taken_at.cmp(&b.taken_at).then(a.name.cmp(&b.name)))
}

/// Puts a copy back into the state folder: file by file, checked against the manifest's hash, written by a temporary name and a rename, given to the app's
/// account. Nothing that is not in the copy is touched. Returns the number of files put back.
pub fn restore(ctx: &Ctx, copy: &CopyInfo) -> Result<usize> {
    let dir = ctx.paths.settings_dir().join(&copy.name);
    let m: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json"))?).map_err(|_| HelperError::new("copy_unreadable", "the copy's manifest cannot be read"))?;
    let files = m["files"].as_object().ok_or_else(|| HelperError::new("copy_unreadable", "the copy has no file list"))?;
    let dest_root = ctx.paths.app_state();
    let mut n = 0;
    for (rel, entry) in files {
        let relp = Path::new(rel);
        // a name from the manifest is still never trusted: no absolute path, no `..`
        if relp.is_absolute() || relp.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            return Err(HelperError::new("copy_unreadable", "the copy lists a path outside its folder"));
        }
        let from = dir.join("files").join(relp);
        let want = entry["sha256"].as_str().unwrap_or_default();
        if sha_file(&from).map(|s| s != want).unwrap_or(true) {
            return Err(HelperError::new("copy_unreadable", "a file of the copy does not match its recorded hash"));
        }
        let to = dest_root.join(relp);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
            if let Some(uid) = ctx.owner {
                let _ = std::os::unix::fs::chown(d, Some(uid), None);
            }
        }
        // never through a link planted in the app's folder
        if std::fs::symlink_metadata(&to).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            std::fs::remove_file(&to)?;
        }
        let tmp = to.with_extension("restoring");
        std::fs::copy(&from, &tmp)?;
        if let Some(uid) = ctx.owner {
            std::os::unix::fs::chown(&tmp, Some(uid), None)?;
        }
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        std::fs::rename(&tmp, &to)?;
        n += 1;
    }
    ctx.say(&format!("settings put back from {} ({n} files)", copy.name));
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stamp_is_utc_and_sortable() {
        assert_eq!(stamp_of(0), "19700101T000000Z");
        assert_eq!(stamp_of(1_798_600_000), "20261230T030640Z");
        assert!(stamp_of(1_798_600_001) > stamp_of(1_798_600_000));
        assert_eq!(stamp_of(951_782_400), "20000229T000000Z");
    }
}
