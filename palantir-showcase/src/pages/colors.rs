//! The color family in one composition: the whole panel, the parts alone, and the chip that opens
//! its own panel.
//!
//! The field and both bars are exact per texel, so the Okhsv square keeps one brightness across
//! the hue circle where HSV does not; switch the model under the panel to compare.

use palantir::{
    Button, ColorButton, ColorCoords, ColorField, ColorModel, ColorPicker, ColorScheme, ColorStrip,
    ColorSwatch, Configure, Panel, RgbaF32, Sizing, SwatchRow, VAlign,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::appearance::AppearanceAction;
use crate::page_states::PageStates;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::{Kit, Swatches};
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

#[derive(Debug)]
struct State {
    picked: RgbaF32,
    port: RgbaF32,
    accent: RgbaF32,
    parts: ColorCoords,
    recent: Vec<RgbaF32>,
}

impl Default for State {
    /// The pickers open on the tour's specimen colors, as the dark scheme solves them.
    fn default() -> Self {
        let swatch = Swatches::solve(ColorScheme::Dark);
        Self {
            picked: swatch.teal,
            port: swatch.orange,
            accent: swatch.violet,
            parts: ColorCoords::from_color(swatch.lime, ColorModel::Okhsv, 0.0),
            recent: swatch.all().to_vec(),
        }
    }
}

const RECENT: usize = 12;

/// Put `color` first in the row the second panel shows.
pub(crate) fn keep(pages: &mut PageStates, color: RgbaF32) {
    let recent = &mut pages.state::<State>().recent;
    recent.truncate(RECENT - 1);
    recent.insert(0, color);
}

/// What the page keeps, ahead of its records.
pub(crate) fn prepare(app: &mut AppState) {
    app.pages.open::<State>();
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    let state = app.pages.get::<State>();
    Section::new("Picker")
        .apis(&[api!(ColorPicker::alpha), api!(ColorPicker::swatches)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The whole panel: field, hue and alpha bars, preview, channel values, the \
                     model switch, and a swatch row the picker keeps itself. The second panel \
                     shows an app-owned swatch row instead, filled by each commit of the first.",
            );
            panels(ui, |ui| {
                panel(ui, k, |ui| {
                    ColorPicker::new(state.picked)
                        .alpha(true)
                        .swatches(SwatchRow::History)
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut State| &mut s.picked, v))
                        .on_commit(ui, Action::KeepColor);
                });
                panel(ui, k, |ui| {
                    ColorPicker::new(state.accent)
                        .swatches(SwatchRow::Fixed(&state.recent))
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut State| &mut s.accent, v));
                });
            });
            // The first panel's color as the tour's accent seed, solved per scheme.
            scaffold::row(ui, |ui| {
                let picked = state.picked;
                Button::new()
                    .label("Use as accent")
                    .show(ui)
                    .on_click(ui, move |_| {
                        Action::Appearance(AppearanceAction::SetSeed(Some(picked)))
                    });
                Button::new()
                    .label("Stock accent")
                    .disabled(app.appearance.seed().is_none())
                    .show(ui)
                    .on_click(ui, |_| Action::Appearance(AppearanceAction::SetSeed(None)));
            });
        });

    Section::new("Parts").apis(&[
                api!(ColorField::new),
                api!(ColorStrip::hue),
                api!(ColorField::texel_size),
            ]).show(ui, k, |ui| {
                scaffold::note(ui, k,
                    "The same widgets on their own, for a layout of your own. The field and the \
                     bar share one set of color coordinates, so the bar's hue is the field's. The lower \
                     field has a texel size of 16, for the difference it makes.",
                );
                panels(ui, |ui| {
                    panel(ui, k, |ui| {
                        ColorField::new(state.parts)
                            .show(ui)
                            .on_change(ui, |v| Action::set(|s: &mut State| &mut s.parts, v));
                    });
                    panel(ui, k, |ui| {
                        Panel::vstack()
                            .gap(M.space.sm)
                            .size((Sizing::fixed(180.0), Sizing::HUG))
                            .show(ui, |ui| {
                                ColorStrip::hue(state.parts)
                                    .size((Sizing::FILL, Sizing::fixed(14.0)))
                                    .show(ui)
                                    .on_change(ui, |v| Action::set(|s: &mut State| &mut s.parts, v));
                                ColorSwatch::new(state.parts.to_color())
                                    .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                                    .show(ui);
                                ColorField::new(state.parts)
                                    .texel_size(16)
                                    .size((Sizing::FILL, Sizing::fixed(80.0)))
                                    .show(ui)
                                    .on_change(ui, |v| Action::set(|s: &mut State| &mut s.parts, v));
                            });
                    });
                });
            });

    Section::new("Chip")
        .apis(&[api!(ColorButton::new)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A chip that opens the panel in a popup, beside a swatch that echoes what it \
                 holds. Click outside or press Escape to close it.",
            );
            scaffold::row(ui, |ui| {
                ColorButton::new(
                    ColorPicker::new(state.port)
                        .alpha(true)
                        .swatches(SwatchRow::History),
                )
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.port, v));
                ColorSwatch::new(state.port).show(ui);
            });
        });
}

#[track_caller]
fn panels(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .auto_id()
        .gap(scaffold::TILE_GAP)
        .child_align(VAlign::Top)
        .show(ui, body);
}

/// The surface a picker sits on: the tour's raised card, padded as the chip's popup pads the
/// panel. Refused: the popup's own chrome, whose float material would blur the page under a panel
/// that does not float.
#[track_caller]
fn panel(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    let padding = ui.theme().color_picker.popup.padding;
    Panel::vstack()
        .auto_id()
        .padding(padding)
        .chrome(scaffold::raised_chrome(k))
        .show(ui, body);
}
