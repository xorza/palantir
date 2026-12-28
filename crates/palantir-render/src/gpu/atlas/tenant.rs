//! [`Tenant`]: who holds an atlas item, so an eviction reaches its owner.

/// What allocates from the pool. Eviction queues each evicted handle for its tenant, which drops
/// the key it held it under.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Tenant {
    Glyphs = 0,
    Icons = 1,
    CutoutTables = 2,
    Backdrops = 3,
}

impl Tenant {
    /// Every tenant in discriminant order, which indexes the pool's eviction queues.
    pub(crate) const ALL: [Self; 4] = [
        Self::Glyphs,
        Self::Icons,
        Self::CutoutTables,
        Self::Backdrops,
    ];

    pub(crate) const COUNT: usize = Self::ALL.len();
}

/// A tenant and the tag it names its own entry for an item by, returned with the item's eviction
/// ([`Evicted`](crate::gpu::atlas::atlas_handle::Evicted)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemOwner {
    pub(crate) tenant: Tenant,
    pub(crate) tag: u32,
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::gpu::atlas::tenant::{ItemOwner, Tenant};

    impl Tenant {
        /// Owner of an item filed under tag 0.
        pub const fn owner(self) -> ItemOwner {
            ItemOwner {
                tenant: self,
                tag: 0,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::atlas::tenant::Tenant;

    #[test]
    fn every_tenant_sits_at_its_discriminant() {
        for (at, tenant) in Tenant::ALL.into_iter().enumerate() {
            assert_eq!(tenant as usize, at);
        }
    }
}
