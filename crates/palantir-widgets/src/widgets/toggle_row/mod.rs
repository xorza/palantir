//! The shared `HStack [box, label]` behind the toggle widgets.

pub(crate) mod toggle_theme;

use crate::domain;
use crate::layouts::canvas_layout::CanvasLayout;
use crate::layouts::stack::Stack;
use crate::widgets::edit::Edit;
use crate::widgets::glyph;
use crate::widgets::glyph::GlyphPaint;
use crate::widgets::text::Text;
use crate::widgets::toggle_row::toggle_theme::ToggleTheme;
use crate::widgets::valid;
use palantir_core::widget::{Activation, HandlerCtx, On, Recorder, Selection, Widget, WidgetInput};
use palantir_core::{
    Chrome, Configure, Corners, PointerButton, Response, Sense, Sizing, TextInput, TextStyle,
    VAlign, WidgetId,
};

/// What [`Checkbox`](crate::Checkbox), the options of a [`RadioGroup`](crate::RadioGroup) and
/// [`Switch`](crate::Switch) share: one click target over a box and a label, and its label. Each
/// widget owns one and finishes through [`Self::show`] with its [`ToggleFace`].
#[derive(Debug)]
pub(crate) struct ToggleRow<'a> {
    pub(crate) widget: Widget,
    /// Empty records no text child.
    pub(crate) label: TextInput<'a>,
}

/// What sets one toggle apart from its siblings beside what paints inside its box.
#[derive(Debug)]
pub(crate) struct ToggleFace<'a> {
    /// The part of the toggle's theme every toggle has.
    pub(crate) theme: &'a ToggleTheme,
    /// The box child, a canvas of a fixed size; [`ToggleRow::show`] stamps its id and chrome onto
    /// it.
    pub(crate) boxed: Widget,
    /// Corner radius forced onto the box chrome so the radio pip and the switch track read as
    /// pills whatever the theme sets; `None` keeps the theme's.
    pub(crate) pill: Option<f32>,
}

/// The side of a toggle's box, a pixel at least, so a box too small to see still takes a hit.
pub(crate) const fn box_side(theme: &ToggleTheme) -> f32 {
    domain::length_at_least(theme.box_size, 1.0)
}

impl<'a> ToggleFace<'a> {
    /// A square box of the [side](box_side) `theme` gives, its corners the theme's.
    pub(crate) fn square(theme: &'a ToggleTheme) -> Self {
        let side = Sizing::fixed(box_side(theme));
        Self {
            theme,
            boxed: Widget::new().size((side, side)),
            pill: None,
        }
    }
}

/// The box of a toggle as it records, which what paints inside it reads.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ToggleBox<'a> {
    /// The toggle's, which the ids inside the box derive from.
    pub(crate) id: WidgetId,
    /// The box's resolved chrome, as the switch insets its knob by the animating border width.
    pub(crate) chrome: &'a Chrome,
    pub(crate) disabled: bool,
}

impl ToggleRow<'_> {
    #[track_caller]
    pub(crate) fn new() -> Self {
        Self {
            widget: Widget::new().sense(Sense::CLICK).focusable(true),
            label: TextInput::default(),
        }
    }

    /// Records the row of the toggle `face` sets apart, `paint` drawing inside its box, with
    /// `glyph` between the box and the label (a radio option shows one). A click or Space activates
    /// it.
    #[track_caller]
    pub(crate) fn show(
        self,
        ui: &mut Recorder,
        face: ToggleFace<'_>,
        checked: bool,
        glyph: Option<impl GlyphPaint>,
        paint: impl FnOnce(&mut Recorder, ToggleBox<'_>),
    ) -> Response {
        let ToggleFace { theme, boxed, pill } = face;
        let Self { mut widget, label } = self;
        let response = widget.activation_response(ui, Activation::Toggle);
        let id = response.id;

        let ambient = ui.theme().text;
        let plan = theme.plan(&response, Selection::from(checked), ambient);
        let mut look = widget.wear(ui, plan);
        if let Some(radius) = pill {
            look.chrome.corners = Corners::all(radius);
        }
        // The box wears it inside the row's body, a closure, where a panic loses the caller's line.
        valid::chrome(&look.chrome);
        let row = Stack::row().gap(theme.gap).child_align(VAlign::Center);

        widget.record(ui, None, row, |ui| {
            boxed
                .id(id.with("box"))
                .record(ui, Some(&look.chrome), CanvasLayout, |ui| {
                    let toggle = ToggleBox {
                        id,
                        chrome: &look.chrome,
                        disabled: response.disabled,
                    };
                    paint(ui, toggle);
                });
            glyph::record(ui, id.with("icon"), &look.text, glyph);
            if !label.is_empty() {
                Text::new(label)
                    .id(id.with("label"))
                    .style(&look.text)
                    .text_align(VAlign::Center)
                    .show(ui);
            }
        });
        response
    }

    /// [`Self::show`] for a toggle of a bool that is `on`, which an activation flips.
    #[track_caller]
    pub(crate) fn show_flip(
        self,
        ui: &mut Recorder,
        face: ToggleFace<'_>,
        on: bool,
        paint: impl FnOnce(&mut Recorder, ToggleBox<'_>),
    ) -> Response<Edit<bool>> {
        let glyph = None::<fn(&mut Recorder, &TextStyle)>;
        let response = self.show(ui, face, on, glyph, paint);
        response
            .making()
            .handle(ui, On::Input(response.id), on, flip)
    }
}

/// Flip a toggle that is `on` as it is clicked.
fn flip(on: &mut bool, (): &mut (), input: WidgetInput<'_>, ctx: &mut HandlerCtx<'_, Edit<bool>>) {
    if let WidgetInput::Click(PointerButton::Left, _) = input {
        *on = !*on;
        Edit::step(*on, ctx.events);
    }
}

#[cfg(test)]
mod tests;
