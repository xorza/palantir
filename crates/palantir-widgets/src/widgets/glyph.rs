//! A glyph before a label: what a row paints ahead of its label, in a text-line square of its own.

use palantir_core::widget::{Leaf, Recorder, Widget};
use palantir_core::{Configure, IconHandle, IconPaint, Shape, Sizing, TextStyle, WidgetId};

/// What paints a widget's glyph, in the style of its label: a name for each closure or fn that does.
/// Nothing implements it by hand. The widget's `show_with` says in which space it paints.
pub trait GlyphPaint: FnOnce(&mut Recorder, &TextStyle) {}

impl<F> GlyphPaint for F where F: FnOnce(&mut Recorder, &TextStyle) {}

/// Records what `paint` draws, where there is one, as leaf `id` before a label in `text`: a leaf of
/// its own, so the row lays it out, a square of the text's line height, so it sits on the label's
/// line, and handed the label's style, so it takes the label's ink and changes with it. `paint`
/// draws in the leaf's own space, from the origin.
pub(crate) fn record(
    ui: &mut Recorder,
    id: WidgetId,
    text: &TextStyle,
    paint: Option<impl GlyphPaint>,
) {
    let Some(paint) = paint else {
        return;
    };
    let side = Sizing::fixed(text.line_height());
    Widget::new()
        .id(id)
        .size((side, side))
        .record(ui, None, Leaf, |ui| paint(ui, text));
}

/// Paints `icon`, of the registry, in the label's ink.
pub(crate) fn icon(icon: IconHandle) -> impl GlyphPaint {
    move |ui, text| {
        ui.add_shape(Shape::rect(), IconPaint::new(icon).tint(text.color));
    }
}
