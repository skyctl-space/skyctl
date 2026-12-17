//! The event journal (ADR 0054): what happened, with a position, so a client that was away can catch up.
//!
//! Two channels leave the server: the status snapshot (latest value wins, never stale) and this journal (every event in order, each with a
//! `seq` that grows by one). `Engine::event` is the one place that appends. The ring holds the last [`RING_EVENTS`]; the long memory is the
//! `events.jsonl` on the capture drive, whose lines carry the same `seq` and the epoch.
//!
//! The journal does not depend on how the page reaches the server: it is plain JSON over the same HTTP and WebSocket as everything else.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;
use tokio::sync::watch;

/// Events the ring keeps in memory. Older ones are on disk only; a client that asks for them gets a gap marker.
pub const RING_EVENTS: usize = 2000;
/// The most events one `GET /api/events` answers with (and the default `limit` is [`DEFAULT_LIMIT`]).
pub const MAX_LIMIT: usize = 2000;
pub const DEFAULT_LIMIT: usize = 200;
/// A journal event is at most this many bytes of JSON; a bigger `detail` is replaced by a marker (the disk line keeps it whole).
pub const MAX_EVENT_BYTES: usize = 4096;
/// A WebSocket client is sent at most this many events per second; the rest are not sent and a gap marker says how many.
pub const WS_EVENTS_PER_SECOND: usize = 50;

/// Keys that must never leave the machine through the journal (the events avoid them already; this is the second lock).
const PRIVATE_KEYS: &[&str] = &["latitude", "longitude", "longitude_east", "lat", "lon", "serial", "serial_number", "address", "bluetooth_address", "token", "password"];

thread_local! {
    /// The id of the HTTP request whose command this thread is running (set by the engine thread around each command, ADR 0057).
    static CURRENT_REQUEST: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The request the events of this thread are marked with now (to put it back after a nested change).
pub fn current_request() -> Option<String> {
    CURRENT_REQUEST.with(|c| c.borrow().clone())
}

/// Marks the events this thread appends from now on as caused by the request `id` (`None`: by nothing in particular).
pub fn set_current_request(id: Option<String>) {
    CURRENT_REQUEST.with(|c| *c.borrow_mut() = id);
}

pub struct Journal {
    epoch: String,
    box_id: String,
    inner: Mutex<Inner>,
    head_tx: watch::Sender<u64>,
}

struct Inner {
    ring: VecDeque<Value>,
    /// The seq of the last event appended (0: none yet).
    head: u64,
}

/// What a `since` question gets back.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub events: Vec<Value>,
    /// Events after `since` that the ring no longer holds: `(first_lost_seq, last_lost_seq)`.
    pub gap: Option<(u64, u64)>,
    /// More events wait after the last one returned (ask again with that seq).
    pub more: bool,
    pub head: u64,
}

impl Default for Journal {
    fn default() -> Self { Self::new(new_id("b_"), new_id("e_")) }
}

/// A random-looking id: the clock, the process and the address of a fresh allocation, mixed, with a process-wide counter in the low 32 bits
/// (scrambled by a bijection, so it is not readable as a serial number but two ids of one process can never be equal). Not a secret.
pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let probe = Box::new(0u8);
    let mut x = ns ^ ((std::process::id() as u128) << 96) ^ ((&*probe as *const u8 as u128) << 40);
    // splitmix-style mixing so neighbouring clocks give unrelated ids
    x = (x ^ (x >> 33)).wrapping_mul(0xff51afd7ed558ccd_u128 | 1);
    x ^= x >> 29;
    // a bijection on u32 (odd multiply, xorshift, odd multiply): different counters give different low words
    let mut c = n.wrapping_mul(0x9e37_79b1);
    c ^= c >> 15;
    c = c.wrapping_mul(0x85eb_ca6b);
    let id = ((x >> 32) & ((1u128 << 48) - 1)) << 32 | c as u128;
    format!("{prefix}{id:x}")
}

/// An opaque id of one run of the server (clients compare it for equality only).


/// How serious an event is, for a client that does not know its name: `info`, `warn` or `error`.
pub fn severity_of(kind: &str, detail: &Value) -> &'static str {
    if kind == "notice" {
        return match detail["level"].as_str() { Some("error") => "error", Some("warning") | Some("warn") => "warn", _ => "info" };
    }
    const WARN: &[&str] = &["lost", "unconfirmed", "stalled", "trouble", "gave_up", "not_ours", "failed", "dropped", "refused", "stopped_tracking"];
    if WARN.iter().any(|w| kind.contains(w)) { "warn" } else { "info" }
}

