//! How a request to the relay is signed: `relay/PROTOCOL.md` (wire format version 1), checked against `relay/test-vectors.json` by the tests here.
//!
//! The box's key is an Ed25519 key made on the box and never sent anywhere; the relay knows its public half. One request is signed as a whole: the method,
//! the path, the time, a fresh nonce, the box's id (`-` when registering) and the SHA-256 of the body, so a captured request cannot be replayed (the relay
//! refuses a time more than 300 s off and a nonce it has seen) and cannot be changed (a different body or path is a different string).

use base64::Engine as _;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};

/// The first line of every canonical string: a version, so the string can change one day without a signature of the old kind being valid.
pub const TAG: &str = "SKYCTL-RELAY-V1";

pub const H_ID: &str = "x-skyctl-id";
pub const H_TIME: &str = "x-skyctl-timestamp";
pub const H_NONCE: &str = "x-skyctl-nonce";
pub const H_SIG: &str = "x-skyctl-signature";

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

pub fn b64_encode(b: &[u8]) -> String {
    b64().encode(b)
}

/// Canonical base64url without padding only: the text must be what re-encoding the decoded bytes gives.
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let b = b64().decode(s).ok()?;
    (b64().encode(&b) == s).then_some(b)
}

/// The seven lines, joined by `\n`, no trailing newline. The method upper case; the path as sent (no query); `id` is `-` for the registration.
pub fn canonical(method: &str, path: &str, timestamp: i64, nonce: &str, id: &str, body: &[u8]) -> String {
    format!("{TAG}\n{}\n{path}\n{timestamp}\n{nonce}\n{id}\n{}", method.to_ascii_uppercase(), skyctl_access::sha_hex_bytes(body))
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

/// A DNS-01 value as the relay accepts it: 43 characters of canonical base64url (a SHA-256).
pub fn token_ok(t: &str) -> bool {
    t.len() == 43 && b64_decode(t).is_some_and(|b| b.len() == 32)
}

/// An id as the relay makes it: 12 characters `[a-z2-7]`.
pub fn id_ok(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS: &str = include_str!("../../../../relay/test-vectors.json");

    fn vectors() -> Value {
        serde_json::from_str(VECTORS).unwrap()
    }

    #[test]
    fn the_relays_own_signing_vectors_are_reproduced_byte_for_byte() {
        let v = vectors();
        let seed: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&v["test_key"]["seed_hex"].as_str().unwrap()[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let key = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        assert_eq!(public_key_b64(&key), v["test_key"]["public_key"].as_str().unwrap());
        let cases = v["signing"].as_array().unwrap();
        assert_eq!(cases.len(), 5);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let body = c["body"].as_str().unwrap();
            assert_eq!(skyctl_access::sha_hex_bytes(body.as_bytes()), c["body_sha256"].as_str().unwrap(), "{name}");
            let canon = canonical(c["method"].as_str().unwrap(), c["path"].as_str().unwrap(), c["timestamp"].as_str().unwrap().parse().unwrap(), c["nonce"].as_str().unwrap(), c["id"].as_str().unwrap(), body.as_bytes());
            assert_eq!(canon, c["canonical"].as_str().unwrap(), "{name}");
            assert_eq!(sign(&key, &canon), c["signature"].as_str().unwrap(), "{name}: Ed25519 is deterministic, the signature is the same");
        }
    }

    #[test]
    fn the_relays_verify_vectors_are_judged_the_same_way() {
        for c in vectors()["verify"].as_array().unwrap() {
            let pk = b64_decode(c["public_key"].as_str().unwrap()).unwrap();
            assert_eq!(verify(&pk, c["canonical"].as_str().unwrap(), c["signature"].as_str().unwrap()), c["valid"].as_bool().unwrap(), "{}", c["name"]);
        }
    }

    #[test]
    fn the_relays_token_vectors_and_the_id_shape_are_judged_the_same_way() {
        for c in vectors()["challenge_tokens"].as_array().unwrap() {
            assert_eq!(token_ok(c["token"].as_str().unwrap()), c["valid"].as_bool().unwrap(), "{}", c["token"]);
        }
        assert!(id_ok("kq7xw2bnd4fe") && !id_ok("KQ7XW2BND4FE") && !id_ok("kq7xw2bnd4f") && !id_ok("kq7xw2bnd4f1"));
    }

    #[test]
    fn the_addresses_the_box_sends_are_always_among_those_the_relay_allows() {
        // the box sends 10/8, 172.16/12 and 192.168/16 only, and the relay refuses 100.64/10 on purpose (review 2026-12-22, F2): never one the relay refuses
        for c in vectors()["private_addresses"].as_array().unwrap() {
            let ip = c["ip"].as_str().unwrap();
            if ip.starts_with("100.64.") || ip.starts_with("100.127.") {
                assert!(!c["allowed"].as_bool().unwrap(), "{ip} is carrier-NAT space and must be refused");
            }
        }
        for c in vectors()["private_addresses"].as_array().unwrap() {
            let ip = c["ip"].as_str().unwrap();
            if let Ok(a) = ip.parse::<std::net::Ipv4Addr>() {
                if super::super::is_private_v4(a) {
                    assert!(c["allowed"].as_bool().unwrap(), "{ip} would be sent and the relay refuses it");
                }
            }
        }
    }

    #[test]
    fn a_signature_covers_every_part_of_the_string() {
        let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        let k = Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap();
        let pk = k.public_key().as_ref().to_vec();
        let c = canonical("put", "/v1/address", 1_800_000_000, "n1", "abcdefghijkl", b"{\"ip\":\"192.168.1.5\"}");
        let s = sign(&k, &c);
        assert!(verify(&pk, &c, &s));
        for other in [
            canonical("post", "/v1/address", 1_800_000_000, "n1", "abcdefghijkl", b"{\"ip\":\"192.168.1.5\"}"),
            canonical("put", "/v1/challenge", 1_800_000_000, "n1", "abcdefghijkl", b"{\"ip\":\"192.168.1.5\"}"),
            canonical("put", "/v1/address", 1_800_000_001, "n1", "abcdefghijkl", b"{\"ip\":\"192.168.1.5\"}"),
            canonical("put", "/v1/address", 1_800_000_000, "n2", "abcdefghijkl", b"{\"ip\":\"192.168.1.5\"}"),
            canonical("put", "/v1/address", 1_800_000_000, "n1", "abcdefghijkm", b"{\"ip\":\"192.168.1.5\"}"),
            canonical("put", "/v1/address", 1_800_000_000, "n1", "abcdefghijkl", b"{\"ip\":\"192.168.1.6\"}"),
        ] {
            assert!(!verify(&pk, &other, &s), "{other}");
        }
    }
}
