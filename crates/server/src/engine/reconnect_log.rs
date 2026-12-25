//! What the automatic mount reconnect tried, so a mount that does not come back is visible in the journal and the events.
//!
//! Before this every failed attempt was a `debug` line, which the service does not keep: on 2026-12-25 a Bluetooth AM3 stayed away
//! for minutes after a restart and nothing was recorded. The attempts run every 5 s, later every 20 s, for hours if need be, so the
//! report is rate-limited: the first failure is told at once, then one line every [`EVERY`] with how many failed since and why
//! (the distinct reasons with their counts, at most [`MAX_REASONS`]), and the success says how many failed before it.

use std::time::{Duration, Instant};

/// At most one report of failed attempts in this time (the first failure is always told).
pub(super) const EVERY: Duration = Duration::from_secs(300);
/// Distinct reasons kept between two reports; the rest are counted as `other`.
pub(super) const MAX_REASONS: usize = 4;
/// Longest reason kept (a D-Bus error can be long).
const MAX_REASON_CHARS: usize = 200;

#[derive(Default)]
pub(super) struct ReconnectLog {
    /// The first failure since the last success (or since the attempts began).
    since: Option<Instant>,
    failures: u32,
    last_report: Option<Instant>,
    /// Failures and their reasons since the last report.
    unreported: u32,
    reasons: Vec<(String, u32)>,
    other: u32,
}

#[derive(Debug, PartialEq)]
pub(super) struct Report {
    /// Failures since the last success.
    pub(super) failures: u32,
    /// Failures since the previous report (the ones this report is about).
    pub(super) new_failures: u32,
    /// Seconds since the first failure.
    pub(super) since_s: u64,
    pub(super) reasons: Vec<(String, u32)>,
    pub(super) other: u32,
}

impl Report {
    pub(super) fn reasons_text(&self) -> String {
        let mut parts: Vec<String> = self.reasons.iter().map(|(r, n)| if *n > 1 { format!("{r} (x{n})") } else { r.clone() }).collect();
        if self.other > 0 {
            parts.push(format!("{} other", self.other));
        }
        parts.join("; ")
    }
}

impl ReconnectLog {
    /// One failed attempt; `Some` when it is time to say so.
    pub(super) fn failed(&mut self, now: Instant, reason: &str) -> Option<Report> {
        self.since.get_or_insert(now);
        self.failures += 1;
        self.unreported += 1;
        let reason = without_addresses(reason);
        let reason: String = reason.chars().take(MAX_REASON_CHARS).collect();
        if let Some(r) = self.reasons.iter_mut().find(|(r, _)| *r == reason) {
            r.1 += 1;
        } else if self.reasons.len() < MAX_REASONS {
            self.reasons.push((reason, 1));
        } else {
            self.other += 1;
        }
        let due = self.last_report.is_none_or(|t| now.saturating_duration_since(t) >= EVERY);
        if !due {
            return None;
        }
        self.last_report = Some(now);
        let report = Report {
            failures: self.failures,
            new_failures: self.unreported,
            since_s: self.since.map(|s| now.saturating_duration_since(s).as_secs()).unwrap_or(0),
            reasons: std::mem::take(&mut self.reasons),
            other: std::mem::take(&mut self.other),
        };
        self.unreported = 0;
        Some(report)
    }

    /// The mount is back: how many attempts failed before and for how many seconds (`None` when none failed). Starts over.
    pub(super) fn succeeded(&mut self, now: Instant) -> Option<(u32, u64)> {
        let out = self.so_far(now);
        *self = ReconnectLog::default();
        out
    }

    /// How many attempts failed and for how many seconds, without starting over (`None` when none failed).
    pub(super) fn so_far(&self, now: Instant) -> Option<(u32, u64)> {
        (self.failures > 0).then(|| (self.failures, self.since.map(|s| now.saturating_duration_since(s).as_secs()).unwrap_or(0)))
    }
}

