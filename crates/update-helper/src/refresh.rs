//! `refresh`: `apt-get update` for the SkyCtl source alone (ADR 0098, decision 5). apt checks the signature of `InRelease` as for any update; the app then reads
//! the versions without root. `apt-get update` EXITS 0 WHEN OFFLINE (it prints warnings), so the outcome is read from its output.

use crate::error::{HelperError, Result};
use crate::model::Request;
use crate::sys::{Ctx, Lock};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

/// Hosts the SkyCtl apt source has had (the address moved twice, docs/guide/updating.md).
const HOSTS: &[&str] = &["apt.skyctl.app", "skyctl.space/skyctl", "skyctl-space.github.io/skyctl"];

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Online,
    Offline,
    /// the repository's signature did not check
    Signature,
    Failed,
}

/// What apt said, in words: the network is down (names do not resolve, nothing connects, a fetch failed), the signature is bad, or it went well.
pub fn classify(code: i32, timed_out: bool, text: &str) -> Outcome {
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    if has(&["NO_PUBKEY", "BADSIG", "EXPKEYSIG", "REVKEYSIG", "signatures were invalid", "is not signed", "The following signatures couldn't be verified"]) {
        return Outcome::Signature;
    }
    if timed_out || has(&["Could not resolve", "Temporary failure resolving", "Network is unreachable", "Connection timed out", "Could not connect", "Failed to connect", "Unable to connect", "Connection failed", "W: Failed to fetch", "Err:"]) {
        return Outcome::Offline;
    }
    if code != 0 {
        return Outcome::Failed;
    }
    Outcome::Online
}

/// The apt source file of SkyCtl: the first file of `sources.list.d` that names the repository (a `.list` line or a `.sources` stanza).
pub fn find_source(dir: &std::path::Path) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("list" | "sources"))).collect();
    files.sort();
    files.into_iter().find(|p| {
        std::fs::metadata(p).map(|m| m.is_file() && m.len() < 64 * 1024).unwrap_or(false)
            && std::fs::read_to_string(p).map(|t| t.lines().any(|l| !l.trim_start().starts_with('#') && HOSTS.iter().any(|h| l.contains(h)))).unwrap_or(false)
    })
}

pub fn refresh(ctx: &Ctx, req: Option<&Request>) -> Result<Value> {
    req.ok_or_else(|| HelperError::new("no_request", "there is no request"))?;
    let _one = Lock::take(&ctx.paths)?;
    let src = find_source(&ctx.paths.apt_sources()).ok_or_else(|| HelperError::new("no_source", "this computer has no SkyCtl apt source"))?;
    // a folder of our own that holds a copy of that one file: apt then reads it and no other source, whatever the file's format
    let dir = ctx.paths.state_dir().join("source");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("list");
    std::fs::copy(&src, dir.join(format!("skyctl.{ext}")))?;
    let dir_opt = format!("Dir::Etc::sourceparts={}", dir.display());
    let out = ctx.runner.run(
        "apt-get",
        &["update", "-o", "Dir::Etc::sourcelist=/dev/null", "-o", &dir_opt, "-o", "APT::Get::List-Cleanup=0", "-o", "Acquire::Retries=0", "-o", "Acquire::http::Timeout=15", "-o", "Acquire::https::Timeout=15", "-o", "Acquire::ForceIPv4=false"],
        Duration::from_secs(90),
    );
    let _ = std::fs::remove_dir_all(&dir);
    let text = out.text();
    let outcome = classify(out.status, out.timed_out, &text);
    ctx.say(&format!("refresh: {outcome:?}"));
    match outcome {
        Outcome::Online => Ok(json!({"ok": true, "result": "online"})),
        Outcome::Offline => Ok(json!({"ok": true, "result": "offline"})),
        Outcome::Signature => Err(HelperError::new("bad_signature", "apt could not check the repository's signature")),
        Outcome::Failed => Err(HelperError::new("apt_failed", "apt-get update failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_outcome_from_the_output_not_the_exit_code() {
        let online = "Hit:1 https://apt.skyctl.app stable InRelease\nReading package lists...\n";
        assert_eq!(classify(0, false, online), Outcome::Online);
        // offline apt-get update exits 0 and says so in warnings
        let offline = "Err:1 https://apt.skyctl.app stable InRelease\n  Temporary failure resolving 'apt.skyctl.app'\nReading package lists...\nW: Failed to fetch https://apt.skyctl.app/dists/stable/InRelease  Temporary failure resolving 'apt.skyctl.app'\nW: Some index files failed to download.\n";
        assert_eq!(classify(0, false, offline), Outcome::Offline);
        assert_eq!(classify(100, false, "E: Could not resolve 'apt.skyctl.app'"), Outcome::Offline);
        assert_eq!(classify(-1, true, ""), Outcome::Offline);
        assert_eq!(classify(100, false, "W: GPG error: https://apt.skyctl.app stable InRelease: The following signatures couldn't be verified because the public key is not available: NO_PUBKEY ABCD"), Outcome::Signature);
        assert_eq!(classify(100, false, "E: something else broke"), Outcome::Failed);
    }

    #[test]
    fn finds_the_skyctl_source_among_others_and_ignores_comments() {
        let d = std::env::temp_dir().join(format!("skyctl-upd-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a-other.list"), "deb http://deb.debian.org/debian stable main\n").unwrap();
        std::fs::write(d.join("b-comment.list"), "# deb https://apt.skyctl.app stable main\n").unwrap();
        assert!(find_source(&d).is_none());
        std::fs::write(d.join("skyctl.list"), "deb [signed-by=/usr/share/keyrings/k.gpg] https://apt.skyctl.app stable main\n").unwrap();
        assert_eq!(find_source(&d).unwrap().file_name().unwrap(), "skyctl.list");
        std::fs::remove_dir_all(&d).ok();
    }
}
