//! [`AnimationKey`]: the cause of an animated target.

use crate::common::content_hash::ContentHash;
use std::hash::Hash;

/// What an animated target follows from. A new target under the same key means its inputs moved,
/// as in a theme transition: the value follows it at once and a running motion keeps its offset
/// and clock. A new key, or none, starts a motion. As UIKit's additive animations add a new
/// animation's delta to the model value (WWDC 2014, session 236).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AnimationKey(ContentHash);

impl AnimationKey {
    /// The key of `cause`, by its hash: equal causes give equal keys.
    pub fn from_hash(cause: impl Hash) -> Self {
        Self(ContentHash::of(cause))
    }
}
