//! The interned definition a node carries a whole grid by.

use crate::common::hash::word::Word;
use crate::common::span::Span;
use crate::primitives::layout::track::Track;
use crate::primitives::math::float_hash::FloatHash;
use std::hash;
use std::ops::Range;

/// One Grid's rows and columns, as spans into a `Tree`'s retained flat track arena.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridDef {
    pub(crate) rows: Span,
    pub(crate) cols: Span,
}

impl GridDef {
    /// Where the tracks stand in the arena: the rows, then the columns.
    pub(crate) const fn tracks(self) -> Range<usize> {
        self.rows.range().start..self.cols.range().end
    }

    pub(crate) fn hash_visual<H: hash::Hasher>(&self, tracks: &[Track], h: &mut H) {
        h.write_u64(Word::new().u32(self.rows.len).u32(self.cols.len).get());
        for t in &tracks[self.rows.range()] {
            t.hash_visual(h);
        }
        for t in &tracks[self.cols.range()] {
            t.hash_visual(h);
        }
    }
}

#[cfg(test)]
mod tests;