impl Journal {
    pub fn new(box_id: String, epoch: String) -> Self {
        Journal { epoch, box_id, inner: Mutex::new(Inner { ring: VecDeque::new(), head: 0 }), head_tx: watch::channel(0).0 }
    }

    pub fn epoch(&self) -> &str { &self.epoch }

    /// The id of this box, made once and kept in the settings file (never a serial number or the host name).
    pub fn box_id(&self) -> &str { &self.box_id }

    pub fn head(&self) -> u64 { self.inner.lock().map_or(0, |i| i.head) }

    /// A receiver that changes whenever an event is appended (its value is the head).
    pub fn subscribe(&self) -> watch::Receiver<u64> { self.head_tx.subscribe() }

    /// Appends an event line (the whole line `Engine::event` builds, without `seq`); returns the line as it goes to the disk
    /// (with `seq` and `epoch`). The journal keeps a copy with the private keys removed and `detail` cut to size.
    pub fn append(&self, mut line: Value) -> Value {
        let Ok(mut inner) = self.inner.lock() else { return line };
        inner.head += 1;
        let seq = inner.head;
        if let Some(o) = line.as_object_mut() {
            o.insert("seq".into(), json!(seq));
            o.insert("epoch".into(), json!(self.epoch));
            o.insert("v".into(), json!(1));
            let sev = severity_of(o.get("event").and_then(Value::as_str).unwrap_or(""), o.get("detail").unwrap_or(&Value::Null));
            o.insert("severity".into(), json!(sev));
            // `request_id`: the HTTP request whose command was running on this thread (absent for events nobody asked for).
            if let Some(id) = CURRENT_REQUEST.with(|c| c.borrow().clone()) {
                o.insert("request_id".into(), json!(id));
            }
            // Reserved and absent for now (filled when roles exist): `actor`, `client_id`, `audience`.
            // Never an IP address or a user agent here (the journal is read by observers).
        }
        let mut copy = line.clone();
        if let Some(d) = copy.get_mut("detail") {
            strip_private(d);
        }
        if copy.to_string().len() > MAX_EVENT_BYTES {
            let bytes = copy.get("detail").map_or(0, |d| d.to_string().len());
            if let Some(o) = copy.as_object_mut() {
                o.insert("detail".into(), json!({ "truncated": true, "bytes": bytes }));
            }
        }
        inner.ring.push_back(copy);
        while inner.ring.len() > RING_EVENTS {
            inner.ring.pop_front();
        }
        drop(inner);
        self.head_tx.send_replace(seq);
        line
    }

    /// The events with a seq above `since`, at most `limit`, oldest first. When the ring no longer holds the first one wanted,
    /// the answer carries a gap and starts at the oldest it has.
    pub fn since(&self, since: u64, limit: usize) -> Page {
        let limit = limit.clamp(1, MAX_LIMIT);
        let Ok(inner) = self.inner.lock() else { return Page { events: vec![], gap: None, more: false, head: 0 } };
        let head = inner.head;
        if since >= head {
            return Page { events: vec![], gap: None, more: false, head };
        }
        let oldest = inner.ring.front().and_then(|e| e["seq"].as_u64()).unwrap_or(head + 1);
        let gap = (since + 1 < oldest).then_some((since + 1, oldest - 1));
        let start = since.max(oldest - 1); // the seq just before the first one we send
        let skip = (start + 1 - oldest) as usize;
        let rest = inner.ring.len().saturating_sub(skip);
        let events: Vec<Value> = inner.ring.iter().skip(skip).take(limit).cloned().collect();
        Page { events, gap, more: rest > limit, head }
    }
}

fn strip_private(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| !PRIVATE_KEYS.contains(&k.to_ascii_lowercase().as_str()));
            m.values_mut().for_each(strip_private);
        }
        Value::Array(a) => a.iter_mut().for_each(strip_private),
        _ => {}
    }
}

