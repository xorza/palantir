//! Where text breaks into hard lines, for every metric, the byte map and the text field.
//!
//! **The breaks are the mandatory ones of UAX #14
//! ([LB4](https://www.unicode.org/reports/tr14/#LB4)) and the paragraph separators of UAX #9
//! ([P1](https://www.unicode.org/reports/tr9/#P1))**, so a line holds one bidi paragraph, which
//! cosmic asserts. Refused: `\n` and `\r` alone, as cosmic's `LineIter` splits; a separator kept at
//! the end of its line's text, which would shape as a glyph and let the caret stand after it.
//!
//! **A `\n\r` is two breaks**, as UAX #14 keeps a `\r\n` alone together
//! ([LB5](https://www.unicode.org/reports/tr14/#LB5)) and the grapheme clusters a caret steps by do
//! ([GB3](https://www.unicode.org/reports/tr29/#GB3)). Refused: cosmic's `LineIter`, which reads it
//! as one, so in `\n\r\n` a line starts inside the `\r\n`.

use std::iter;

/// Whether `c` ends a hard line, for a text field that keeps to one line or steps by lines: a
/// mandatory break of [UAX #14](https://www.unicode.org/reports/tr14/#LB4) or a paragraph separator of
/// [UAX #9](https://www.unicode.org/reports/tr9/#P1). A `\r\n` is one break of two.
pub const fn is_hard_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// The hard break `text` starts with, a `\r\n` whole; empty where it starts with none.
pub(super) fn leading_break(text: &str) -> &str {
    let len = match text.chars().next() {
        Some('\r') if text[1..].starts_with('\n') => 2,
        Some(c) if is_hard_break(c) => c.len_utf8(),
        _ => 0,
    };
    &text[..len]
}

/// The first hard line of `text`, the one a truncating fit keeps, without its break.
pub(super) fn first_line(text: &str) -> &str {
    &text[..text.find(is_hard_break).unwrap_or(text.len())]
}

/// The hard lines of `text`, each without its break; the line after a final break is kept though
/// empty.
pub(super) fn hard_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    iter::from_fn(move || {
        let from = rest?;
        let (line, after) = from.split_at(first_line(from).len());
        let ending = leading_break(after);
        rest = (!ending.is_empty()).then(|| &after[ending.len()..]);
        Some(line)
    })
}

#[cfg(test)]
mod tests {
    use crate::text::hard_lines::{hard_lines, is_hard_break, leading_break};

    /// Every character that ends a line, by a scan of them all.
    #[test]
    fn the_hard_breaks_are_these() {
        let breaks: String = (0..=u32::from(char::MAX))
            .filter_map(char::from_u32)
            .filter(|&c| is_hard_break(c))
            .collect();
        assert_eq!(
            breaks,
            "\n\u{b}\u{c}\r\u{1c}\u{1d}\u{1e}\u{85}\u{2028}\u{2029}"
        );
    }

    #[test]
    fn a_leading_break_is_one_character_or_a_crlf() {
        for (text, want) in [
            ("", ""),
            ("a\n", ""),
            ("\na", "\n"),
            ("\n\r", "\n"),
            ("\r", "\r"),
            ("\r\r\n", "\r"),
            ("\r\n\n", "\r\n"),
            ("\u{85}a", "\u{85}"),
            ("\u{2029}\u{2029}", "\u{2029}"),
        ] {
            assert_eq!(leading_break(text), want, "{text:?}");
        }
    }

    #[test]
    fn hard_lines_keep_a_crlf_whole_alone() {
        let cases: [(&str, &[&str]); 10] = [
            ("", &[""]),
            ("a\nb", &["a", "b"]),
            ("a\r\nb\n", &["a", "b", ""]),
            ("x\r", &["x", ""]),
            ("one\n\rtwo", &["one", "", "two"]),
            ("a\n\r\nb", &["a", "", "b"]),
            ("\r\r\n", &["", "", ""]),
            ("a\u{85}", &["a", ""]),
            ("a\u{2029}b", &["a", "b"]),
            ("a\u{1c}\u{2028}b", &["a", "", "b"]),
        ];
        for (text, want) in cases {
            assert_eq!(hard_lines(text).collect::<Vec<_>>(), want, "{text:?}");
        }
    }
}
