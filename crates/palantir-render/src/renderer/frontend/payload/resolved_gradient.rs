//! The gradient identity an encode pass resolved a brush down to.

use crate::renderer::row_table::lut_row::LutRow;
use palantir_core::parts::{FillAxis, FillKind};

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedGradient {
    pub axis: FillAxis,
    pub lut_row: LutRow,
    pub kind: FillKind,
}