/// Replaces anything that looks like a Bluetooth or MAC address (`AA:BB:CC:DD:EE:FF`, BlueZ's `dev_AA_BB_CC_DD_EE_FF`) by `<address>`:
/// the error texts of BlueZ can carry the device's path, and an address is never written to a log (AGENTS.md).
pub(super) fn without_addresses(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| c.is_ascii_hexdigit();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        // six pairs of hex digits joined by ':' or '_' (17 bytes), not part of a longer run of hex digits
        if i + 17 <= b.len() && (i == 0 || !hex(b[i - 1])) && (i + 17 == b.len() || !hex(b[i + 17])) {
            let sep = b[i + 2];
            let is_addr = (sep == b':' || sep == b'_') && (0..6).all(|k| hex(b[i + 3 * k]) && hex(b[i + 3 * k + 1]) && (k == 5 || b[i + 3 * k + 2] == sep));
            if is_addr {
                out.push_str("<address>");
                i += 17;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_failure_is_told_then_one_report_every_five_minutes_with_what_happened_since() {
        let t0 = Instant::now();
        let mut log = ReconnectLog::default();
        let first = log.failed(t0, "Bluetooth: connecting: org.bluez.Error.Failed: le-connection-abort-by-local").unwrap();
        assert_eq!((first.failures, first.new_failures, first.since_s), (1, 1, 0));
        // attempts every 5 s for two minutes, then every 20 s: nothing is said in between
        let mut t = t0;
        let mut said = 0;
        for i in 1..60u64 {
            t = t0 + Duration::from_secs(5 * i);
            if log.failed(t, if i % 2 == 0 { "I/O error: timed out" } else { "Bluetooth: the mount was not found" }).is_some() {
                said += 1;
            }
        }
        assert_eq!(said, 0, "59 attempts in under 5 minutes make no line");
        let r = log.failed(t + Duration::from_secs(5), "I/O error: timed out").unwrap();
        assert_eq!((r.failures, r.new_failures), (61, 60));
        assert_eq!(r.since_s, 300);
        assert_eq!(r.reasons, vec![("Bluetooth: the mount was not found".to_string(), 30), ("I/O error: timed out".to_string(), 30)]);
        assert_eq!(r.reasons_text(), "Bluetooth: the mount was not found (x30); I/O error: timed out (x30)");
        assert_eq!(log.succeeded(t + Duration::from_secs(10)), Some((61, 305)));
        assert_eq!(log.succeeded(t + Duration::from_secs(11)), None, "a success starts over");
        assert!(log.failed(t + Duration::from_secs(12), "x").is_some(), "after a success the next failure is told at once");
    }

    #[test]
    fn many_different_reasons_cannot_grow_the_report() {
        let t0 = Instant::now();
        let mut log = ReconnectLog::default();
        log.failed(t0, "first");
        for i in 0..50 {
            log.failed(t0 + Duration::from_secs(1), &format!("reason {i}"));
        }
        let r = log.failed(t0 + EVERY, &"y".repeat(10_000)).unwrap();
        assert_eq!(r.reasons.len(), MAX_REASONS);
        assert_eq!(r.other, 51 - MAX_REASONS as u32);
        assert!(r.reasons_text().ends_with("other"));
        let mut log = ReconnectLog::default();
        assert_eq!(log.failed(t0, &"y".repeat(10_000)).unwrap().reasons[0].0.chars().count(), 200);
    }

    #[test]
    fn addresses_never_reach_the_log() {
        assert_eq!(without_addresses("Connect on /org/bluez/hci0/dev_A1_B2_C3_D4_E5_F6 failed"), "Connect on /org/bluez/hci0/dev_<address> failed");
        assert_eq!(without_addresses("device aa:bb:cc:dd:ee:0f: le-connection-abort-by-local"), "device <address>: le-connection-abort-by-local");
        assert_eq!(without_addresses("AA:BB:CC:DD:EE:FF"), "<address>");
        // not an address: a time, a longer hex run, mixed separators, text with other characters
        for keep in ["12:34:56", "0011:22:33:44:55:66", "aa:bb_cc:dd:ee:ff", "le-connection-abort-by-local", "Ünïcode café 08:59:23"] {
            assert_eq!(without_addresses(keep), keep);
        }
    }
}
