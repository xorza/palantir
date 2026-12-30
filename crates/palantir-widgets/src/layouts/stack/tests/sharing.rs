//! How a stack shares its main axis between children that do not all fit: each gives way from what it wants toward its floor.

use crate::axis;
use crate::layouts::grid_cell::GridCell;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::stack::Stack;
use crate::layouts::track::Track;
use glam::BVec2;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{Axis, Configure, Layers, Rect, Size, SizeSpec, Sizing, TextWrap};

const SURFACE: Size = Size::new(800.0, 600.0);

fn header(rec: &mut NodeRecorder<'_>, name: &str) {
    rec.leaf(name, Widget::new().size((120.0, 30.0)));
}

/// A vertical scroll over eight 50 px rows: wants 400, floor on the panned axis zero.
fn scroll(rec: &mut NodeRecorder<'_>, name: &str, pan: Sizing) {
    scroll_rows(rec, name, pan, 8);
}

/// A vertical scroll over `rows` 50 px rows, fitting them on a `Hug` pan axis.
fn scroll_rows(rec: &mut NodeRecorder<'_>, name: &str, pan: Sizing, rows: u32) {
    let size = SizeSpec::new(Sizing::HUG, pan);
    let viewport = Widget::new().pans(BVec2::new(false, true)).size(size);
    rec.node(name, viewport, Stack::col(), |rec| {
        for i in 0..rows {
            rec.leaf(&format!("{name}{i}"), Widget::new().size((120.0, 50.0)));
        }
    });
}

fn bounded(rec: &mut NodeRecorder<'_>, body: impl FnOnce(&mut NodeRecorder<'_>)) {
    let col = Widget::new().size((200.0, 100.0));
    rec.node("bounded", col, Stack::col(), body);
}

/// A leaf of one line of `chars` × `x` in the 14 px mono face, 7 px a character, wrapped as
/// `wrap`.
fn line(rec: &mut NodeRecorder<'_>, name: &str, wrap: TextWrap, chars: usize) {
    rec.text_leaf(
        name,
        Widget::new(),
        TextRun::new(&"x".repeat(chars), 14.0, wrap),
    );
}

/// A 30 px header above a scroll, in a middle vstack, in 100 px: the scroll gives way to the 70 its sibling leaves whether the middle hugs or fills. A Fill scroll in a Hug middle stays empty: a Fill child reports no content.
#[test]
fn a_scroll_gives_way_to_its_rigid_sibling() {
    // (label, middle, scroll, middle height, scroll height)
    let cases = [
        ("hug, hug", Sizing::HUG, Sizing::HUG, 100.0, 70.0),
        ("fill, hug", Sizing::FILL, Sizing::HUG, 100.0, 70.0),
        ("fill, fill", Sizing::FILL, Sizing::FILL, 100.0, 70.0),
        ("hug, fill", Sizing::HUG, Sizing::FILL, 30.0, 0.0),
    ];
    for (label, middle, pan, middle_h, scroll_h) in cases {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            bounded(rec, |rec| {
                rec.node(
                    "middle",
                    Widget::new().size((Sizing::HUG, middle)),
                    Stack::col(),
                    |rec| {
                        header(rec, "header");
                        scroll(rec, "scroll", pan);
                    },
                );
            });
        });
        assert_eq!(rig.rect("middle").size.h, middle_h, "{label}");
        let scroll = rig.rect("scroll");
        assert_eq!((scroll.min.y, scroll.size.h), (30.0, scroll_h), "{label}");
    }
}

/// Each Hug stack in a chain gives its header 30 px of what its parent placed it at: 100, 70, 40, leaving 10 for the scroll.
#[test]
fn nested_stacks_share_down_the_chain() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        bounded(rec, |rec| {
            rec.node("a", Widget::new(), Stack::col(), |rec| {
                header(rec, "header-a");
                rec.node("b", Widget::new(), Stack::col(), |rec| {
                    header(rec, "header-b");
                    rec.node("c", Widget::new(), Stack::col(), |rec| {
                        header(rec, "header-c");
                        scroll(rec, "scroll", Sizing::HUG);
                    });
                });
            });
        });
    });
    let heights = ["a", "b", "c", "scroll"].map(|name| rig.rect(name).size.h);
    assert_eq!(heights, [100.0, 70.0, 40.0, 10.0]);
    assert_eq!(rig.rect("scroll").min.y, 90.0);
}

