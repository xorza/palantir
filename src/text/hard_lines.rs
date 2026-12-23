//! Where text breaks into hard lines, for every metric.
//!
//! **A `\n\r` is two breaks**, as UAX #14 keeps a `\r\n` alone together
//! ([LB5](https://www.unicode.org/reports/tr14/#LB5)) and the grapheme clusters a caret steps by do
//! ([GB3](https://www.unicode.org/reports/tr29/#GB3)). Refused: cosmic's `LineIter`, which reads it
//! as one, so in `\n\r\n` a line starts inside the `\r\n`.

use cosmic_text::LineEnding;
use std::iter;

/// One hard line and what ends it, [`LineEnding::None`] on the last alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HardLine<'a> {
    pub(super) text: &'a str,
    pub(super) ending: LineEnding,
}

/// The hard lines of `text`, split at `\n`, `\r` and `\r\n`; the line after a final break is kept
/// though empty.
pub(super) fn hard_lines(text: &str) -> impl Iterator<Item = HardLine<'_>> {
    let mut rest = Some(text);
    iter::from_fn(move || {
        let line = rest?;
        let Some(at) = line.find(['\r', '\n']) else {
            rest = None;
            return Some(HardLine {
                text: line,
                ending: LineEnding::None,
            });
        };
        let after = &line[at..];
        let ending = if after.starts_with("\r\n") {
            LineEnding::CrLf
        } else if after.starts_with('\r') {
            LineEnding::Cr
        } else {
            LineEnding::Lf
        };
        rest = Some(&after[ending.as_str().len()..]);
        Some(HardLine {
            text: &line[..at],
            ending,
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::text::hard_lines::{HardLine, hard_lines};
    use cosmic_text::LineEnding::{self, Cr, CrLf, Lf, None};

    #[test]
    fn hard_lines_keep_a_crlf_whole_alone() {
        let cases: [(&str, &[(&str, LineEnding)]); 7] = [
            ("", &[("", None)]),
            ("a\nb", &[("a", Lf), ("b", None)]),
            ("a\r\nb\n", &[("a", CrLf), ("b", Lf), ("", None)]),
            ("x\r", &[("x", Cr), ("", None)]),
            ("one\n\rtwo", &[("one", Lf), ("", Cr), ("two", None)]),
            ("a\n\r\nb", &[("a", Lf), ("", CrLf), ("b", None)]),
            ("\r\r\n", &[("", Cr), ("", CrLf), ("", None)]),
        ];
        for (text, want) in cases {
            let lines: Vec<_> = hard_lines(text)
                .map(|HardLine { text, ending }| (text, ending))
                .collect();
            assert_eq!(lines, want, "{text:?}");
        }
    }
}
