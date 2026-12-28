//! What loading a [`DockLayout`](crate::DockLayout) into a [`DockState`](crate::DockState) refuses.

use crate::widgets::dock::dock_path::DockPath;
use crate::widgets::dock::tab_group::TabGroupId;
use crate::widgets::splitter::split_size::SplitSize;
use std::error;
use std::fmt;

/// A structural violation found in a dock layout as it loads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DockError<T> {
    /// The nodes are not in canonical pre-order.
    NonCanonical,
    /// A child index points past the end of the node vector.
    NodeOutOfRange {
        /// The offending child index.
        idx: u32,
    },
    /// A chain of splits is deeper than a [`DockPath`] addresses, seven levels.
    SplitNesting,
    /// A split's size is out of bounds: a ratio outside the clamp, or pixels that are not a
    /// finite length.
    SplitSize {
        /// The offending size.
        size: SplitSize,
    },
    /// The vector holds slots the root cannot reach.
    UnreachableSlots,
    /// No group holds the pinned tab.
    MissingPinnedTab,
    /// Two groups share an id, so every operation addressed to it is ambiguous.
    DuplicateGroup {
        /// The id both groups claim.
        group: TabGroupId,
    },
    /// A group holds no tabs.
    EmptyGroup {
        /// The empty group.
        group: TabGroupId,
    },
    /// A group's visible index points past its own tab list.
    ActiveTabOutOfRange {
        /// The group whose visible index is out of range.
        group: TabGroupId,
    },
    /// One tab appears in two places.
    DuplicateTab {
        /// The tab found in two places.
        tab: T,
    },
    /// The focused group is not in the tree.
    MissingFocusedGroup {
        /// The id focus points at.
        group: TabGroupId,
    },
    /// The group-id counter can't mint a fresh id: it would repeat one in use, or stands past half its range, where no dock counts to.
    GroupAllocator {
        /// The id the counter would mint next.
        next_group: u64,
    },
}

impl<T: fmt::Debug> fmt::Display for DockError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonCanonical => write!(f, "dock nodes are not in canonical pre-order"),
            Self::NodeOutOfRange { idx } => write!(f, "dock node index {idx} out of range"),
            Self::SplitNesting => {
                write!(f, "splits nest deeper than {} levels", DockPath::CAPACITY)
            }
            Self::SplitSize { size } => write!(f, "split size {size:?} out of bounds"),
            Self::UnreachableSlots => write!(f, "dock tree has slots unreachable from the root"),
            Self::MissingPinnedTab => write!(f, "no group holds the pinned tab"),
            Self::DuplicateGroup { group } => write!(f, "dock group {group:?} appears twice"),
            Self::EmptyGroup { group } => write!(f, "dock group {group:?} is empty"),
            Self::ActiveTabOutOfRange { group } => {
                write!(f, "dock group {group:?} active tab out of range")
            }
            Self::DuplicateTab { tab } => write!(f, "tab {tab:?} appears twice"),
            Self::MissingFocusedGroup { group } => write!(f, "focused group {group:?} is missing"),
            Self::GroupAllocator { next_group } => {
                write!(f, "dock group counter {next_group} cannot mint a fresh id")
            }
        }
    }
}

impl<T: fmt::Debug> error::Error for DockError<T> {}
