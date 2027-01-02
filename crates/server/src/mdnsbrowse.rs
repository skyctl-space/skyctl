//! Finding the computers nearby without avahi's tools (ADR 0093, addendum of 2026-12-31; issue #1366).
//!
//! `GET /api/boxes/nearby` asks `avahi-browse` first. Where that program is missing (`avahi-utils` is only a *Recommends*) this browses `_skyctl._tcp`
//! itself: one multicast DNS question from an ephemeral port (a "legacy unicast" query, RFC 6762 section 6.7, so no multicast group is joined and no
//! port 5353 is taken from avahi), the answers read for a few seconds. It only LISTENS for what other computers announce: it announces nothing and
//! lists nothing on a tailnet (the owner's decision). Everything it hears is somebody else's text: it goes through the same cleaning as the
//! `avahi-browse` path (`fleet::push_nearby`: `clean_text`, `peer_origin`, this computer's own id left out, at most 32), and the message is read with
//! every length, jump and count bounded, so a hostile packet costs a few microseconds and no memory.
//!
//! One interface is asked (the one the system picks for multicast); a computer on another network of a multi-homed one is not found, and the
//! person types its address. Not yet run on a real network.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const SERVICE: &str = "_skyctl._tcp.local";
const T_A: u16 = 1;
const T_PTR: u16 = 12;
const T_TXT: u16 = 16;
const T_SRV: u16 = 33;
/// What the system's multicast DNS group is.
pub const GROUP: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::new(224, 0, 0, 251)), 5353);
/// How long it listens, in all.
pub const LISTEN_FOR: Duration = Duration::from_millis(2500);
const MAX_PACKET: usize = 9000;
const MAX_INSTANCES: usize = 64;

/// What was heard of one announced instance.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub txt: Vec<String>,
}

fn name_bytes(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for label in name.split('.').filter(|l| !l.is_empty()) {
        out.push(label.len().min(63) as u8);
        out.extend_from_slice(&label.as_bytes()[..label.len().min(63)]);
    }
    out.push(0);
    out
}

/// A query message with these questions (name, type); the class has the unicast-response bit off, so a reply comes to the sender's own port.
pub fn query(questions: &[(&str, u16)]) -> Vec<u8> {
    let mut m = vec![0, 0, 0, 0, (questions.len() >> 8) as u8, questions.len() as u8, 0, 0, 0, 0, 0, 0];
    for (name, ty) in questions {
        m.extend(name_bytes(name));
        m.extend_from_slice(&ty.to_be_bytes());
        m.extend_from_slice(&1u16.to_be_bytes());
    }
    m
}

/// A name at `at`, following at most 8 compression jumps and never more than 255 bytes. Returns it and where the name ends in the message.
fn read_name(msg: &[u8], at: usize) -> Option<(String, usize)> {
    let (mut pos, mut end, mut jumps, mut out) = (at, None, 0, String::new());
    loop {
        let len = *msg.get(pos)? as usize;
        if len == 0 {
            return Some((out, end.unwrap_or(pos + 1)));
        }
        if len & 0xC0 == 0xC0 {
            let low = *msg.get(pos + 1)? as usize;
            end.get_or_insert(pos + 2);
            jumps += 1;
            if jumps > 8 {
                return None;
            }
            pos = ((len & 0x3F) << 8) | low;
            continue;
        }
        if len > 63 {
            return None;
        }
        let label = msg.get(pos + 1..pos + 1 + len)?;
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&String::from_utf8_lossy(label));
        if out.len() > 255 {
            return None;
        }
        pos += 1 + len;
    }
}

/// A record the message holds, with its data's place.
struct Record {
    name: String,
    ty: u16,
    data: usize,
    len: usize,
}

