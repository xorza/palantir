//! [`ButtonFace`]: what a button or a segment shows on its chrome, an icon and a label.

use crate::layouts::justify::Justify;
use crate::layouts::stack::Stack;
use crate::widgets::glyph::{Glyph, GlyphPaint};
use crate::widgets::text::Text;
use palantir_core::widget::{Leaf, Recorder, Widget};
use palantir_core::{Align, AnimatedLook, Configure, HAlign, Shape, TextInput, TextWrap, WidgetId};

/// The label of a button and the icon before it, placed together in the button's padding. With no
/// icon it is one node, the label a shape on it; an icon and a label are laid out in a row.
#[derive(Debug)]
pub(crate) struct ButtonFace<'a> {
    pub(crate) icon: Option<Glyph<'a>>,
    pub(crate) label: TextInput<'a>,
    pub(crate) wrap: TextWrap,
    pub(crate) align: Align,
}

impl ButtonFace<'_> {
    /// Records the face on `widget`, of the id `id`, in `look`, `gap` between its icon and its label,
    /// and what `paint` draws over it.
    pub(crate) fn record(
        self,
        ui: &mut Recorder,
        widget: Widget,
        id: WidgetId,
        look: &AnimatedLook,
        gap: f32,
        paint: impl GlyphPaint,
    ) {
        let Self {
            icon,
            label,
            wrap,
            align,
        } = self;
        let Some(icon) = icon else {
            widget.record(ui, Some(&look.chrome), Leaf, |ui| {
                if !label.is_empty() {
                    ui.add_shape(
                        Shape::text(label, look.text.font()).wrap(wrap).align(align),
                        look.text.color,
                    );
                }
                paint(ui, &look.text);
            });
            return;
        };
        let justify = match align.halign() {
            HAlign::Auto | HAlign::Left | HAlign::Stretch => Justify::Start,
            HAlign::Center => Justify::Center,
            HAlign::Right => Justify::End,
        };
        let row = Stack::row()
            .gap(gap)
            .child_align(align.valign())
            .justify(justify);
        widget.record(ui, Some(&look.chrome), row, |ui| {
            icon.record(ui, Widget::new().id(id.with("icon")), &look.text);
            if !label.is_empty() {
                Text::new(label)
                    .id(id.with("label"))
                    .style(&look.text)
                    .text_wrap(wrap)
                    .text_align(align)
                    .show(ui);
            }
            paint(ui, &look.text);
        });
    }
}
