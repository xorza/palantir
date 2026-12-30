//! [`OwnSize`]: the size a widget was set to, as its layout reads it.

use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};

/// What the widget a [`Layout`](crate::widget::Layout) lays out was set to be, where how it uses
/// its room depends on that: a canvas that hugs reaches as far as its children do, and one that
/// fills does not.
///
/// On an axis the widget [pans](crate::Configure::pans) this is the size of what it scrolls over,
/// which hugs with no maximum, whatever the widget shows of it.
#[derive(Clone, Copy, Debug)]
pub struct OwnSize<'a> {
    pub(crate) core: &'a LayoutCore,
    pub(crate) bounds: &'a BoundsExtras,
}

impl OwnSize<'_> {
    /// How the widget is sized on each axis.
    #[inline]
    pub fn size(self) -> SizeSpec {
        let pans = self.core.meta.pans();
        let along = |axis: Axis| {
            if pans.pans(axis) {
                Sizing::HUG
            } else {
                axis.main_sizing(self.core.size)
            }
        };
        SizeSpec::new(along(Axis::X), along(Axis::Y))
    }

    /// The most its inside takes, the padding and the border off; infinite where no
    /// [`max_size`](crate::Configure::max_size) was set, and under zero where they take more.
    #[inline]
    pub fn max(self) -> Size {
        let pans = self.core.meta.pans();
        let within = |axis: Axis| {
            if pans.pans(axis) {
                f32::INFINITY
            } else {
                axis.main(self.bounds.max_size) - axis.spacing(self.core.padding)
            }
        };
        Size::new(within(Axis::X), within(Axis::Y))
    }
}
