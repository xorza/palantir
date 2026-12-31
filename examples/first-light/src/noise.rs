//! Noise that is the same each time: what a night's frames are grained with.

use palantir::glam::Vec2;

/// A value of 0 to 1 for a grid's point.
pub(crate) fn hash(at: Vec2) -> f32 {
    let seed = (at.x as i32).cast_unsigned().wrapping_mul(0x9e37_79b1)
        ^ (at.y as i32).cast_unsigned().wrapping_mul(0x85eb_ca77);
    let mixed = (seed ^ (seed >> 15)).wrapping_mul(0x2c1b_3c6d);
    let mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) >> 8) as f32 / 16_777_216.0
}
