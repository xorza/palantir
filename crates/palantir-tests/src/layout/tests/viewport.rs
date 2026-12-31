//! Tests of what a node that pans does, on bare nodes as the `Scroll` widget's viewport and a
//! `TextEdit` record them.

use glam::BVec2;
use palantir_core::internals::Waterfall;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::{Widget, WidgetLayout};
use palantir_core::{Configure, Layers, Rect, Size, SizeSpec, Sizing, TextWrap};
use palantir_widgets::{GridCell, GridLayout, Stack, Track};

const SURFACE: Size = Size::new(400.0, 300.0);

const X: BVec2 = BVec2::new(true, false);
const Y: BVec2 = BVec2::new(false, true);

/// A node panning `axes`, sized `size`, as the `Scroll` widget builds its viewport.
fn scroll(axes: BVec2, size: (Sizing, Sizing)) -> Widget {
    Widget::new().pans(axes).size(size)
}

fn rows(rec: &mut NodeRecorder<'_>, prefix: &str, count: u32, size: (Sizing, Sizing)) {
    for i in 0..count {
        rec.leaf(&format!("{prefix}{i}"), Widget::new().size(size));
    }
}

/// Vertical scroll measures children with INF on Y; the content extent is their full height:
/// 5 × 50 = 250.
#[test]
fn vertical_scroll_records_content_extent() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let fixed = (Sizing::fixed(200.0), Sizing::fixed(100.0));
        rec.node("scroll", scroll(Y, fixed), Stack::col(), |rec| {
            rows(rec, "row", 5, (Sizing::FILL, Sizing::fixed(50.0)));
        });
    });
    assert_eq!(rig.scroll_content("scroll").h, 250.0);
}

/// Ten 40 px columns 4 px apart: 10 × 40 + 9 × 4 = 436.
#[test]
fn horizontal_scroll_records_content_extent() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let fixed = (Sizing::fixed(200.0), Sizing::fixed(80.0));
        rec.node("scroll", scroll(X, fixed), Stack::row().gap(4.0), |rec| {
            rows(rec, "col", 10, (Sizing::fixed(40.0), Sizing::FILL));
        });
    });
    assert_eq!(rig.scroll_content("scroll").w, 436.0);
}

#[test]
fn both_axis_scroll_records_content_extent() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let fixed = (Sizing::fixed(100.0), Sizing::fixed(100.0));
        rec.node("scroll", scroll(BVec2::TRUE, fixed), Layers::new(), |rec| {
            rec.leaf("wide-tall", Widget::new().size((300.0, 250.0)));
        });
    });
    assert_eq!(rig.scroll_content("scroll"), Size::new(300.0, 250.0));
}

/// A second run over the same nodes meets the first's measure cache and reports the same
/// viewport and content: 4 × 40 = 160.
#[test]
fn layout_output_survives_across_runs() {
    let mut rig = LayoutRig::new();
    let run = |rig: &mut LayoutRig| {
        rig.run(SURFACE, |rec| {
            let fixed = (Sizing::fixed(150.0), Sizing::fixed(100.0));
            rec.node("scroll", scroll(Y, fixed), Stack::col(), |rec| {
                rows(rec, "row", 4, (Sizing::FILL, Sizing::fixed(40.0)));
            });
        });
        (rig.rect("scroll"), rig.scroll_content("scroll"))
    };
    let first = run(&mut rig);
    rig.parts().engine.forget_last_run();
    assert_eq!(run(&mut rig), first);
    assert!(!rig.engine().cache_hits().is_empty());
    assert_eq!(first.1.h, 160.0);
}

/// A rig running a `count`-row vertical Hug scroll (50 px rows) with the given min and max heights,
/// in a Hug vstack that isolates the assertion from how the root is arranged.
fn hug_scroll(count: u32, min_h: f32, max_h: f32) -> LayoutRig {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("root", Widget::new(), Stack::col(), |rec| {
            rec.node(
                "scroll",
                scroll(Y, (Sizing::HUG, Sizing::HUG))
                    .min_size((0.0, min_h))
                    .max_size((f32::INFINITY, max_h)),
                Stack::col(),
                |rec| {
                    rows(
                        rec,
                        "row",
                        count,
                        (Sizing::fixed(120.0), Sizing::fixed(50.0)),
                    );
                },
            );
        });
    });
    rig
}

