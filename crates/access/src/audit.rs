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
/// The `security.*` records (sign-ins, passwords, pairing, tokens, resets) live in a folder of their own with their own quota, so that no flood of
/// ordinary requests can push them out of the day (review 3 of #507, F2). The two together stay within [`MAX_BYTES`].
pub const SECURITY_BYTES: u64 = 2 * 1024 * 1024;
/// Allowed `request` records written per actor per window; the rest are counted and summed up in the first record of the next window.
pub const ALLOWED_PER_WINDOW: u32 = 30;
/// One day keeps at most this much, in parts of [`PART_BYTES`]; when it is full the OLDEST part of that day goes. A flood therefore rewrites its
/// own day and never reaches the days before it (review of #507, M4).
pub const DAY_BYTES: u64 = 1024 * 1024;
pub const PART_BYTES: u64 = 256 * 1024;
/// A refusal or a failed sign-in of the same actor and address, with the same event and status, is written ONCE per this long, whatever the path or
/// the count; the first one after the window says how many were left out. So a device cannot wash the day away by asking for forbidden things
/// (alternating two paths changes nothing), and the log stays small under any flood.
pub const REPEAT_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);
const RECENT_MAX: usize = 1024;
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

struct Window {
    start: std::time::Instant,
    written: u32,
    left_out: u64,
}

struct Inner {
    seq: u64,
    since_prune: u32,
    recent: std::collections::HashMap<String, Window>,
}

pub struct Audit {
    dir: PathBuf,
    sec_dir: PathBuf,
    epoch: String,
    inner: Mutex<Inner>,
    repeat_window: std::time::Duration,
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

/// `YYYY-MM-DD.jsonl` is a day's newest part; `YYYY-MM-DD.N.jsonl` its older ones (N counts up). Oldest first.
fn day_files(dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let mut v: Vec<(String, u32, PathBuf, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".jsonl")?;
            let (day, n) = match stem.split_once('.') {
                Some((d, n)) => (d.to_string(), n.parse::<u32>().ok()?),
                None => (stem.to_string(), u32::MAX),
            };
            chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").ok()?;
            Some((day, n, e.path(), e.metadata().map_or(0, |m| m.len())))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(d, _, p, n)| (d, p, n)).collect()
}

/// The seq at the start of a line (`{"seq":41,`), without parsing the line.
fn quick_seq(line: &str) -> Option<u64> {
    let rest = line.strip_prefix("{\"seq\":")?;
    rest.split(',').next()?.parse().ok()
}

