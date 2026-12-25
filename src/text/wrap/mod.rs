//! Wrap policy: [`TextWrap`], the sizes each policy derives from an unbounded root measurement,
//! and the break rule those sizes are measured against.

use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::HAlign;
use crate::primitives::math::num::F32Px;
use crate::text::extent::TextExtent;
use crate::text::key::WrapBound;
use crate::text::root::TextRoot;

/// Byte offsets in `text` that open a new unbreakable segment: the UAX #14 break opportunities
/// minus the terminal one at `text.len()`.
///
/// The one statement of where a line may break. Whitespace is not trimmed; the opportunity falls
/// after a space, so it ends its segment.
pub(super) fn break_offsets(text: &str) -> impl Iterator<Item = usize> + '_ {
    unicode_linebreak::linebreaks(text)
        .map(|(offset, _)| offset)
        .filter(|&offset| offset < text.len())
}

/// Whether a shape pays for the segment scan behind [`TextRoot::intrinsic_min`].
///
/// Not part of [`TextShapeRequest`](crate::text::request::TextShapeRequest): two shapes differing
/// only in this share one cache entry, with the floor memoized onto it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WrapFloor {
    /// Skip the scan; the floor stays `None`.
    Skip,
    /// Scan it, and memoize the result onto the cache entry.
    Scan,
}

/// How a width-bounded text run handles overflow. Derived by [`TextWrap::line_fit`]; part of the
/// shape cache key.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LineFit {
    /// Multi-line reflow at the target width.
    Wrap = 0,
    /// One line, hard-cut to the target width with no marker.
    Clip = 1,
    /// One line, cut to the target width with a trailing `…`.
    Ellipsis = 2,
    /// One line, cut to the target width with a `…` in the middle, keeping both ends.
    EllipsisMiddle = 3,
}

impl LineFit {
    /// Whether resolving this fit at `target_width_px` reproduces the unbounded root, so the
    /// caller can skip the second shape.
    ///
    /// Decided once, in `TextWrap::commit`: a truncating cut is not a no-op on a run that fits,
    /// as it reserves the ellipsis and may drop a cluster. Never true for [`Self::Wrap`], whose
    /// buffers bake in per-line halign offsets.
    ///
    /// `width_px` must be canonical (quantized once by `commit`); quantizing again could split the
    /// fit test from the key it decides about.
    pub(super) const fn resolves_to_unbounded(self, unbounded: &TextRoot, width_px: f32) -> bool {
        matches!(self, Self::Clip | Self::Ellipsis | Self::EllipsisMiddle)
            && unbounded.single_line
            && unbounded.extent.size.w <= width_px
    }
}

/// Text shaping and overflow policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextWrap {
    /// Never wrapped: a line of the text is a line of the run. Its natural width is also its minimum content
    /// width, so it overflows a narrower slot instead of truncating.
    #[default]
    SingleLine,
    /// Never wrapped, as [`Self::SingleLine`], with zero minimum content width.
    /// The owner clips and scrolls the complete run.
    Scroll,
    /// The first line of the text alone, cut to the committed width without a marker.
    Truncate,
    /// The first line of the text alone, cut to the committed width with a trailing ellipsis, which
    /// also stands for the lines after it.
    Ellipsis,
    /// The first line of the text alone, cut to the committed width with an ellipsis in the middle,
    /// which keeps the start and the end: a file name keeps its extension, as macOS's
    /// `NSLineBreakByTruncatingMiddle`, Qt's `ElideMiddle` and Pango's `ELLIPSIZE_MIDDLE` cut.
    EllipsisMiddle,
    /// Wrap at word boundaries, falling back to character boundaries when one word cannot fit.
    Wrap,
    /// Wrap only at word boundaries; words wider than the committed width
    /// overflow rather than breaking.
    WrapWithOverflow,
}

/// Every layout consequence of a wrap policy is a pure function of the unbounded root
/// measurement (and, for `content_size`, the resolved one).
impl TextWrap {
    /// Width-bounded shaping mode, or `None` for the policies that read no width.
    pub(super) const fn line_fit(self) -> Option<LineFit> {
        match self {
            Self::SingleLine | Self::Scroll => None,
            Self::Truncate => Some(LineFit::Clip),
            Self::Ellipsis => Some(LineFit::Ellipsis),
            Self::EllipsisMiddle => Some(LineFit::EllipsisMiddle),
            Self::Wrap | Self::WrapWithOverflow => Some(LineFit::Wrap),
        }
    }

    /// Whether this policy cuts its run to one line.
    pub(super) const fn truncates(self) -> bool {
        matches!(self, Self::Truncate | Self::Ellipsis | Self::EllipsisMiddle)
    }