/// A `Hug` scroll sizes to its content clamped to `[min, max]`: 3 × 50 = 150 below the cap,
/// pinned to `min_size` under the floor (1 × 50 floored at 120), stopped at the cap above
/// (8 × 50 = 400 capped at 200) with the content overflowing. The content extent records the
/// rows in full, so bar and thumb size against real content.
#[test]
fn hug_scroll_clamps_viewport_to_content() {
    let cases: &[(&str, u32, f32, f32, f32)] = &[
        ("fits_content_below_max", 3, 0.0, 400.0, 150.0),
        ("floors_at_min", 1, 120.0, 400.0, 120.0),
        ("caps_at_max", 8, 0.0, 200.0, 200.0),
    ];
    for &(label, count, min_h, max_h, want) in cases {
        let rig = hug_scroll(count, min_h, max_h);
        assert_eq!(rig.rect("scroll").size.h, want, "case: {label}");
        assert_eq!(
            rig.scroll_content("scroll").h,
            count as f32 * 50.0,
            "case: {label}: content extent",
        );
    }
}

/// A `Hug` scroll under a fixed 100 px parent takes the parent's bound as its viewport while
/// its 8 × 50 = 400 of content overflows. One Hug stack further in, below a fixed 30 px header,
/// a scroll's zero floor on its panned axis lets the stack take the parent's 100, and the
/// viewport gives way to the 100 − 30 = 70 its rigid sibling leaves.
#[test]
fn hug_scroll_viewport_follows_parent_cap() {
    let capped = |rec: &mut NodeRecorder<'_>| {
        rec.node(
            "scroll",
            scroll(Y, (Sizing::HUG, Sizing::HUG)),
            Stack::col(),
            |rec| rows(rec, "row", 8, (Sizing::fixed(120.0), Sizing::fixed(50.0))),
        );
    };
    let parent = || Widget::new().size((200.0, 100.0));
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("parent", parent(), Stack::col(), capped);
    });
    assert_eq!(
        rig.rect("scroll").size.h,
        100.0,
        "viewport follows the parent cap"
    );
    assert_eq!(
        rig.scroll_content("scroll").h,
        400.0,
        "content keeps its natural extent"
    );

    rig.run(SURFACE, |rec| {
        rec.node("parent", parent(), Stack::col(), |rec| {
            rec.node("hug-around-scroll", Widget::new(), Stack::col(), |rec| {
                rec.leaf("header", Widget::new().size((120.0, 30.0)));
                capped(rec);
            });
        });
    });
    assert_eq!(
        rig.rect("hug-around-scroll").size.h,
        100.0,
        "the Hug stack shrinks to the parent cap",
    );
    assert_eq!(
        rig.rect("scroll").size.h,
        70.0,
        "the viewport takes what the header leaves"
    );
    assert_eq!(
        rig.scroll_content("scroll").h,
        400.0,
        "content keeps its natural extent"
    );
}

/// The `Hug` vstack holding one vertical scroll of `pan_h` over a 150 px row, run on `rig`.
fn scroll_in_hug_parent(rig: &mut LayoutRig, pan_h: Sizing) {
    rig.run(SURFACE, |rec| {
        rec.node("root", Widget::new(), Stack::col(), |rec| {
            rec.node(
                "scroll",
                scroll(Y, (Sizing::HUG, pan_h)),
                Stack::col(),
                |rec| {
                    rec.leaf("row", Widget::new().size((120.0, 150.0)));
                },
            );
        });
    });
}

/// Counterpart guard: a `Fill` scroll keeps the content-independent viewport and reports zero on
/// its pan axis, so it does **not** inflate a `Hug` ancestor.
#[test]
fn fill_scroll_does_not_grow_hug_parent() {
    let mut rig = LayoutRig::new();
    scroll_in_hug_parent(&mut rig, Sizing::fill(1.0));
    assert_eq!(
        rig.rect("scroll").size.h,
        0.0,
        "a Fill scroll reports zero pan-axis extent; the Hug parent doesn't grow",
    );
}

/// Toggling a scroll's pan-axis `Sizing` (`Hug` ⇄ `Fill`) on the same id busts the `MeasureCache`:
/// the fit bits ride its panned axes, which the subtree hash folds in. Otherwise the
/// second run would be served the first's stale 150.
#[test]
fn toggling_scroll_sizing_busts_measure_cache() {
    let mut rig = LayoutRig::new();
    scroll_in_hug_parent(&mut rig, Sizing::HUG);
    assert_eq!(rig.rect("scroll").size.h, 150.0, "Hug fits its content");
    scroll_in_hug_parent(&mut rig, Sizing::fill(1.0));
    assert_eq!(
        rig.rect("scroll").size.h,
        0.0,
        "Fill collapses in the Hug parent — the first run's fit measure is not served stale",
    );
}

