//! The audit log (ADR 0067): who did what, kept apart from the journal.
//!
//! JSON lines, one file per local day (`YYYY-MM-DD.jsonl`, ADR 0031: the name is local, the `t` inside is UTC) in a folder on the internal disk,
//! 0600 inside a 0700 folder. Kept 90 days or 5 MB, the oldest day removed first (the day being written is never removed). Its own `seq`,
//! which survives a restart. Written from the HTTP side only, and the write is finished before the answer goes out. No secret is ever written:
//! callers pass none, and [`scrub`] removes the keys and values that look like one, as a second lock.

use serde::Serialize;
use serde_json::{json, Map, Value};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const KEEP_DAYS: i64 = 90;
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_LIMIT: usize = 1000;
pub const DEFAULT_LIMIT: usize = 200;

/// Who did it (never a secret): a session or a token by its id and label, or the open box.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Actor {
    pub kind: String,
    pub id: Option<String>,
    pub label: String,
    pub role: String,
}

struct Inner {
    seq: u64,
    since_prune: u32,
}

pub struct Audit {
    dir: PathBuf,
    epoch: String,
    inner: Mutex<Inner>,
}

#[derive(Debug)]
pub struct Page {
    pub epoch: String,
    pub head: u64,
    pub events: Vec<Value>,
    /// `(first_lost, last_lost)`: records after `since` that were aged out.
    pub gap: Option<(u64, u64)>,
    pub more: bool,
}

/// A key that must never be written: a secret, a hash, a code, a cookie.
fn secret_key(k: &str) -> bool {
    let k = k.to_ascii_lowercase();
    const EXACT: [&str; 14] = ["password", "new", "current", "hash", "secret", "token", "code", "cookie", "authorization", "ticket", "reset_code", "pairing_code", "phc", "set_cookie"];
    EXACT.contains(&k.as_str()) || ["_secret", "_hash", "_password", "_code", "_ticket", "_cookie"].iter().any(|s| k.ends_with(s))
}

/// Removes what looks like a secret from a record's detail: keys by name, and any text that starts like one of our tokens.
pub fn scrub(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| !secret_key(k));
            m.values_mut().for_each(scrub);
        }
        Value::Array(a) => a.iter_mut().for_each(scrub),
        Value::String(s) => {
            if s.starts_with("sk_") || s.contains("skyctl_session=") || s.starts_with("$argon2") {
                *s = "[removed]".to_string();
            }
        }
        _ => {}
    }
}

fn day_files(dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let mut v: Vec<(String, PathBuf, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let day = name.strip_suffix(".jsonl")?.to_string();
            chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").ok()?;
            Some((day, e.path(), e.metadata().map_or(0, |m| m.len())))
        })
        .collect();
    v.sort();
    v
}

fn last_seq(path: &Path) -> u64 {
    std::fs::read_to_string(path).ok().and_then(|t| t.lines().rev().find_map(|l| serde_json::from_str::<Value>(l).ok()?["seq"].as_u64())).unwrap_or(0)
}

impl Audit {
    /// Opens the log in `dir` (made if missing). The next `seq` continues after the last record on disk.
    pub fn open(dir: &Path) -> Audit {
        // a link where the folder should be is taken away (the link, not what it points at) and replaced by a real folder
        if std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
            let _ = std::fs::remove_file(dir);
        }
        let _ = std::fs::create_dir_all(dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        let files = day_files(dir);
        let seq = files.iter().rev().map(|f| last_seq(&f.1)).find(|s| *s > 0).unwrap_or(0);
        let epoch_file = dir.join("epoch");
        let epoch = match std::fs::read_to_string(&epoch_file) {
            Ok(e) if !e.trim().is_empty() => e.trim().to_string(),
            _ => {
                let e = crate::new_id("a_");
                let _ = crate::store::write_private(&epoch_file, e.as_bytes());
                e
            }
        };
        Audit { dir: dir.to_path_buf(), epoch, inner: Mutex::new(Inner { seq, since_prune: 1000 }) }
    }

    pub fn epoch(&self) -> &str {
        &self.epoch
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn head(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).seq
    }

