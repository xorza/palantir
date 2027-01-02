//! A node's chrome, as its paint row.

use crate::common::content_hash::ContentHash;
use crate::primitives::geometry::corners::Corners;
use crate::shape::paint::lowered_paint::LoweredPaint;

#[derive(Clone, Copy, Debug)]
pub struct ChromeRow {
    pub paint: LoweredPaint,
    pub corners: Corners,
    /// Of the paint, the corners and the focus ring over them, which
    /// [`Tree::focus_ring`](crate::scene::tree::Tree) holds.
    pub hash: ContentHash,
}
