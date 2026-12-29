//! The public text-geometry surface: read-only caret placement, hit-testing and selection rects
//! over one shaped layout, reached through [`Recorder::probe_text`](crate::widget::Recorder::probe_text). The
//! cosmic-text buffer stays private to this folder.

mod text_row;

use std::cell::RefMut;
use std::iter;
use std::ops::Range;

use glam::Vec2;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::HAlign;
use crate::text::hard_lines::leading_break;
use crate::text::key::TextShapeKey;
use crate::text::probe::text_row::{PlacedGrapheme, TextRow};
use crate::text::run::TextRun;
use crate::text::shaper::ShaperInner;
use crate::text::text_cut::{CutEnd, ELLIPSIS, TextCut};
use crate::text::text_pos::{TextAffinity, TextPos};

/// Geometry queries over one shaped run, minted by [`Recorder::probe_text`](crate::widget::Recorder::probe_text).
///
/// **A live probe holds the shaper's exclusive borrow**, so it borrows the `Ui` mutably:
/// overlapping probes are E0499 at compile time, not a `RefCell` panic.
#[derive(Debug)]
pub struct TextProbe<'a> {
    size: Size,
    text: &'a str,
    /// Key of the buffer this probe answers against, kept even where nothing was shaped, since
    /// the metrics live on it. `None` only for a face the shaper can't be asked for, which gives
    /// a zero-height band ([`Self::line_height`]).
    key: Option<TextShapeKey>,
    /// The run's authored horizontal alignment. Not read off `key`: an unbounded key stores
    /// `Auto` for every alignment, which would put a right-aligned glyphless line's caret at the
    /// block's left edge.
    halign: HAlign,
    inner: RefMut<'a, ShaperInner>,
}

/// What a probe's run shaped to: its extent and the key of the buffer behind it.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProbedShape {
    pub(super) size: Size,
    pub(super) key: Option<TextShapeKey>,
}

impl<'a> TextProbe<'a> {
    /// `shape.key` is where [`TextShaper::layout`](crate::text::shaper::TextShaper::layout)
    /// just shaped or found `run`'s text through a checked lookup, holding `inner` since, so the
    /// buffer under it holds that text.
    pub(super) const fn new(
        run: &TextRun<'a>,
        shape: ProbedShape,
        inner: RefMut<'a, ShaperInner>,
    ) -> Self {
        Self {
            size: shape.size,
            text: run.text,
            key: shape.key,
            halign: run.align.halign(),
            inner,
        }
    }

    /// `Size::ZERO` for empty text.
    pub const fn size(&self) -> Size {
        self.size
    }

    fn line_height(&self) -> f32 {
        self.key.map_or(0.0, TextShapeKey::line_height)
    }

