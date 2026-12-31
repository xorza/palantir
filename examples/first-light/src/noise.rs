//! Noise that is the same each time: what the app draws its pictures from.

use palantir::glam::Vec2;

/// Value noise in `octaves`, each twice as fine and half as strong; 0 to 1.
pub(crate) fn layered(mut at: Vec2, octaves: u32) -> f32 {
    let (mut sum, mut weight) = (0.0, 0.5);
    for _ in 0..octaves {
        sum += weight * value(at);
        weight *= 0.5;
        at = 2.03 * at + Vec2::splat(11.7);
    }
    sum
}

/// Random values on a grid, smoothed between its points; 0 to 1.
pub(crate) fn value(at: Vec2) -> f32 {
    let cell = at.floor();
    let t = at - cell;
    let t = t * t * (Vec2::splat(3.0) - 2.0 * t);
    let row = |y: f32| {
        let left = hash(cell + Vec2::new(0.0, y));
        left + t.x * (hash(cell + Vec2::new(1.0, y)) - left)
    };
    let top = row(0.0);
    top + t.y * (row(1.0) - top)
}

/// A value of 0 to 1 for a grid's point.
pub(crate) fn hash(at: Vec2) -> f32 {
    let seed = (at.x as i32).cast_unsigned().wrapping_mul(0x9e37_79b1)
        ^ (at.y as i32).cast_unsigned().wrapping_mul(0x85eb_ca77);
    let mixed = (seed ^ (seed >> 15)).wrapping_mul(0x2c1b_3c6d);
    let mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) >> 8) as f32 / 16_777_216.0
}

pub(crate) fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
