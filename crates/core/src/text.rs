//! The one place text that somebody else wrote is made safe to keep and to show (ADR 0070, rule T1).
//!
//! Names, notes, labels and anything read from an imported file or from the internet pass through [`clean_text`] **before** they are stored,
//! and again when they are read from a file the box did not write itself. The page already shows text as text (no HTML sinks, see the CSP and
//! `web/scripts/check-html-sinks.mjs`); this is the second layer, for the places that are not the page: the session log, a CSV export, a status
//! line, a terminal, a file name made from a name (never do that).
//!
//! What is removed or changed:
//!
//! - every control character (C0, DEL, C1), NUL included; a tab, a line feed and a carriage return count as white space;
//! - the bidirectional controls (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069) that can make text read in another order than it is
//!   stored ("Trojan Source"), the zero-width characters (U+200B to U+200D, U+2060, U+FEFF), the interlinear annotation marks and the tag
//!   characters (U+E0000 to U+E007F);
//! - white space of any kind, U+2028 and U+2029 included, becomes one plain space, runs collapse to one, and the ends are trimmed;
//! - the length is capped, in characters and in bytes, never in the middle of a character, and the end is trimmed again.
//!
//! It never panics, never allocates more than the limit, reads at most as much of a huge input as it needs, and is idempotent:
//! `clean_text(clean_text(x)) == clean_text(x)`. It does not change letters (no case folding, no normalisation form: that needs a Unicode
//! table the workspace does not carry, and a name keeps the spelling its owner gave it).

/// How long a cleaned text may be: at most `chars` characters and at most `bytes` bytes (both apply).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextLimit {
    pub chars: usize,
    pub bytes: usize,
}

impl TextLimit {
    /// A name of an object, a list, a target (120 characters, as skyview's own limit).
    pub const NAME: TextLimit = TextLimit { chars: 120, bytes: 480 };
    /// A note (500 characters).
    pub const NOTE: TextLimit = TextLimit { chars: 500, bytes: 2000 };
    /// A short label or a word from a file (a column, a kind, a designation).
    pub const LABEL: TextLimit = TextLimit { chars: 64, bytes: 256 };
}