    /// Shaped run behind this layout; `None` on the mono metric, for empty text, and for a face
    /// the shaper can't be asked for. Mono is refused rather than missed: its key is real, so a
    /// buffer another caller shaped under it would give cosmic geometry against a mono extent.
    /// Every query reports in block-local coordinates, so each subtracts [`Shaped::left`] from
    /// the buffer's x, or adds it back.
    fn shaped(&self) -> Option<Shaped<'_>> {
        if self.text.is_empty() || self.inner.is_mono() {
            return None;
        }
        let key = self.key?;
        let run = self.inner.cosmic().probed_run(key);
        Some(Shaped {
            left: run.left,
            lines: LineMap::new(run.buffer, self.text, key.cut()),
        })
    }

    /// True where this run had nothing to shape (no bytes, or a face with no usable size).
    const fn shapes_nothing(&self) -> bool {
        self.text.is_empty() || self.key.is_none()
    }

    /// Caret-x for a layout with no shaped buffer. Production reaches this for runs that shape
    /// nothing: the block is zero-width and the only position is its origin. The mono metric
    /// also lands here, answered by `mono` (named by full path; its module is gated out of
    /// production). Anything else is a wiring bug: the gate asks which metric measured the run,
    /// not whether the text is empty, so a cosmic run that lost its buffer trips the assertion.
    fn unshaped_caret_x(&self, byte_offset: usize) -> f32 {
        #[cfg(feature = "internals")]
        #[expect(
            clippy::absolute_paths,
            reason = "a gated statement names the path inline instead of a cfg'd import"
        )]
        if let Some(key) = self.key.filter(|_| self.inner.is_mono()) {
            return crate::text::mono::single_line_caret_x(self.text, byte_offset, key.font_size());
        }
        assert!(
            self.shapes_nothing(),
            "a shapeable run with no shaped buffer requires the mono metric \
             (caret at byte {byte_offset})",
        );
        0.0
    }

    /// [`Self::unshaped_caret_x`]'s inverse; production answers byte 0.
    fn unshaped_hit(&self, target_x: f32) -> TextPos {
        #[cfg(feature = "internals")]
        #[expect(
            clippy::absolute_paths,
            reason = "a gated statement names the path inline instead of a cfg'd import"
        )]
        if let Some(key) = self.key.filter(|_| self.inner.is_mono()) {
            return crate::text::mono::hit(self.text, target_x, key.font_size());
        }
        assert!(
            self.shapes_nothing(),
            "a shapeable run with no shaped buffer requires the mono metric \
             (hit-test at x {target_x})",
        );
        TextPos::downstream(0)
    }

    /// Where the caret sits at `byte_offset`, clamped to the run. A byte where a soft wrap drops
    /// nothing names the end of one row and the start of the next, and this answers the start of
    /// the next; a byte whose blank the wrap dropped sits at the end of the row before it.
    pub fn caret_at(&self, byte_offset: usize) -> Caret {
        self.caret(TextPos::downstream(byte_offset))
    }

    /// [`Self::caret_at`] on the side `pos` names. The mono and empty-text path is 1D
    /// (`y_top = 0`, flat per-byte `x`).
    #[doc(hidden)]
    pub fn caret(&self, pos: TextPos) -> Caret {
        let Some(shaped) = self.shaped() else {
            return Caret {
                x: self.unshaped_caret_x(pos.byte),
                y_top: 0.0,
                line_height: self.line_height(),
            };
        };
        let cursor = shaped.lines.cursor(pos.byte);
        let row = shaped.lines.row(cursor, pos.affinity);
        Caret {
            // A glyphless line has no glyph to hang the caret on: it goes where per-line align
            // puts the first typed glyph, block-local already.
            x: if row.run.glyphs.is_empty() {
                empty_line_x(self.size.w, self.halign)
            } else {
                row.caret_x(cursor.index, pos.affinity) - shaped.left
            },
            y_top: row.run.line_top,
            line_height: row.run.line_height,
        }
    }

    /// The byte offset `pos` lands on, in run-local coordinates (click-to-caret), clamped to the
    /// run: past an edge of a row, that edge's end of it. At a soft wrap the end of the upper row
    /// and the start of the lower are one byte, which [`Self::caret_at`] puts on the lower.
    pub fn byte_at(&self, pos: Vec2) -> usize {
        self.hit(pos).byte
    }

    /// [`Self::byte_at`] with the side `point` hit it from, so [`Self::caret`] answers on the row
    /// under the point. The mono and empty-text path scans one dimension by
    /// `x ÷ 0.5·font_size` and ignores `y`.
    #[doc(hidden)]
    pub fn hit(&self, point: Vec2) -> TextPos {
        let Some(Shaped { left, lines }) = self.shaped() else {
            return self.unshaped_hit(point.x);
        };
        if point.y < 0.0 {
            return TextPos::downstream(0);
        }
        let Some(run) = lines
            .buffer
            .layout_runs()
            .find(|run| point.y < run.line_top + run.line_height)
        else {
            return TextPos::upstream(lines.end());
        };
        let line = run.line_i;
        let row = TextRow::of_line(lines.buffer, line)
            .find(|row| point.y < row.run.line_top + row.run.line_height)
            .expect("the line's rows are the buffer's runs, and one of them held the point");
        lines.pos(line, row.hit(point.x + left))
    }

    /// The first and last position on the visual row `pos` sits on, the blanks its wrap dropped
    /// left out; the whole text on the 1D mono and empty-text path.
    #[doc(hidden)]
    pub fn row_range(&self, pos: TextPos) -> Range<TextPos> {
        let Some(Shaped { lines, .. }) = self.shaped() else {
            return TextPos::downstream(0)..TextPos::upstream(self.text.len());
        };
        let cursor = lines.cursor(pos.byte);
        let row = lines.row(cursor, pos.affinity);
        lines.pos(cursor.line, row.start)..lines.pos(cursor.line, row.end)
    }

    /// Whether the hard line at `pos` runs from right to left: the direction of its paragraph, which
    /// its first strong character sets, whatever the run under `pos` reads. False on the mono and
    /// empty-text path.
    #[doc(hidden)]
    pub fn is_rtl(&self, pos: TextPos) -> bool {
        self.shaped().is_some_and(|Shaped { lines, .. }| {
            let cursor = lines.cursor(pos.byte);
            lines.row(cursor, pos.affinity).run.rtl
        })
    }

    /// Rewrites `out` with every rect covering `range`, one per visual line, in run-local
    /// coordinates; `range` is clamped. The caller keeps `out`, so nothing allocates per frame
    /// (`long_multiline_selection_alloc_free` pins it).
    pub fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>) {
        out.clear();
        if range.is_empty() {
            return;
        }
        let Some(Shaped { left, lines }) = self.shaped() else {
            // No shaped buffer: mono lays the band out 1D, empty text collapses it.
            let x0 = self.unshaped_caret_x(range.start);
            let x1 = self.unshaped_caret_x(range.end);
            out.push(Rect::new(x0, 0.0, x1 - x0, self.line_height()));
            return;
        };
        let buffer = lines.buffer;
        let selection = lines.cursor(range.start)..lines.cursor(range.end);
        let runs = buffer.layout_runs();
        for run in runs.take_while(|run| run.line_i <= selection.end.line) {
            push_run_selection_rects(&run, &selection, out);
        }
        // Back from buffer space to block-local, as `caret_at` reports.
        for rect in out {
            rect.min.x -= left;
        }
    }
}