/// A `Hug` scroll reports its content extent as its intrinsic, not just its measured size. An
/// intrinsic that ignored the `fit` bit and answered zero would go unnoticed in `measure`
/// (`AxisSlot::resolve` takes `max(content, intrinsic_min)`), but a Hug grid column, resolved from
/// the intrinsic walk, would be zero and its cell would overflow.
#[test]
fn hug_scroll_drives_the_hug_grid_column_it_sits_in() {
    const CONTENT_W: f32 = 120.0;

    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(&[Track::HUG], &[Track::HUG]),
            |rec| {
                rec.node(
                    "hug-scroll",
                    scroll(X, (Sizing::HUG, Sizing::fixed(40.0))),
                    Stack::row(),
                    |rec| rec.leaf("wide", Widget::new().size((CONTENT_W, 20.0))),
                );
            },
        );
    });
    assert_eq!(
        rig.rect("hug-scroll").size.w,
        CONTENT_W,
        "a Hug column must resolve to the Hug scroll's content width, not collapse to zero",
    );
}

/// **A scroll viewport takes the slot it is placed in.** Its `desired` follows the content, so a
/// parent that measured it at more can hand it a smaller slot; the viewport clips, so it must not
/// overflow that slot as an ordinary node does. A grid's Hug rows do, as its cells are offered an
/// unbounded height.
#[test]
fn a_scroll_viewport_takes_the_slot_a_grid_places_it_in() {
    const SLOT: Size = Size { w: 200.0, h: 100.0 };
    const CONTENT: Size = Size { w: 400.0, h: 400.0 };

    let viewport = |rec: &mut NodeRecorder<'_>| {
        rec.node(
            "scroll",
            scroll(BVec2::TRUE, (Sizing::HUG, Sizing::HUG)),
            Layers::new(),
            |rec| rec.leaf("content", Widget::new().size(CONTENT)),
        );
    };
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        // Hug capped by `max_size`: the cells are measured at an unbounded height, the slot is not.
        let grid = Widget::new().max_size((SLOT.w, SLOT.h));
        rec.node(
            "parent",
            grid,
            GridLayout::new().tracks(&[Track::HUG], &[Track::HUG]),
            viewport,
        );
    });
    assert_eq!(rig.rect("scroll").size, SLOT);
    assert_eq!(
        rig.scroll_content("scroll"),
        CONTENT,
        "and still records the full content extent for its bars",
    );
}

/// A scroll whose one child a negative margin pulls out past its own size holds nothing, not less.
#[test]
fn a_scroll_holds_no_less_than_nothing() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let pan = scroll(Y, (Sizing::HUG, Sizing::HUG));
        rec.node("scroll", pan, Stack::col(), |rec| {
            let badge = Widget::new().size((16.0, 16.0));
            rec.leaf("badge", badge.margin((-20.0, -20.0, 0.0, 0.0)));
        });
    });
    assert_eq!(rig.desired("scroll"), Size::ZERO);
}

/// A viewport gives way to no slot on an axis its parent scrolls, where the content extent is what
/// it measured, nor where it is `Fixed`; a `Fill` one takes the slot, under its maximum.
#[test]
fn a_viewport_keeps_what_it_measured_where_its_parent_scrolls_or_it_is_fixed() {
    let mut rig = LayoutRig::new();
    let hug = (Sizing::HUG, Sizing::HUG);
    rig.run(SURFACE, |rec| {
        let fixed = (Sizing::fixed(100.0), Sizing::fixed(100.0));
        rec.node("outer", scroll(BVec2::TRUE, fixed), Layers::new(), |rec| {
            rec.node("inner", scroll(BVec2::TRUE, hug), Layers::new(), |rec| {
                rec.leaf("content", Widget::new().size((300.0, 200.0)));
            });
        });
    });
    assert_eq!(rig.rect("inner").size, Size::new(300.0, 200.0));
    assert_eq!(rig.scroll_content("outer"), Size::new(300.0, 200.0));

    for (width, want) in [
        (Sizing::fixed(300.0), 300.0),
        (Sizing::FILL, 100.0),
        (Sizing::HUG, 100.0),
    ] {
        rig.run(SURFACE, |rec| {
            let column = Widget::new().size((100.0, Sizing::HUG));
            rec.node("column", column, Stack::col(), |rec| {
                let field = scroll(X, (width, Sizing::fixed(20.0)));
                rec.node(
                    "field",
                    field.max_size((300.0, f32::INFINITY)),
                    Stack::row(),
                    |rec| {
                        rec.leaf("content", Widget::new().size((500.0, 20.0)));
                    },
                );
            });
        });
        assert_eq!(rig.rect("field").size.w, want, "{width:?}");
    }
}

