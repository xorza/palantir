//! The tenant's side of the pool: its wire metadata, its rasters found where the pool holds them,
//! an eviction reaching it, its keys forgotten, and the expiry of its empty entries.

use super::*;
use crate::common::generational_slab::SlabKey;
use crate::gpu::atlas::atlas_handle::{AtlasHandle, Placement};
use glam::{I16Vec2, IVec2, U16Vec2, UVec2};

/// The atlas is generic over its key, so its tests use the cheapest one that satisfies the bounds.
type TestKey = u16;

fn key(id: u16) -> TestKey {
    id
}

/// A pool whose lists hold four 32² pages each, opened at 32.
fn pool() -> AtlasPool {
    AtlasPool::uniform(32, 32, 0)
}

/// File a raster of `size` in `format`'s list under `key`, its bearing `(1, 2)`, as a pass files
/// one, and say where it draws.
fn insert(
    atlas: &mut RasterAtlas<TestKey>,
    pool: &mut AtlasPool,
    key: TestKey,
    format: AtlasFormat,
    size: UVec2,
) -> SlotPlacement {
    let metadata = PackedMetadata {
        size: size.as_u16vec2(),
        bearing: I16Vec2::new(1, 2),
    };
    atlas
        .place(pool, key, RasterRequest { format, metadata })
        .unwrap()
}

#[test]
fn packed_metadata_checks_every_wire_boundary() {
    let packed = |width, height, left, top| {
        PackedMetadata::new(UVec2::new(width, height), IVec2::new(left, top))
    };
    assert_eq!(
        packed(0, 0, 0, 0).unwrap(),
        PackedMetadata {
            size: U16Vec2::new(0, 0),
            bearing: I16Vec2::new(0, 0),
        }
    );
    assert_eq!(
        packed(
            u32::from(u16::MAX),
            u32::from(u16::MAX),
            i32::from(i16::MIN),
            i32::from(i16::MAX),
        )
        .unwrap(),
        PackedMetadata {
            size: U16Vec2::new(u16::MAX, u16::MAX),
            bearing: I16Vec2::new(i16::MIN, i16::MAX),
        }
    );
    let invalid = [
        (u32::from(u16::MAX) + 1, 1, 0, 0, "width above u16"),
        (1, u32::from(u16::MAX) + 1, 0, 0, "height above u16"),
        (1, 1, i32::from(i16::MIN) - 1, 0, "left below i16"),
        (1, 1, i32::from(i16::MAX) + 1, 0, "left above i16"),
        (1, 1, 0, i32::from(i16::MIN) - 1, "top below i16"),
        (1, 1, 0, i32::from(i16::MAX) + 1, "top above i16"),
    ];
    for (width, height, left, top, case) in invalid {
        assert!(packed(width, height, left, top).is_none(), "{case}");
    }
}

/// A raster is found where the pool holds it, with its bearing, its content its list's: a mask at
/// the origin of the mask list's first page, a color one at the color list's. A key never filed
/// misses, and one filed as drawing nothing is found as nothing.
#[test]
fn a_raster_is_found_where_the_pool_holds_it() {
    let mut pool = pool();
    let mut atlas = RasterAtlas::<TestKey>::new(Tenant::Glyphs);
    let mask = insert(
        &mut atlas,
        &mut pool,
        key(1),
        AtlasFormat::R8,
        UVec2::new(10, 12),
    );
    let color = insert(
        &mut atlas,
        &mut pool,
        key(2),
        AtlasFormat::Rgba8,
        UVec2::splat(4),
    );
    assert_eq!(
        mask,
        SlotPlacement {
            raster: PlacedRaster {
                handle: mask.raster.handle,
                bearing: I16Vec2::new(1, 2),
            },
            placement: Placement {
                page: 0,
                origin: U16Vec2::ZERO,
                size: U16Vec2::new(10, 12),
            },
        }
    );
    assert_eq!(mask.content(), ContentType::Mask);
    assert_eq!(
        (
            color.placement.page,
            color.placement.origin,
            color.content()
        ),
        (0, U16Vec2::ZERO, ContentType::Color)
    );
    assert_eq!(atlas.find(&mut pool, &key(1)), Some(Found::Raster(mask)));
    assert_eq!(atlas.find(&mut pool, &key(3)), None);
    atlas.insert_unplaced(key(4), 0);
    assert_eq!(atlas.find(&mut pool, &key(4)), Some(Found::Nothing));
    assert_eq!(atlas.cached_len(), 3);
}

