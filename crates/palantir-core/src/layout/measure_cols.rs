//! [`MeasureCols`]: what a measure leaves on each node, as the scratch, the snapshot arena and
//! a cache hit hold it.

use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::node_measure::NodeMeasure;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::offer;

/// The `available` of a node no measure reached this frame; no subtree is captured under it.
pub const UNMEASURED: Size = Size::new(f32::NAN, f32::NAN);

/// Whether two offers are the same one, bit for bit; `UNMEASURED` matches itself. A kept run
/// needs the exact offer, where `MeasureCache::try_lookup` also serves any finite offer past
/// `stable_from`.
pub const fn same_offer(a: Size, b: Size) -> bool {
    a.w.to_bits() == b.w.to_bits() && a.h.to_bits() == b.h.to_bits()
}

/// One row per node of what a measure found: each column declared once, here, and held whole by
/// the engine's scratch (one tree) and the snapshot arena (every captured tree in a row). A capture
/// borrows the scratch's and a cache hit the arena's, with its subtree's range. Refused: declaring
/// the columns again on the scratch, the arena, the capture input and the cache hit, where a new
/// column had to be added four times.
#[derive(Debug, Default)]
pub struct MeasureCols {
    pub desired: Vec<Size>,
    /// Each node's measured floor, margin-inclusive; see [`NodeMeasure`]. Arrange places a node at
    /// it when its slot is smaller than `desired`.
    pub(super) floor: Vec<Size>,
    /// Each node's [`NodeMeasure::stable_from`].
    pub(super) stable_from: Vec<Size>,
    pub intrinsics: Vec<IntrinsicSizes>,
    /// The offer each node was measured at; [`UNMEASURED`] where no measure reached it.
    pub available: Vec<Size>,
}

impl MeasureCols {
    /// Row `idx`'s measure, as [`Self::set_measured`] wrote it.
    #[inline]
    pub(super) fn measured(&self, idx: usize) -> NodeMeasure {
        NodeMeasure {
            size: self.desired[idx],
            floor: self.floor[idx],
            stable_from: self.stable_from[idx],
        }
    }

    /// `measured` as row `idx`'s size, floor and stable offer.
    #[inline]
    pub(super) fn set_measured(&mut self, idx: usize, measured: NodeMeasure) {
        let NodeMeasure {
            size,
            floor,
            stable_from,
        } = measured;
        self.desired[idx] = size;
        self.floor[idx] = floor;
        self.stable_from[idx] = stable_from;
    }

    /// `n` rows of a tree no measure reached yet. Destructured so a new column cannot be left
    /// un-reset.
    pub(super) fn resize_for(&mut self, n: usize) {
        let Self {
            desired,
            floor,
            stable_from,
            intrinsics,
            available,
        } = self;
        desired.clear();
        desired.resize(n, Size::ZERO);
        floor.clear();
        floor.resize(n, Size::ZERO);
        // A node measure never reaches, below a collapsed one, claims no range.
        stable_from.clear();
        stable_from.resize(n, Size::new(offer::AT_OFFER_ONLY, offer::AT_OFFER_ONLY));
        intrinsics.clear();
        intrinsics.resize(n, IntrinsicSizes::UNKNOWN);
        available.clear();
        available.resize(n, UNMEASURED);
    }

    pub(super) fn clear(&mut self) {
        let Self {
            desired,
            floor,
            stable_from,
            intrinsics,
            available,
        } = self;
        desired.clear();
        floor.clear();
        stable_from.clear();
        intrinsics.clear();
        available.clear();
    }

    pub(super) fn extend_from(&mut self, rows: &Self) {
        let Self {
            desired,
            floor,
            stable_from,
            intrinsics,
            available,
        } = self;
        desired.extend_from_slice(&rows.desired);
        floor.extend_from_slice(&rows.floor);
        stable_from.extend_from_slice(&rows.stable_from);
        intrinsics.extend_from_slice(&rows.intrinsics);
        available.extend_from_slice(&rows.available);
    }

    /// The row count, which every column holds.
    pub(super) fn len(&self) -> usize {
        let Self {
            desired,
            floor,
            stable_from,
            intrinsics,
            available,
        } = self;
        debug_assert_eq!(floor.len(), desired.len());
        debug_assert_eq!(stable_from.len(), desired.len());
        debug_assert_eq!(intrinsics.len(), desired.len());
        debug_assert_eq!(available.len(), desired.len());
        desired.len()
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::layout::measure_cols::MeasureCols;

    impl MeasureCols {
        pub const fn scratch_bytes(&self) -> usize {
            let Self {
                desired,
                floor,
                stable_from,
                intrinsics,
                available,
            } = self;
            heap::vec_bytes(desired)
                + heap::vec_bytes(floor)
                + heap::vec_bytes(stable_from)
                + heap::vec_bytes(intrinsics)
                + heap::vec_bytes(available)
        }
    }
}
