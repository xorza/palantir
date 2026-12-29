//! [`IconRef`] — which icon of which loaded set. Lives in `primitives` because `shape` records it
//! through an [`IconHandle`].

use crate::primitives::identity::icon_handle::IconHandle;
use crate::primitives::identity::icon_id::IconId;
use crate::primitives::identity::icon_set_id::IconSetId;

/// Which icon of which loaded set. Split from [`IconHandle`] so the atlas
/// key holds identity without the size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IconRef {
    pub set: IconSetId,
    pub(crate) icon: IconId,
}

impl IconRef {
    /// The icon `handle` names.
    #[inline]
    pub const fn of(handle: IconHandle) -> Self {
        handle.icon
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::identity::icon_id::IconId;
    use crate::primitives::identity::icon_ref::IconRef;
    use crate::primitives::identity::icon_set_id::IconSetId;

    impl IconRef {
        pub const fn fixture(set: u16, icon: u16) -> Self {
            Self {
                set: IconSetId::new(set, 0),
                icon: IconId::new(icon),
            }
        }
    }
}
