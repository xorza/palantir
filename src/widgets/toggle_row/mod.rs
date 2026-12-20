//! The shared `HStack [box, label]` behind the toggle widgets.

use crate::primitives::geometry::corners::Corners;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::text_input::TextInput;
use crate::theme::Theme;
use crate::theme::check_state::CheckState;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::toggle::ToggleTheme;
use crate::ui::Ui;
use crate::widget_core::activation::Activation;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::label_glyph::Glyph;
use crate::widgets::text::Text;
use std::rc::Rc;

/// What [`Checkbox`](crate::Checkbox), the options of a [`RadioGroup`](crate::RadioGroup) and
/// [`Switch`](crate::Switch) share: one click target over a box and a label, its label and its
/// theme override. Each widget owns one and finishes through [`Self::show`] with its
/// [`ToggleFace`].
#[derive(Debug)]
pub(crate) struct ToggleRow<'a> {
    pub(crate) widget: Widget,
    /// Empty records no text child.
    pub(crate) label: TextInput<'a>,
    pub(crate) style: Option<&'a ToggleTheme>,
}

/// What sets one toggle apart from its siblings: how an activation moves its bound value, its
/// slot, its box and what paints inside the box.
pub(crate) trait ToggleFace {
    fn settle(self, activated: bool) -> Settled;
    /// The slot used when the caller set no style.
    fn slot(theme: &Theme) -> &ToggleTheme;
    /// The box child; [`ToggleRow::show`] stamps its id and chrome onto it. A square of the
    /// [box's side](ToggleTheme::box_side) unless the toggle draws another shape.
    fn boxed(slot: &ToggleTheme) -> Widget {
        let side = Sizing::fixed(slot.box_side());
        Widget::leaf().size((side, side))
    }
    /// Corner radius forced onto the box chrome so the radio pip and the switch track read as
    /// pills whatever the theme sets; `None` keeps the theme's.
    fn pill(slot: &ToggleTheme) -> Option<f32>;
    fn paint(ui: &mut Ui, toggle: ToggleBox<'_>);
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ToggleBox<'a> {
    /// The box's id derives from it.
    pub(crate) id: WidgetId,
    pub(crate) slot: &'a ToggleTheme,
    /// The box's resolved chrome, as the switch insets its knob by the animating border width.
    pub(crate) chrome: &'a Chrome,
    pub(crate) checked: bool,
}

/// What an activation did to a toggle's bound value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settled {
    pub(crate) checked: bool,
    pub(crate) changed: bool,
}

impl Settled {
    pub(crate) const fn flip(value: &mut bool, activated: bool) -> Self {
        if activated {
            *value = !*value;
        }
        Self {
            checked: *value,
            changed: activated,
        }
    }
}

impl ToggleRow<'_> {
    #[track_caller]
    pub(crate) fn new() -> Self {
        Self {
            widget: Widget::hstack().sense(Sense::CLICK).focusable(true),
            label: TextInput::default(),
            style: None,
        }
    }

    /// Records the row for `face`, with `glyph` between the box and the label (a radio option
    /// shows one). A click or Space activates it, and a move commits at once
    /// (`committed == changed`).
    pub(crate) fn show<F: ToggleFace>(
        self,
        ui: &mut Ui,
        face: F,
        glyph: impl Glyph,
    ) -> ValueResponse {
        let Self {
            mut widget,
            label,
            style,
        } = self;
        let response = widget.activation_response(ui, Activation::Toggle);
        let id = response.id;
        let Settled { checked, changed } = face.settle(response.clicked());

        // An `Rc` bump, so the slot outlives the `&mut Ui`.
        let theme = Rc::clone(ui.theme());
        let slot = style.unwrap_or_else(|| F::slot(&theme));
        let plan = slot.plan(&response, CheckState::from(checked), theme.text);
        let mut look = widget.wear(ui, plan);
        if let Some(radius) = F::pill(slot) {
            look.chrome.corners = Corners::all(radius);
        }
        widget
            .configure()
            .default_gap(slot.gap)
            .default_child_align(VAlign::Center);

        widget.record(ui, None, |ui| {
            F::boxed(slot)
                .id(id.with("box"))
                .record(ui, Some(&look.chrome), |ui| {
                    F::paint(
                        ui,
                        ToggleBox {
                            id,
                            slot,
                            chrome: &look.chrome,
                            checked,
                        },
                    );
                });
            glyph.record(ui, id.with("icon"), &look.text);
            if !label.is_empty() {
                Text::new(label)
                    .id(id.with("label"))
                    .style(&look.text)
                    .text_align(VAlign::Center)
                    .show(ui);
            }
        });
        ValueResponse::pick(response, changed)
    }
}

#[cfg(test)]
mod tests;
