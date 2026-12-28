//! The frame state one cascade run reads.

use crate::display::Display;
use crate::layout::Layout;
use crate::scene::forest::Forest;

/// What a cascade is built from: [`CascadeKey::new`](crate::cascade::cascade_key::CascadeKey::new)
/// hashes it, and [`CascadeEngine::run`](crate::cascade::engine::CascadeEngine::run) walks it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct CascadeSource<'a> {
    pub forest: &'a Forest,
    pub layout: &'a Layout,
    pub display: Display,
    /// `TextShaper::font_epoch`: a later font load can move ink extent without moving any rect or
    /// authoring.
    pub font_epoch: u32,
}
