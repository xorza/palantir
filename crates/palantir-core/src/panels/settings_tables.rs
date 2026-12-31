//! [`SettingsTables`]: what the children of a panel were set to, and where a pass finds it.

use crate::common::non_max::NonMaxU32;
use crate::panels::child_data::ChildData;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::node_settings::NodeSettings;
use bytemuck::{CheckedBitPattern, NoUninit};

/// What the nodes of a tree were set to, which a [`ChildAt`] points into: plain columns, as
/// `panels` stands below the tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SettingsTables<'a> {
    pub(crate) layouts: &'a [LayoutCore],
    pub(crate) bounds: &'a [BoundsExtras],
    pub(crate) child_data: &'a ChildData,
}

/// Where a child stands in the tables of its tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChildAt {
    /// Its place among the nodes.
    pub(crate) node_idx: u32,
    /// Its place among the bounds; `None` where it has the default ones.
    pub(crate) bounds_idx: Option<NonMaxU32>,
    /// Its place among the child data; `None` where its panel gave it none.
    pub(crate) data_idx: Option<NonMaxU32>,
}

impl<'a> SettingsTables<'a> {
    /// What the panel of the child gave it, where that is a `T`.
    #[inline]
    #[track_caller]
    pub(crate) fn child_data<T: NoUninit + CheckedBitPattern>(self, at: ChildAt) -> Option<T> {
        self.child_data.get(at.data_idx?)
    }

    #[inline]
    #[track_caller]
    pub(crate) fn settings(self, at: ChildAt) -> NodeSettings<'a> {
        NodeSettings {
            core: &self.layouts[at.node_idx as usize],
            bounds: at
                .bounds_idx
                .map_or(&BoundsExtras::DEFAULT, |idx| &self.bounds[idx.idx()]),
        }
    }
}
