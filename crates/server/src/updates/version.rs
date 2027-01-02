//! Version numbers as the releases write them (`scripts/version.py`): `X.Y.Z` or `X.Y.Z-betaN` (also alpha and rc, N 1 to 9), and as Debian writes them
//! (`1.0.0~beta4-1`). A release sorts above every pre-release of its number (dpkg's `~` and SemVer agree there).

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ver {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// alpha 1, beta 2, rc 3, a release 9
    kind: u8,
    n: u8,
}

/// The first version that has the Updates page (ADR 0098, decision 7 and "Decided while building"): the next beta after the design was accepted.
/// Older ones cannot bring a person forward again from the page, so the list does not offer them.
pub const FLOOR: Ver = Ver { major: 1, minor: 0, patch: 0, kind: 2, n: 5 };

impl Ver {
    /// `1.0.0`, `1.0.0-beta4`, `v1.0.0-beta4`, `1.0.0~beta4-1` (the Debian revision and a leading `v` are dropped). Anything else, including a local
    /// build's `+dev` text, is `None`.
    pub fn parse(text: &str) -> Option<Ver> {
        let t = text.trim();
        let t = t.strip_prefix('v').unwrap_or(t);
        if t.len() > 32 || t.is_empty() || !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '~')) {
            return None;
        }
        let t = t.replace('~', "-");
        // a Debian revision is a trailing `-<digits>` after the pre-release (or after the number)
        let (core, pre) = match t.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (t.as_str(), None),
        };
        let mut it = core.split('.');
        let num = |s: Option<&str>| -> Option<u32> {
            let s = s?;
            if s.is_empty() || s.len() > 6 || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse().ok()
        };
        let (major, minor, patch) = (num(it.next())?, num(it.next())?, num(it.next())?);
        if it.next().is_some() {
            return None;
        }
        let (mut kind, mut n) = (9u8, 0u8);
        // `1.0.1-1`: only a Debian revision
        let pre = pre.filter(|p| !p.bytes().all(|b| b.is_ascii_digit()));
        if let Some(p) = pre {
            let (word, rest) = ["alpha", "beta", "rc"].iter().find_map(|w| p.strip_prefix(*w).map(|r| (*w, r)))?;
            let digit = rest.bytes().next().filter(|b| (b'1'..=b'9').contains(b))?;
            // what follows the one digit is the Debian revision (`-1`), nothing else
            let after = &rest[1..];
            if !(after.is_empty() || (after.starts_with('-') && after.len() > 1 && after[1..].bytes().all(|b| b.is_ascii_digit()))) {
                return None;
            }
            kind = match word {
                "alpha" => 1,
                "beta" => 2,
                _ => 3,
            };
            n = digit - b'0';
        }
        Some(Ver { major, minor, patch, kind, n })
    }

    pub fn is_release(&self) -> bool {
        self.kind == 9
    }
}

impl fmt::Display for Ver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        match self.kind {
            1 => write!(f, "-alpha{}", self.n),
            2 => write!(f, "-beta{}", self.n),
            3 => write!(f, "-rc{}", self.n),
            _ => Ok(()),
        }
    }
}

/// The Debian version of a release version: `1.0.0-beta4` is `1.0.0~beta4-1`.
pub fn deb(v: &Ver) -> String {
    format!("{}-1", v.to_string().replacen('-', "~", 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_releases_and_debian_write() {
        for (t, want) in [("1.0.0", "1.0.0"), ("v1.0.0-beta4", "1.0.0-beta4"), ("1.0.0~beta4-1", "1.0.0-beta4"), ("1.0.1-1", "1.0.1"), ("0.30.0-1", "0.30.0"), ("1.2.3-rc2", "1.2.3-rc2")] {
            assert_eq!(Ver::parse(t).map(|v| v.to_string()).as_deref(), Some(want), "{t}");
        }
    }

    #[test]
    fn refuses_everything_else() {
        for t in ["", "1", "1.0", "1.0.0.1", "01.0.0", "1.0.0-beta10", "1.0.0-beta0", "1.0.0-gamma1", "1.0.0+dev202612.abc", "1.0.0; rm -rf /", "1.0.0-beta4-x", "../1.0.0", "1.0.0 beta1"] {
            assert!(Ver::parse(t).is_none(), "{t:?}");
        }
    }

    #[test]
    fn orders_like_dpkg() {
        let p = |s: &str| Ver::parse(s).unwrap();
        assert!(p("1.0.0-beta4") < p("1.0.0-beta5"));
        assert!(p("1.0.0-beta9") < p("1.0.0-rc1"));
        assert!(p("1.0.0-rc1") < p("1.0.0"));
        assert!(p("1.0.0") < p("1.0.1-beta1"));
        assert!(p("1.0.1") < p("1.0.10"));
        assert!(FLOOR == p("1.0.0-beta5"));
    }

    #[test]
    fn writes_the_debian_version() {
        assert_eq!(deb(&Ver::parse("1.0.0-beta4").unwrap()), "1.0.0~beta4-1");
        assert_eq!(deb(&Ver::parse("1.0.1").unwrap()), "1.0.1-1");
    }
}
