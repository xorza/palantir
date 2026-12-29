//! [`EffectModule`]: a loaded effect as a backend compiles it.

use crate::effect::contract::{self, ContractSpec, ParamsLayout};
use crate::effect::effect_source::EffectSource;
use crate::effect::error::EffectError;
use crate::primitives::effect::effect_kind::{EffectKind, KindId};
use crate::primitives::effect::effect_params::EffectParams;

/// A validated effect module: the complete WGSL palantir compiles, its kind and its image slots,
/// which pick its pipeline layout. A backdrop effect's stage also draws a
/// [`Material`](crate::Material)'s box through palantir's material path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectModule {
    pub text: String,
    pub kind: KindId,
    pub image_slots: u8,
}

impl EffectModule {
    /// The module palantir compiles for `source`, once its WGSL meets the contract
    /// ([`contract::check`]).
    pub fn of<U: EffectParams, K: EffectKind>(
        source: &EffectSource<U, K>,
    ) -> Result<Self, EffectError> {
        contract::check(
            &source.wgsl,
            ContractSpec {
                kind: K::ID,
                params: ParamsLayout {
                    fields: U::FIELDS,
                    size: size_of::<U>(),
                },
                image_slots: source.image_slots,
            },
        )
    }
}