fn records(msg: &[u8]) -> Vec<Record> {
    let mut out = Vec::new();
    let u16_at = |i: usize| msg.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let (Some(qd), Some(an), Some(ns), Some(ar)) = (u16_at(4), u16_at(6), u16_at(8), u16_at(10)) else { return out };
    if qd > 16 || an + ns + ar > 256 {
        return out;
    }
    let mut pos = 12;
    for _ in 0..qd {
        let Some((_, end)) = read_name(msg, pos) else { return out };
        pos = end + 4;
    }
    for _ in 0..an + ns + ar {
        let Some((name, end)) = read_name(msg, pos) else { return out };
        let (Some(ty), Some(len)) = (u16_at(end), u16_at(end + 8)) else { return out };
        let data = end + 10;
        if data + len > msg.len() {
            return out;
        }
        out.push(Record { name, ty: ty as u16, data, len });
        pos = data + len;
    }
    out
}

/// What one answer adds to what is known: the instances of the service (PTR), where each is (SRV) and what it says (TXT).
pub fn learn(msg: &[u8], known: &mut HashMap<String, Heard>) {
    if msg.len() < 12 || msg[2] & 0x80 == 0 {
        return; // not an answer
    }
    for r in records(msg) {
        let lc = r.name.to_ascii_lowercase();
        match r.ty {
            T_PTR if lc == SERVICE => {
                if let Some((inst, _)) = read_name(msg, r.data) {
                    if known.len() < MAX_INSTANCES {
                        known.entry(inst).or_default();
                    }
                }
            }
            T_SRV if r.len >= 7 => {
                let port = u16::from_be_bytes([msg[r.data + 4], msg[r.data + 5]]);
                if let (Some((host, _)), Some(h)) = (read_name(msg, r.data + 6), known.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&r.name))) {
                    h.1.host = Some(host);
                    h.1.port = Some(port);
                }
            }
            T_TXT => {
                if let Some(h) = known.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&r.name)) {
                    let (mut txt, mut p, end) = (Vec::new(), r.data, r.data + r.len);
                    while p < end && txt.len() < 32 {
                        let l = msg[p] as usize;
                        if p + 1 + l > end {
                            break;
                        }
                        txt.push(String::from_utf8_lossy(&msg[p + 1..p + 1 + l]).to_string());
                        p += 1 + l;
                    }
                    h.1.txt = txt;
                }
            }
            T_A => {}
            _ => {}
        }
    }
}

