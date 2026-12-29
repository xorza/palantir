//! Reads a shaped `Buffer`'s measured size, glyph block origin and wrap floor. Nothing here
//! borrows the measurer, so shaping paths call it while holding its other fields mutably.

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::text::extent::{self, TextExtent};
use crate::text::root::TextRoot;
use crate::text::wrap::{self, WrapFloor};
use cosmic_text::Buffer;

/// Measured facts of a shaped `buffer`. Not a [`TextRoot`]: only an unbounded buffer is a
/// run's root, lifted through [`Self::root`].
#[derive(Clone, Copy, Debug)]
pub(super) struct ShapedGeometry {
    pub(super) size: Size,
    /// Widest unbreakable segment, present exactly when `floor` asked for it
    /// ([`TextRoot::intrinsic_min`]).
    pub(super) intrinsic_min: Option<f32>,
    pub(super) single_line: bool,
    /// See [`ShapedBuffer::left`](crate::text::cosmic::cache_entry::ShapedBuffer::left).
    pub(super) left: f32,
}

impl ShapedGeometry {
    /// Measures a shaped `buffer`: the union of its lines' glyph spans (ceil'd) plus, when
    /// `floor` asks, the widest unbreakable segment as a wrap floor. `scratch` is that scan's.
    ///
    /// Width is `right - left` across every line, not `right`: cosmic anchors a
    /// line by alignment and direction, so `right` alone includes the leading gap.
    /// Glyphless lines are skipped, or a zero-width span at 0 would drag `left` to
    /// the origin. The width is no less than cosmic's own sum of a line, `LayoutRun::line_w`, which
    /// it adds word by word, the order it wraps by, so a run offered its width keeps its lines.
    /// Refused: a sub-pixel slack, a tolerance that lets a line pass its offer.
    pub(super) fn of(buffer: &Buffer, floor: WrapFloor, scratch: &mut SegmentScratch) -> Self {
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut line_w = 0.0_f32;
        let mut total_h = 0.0_f32;
        let mut runs = 0usize;
        for run in buffer.layout_runs() {
            runs += 1;
            line_w = line_w.max(run.line_w);
            total_h = total_h.max(run.line_top + run.line_height);
            for glyph in run.glyphs {
                left = left.min(glyph.x);
                right = right.max(glyph.x + glyph.w);
            }
        }
        let block_height = extent::block_height(buffer.metrics().line_height, runs);
        debug_assert_eq!(
            block_height,
            total_h.ceil(),
            "every run takes the buffer's one line height"
        );
        // No glyphs anywhere (empty, or only newlines): an empty block at the origin.
        let (left, width) = if left <= right {
            (left, line_w.max(right - left))
        } else {
            (0.0, 0.0)
        };
        Self {
            size: Size::new(width.ceil(), block_height),
            intrinsic_min: (floor == WrapFloor::Scan).then(|| scratch.intrinsic_min_width(buffer)),
            single_line: runs <= 1,
            left,
        }
    }

    pub(super) const fn extent(self, ink: Spacing) -> TextExtent {
        TextExtent {
            size: self.size,
            ink,
        }
    }

    /// These facts as a run's unbounded shape, its glyphs' `ink` past the block; sound only for
    /// a buffer shaped without a width.
    pub(super) const fn root(self, ink: Spacing) -> TextRoot {
        TextRoot {
            extent: self.extent(ink),
            intrinsic_min: self.intrinsic_min,
            single_line: self.single_line,
        }
    }
}

/// Retained scratch for [`Self::intrinsic_min_width`].
#[derive(Debug, Default)]
pub(super) struct SegmentScratch {
    breaks: Vec<usize>,
    order: Vec<usize>,
}

impl SegmentScratch {
    /// Width of the widest segment no line break can split (min-content). Trailing whitespace
    /// is excluded: UAX #14 breaks *after* a space, so it hangs; interior non-breaking
    /// whitespace counts.
    ///
    /// **Reported on the whole-pixel grid, rounded up.** `WrapWithOverflow` floors
    /// its width here and `F32Px::canonical_px` snaps down, so a raw 57.4
    /// would become 57 and break the segment the floor keeps whole.
    ///
    /// **Scanned in logical order.** Glyphs arrive visually; in a right-to-left run
    /// a segment's logical first glyph (the one a break offset names) is visited
    /// last, so a visual scan would merge two words.
    pub(super) fn intrinsic_min_width(&mut self, buffer: &Buffer) -> f32 {
        let Self { breaks, order } = self;
        let mut intrinsic_min = 0.0_f32;
        for run in buffer.layout_runs() {
            breaks.clear();
            breaks.extend(wrap::break_offsets(run.text));
            order.clear();
            order.extend(0..run.glyphs.len());
            // The index breaks ties without the allocation a stable sort needs.
            order.sort_unstable_by_key(|&idx| (run.glyphs[idx].start, idx));
            let mut segment_w = 0.0_f32;
            let mut trailing_space_w = 0.0_f32;
            // The start of the cluster the last glyph lies in: a break offset opens a segment at
            // the first of its cluster's glyphs, as each names it.
            let mut cluster = None;
            for &idx in order.iter() {
                let g = &run.glyphs[idx];
                if cluster != Some(g.start) && breaks.binary_search(&g.start).is_ok() {
                    intrinsic_min = intrinsic_min.max(segment_w);
                    segment_w = 0.0;
                    trailing_space_w = 0.0;
                }
                cluster = Some(g.start);
                if run.text[g.start..g.end].chars().all(char::is_whitespace) {
                    trailing_space_w += g.w;
                } else {
                    segment_w += trailing_space_w + g.w;
                    trailing_space_w = 0.0;
                }
            }
            intrinsic_min = intrinsic_min.max(segment_w);
        }
        intrinsic_min.ceil()
    }
}

/// Right edge (widest `x + w`) of a shaped buffer's first layout run, or `0.0` when empty.
///
/// For the one-glyph probe [`CosmicMeasure::ellipsis_advance`](crate::text::cosmic::CosmicMeasure::ellipsis_advance)
/// shapes, whose line starts at 0; [`ShapedGeometry::of`] spans `left..right` since width-bounded
/// buffers may be anchored away from 0.
pub(super) fn first_line_right(buffer: &Buffer) -> f32 {
    buffer
        .layout_runs()
        .next()
        .and_then(|r| r.glyphs.iter().map(|g| g.x + g.w).reduce(f32::max))
        .unwrap_or(0.0)
}
