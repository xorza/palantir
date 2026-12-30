//! [`LayoutChild`]: the settings of a child, as its panel reads them.

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::sizing::SizeSpec;
use glam::Vec2;

/// What a child of a [`Layout`](crate::widget::Layout) was set to, each by the setter of
/// [`Configure`](crate::Configure) it is named after. A layout may give a setting a sense of its
/// own, as a dock reads `align` as its edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutChild {
    /// How it is sized on each axis.
    pub size: SizeSpec,
    /// The most it takes, its margin not included; infinite where none was set.
    pub max_size: Size,
    /// The space around it, which each size and rect of the layout includes.
    pub margin: Spacing,
    /// Where it stands in its slot; an axis left `Auto` goes by the widget's `child_align`.
    pub align: Align,
    /// The position [`Configure::at`](crate::Configure::at) gave it.
    pub pos: Vec2,
    /// The cell [`Configure::grid_cell`](crate::Configure::grid_cell) gave it.
    pub grid_cell: GridCell,
}
