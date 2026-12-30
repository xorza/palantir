//! Non-wrapping labels in hug columns, which must never shrink below their
//! full width.

use crate::layout::tests::support::PARAGRAPH;
use glam::UVec2;
use palantir_core::suite_internals::{LayoutRig, TextRun};
use palantir_core::widget::LenReq;
use palantir_core::widget::Widget;
use palantir_core::{
    Axis, Configure, FontFamily, Layers, Size, SizeSpec, Sizing, TextWrap, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Grid, GridCell, GridLayout, Stack, Text, Track};

const HUG_COLS: [Track; 2] = [Track::HUG; 2];

/// "right column" at 14 px, 12 × 7 = 84 wide, never wrapping.
const LABEL: TextRun<'static> = TextRun::new("right column", 14.0, TextWrap::SingleLine);

/// Repro for the showcase "text layouts" section: a Hug+Hug grid with a wrapping paragraph in col 0 and a non-wrapping label in col 1, under FILL panels. As the surface narrows, the grid must clamp at its intrinsic floor, never shrinking col 1 below the label's natural width.
#[test]
fn two_hug_cols_nonwrapping_label_floors_at_full_width() {
    const FILL: (Sizing, Sizing) = (Sizing::FILL, Sizing::FILL);
    let widths_at = |surface_w: f32| {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(surface_w, 400.0), |rec| {
            rec.node(
                "outer",
                Widget::new().padding(12.0).size(FILL),
                Stack::col(),
                |rec| {
                    rec.node(
                        "panel",
                        Widget::new().padding(16.0).size(FILL),
                        Layers::new(),
                        |rec| {
                            rec.node("body", Widget::new().size(FILL), Stack::col(), |rec| {
                                let section = Widget::new().size(SizeSpec::FILL_W);
                                rec.node("section", section, Stack::col().gap(6.0), |rec| {
                            let title = TextRun::new(
                                "two Hug columns: paragraph wraps to fit, label stays natural",
                                12.0,
                                TextWrap::SingleLine,
                            );
                            rec.text_leaf("section-title", Widget::new(), title);
                            let grid = GridLayout::new().tracks(&[Track::HUG], &HUG_COLS);
                            rec.node("grid", Widget::new(), grid, |rec| {
                                let paragraph =
                                    TextRun::new(PARAGRAPH, 14.0, TextWrap::WrapWithOverflow);
                                rec.with_child_data(GridCell::at(0, 0), |rec| rec.text_leaf(
                                    "paragraph",
                                    Widget::new(),
                                    paragraph,
                                ));
                                rec.with_child_data(GridCell::at(0, 1), |rec| rec.text_leaf("label", Widget::new(), LABEL));
                            });
                        });
                            });
                        },
                    );
                },
            );
        });
        [rig.rect("section").size.w, rig.rect("grid").size.w]
    };

    // Once the section panel stops shrinking (floored by its title text), the Hug grid inside must fill the section's committed cross extent, not the smaller surface-derived `available`.
    // At 500 the section fills 500 − 2·12 − 2·16 = 444, and the grid hugs its max-content, the 43-char paragraph and the label, 301 + 84 = 385. Below that the section floors at its single-line title, 60 chars of 6 px, 360, and the grid fills it.
    for (surface_w, section_w, grid_w) in [
        (500.0, 444.0, 385.0),
        (400.0, 360.0, 360.0),
        (300.0, 360.0, 360.0),
        (200.0, 360.0, 360.0),
        (150.0, 360.0, 360.0),
    ] {
        assert_eq!(
            widths_at(surface_w),
            [section_w, grid_w],
            "surface_w={surface_w}"
        );
    }
}

/// Pin: a non-wrapping text reports MinContent on X equal to its full width; wrapping text reports the longest word. A Hug+Hug grid must floor the label column there, or slack distribution shrinks it and the paint overflows its cell.
#[test]
fn nonwrapping_text_min_content_equals_full_width() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 200.0), |rec| {
        rec.text_leaf("label", Widget::new(), LABEL);
    });
    let max_w = rig.intrinsic("label", Axis::X, LenReq::MaxContent);
    let min_w = rig.intrinsic("label", Axis::X, LenReq::MinContent);
    assert_eq!(
        [min_w, max_w],
        [84.0; 2],
        "non-wrapping MinContent must equal MaxContent (full width)"
    );
}

/// Pin: in a Hug+Hug grid too narrow for both max-content widths, the wrapping paragraph absorbs the squeeze and the label cell keeps its full 84 px; a MinContent of 0 would clip "right column" to "right col".
#[test]
fn two_hug_cols_label_cell_never_shrinks_below_label_full_width() {
    const LONG: &str =
        "the quick brown fox jumps over the lazy dog. pack my box with five dozen liquor jugs";
    // Between the grid's floor and the paragraph's max-content, slack distribution applies; the label cell still gets its full natural width.
    for (paragraph, surface_widths) in [
        (PARAGRAPH, [400.0, 300.0, 250.0, 200.0]),
        (LONG, [600.0, 500.0, 400.0, 300.0]),
    ] {
        for surface_w in surface_widths {
            let mut rig = LayoutRig::new();
            rig.run(Size::new(surface_w, 400.0), |rec| {
                let grid = Widget::new().size(SizeSpec::FILL_W);
                rec.node(
                    "grid",
                    grid,
                    GridLayout::new().tracks(&[Track::HUG], &HUG_COLS),
                    |rec| {
                        let run = TextRun::new(paragraph, 14.0, TextWrap::WrapWithOverflow);
                        rec.with_child_data(GridCell::at(0, 0), |rec| {
                            rec.text_leaf("paragraph", Widget::new(), run);
                        });
                        rec.with_child_data(GridCell::at(0, 1), |rec| {
                            rec.text_leaf("label", Widget::new(), LABEL);
                        });
                    },
                );
            });
            assert_eq!(
                rig.rect("label").size.w,
                84.0,
                "label cell shrank below the label's natural width — \
                 non-wrapping text would visually overflow its column. \
                 surface_w={surface_w}",
            );
        }
    }
}

/// A hug column takes the width its run reports, so the run keeps its line there: twenty cells of
/// 8.4 px, whose sum over words lands past 168 (`a_run_fits_the_width_it_reports`).
#[test]
fn a_wrapping_run_keeps_its_line_in_a_hug_column() {
    for wrap in [TextWrap::Wrap, TextWrap::WrapWithOverflow] {
        let mut h = Harness::new(UVec2::new(400, 200));
        let id = WidgetId::from_hash("run");
        h.frame(|ui| {
            Grid::new()
                .auto_id()
                .rows(&[Track::HUG])
                .cols(&[Track::HUG])
                .show(ui, |ui, grid| {
                    grid.cell(ui, (0, 0), |ui| {
                        Text::new("abcde abcdefghijklmn")
                            .id(id)
                            .font_size(14.0)
                            .line_height_factor(1.2)
                            .family(FontFamily::MONO)
                            .text_wrap(wrap)
                            .show(ui)
                    });
                });
        });
        let rect = h.layout_rect(id).expect("laid out");
        assert_eq!(rect.size.w, 169.0, "{wrap:?}");
        assert_eq!(rect.size.h, 17.0, "one line of 16.8 px, {wrap:?}");
    }
}
