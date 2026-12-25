//! The box's own time zone, for `status.server_tz` (ADR 0057).
//!
//! File and folder names use the box's LOCAL date and time (ADR 0031), and everything inside a file is UTC. A client that is somewhere else
//! (through a tunnel, on a phone abroad) needs the box's zone to turn a name into a moment: the name of the IANA zone and the UTC offset now.
//! The zone is read from the `/etc/localtime` symlink (`/usr/share/zoneinfo/Europe/Paris`), else from `/etc/timezone`; when the system names
//! none of them the answer is `None` (no guess). The offset is the one in force now (it changes at a daylight-saving change).

use chrono::Offset;
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, PartialEq, Debug, schemars::JsonSchema)]
pub struct ServerTz {
    /// The IANA name, such as `Europe/Paris`.
    pub name: String,
    /// Seconds east of UTC now.
    pub utc_offset_s: i32,
}

/// The zone name in the target of a `/etc/localtime` link: what follows `zoneinfo/`.
pub fn name_from_link(target: &str) -> Option<String> {
    let rest = target.rsplit_once("zoneinfo/")?.1.trim_matches('/');
    // `posix/` and `right/` are copies of the same zones; a bare `localtime` or `UTC` is as the system says
    let rest = rest.strip_prefix("posix/").or_else(|| rest.strip_prefix("right/")).unwrap_or(rest);
    (!rest.is_empty()).then(|| rest.to_string())
}

/// The first line of an `/etc/timezone` file.
pub fn name_from_timezone_file(text: &str) -> Option<String> {
    let l = text.lines().next()?.trim();
    (!l.is_empty() && !l.contains(' ')).then(|| l.to_string())
}

#[cfg(windows)]
fn read_name() -> Option<String> { iana_time_zone::get_timezone().ok() }

#[cfg(not(windows))]
fn read_name() -> Option<String> {
    if let Ok(t) = std::fs::read_link("/etc/localtime") {
        if let Some(n) = name_from_link(&t.to_string_lossy()) {
            return Some(n);
        }
    }
    std::fs::read_to_string("/etc/timezone").ok().and_then(|t| name_from_timezone_file(&t))
}

static CACHE: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);

/// The box's zone now. The name is read at most once a minute (a status goes out several times a second); the offset is the clock's own.
pub fn current() -> Option<ServerTz> {
    let name = {
        let mut c = CACHE.lock().ok()?;
        match &*c {
            Some((at, n)) if at.elapsed() < Duration::from_secs(60) => n.clone(),
            _ => {
                let n = read_name();
                *c = Some((Instant::now(), n.clone()));
                n
            }
        }
    }?;
    Some(ServerTz { name, utc_offset_s: chrono::Local::now().offset().fix().local_minus_utc() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zone_name_is_what_follows_zoneinfo_in_the_link() {
        assert_eq!(name_from_link("/usr/share/zoneinfo/Europe/Paris").as_deref(), Some("Europe/Paris"));
        assert_eq!(name_from_link("../usr/share/zoneinfo/America/Argentina/Buenos_Aires").as_deref(), Some("America/Argentina/Buenos_Aires"));
        assert_eq!(name_from_link("/var/db/timezone/zoneinfo/UTC").as_deref(), Some("UTC"));
        assert_eq!(name_from_link("/usr/share/zoneinfo/posix/Asia/Tokyo").as_deref(), Some("Asia/Tokyo"));
        assert_eq!(name_from_link("/etc/localtime-copy"), None);
        assert_eq!(name_from_link("/usr/share/zoneinfo/"), None);
    }

    #[test]
    fn the_timezone_file_is_one_name_on_the_first_line() {
        assert_eq!(name_from_timezone_file("Etc/UTC\n").as_deref(), Some("Etc/UTC"));
        assert_eq!(name_from_timezone_file(""), None);
        assert_eq!(name_from_timezone_file("not a zone\n"), None);
    }

    #[test]
    fn the_offset_is_the_clocks_and_a_name_comes_with_it_or_nothing_does() {
        match current() {
            Some(z) => assert!(!z.name.is_empty() && z.utc_offset_s.abs() <= 14 * 3600),
            None => {} // a machine whose system names no zone (a minimal container)
        }
    }
}
