//! Placing a child in its resolved cell.

use crate::layouts::grid_cell::GridCell;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::track::Track;
use crate::tests_kit::layout_rig::{LayoutRig, RecordNodes as _};
use palantir_core::widget::Widget;
use palantir_core::{Configure, HAlign, Recording as _, Rect, Size, Sizing, VAlign};
use std::num::NonZeroU16;

const SURFACE: Size = Size::new(200.0, 200.0);

#[test]
fn grid_cell_alignment_override_pins_child_to_corner() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(&[Track::fixed(100.0)], &[Track::fixed(100.0)]),
            |rec| {
                rec.with_child_data(GridCell::at(0, 0), |rec| {
                    rec.leaf(
                        "pinned",
                        Widget::new()
                            .size((20.0, 20.0))
                            .align((HAlign::Right, VAlign::Bottom)),
                    );
                });
            },
        );
    });
    assert_eq!(rig.rect("pinned"), Rect::new(80.0, 80.0, 20.0, 20.0));
}

/// A cell past the tracks is coerced, not refused: on a 2 × 2 grid of 50 px tracks, `(5, 7)` lands
/// in the last cell, and a span of 3 from row 0 covers the 2 rows there are.
#[test]
fn a_cell_past_the_tracks_is_held_inside_them() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(
                &[Track::fixed(50.0), Track::fixed(50.0)],
                &[Track::fixed(50.0), Track::fixed(50.0)],
            ),
            |rec| {
                let fill = || Widget::new().size(Sizing::FILL);
                rec.with_child_data(GridCell::at(5, 7), |rec| rec.leaf("far", fill()));
                rec.with_child_data(
                    GridCell::at(0, 0).with_span(NonZeroU16::new(3).unwrap(), NonZeroU16::MIN),
                    |rec| rec.leaf("tall", fill()),
                );
            },
        );
    });
    assert_eq!(rig.rect("far"), Rect::new(50.0, 50.0, 50.0, 50.0));
    assert_eq!(rig.rect("tall").size, Size::new(50.0, 100.0));
}