/// True for a character that is dropped without a trace.
fn is_dropped(c: char) -> bool {
    matches!(c,
        '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}'
        | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

/// Cleans `input` as the module says and cuts it to `limit`.
pub fn clean_text(input: &str, limit: TextLimit) -> String {
    let mut out = String::with_capacity(input.len().min(limit.bytes));
    let mut pending_space = false;
    let mut chars = 0usize;
    for c in input.chars() {
        if is_dropped(c) {
            continue;
        }
        if c.is_whitespace() || c.is_control() {
            // white space and the control characters that are not white space (NUL, ESC, ...) both end a word; only the first can be seen
            if c.is_whitespace() {
                pending_space = true;
            }
            continue;
        }
        let need = c.len_utf8() + usize::from(pending_space && !out.is_empty());
        if chars + usize::from(pending_space && !out.is_empty()) + 1 > limit.chars || out.len() + need > limit.bytes {
            break;
        }
        if pending_space && !out.is_empty() {
            out.push(' ');
            chars += 1;
        }
        pending_space = false;
        out.push(c);
        chars += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIG: TextLimit = TextLimit { chars: 10_000, bytes: 40_000 };

    #[test]
    fn plain_text_is_unchanged() {
        assert_eq!(clean_text("M 31 (Andromeda)", BIG), "M 31 (Andromeda)");
        assert_eq!(clean_text("Barnard\"s loop \\ NGC\\7000", BIG), "Barnard\"s loop \\ NGC\\7000");
        assert_eq!(clean_text("Nebulosa de Orión, ñ, 星雲, 🌌", BIG), "Nebulosa de Orión, ñ, 星雲, 🌌");
        assert_eq!(clean_text("<img src=x onerror=alert(1)>", BIG), "<img src=x onerror=alert(1)>"); // markup is shown, never removed
    }

    #[test]
    fn controls_and_nul_are_removed() {
        assert_eq!(clean_text("a\0b\u{1b}[31mc\u{7f}d\u{85}e", BIG), "ab[31mcd e");
    }

    #[test]
    fn bidi_overrides_and_zero_width_are_removed() {
        assert_eq!(clean_text("a\u{202E}b\u{202C}c\u{2066}d\u{2069}e\u{200E}f\u{200F}g\u{061C}h", BIG), "abcdefgh");
        assert_eq!(clean_text("M\u{200B}3\u{200C}1\u{200D}\u{2060}\u{FEFF}", BIG), "M31");
        assert_eq!(clean_text("x\u{E0041}\u{E007F}y", BIG), "xy");
    }

    #[test]
    fn line_and_paragraph_separators_and_whitespace_collapse() {
        assert_eq!(clean_text("  a \t\n\r b\u{2028}c\u{2029}d\u{00A0}\u{3000}e  ", BIG), "a b c d e");
        assert_eq!(clean_text("   ", BIG), "");
        assert_eq!(clean_text("", BIG), "");
    }

    #[test]
    fn the_length_is_capped_in_characters_and_in_bytes_never_inside_a_character() {
        assert_eq!(clean_text("abcdef", TextLimit { chars: 3, bytes: 100 }), "abc");
        assert_eq!(clean_text("ab cdef", TextLimit { chars: 3, bytes: 100 }), "ab"); // the cut before "c" leaves no trailing space
        assert_eq!(clean_text("星雲星雲", TextLimit { chars: 100, bytes: 7 }), "星雲"); // 3 bytes each: a third would be 9
        assert_eq!(clean_text("🌌🌌🌌", TextLimit { chars: 100, bytes: 9 }), "🌌🌌");
        assert_eq!(clean_text("abc", TextLimit { chars: 0, bytes: 100 }), "");
    }

    #[test]
    fn a_huge_input_is_read_only_as_far_as_the_limit() {
        let huge = "x".repeat(50_000_000);
        let t = std::time::Instant::now();
        assert_eq!(clean_text(&huge, TextLimit::NAME).chars().count(), 120);
        assert!(t.elapsed().as_secs() < 5);
    }

    /// A small deterministic generator, so the property tests need no extra crate and fail the same way every time.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        /// Mostly the awkward characters, some letters, some anything.
        fn ch(&mut self) -> char {
            const AWKWARD: &[char] = &[
                '\0', '\u{1}', '\t', '\n', '\r', '\u{1b}', '\u{7f}', '\u{85}', ' ', '\u{a0}', '\u{2028}', '\u{2029}', '\u{3000}', '\u{200b}', '\u{200d}',
                '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{feff}', '\u{061c}', '\u{e0041}', '"', '\\', '<', '>', '&', '\'', '=', '+', '@',
                'é', '星', '🌌', '\u{10ffff}', '\u{fffd}',
            ];
            match self.next() % 4 {
                0 => AWKWARD[(self.next() % AWKWARD.len() as u64) as usize],
                1 => (b'a' + (self.next() % 26) as u8) as char,
                2 => char::from_u32((self.next() % 0x11_0000) as u32).unwrap_or('?'),
                _ => ' ',
            }
        }
        fn string(&mut self, max: usize) -> String {
            let n = (self.next() % (max as u64 + 1)) as usize;
            (0..n).map(|_| self.ch()).collect()
        }
    }

    fn forbidden(c: char) -> bool {
        c.is_control() || is_dropped(c) || c == '\u{2028}' || c == '\u{2029}'
    }

    #[test]
    fn property_the_output_is_clean_capped_idempotent_and_never_panics() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for case in 0..20_000 {
            let s = rng.string(300);
            let limit = TextLimit { chars: (rng.next() % 150) as usize, bytes: (rng.next() % 300) as usize };
            let out = clean_text(&s, limit);
            assert!(out.chars().count() <= limit.chars, "case {case}: too many characters");
            assert!(out.len() <= limit.bytes, "case {case}: too many bytes");
            assert!(!out.chars().any(forbidden), "case {case}: a forbidden character in {out:?}");
            assert!(!out.starts_with(' ') && !out.ends_with(' '), "case {case}: untrimmed {out:?}");
            assert!(!out.contains("  "), "case {case}: a run of spaces in {out:?}");
            assert!(!out.chars().any(|c| c.is_whitespace() && c != ' '), "case {case}: other white space in {out:?}");
            assert_eq!(clean_text(&out, limit), out, "case {case}: not idempotent");
            // the cleaning never invents text: every character of the output was in the input
            assert!(out.chars().all(|c| c == ' ' || s.contains(c)), "case {case}: invented a character");
        }
    }

    #[test]
    fn property_text_without_awkward_characters_is_only_cut_never_changed() {
        let mut rng = Rng(42);
        for _ in 0..2_000 {
            let s: String = (0..(rng.next() % 80)).map(|_| (b'a' + (rng.next() % 26) as u8) as char).collect();
            assert_eq!(clean_text(&s, BIG), s);
        }
    }
}
