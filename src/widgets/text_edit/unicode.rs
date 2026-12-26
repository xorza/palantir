//! Unicode helpers for the edit buffer: grapheme and word boundaries, the double-click word range, and the single-line scrub.

use crate::text::hard_lines::is_hard_break;
use std::borrow::Cow;
use std::ops;
use unicode_segmentation::UnicodeSegmentation;

/// Replaces line breaks with spaces so a single-line field never holds one; borrows when break-free.
pub(crate) fn sanitize_single_line(s: &str) -> Cow<'_, str> {
    if !s.contains(is_hard_break) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    push_single_line(&mut out, s);
    Cow::Owned(out)
}

/// [`sanitize_single_line`] of `s` onto the end of `out`.
pub(super) fn push_single_line(out: &mut String, s: &str) {
    if !s.contains(is_hard_break) {
        out.push_str(s);
        return;
    }
    let mut prev_was_break = false;
    for ch in s.chars() {
        if is_hard_break(ch) {
            if !prev_was_break {
                out.push(' ');
            }
            prev_was_break = true;
        } else {
            out.push(ch);
            prev_was_break = false;
        }
    }
}

/// Next grapheme-cluster boundary strictly after `offset` (clamped to
/// `text.len()`). Both `expect`s are unreachable: the cursor holds the whole
/// string as one chunk.
pub(super) fn next_grapheme_boundary(text: &str, offset: usize) -> usize {
    if offset >= text.len() {
        return text.len();
    }
    let mut cursor = unicode_segmentation::GraphemeCursor::new(offset, text.len(), true);
    cursor
        .next_boundary(text, 0)
        .expect(CHUNK_IS_WHOLE)
        .expect("an offset inside the text is always followed by a boundary")
}

pub(super) fn prev_grapheme_boundary(text: &str, offset: usize) -> usize {
    if offset == 0 {
        return 0;
    }
    let mut cursor = unicode_segmentation::GraphemeCursor::new(offset, text.len(), true);
    cursor
        .prev_boundary(text, 0)
        .expect(CHUNK_IS_WHOLE)
        .expect("a nonzero offset is always preceded by a boundary")
}

/// `offset`, clamped to `text`, moved back to the start of the grapheme cluster it falls in.
pub(super) fn floor_grapheme_boundary(text: &str, offset: usize) -> usize {
    let offset = text.floor_char_boundary(offset);
    let mut cursor = unicode_segmentation::GraphemeCursor::new(offset, text.len(), true);
    if cursor.is_boundary(text, 0).expect(CHUNK_IS_WHOLE) {
        offset
    } else {
        prev_grapheme_boundary(text, offset)
    }
}

const CHUNK_IS_WHOLE: &str =
    "the cursor holds the whole string as one chunk, so it cannot need more context";

/// What one UAX #29 word-bound segment is for caret motion; classified per segment, so `3.14` is one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentKind {
    Whitespace,
    Word,
    Other,
}

impl SegmentKind {
    /// A segment is homogeneous, so its first character settles whitespace; a word may carry `'` or `.`.
    fn of(segment: &str) -> Self {
        match segment.chars().next() {
            Some(c) if c.is_whitespace() => Self::Whitespace,
            Some(_) if segment.chars().any(|c| c.is_alphanumeric() || c == '_') => Self::Word,
            _ => Self::Other,
        }
    }
}

/// Walks `segments` past whitespace, then across one run, and answers `edge`
/// of the last segment consumed (`None` if only whitespace remained). A
/// punctuation run crosses as one, so `Ctrl+Right` over `-->` crosses the arrow.
fn scan_run<'a>(
    segments: impl Iterator<Item = (usize, &'a str)>,
    edge: impl Fn(usize, &'a str) -> usize,
) -> Option<usize> {
    let mut segments =
        segments.skip_while(|(_, segment)| SegmentKind::of(segment) == SegmentKind::Whitespace);
    let (i, segment) = segments.next()?;
    let mut pos = edge(i, segment);
    if SegmentKind::of(segment) == SegmentKind::Other {
        for (i, segment) in segments {
            if SegmentKind::of(segment) != SegmentKind::Other {
                break;
            }
            pos = edge(i, segment);
        }
    }
    Some(pos)
}

/// Forward word boundary: skips whitespace, then one run; `text.len()` if only whitespace remains.
///
/// Both ways segment from the edge of the hard line, which no word crosses (UAX #29 WB3a, WB3b), as
/// a cut at `from` would read half a word: the `.14` of `3.14` starts with a lone mark.
pub(super) fn next_word_boundary(text: &str, from: usize) -> usize {
    let start = line_range_at(text, from).start;
    let segments = text[start..]
        .split_word_bound_indices()
        .map(|(i, segment)| (start + i, segment))
        .skip_while(|(i, segment)| i + segment.len() <= from);
    scan_run(segments, |i, segment| i + segment.len()).unwrap_or(text.len())
}

pub(super) fn prev_word_boundary(text: &str, from: usize) -> usize {
    let end = line_range_at(text, from).end;
    let segments = text[..end]
        .split_word_bound_indices()
        .rev()
        .skip_while(|(i, _)| *i >= from);
    scan_run(segments, |i, _| i).unwrap_or(0)
}

/// The hard line holding `byte`, its break not included: what a triple-click selects in a
/// multi-line field, as in cosmic-text and Firefox's `<textarea>`. A byte inside a `\r\n` is on the
/// line before it.
pub(super) fn line_range_at(text: &str, byte: usize) -> ops::Range<usize> {
    let mut byte = byte.min(text.len());
    if text[..byte].ends_with('\r') && text[byte..].starts_with('\n') {
        byte -= 1;
    }
    let start = text[..byte]
        .char_indices()
        .rfind(|&(_, c)| is_hard_break(c))
        .map_or(0, |(at, c)| at + c.len_utf8());
    let end = text[byte..]
        .find(is_hard_break)
        .map_or(text.len(), |at| byte + at);
    start..end
}

/// The run that holds the character at `byte`; whitespace and the text's end collapse to
/// `byte..byte`.
pub(super) fn word_range_at(text: &str, byte: usize) -> ops::Range<usize> {
    let byte = byte.min(text.len());
    let mut segments = text.split_word_bound_indices().peekable();
    while let Some((start, segment)) = segments.next() {
        let kind = SegmentKind::of(segment);
        let mut end = start + segment.len();
        if kind == SegmentKind::Other {
            while segments
                .peek()
                .is_some_and(|(_, next)| SegmentKind::of(next) == SegmentKind::Other)
            {
                let (i, next) = segments.next().expect("peeked");
                end = i + next.len();
            }
        }
        if byte < end {
            if kind != SegmentKind::Whitespace {
                return start..end;
            }
            break;
        }
    }
    byte..byte
}
