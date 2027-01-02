//! The ring drawn around the keyboard-focused widget.

use crate::primitives::color::RgbaF32;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::error::assert_paint;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;

/// The ring around the focused widget, drawn by the framework, only while focus came from the
/// keyboard (CSS `:focus-visible`).
///
/// It paints inside the widget's arranged rect with its chrome's corners, so the widget's clip
/// never cuts it and layout never moves, and over the widget's content, as CSS paints an outline
/// above a box's children (<https://www.w3.org/TR/CSS21/zindex.html>), so a child that fills the
/// widget does not hide it.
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
pub struct FocusRingTheme {
    /// The outer band's color.
    pub color: RgbaF32,
    /// The outer band's width in logical px. `0` draws no ring, the inner band included.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub width: f32,
    /// A second band inside the first, so the ring shows on a control filled with
    /// [`Self::color`]. [`Border::NONE`] draws one band.
    pub inner: Border,
}

impl FocusRingTheme {
    /// Two bands: the palette's focus color at the line step, and inside it a hairline of
    /// `on_accent`, which shows where the ring lies on the accent. Two as WCAG's technique C40
    /// (<https://www.w3.org/WAI/WCAG22/Techniques/css/C40>) and WinUI's focus visual, whose inner
    /// border is 1 px thick by default
    /// (<https://learn.microsoft.com/uwp/api/windows.ui.xaml.frameworkelement.focusvisualsecondarythickness>).
    /// Refused: C40's 2 px inner band, which runs into the label of a segment, 2 px from its edge.
    pub const fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            color: p.border_focused,
            width: m.stroke.line,
            inner: Border::new(p.on_accent, m.stroke.hairline),
        }
    }

    /// The ring as a node records it; `None` where it paints nothing.
    #[track_caller]
    pub(crate) fn lowered(&self) -> Option<LoweredRing> {
        let outer = Border::new(self.color, self.width);
        assert_paint(outer.validate());
        assert_paint(self.inner.validate());
        LoweredRing::lower(outer, self.inner)
    }
}