/// Where a caret sits inside a run: top-left in run-local pixels plus its visual line's height
/// as laid out (font fallback shifts ascent and descent), so it matches the glyphs beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    /// Horizontal position in the block's local logical pixels.
    pub x: f32,
    /// Top of the caret, on the same axes.
    pub y_top: f32,
    /// Height of the line the caret sits on, as laid out.
    pub line_height: f32,
}

/// Where the caret on a zero-glyph line sits in a block `block_w` wide (cosmic reports `x = 0`).
/// Measured against the block, not the wrap width, or the owner's alignment would apply twice.
fn empty_line_x(block_w: f32, halign: HAlign) -> f32 {
    match halign {
        HAlign::Center => block_w * 0.5,
        HAlign::Right => block_w,
        HAlign::Auto | HAlign::Left | HAlign::Stretch => 0.0,
    }
}

fn push_run_selection_rects(
    run: &cosmic_text::LayoutRun<'_>,
    selection: &Range<cosmic_text::Cursor>,
    out: &mut Vec<Rect>,
) {
    let Range {
        start: cursor_start,
        end: cursor_end,
    } = *selection;
    // Runs outside the selected lines are rejected first, as cosmic-text's editor
    // does: the per-grapheme test below treats a run whose line differs from both
    // cursors as fully selected.
    if run.line_i < cursor_start.line || run.line_i > cursor_end.line {
        return;
    }
    let from_its_start = run.line_i > cursor_start.line || cursor_start.index == 0;
    let to_its_end = run.line_i < cursor_end.line || cursor_end.index >= run.text.len();
    if from_its_start && to_its_end {
        push_band(run, text_row::extent(run), out);
        return;
    }
    let mut band: Option<Range<f32>> = None;
    for PlacedGrapheme {
        bytes, x, width, ..
    } in text_row::graphemes(run)
    {
        let is_selected = (cursor_start.line != run.line_i || bytes.end > cursor_start.index)
            && (cursor_end.line != run.line_i || bytes.start < cursor_end.index);
        let so_far = band.take();
        if is_selected {
            let right = x + width;
            band = Some(match so_far {
                Some(so_far) => so_far.start.min(x)..so_far.end.max(right),
                None => x..right,
            });
        } else if let Some(ended) = so_far {
            push_band(run, ended, out);
        }
    }
    if let Some(ended) = band {
        push_band(run, ended, out);
    }
}

