//! The frame-wide half of the damage baseline.

use crate::primitives::color::RgbaF32;

/// What a presented frame was painted under besides its widgets.
///
/// None of these belongs to a node, so no
/// [`NodeSnapshot`](crate::damage::node_snapshot::NodeSnapshot) diff sees them move. The display
/// is compared at frame entry in `FrameSchedule::plan`; these can change mid-frame, so
/// they are compared at frame end. Compared whole, so a new field is covered.
///
/// - Clear color: pixels outside partial-frame scissors keep their old color.
/// - A font load changes measurement and glyphs without moving any key
///   (`TextShaper::font_epoch`).
/// - An effect reload changes its pixels and keeps the id each shape hashes
///   (`EffectRegistry::epoch`).
/// - The collision outlines move with the nodes they mark and belong to none, so a frame that
///   paints them repaints whole, and so does the first frame after the last one.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameBaseline {
    pub clear: RgbaF32,
    pub font_epoch: u32,
    pub effect_epoch: u32,
    pub collision_overlay: bool,
}
