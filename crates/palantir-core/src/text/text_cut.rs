//! [`TextCut`]: which bytes of its text a truncating fit shows.

use crate::text::hard_lines::{first_line, leading_break};

pub(super) const ELLIPSIS: &str = "…";

/// What a truncating fit shows of a text: a prefix, and what follows it. It names the shape: two
/// widths, or two fits, that show the same are one shape.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) struct TextCut {
    /// The text's bytes `..prefix_end` are shown.
    pub(super) prefix_end: u32,
    pub(super) end: CutEnd,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum CutEnd {
    /// Nothing: a clip.
    Flush,
    /// The ellipsis.
    Ellipsis,
    /// The ellipsis, then the text's bytes from `suffix_start` to the end of its first line.
    Joined { suffix_start: u32 },
}

impl TextCut {
    /// Append what this shows of `text` to `out`.
    pub(super) fn write_shown(self, text: &str, out: &mut String) {
        out.push_str(&text[..self.prefix_end as usize]);
        match self.end {
            CutEnd::Flush => {}
            CutEnd::Ellipsis => out.push_str(ELLIPSIS),
            CutEnd::Joined { suffix_start } => {
                out.push_str(ELLIPSIS);
                out.push_str(&first_line(text)[suffix_start as usize..]);
            }
        }
    }

    /// Whether `shown` is what this shows of `text`, which can be another text than the one it was
    /// cut from.
    pub(super) fn shows(self, shown: &str, text: &str) -> bool {
        let Some(after) = text
            .get(..self.prefix_end as usize)
            .and_then(|prefix| shown.strip_prefix(prefix))
        else {
            return false;
        };
        let suffix = after.strip_prefix(ELLIPSIS);
        match self.end {
            CutEnd::Flush => after.is_empty(),
            CutEnd::Ellipsis => suffix == Some(""),
            CutEnd::Joined { suffix_start } => {
                let rest = suffix
                    .and_then(|suffix| text.get(suffix_start as usize..)?.strip_prefix(suffix));
                rest.is_some_and(|rest| rest.is_empty() || !leading_break(rest).is_empty())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::text::text_cut::{CutEnd, TextCut};

    /// `héllo wörld` holds its two-byte letters at bytes 1 and 8, and ends at byte 13.
    #[test]
    fn a_cut_shows_its_prefix_its_ellipsis_and_the_end_of_the_first_line() {
        let text = "héllo wörld\nsecond";
        let joined = |suffix_start| CutEnd::Joined { suffix_start };
        for (prefix_end, end, want) in [
            (3, CutEnd::Flush, "hé"),
            (3, CutEnd::Ellipsis, "hé…"),
            (0, CutEnd::Ellipsis, "…"),
            (0, CutEnd::Flush, ""),
            (3, joined(10), "hé…rld"),
            (0, joined(12), "…d"),
        ] {
            let cut = TextCut { prefix_end, end };
            let mut shown = String::new();
            cut.write_shown(text, &mut shown);
            assert_eq!(shown, want);
            assert!(cut.shows(want, text), "{want:?}");
            assert!(cut.shows(want, "héllo wörld"), "{want:?} of one line");
            for other in ["hé", "hé…", "…", "", "hé…rld", "…d", "hé…rl"] {
                assert_eq!(
                    cut.shows(other, text),
                    other == want,
                    "{other:?} for {want:?}"
                );
            }
        }
    }

    /// A text that shares a cut's key without sharing its bytes: shorter than the cut, split
    /// inside a letter, or of another line end.
    #[test]
    fn a_cut_of_another_text_shows_nothing_of_it() {
        let cut = TextCut {
            prefix_end: 2,
            end: CutEnd::Joined { suffix_start: 4 },
        };
        for (text, shows) in [
            ("abcdef", true),
            ("abcdeX", false),
            ("abcdefg", false),
            ("abcdef\ng", true),
            ("abc", false),
            ("a", false),
            ("aé", false),
            ("abXYef", true),
            ("Xbcdef", false),
        ] {
            assert_eq!(cut.shows("ab…ef", text), shows, "{text:?}");
        }
    }
}
