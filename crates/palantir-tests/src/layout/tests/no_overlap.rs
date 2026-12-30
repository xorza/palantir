//! Showcase regressions where two Grid cells (or back-to-back grids in a vstack) painted over each other, pinned by arranged-rect order and `DrawText` x positions.

use glam::UVec2;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::Widget;
use palantir_core::{Configure, Size, SizeSpec, Sizing, TextWrap, WidgetId};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;
use palantir_widgets::{Grid, GridCell, GridLayout, Panel, Stack, Text, Track};

const PARAGRAPH: &str = "The quick brown fox jumps over the lazy dog. \
    Pack my box with five dozen liquor jugs. \
    How vexingly quick daft zebras jump!";

/// A titled Fill section under the id `id`, inset 9 on each side as a padded, bordered chrome
/// section is.
fn section(rec: &mut NodeRecorder<'_>, id: &str, body: impl FnOnce(&mut NodeRecorder<'_>)) {
    let section = Widget::new().size(SizeSpec::FILL_W).padding(9.0);
    rec.node(id, section, Stack::col().gap(6.0), |rec| {
        let title = TextRun::new("title", 12.0, TextWrap::SingleLine);
        rec.text_leaf(&format!("{id}-title"), Widget::new(), title);
        body(rec);
    });
}

/// Two cells in a Grid with a wrapping text column must not overlap, across a default-sized Grid with two Hug cols and a FILL Grid with Hug + Fill cols (the property-grid pattern).
#[test]
fn grid_columns_with_wrapping_text_do_not_overlap() {
    type Case = (&'static str, Option<Sizing>, [Track; 2], (f32, f32));
    let cases: &[Case] = &[
        (
            "two_hug_columns",
            None,
            [Track::HUG, Track::HUG],
            (0.0, 0.0),
        ),
        (
            "hug_label_fill_value",
            Some(Sizing::FILL),
            [Track::HUG, Track::FILL],
            (6.0, 16.0),
        ),
    ];
    for (label_id, grid_main, cols, gaps) in cases {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(800.0, 600.0), |rec| {
            rec.node(
                "column",
                Widget::new().size(SizeSpec::FILL),
                Stack::col(),
                |rec| {
                    let mut grid = Widget::new();
                    if let Some(s) = *grid_main {
                        grid = grid.size((s, Sizing::HUG));
                    }
                    rec.node(
                        "grid",
                        grid,
                        GridLayout::new()
                            .line_gap(gaps.0)
                            .gap(gaps.1)
                            .tracks(&[Track::HUG], cols),
                        |rec| {
                            let left = TextRun::new(PARAGRAPH, 14.0, TextWrap::WrapWithOverflow);
                            rec.with_child_data(GridCell::at(0, 0), |rec| {
                                rec.text_leaf("left", Widget::new(), left);
                            });
                            let right = TextRun::new("right column", 14.0, TextWrap::SingleLine);
                            rec.with_child_data(GridCell::at(0, 1), |rec| {
                                rec.text_leaf("right", Widget::new(), right);
                            });
                        },
                    );
                },
            );
        });

        // Mono at 14 px is 7 px a char: "right column" is 12 × 7 = 84.
        let left = rig.rect("left");
        let right = rig.rect("right");
        assert_eq!(right.size.w, 84.0, "case: {label_id}");
        assert_eq!(
            right.min.x,
            left.max().x + gaps.1,
            "case: {label_id}: the right cell starts one gap past the left",
        );
        // The wrapping column takes what the right one leaves, past the label and gap; a Fill column's floor is its min-content, reserved before the Hug column grows.
        assert_eq!(left.size.w, 800.0 - gaps.1 - 84.0, "case: {label_id}");
    }
}