/// With every mask page full of glyphs no frame drew this frame or the last, three icons evict
/// three of them. The glyph tenant learns of two at their lookups, which miss and drop the keys,
/// and of the third at its drain; all count, their handles read as stale in the pool, and the
/// fourth glyph stays. Keys filed in the slots the lookups freed, before the drain, stay, one that
/// draws nothing and one with a raster: the eviction's tag names the slot, whose raster is no
/// longer the evicted one.
#[test]
fn an_eviction_reaches_its_tenant() {
    let mut pool = pool();
    let mut glyphs = RasterAtlas::<TestKey>::new(Tenant::Glyphs);
    let mut icons = RasterAtlas::<TestKey>::new(Tenant::Icons);
    let full = UVec2::splat(32);
    let held: Vec<SlotPlacement> = (0..4)
        .map(|id| insert(&mut glyphs, &mut pool, key(id), AtlasFormat::R8, full))
        .collect();
    pool.advance_to(2);
    for id in 0..3 {
        insert(&mut icons, &mut pool, key(id), AtlasFormat::R8, full);
    }
    for id in 0..2 {
        assert_eq!(
            glyphs.find(&mut pool, &key(id)),
            None,
            "evicted, found at the lookup"
        );
    }
    glyphs.insert_unplaced(key(8), 2);
    let colored = insert(&mut glyphs, &mut pool, key(9), AtlasFormat::Rgba8, full);
    glyphs.drop_evicted(&mut pool);
    for (id, want) in [
        (8, Found::Nothing),
        (9, Found::Raster(colored)),
        (3, Found::Raster(held[3])),
    ] {
        assert_eq!(glyphs.find(&mut pool, &key(id)), Some(want), "{id} kept");
    }
    assert_eq!(glyphs.cached_len(), 3);
    assert_eq!(glyphs.counters.evictions.count(), 3);
    for placement in &held[..3] {
        assert_eq!(pool.stamp(placement.raster.handle), None);
    }
}

/// Forgetting a family of keys gives their rasters back to the pool: the page's live texels drop
/// by exactly the forgotten raster's, `8 · 8 = 64`, and its handle reads as stale.
#[test]
fn forget_gives_its_rasters_back_to_the_pool() {
    let mut pool = pool();
    let mut icons = RasterAtlas::<TestKey>::new(Tenant::Icons);
    let kept = insert(
        &mut icons,
        &mut pool,
        key(1),
        AtlasFormat::R8,
        UVec2::splat(4),
    );
    let gone = insert(
        &mut icons,
        &mut pool,
        key(2),
        AtlasFormat::R8,
        UVec2::splat(8),
    );
    let live = |pool: &AtlasPool| pool.list(AtlasFormat::R8).page(0).unwrap().live_texels();
    assert_eq!(live(&pool), 16 + 64);
    icons.forget(&mut pool, |&id| id == key(1));
    assert_eq!(live(&pool), 16);
    assert_eq!(pool.placement(gone.raster.handle), None);
    assert_eq!(icons.cached_len(), 1);
    assert_eq!(icons.find(&mut pool, &key(1)), Some(Found::Raster(kept)));
}

/// Each non-drawing entry retires on its own last use. At display frame 1024 with a 120-frame
/// window an entry dies once `last_use + 120 + 1 <= 1024`, i.e. `last_use <= 903`.
#[test]
fn a_drained_ticket_retires_only_its_own_stale_empty() {
    let placed = AtlasSlot::Placed(PlacedRaster {
        handle: AtlasHandle {
            format: AtlasFormat::R8,
            key: SlabKey {
                idx: 0,
                generation: 0,
            },
        },
        bearing: I16Vec2::ZERO,
    });
    let unplaced = |last_use| AtlasSlot::Unplaced { last_use };
    let slots = [
        unplaced(1),    // 1 + 121 = 122 <= 1024 -> reclaimed
        unplaced(903),  // 903 + 121 = 1024 <= 1024 -> reclaimed
        unplaced(904),  // 904 + 121 = 1025 > 1024 -> re-filed
        unplaced(1024), // freshly found -> re-filed
        placed,         // placed -> the pool's to reclaim
    ];
    let mut entries = KeyedSlab::default();
    for (i, slot) in slots.into_iter().enumerate() {
        entries.insert(key(i as u16 + 1), slot);
    }
    let mut retire = |id| retire_unplaced(&mut entries, key(id), 1024);

    assert_eq!(retire(1), None);
    assert_eq!(retire(2), None);
    assert_eq!(
        retire(3),
        Some(1025),
        "an entry still inside its window is re-filed for its own deadline",
    );
    assert_eq!(retire(4), Some(1145));
    assert_eq!(
        retire(5),
        None,
        "a placed entry is not this wheel's business",
    );
    // A second ticket for a reclaimed key is a no-op, making an early or duplicate fire safe.
    assert_eq!(retire(1), None);

    let kept = (1..=5).filter(|&id| entries.contains(&key(id)));
    assert_eq!(kept.collect::<Vec<_>>(), [3, 4, 5]);
}
