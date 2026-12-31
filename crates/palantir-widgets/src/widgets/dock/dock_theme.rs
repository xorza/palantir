//! What a dock paints that a tab strip does not: the drop preview and the pointer-trailing chip.

use crate::recipe;
use glam::Vec2;
use palantir_core::{Border, Chrome, Metrics, Palette, Spacing, WidgetLook};

/// Visuals for `DockView`, dock-specific only: dividers read
/// [`WidgetsTheme::splitter`](crate::WidgetsTheme::splitter) and pane strips
/// [`WidgetsTheme::tabs`](crate::WidgetsTheme::tabs).
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct DockTheme {
    /// The region a drop would occupy: its wash, outline and corners.
    pub preview: Chrome,
    /// The chip trailing the pointer while a tab is dragged.
    pub ghost: WidgetLook,
    /// Inset between the ghost chip's edges and its label.
    #[serde(deserialize_with = "palantir_core::widget::file::padding")]
    pub ghost_padding: Spacing,
    /// Where the ghost chip sits relative to the pointer.
    #[serde(deserialize_with = "palantir_core::widget::file::offset2")]
    pub ghost_offset: Vec2,
}

impl DockTheme {
    /// Drop previews and the drag ghost, both drawn in the palette's accent. The ghost reads as a
    /// tab lifted off its strip: a tab's corners and inset, on the strip's `surround` band.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            preview: Chrome::rounded(p.accent.with_alpha8(46), m.radius.mark)
                .with_border(Border::new(p.accent, m.stroke.fine)),
            ghost: WidgetLook::new(
                Chrome::rounded(p.surround, m.radius.card)
                    .with_border(Border::new(p.accent, m.stroke.hairline)),
            ),
            ghost_padding: recipe::row_padding(m),
            ghost_offset: Vec2::new(m.space.md, m.space.lg),
        }
    }
}