/// The marker a client is sent when events were lost: `from` to `to` are not coming. `reason` is `aged_out` (the ring no longer holds them),
/// `epoch_changed` (the server restarted) or `dropped` (more than the per-second cap was not sent); a client treats an unknown reason as `aged_out`.
/// This is the ONLY thing that means "you missed events": a client never infers a gap from a jump in `seq`.
pub fn gap_json(epoch: &str, from: u64, to: u64, reason: &str) -> Value {
    json!({ "type": "gap", "epoch": epoch, "from": from, "to": to, "lost": (to + 1).saturating_sub(from), "reason": reason, "long_memory": "events.jsonl on the capture drive (GET /api/debug/events)" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(j: &Journal, n: usize) {
        for i in 0..n { j.append(json!({ "t": "x", "event": "e", "detail": { "i": i } })); }
    }
    fn seqs(p: &Page) -> Vec<u64> { p.events.iter().map(|e| e["seq"].as_u64().unwrap()).collect() }

    #[test]
    fn seq_counts_from_one_and_the_disk_line_carries_it() {
        let j = Journal::default();
        let line = j.append(json!({ "event": "a", "detail": {} }));
        assert_eq!(line["seq"], 1);
        assert_eq!(line["epoch"], j.epoch());
        assert_eq!((line["v"].clone(), line["severity"].clone()), (json!(1), json!("info")));
        assert!(line.get("ip").is_none() && line.get("actor").is_none(), "reserved fields are absent, an address never appears");
        assert_eq!(j.head(), 1);
    }

    #[test]
    fn since_inside_the_ring_returns_exactly_the_newer_events() {
        let j = Journal::default();
        fill(&j, 10);
        let p = j.since(6, 100);
        assert_eq!(seqs(&p), vec![7, 8, 9, 10]);
        assert!(p.gap.is_none() && !p.more);
        assert!(j.since(10, 100).events.is_empty(), "nothing after the head");
        assert_eq!(seqs(&j.since(0, 100)).len(), 10);
    }

    #[test]
    fn the_ring_wraps_and_a_since_that_fell_off_is_a_gap() {
        let j = Journal::default();
        fill(&j, RING_EVENTS + 50);
        let p = j.since(10, MAX_LIMIT);
        assert_eq!(p.gap, Some((11, 50)), "events 11 to 50 are gone");
        assert_eq!(seqs(&p).first(), Some(&51));
        assert_eq!(seqs(&p).len(), RING_EVENTS);
        // exactly at the edge: no gap
        let p = j.since(50, MAX_LIMIT);
        assert!(p.gap.is_none());
        assert_eq!(seqs(&p).first(), Some(&51));
    }

    #[test]
    fn limit_pages_without_skipping_or_repeating() {
        let j = Journal::default();
        fill(&j, 25);
        let a = j.since(0, 10);
        assert!(a.more);
        let b = j.since(*seqs(&a).last().unwrap(), 10);
        let c = j.since(*seqs(&b).last().unwrap(), 10);
        assert!(!c.more);
        let all: Vec<u64> = [seqs(&a), seqs(&b), seqs(&c)].concat();
        assert_eq!(all, (1..=25).collect::<Vec<u64>>());
    }

    #[test]
    fn severity_comes_from_the_notice_level_or_the_name() {
        assert_eq!(severity_of("notice", &json!({ "level": "error" })), "error");
        assert_eq!(severity_of("notice", &json!({ "level": "warning" })), "warn");
        assert_eq!(severity_of("notice", &json!({ "level": "info" })), "info");
        assert_eq!(severity_of("mount_link_lost", &Value::Null), "warn");
        assert_eq!(severity_of("mount_slew_finished", &Value::Null), "info");
    }

    #[test]
    fn ids_are_opaque_and_differ() {
        let (a, b) = (new_id("b_"), new_id("b_"));
        assert!(a.starts_with("b_") && a.len() > 8 && a != b);
    }

    #[test]
    fn ids_made_on_many_threads_are_all_distinct() {
        let all: Vec<String> = (0..8)
            .map(|_| std::thread::spawn(|| (0..5000).map(|_| new_id("b_")).collect::<Vec<_>>()))
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect();
        let unique: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(unique.len(), all.len());
    }

    #[test]
    fn two_servers_have_two_epochs() {
        assert_ne!(Journal::default().epoch(), { std::thread::sleep(std::time::Duration::from_millis(2)); Journal::default().epoch().to_string() });
    }

    #[test]
    fn private_keys_never_enter_the_journal_and_a_big_detail_is_cut() {
        let j = Journal::default();
        let line = j.append(json!({ "event": "mount_site_time_sync", "detail": { "latitude": 1.5, "longitude_east": 2.5, "unix": 7, "inner": { "serial": "abc" } } }));
        assert!(line["detail"]["latitude"].is_number(), "the disk line is unchanged");
        let e = &j.since(0, 5).events[0];
        assert!(e["detail"].get("latitude").is_none() && e["detail"].get("longitude_east").is_none());
        assert!(e["detail"]["inner"].get("serial").is_none());
        assert_eq!(e["detail"]["unix"], 7);
        j.append(json!({ "event": "big", "detail": { "text": "x".repeat(10_000) } }));
        let e = &j.since(1, 5).events[0];
        assert_eq!(e["detail"]["truncated"], true);
        assert!(e.to_string().len() < MAX_EVENT_BYTES);
    }
}
