//! Small whole apps, each made of the features the tour shows one at a time.

pub(crate) mod develop;
pub(crate) mod part;
pub(crate) mod patchbay;
pub(crate) mod settings;
pub(crate) mod telemetry;

use palantir::{Configure, Panel, Sizing, Text, VAlign};

use crate::action::Ui;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::samples::develop::Develop;
use crate::samples::patchbay::board::Board;
use crate::samples::settings::Settings;
use crate::samples::telemetry::Telemetry;

/// What each sample keeps.
#[derive(Debug, Default)]
pub(crate) struct Samples {
    pub(crate) settings: Settings,
    pub(crate) develop: Develop,
    pub(crate) telemetry: Telemetry,
    pub(crate) patchbay: Board,
}

/// A titled card of a sample, as wide as its column.
fn card(ui: &mut Ui, k: Kit, title: &'static str, height: Sizing, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt(title)
        .size((Sizing::FILL, height))
        .padding(M.space.lg)
        .gap(M.space.md)
        .chrome(k.t.card())
        .show(ui, |ui| {
            Text::new(title).style(&k.t.strong()).show(ui);
            body(ui);
        });
}

/// A row with its name before it, so the controls of a card line up.
fn labeled(ui: &mut Ui, k: Kit, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(label)
        .size((Sizing::FILL, Sizing::HUG))
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(label)
                .style(&k.t.dim())
                .min_size((LABEL_W, 0.0))
                .show(ui);
            body(ui);
        });
}

const LABEL_W: f32 = 96.0;
