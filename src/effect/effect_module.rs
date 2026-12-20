//! [`EffectModule`]: a loaded effect as a backend compiles it.

use crate::primitives::effect::effect_kind::KindId;

/// A validated effect module: the complete WGSL palantir compiles, its kind and its image slots,
/// which pick its pipeline layout. A backdrop effect's stage also draws a
/// [`Material`](crate::Material)'s box through palantir's material path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EffectModule {
    pub(crate) text: String,
    pub(crate) kind: KindId,
    pub(crate) image_slots: u8,
}