/// Any layout pans. Down a viewport 100 wide, of blocks 50, 70 and 40 high:
///
/// - a grid of two columns 10 apart is 45 wide each, and the third block starts under the tallest
///   of the first row, at 70, so it ends at 110;
/// - an app's own two columns are 50 each, and the third block goes under the first, which ends
///   sooner, at 50, so it ends at 90.
///
/// Each answers alike from the cache and measured afresh, as the viewport grows from 60 to 80.
#[test]
fn a_grid_and_a_layout_of_an_apps_own_pan() {
    fn check<L: WidgetLayout>(layout: impl Fn() -> L, column: f32, third: f32, content: f32) {
        let run = |rig: &mut LayoutRig, height: f32| {
            rig.run(SURFACE, |rec| {
                let size = (Sizing::fixed(100.0), Sizing::fixed(height));
                rec.node("scroll", scroll(Y, size), layout(), |rec| {
                    for (id, cell, height) in [
                        ("a", (0, 0), 50.0),
                        ("b", (0, 1), 70.0),
                        ("c", (1, 0), 40.0),
                    ] {
                        let block = Widget::new().size((Sizing::FILL, height));
                        rec.with_child_data(GridCell::from(cell), |rec| rec.leaf(id, block));
                    }
                });
            });
            let rects = ["scroll", "a", "b", "c"].map(|id| rig.rect(id));
            (rects, rig.scroll_content("scroll"))
        };
        let mut rig = LayoutRig::new();
        for height in [60.0, 60.0, 80.0] {
            let warm = run(&mut rig, height);
            let mut cold = LayoutRig::new();
            assert_eq!(warm, run(&mut cold, height), "{height} high");
            let ([scroll, a, _, c], extent) = warm;
            assert_eq!(scroll.size, Size::new(100.0, height));
            assert_eq!(a, Rect::new(0.0, 0.0, column, 50.0));
            assert_eq!(c, Rect::new(0.0, third, column, 40.0));
            assert_eq!(extent.h, content);
        }
    }
    let grid = || {
        let grid = GridLayout::new().gap(10.0);
        grid.tracks(&[Track::HUG; 2], &[Track::FILL; 2])
    };
    check(grid, 45.0, 70.0, 110.0);
    let waterfall = Waterfall {
        columns: 2,
        gap: 0.0,
    };
    check(|| waterfall, 50.0, 50.0, 90.0);
}

/// A widget that draws its text itself pans over it: two words of 4 chars, 8 px a char, take two
/// lines of 16 in a width of 40, so 32 of content behind 20 of viewport.
#[test]
fn a_leaf_pans_over_what_it_draws() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let text = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
        let size = (Sizing::fixed(40.0), Sizing::fixed(20.0));
        rec.text_leaf("text", scroll(Y, size), text);
    });
    assert_eq!(rig.rect("text").size, Size::new(40.0, 20.0));
    assert_eq!(rig.scroll_content("text").h, 32.0);
}

/// Nothing gives way on a panned axis, where there is room for all of it: of two columns that fill
/// a viewport's, each over a list that could scroll, one of 100 and one of 300, each stays as high
/// as its list. Shared by their weights, the 400 would be 200 each, and the longer list scroll
/// inside what scrolls.
#[test]
fn a_child_that_fills_a_panned_axis_keeps_what_it_measured() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let fixed = (Sizing::fixed(200.0), Sizing::fixed(80.0));
        rec.node("scroll", scroll(Y, fixed), Stack::col(), |rec| {
            for (id, height) in [("short", 100.0), ("long", 300.0)] {
                rec.node(
                    id,
                    Widget::new().size(SizeSpec::FILL),
                    Stack::col(),
                    |rec| {
                        let list = scroll(Y, (Sizing::FILL, Sizing::HUG));
                        rec.node(&format!("{id} list"), list, Stack::col(), |rec| {
                            rec.leaf(&format!("{id} row"), Widget::new().size((10.0, height)));
                        });
                    },
                );
            }
        });
    });
    assert_eq!(rig.scroll_content("scroll").h, 400.0);
    assert_eq!(rig.rect("short"), Rect::new(0.0, 0.0, 200.0, 100.0));
    assert_eq!(rig.rect("long"), Rect::new(0.0, 100.0, 200.0, 300.0));
    assert_eq!(rig.rect("long list").size.h, 300.0);
}
