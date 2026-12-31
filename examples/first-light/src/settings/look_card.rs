//! [`LookCard`]: how the app looks, which holds as it is picked and waits for no Save.

use palantir::{
    Align, Axis, Block, Border, Button, Chrome, ColorScheme, Configure, Justify, Palette, Panel,
    Preference, RadioGroup, RadioLook, Sense, SizeSpec, Sizing, Text, Tooltip, VAlign, WidgetId,
    WindowSettings, fmt,
};

use crate::action::{Action, Ui};
use crate::look::Look;
use crate::look::M;
use crate::look::appearance::{Appearance, SEEDS};
use crate::look::look_action::{LookAction, Rescale};
use crate::settings::{card, labeled};

/// The edge of an accent swatch.
const SWATCH: f32 = 20.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LookCard<'a> {
    pub(crate) appearance: &'a Appearance,
    pub(crate) window: &'a WindowSettings,
}

impl LookCard<'_> {
    pub(super) fn show(self, ui: &mut Ui, look: &Look) {
        card(ui, look, "Look", |ui| {
            labeled(ui, look, "Theme", |ui| {
                RadioGroup::new(&self.window.preferences.scheme)
                    .look(RadioLook::Segment(None))
                    .axis(Axis::X)
                    .size(SizeSpec::FILL_W)
                    .show(ui, |ui, options| {
                        for (scheme, label) in [
                            (Preference::System, "System"),
                            (Preference::Fixed(ColorScheme::Light), "Light"),
                            (Preference::Fixed(ColorScheme::Dark), "Dark"),
                        ] {
                            options.option(scheme).label(label).show(ui);
                        }
                    })
                    .on_change(ui, |scheme| Action::Look(LookAction::SetScheme(scheme)));
            });
            labeled(ui, look, "Accent", |ui| self.accents(ui, look));
            labeled(ui, look, "Size", |ui| self.scale(ui, look));
        });
    }

    /// The stock accent, then each seed of [`SEEDS`], as the shown scheme solves it; the one in use
    /// is ringed in the ink.
    fn accents(self, ui: &mut Ui, look: &Look) {
        let scheme = ui.color_scheme();
        let cur = self.appearance.seed();
        Panel::hstack()
            .id_salt("accents")
            .size(SizeSpec::FILL_W)
            .justify(Justify::SpaceBetween)
            .show(ui, |ui| {
                let stock = (None, Palette::stock(scheme).accent);
                let seeds = SEEDS
                    .iter()
                    .zip(self.appearance.seed_accents(scheme))
                    .map(|(&seed, &accent)| (Some(seed), accent));
                for (idx, (seed, accent)) in [stock].into_iter().chain(seeds).enumerate() {
                    let ring = if seed == cur {
                        Border::new(look.ink, M.stroke.line)
                    } else {
                        Border::NONE
                    };
                    Block::new()
                        .id(accent_id(idx))
                        .size(SWATCH)
                        .sense(Sense::CLICK)
                        .focusable(true)
                        .chrome(Chrome::rounded(accent, SWATCH / 2.0).with_border(ring))
                        .show(ui)
                        .on_click(ui, move |_| Action::Look(LookAction::SetSeed(seed)));
                }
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
                        .on_click(ui, move |_| Action::Look(LookAction::Rescale(rescale)));
                    let hint = fmt!(ui, "{key}, and {} resets", Rescale::RESET);
                    Tooltip::on(&button, hint).show(ui);
                };
                step(ui, "−", Rescale::Down, Rescale::DOWN);
                let percent = fmt!(ui, "{}%", self.window.user_scale.percent());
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

/// The id of the accent swatch at `idx`: the stock accent, then each seed of [`SEEDS`].
pub(crate) fn accent_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("first_light::settings::accent", idx))
}
