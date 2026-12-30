//! A node's layout mode, and the two cases where it is not yet known (a grid or a placed widget
//! built before its definition was interned).

use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::sizing::SizeSpec;
use std::mem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NodeMode {
    Resolved(LayoutMode),
    PendingGrid,
    PendingPlacing,
}

impl NodeMode {
    /// Whether `mode` refines this one rather than replacing it.
    ///
    /// A grid's tracks and a placed widget's layout arrive after the builder chain (it has no
    /// `Ui`) through [`Node::set_mode`](crate::scene::node::Node::set_mode); an installed mode
    /// refines a node, never turns a grid into a stack.
    #[inline]
    pub(super) fn accepts(self, mode: LayoutMode) -> bool {
        match self {
            Self::PendingGrid => matches!(mode, LayoutMode::Grid(_)),
            Self::PendingPlacing => matches!(mode, LayoutMode::Placed(_)),
            Self::Resolved(cur) => mem::discriminant(&cur) == mem::discriminant(&mode),
        }
    }

    /// This mode on a node of `size`: a viewport that hugs an axis it pans fits its content there
    /// ([`ScrollAxes::fit_content`](crate::primitives::layout::scroll_axes::ScrollAxes::fit_content)).
    #[inline(always)]
    pub(super) const fn sized(self, size: SizeSpec) -> Self {
        match self {
            Self::Resolved(LayoutMode::Scroll(axes)) => {
                Self::Resolved(LayoutMode::Scroll(axes.fit_content(size)))
            }
            mode => mode,
        }
    }

    #[inline(always)]
    pub(super) fn resolved(self) -> LayoutMode {
        match self {
            Self::Resolved(mode) => mode,
            Self::PendingGrid => {
                panic!("grid node recorded before its definition was installed")
            }
            Self::PendingPlacing => panic!("a placed widget was recorded with no `place_by`"),
        }
    }
}
