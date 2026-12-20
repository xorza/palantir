//! The frame-wide half of the damage baseline.

use crate::primitives::paint::color::RgbaF32;

/// What a presented frame was painted under besides its widgets.
///
/// None of these belongs to a node, so no
/// [`NodeSnapshot`](crate::damage::node_snapshot::NodeSnapshot) diff sees them move. The display
/// is compared at frame entry in `FrameRuntime::take_frame_plan`; these can change mid-frame, so
/// they are compared at frame end. Compared whole, so a new field is covered.
///
/// - Clear color: pixels outside partial-frame scissors keep their old color.
/// - A font load changes measurement and glyphs without moving any key
///   (`TextShaper::font_epoch`).
/// - An effect reload changes its pixels and keeps the id each shape hashes
///   (`EffectRegistry::epoch`).
/// - The collision outlines move with the nodes they mark and belong to none, so a frame that
///   paints them repaints whole, and so does the first frame after the last one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameBaseline {
    pub(crate) clear: RgbaF32,
    pub(crate) font_epoch: u32,
    pub(crate) effect_epoch: u32,
    pub(crate) collision_overlay: bool,
}
