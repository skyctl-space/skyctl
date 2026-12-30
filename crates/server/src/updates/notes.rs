//! The release notes the page shows (ADR 0098, decision 9): the two parts a note starts with, `## In short` and `## Before you update`, read from the
//! files the package installs (`/usr/share/doc/skyctl/release-notes/v<version>.md`). Shown as text only (ADR 0070): the page never interprets them.

use super::version::Ver;
use std::path::Path;

pub const DEFAULT_DIR: &str = "/usr/share/doc/skyctl/release-notes";
const MAX_FILE: u64 = 256 * 1024;
const MAX_PART: usize = 1200;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Notes {
    pub in_short: String,
    pub before: String,
}

fn text_only(lines: &[&str]) -> String {
    let t: String = lines.join("\n").trim().chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    t.chars().take(MAX_PART).collect()
}

/// The two parts of a note's text (an empty string when a part is missing).
pub fn parts(text: &str) -> Notes {
    let mut cur: Option<&str> = None;
    let (mut short, mut before): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            cur = Some(h.trim());
            continue;
        }
        match cur {
            Some("In short") => short.push(line),
            Some("Before you update") => before.push(line),
            _ => {}
        }
    }
    Notes { in_short: text_only(&short), before: text_only(&before) }
}

/// The versions that have a note in `dir`.
pub fn list(dir: &Path) -> Vec<Ver> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".md")).and_then(|n| n.strip_prefix('v')).and_then(Ver::parse)).collect()
}

/// The note of one version, when there is one (a regular file of a sane size, never a link).
pub fn read(dir: &Path, v: &Ver) -> Option<Notes> {
    let p = dir.join(format!("v{v}.md"));
    let m = std::fs::symlink_metadata(&p).ok()?;
    if !m.is_file() || m.len() > MAX_FILE {
        return None;
    }
    Some(parts(&std::fs::read_to_string(&p).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_two_parts_and_nothing_else() {
        let n = parts("# SkyCtl 1.0.1\n\n## In short\n\nFlip fix.\nOne more.\n\n## Before you update\n\nBack up.\n\n## Files\n\n- x\n");
        assert_eq!(n.in_short, "Flip fix.\nOne more.");
        assert_eq!(n.before, "Back up.");
        assert_eq!(parts("# x\n\n## Files\n\n- x"), Notes::default());
    }

    #[test]
    fn control_characters_are_dropped_and_the_text_is_cut() {
        let n = parts(&format!("## In short\n\na\u{1b}[31mb {}\n", "x".repeat(3000)));
        assert!(n.in_short.starts_with("a[31mb"));
        assert_eq!(n.in_short.chars().count(), MAX_PART);
    }

    #[test]
    fn lists_and_reads_a_folder() {
        let d = std::env::temp_dir().join(format!("skyctl-notes-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("v1.0.0-beta5.md"), "## In short\n\nok\n").unwrap();
        std::fs::write(d.join("README.md"), "x").unwrap();
        std::fs::write(d.join("v9.md"), "x").unwrap();
        let l = list(&d);
        assert_eq!(l.len(), 1);
        assert_eq!(read(&d, &l[0]).unwrap().in_short, "ok");
        assert!(read(&d, &Ver::parse("1.0.0").unwrap()).is_none());
        std::fs::remove_dir_all(&d).ok();
    }
}