    /// What a run offered `offered_px` shapes at, `None` where no width binds it.
    ///
    /// The one implementation of the binding sequence, shared by `TextShaper::layout` and layout's
    /// `TextSystem::measure`, so a caret never answers against a buffer wrapped at a different
    /// width.
    ///
    /// Several lines that nothing wraps are bound all the same, a pixel past the widest of them,
    /// as cosmic aligns the lines of a bounded buffer alone. The pixel keeps a line whose float
    /// sum lands on the bound from wrapping, and moves nothing, as every reader subtracts the
    /// block's left edge.
    ///
    /// `root` is a thunk because [`Self::Wrap`] under an offer does not read it.
    pub(super) fn commit(
        self,
        offered_px: Option<f32>,
        halign: HAlign,
        root: impl FnOnce() -> TextRoot,
    ) -> WrapCommit {
        // Canonicalized once: the fit test compares against it and `WrapBound::new` keys on it.
        let offered = offered_px.map(F32Px::canonical_px);
        let bound = |width, fit| WrapCommit::Bound(WrapBound::new(width, halign, fit));
        let keeps_root = |root: TextRoot| WrapCommit::Root {
            extent: root.extent,
        };
        match (self.line_fit(), offered) {
            (Some(LineFit::Wrap), Some(width)) => {
                // The wrap floor is a measured extent, so `WrapBound::new` still quantizes it.
                let target = match self.floor_scan() {
                    WrapFloor::Scan => self.target_width(width, &root()),
                    WrapFloor::Skip => width,
                };
                bound(target, LineFit::Wrap)
            }
            (None | Some(LineFit::Wrap), _) => {
                let root = root();
                if root.single_line {
                    keeps_root(root)
                } else {
                    bound(root.extent.size.w + 1.0, LineFit::Wrap)
                }
            }
            (Some(fit), _) => {
                let root = root();
                let width = offered.unwrap_or(WrapBound::WIDEST);
                if fit.resolves_to_unbounded(&root, width) {
                    keeps_root(root)
                } else {
                    bound(width, fit)
                }
            }
        }
    }

    /// Whether this policy reads [`TextRoot::intrinsic_min`], so shaping must pay for the segment
    /// scan: only [`Self::WrapWithOverflow`]. The scan costs 8x the rest of the measurement on a
    /// short label, 25x on a paragraph.
    pub(super) const fn floor_scan(self) -> WrapFloor {
        match self {
            Self::WrapWithOverflow => WrapFloor::Scan,
            Self::SingleLine
            | Self::Scroll
            | Self::Truncate
            | Self::Ellipsis
            | Self::EllipsisMiddle
            | Self::Wrap => WrapFloor::Skip,
        }
    }

    /// Min-content demand from the `unbounded` root measurement, not a bounded resolve.
    pub(crate) const fn min_content(self, unbounded: &TextRoot) -> Size {
        match self {
            Self::SingleLine => unbounded.extent.size,
            // Scroll owns clipping; truncating and wrapping runs can shrink to nothing.
            Self::Scroll | Self::Truncate | Self::Ellipsis | Self::EllipsisMiddle | Self::Wrap => {
                Size::new(0.0, unbounded.extent.size.h)
            }
            Self::WrapWithOverflow => Size::new(unbounded.wrap_floor(), unbounded.extent.size.h),
        }
    }

    /// Max-content demand, from the `unbounded` root measurement.
    pub(crate) const fn max_content(self, unbounded: &TextRoot) -> Size {
        match self {
            Self::Scroll => Size::new(0.0, unbounded.extent.size.h),
            Self::SingleLine
            | Self::Truncate
            | Self::Ellipsis
            | Self::EllipsisMiddle
            | Self::Wrap
            | Self::WrapWithOverflow => unbounded.extent.size,
        }
    }

    /// Width a width-bounded shape targets under `available_width_px`. Only
    /// [`Self::WrapWithOverflow`] departs from it, flooring at the widest unbreakable segment.
    pub(super) const fn target_width(self, available_width_px: f32, unbounded: &TextRoot) -> f32 {
        match self {
            Self::WrapWithOverflow => available_width_px.max(unbounded.wrap_floor()),
            Self::SingleLine
            | Self::Scroll
            | Self::Truncate
            | Self::Ellipsis
            | Self::EllipsisMiddle
            | Self::Wrap => available_width_px,
        }
    }

    /// Layout content contribution of a width-`resolved` extent.
    pub(crate) const fn content_size(self, resolved: Size) -> Size {
        match self {
            Self::Scroll => Size::new(0.0, resolved.h),
            Self::SingleLine
            | Self::Truncate
            | Self::Ellipsis
            | Self::EllipsisMiddle
            | Self::Wrap
            | Self::WrapWithOverflow => resolved,
        }
    }
}

/// What [`TextWrap::commit`] decided a run shapes at.
#[derive(Clone, Copy, Debug)]
pub(super) enum WrapCommit {
    /// The root's own unbounded shape stands: one line that nothing cuts.
    Root { extent: TextExtent },
    /// Resolve at this bound.
    Bound(WrapBound),
}

#[cfg(test)]
mod tests;
