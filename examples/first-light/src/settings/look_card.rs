//! [`LookCard`]: how the app looks, which holds as it is picked and waits for no Save.

use palantir::{Align, Button, Configure, Panel, Sizing, Text, Tooltip, UserScale, VAlign, fmt};

use crate::action::{Action, Ui};
use crate::look::Look;
use crate::look::M;
use crate::look::rescale::Rescale;
use crate::settings::{card, labeled};

#[derive(Clone, Copy, Debug)]
pub(crate) struct LookCard {
    pub(crate) scale: UserScale,
}

impl LookCard {
    pub(super) fn show(self, ui: &mut Ui, look: &Look) {
        card(ui, look, "Look", |ui| {
            labeled(ui, look, "Size", |ui| self.scale(ui, look));
        });
    }

    /// The UI-scale stepper: `−  100%  +`. The readout only reads: a scrubbable value would
    /// re-lay-out under the pointer mid-drag.
    fn scale(self, ui: &mut Ui, look: &Look) {
        Panel::hstack()
            .id_salt("scale")
            .gap(M.space.sm)
            .child_align(VAlign::Center)
            .show(ui, |ui| {
                let step = |ui: &mut Ui, label: &'static str, rescale: Rescale, key| {
                    let button = Button::new()
                        .id_salt(label)
                        .label(label)
                        .min_size((STEP_W, 0.0))
                        .show(ui)
                        .on_click(ui, move |_| Action::Rescale(rescale));
                    let hint = fmt!(ui, "{key}, and {} resets", Rescale::RESET);
                    Tooltip::on(&button, hint).show(ui);
                };
                step(ui, "−", Rescale::Down, Rescale::DOWN);
                let percent = fmt!(ui, "{}%", self.scale.percent());
                // Fixed width, mono: the readout's width changes between 90% and 100%.
                Text::new(percent)
                    .style(&look.text.mono)
                    .size((44.0, Sizing::HUG))
                    .text_align(Align::CENTER)
                    .show(ui);
                step(ui, "+", Rescale::Up, Rescale::UP);
            });
    }
}

/// A step's width, as wide for either sign.
const STEP_W: f32 = 36.0;
