//! A table's fill and what its flush owes, as the tests read them.

use crate::renderer::row_table::RowTable;
use crate::renderer::row_table::lut_row::LutRow;
use crate::renderer::row_table::test_internals::ramp;

/// Register `ramp(0)` through `ramp(n - 1)`, in order.
pub(super) fn fill_rows(table: &mut RowTable, n: u32) -> Vec<LutRow> {
    (0..n).map(|i| table.register(&ramp(i))).collect()
}

/// The runs `table`'s flush owes, as `(start, end)`, which clears them.
pub(super) fn runs(table: &mut RowTable) -> Vec<(u32, u32)> {
    table
        .flush()
        .runs()
        .iter()
        .map(|run| (run.start, run.end))
        .collect()
}

pub(super) fn assert_real_row(table: &RowTable, row: LutRow) {
    assert!(
        (1..table.capacity()).contains(&row.0),
        "row {} must be in 1..{}",
        row.0,
        table.capacity(),
    );
}
