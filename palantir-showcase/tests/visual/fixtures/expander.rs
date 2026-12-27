//! Disclosure fixtures: the header's arrow at both ends of its turn, and
//! the body one of them reveals.

use palantir::glam::UVec2;
use palantir::internals::Ui;
use palantir::{Configure, Expander, Panel, SizeSpec, Text, TextWrap};

use crate::golden_name::GoldenName;

pub(crate) const SURFACE: UVec2 = UVec2::new(280, 124);

/// Two sections, one open, one closed, capturing the arrow at both ends of its turn and the body's indent against the header.
///
/// No settle loop past the second frame: the reveal snaps on first open; a theme with an `AnimationSpec` would need one.
pub(crate) fn scene(ui: &mut Ui) {
    Panel::vstack()
        .id_salt("well")
        .size(SizeSpec::FILL_W)
        .padding(10.0)
        .gap(6.0)
        .show(ui, |ui| {
            Expander::new("Revealed")
                .id_salt("open")
                .start_open(true)
                .show(ui, |ui| {
                    Text::new("the body an open header shows")
                        .id_salt("body")
                        .text_wrap(TextWrap::WrapWithOverflow)
                        .size(SizeSpec::FILL_W)
                        .show(ui);
                });
            Expander::new("Hidden").id_salt("closed").show(ui, |ui| {
                Text::new("never recorded").id_salt("body").show(ui);
            });
        });
}

#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn expander_open_and_closed_matches_golden() {
    GoldenName::ExpanderOpenAndClosed.assert_settled_scene(SURFACE, 2, scene);
}
