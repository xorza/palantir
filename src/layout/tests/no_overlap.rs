//! Showcase regressions where two Grid cells (or back-to-back grids in a vstack) painted over each other, pinned by arranged-rect order and `DrawText` x positions.

use crate::host::harness::Harness;
use crate::internals::layout_rig::{GridTracks, LayoutRig, NodeRecorder, TextRun};
use crate::internals::paint_capture::PaintCall;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::text::wrap::TextWrap;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::{grid::Grid, panel::Panel, text::Text};
use glam::UVec2;

const PARAGRAPH: &str = "The quick brown fox jumps over the lazy dog. \
    Pack my box with five dozen liquor jugs. \
    How vexingly quick daft zebras jump!";

/// A titled Fill section under the id `id`, inset 9 on each side as a padded, bordered chrome
/// section is.
fn section(rec: &mut NodeRecorder<'_>, id: &str, body: impl FnOnce(&mut NodeRecorder<'_>)) {
    let section = Widget::vstack()
        .size(SizeSpec::FILL_W)
        .gap(6.0)
        .padding(9.0);
    rec.node(id, section, |rec| {
        let title = TextRun::new("title", 12.0, TextWrap::SingleLine);
        rec.text_leaf(&format!("{id}-title"), Widget::leaf(), title);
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
            rec.node("column", Widget::vstack().size(SizeSpec::FILL), |rec| {
                let mut grid = Widget::grid().line_gap(gaps.0).gap(gaps.1);
                if let Some(s) = *grid_main {
                    grid = grid.size((s, Sizing::HUG));
                }
                let tracks = GridTracks {
                    rows: &[Track::HUG],
                    cols,
                };
                rec.grid("grid", grid, tracks, |rec| {
                    let left = TextRun::new(PARAGRAPH, 14.0, TextWrap::WrapWithOverflow);
                    rec.text_leaf("left", Widget::leaf().grid_cell((0, 0)), left);
                    let right = TextRun::new("right column", 14.0, TextWrap::SingleLine);
                    rec.text_leaf("right", Widget::leaf().grid_cell((0, 1)), right);
                });
            });
        });

        // Mono at 14 px is 7 px a char: "right column" is 12 × 7 = 84.
        let lr = rig.rect("left");
        let rr = rig.rect("right");
        assert_eq!(rr.size.w, 84.0, "case: {label_id}");
        assert_eq!(
            rr.min.x,
            lr.max().x + gaps.1,
            "case: {label_id}: the right cell starts one gap past the left",
        );
        // The wrapping column takes what the right one leaves, past the label and gap; a Fill column's floor is its min-content, reserved before the Hug column grows.
        assert_eq!(lr.size.w, 800.0 - gaps.1 - 84.0, "case: {label_id}");
    }
}

#[test]
fn text_layouts_two_sections_back_to_back_no_overlap() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(1500.0, 900.0), |rec| {
        let column = Widget::vstack().gap(16.0).size(SizeSpec::FILL);
        rec.node("column", column, |rec| {
            section(rec, "two-hug-columns", |rec| {
                let tracks = GridTracks {
                    rows: &[Track::HUG],
                    cols: &[Track::HUG, Track::HUG],
                };
                rec.grid("two-hug-inner", Widget::grid().gap(16.0), tracks, |rec| {
                    let left = TextRun::new(PARAGRAPH, 14.0, TextWrap::WrapWithOverflow);
                    rec.text_leaf("hug-left", Widget::leaf().grid_cell((0, 0)), left);
                    let right = TextRun::new("right column", 14.0, TextWrap::SingleLine);
                    rec.text_leaf("hug-right", Widget::leaf().grid_cell((0, 1)), right);
                });
            });

            section(rec, "property-grid", |rec| {
                let tracks = GridTracks {
                    rows: &[Track::HUG; 3],
                    cols: &[Track::HUG, Track::FILL],
                };
                let grid = Widget::grid()
                    .size(SizeSpec::FILL_W)
                    .line_gap(6.0)
                    .gap(16.0);
                rec.grid("property-grid-inner", grid, tracks, |rec| {
                    let label = TextRun::new("Title:", 14.0, TextWrap::SingleLine);
                    rec.text_leaf("prop-label", Widget::leaf().grid_cell((0, 0)), label);
                    let value = TextRun::new(
                        "Lorem Ipsum is simply dummy text of the printing industry.",
                        14.0,
                        TextWrap::WrapWithOverflow,
                    );
                    rec.text_leaf("prop-value", Widget::leaf().grid_cell((0, 1)), value);
                });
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
                    .cols([Track::HUG, Track::FILL])
                    .rows([Track::HUG, Track::HUG, Track::HUG])
                    .line_gap(6.0)
                    .gap(16.0)
                    .show(ui, |ui| {
                        Text::new("Title:")
                            .auto_id()
                            .font_size(14.0)
                            .grid_cell((0, 0))
                            .show(ui);
                        Text::new("Lorem Ipsum is simply dummy text of the printing industry.")
                            .auto_id()
                            .font_size(14.0)
                            .text_wrap(TextWrap::WrapWithOverflow)
                            .grid_cell((0, 1))
                            .show(ui);
                        Text::new("Description:")
                            .auto_id()
                            .font_size(14.0)
                            .grid_cell((1, 0))
                            .show(ui);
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
    let [title, lorem, description] = texts[..] else {
        panic!("expected the three DrawText cmds; got {texts:?}");
    };
    // The labels sit in the Hug column at 0; the value starts past the wider label and the 16 px gap.
    assert_eq!(
        [title.min.x, description.min.x, lorem.min.x],
        [0.0, 0.0, title.size.w.max(description.size.w) + 16.0],
        "Title and Lorem texts must paint at different x",
    );
}