/// The rect of `run`'s line over `band`, its x range, unless it is empty.
fn push_band(run: &cosmic_text::LayoutRun<'_>, band: Range<f32>, out: &mut Vec<Rect>) {
    let width = band.end - band.start;
    if width > 0.0 {
        out.push(Rect::new(band.start, run.line_top, width, run.line_height));
    }
}

#[derive(Clone, Copy, Debug)]
struct Shaped<'a> {
    left: f32,
    lines: LineMap<'a>,
}

/// Byte offsets into a run's source text and cosmic `Cursor`s into its buffer,
/// mapped through the buffer's lines, which are the text's
/// [`hard_lines`](crate::text::hard_lines), and the breaks the text holds between them.
/// A truncated run is one line and shapes `prefix + "…"`, or `prefix + "…" + suffix` for a middle
/// cut, so the shown text matches the source up to [`Self::shown`] and again along
/// [`Self::suffix`]; an offset in between maps to the end of the prefix.
#[derive(Clone, Copy, Debug)]
struct LineMap<'a> {
    buffer: &'a cosmic_text::Buffer,
    text: &'a str,
    /// Source bytes the buffer shows from the start, on a char boundary.
    shown: usize,
    /// The source's first line kept after a middle cut's `…`.
    suffix: Option<CutSuffix>,
}

/// The source's bytes `src_start..src_start + len`, which the buffer shows from its byte
/// `buf_start` on.
#[derive(Clone, Copy, Debug)]
struct CutSuffix {
    buf_start: usize,
    src_start: usize,
    len: usize,
}

impl<'a> LineMap<'a> {
    /// The map over `buffer`, whose truncating fit kept `cut` of `text`; with no cut the
    /// buffer was set from `text` whole.
    fn new(buffer: &'a cosmic_text::Buffer, text: &'a str, cut: Option<TextCut>) -> Self {
        let (shown, suffix) = match cut {
            None => (text.len(), None),
            Some(TextCut { prefix_end, end }) => {
                debug_assert_eq!(buffer.lines.len(), 1, "a cut keeps one line");
                let prefix_end = prefix_end as usize;
                let suffix = match end {
                    CutEnd::Flush | CutEnd::Ellipsis => None,
                    CutEnd::Joined { suffix_start } => {
                        let buf_start = prefix_end + ELLIPSIS.len();
                        Some(CutSuffix {
                            buf_start,
                            src_start: suffix_start as usize,
                            len: buffer.lines[0].text().len() - buf_start,
                        })
                    }
                };
                (prefix_end, suffix)
            }
        };
        Self {
            buffer,
            text,
            shown,
            suffix,
        }
    }

    fn cursor(&self, byte_offset: usize) -> cosmic_text::Cursor {
        let byte_offset = match self.suffix {
            Some(suffix) if byte_offset >= suffix.src_start => {
                suffix.buf_start + (byte_offset - suffix.src_start).min(suffix.len)
            }
            _ => byte_offset.min(self.shown),
        };
        let (mut line, mut start) = (0, 0);
        for (idx, next) in self.starts().enumerate().skip(1) {
            if byte_offset < next {
                break;
            }
            (line, start) = (idx, next);
        }
        cosmic_text::Cursor::new(line, (byte_offset - start).min(self.line_len(line)))
    }

