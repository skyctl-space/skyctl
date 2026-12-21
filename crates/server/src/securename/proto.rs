//! How a request to the relay is signed (the canonical string, the nonce and the timestamp; `relay/PROTOCOL.md` of the relay slice H1 is the other half).
//!
//! The box's key is an Ed25519 key made on the box and never sent anywhere; the relay knows its public half. One request is signed as a whole:
//! the method, the path, the box id, the time, a fresh nonce and the SHA-256 of the body, so a captured request cannot be replayed (the relay refuses a
//! time off by more than a minute and a nonce it has seen) and cannot be changed (a different body or path is a different string).

use base64::Engine as _;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};

/// The first line of every canonical string: a version, so the string can change one day without a signature of the old kind being valid.
pub const TAG: &str = "SKYCTL-RELAY-V1";

pub const H_BOX: &str = "x-skyctl-box";
pub const H_TIME: &str = "x-skyctl-timestamp";
pub const H_NONCE: &str = "x-skyctl-nonce";
pub const H_SIG: &str = "x-skyctl-signature";

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

pub fn b64_encode(b: &[u8]) -> String {
    b64().encode(b)
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    b64().decode(s).ok()
}

/// The string that is signed. Lines joined by `\n`, no trailing newline; the method upper case; the path as sent (with no query).
pub fn canonical(method: &str, path: &str, box_id: &str, timestamp: i64, nonce: &str, body: &[u8]) -> String {
    format!("{TAG}\n{}\n{path}\n{box_id}\n{timestamp}\n{nonce}\n{}", method.to_ascii_uppercase(), skyctl_access::sha_hex_bytes(body))
}

pub fn sign(key: &Ed25519KeyPair, canonical: &str) -> String {
    b64_encode(key.sign(canonical.as_bytes()).as_ref())
}

/// Checks a signature against a public key (the relay's job; here for the fake relay of the tests).
pub fn verify(public_key: &[u8], canonical: &str, signature_b64: &str) -> bool {
    let Some(sig) = b64_decode(signature_b64) else { return false };
    UnparsedPublicKey::new(&ED25519, public_key).verify(canonical.as_bytes(), &sig).is_ok()
}

pub fn public_key_b64(key: &Ed25519KeyPair) -> String {
    b64_encode(key.public_key().as_ref())
}

/// The box's id: the first 80 bits of the SHA-256 of its public key, in lower-case base32 (16 characters: a DNS label). Made by the box and by the relay
/// from the same key, so neither can be talked into another's id.
pub fn box_id(public_key: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let d = Sha256::digest(public_key);
    let mut out = String::with_capacity(16);
    let mut bits: u32 = 0;
    let mut have = 0;
    for byte in d.iter().take(10) {
        bits = (bits << 8) | *byte as u32;
        have += 8;
        while have >= 5 {
            have -= 5;
            out.push(ALPHABET[((bits >> have) & 31) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Ed25519KeyPair {
        let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap()
    }

    #[test]
    fn a_signature_covers_every_part_of_the_string() {
        let k = key();
        let pk = k.public_key().as_ref().to_vec();
        let c = canonical("put", "/v1/boxes/abc/address", "abc", 1_800_000_000, "n1", b"{\"ipv4\":\"192.168.1.5\"}");
        let s = sign(&k, &c);
        assert!(verify(&pk, &c, &s));
        for other in [
            canonical("post", "/v1/boxes/abc/address", "abc", 1_800_000_000, "n1", b"{\"ipv4\":\"192.168.1.5\"}"),
            canonical("put", "/v1/boxes/abd/address", "abc", 1_800_000_000, "n1", b"{\"ipv4\":\"192.168.1.5\"}"),
            canonical("put", "/v1/boxes/abc/address", "abd", 1_800_000_000, "n1", b"{\"ipv4\":\"192.168.1.5\"}"),
            canonical("put", "/v1/boxes/abc/address", "abc", 1_800_000_001, "n1", b"{\"ipv4\":\"192.168.1.5\"}"),
            canonical("put", "/v1/boxes/abc/address", "abc", 1_800_000_000, "n2", b"{\"ipv4\":\"192.168.1.5\"}"),
            canonical("put", "/v1/boxes/abc/address", "abc", 1_800_000_000, "n1", b"{\"ipv4\":\"192.168.1.6\"}"),
        ] {
            assert!(!verify(&pk, &other, &s), "{other}");
        }
        assert!(c.starts_with("SKYCTL-RELAY-V1\nPUT\n/v1/boxes/abc/address\nabc\n1800000000\nn1\n"));
    }

    #[test]
    fn the_box_id_is_a_16_character_dns_label_of_the_key() {
        let a = box_id(b"one key");
        assert_eq!(a.len(), 16);
        assert!(a.bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c)));
        assert_eq!(a, box_id(b"one key"));
        assert_ne!(a, box_id(b"another key"));
    }
}
