//! The frame state one cascade run reads.

use crate::display::Display;
use crate::layout::frame_layout::FrameLayout;
use crate::scene::forest::Forest;

/// What a cascade is built from: `CascadeKey::new`
/// hashes it, and [`CascadeEngine::run`](crate::cascade::engine::CascadeEngine::run) walks it.
#[derive(Clone, Copy, Debug)]
pub struct CascadeSource<'a> {
    pub forest: &'a Forest,
    pub layout: &'a FrameLayout,
    pub display: Display,
    /// `ShaperParts::font_epoch`: a later font load can move ink extent without moving any rect or
    /// authoring.
    pub font_epoch: u32,
}
