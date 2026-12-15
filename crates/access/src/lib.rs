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
}
