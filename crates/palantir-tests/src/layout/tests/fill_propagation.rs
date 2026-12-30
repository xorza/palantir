//! Pin: child-positioner layouts (ZStack, Canvas) and Hug-axis propagation must not pass `INFINITY` when the
//! parent has a finite slot, or a nested grid falls back to max-content and breaks wrapping.

use crate::layout::tests::support::{PARAGRAPH, two_hug_cols_with_wrap};
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::Widget;
use palantir_core::{Configure, Layers, Size, SizeSpec, Sizing, TextWrap};
use palantir_widgets::{CanvasLayout, GridCell, GridLayout, Stack, Track};

/// The paragraph wrapped at a 200 px surface: of 200, its Hug column takes `40 + (200 − 136) =
/// 104`, 13 chars of 8: four 16 px lines, the widest "the lazy dog" at 96. Max-content would
/// shape one line.
const WRAPPED_AT_200: Size = Size::new(96.0, 4.0 * 16.0);

/// A Hug grid of `[Hug, Fill]` columns over `rows`: a 14 px single-line label and a wrapping
/// value per row, the value under the id `value{row}`.
fn label_value_rows(rec: &mut NodeRecorder<'_>, grid: Widget, rows: &[(&str, &str)]) {
    let row_tracks = vec![Track::HUG; rows.len()];
    let layout = GridLayout::new().tracks(&row_tracks, &[Track::HUG, Track::FILL]);
    rec.node("grid", grid, layout, |rec| {
        for (row, &(label, value)) in (0u16..).zip(rows) {
            let label = TextRun::new(label, 14.0, TextWrap::SingleLine);
            rec.with_child_data(GridCell::at(row, 0), |rec| {
                rec.text_leaf(&format!("label{row}"), Widget::new(), label);
            });
            let value = TextRun::new(value, 14.0, TextWrap::WrapWithOverflow);
            rec.with_child_data(GridCell::at(row, 1), |rec| {
                rec.text_leaf(&format!("value{row}"), Widget::new(), value);
            });
        }
    });
}

/// A constrained ZStack or Canvas, each a child-positioner layout, must pass its inner size to
/// children, not `INFINITY`, or a nested grid falls back to max-content.
#[test]
fn fill_positioners_pass_finite_avail_so_nested_grid_constrains() {
    for label in ["layers", "canvas"] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(200.0, 400.0), |rec| {
            let outer = Widget::new().size(SizeSpec::FILL);
            let grid = |rec: &mut NodeRecorder<'_>| two_hug_cols_with_wrap(rec, PARAGRAPH);
            if label == "canvas" {
                rec.node("positioner", outer, CanvasLayout, grid);
            } else {
                rec.node("positioner", outer, Layers::new(), grid);
            }
        });
        assert_eq!(
            rig.shaped_text("wrapping").extent.size,
            WRAPPED_AT_200,
            "{label}"
        );
    }
}

/// A `Hug` ZStack offers its inner extent on its Hug axes too, and still hugs its content: a `Fill`
/// child reports its content at measure, 0 here, not the extent it was offered.
#[test]
fn hug_zstack_does_not_recursively_size_to_fill_child() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(800.0, 600.0), |rec| {
        rec.node("row", Widget::new(), Stack::row(), |rec| {
            rec.node("hug-z", Widget::new(), Layers::new(), |rec| {
                rec.leaf("fill-child", Widget::new().size(SizeSpec::FILL));
                rec.leaf("fixed-child", Widget::new().size((60.0, 40.0)));
            });
        });
    });
    assert_eq!(rig.rect("hug-z").size, Size::new(60.0, 40.0));
}

