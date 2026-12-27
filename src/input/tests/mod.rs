mod capture;
mod click;
mod drag;
mod edges;
mod ime;
mod input_delta;
mod key_states;
mod keyboard;
mod response_state;
mod scale;
mod scroll;
mod scroll_routing;
mod tab;
mod trickle;
mod wake;

use std::time::Duration;

use glam::UVec2;

use crate::input::Input;
use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::input::listens::test_internals::NoOne;
use crate::input::listens::{Arrival, PressRules};
use crate::input::test_internals::{Heard, listen};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::ui::Ui;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::{button::Button, panel::Panel};

/// `widget` as an overlay's claim on its layer, as `OverlayScope::claim` stamps a root: a
/// scope taking every key, which cuts the planes below off.
fn claiming<W: Configure>(mut widget: W) -> W {
    let claim = widget.configure().input_scope(KeyFilter::ALL);
    claim.node.flags.set_blocks_below(true);
    widget
}

impl Input {
    /// Take `event` with no row recorded.
    fn feed(&mut self, event: InputEvent<'_>) -> InputDelta {
        self.on_input(
            event,
            Arrival {
                listeners: &NoOne,
                rules: PressRules {
                    double_click: DOUBLE_CLICK_INTERVAL,
                    focus_policy: FocusPolicy::default(),
                },
                now: Duration::ZERO,
            },
        )
    }
}

const BUTTON_SURFACE: UVec2 = UVec2::new(200, 80);

fn fixed_button<'a>(id: WidgetId) -> Button<'a> {
    Button::new()
        .id(id)
        .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
}

fn build_button(id: WidgetId) -> impl Fn(&mut Ui<Heard>) + Copy {
    move |ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let button = fixed_button(id).label("hi").show(ui);
            listen(button, ui);
        });
    }
}

/// Give each layer a row by `row`.
fn in_each_layer(ui: &mut Ui<Layer>, row: fn(&mut Ui<Layer>, Layer)) {
    row(ui, Layer::Main);
    for layer in [Layer::Popup, Layer::Modal, Layer::Tooltip] {
        ui.layer(layer).show(|ui| row(ui, layer));
    }
}

/// A focus holder no widget records, standing in for a prior grant such as a text editor clicked
/// last frame.
fn forged_focus() -> WidgetId {
    WidgetId::from_hash("forged-focus")
}
