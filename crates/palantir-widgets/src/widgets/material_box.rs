//! [`MaterialBox`]: the box a themed float records in.

use palantir_core::{Chrome, Material};

/// A theme slot's box: its chrome, over the material it wears, if any.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MaterialBox<'a> {
    pub(crate) chrome: &'a Chrome,
    pub(crate) material: Option<&'a Material>,
}

impl<'a> MaterialBox<'a> {
    /// `own`, a chrome the caller set, which wears no material, or else this box, its theme slot's.
    #[must_use]
    pub(crate) const fn unless(self, own: Option<&'a Chrome>) -> Self {
        match own {
            Some(chrome) => Self {
                chrome,
                material: None,
            },
            None => self,
        }
    }
}
