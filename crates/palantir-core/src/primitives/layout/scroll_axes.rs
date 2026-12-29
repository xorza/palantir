//! Which axes a scroll viewport pans, which size to content, and the resulting child driver.

use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::SizeSpec;
use glam::BVec2;

/// Which driver lays out a scroll viewport's children, derived from the pan axes so measure, arrange and intrinsics agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollChildLayout {
    Layered,
    Flow(Axis),
}

/// Which axes a [`Widget::scroll`](crate::widget::Widget::scroll) viewport pans, which of those
/// size to its content, and whether its children flow along the panned axis or lie in layers. A
/// panned axis measures children unbounded and takes its own extent from its `Sizing`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScrollAxes(u16);

impl ScrollAxes {
    const PAN_X: u16 = 0b0001;
    const PAN_Y: u16 = 0b0010;
    const FIT_X: u16 = 0b0100;
    const FIT_Y: u16 = 0b1000;
    const LAYERED: u16 = 0b1_0000;

    pub(crate) const HORIZONTAL: Self = Self(Self::PAN_X);
    pub(crate) const VERTICAL: Self = Self(Self::PAN_Y);

    /// `axis` alone, over children that flow along it.
    pub(crate) const fn along(axis: Axis) -> Self {
        match axis {
            Axis::X => Self::HORIZONTAL,
            Axis::Y => Self::VERTICAL,
        }
    }

    /// `axes` over children that each take the viewport's box by their own alignment, on a panned
    /// axis too, where a flow starts at its edge.
    pub(crate) const fn layered(axes: BVec2) -> Self {
        let x = if axes.x { Self::PAN_X } else { 0 };
        let y = if axes.y { Self::PAN_Y } else { 0 };
        Self(x | y | Self::LAYERED)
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
    pub(crate) const fn to_bits(self) -> u16 {
        self.0
    }

    #[inline]
    pub(crate) const fn from_bits(bits: u16) -> Self {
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

    #[inline]
    pub(crate) const fn child_layout(self) -> ScrollChildLayout {
        if self.0 & Self::LAYERED != 0 {
            ScrollChildLayout::Layered
        } else if self.pans(Axis::Y) {
            ScrollChildLayout::Flow(Axis::Y)
        } else {
            ScrollChildLayout::Flow(Axis::X)
        }
    }

    /// Whether `axis` folds its measured content into the reported size. This
    /// is the max-content rule only: min-content stays zero, or a `Hug` scroll
    /// would pin itself open past `max_size`.
    #[inline]
    pub(crate) const fn contributes(self, axis: Axis) -> bool {
        !self.pans(axis) || self.fits(axis)
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::layout::scroll_axes::ScrollAxes;

    impl ScrollAxes {
        /// Layered, as neither axis is the one to flow along.
        pub(crate) const BOTH: Self = Self(Self::PAN_X | Self::PAN_Y | Self::LAYERED);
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
        assert_eq!(
            ScrollAxes::BOTH
                .fit_content(hugs(true, true))
                .fit_content(hugs(false, true)),
            ScrollAxes::BOTH.fit_content(hugs(true, true)),
            "a body that fills its frame keeps what the frame hugs",
        );
        let pans = |axes: ScrollAxes| (axes.pans(Axis::X), axes.pans(Axis::Y));
        assert_eq!(pans(ScrollAxes::HORIZONTAL), (true, false));
        assert_eq!(pans(ScrollAxes::VERTICAL), (false, true));
        assert_eq!(pans(ScrollAxes::BOTH), (true, true));
    }

    /// Children flow along the one panned axis and lie in layers where both pan or the viewport
    /// asks, and sizing to the content changes neither the pan nor the layout.
    #[test]
    fn children_flow_along_one_axis_or_lie_in_layers() {
        let cases = [
            (ScrollAxes::VERTICAL, ScrollChildLayout::Flow(Axis::Y)),
            (ScrollAxes::HORIZONTAL, ScrollChildLayout::Flow(Axis::X)),
            (ScrollAxes::BOTH, ScrollChildLayout::Layered),
            (
                ScrollAxes::layered(BVec2::new(true, false)),
                ScrollChildLayout::Layered,
            ),
        ];
        for (axes, want) in cases {
            let fitted = axes.fit_content(SizeSpec::HUG);
            assert_eq!(axes.child_layout(), want, "{axes:?}");
            assert_eq!(fitted.child_layout(), want, "{axes:?}, fitted");
            assert_eq!(fitted.pan_mask(), axes.pan_mask(), "{axes:?}");
        }
        for (x, y) in [(false, false), (true, false), (false, true), (true, true)] {
            let axes = ScrollAxes::layered(BVec2::new(x, y));
            assert_eq!((axes.pans(Axis::X), axes.pans(Axis::Y)), (x, y));
        }
        assert_eq!(ScrollAxes::layered(BVec2::TRUE), ScrollAxes::BOTH);
        assert_eq!(ScrollAxes::along(Axis::X), ScrollAxes::HORIZONTAL);
        assert_eq!(ScrollAxes::along(Axis::Y), ScrollAxes::VERTICAL);
    }
}
