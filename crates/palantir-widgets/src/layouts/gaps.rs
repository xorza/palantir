//! The gaps of a line.

/// `gap` laid *between* `count` items: `count - 1` of them, none for one item or none.
#[inline]
pub(crate) const fn between(gap: f32, count: usize) -> f32 {
    gap * count.saturating_sub(1) as f32
}
