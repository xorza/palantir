//! [`Glyph`]: what stands before a label, in a square of the label's line height.

use std::fmt;

use palantir_core::widget::{Leaf, Recorder, Widget};
use palantir_core::{Configure, IconHandle, IconPaint, Shape, Sizing, TextStyle};

/// What stands before a label, in a square of the label's line height, so it sits on the label's
/// line:
///
/// ```
/// # use palantir_core::{IconHandle, RgbaF32, Shape, Ui};
/// # use palantir_widgets::{Button, Glyph};
/// # fn demo(ui: &mut Ui<()>, open: IconHandle) {
/// Button::new("Open").icon(open).show(ui);
/// Button::new("Record")
///     .icon(Glyph::Painted(&|ui, text| {
///         ui.add_shape(Shape::rect().corners(text.line_height() * 0.5), text.color);
///     }))
///     .show(ui);
/// # }
/// ```
#[derive(Clone, Copy)]
pub enum Glyph<'a> {
    /// An icon of the registry, in the label's ink.
    Icon(IconHandle),
    /// Drawn by the app in the square's own space, from its top left, handed the style the label
    /// resolved, so it may take the label's ink and change with it.
    Painted(&'a dyn Fn(&mut Recorder, &TextStyle)),
}

impl fmt::Debug for Glyph<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Icon(icon) => f.debug_tuple("Icon").field(icon).finish(),
            Self::Painted(_) => f.debug_tuple("Painted").finish_non_exhaustive(),
        }
    }
}

impl From<IconHandle> for Glyph<'_> {
    fn from(icon: IconHandle) -> Self {
        Self::Icon(icon)
    }
}

impl Glyph<'_> {
    /// Records it as the leaf `widget`, which says where it stands, beside a label in `text`.
    pub(crate) fn record(self, ui: &mut Recorder, widget: Widget, text: &TextStyle) {
        let side = Sizing::fixed(text.line_height());
        widget
            .size((side, side))
            .record(ui, None, Leaf, |ui| match self {
                Self::Icon(icon) => {
                    ui.add_shape(Shape::rect(), IconPaint::new(icon).tint(text.color));
                }
                Self::Painted(paint) => paint(ui, text),
            });
    }
}

/// What paints over a button's face, in the style of its label: a name for each closure or fn that
/// does. Nothing implements it by hand. [`Button::show_with`](crate::Button::show_with) says in
/// which space it paints.
pub trait GlyphPaint: FnOnce(&mut Recorder, &TextStyle) {}

impl<F> GlyphPaint for F where F: FnOnce(&mut Recorder, &TextStyle) {}
