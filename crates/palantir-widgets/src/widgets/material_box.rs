//! [`MaterialBox`]: the box a themed float records in.

use crate::widgets::valid;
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

    /// [`Widget::record_material`](palantir_core::widget::Widget::record_material)'s check, for a
    /// float's `show` to run at its caller: the float records in a closure, which names no caller.
    ///
    /// # Panics
    ///
    /// Unless the chrome and the material hold their kinds.
    #[track_caller]
    pub(crate) fn assert_valid(&self) {
        valid::chrome(self.chrome);
        if let Some(material) = self.material {
            valid::material(material);
        }
    }
}
