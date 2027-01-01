//! Spatial index over paint-rect AABBs for the composer's paint-order overlap checks: the text
//! batches' rects and each higher-kind tier's. A flat `Vec<URect>` scan costs every query the
//! whole set, which dominates compose time in text-dense UIs.
//!
//! Real workloads keep dozens to ~200 rects live; most queries die at the union pre-reject and a
//! survivor walks a few tiles.
//!
//! Refused: a union pre-reject plus linear scan, which still scans too much on surviving queries;
//! a conservative coverage bitmap, which needs small cells to avoid false-positive flushes and
//! then loses; sorted sweeps, interval trees and BVHs, which need an O(n log n) rebuild per frame.
//! Exactness is what the grid pays for.

use crate::renderer::frontend::composer::tile_index::TileIndex;
use glam::UVec2;
use palantir_core::parts::URect;

/// The most rects a set scans without its index: past it a query indexes the rects not yet indexed
/// in the [`TileIndex`] and tests only the tiles it touches.
const LINEAR_RECTS: usize = 32;

/// A set of paint-rect AABBs that answers whether a rect overlaps any of them: the composer's one
/// overlap index, for the text batches and every higher-kind tier alike. A query scans up to
/// `LINEAR_RECTS` rects; past that it indexes the rects pushed since the last query and walks
/// only the tiles it overlaps. Indexed by queries, not pushes, since most sets are never queried
/// at length. Refused: an eager index for text and a lazy one per tier, two policies over one
/// `TileIndex` tuned and tested apart.
#[derive(Debug, Default)]
pub(crate) struct RectGrid {
    rects: Vec<URect>,
    /// Union AABB of every rect: an O(1) pre-reject for [`Self::any_overlap`]. Zero-sized means
    /// empty.
    union: URect,
    /// The rects `rects[..indexed]`, by tile, as indices into `rects`. Shaped by the first index,
    /// not by [`Self::start_frame`]: most sets never pass `LINEAR_RECTS`, and shaping each would
    /// allocate a viewport of tiles nothing reads.
    pub tiles: TileIndex,
    indexed: usize,
    /// The viewport [`Self::start_frame`] gave, until the first index shapes `tiles` to it.
    unshaped: Option<UVec2>,
    #[cfg(test)]
    intersect_tests: std::cell::Cell<u32>,
}

impl RectGrid {
    /// Drops every rect, and gives the tiles the `viewport` they take on their first index.
    pub(crate) fn start_frame(&mut self, viewport: UVec2) {
        self.clear();
        self.unshaped = Some(viewport);
        #[cfg(test)]
        self.intersect_tests.set(0);
    }

    pub(crate) fn clear(&mut self) {
        self.rects.clear();
        self.union = URect::ZERO;
        if self.indexed > 0 {
            self.tiles.clear();
            self.indexed = 0;
        }
    }

    pub(crate) fn push(&mut self, r: URect) {
        if r.is_paint_empty() {
            return;
        }
        self.rects.push(r);
        self.union = self.union.union(r);
    }

    pub(super) const fn union(&self) -> URect {
        self.union
    }

    /// `true` if any rect intersects `q`, returning on the first hit. The union reject inline,
    /// since every draw asks it of the sets above its own; the scan behind it out of line.
    #[inline]
    pub(crate) fn any_overlap(&mut self, q: URect) -> bool {
        !q.is_paint_empty() && self.union.intersects(q) && self.any_overlap_inside(q)
    }

    #[inline(never)]
    fn any_overlap_inside(&mut self, q: URect) -> bool {
        if self.rects.len() <= LINEAR_RECTS {
            return self.rects.iter().any(|r| r.intersects(q));
        }
        self.index_pending();
        self.tiles.any_over(self.tiles.span(q.min, q.max()), |at| {
            #[cfg(test)]
            self.intersect_tests.update(|tests| tests + 1);
            self.rects[at as usize].intersects(q)
        })
    }

    fn index_pending(&mut self) {
        if let Some(viewport) = self.unshaped.take() {
            self.tiles.start_frame(viewport);
        }
        for (at, rect) in self.rects.iter().enumerate().skip(self.indexed) {
            self.tiles
                .insert(at as u32, self.tiles.span(rect.min, rect.max()));
        }
        self.indexed = self.rects.len();
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::renderer::frontend::composer::rect_grid::RectGrid;
    use palantir_core::internals::heap;

    impl RectGrid {
        pub(crate) const fn scratch_bytes(&self) -> usize {
            let Self {
                rects,
                union: _,
                tiles,
                indexed: _,
                unshaped: _,
                #[cfg(test)]
                    intersect_tests: _,
            } = self;
            tiles.scratch_bytes() + heap::vec_bytes(rects)
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::renderer::frontend::composer::rect_grid::RectGrid;

    impl RectGrid {
        pub(crate) const fn tile_bytes(&self) -> usize {
            self.tiles.scratch_bytes()
        }

        pub(crate) const fn intersect_tests(&self) -> u32 {
            self.intersect_tests.get()
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod bench;

#[cfg(test)]
mod tests;
