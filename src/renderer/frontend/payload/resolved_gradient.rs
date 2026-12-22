//! The gradient identity an encode pass resolved a brush down to.

use crate::primitives::brush::fill_kind::FillKind;
use crate::primitives::packed::fill_axis::FillAxis;
use crate::renderer::row_table::lut_row::LutRow;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ResolvedGradient {
    pub(crate) axis: FillAxis,
    pub(crate) lut_row: LutRow,
    pub(crate) kind: FillKind,
}
