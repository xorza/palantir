//! A raster tenant's side of the atlas pool, keyed by whatever it rasterizes from: glyphs (cosmic
//! `CacheKey`) or icons ([`IconRasterKey`](crate::icons::icon_raster_key::IconRasterKey)).
//!
//! The pool places, grows and evicts across both tenants (`gpu::atlas`, `src/gpu/AGENTS.md`,
//! Atlases); a tenant keeps the keys it rasterized, their rasters' bearings, and the entries that
//! draw nothing. An eviction reaches its owner through the pool's queue, drained at the end of
//! each submit and after a purge; a lookup that finds its raster gone sooner drops the key itself.

mod atlas_slot;
pub(crate) mod counters;
pub(crate) mod packed_metadata;

use crate::common::counters::BenchOnly;
use crate::common::expiry_wheel::ExpiryWheel;
use crate::common::expiry_window::EXPIRY_FRAMES;
use crate::common::keyed_slab::KeyedSlab;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::atlas_format::AtlasFormat;
use crate::gpu::atlas::atlas_handle::Evicted;
use crate::gpu::atlas::error::AtlasError;
use crate::gpu::atlas::page_list::PageListConfig;
use crate::gpu::atlas::tenant::{ItemOwner, Tenant};
use crate::gpu::pipeline::raster_pipeline::raster_quad::U_BITS;
use crate::gpu::raster::raster_atlas::atlas_slot::{AtlasSlot, PlacedRaster, SlotPlacement};
use crate::gpu::raster::raster_atlas::counters::AtlasCounts;
use crate::gpu::raster::raster_atlas::packed_metadata::PackedMetadata;
use crate::primitives::paint::content_type::ContentType;
use std::fmt::Debug;
use std::hash::Hash;

// A quad packs a raster's origin in `U_BITS` a coordinate, so no page of a raster list passes it.
const _: () = {
    let edge = 1 << U_BITS;
    assert!(PageListConfig::of(AtlasFormat::R8).page_edge <= edge);
    assert!(PageListConfig::of(AtlasFormat::Rgba8).page_edge <= edge);
};

/// The pool's list a raster of `content` lives in. Here rather than on [`ContentType`]
/// (primitives-layer): naming the pool's formats is the graphics layer's job.
pub(super) const fn format_of(content: ContentType) -> AtlasFormat {
    match content {
        ContentType::Mask => AtlasFormat::R8,
        ContentType::Color => AtlasFormat::Rgba8,
    }
}

/// What a raster in `format`'s list holds, [`format_of`] turned back.
///
/// # Panics
///
/// For the half-float list, which holds no raster.
pub(crate) const fn content_of(format: AtlasFormat) -> ContentType {
    match format {
        AtlasFormat::R8 => ContentType::Mask,
        AtlasFormat::Rgba8 => ContentType::Color,
        AtlasFormat::Rgba16F => panic!("no raster lives in the half-float list"),
    }
}

/// What a key's entry gives a draw: the raster's placement, or nothing to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    Raster(SlotPlacement),
    /// Whitespace, a raster with no pixels, past a page or past what a slot carries: cached, so
    /// its rasterizer runs once.
    Nothing,
}

/// What a raster asks of the pool: the list its content lives in, and its extents and bearing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RasterRequest {
    pub(super) format: AtlasFormat,
    pub(super) metadata: PackedMetadata,
}

#[derive(Debug)]
pub(super) struct RasterAtlas<K> {
    tenant: Tenant,
    /// What each key draws; a raster's pool item carries its entry's slot as its tag.
    entries: KeyedSlab<K, AtlasSlot>,
    /// Deadlines for non-drawing entries (see [`ExpiryWheel`]), on the pool's display frames, as
    /// no eviction reaches them, so whitespace and rejected glyphs would otherwise pile up in the
    /// slab; [`Self::find`] files nothing.
    unplaced_expiry: ExpiryWheel<K>,
    pub(super) counters: BenchOnly<AtlasCounts>,
}

impl<K: Copy + Eq + Hash + Debug> RasterAtlas<K> {
    pub(super) fn new(tenant: Tenant) -> Self {
        Self {
            tenant,
            entries: KeyedSlab::default(),
            unplaced_expiry: ExpiryWheel::with_keep(EXPIRY_FRAMES),
            counters: BenchOnly::default(),
        }
    }

    /// What `key`'s entry draws, its raster stamped as drawn this frame, `None` on a miss. A
    /// raster another tenant's insert evicted this frame, before this tenant drained its queue, is
    /// a miss too, its key dropped here.
    pub(super) fn find(&mut self, pool: &mut AtlasPool, key: &K) -> Option<Found> {
        match *self.entries.get_mut(key)? {
            AtlasSlot::Placed(raster) => {
                let Some(placement) = pool.stamp(raster.handle) else {
                    self.entries.remove(key);
                    self.counters.edit(|counts| counts.evictions += 1);
                    return None;
                };
                Some(Found::Raster(SlotPlacement { raster, placement }))
            }
            AtlasSlot::Unplaced { ref mut last_use } => {
                *last_use = pool.frame();
                Some(Found::Nothing)
            }
        }
    }

