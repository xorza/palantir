//! The shared `HStack [box, label]` behind the toggle widgets.

use crate::primitives::geometry::corners::Corners;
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
use crate::theme::text_style::TextStyle;
use crate::theme::toggle::ToggleTheme;
use crate::ui::behavior::{Behavior, BehaviorCtx, WidgetInput};
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::widget_core::activation::Activation;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Widget;
use crate::widgets::glyph;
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

/// What sets one toggle apart from its siblings beside what paints inside its box.
#[derive(Debug)]
pub(crate) struct ToggleFace<'a> {
    /// The part of the toggle's theme every toggle has.
    pub(crate) theme: &'a ToggleTheme,
    /// The box child; [`ToggleRow::show`] stamps its id and chrome onto it.
    pub(crate) boxed: Widget,
    /// Corner radius forced onto the box chrome so the radio pip and the switch track read as
    /// pills whatever the theme sets; `None` keeps the theme's.
    pub(crate) pill: Option<f32>,
}

impl<'a> ToggleFace<'a> {
    /// A square box of the [side](ToggleTheme::box_side) `theme` gives, its corners the theme's.
    pub(crate) fn square(theme: &'a ToggleTheme) -> Self {
        let side = Sizing::fixed(theme.box_side());
        Self {
            theme,
            boxed: Widget::leaf().size((side, side)),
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
        ctx: &mut BehaviorCtx<'_, Edit<bool>>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input {
            self.0 = !self.0;
            Edit::step(self.0, ctx.events);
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

    /// Records the row of the toggle `face` sets apart, `paint` drawing inside its box, with
    /// `glyph` between the box and the label (a radio option shows one). A click or Space activates
    /// it.
    #[track_caller]
    pub(crate) fn show(
        self,
        ui: &mut Recorder,
        face: ToggleFace<'_>,
        checked: bool,
        glyph: Option<impl FnOnce(&mut Recorder, &TextStyle)>,
        paint: impl FnOnce(&mut Recorder, ToggleBox<'_>),
    ) -> Response {
        let ToggleFace { theme, boxed, pill } = face;
        let Self { mut widget, label } = self;
        let response = widget.activation_response(ui, Activation::Toggle);
        let id = response.id;

        let ambient = ui.theme().text;
        let plan = theme.plan(&response, CheckState::from(checked), ambient);
        let mut look = widget.wear(ui, plan);
        if let Some(radius) = pill {
            look.chrome.corners = Corners::all(radius);
        }
        // The box wears it inside the row's body, a closure, where a panic loses the caller's line.
        look.chrome.validate();
        widget
            .configure()
            .default_gap(theme.gap)
            .default_child_align(VAlign::Center);

        widget.record(ui, None, |ui| {
            boxed
                .id(id.with("box"))
                .record(ui, Some(&look.chrome), |ui| {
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
        ui.behave(response.id, response.id, Flips(on));
        response.making()
    }
}

#[cfg(test)]
mod tests;
