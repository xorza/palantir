//! [`ResolvedShape`]: what a run shapes to at a committed width.

use crate::text::extent::TextExtent;
use crate::text::key::TextShapeKey;

/// The shape that answers a [`WrapBound`](crate::text::key::WrapBound). Under mono, which files no
/// buffer, `key` is the unbounded one.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct ResolvedShape {
    pub key: TextShapeKey,
    pub extent: TextExtent,
}