/// Browses `_skyctl._tcp` through `group` (the multicast group, or a test's stand-in). Blocking: run it off the async threads.
pub fn browse(group: SocketAddr, listen_for: Duration) -> std::io::Result<HashMap<String, Heard>> {
    let socket = UdpSocket::bind(("0.0.0.0", 0))?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    let _ = socket.set_multicast_ttl_v4(255);
    let mut known: HashMap<String, Heard> = HashMap::new();
    let started = Instant::now();
    let mut asked = 0u32;
    let mut buf = vec![0u8; MAX_PACKET];
    while started.elapsed() < listen_for {
        // ask again every 800 ms: the first question may be lost, and what an answer left out is asked for by name
        if started.elapsed() >= Duration::from_millis(800) * asked {
            asked += 1;
            socket.send_to(&query(&[(SERVICE, T_PTR)]), group)?;
            for inst in known.iter().filter(|(_, h)| h.host.is_none() || h.txt.is_empty()).map(|(k, _)| k.clone()).take(16) {
                socket.send_to(&query(&[(&inst, T_SRV), (&inst, T_TXT)]), group)?;
            }
        }
        match socket.recv_from(&mut buf) {
            Ok((n, _)) => learn(&buf[..n], &mut known),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
        if !known.is_empty() && known.values().all(|h| h.host.is_some() && !h.txt.is_empty()) && started.elapsed() > Duration::from_millis(900) {
            break;
        }
    }
    Ok(known)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer message, written by hand: (owner name, type, data).
    fn answer(records: &[(&str, u16, Vec<u8>)]) -> Vec<u8> {
        let mut m = vec![0, 0, 0x84, 0, 0, 0, (records.len() >> 8) as u8, records.len() as u8, 0, 0, 0, 0];
        for (name, ty, data) in records {
            m.extend(name_bytes(name));
            m.extend_from_slice(&ty.to_be_bytes());
            m.extend_from_slice(&[0x80, 1, 0, 0, 0, 120]);
            m.extend_from_slice(&(data.len() as u16).to_be_bytes());
            m.extend(data);
        }
        m
    }

    fn srv(host: &str, port: u16) -> Vec<u8> {
        let mut d = vec![0, 0, 0, 0];
        d.extend_from_slice(&port.to_be_bytes());
        d.extend(name_bytes(host));
        d
    }

    fn txt(entries: &[&str]) -> Vec<u8> {
        entries.iter().flat_map(|e| std::iter::once(e.len() as u8).chain(e.bytes())).collect()
    }

    fn announce(inst: &str, host: &str, port: u16, entries: &[&str]) -> Vec<u8> {
        let full = format!("{inst}._skyctl._tcp.local");
        answer(&[(SERVICE, T_PTR, name_bytes(&full)), (&full, T_SRV, srv(host, port)), (&full, T_TXT, txt(entries))])
    }

    #[test]
    fn an_announcement_is_read_and_a_hostile_packet_is_not_followed() {
        let mut known = HashMap::new();
        learn(&announce("Garden Pi", "garden-pi.local", 8080, &["txtvers=1", "id=b_abc", "name=Garden Pi", "ver=1.0", "mode=deepsky"]), &mut known);
        let h = &known["Garden Pi._skyctl._tcp.local"];
        assert_eq!((h.host.as_deref(), h.port), (Some("garden-pi.local"), Some(8080)));
        assert_eq!(h.txt[1], "id=b_abc");
        // a question is not an answer
        let mut q = HashMap::new();
        learn(&query(&[(SERVICE, T_PTR)]), &mut q);
        assert!(q.is_empty());
        // a name that points at itself, a length past the end, a count that is a lie, and noise
        let mut loopy = announce("X", "x.local", 1, &["id=b_x"]);
        let at = 12;
        loopy[at] = 0xC0;
        loopy[at + 1] = at as u8;
        let mut lie = announce("Y", "y.local", 1, &["id=b_y"]);
        lie[6] = 0xFF;
        lie[7] = 0xFF;
        let mut cut = announce("Z", "z.local", 1, &["id=b_z"]);
        cut.truncate(cut.len() - 9);
        for bad in [loopy, lie, cut, vec![0xFF; 3000], vec![], vec![0; 11], (0..2000u32).map(|i| (i * 37 % 251) as u8).collect()] {
            let mut k = HashMap::new();
            learn(&bad, &mut k);
            assert!(k.len() <= 1, "{k:?}");
        }
        // the table is bounded
        let mut many = HashMap::new();
        for i in 0..200 {
            learn(&announce(&format!("box{i}"), "h.local", 80, &["id=b_x"]), &mut many);
        }
        assert!(many.len() <= MAX_INSTANCES);
    }

    /// The listener, against a computer that answers questions from a socket of its own (no network is needed: the "group" is this socket).
    #[test]
    fn it_browses_a_responder_and_asks_for_what_the_first_answer_left_out() {
        let responder = UdpSocket::bind("127.0.0.1:0").unwrap();
        responder.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let at = responder.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let mut buf = [0u8; 2000];
            let mut saw_srv = false;
            for _ in 0..6 {
                let Ok((n, from)) = responder.recv_from(&mut buf) else { break };
                let q = &buf[12..n];
                // the first question is the service: answer with the instance only (no SRV, no TXT)
                if q.starts_with(&[7, b'_']) {
                    let full = "Dome._skyctl._tcp.local";
                    responder.send_to(&answer(&[(SERVICE, T_PTR, name_bytes(full))]), from).unwrap();
                } else {
                    saw_srv = true;
                    let full = "Dome._skyctl._tcp.local";
                    responder.send_to(&answer(&[(full, T_SRV, srv("dome-nuc.local", 8080)), (full, T_TXT, txt(&["id=b_dome", "name=Dome NUC"]))]), from).unwrap();
                }
            }
            saw_srv
        });
        let found = browse(at, Duration::from_secs(4)).unwrap();
        let h = &found["Dome._skyctl._tcp.local"];
        assert_eq!((h.host.as_deref(), h.port), (Some("dome-nuc.local"), Some(8080)));
        assert!(t.join().unwrap(), "what the first answer left out was asked for by name");
    }
}
