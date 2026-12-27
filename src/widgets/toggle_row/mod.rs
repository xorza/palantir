//! The shared `HStack [box, label]` behind the toggle widgets.

use crate::primitives::geometry::corners::Corners;
use crate::primitives::identity::icon_handle::IconHandle;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::text_input::TextInput;
use crate::theme::check_state::CheckState;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::toggle::ToggleTheme;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::activation::Activation;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::glyph::Glyph;
use crate::widgets::text::Text;

/// What [`Checkbox`](crate::Checkbox), the options of a [`RadioGroup`](crate::RadioGroup) and
/// [`Switch`](crate::Switch) share: one click target over a box and a label, and its label. Each
/// widget owns one and finishes through [`Self::show`] with its [`ToggleFace`].
#[derive(Debug)]
pub(crate) struct ToggleRow<'a> {
    pub(crate) widget: Widget,
    /// Empty records no text child.
    pub(crate) label: TextInput<'a>,
}

/// What sets one toggle apart from its siblings: its box and what paints inside the box.
pub(crate) trait ToggleFace {
    type Theme;
    /// The part of `theme` every toggle has.
    fn shared(theme: &Self::Theme) -> &ToggleTheme;
    /// The box child; [`ToggleRow::show`] stamps its id and chrome onto it. A square of the
    /// [box's side](ToggleTheme::box_side) unless the toggle draws another shape.
    fn boxed(theme: &Self::Theme) -> Widget {
        let side = Sizing::fixed(Self::shared(theme).box_side());
        Widget::leaf().size((side, side))
    }
    /// Corner radius forced onto the box chrome so the radio pip and the switch track read as
    /// pills whatever the theme sets; `None` keeps the theme's.
    fn pill(theme: &Self::Theme) -> Option<f32>;
    fn paint(ui: &mut Recorder, toggle: ToggleBox<'_, Self::Theme>);
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ToggleBox<'a, T> {
    /// The box's id derives from it.
    pub(crate) id: WidgetId,
    pub(crate) theme: &'a T,
    /// The box's resolved chrome, as the switch insets its knob by the animating border width.
    pub(crate) chrome: &'a Chrome,
    pub(crate) checked: bool,
    pub(crate) disabled: bool,
}

/// Flips the bool it holds: each activation is a whole edit.
#[derive(Debug)]
struct Flips(bool);

impl Behavior for Flips {
    type State = ();
    type Event = Edit<bool>;

    fn update(
        &mut self,
        (): &mut (),
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<bool>>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input {
            self.0 = !self.0;
            Edit::step(self.0, edits);
        }
    }
}

impl ToggleRow<'_> {
    #[track_caller]
    pub(crate) fn new() -> Self {
        Self {
            widget: Widget::hstack().sense(Sense::CLICK).focusable(true),
            label: TextInput::default(),
        }
    }

    /// Records the row of the toggle `F` in the look of `theme`, with `glyph` between the box and the
    /// label (a radio option shows one). A click or Space activates it.
    #[track_caller]
    pub(crate) fn show<F: ToggleFace>(
        self,
        ui: &mut Recorder,
        theme: &F::Theme,
        checked: bool,
        glyph: impl Glyph,
    ) -> Response {
        let Self { mut widget, label } = self;
        let response = widget.activation_response(ui, Activation::Toggle);
        let id = response.id;

        let ambient = ui.theme().text;
        let slot = F::shared(theme);
        let plan = slot.plan(&response, CheckState::from(checked), ambient);
        let mut look = widget.wear(ui, plan);
        if let Some(radius) = F::pill(theme) {
            look.chrome.corners = Corners::all(radius);
        }
        // The box wears it inside the row's body, a closure, where a panic loses the caller's line.
        look.chrome.validate();
        widget
            .configure()
            .default_gap(slot.gap)
            .default_child_align(VAlign::Center);

        widget.record(ui, None, |ui| {
            F::boxed(theme)
                .id(id.with("box"))
                .record(ui, Some(&look.chrome), |ui| {
                    F::paint(
                        ui,
                        ToggleBox {
                            id,
                            theme,
                            chrome: &look.chrome,
                            checked,
                            disabled: response.disabled,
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
        response
    }

    /// [`Self::show`] for a toggle of a bool that is `on`, which an activation flips.
    #[track_caller]
    pub(crate) fn show_flip<F: ToggleFace>(
        self,
        ui: &mut Recorder,
        theme: &F::Theme,
        on: bool,
    ) -> Response<Edit<bool>> {
        let response = self.show::<F>(ui, theme, on, None::<IconHandle>);
        ui.behave(response.id, response.id, Flips(on));
        response.making()
    }
}

#[cfg(test)]
mod tests;
