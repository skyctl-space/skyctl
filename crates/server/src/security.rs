//! HTTP Basic, the way the box was protected before sessions (ADR 0016), kept for ONE more release as a way in (never asked for: a 401 carries
//! no `WWW-Authenticate`, so no browser box opens). The checking is in `access_http.rs`, against the stored argon2id hash; this module only
//! reads the header.

use base64::Engine as _;

/// Constant-time comparison, so response timing does not reveal how much of a guess was right.
#[cfg(test)]
pub fn same(a: &[u8], b: &[u8]) -> bool {
    skyctl_access::ct_eq(a, b)
}

/// The password in an `Authorization: Basic ...` header (the user name is ignored), if it is one.
pub fn basic_password(header_value: Option<&str>) -> Option<String> {
    let v = header_value?.strip_prefix("Basic ")?;
    let raw = base64::engine::general_purpose::STANDARD.decode(v.trim()).ok()?;
    let pos = raw.iter().position(|b| *b == b':')?;
    String::from_utf8(raw[pos + 1..].to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic(user: &str, pw: &str) -> String {
        format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pw}")))
    }

    #[test]
    fn the_password_is_read_from_a_basic_header() {
        assert_eq!(basic_password(Some(&basic("anyone", "s3cret"))).as_deref(), Some("s3cret"));
        assert_eq!(basic_password(Some(&basic("", "a:b"))).as_deref(), Some("a:b"), "colons in the password are fine");
        assert_eq!(basic_password(Some("Bearer abc")), None);
        assert_eq!(basic_password(Some("Basic !!!")), None);
        assert_eq!(basic_password(None), None);
    }

    #[test]
    fn constant_time_compare_is_correct() {
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab") && !same(b"", b"a"));
    }
}
