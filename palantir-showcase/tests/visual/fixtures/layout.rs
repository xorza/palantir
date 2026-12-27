//! Layout-driver fixtures: vstack, grid, zstack.

use palantir::glam::UVec2;
use palantir::{
    Align, Block, Border, Button, Chrome, ColorScheme, Configure, Corners, Grid, GridCell, Panel,
    RgbaF32, SizeSpec, Sizing, Text, TextStyle, TextWrap, Track,
};

use crate::golden_name::GoldenName;

use crate::visual_rig::FIXTURE_PALETTE;
use std::num::NonZeroU16;

/// `Fill(1)`/`Fill(2)`/`Fill(1)` rows split the height 25/50/25.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn vstack_fill_weights_matches_golden() {
    GoldenName::VstackFillWeights.assert_scene(UVec2::new(160, 200), |ui| {
        Panel::vstack()
            .auto_id()
            .padding(8.0)
            .gap(4.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Block::new()
                    .id_salt("a")
                    .size((Sizing::FILL, Sizing::fill(1.0)))
                    .chrome(Chrome::new(RgbaF32::srgb(0.85, 0.30, 0.30)))
                    .show(ui);
                Block::new()
                    .id_salt("b")
                    .size((Sizing::FILL, Sizing::fill(2.0)))
                    .chrome(Chrome::new(RgbaF32::srgb(0.30, 0.85, 0.40)))
                    .show(ui);
                Block::new()
                    .id_salt("c")
                    .size((Sizing::FILL, Sizing::fill(1.0)))
                    .chrome(Chrome::new(RgbaF32::srgb(0.30, 0.50, 0.95)))
                    .show(ui);
            });
    });
}

/// Grid with fixed and fill tracks, a gap and a spanning header row.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn grid_mixed_tracks_matches_golden() {
    GoldenName::GridMixedTracks.assert_scene(UVec2::new(320, 200), |ui| {
        Grid::new()
            .id_salt("g")
            .cols(&[Track::fixed(80.0), Track::FILL, Track::fixed(60.0)])
            .rows(&[Track::fixed(40.0), Track::FILL])
            .line_gap(6.0)
            .gap(6.0)
            .padding(10.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Block::new()
                    .id_salt("header")
                    .grid_cell(
                        GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(3).unwrap()),
                    )
                    .chrome(Chrome::rounded(
                        RgbaF32::srgb(0.25, 0.30, 0.45),
                        Corners::all(4.0),
                    ))
                    .show(ui);
                Block::new()
                    .id_salt("side")
                    .grid_cell((1, 0))
                    .chrome(Chrome::rounded(
                        RgbaF32::srgb(0.35, 0.45, 0.30),
                        Corners::all(4.0),
                    ))
                    .show(ui);
                Block::new()
                    .id_salt("body")
                    .grid_cell((1, 1))
                    .chrome(Chrome::rounded(
                        RgbaF32::srgb(0.20, 0.20, 0.28),
                        Corners::all(4.0),
                    ))
                    .show(ui);
                Block::new()
                    .id_salt("aside")
                    .grid_cell((1, 2))
                    .chrome(Chrome::rounded(
                        RgbaF32::srgb(0.50, 0.30, 0.45),
                        Corners::all(4.0),
                    ))
                    .show(ui);
            });
    });
}

/// ZStack paint order and `Align::CENTER` arrangement.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn zstack_centered_button_matches_golden() {
    GoldenName::ZstackCenteredButton.assert_scene(UVec2::new(240, 160), |ui| {
        Panel::zstack()
            .auto_id()
            .padding(12.0)
            .size(SizeSpec::FILL)
            .chrome(
                Chrome::rounded(RgbaF32::srgb(0.16, 0.20, 0.28), Corners::all(10.0))
                    .with_border(Border::new(RgbaF32::srgb(0.30, 0.36, 0.46), 1.0)),
            )
            .show(ui, |ui| {
                Button::new()
                    .id_salt("btn")
                    .align(Align::CENTER)
                    .label("centered")
                    .show(ui);
            });
    });
}

/// Two `Hug` columns: the default-wrap label keeps its natural width while the paragraph wraps.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn grid_two_hug_cols_label_not_clipped_matches_golden() {
    GoldenName::GridTwoHugColsLabelNotClipped.assert_scene(UVec2::new(440, 120), |ui| {
        Panel::vstack()
            .auto_id()
            .padding(12.0)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                Grid::new()
                    .id_salt("two-hug")
                    .cols(&[Track::HUG, Track::HUG])
                    .rows(&[Track::HUG])
                    .line_gap(16.0)
                    .gap(0.0)
                    .show(ui, |ui| {
                        let style = TextStyle::stock(ColorScheme::Dark)
                            .with_font_size(14.0)
                            .with_color(FIXTURE_PALETTE.text);
                        Text::new(
                            "The quick brown fox jumps over the lazy dog. \
                                 Pack my box with five dozen liquor jugs.",
                        )
                        .id_salt("paragraph")
                        .style(&style)
                        .text_wrap(TextWrap::WrapWithOverflow)
                        .grid_cell((0, 0))
                        .show(ui);
                        Text::new("right column")
                            .id_salt("label")
                            .style(&style)
                            .grid_cell((0, 1))
                            .show(ui);
                    });
            });
    });
}