    /// Appends one record now. Returns its seq (0 if the disk refused: the caller logs it, the request still goes on).
    pub fn append(&self, event: &str, actor: Option<&Actor>, address: Option<&str>, detail: Value) -> u64 {
        let now = chrono::Utc::now();
        let day = now.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        self.append_at(now, &day, event, actor, address, detail)
    }

    pub fn append_at(&self, t: chrono::DateTime<chrono::Utc>, day: &str, event: &str, actor: Option<&Actor>, address: Option<&str>, mut detail: Value) -> u64 {
        scrub(&mut detail);
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let seq = g.seq + 1;
        let line = json!({ "seq": seq, "t": t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": event, "actor": actor, "address": address, "detail": detail });
        let path = self.dir.join(format!("{day}.jsonl"));
        let mut o = std::fs::OpenOptions::new();
        o.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let ok = o.open(&path).and_then(|mut f| {
            f.write_all(format!("{line}\n").as_bytes())?;
            f.sync_data()
        });
        if ok.is_err() {
            return 0;
        }
        g.seq = seq;
        g.since_prune += 1;
        if g.since_prune >= 50 {
            g.since_prune = 0;
            self.prune(day);
        }
        seq
    }

    /// Removes days older than 90, then the oldest days while the folder holds more than 5 MB. The day being written stays.
    pub fn prune(&self, today: &str) {
        let Ok(today_date) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return };
        let mut files = day_files(&self.dir);
        files.retain(|(day, path, _)| {
            let old = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok_and(|d| (today_date - d).num_days() > KEEP_DAYS);
            if old {
                let _ = std::fs::remove_file(path);
            }
            !old
        });
        let mut total: u64 = files.iter().map(|f| f.2).sum();
        for (day, path, size) in &files {
            if total <= MAX_BYTES || day == today {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= size;
            }
        }
    }

    /// The records after `since`, oldest first.
    pub fn read(&self, since: u64, limit: usize) -> Page {
        let limit = limit.clamp(1, MAX_LIMIT);
        let head = self.head();
        let mut events = vec![];
        let mut oldest = None;
        let mut more = false;
        'files: for (_, path, _) in day_files(&self.dir) {
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            for l in text.lines() {
                let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
                let Some(seq) = v["seq"].as_u64() else { continue };
                oldest.get_or_insert(seq);
                if seq > since {
                    if events.len() >= limit {
                        more = true;
                        break 'files;
                    }
                    events.push(v);
                }
            }
        }
        let gap = oldest.filter(|o| since + 1 < *o && since < head).map(|o| (since + 1, o - 1));
        Page { epoch: self.epoch.clone(), head, events, gap, more }
    }
}