#[test]
fn text_layouts_two_sections_back_to_back_no_overlap() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(1500.0, 900.0), |rec| {
        let col = Widget::new().size(SizeSpec::FILL);
        rec.node("column", col, Stack::col().gap(16.0), |rec| {
            section(rec, "two-hug-columns", |rec| {
                rec.node(
                    "two-hug-inner",
                    Widget::new(),
                    GridLayout::new()
                        .gap(16.0)
                        .tracks(&[Track::HUG], &[Track::HUG, Track::HUG]),
                    |rec| {
                        let left = TextRun::new(PARAGRAPH, 14.0, TextWrap::WrapWithOverflow);
                        rec.with_child_data(GridCell::at(0, 0), |rec| {
                            rec.text_leaf("hug-left", Widget::new(), left);
                        });
                        let right = TextRun::new("right column", 14.0, TextWrap::SingleLine);
                        rec.with_child_data(GridCell::at(0, 1), |rec| {
                            rec.text_leaf("hug-right", Widget::new(), right);
                        });
                    },
                );
            });

            section(rec, "property-grid", |rec| {
                let grid = Widget::new().size(SizeSpec::FILL_W);
                rec.node(
                    "property-grid-inner",
                    grid,
                    GridLayout::new()
                        .line_gap(6.0)
                        .gap(16.0)
                        .tracks(&[Track::HUG; 3], &[Track::HUG, Track::FILL]),
                    |rec| {
                        let label = TextRun::new("Title:", 14.0, TextWrap::SingleLine);
                        rec.with_child_data(GridCell::at(0, 0), |rec| {
                            rec.text_leaf("prop-label", Widget::new(), label);
                        });
                        let value = TextRun::new(
                            "Lorem Ipsum is simply dummy text of the printing industry.",
                            14.0,
                            TextWrap::WrapWithOverflow,
                        );
                        rec.with_child_data(GridCell::at(0, 1), |rec| {
                            rec.text_leaf("prop-value", Widget::new(), value);
                        });
                    },
                );
            });
        });
    });

    let l1 = rig.rect("hug-left");
    let r1 = rig.rect("hug-right");
    let l2 = rig.rect("prop-label");
    let r2 = rig.rect("prop-value");

    // Mono 14 px is 7 px a char, in a section inset 9: 1500 − 18 = 1482 wide. Two Hug columns: the 122-char paragraph fits one line, 854 px, then the 16 px gap. Property grid: "Title:" is 42, the Fill value column takes 1482 − 42 − 16 = 1424.
    assert_eq!([l1.min.x, l1.size.w], [9.0, 854.0], "two-hug-columns: left");
    assert_eq!(
        [r1.min.x, r1.size.w],
        [879.0, 84.0],
        "two-hug-columns: right"
    );
    assert_eq!([l2.min.x, l2.size.w], [9.0, 42.0], "property-grid: label");
    assert_eq!(
        [r2.min.x, r2.size.w],
        [67.0, 1424.0],
        "property-grid: value"
    );
}

/// Render-pass repro: the property-grid pattern, inspecting emitted `DrawText` commands.
#[test]
fn property_grid_emits_distinct_drawtext_x_positions() {
    let mut h = Harness::new(UVec2::new(1500, 900));
    h.frame(|ui| {
        Panel::vstack()
            .auto_id()
            .gap(16.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Grid::new()
                    .id(WidgetId::from_hash("property-grid-inner"))
                    .size(SizeSpec::FILL_W)
                    .cols(&[Track::HUG, Track::FILL])
                    .rows(&[Track::HUG, Track::HUG, Track::HUG])
                    .line_gap(6.0)
                    .gap(16.0)
                    .show(ui, |ui, grid| {
                        grid.cell(ui, (0, 0), |ui| {
                            Text::new("Title:").auto_id().font_size(14.0).show(ui)
                        });
                        grid.cell(ui, (0, 1), |ui| {
                            Text::new("Lorem Ipsum is simply dummy text of the printing industry.")
                                .auto_id()
                                .font_size(14.0)
                                .text_wrap(TextWrap::WrapWithOverflow)
                                .show(ui)
                        });
                        grid.cell(ui, (1, 0), |ui| {
                            Text::new("Description:").auto_id().font_size(14.0).show(ui)
                        });
                    });
            });
    });

    let cmds = h.encode_paint();
    let mut texts = Vec::new();
    for command in &cmds.calls {
        if let PaintCall::Text(payload, _) = command {
            texts.push(payload.rect);
        }
    }
    let [title, lorem, desc] = texts[..] else {
        panic!("expected the three DrawText cmds; got {texts:?}");
    };
    // The labels sit in the Hug column at 0; the value starts past the wider label and the 16 px gap.
    assert_eq!(
        [title.min.x, desc.min.x, lorem.min.x],
        [0.0, 0.0, title.size.w.max(desc.size.w) + 16.0],
        "Title and Lorem texts must paint at different x",
    );
}
