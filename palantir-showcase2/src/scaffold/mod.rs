//! The showcase's look outside palantir's widgets: tokens read from the live palette, the type
//! ramp, chips and the page scaffolding.
//!
//! Every scaffold color is a role of the palette the shown scheme wears, so the tour shows the
//! stock look in either scheme. Pages never paint their own root or header; they emit `Section`s.

pub(crate) mod chip;
pub(crate) mod knob;
pub(crate) mod section;

use palantir::{Configure, Panel, SizeSpec, Text, TextWrap, Ui, VAlign};

use crate::look::kit::Kit;
use crate::look::tokens::{M, MEASURE};

pub(crate) const PAGE_GAP: f32 = 2.0 * M.space.lg;
const TITLE_GAP: f32 = M.space.md;
pub(crate) const ROW_GAP: f32 = M.space.sm;

/// Wrapping prose for demos whose rules can't be read off them, capped at a readable measure.
#[track_caller]
pub(crate) fn note(ui: &mut Ui, k: Kit, text: &'static str) {
    Text::new(text)
        .auto_id()
        .style(&k.t.caption())
        .size(SizeSpec::FILL_W)
        .max_size((MEASURE, f32::INFINITY))
        .text_wrap(TextWrap::WrapWithOverflow)
        .show(ui);
}

#[track_caller]
pub(crate) fn row(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .auto_id()
        .size(SizeSpec::FILL_W)
        .gap(ROW_GAP)
        .child_align(VAlign::Center)
        .show(ui, body);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Col {
    Left,
    Right,
}

/// The two columns of a side-by-side page; one body runs for both, told which it fills.
#[track_caller]
pub(crate) fn cols(ui: &mut Ui, mut body: impl FnMut(&mut Ui, Col)) {
    Panel::hstack()
        .auto_id()
        .size(SizeSpec::FILL_W)
        .gap(2.0 * M.space.lg)
        .show(ui, |ui| {
            for col in [Col::Left, Col::Right] {
                Panel::vstack()
                    .id_salt(col as u8)
                    .gap(PAGE_GAP)
                    .size(SizeSpec::FILL_W)
                    .show(ui, |ui| body(ui, col));
            }
        });
}

#[track_caller]
pub(crate) fn well(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .auto_id()
        .size(SizeSpec::FILL_W)
        .padding(M.space.lg)
        .gap(M.space.md)
        .chrome(k.t.card())
        .show(ui, body);
}

#[cfg(test)]
mod tests;
