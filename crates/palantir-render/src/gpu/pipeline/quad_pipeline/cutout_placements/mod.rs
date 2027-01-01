//! Where each `(r, σ)` cutout table lives in the pool's mask pages, and which of its texels are
//! baked.

use crate::common::keyed_slab::KeyedSlab;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::atlas_format::AtlasFormat;
use crate::gpu::atlas::atlas_handle::{AtlasHandle, Evicted};
use crate::gpu::atlas::error::AtlasError;
use crate::gpu::atlas::tenant::{ItemOwner, Tenant};
use crate::gpu::pipeline::quad_pipeline::cutout_plan::{BakeTable, CutoutKey, CutoutPlan};
use glam::{U16Vec2, UVec2};

/// The table each cutout key holds in the pool's mask pages, lent by the backend to each
/// window's `CutoutPlan` for the frame it plans, as glyphon lends one `TextAtlas` to each
/// `TextRenderer::prepare`.
///
/// A plan pins each key it tables, so a table keeps its place across frames and windows and is
/// baked once. A key no plan tables is left to the pool's clock, which may give its texels to
/// another tenant, its entry and bake with them. Refused: packing each window's tables afresh
/// every frame, which moved a table whenever a key before it came or went and made two windows
/// with different shadows bake over each other every frame.
#[derive(Debug, Default)]
pub struct CutoutPlacements {
    /// Each placed table; its pool item carries the entry's slot as its tag, so an eviction finds
    /// the entry.
    tables: KeyedSlab<CutoutKey, PlacedTable>,
}

#[derive(Clone, Copy, Debug)]
struct PlacedTable {
    handle: AtlasHandle,
    /// Every texel baked since the table was placed; a drain's move keeps it.
    baked: Option<BakedSpan>,
}

/// The span of a table's texels baked so far, table-relative as a [`BakeTable`]'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BakedSpan {
    lo: U16Vec2,
    hi: U16Vec2,
}

impl BakedSpan {
    const fn of(table: BakeTable) -> Self {
        Self {
            lo: table.lo,
            hi: table.hi,
        }
    }

    fn holds(self, table: BakeTable) -> bool {
        self.lo.cmple(table.lo).all() && table.hi.cmple(self.hi).all()
    }

    fn joined(self, table: BakeTable) -> BakeTable {
        BakeTable {
            lo: self.lo.min(table.lo),
            hi: self.hi.max(table.hi),
            ..table
        }
    }
}

#[derive(Debug)]
pub struct CutoutPlacing<'a> {
    pub placements: &'a mut CutoutPlacements,
    pub pool: &'a mut AtlasPool,
}

impl CutoutPlacing<'_> {
    /// Takes a use of `key`'s table of `side` texels, pinning it, and returns its
    /// `CutoutPlan::code`, placing it where it has none or was evicted. `None` when the mask
    /// pages hold no room, the pool full of what is drawn or pinned.
    pub fn acquire(&mut self, key: CutoutKey, side: u32) -> Option<u32> {
        let tables = &mut self.placements.tables;
        if let Some(table) = tables.get(&key) {
            if let Some(placement) = self.pool.pin(table.handle) {
                return Some(CutoutPlan::code(placement));
            }
            // Evicted; the queued eviction the drain finds names a vacant slot or another table's.
            tables.remove(&key);
        }
        let pool = &mut *self.pool;
        let mut placed = None;
        let filed = tables.try_insert_with(key, |tag| {
            let owner = ItemOwner {
                tenant: Tenant::CutoutTables,
                tag,
            };
            let allocation = pool.allocate(AtlasFormat::R8, owner, UVec2::splat(side))?;
            placed = Some(allocation.placement);
            Ok(PlacedTable {
                handle: allocation.handle,
                baked: None,
            })
        });
        let handle = match filed {
            Ok(table) => table.handle,
            Err(AtlasError::Full) => return None,
            Err(oversized @ AtlasError::Oversized { .. }) => {
                unreachable!("a table fits a mask page by the plan's bound: {oversized}")
            }
        };
        let pinned = pool.pin(handle);
        debug_assert_eq!(pinned, placed, "a new table is placed");
        Some(CutoutPlan::code(placed.expect("a filed table was placed")))
    }

    pub(crate) fn code(&self, key: CutoutKey) -> u32 {
        let placement = self
            .pool
            .placement(self.placements.table(key).handle)
            .expect("a held table is pinned");
        CutoutPlan::code(placement)
    }

    /// Gives back one use of `key`; the unpin stamps it as drawn now, so the clock takes the
    /// tables let go longest ago first.
    pub(crate) fn release(&mut self, key: CutoutKey) {
        self.pool.unpin(self.placements.table(key).handle);
    }
}

impl CutoutPlacements {
    fn table(&self, key: CutoutKey) -> &PlacedTable {
        self.tables.get(&key).expect("a planned key holds a table")
    }

    /// Writes into `bakes` what of the frame's `tables` the mask pages lack, and notes it baked:
    /// a table baked whole bakes nothing, one baked in part bakes the least span that holds both,
    /// and a new entry bakes its span.
    pub(crate) fn bakes(&mut self, tables: &[BakeTable], bakes: &mut Vec<BakeTable>) {
        bakes.clear();
        for &table in tables {
            let placed = self
                .tables
                .get_mut(&table.key())
                .expect("a planned table is placed");
            let bake = match placed.baked {
                Some(baked) if baked.holds(table) => continue,
                Some(baked) => baked.joined(table),
                None => table,
            };
            placed.baked = Some(BakedSpan::of(bake));
            bakes.push(bake);
        }
    }

    /// Drops the tables the pool evicted since the last drain, at the end of each submit and
    /// after a purge. An eviction's tag names its table's slot, which may hold another table by
    /// now if a lookup that found it gone dropped it.
    pub(crate) fn drop_evicted(&mut self, pool: &mut AtlasPool) {
        for Evicted { handle, tag } in pool.drain_evicted(Tenant::CutoutTables) {
            self.tables
                .remove_slot_if(tag, |table| table.handle == handle);
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::gpu::pipeline::quad_pipeline::cutout_placements::{CutoutPlacements, CutoutPlacing};

    impl CutoutPlacing<'_> {
        pub fn last_uses(&self) -> Vec<u64> {
            let list = self.pool.list(AtlasFormat::R8);
            let mut last_uses: Vec<u64> = self
                .placements
                .tables
                .values()
                .filter_map(|placed| list.last_use(placed.handle))
                .collect();
            last_uses.sort_unstable();
            last_uses
        }

        pub fn uses(&self) -> u32 {
            let list = self.pool.list(AtlasFormat::R8);
            self.placements
                .tables
                .values()
                .filter_map(|placed| list.pins(placed.handle))
                .sum()
        }
    }

    impl CutoutPlacements {
        pub fn baked_len(&self) -> usize {
            self.tables
                .values()
                .filter(|placed| placed.baked.is_some())
                .count()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
    use crate::gpu::pipeline::quad_pipeline::cutout_plan::CutoutKey;

    impl CutoutPlacing<'_> {
        pub(crate) fn users(&self, key: CutoutKey) -> u32 {
            self.placements.tables.get(&key).map_or(0, |placed| {
                self.pool
                    .list(AtlasFormat::R8)
                    .pins(placed.handle)
                    .unwrap_or(0)
            })
        }
    }
}

#[cfg(test)]
mod tests;