    /// Room in `pool` for `key`'s raster as `request` asks, which [`Self::find`] missed, filed
    /// under `key`, and where it draws; nothing filed where the pool refuses.
    pub(super) fn place(
        &mut self,
        pool: &mut AtlasPool,
        key: K,
        request: RasterRequest,
    ) -> Result<SlotPlacement, AtlasError> {
        let RasterRequest { format, metadata } = request;
        let tenant = self.tenant;
        let mut placed = None;
        self.entries.try_insert_with(key, |tag| {
            let owner = ItemOwner { tenant, tag };
            let allocation = pool.allocate(format, owner, metadata.size.as_uvec2())?;
            let found = PlacedRaster {
                handle: allocation.handle,
                bearing: metadata.bearing,
            };
            placed = Some(SlotPlacement {
                raster: found,
                placement: allocation.placement,
            });
            Ok(AtlasSlot::Placed(found))
        })?;
        Ok(placed.expect("a filed raster was placed"))
    }

    /// File `key`, which [`Self::find`] missed, as drawing nothing, looked up at `frame`.
    pub(super) fn insert_unplaced(&mut self, key: K, frame: u64) {
        self.unplaced_expiry.schedule(key, unplaced_dies_at(frame));
        self.entries
            .insert(key, AtlasSlot::Unplaced { last_use: frame });
    }

    pub(super) fn cached_len(&self) -> usize {
        self.entries.len()
    }

    /// Drop the keys of the rasters the pool evicted since the last drain. An eviction's tag names
    /// its entry's slot, whose raster is still the evicted one unless a lookup that found it gone
    /// dropped the entry and the slot took another since.
    pub(super) fn drop_evicted(&mut self, pool: &mut AtlasPool) {
        let mut evicted = 0;
        for Evicted { handle, tag } in pool.drain_evicted(self.tenant) {
            let is_gone = |slot: &AtlasSlot| slot.raster().is_some_and(|r| r.handle == handle);
            if self.entries.remove_slot_if(tag, is_gone).is_some() {
                evicted += 1;
            }
        }
        self.counters.edit(|counts| counts.evictions += evicted);
    }

    /// Retire the non-drawing entries due at display frame `frame`, at the end of each submit.
    pub(super) fn expire(&mut self, frame: u64) {
        let Self {
            entries,
            unplaced_expiry,
            ..
        } = self;
        // No stamp check: deadlines only move out, so every ticket that fires is the live one.
        unplaced_expiry.retire(frame, |key, _| retire_unplaced(entries, key, frame));
    }

    /// Drop every entry whose key `keep` rejects, giving their rasters back to `pool`: retires a
    /// family of keys at once (the icon backend, on unloading sets), which would otherwise hold
    /// rectangles until pressure swept them. `keep` must answer for a set of doomed keys in one
    /// pass.
    pub(super) fn forget(&mut self, pool: &mut AtlasPool, keep: impl Fn(&K) -> bool) {
        self.entries.retain(|key, slot| {
            if keep(key) {
                return true;
            }
            if let Some(raster) = slot.raster() {
                // Evicted already, its handle waiting in the queue, where the drain finds its slot
                // vacant or another's, a release does nothing.
                pool.release(raster.handle);
            }
            false
        });
    }
}

/// Settle one drained non-drawing ticket: `Some(due)` to re-file, `None` once reclaimed or no
/// longer the wheel's business.
fn retire_unplaced<K: Copy + Eq + Hash>(
    entries: &mut KeyedSlab<K, AtlasSlot>,
    key: K,
    frame: u64,
) -> Option<u64> {
    // A key forgotten and filed again since as a raster is the pool's to reclaim.
    let AtlasSlot::Unplaced { last_use } = *entries.get(&key)? else {
        return None;
    };
    let dies_at = unplaced_dies_at(last_use);
    if dies_at > frame {
        return Some(dies_at);
    }
    entries.remove(&key);
    None
}

/// The display frame a non-drawing entry last used on `last_use` is first dead; one expression for
/// both the filing and the re-file.
const fn unplaced_dies_at(last_use: u64) -> u64 {
    last_use + EXPIRY_FRAMES + 1
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::gpu::raster::raster_atlas::RasterAtlas;
    use crate::gpu::raster::raster_atlas::atlas_slot::AtlasSlot;
    use std::fmt::Debug;
    use std::hash::Hash;

    pub(crate) const fn unplaced_dies_at(last_use: u64) -> u64 {
        super::unplaced_dies_at(last_use)
    }

    impl<K: Copy + Eq + Hash + Debug> RasterAtlas<K> {
        /// The keys held as drawing nothing.
        pub(crate) fn unplaced_len(&self) -> usize {
            self.entries
                .values()
                .filter(|slot| matches!(slot, AtlasSlot::Unplaced { .. }))
                .count()
        }
    }
}

#[cfg(test)]
mod tests;