/// Children that can both give way share the slack in proportion to how far each can give: in 150 px, scrolls wanting 100 and 150 split 60 and 90. Children that cannot (two fixed 60 px leaves in 100) keep their extents and overflow.
#[test]
fn siblings_give_way_in_proportion_to_what_they_can_give() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let col = Widget::new().size((200.0, 150.0));
        rec.node("column", col, Stack::col(), |rec| {
            scroll_rows(rec, "short", Sizing::HUG, 2);
            scroll_rows(rec, "long", Sizing::HUG, 8);
        });
    });
    assert_eq!(rig.rect("short").size.h, 60.0);
    assert_eq!(rig.rect("long").size.h, 90.0);

    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        bounded(rec, |rec| {
            for name in ["first", "second"] {
                rec.leaf(name, Widget::new().size((120.0, 60.0)));
            }
        });
    });
    assert_eq!(rig.rect("first").size.h, 60.0);
    assert_eq!(rig.rect("second"), Rect::new(0.0, 60.0, 120.0, 60.0));
}

/// The share reaches a scroll through any container that hands a smaller slot down (zstack, stacks, grid): the scroll ends at the 70 its header leaves.
#[test]
fn a_share_reaches_through_a_zstack_the_stacks_and_a_grid() {
    for stack in [None, Some(Stack::row()), Some(Stack::col())] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            bounded(rec, |rec| {
                header(rec, "header");
                let body = |rec: &mut NodeRecorder<'_>| scroll(rec, "scroll", Sizing::HUG);
                match stack {
                    Some(stack) => rec.node("between", Widget::new(), stack, body),
                    None => rec.node("between", Widget::new(), Layers, body),
                }
            });
        });
        assert_eq!(rig.rect("between").size.h, 70.0, "{stack:?}");
        assert_eq!(rig.rect("scroll").size.h, 70.0, "{stack:?}");
    }

    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        bounded(rec, |rec| {
            header(rec, "header");
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(&[Track::HUG], &[Track::HUG]),
                |rec| {
                    scroll(rec, "scroll", Sizing::HUG);
                },
            );
        });
    });
    assert_eq!(rig.rect("grid").size.h, 70.0);
    assert_eq!(rig.rect("scroll").size.h, 70.0);
}

/// Widths are shared before children measure, so text shapes at its placed width. Mono 14 px = 7 px/char: two truncating 30-char labels want 210 each and split 300 as 150 each; two wrapping labels of 40 and 20 chars split 300 as 200 : 100, wrapping to two lines each.
#[test]
fn an_hstack_shares_its_width_before_its_children_measure() {
    let pair = |wrap: TextWrap, chars: [usize; 2]| {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            let row = Widget::new().size((300.0, Sizing::HUG));
            rec.node("row", row, Stack::row(), |rec| {
                line(rec, "first", wrap, chars[0]);
                line(rec, "second", wrap, chars[1]);
            });
        });
        [rig.rect("first"), rig.rect("second")]
    };

    let truncated = pair(TextWrap::Truncate, [30, 30]);
    assert_eq!(
        truncated.map(|r| (r.min.x, r.size.w)),
        [(0.0, 150.0), (150.0, 150.0)]
    );

    let one_line = pair(TextWrap::Wrap, [4, 4])[0].size.h;
    let wrapped = pair(TextWrap::Wrap, [40, 20]);
    assert_eq!(
        wrapped.map(|r| (r.min.x, r.size.w, r.size.h)),
        [(0.0, 196.0, 2.0 * one_line), (196.0, 98.0, 2.0 * one_line)],
    );
}

/// A scroll's content keeps its measured extent on the panned axis, however small the viewport: twelve-character labels stay 84 px each in a 100 px scroll, and the viewport clips. Holds for a horizontal scroll's stack and a two-way scroll's layer.
#[test]
fn scroll_content_does_not_give_way_on_its_panned_axis() {
    for (label, axes) in [
        ("horizontal", BVec2::new(true, false)),
        ("both", BVec2::TRUE),
    ] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            let col = Widget::new().size(100.0);
            rec.node("column", col, Stack::col(), |rec| {
                let size = SizeSpec::new(Sizing::FILL, Sizing::FILL);
                let viewport = Widget::new().pans(axes).size(size);
                let body = |rec: &mut NodeRecorder<'_>| {
                    rec.node("row", Widget::new(), Stack::row(), |rec| {
                        for name in ["one", "two", "three"] {
                            rec.text_leaf(
                                name,
                                Widget::new(),
                                TextRun::new("abcdefghijkl", 14.0, TextWrap::Ellipsis),
                            );
                        }
                    });
                };
                if axes.y {
                    rec.node("scroll", viewport, Layers, body);
                } else {
                    rec.node("scroll", viewport, Stack::row(), body);
                }
            });
        });
        let spans = ["one", "two", "three"].map(|name| {
            let r = rig.rect(name);
            (r.min.x, r.size.w)
        });
        assert_eq!(spans, [(0.0, 84.0), (84.0, 84.0), (168.0, 84.0)], "{label}");
    }
}