fn last_seq(path: &Path) -> u64 {
    std::fs::read_to_string(path).ok().and_then(|t| t.lines().rev().find_map(quick_seq)).unwrap_or(0)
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
        let sec_dir = dir.join("security");
        if std::fs::symlink_metadata(&sec_dir).is_ok_and(|m| m.file_type().is_symlink()) {
            let _ = std::fs::remove_file(&sec_dir);
        }
        let _ = std::fs::create_dir_all(&sec_dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&sec_dir, std::fs::Permissions::from_mode(0o700));
        }
        let newest = |d: &Path| day_files(d).iter().rev().map(|f| last_seq(&f.1)).find(|s| *s > 0).unwrap_or(0);
        let seq = newest(dir).max(newest(&sec_dir));
        let epoch_file = dir.join("epoch");
        let epoch = match std::fs::read_to_string(&epoch_file) {
            Ok(e) if !e.trim().is_empty() => e.trim().to_string(),
            _ => {
                let e = crate::new_id("a_");
                let _ = crate::store::write_private(&epoch_file, e.as_bytes());
                e
            }
        };
        Audit { dir: dir.to_path_buf(), sec_dir, epoch, repeat_window: REPEAT_WINDOW, inner: Mutex::new(Inner { seq, since_prune: 1000, recent: Default::default() }) }
    }

    /// For tests: a window of another length.
    pub fn with_repeat_window(mut self, w: std::time::Duration) -> Audit {
        self.repeat_window = w;
        self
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
    ///
    /// Two kinds of record are rationed per actor (an actor is a session or token id; with none, the client's address, an IPv6 one as its /64) so that
    /// nobody can wash a day away: a refusal or a failed sign-in is written once per window, and an allowed `request` [`ALLOWED_PER_WINDOW`] times;
    /// the first record of the next window says how many were left out. Everything else (`security.*` changes) is always written.
    pub fn append(&self, event: &str, actor: Option<&Actor>, address: Option<&str>, mut detail: Value) -> u64 {
        let status = detail["status"].as_u64().unwrap_or(0);
        let refusal = (event == "request" && status >= 400) || event == "security.login_failed" || event == "security.pair_failed";
        let allowed = event == "request" && status < 400;
        if refusal || allowed {
            let who = match actor {
                Some(a) => format!("a:{}", a.id.clone().unwrap_or_else(|| format!("{}:{}", a.kind, a.label))),
                None => format!("ip:{}", crate::ratelimit::key_of(address.unwrap_or(""))),
            };
            let (key, limit) = if refusal { (format!("refuse|{event}|{who}|{status}"), 1) } else { (format!("allow|{who}"), ALLOWED_PER_WINDOW) };
            let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            let now = std::time::Instant::now();
            if g.recent.len() >= RECENT_MAX && !g.recent.contains_key(&key) {
                // the oldest window goes, not the whole table
                if let Some(old) = g.recent.iter().min_by_key(|(_, w)| w.start).map(|(k, _)| k.clone()) {
                    g.recent.remove(&old);
                }
            }
            let w = g.recent.entry(key).or_insert(Window { start: now, written: 0, left_out: 0 });
            if w.start.elapsed() >= self.repeat_window {
                if w.left_out > 0 {
                    if let Some(o) = detail.as_object_mut() {
                        o.insert("repeats_left_out_before".into(), json!(w.left_out));
                    }
                }
                *w = Window { start: now, written: 0, left_out: 0 };
            }
            if w.written >= limit {
                w.left_out += 1;
                return g.seq;
            }
            w.written += 1;
        }
        let now = chrono::Utc::now();
        let day = now.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        self.append_at(now, &day, event, actor, address, detail)
    }

    #[cfg(test)]
    pub fn recent_len(&self) -> usize {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).recent.len()
    }

    pub fn append_at(&self, t: chrono::DateTime<chrono::Utc>, day: &str, event: &str, actor: Option<&Actor>, address: Option<&str>, mut detail: Value) -> u64 {
        scrub(&mut detail);
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let seq = g.seq + 1;
        let rest = json!({ "t": t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": event, "actor": actor, "address": address, "detail": detail }).to_string();
        // the seq is written first, so a reader can skip lines without parsing them
        let line = format!("{{\"seq\":{seq},{}", &rest[1..]);
        let lane = if event.starts_with("security.") { &self.sec_dir } else { &self.dir };
        let path = lane.join(format!("{day}.jsonl"));
        self.roll(lane, &path, day);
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

    /// A day's newest file that has reached [`PART_BYTES`] becomes an older part and a new one starts; a day over [`DAY_BYTES`] loses its oldest parts.
    fn roll(&self, lane: &Path, path: &Path, day: &str) {
        if std::fs::symlink_metadata(path).map_or(0, |m| m.len()) < PART_BYTES {
            return;
        }
        let next = day_files(lane)
            .iter()
            .filter(|(d, _, _)| d == day)
            .filter_map(|(_, p, _)| p.file_name()?.to_str()?.strip_suffix(".jsonl")?.split_once('.')?.1.parse::<u32>().ok())
            .max()
            .map_or(1, |n| n + 1);
        let _ = std::fs::rename(path, lane.join(format!("{day}.{next}.jsonl")));
        let mut mine: Vec<(PathBuf, u64)> = day_files(lane).into_iter().filter(|(d, _, _)| d == day).map(|(_, p, n)| (p, n)).collect();
        let mut total: u64 = mine.iter().map(|f| f.1).sum();
        while total > DAY_BYTES && mine.len() > 1 {
            let (p, n) = mine.remove(0);
            if std::fs::remove_file(&p).is_ok() {
                total -= n;
            }
        }
    }

    /// Removes days older than 90, then the oldest days while a lane holds more than its share of 5 MB. The day being written stays.
    pub fn prune(&self, today: &str) {
        Self::prune_lane(&self.dir, today, MAX_BYTES - SECURITY_BYTES);
        Self::prune_lane(&self.sec_dir, today, SECURITY_BYTES);
    }

    fn prune_lane(dir: &Path, today: &str, cap: u64) {
        let Ok(today_date) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return };
        let mut files = day_files(dir);
        files.retain(|(day, path, _)| {
            let old = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok_and(|d| (today_date - d).num_days() > KEEP_DAYS);
            if old {
                let _ = std::fs::remove_file(path);
            }
            !old
        });
        let mut total: u64 = files.iter().map(|f| f.2).sum();
        for (day, path, size) in &files {
            if total <= cap || day == today {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= size;
            }
        }
    }

    /// The records after `since`, oldest first (the two lanes merged by seq).
    pub fn read(&self, since: u64, limit: usize) -> Page {
        let limit = limit.clamp(1, MAX_LIMIT);
        let head = self.head();
        let mut found: Vec<(u64, String)> = vec![];
        let mut oldest: Option<u64> = None;
        for lane in [&self.dir, &self.sec_dir] {
            for (_, path, _) in day_files(lane) {
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                let mut first = true;
                for l in text.lines() {
                    let Some(seq) = quick_seq(l) else { continue };
                    if first {
                        oldest = Some(oldest.map_or(seq, |o| o.min(seq)));
                        first = false;
                    }
                    if seq > since {
                        found.push((seq, l.to_string()));
                    }
                }
            }
        }
        found.sort_by_key(|f| f.0);
        let more = found.len() > limit;
        found.truncate(limit);
        let events: Vec<Value> = found.iter().filter_map(|(_, l)| serde_json::from_str(l).ok()).collect();
        // a gap: the oldest record kept is after the first one wanted (and it is not that the lanes started at different times)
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
    fn a_flood_rewrites_its_own_day_and_never_reaches_the_days_before_it() {
        let d = tmp("flood");
        let a = Audit::open(&d);
        let now = chrono::Utc::now();
        a.append_at(now, "2026-12-01", "older.day.one", None, None, json!({}));
        a.append_at(now, "2026-12-02", "older.day.two", None, None, json!({}));
        let big = "x".repeat(2000);
        for i in 0..1500 {
            a.append_at(now, "2026-12-03", "flood", None, Some("10.0.0.9"), json!({ "i": i, "pad": big }));
        }
        a.prune("2026-12-03");
        let files = day_files(&d);
        let today: u64 = files.iter().filter(|f| f.0 == "2026-12-03").map(|f| f.2).sum();
        assert!(today <= DAY_BYTES + PART_BYTES, "today holds {today} bytes");
        assert!(files.iter().any(|f| f.0 == "2026-12-01") && files.iter().any(|f| f.0 == "2026-12-02"), "the days before are still there: {files:?}");
        assert!(files.iter().filter(|f| f.0 == "2026-12-03").count() >= 2, "the day is in parts");
        let page = a.read(0, 5000);
        assert_eq!(page.events[0]["event"], "older.day.one");
        assert!(page.events.last().is_none() || page.events.len() <= 5000);
        assert!(page.events.windows(2).all(|w| w[0]["seq"].as_u64() < w[1]["seq"].as_u64()), "oldest first, parts in order");
    }

    #[test]
    fn the_same_refusal_again_within_a_minute_is_written_once_and_the_next_record_counts_them() {
        let d = tmp("repeat");
        let a = Audit::open(&d).with_repeat_window(std::time::Duration::from_millis(300));
        let who = Actor { kind: "session".into(), id: Some("s_1".into()), label: "p".into(), role: "device".into() };
        let first = a.append("request", Some(&who), Some("10.0.0.2"), json!({ "path": "/api/audit", "status": 403 }));
        for _ in 0..50 {
            a.append("request", Some(&who), Some("10.0.0.2"), json!({ "path": "/api/audit", "status": 403 }));
        }
        assert_eq!(a.head(), first, "fifty repeats wrote nothing");
        // alternating a second forbidden path changes nothing: it is the same refusal of the same actor
        for i in 0..50 {
            a.append("request", Some(&who), Some("10.0.0.2"), json!({ "path": if i % 2 == 0 { "/api/security" } else { "/api/audit" }, "status": 403 }));
        }
        assert_eq!(a.head(), first, "a hundred refusals of one actor wrote one record");
        // what the device does that is allowed is still written (it is not a refusal)
        let ok = a.append("request", Some(&who), Some("10.0.0.2"), json!({ "path": "/api/mount/slew", "status": 200 }));
        assert_eq!(ok, first + 1);
        // after the window the next refusal is written and says how many were left out
        std::thread::sleep(std::time::Duration::from_millis(350));
        a.append("request", Some(&who), Some("10.0.0.2"), json!({ "path": "/api/other", "status": 403 }));
        let p = a.read(0, 10);
        assert_eq!(p.events.len(), 3);
        assert_eq!(p.events[2]["detail"]["repeats_left_out_before"], 100);
        // a different event is never swallowed
        a.append("security.login", Some(&who), Some("10.0.0.2"), json!({}));
        a.append("security.login", Some(&who), Some("10.0.0.2"), json!({}));
        assert_eq!(a.read(0, 10).events.len(), 5);
    }

    #[test]
    fn a_flood_of_allowed_requests_cannot_push_a_security_record_out_or_fill_the_day() {
        let d = tmp("sec-lane");
        let a = Audit::open(&d);
        let who = actor();
        let first = a.append("security.password_set", Some(&who), Some("10.0.0.2"), json!({}));
        let token = a.append("security.token_made", Some(&who), Some("10.0.0.2"), json!({}));
        assert_eq!((first, token), (1, 2));
        // a device token repeats an allowed request six thousand times: thirty are written, the rest are counted
        let mut written = 0;
        for _ in 0..6000 {
            let before = a.head();
            a.append("request", Some(&who), Some("10.0.0.9"), json!({ "path": "/api/mount/auto-site-time", "status": 200 }));
            if a.head() > before {
                written += 1;
            }
        }
        assert_eq!(written, ALLOWED_PER_WINDOW as usize, "an actor's allowed requests are written {ALLOWED_PER_WINDOW} a minute");
        // and even a flood that gets past the throttle (here: written directly) only rewrites its own lane
        let big = "x".repeat(2000);
        let now = chrono::Utc::now();
        for i in 0..1200 {
            a.append_at(now, "2026-12-15", "request", None, None, json!({ "i": i, "pad": big }));
        }
        a.prune("2026-12-15");
        let p = a.read(0, 5000);
        let events: Vec<&str> = p.events.iter().filter_map(|e| e["event"].as_str()).collect();
        assert!(events.contains(&"security.password_set") && events.contains(&"security.token_made"), "the security records are still there");
        assert!(p.events.windows(2).all(|w| w[0]["seq"].as_u64() < w[1]["seq"].as_u64()), "the two lanes are merged in order");
        assert!(p.gap.is_none() || p.events[0]["event"] == "security.password_set");
    }

    #[test]
    fn an_actor_is_one_whatever_the_address_and_the_table_evicts_the_oldest() {
        let d = tmp("actor-key");
        let a = Audit::open(&d);
        let who = actor();
        let first = a.append("request", Some(&who), Some("10.0.0.1"), json!({ "path": "/api/audit", "status": 403 }));
        for i in 0..200 {
            a.append("request", Some(&who), Some(&format!("10.1.{}.{}", i / 200, i % 200)), json!({ "path": "/api/audit", "status": 403 }));
        }
        assert_eq!(a.head(), first, "one device from 200 addresses wrote one record");
        // many actors: the table stays bounded and never forgets the whole of it at once
        for i in 0..(RECENT_MAX + 300) {
            let other = Actor { kind: "token".into(), id: Some(format!("t_{i}")), label: "x".into(), role: "device".into() };
            a.append("request", Some(&other), None, json!({ "status": 403 }));
        }
        assert!(a.recent_len() <= RECENT_MAX);
        assert!(a.recent_len() > RECENT_MAX / 2, "the oldest entries go one at a time, not the table");
        // with no actor the client counts by its /64
        let before = a.head();
        for i in 0..20 {
            a.append("security.login_failed", None, Some(&format!("2001:db8:5:5:{i:x}::1")), json!({ "count": i }));
        }
        assert_eq!(a.head(), before + 1, "twenty addresses of one /64 are one client");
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
