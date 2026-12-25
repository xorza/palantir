//! The table that keeps baked gradient rows resident.

use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::renderer::row_table::bake::{LUT_ROW_TEXELS, LutRowTexels};
use crate::renderer::row_table::lut_row::LutRow;
use crate::renderer::row_table::{FlushedRows, RowTable, ramp_hash, row_idx};

mod decay;
mod eviction;
mod residency;
pub(crate) mod support;
mod upload;

impl RowTable {
    /// Row `row`'s texels as a flush bakes them.
    fn row_texels(&mut self, row: u32) -> LutRowTexels {
        let mut out = [RgbaF16::TRANSPARENT; LUT_ROW_TEXELS];
        let Self { rows, capacity, .. } = self;
        FlushedRows {
            runs: &[],
            rows,
            capacity: *capacity,
        }
        .bake(row, &mut out);
        out
    }

    /// The row `ramp` holds, if one does, with no registration.
    fn resident_row(&self, ramp: &ColorRamp) -> Option<LutRow> {
        self.index
            .find(ramp_hash(ramp), |&id| self.rows[row_idx(id)].ramp == *ramp)
            .map(|&id| LutRow(id))
    }

    /// The display frame row `row` was last registered in.
    fn last_use(&self, row: LutRow) -> u64 {
        self.rows[row_idx(row.0)].last_use
    }

    /// Live index entries, one per held row.
    fn index_len(&self) -> usize {
        self.index.len()
    }
}
