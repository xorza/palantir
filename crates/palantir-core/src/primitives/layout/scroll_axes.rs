//! Which axes a node pans as a viewport, and which of them size to its content.

use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::sizing::SizeSpec;
use glam::BVec2;

/// Which axes a node [pans](crate::Configure::pans), and which of those size to its content. A
/// panned axis measures the inside unbounded and takes its own extent from its `Sizing`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollAxes(u8);

impl ScrollAxes {
    /// The width of [`Self::to_bits`].
    pub(super) const BITS: u32 = 4;

    const PAN_X: u8 = 0b0001;
    const PAN_Y: u8 = 0b0010;
    const FIT_X: u8 = 0b0100;
    const FIT_Y: u8 = 0b1000;

    /// Of a node that is no viewport.
    pub(crate) const NONE: Self = Self(0);

    pub(crate) const fn new(pans: BVec2) -> Self {
        let x = if pans.x { Self::PAN_X } else { 0 };
        let y = if pans.y { Self::PAN_Y } else { 0 };
        Self(x | y)
    }

    /// Whether the node is a viewport.
    #[inline]
    pub(crate) const fn is_any(self) -> bool {
        self.0 != 0
    }

    /// Sizes to content on each panned axis `size` hugs too, bounded by `max_size` and the parent's
    /// space; min size stays zero. A hug on a non-panning axis is dropped.
    #[must_use]
    pub(crate) const fn fit_content(self, size: SizeSpec) -> Self {
        let fit_x = if size.w().is_hug() && self.0 & Self::PAN_X != 0 {
            Self::FIT_X
        } else {
            0
        };
        let fit_y = if size.h().is_hug() && self.0 & Self::PAN_Y != 0 {
            Self::FIT_Y
        } else {
            0
        };
        Self(self.0 | fit_x | fit_y)
    }

    pub(crate) const fn pans(self, axis: Axis) -> bool {
        let bit = match axis {
            Axis::X => Self::PAN_X,
            Axis::Y => Self::PAN_Y,
        };
        self.0 & bit != 0
    }

    const fn fits(self, axis: Axis) -> bool {
        let bit = match axis {
            Axis::X => Self::FIT_X,
            Axis::Y => Self::FIT_Y,
        };
        self.0 & bit != 0
    }

    #[inline]
    pub(crate) const fn to_bits(self) -> u8 {
        self.0
    }

    #[inline]
    pub(crate) const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    #[inline]
    pub(crate) const fn pan_mask(self) -> BVec2 {
        BVec2::new(self.pans(Axis::X), self.pans(Axis::Y))
    }

    #[inline]
    pub(crate) const fn contributes_mask(self) -> BVec2 {
        BVec2::new(self.contributes(Axis::X), self.contributes(Axis::Y))
    }

    /// Whether `axis` folds its measured content into the reported size. This
    /// is the max-content rule only: min-content stays zero, or a `Hug` scroll
    /// would pin itself open past `max_size`.
    #[inline]
    pub(crate) const fn contributes(self, axis: Axis) -> bool {
        !self.pans(axis) || self.fits(axis)
    }

    /// Whether the content size `req` along `axis` is the inside's own, and not nothing. The least
    /// of a panned axis is nothing, as shrinking under the content is what scrolling is; the most
    /// goes by [`Self::contributes`].
    #[inline]
    pub(crate) const fn passes_on(self, axis: Axis, req: LenReq) -> bool {
        match req {
            LenReq::MinContent => !self.pans(axis),
            LenReq::MaxContent => self.contributes(axis),
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::layout::scroll_axes::ScrollAxes;

    impl ScrollAxes {
        pub(crate) const HORIZONTAL: Self = Self(Self::PAN_X);
        pub(crate) const VERTICAL: Self = Self(Self::PAN_Y);
        pub(crate) const BOTH: Self = Self(Self::PAN_X | Self::PAN_Y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::layout::sizing::Sizing;

    #[test]
    fn fit_content_flags_only_the_panned_axes() {
        let cases = [
            (ScrollAxes::VERTICAL, false, false, true, false),
            (ScrollAxes::VERTICAL, false, true, true, true),
            (ScrollAxes::VERTICAL, true, false, true, false),
            (ScrollAxes::HORIZONTAL, true, true, true, true),
            (ScrollAxes::BOTH, true, false, true, false),
            (ScrollAxes::BOTH, false, false, false, false),
        ];
        let hugs = |x: bool, y: bool| {
            let sizing = |hug| if hug { Sizing::HUG } else { Sizing::FILL };
            SizeSpec::new(sizing(x), sizing(y))
        };
        for (axes, x, y, want_x, want_y) in cases {
            let fitted = axes.fit_content(hugs(x, y));
            assert_eq!(fitted.pan_mask(), axes.pan_mask(), "{axes:?} ({x}, {y})");
            assert_eq!(
                (fitted.contributes(Axis::X), fitted.contributes(Axis::Y)),
                (want_x, want_y),
                "{axes:?} ({x}, {y})",
            );
        }
        assert_eq!(
            ScrollAxes::VERTICAL.fit_content(hugs(true, false)),
            ScrollAxes::VERTICAL,
            "a flag on an axis that does not pan is dropped, not stored",
        );
        let pans = |axes: ScrollAxes| (axes.pans(Axis::X), axes.pans(Axis::Y));
        assert_eq!(pans(ScrollAxes::HORIZONTAL), (true, false));
        assert_eq!(pans(ScrollAxes::VERTICAL), (false, true));
        assert_eq!(pans(ScrollAxes::BOTH), (true, true));
    }

    /// Each pan alone and both, and a node that pans none is no viewport.
    #[test]
    fn the_axes_asked_for_pan() {
        for (x, y) in [(false, false), (true, false), (false, true), (true, true)] {
            let axes = ScrollAxes::new(BVec2::new(x, y));
            assert_eq!((axes.pans(Axis::X), axes.pans(Axis::Y)), (x, y));
            assert_eq!(axes.is_any(), x || y);
        }
    }
}
