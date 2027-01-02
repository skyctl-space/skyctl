//! Who may use the box (ADRs 0064 to 0067, the setup track's slice 2).
//!
//! This crate knows nothing of HTTP and nothing of the engine: it keeps the secrets and the decisions. The server's `access_http.rs` turns
//! requests into calls on it. Everything that has a clock takes the time as an argument, so a test never waits for one.
//!
//! * [`roles`]: the two roles and the table from a route's tag to the lowest role that may call it.
//! * [`store`]: `auth.json` (the argon2id password, sessions and tokens as SHA-256 of their secrets), atomic and 0600.
//! * [`ratelimit`]: guesses slowed per address.
//! * [`pairing`]: the QR secret and the 6-digit code (memory only), and the one-use tickets of the WebSocket.
//! * [`reset`]: the reset code of `skyctl-server --reset-password` and the reset by a file on the boot partition.
//! * [`audit`]: the security log, kept apart from the journal.

pub mod audit;
pub mod pairing;
pub mod ratelimit;
pub mod reset;
pub mod roles;
pub mod store;

use sha2::{Digest, Sha256};

/// Constant-time comparison of two byte strings (the time does not tell how much of a guess was right; a length difference is not hidden,
/// every secret compared here has a fixed length).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut d = u8::from(a.len() != b.len());
    for i in 0..a.len().max(b.len()) {
        d |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0xff);
    }
    std::hint::black_box(d) == 0
}

/// SHA-256 as lower-case hex: how a secret is kept.
pub fn sha_hex(secret: &str) -> String {
    let d = Sha256::digest(secret.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of bytes, as lower-case hex.
pub fn sha_hex_bytes(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// What names a fleet key to the box that made it without giving the key away (ADR 0093, addendum of 2026-12-31): the first 16 hex digits of
/// SHA-256 of `<stored hash>|kid`. The page computes the same from its key, `sha_hex(key)` being the stored hash.
pub fn fleet_kid(stored_hash: &str) -> String {
    sha_hex(&format!("{stored_hash}|kid"))[..16].to_string()
}

/// HMAC-SHA-256 (RFC 2104) as lower-case hex.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().iter().map(|x| format!("{x:02x}")).collect()
}

/// The proof that a box holds a fleet key (ADR 0093, addendum of 2026-12-31): HMAC-SHA-256 keyed with the key's stored hash (hex text) over
/// the box's id, the page's origin and the page's fresh challenge. The page, which has the key, computes the same and compares.
pub fn fleet_proof(stored_hash: &str, box_id: &str, origin: &str, challenge: &str) -> String {
    hmac_sha256_hex(stored_hash.as_bytes(), format!("skyctl-fleet-proof-v1\n{box_id}\n{origin}\n{challenge}").as_bytes())
}

/// `N` random bytes from the operating system.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("the operating system has no random numbers");
    b
}

/// A 256-bit secret as URL-safe text (43 characters).
pub fn new_secret() -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}

/// A short random id: a prefix and sixteen hex digits, 64 bits (not a secret; two ids of one box do not clash in practice, review of #507, L2).
pub fn new_id(prefix: &str) -> String {
    let b = random_bytes::<8>();
    format!("{prefix}{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

/// Now, in seconds since 1970.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_comparison_is_exact() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"abcd"));
        assert!(!ct_eq(b"", b"a"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn secrets_are_long_and_different() {
        let (a, b) = (new_secret(), new_secret());
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
        assert_eq!(sha_hex("x").len(), 64);
        assert_ne!(new_id("s_"), new_id("s_"));
    }

    /// RFC 4231, test case 2 (a key shorter than the block); the long-key case 6 uses a key of 131 bytes.
    #[test]
    fn hmac_sha256_matches_the_rfc_vectors() {
        assert_eq!(hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert_eq!(
            hmac_sha256_hex(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First"),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    /// The same numbers are computed by the page (`web/src/fleet/proof.ts`); a change here is a change of the protocol.
    #[test]
    fn the_fleet_proof_is_fixed_by_a_known_answer() {
        let hash = sha_hex("sk_t_example");
        assert_eq!(hash, "e6bb7a1090252739dc98f4ac74fd652cc41a5dcb2d45cddd205449b8b62849d5");
        assert_eq!(fleet_kid(&hash), "5e29b5af0951b7d9");
        assert_eq!(fleet_proof(&hash, "box1", "http://garden-pi.local", "nonce-0123456789abcdef"), "3e61c4a69bf1a594f8686fd30ea05c33ea04e992db4ad87572407201bd09e9d3");
        assert_ne!(fleet_proof(&hash, "box2", "http://garden-pi.local", "nonce-0123456789abcdef"), "3e61c4a69bf1a594f8686fd30ea05c33ea04e992db4ad87572407201bd09e9d3");
        assert_ne!(fleet_proof(&hash, "box1", "http://other.local", "nonce-0123456789abcdef"), "3e61c4a69bf1a594f8686fd30ea05c33ea04e992db4ad87572407201bd09e9d3");
    }
}