/// The record of a page as the API answers it (with the box id).
pub fn page_json(box_id: &str, p: &Page) -> Value {
    let gap = p.gap.map(|(a, b)| {
        let mut m = Map::new();
        m.insert("from".into(), json!(a));
        m.insert("to".into(), json!(b));
        m.insert("lost".into(), json!(b + 1 - a));
        m.insert("reason".into(), json!("aged_out"));
        Value::Object(m)
    });
    json!({ "box_id": box_id, "epoch": p.epoch, "head": p.head, "events": p.events, "gap": gap, "more": p.more })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-audit-{name}-{}-{}", std::process::id(), crate::new_id("")));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn actor() -> Actor {
        Actor { kind: "session".into(), id: Some("s_1".into()), label: "iPhone".into(), role: "device".into() }
    }

    #[test]
    fn records_are_numbered_kept_and_continue_after_a_restart() {
        let d = tmp("seq");
        let a = Audit::open(&d);
        assert_eq!(a.append("security.login", Some(&actor()), Some("10.0.0.2"), json!({ "remember": true })), 1);
        assert_eq!(a.append("request", None, None, json!({})), 2);
        let again = Audit::open(&d);
        assert_eq!(again.head(), 2);
        assert_eq!(again.append("x", None, None, json!({})), 3);
        assert_eq!(again.epoch(), a.epoch());
        let p = again.read(1, 10);
        assert_eq!(p.events.len(), 2);
        assert_eq!(p.events[0]["seq"], 2);
        assert_eq!(p.events[1]["event"], "x");
        assert!(p.gap.is_none() && !p.more);
        assert_eq!(p.head, 3);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_where_the_folder_or_a_day_file_should_be_leads_nowhere() {
        use std::os::unix::fs::PermissionsExt;
        let base = tmp("links");
        std::fs::create_dir_all(&base).unwrap();
        let victim = base.join("victim");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(victim.join("f"), "keep").unwrap();
        let d = base.join("audit");
        std::os::unix::fs::symlink(&victim, &d).unwrap();
        let a = Audit::open(&d);
        assert!(!std::fs::symlink_metadata(&d).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::metadata(&victim).unwrap().permissions().mode() & 0o777, 0o755, "the folder the link pointed at keeps its mode");
        assert_eq!(std::fs::read_to_string(victim.join("f")).unwrap(), "keep");
        // a day file that is a link is refused: the record is not written through it
        let target = base.join("target.txt");
        std::fs::write(&target, "keep").unwrap();
        let day = chrono::Utc::now().with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        std::os::unix::fs::symlink(&target, d.join(format!("{day}.jsonl"))).unwrap();
        assert_eq!(a.append("e", None, None, json!({})), 0);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
    }

    #[test]
    fn the_files_are_private() {
        let d = tmp("mode");
        let a = Audit::open(&d);
        a.append("e", None, None, json!({}));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
            for (_, p, _) in day_files(&d) {
                assert_eq!(std::fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
            }
        }
    }

    #[test]
    fn no_secret_is_ever_written() {
        let d = tmp("scrub");
        let a = Audit::open(&d);
        a.append(
            "e",
            None,
            None,
            json!({ "password": "hunter2hunter2", "new": "x", "current": "y", "reset_code": "ABCD", "token": "sk_d_abc", "note": "sk_d_leaked", "nested": { "cookie": "c", "session_secret": "s", "ok": 1 },
                    "list": ["$argon2id$v=19$m=1", "fine"], "token_id": "t_1", "label": "my phone" }),
        );
        let text = std::fs::read_to_string(&day_files(&d)[0].1).unwrap();
        for bad in ["hunter2", "ABCD", "sk_d_", "argon2", "\"c\"", "session_secret"] {
            assert!(!text.contains(bad), "{bad} is in the audit log: {text}");
        }
        assert!(text.contains("t_1") && text.contains("my phone") && text.contains("fine"));
    }

    #[test]
    fn days_older_than_ninety_go_and_so_do_the_oldest_over_five_megabytes() {
        let d = tmp("prune");
        let a = Audit::open(&d);
        let now = chrono::Utc::now();
        a.append_at(now, "2026-01-01", "old", None, None, json!({}));
        a.append_at(now, "2026-09-30", "mid", None, None, json!({}));
        a.prune("2026-12-15");
        let names: Vec<String> = day_files(&d).into_iter().map(|f| f.0).collect();
        assert_eq!(names, vec!["2026-09-30".to_string()], "2026-09-30 is 76 days old: kept; 2026-01-01 is not");
        // size: write one big old day and a small current one
        std::fs::write(d.join("2026-12-01.jsonl"), vec![b'x'; (MAX_BYTES + 10) as usize]).unwrap();
        a.append_at(now, "2026-12-15", "new", None, None, json!({}));
        a.prune("2026-12-15");
        let names: Vec<String> = day_files(&d).into_iter().map(|f| f.0).collect();
        assert!(!names.contains(&"2026-09-30".to_string()) && !names.contains(&"2026-12-01".to_string()), "{names:?}");
        assert!(names.contains(&"2026-12-15".to_string()), "the day being written stays");
    }

    #[test]
    fn a_reader_that_is_behind_the_oldest_record_is_told_of_the_gap() {
        let d = tmp("gap");
        let a = Audit::open(&d);
        let now = chrono::Utc::now();
        a.append_at(now, "2026-12-01", "a", None, None, json!({}));
        a.append_at(now, "2026-12-02", "b", None, None, json!({}));
        a.append_at(now, "2026-12-03", "c", None, None, json!({}));
        std::fs::remove_file(d.join("2026-12-01.jsonl")).unwrap();
        let p = a.read(0, 10);
        assert_eq!(p.gap, Some((1, 1)));
        assert_eq!(p.events.len(), 2);
        let p = a.read(1, 1);
        assert!(p.gap.is_none() && p.more && p.events.len() == 1);
    }
}