/// A width is not taken back at arrange: a child keeps the width its text was shaped to and overflows. Ten 4-letter words on a single line are 343 px (49 chars at 7 px), and in a 200 px stack a Hug grid's cell still takes them.
#[test]
fn arrange_does_not_take_a_width_back() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let col = Widget::new().size((200.0, Sizing::HUG));
        rec.node("column", col, Stack::col(), |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(&[Track::HUG], &[Track::FILL]),
                |rec| {
                    rec.text_leaf(
                        "cell",
                        Widget::new(),
                        TextRun::new(&["word"; 10].join(" "), 14.0, TextWrap::SingleLine),
                    );
                },
            );
        });
    });
    assert_eq!(rig.rect("cell").size.w, 343.0);
}

/// Children that fill the row exactly can come back an f32 step past it as the width their shares
/// hold from, where the gap is finer than the row's step: the row still holds from its own offer.
#[test]
fn a_row_its_children_fill_exactly_holds_at_its_offer() {
    let gap = 0.150_268_55;
    let row_w = f32::from_bits(2100.0_f32.to_bits() + 1);
    let children = row_w - gap;
    assert!(children + gap > row_w, "premise: the sum passes the row");
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let row = Widget::new().size((row_w, Sizing::HUG));
        rec.node("row", row, Stack::row().gap(gap), |rec| {
            rec.leaf("a", Widget::new().size((1000.0, 10.0)));
            rec.leaf("b", Widget::new().size((children - 1000.0, 10.0)));
        });
    });
    assert_eq!(rig.rect("a").size.w, 1000.0);
    assert_eq!(rig.rect("b").size.w, children - 1000.0);
}

/// The floors of a stack sum as its sizes do, so rounding cannot lift one over the other: 10.2 of
/// 200 leaves 189.8, halved between Fill children of at least 10 and 47.6.
#[test]
fn the_floors_of_fill_children_round_as_their_sizes_do() {
    for axis in [Axis::X, Axis::Y] {
        let mut rig = LayoutRig::new();
        rig.run(axis::compose_size(axis, 200.0, 50.0), |rec| {
            let stack = Widget::new().size(SizeSpec::FILL);
            rec.node("stack", stack, Stack::along(axis), |rec| {
                let rigid = axis::compose_size(axis, 10.2, 10.0);
                rec.leaf("rigid", Widget::new().size(rigid));
                for (id, least) in [("a", 10.0), ("b", 47.6)] {
                    let least = axis::compose_size(axis, least, 0.0);
                    let fill = Widget::new().size(SizeSpec::FILL);
                    rec.leaf(id, fill.min_size((least.w, least.h)));
                }
            });
        });
        for id in ["a", "b"] {
            assert_eq!(
                axis::main(axis, rig.rect(id).size),
                94.9,
                "{id} along {axis:?}"
            );
        }
    }
}

