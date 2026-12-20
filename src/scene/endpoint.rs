//! The crate's `(plane, node)` address.

use crate::scene::plane::Plane;
use crate::scene::tree::node_id::NodeId;

/// Where one recorded node sits: its `NodeId` plus the plane whose tree holds it. A `NodeId` alone
/// addresses nothing, as the index repeats across plane trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Endpoint {
    pub(crate) plane: Plane,
    pub(crate) node: NodeId,
}
