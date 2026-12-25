//! What changed between two frames, and what has to be painted again.

use crate::damage::Damage;
use crate::damage::region::DamageRegion;

mod arena;
mod backdrops;
mod clipping;
mod shapes;
mod support;
mod surface;
mod transforms;
mod tree;

impl Damage {
    /// The rects of a partial frame; panics on any other outcome. A `Damage` carries measured
    /// coverage that rect literals cannot know, so cases compare rects.
    fn expect_partial(damage: Option<Self>) -> DamageRegion {
        match damage {
            Some(Self::Partial(damage)) => damage.region,
            other => panic!("expected partial damage, got {other:?}"),
        }
    }
}