/// A `Hug` grid's Fill column offers its cells what it shares of the grid's offer, as a `Fill`
/// grid's does: at 200, "Label:" leaves 158 and the paragraph takes three lines of 14, the widest
/// 133, so the grid hugs 42 + 133. At 2000 it takes one line of 43 × 7 = 301.
#[test]
fn hug_grid_fill_col_wraps_text_at_the_width_it_is_offered() {
    let sizes = |surface_w: f32| {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(surface_w, 400.0), |rec| {
            label_value_rows(rec, Widget::new(), &[("Label:", PARAGRAPH)]);
        });
        assert_eq!(
            rig.rect("value0").size,
            rig.shaped_text("value0").extent.size
        );
        (rig.rect("grid").size, rig.rect("value0").size)
    };
    assert_eq!(
        sizes(200.0),
        (Size::new(175.0, 42.0), Size::new(133.0, 42.0))
    );
    assert_eq!(
        sizes(2000.0),
        (Size::new(343.0, 14.0), Size::new(301.0, 14.0))
    );
}

/// A `Fill` grid with a `Fill` column wraps text in it: measure and arrange agree on its width.
/// "Label:" takes 6 × 7 = 42 of 200, and the 158 left hold 22 chars: "the quick brown fox",
/// "jumps over the lazy", "dog", the widest 19 × 7 = 133.
#[test]
fn fill_grid_fill_col_wraps_text_under_constrained_width() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(200.0, 400.0), |rec| {
        rec.node("column", Widget::new(), Stack::col(), |rec| {
            let grid = Widget::new().size(SizeSpec::FILL_W);
            label_value_rows(rec, grid, &[("Label:", PARAGRAPH)]);
        });
    });
    assert_eq!(
        rig.shaped_text("value0").extent.size,
        Size::new(133.0, 3.0 * 14.0),
        "Fill grid + Fill col should wrap text to three lines under constrained width",
    );
}

/// A VStack section containing a `(Fill, Hug)` Grid with a wrapping Fill column sizes to the
/// wrapped row heights. "Title:" takes 42 of 400, and the 358 left hold 51 chars: the long
/// value wraps to three lines and the tags fit one.
#[test]
fn vstack_section_with_hug_grid_and_fill_col_wrap_does_not_collapse() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 600.0), |rec| {
        let section = Widget::new().size(SizeSpec::FILL_W);
        rec.node("section", section, Stack::col(), |rec| {
            let grid = Widget::new().size(SizeSpec::FILL_W);
            let rows = [
                (
                    "Title:",
                    "the quick brown fox jumps over the lazy dog \
                     pack my box with five dozen liquor jugs how \
                     vexingly quick daft zebras jump",
                ),
                ("Tags:", "layout, grid, intrinsic, wrapping, css"),
            ];
            label_value_rows(rec, grid, &rows);
        });
    });
    // Single-line rows would total two lines; the wrapped rows hold four between them.
    assert_eq!(
        rig.rect("grid").size.h,
        4.0 * 14.0,
        "grid must size to wrapped row heights, not single-line × 2",
    );
}

/// A Hug-axis ZStack containing a Hug Grid with wrapping Fill-column cells lets the grid measure
/// under the constrained cross axis: of 400, "Label:" takes 42 and the 358 left hold 51 chars,
/// two lines of the 83-char value.
#[test]
fn hug_zstack_with_nested_grid_wrap_does_not_collapse() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 600.0), |rec| {
        let col = Widget::new().size((400.0, Sizing::HUG));
        rec.node("column", col, Stack::col(), |rec| {
            let hug_z = Widget::new().size(SizeSpec::FILL_W);
            rec.node("hug-z", hug_z, Layers::new(), |rec| {
                let grid = Widget::new().size(SizeSpec::FILL_W);
                let value = "the quick brown fox jumps over the lazy dog \
                             pack my box with five dozen liquor jugs";
                label_value_rows(rec, grid, &[("Label:", value)]);
            });
        });
    });
    assert_eq!(
        rig.rect("grid").size.h,
        2.0 * 14.0,
        "a ZStack offers its inner extent on a Hug axis too, so the nested grid wraps to two lines",
    );
}
