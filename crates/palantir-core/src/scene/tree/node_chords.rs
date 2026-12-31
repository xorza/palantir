//! [`NodeChords`]: the chords one node's input scope names.

use crate::primitives::input::shortcut::Shortcut;
use crate::scene::tree::node_id::NodeId;

/// The chords the [`KeyScope`](crate::KeyScope) of `node` names, never none: few nodes name any, so
/// a row stands for each that does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeChords {
    pub(crate) node: NodeId,
    pub(crate) chords: &'static [Shortcut],
}