    /// The byte each of the buffer's lines starts at.
    fn starts(&self) -> impl Iterator<Item = usize> {
        let mut start = 0;
        iter::once(0).chain(self.buffer.lines.windows(2).map(move |pair| {
            let end = start + pair[0].text().len();
            start = end + leading_break(&self.text[end..]).len();
            start
        }))
    }

    fn line_len(&self, line: usize) -> usize {
        self.buffer
            .lines
            .get(line)
            .map_or(0, |line| line.text().len())
    }

    /// The row of `cursor`'s hard line that shows its index: the last that starts at or before it,
    /// or the row above for the upstream side of a wrap that dropped nothing between the two; the
    /// line's first row for an index in blanks dropped ahead of it.
    fn row(&self, cursor: cosmic_text::Cursor, affinity: TextAffinity) -> TextRow<'a> {
        let mut kept: Option<TextRow<'a>> = None;
        for row in TextRow::of_line(self.buffer, cursor.line) {
            if let Some(above) = &kept {
                let start = row.start.byte;
                let ends_above = affinity == TextAffinity::Upstream && above.end.byte == start;
                if start > cursor.index || (start == cursor.index && ends_above) {
                    break;
                }
            }
            kept = Some(row);
        }
        kept.expect("every hard line lays out at least one row")
    }

    /// `pos` in hard line `line`, as a position in the source.
    fn pos(&self, line: usize, pos: TextPos) -> TextPos {
        TextPos {
            byte: self.byte(cosmic_text::Cursor::new(line, pos.byte)),
            affinity: pos.affinity,
        }
    }

    /// The source byte the shown text ends at.
    fn end(&self) -> usize {
        let last = self.buffer.lines.len().saturating_sub(1);
        self.byte(cosmic_text::Cursor::new(last, usize::MAX))
    }

    fn byte(&self, cursor: cosmic_text::Cursor) -> usize {
        let start = self
            .starts()
            .nth(cursor.line)
            .expect("the cursor names a line of the buffer");
        let byte_offset = start + cursor.index.min(self.line_len(cursor.line));
        match self.suffix {
            Some(suffix) if byte_offset >= suffix.buf_start => {
                suffix.src_start + (byte_offset - suffix.buf_start)
            }
            _ => byte_offset.min(self.shown),
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use super::*;

    impl TextProbe<'_> {
        /// Raw shaped buffer for in-tree cross-checks; test-only so no cosmic types leak.
        pub fn buffer_for_test(&self) -> Option<&cosmic_text::Buffer> {
            self.shaped().map(|shaped| shaped.lines.buffer)
        }

        /// The key a caller can replay this run through, or `None` where no buffer backs it.
        pub fn shaped_key(&self) -> Option<TextShapeKey> {
            self.shaped().and(self.key)
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use super::*;

    /// The rects `selection` covers on `run`, for `text::tests::geometry` to run over a run it
    /// builds.
    pub fn run_selection_rects(
        run: &cosmic_text::LayoutRun<'_>,
        selection: &Range<cosmic_text::Cursor>,
        out: &mut Vec<Rect>,
    ) {
        push_run_selection_rects(run, selection, out);
    }

    /// The byte/`Cursor` mapping over a shaped `buffer`, for `text::tests::geometry`.
    pub fn cursor_from_byte(
        buffer: &cosmic_text::Buffer,
        text: &str,
        byte_offset: usize,
    ) -> cosmic_text::Cursor {
        LineMap::new(buffer, text, None).cursor(byte_offset)
    }

    pub fn cursor_to_byte(
        buffer: &cosmic_text::Buffer,
        text: &str,
        cursor: cosmic_text::Cursor,
    ) -> usize {
        LineMap::new(buffer, text, None).byte(cursor)
    }
}

#[cfg(test)]
mod tests;
