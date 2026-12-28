//! [`EffectModule`]: a loaded effect as a backend compiles it.

use crate::primitives::effect::effect_kind::KindId;

/// A validated effect module: the complete WGSL palantir compiles, its kind and its image slots,
/// which pick its pipeline layout. A backdrop effect's stage also draws a
/// [`Material`](crate::Material)'s box through palantir's material path.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectModule {
    pub text: String,
    pub kind: KindId,
    pub image_slots: u8,
}