/// A child a negative margin pulls out past its own size takes less than nothing of its row: 16 wide
/// at -20 it hands back 4, so in a row too short for them the box after it stands at -4. A row its
/// Fill child overflows offers its text nothing, not the 18 px the text's margin takes back. In a
/// `Hug` cell the row is what the label and the badge over its end leave, 128 + 16 - 20 = 124, and
/// the label keeps its 128.
#[test]
fn a_child_pulled_out_past_its_size_gives_its_row_room() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(40.0, 50.0), |rec| {
        rec.node("row", Widget::new(), Stack::row(), |rec| {
            let badge = Widget::new().size((16.0, 16.0));
            rec.leaf("badge", badge.margin((-20.0, 0.0, 0.0, 0.0)));
            rec.leaf("box", Widget::new().size((60.0, 16.0)));
        });
    });
    assert_eq!(rig.rect("badge"), Rect::new(-20.0, 0.0, 16.0, 16.0));
    assert_eq!(rig.rect("box"), Rect::new(-4.0, 0.0, 60.0, 16.0));

    rig.run(Size::new(100.0, 50.0), |rec| {
        rec.node("row", Widget::new(), Stack::row(), |rec| {
            let wide = Widget::new().size((Sizing::FILL, 16.0));
            rec.leaf("wide", wide.min_size((120.0, 0.0)));
            let text = Widget::new().margin((-18.0, 0.0, 0.0, 0.0));
            rec.text_leaf("text", text, TextRun::new("aaaa", 16.0, TextWrap::Ellipsis));
        });
    });
    assert_eq!(rig.rect("wide").size.w, 120.0);
    assert_eq!(rig.rect("text").size.w, 0.0);

    rig.run(Size::new(400.0, 50.0), |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(&[Track::HUG], &[Track::HUG]),
            |rec| {
                rec.with_child_data(GridCell::at(0, 0), |rec| {
                    rec.node("row", Widget::new(), Stack::row(), |rec| {
                        let label = TextRun::new("abcdefghijklmnop", 16.0, TextWrap::Ellipsis);
                        rec.text_leaf("label", Widget::new(), label);
                        let badge = Widget::new().size((16.0, 16.0));
                        rec.leaf("badge", badge.margin((-20.0, 0.0, 0.0, 0.0)));
                    });
                });
            },
        );
    });
    assert_eq!(rig.rect("label").size.w, 128.0);
    assert_eq!(rig.rect("badge").min.x, 108.0);
    assert_eq!(rig.rect("row").size.w, 124.0);
}

/// A child pulled out past what the row holds leaves it its padding and no less: `-30 + 20 = -10`
/// of content counts as none, so the row is its `5 + 5` wide, its least and what it takes at an
/// offer under that. A box of 50 makes the content 20, and the row 30. A child that fills is pulled
/// out as one that hugs.
#[test]
fn a_child_pulled_out_past_the_content_leaves_a_row_its_padding() {
    for (wide, want) in [(20.0, 10.0), (50.0, 30.0)] {
        for (surface, sizing) in [
            (400.0, Sizing::HUG),
            (4.0, Sizing::HUG),
            (400.0, Sizing::FILL),
            (4.0, Sizing::FILL),
        ] {
            let mut rig = LayoutRig::new();
            rig.run(Size::new(surface, 50.0), |rec| {
                rec.node("row", Widget::new().padding(5.0), Stack::row(), |rec| {
                    let out = Widget::new().size((sizing, Sizing::HUG));
                    rec.leaf("out", out.margin((-30.0, 0.0, 0.0, 0.0)));
                    rec.leaf("box", Widget::new().size((wide, 16.0)));
                });
            });
            let at = format!("a box of {wide} in {surface}, {sizing:?}");
            assert_eq!(rig.desired("row").w, want, "{at}");
            for req in [LenReq::MinContent, LenReq::MaxContent] {
                assert_eq!(rig.intrinsic("row", Axis::X, req), want, "{at}: {req:?}");
            }
        }
    }
}

/// A row beside a `Fill` child pulled out past its size takes no more than its offer: at its least,
/// `40 + (10 - 20) = 30`, the other `Fill` child, a text cut to its room, has none, and at 50 the
/// 20 more.
#[test]
fn a_pulled_out_fill_child_gives_its_room_once() {
    for (surface, text, row) in [(30.0, 0.0, 30.0), (50.0, 20.0, 50.0)] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(surface, 50.0), |rec| {
            rec.node("row", Widget::new(), Stack::row(), |rec| {
                rec.leaf("box", Widget::new().size((40.0, 16.0)));
                let out = Widget::new().size((Sizing::FILL, 16.0));
                let out = out.min_size((10.0, 0.0)).max_size((10.0, 16.0));
                rec.leaf("out", out.margin((-20.0, 0.0, 0.0, 0.0)));
                let fill = Widget::new().size((Sizing::FILL, Sizing::HUG));
                rec.text_leaf(
                    "text",
                    fill,
                    TextRun::new("aaaaaaaa", 16.0, TextWrap::Ellipsis),
                );
            });
        });
        assert_eq!(rig.desired("text").w, text, "in {surface}");
        assert_eq!(rig.desired("row").w, row, "in {surface}");
        assert_eq!(rig.intrinsic("row", Axis::X, LenReq::MinContent), 30.0);
    }
}
