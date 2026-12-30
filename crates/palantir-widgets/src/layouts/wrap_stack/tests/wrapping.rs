//! Where the break falls on each axis, and what an oversize child does to its line.

use crate::axis;
use crate::layouts::justify::Justify;
use crate::layouts::wrap_stack::WrapStack;
use crate::layouts::wrap_stack::tests::support::{cell, outer};
use glam::Vec2;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{Axis, Configure, Layer, Layers, Size, SizeSpec, Sizing, TextWrap};

const SURFACE: Size = Size::new(400.0, 400.0);

/// Pin: 60×20 cells in a 200-wide WrapHStack, gap 10, line_gap 8: 3 fit (60+10+60+10+60 = 200); a 4th wraps to y = 20 + 8 = 28.
#[test]
fn wrap_hstack_packs_then_wraps_on_overflow() {
    type Case = (&'static str, usize, &'static [(f32, f32)]);
    let cases: &[Case] = &[
        (
            "3_fit_single_line",
            3,
            &[(0.0, 0.0), (70.0, 0.0), (140.0, 0.0)],
        ),
        (
            "4_wraps_to_second_line",
            4,
            &[(0.0, 0.0), (70.0, 0.0), (140.0, 0.0), (0.0, 28.0)],
        ),
    ];
    for (label, count, expected) in cases {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            outer(rec, |rec| {
                let wrap = Widget::new().size((200.0, Sizing::HUG));
                rec.node("w", wrap, WrapStack::row().gap(10.0).line_gap(8.0), |rec| {
                    for id in &["a", "b", "c", "d"][..*count] {
                        cell(rec, id, Size::new(60.0, 20.0));
                    }
                });
            });
        });
        for (i, (want_x, want_y)) in expected.iter().enumerate() {
            let r = rig.rect(["a", "b", "c", "d"][i]);
            assert_eq!(
                r.min,
                Vec2::new(*want_x, *want_y),
                "case: {label} child[{i}]"
            );
        }
    }
}

/// Pin: a child wider than the available main sits alone on its line.
#[test]
fn wrap_hstack_oversize_child_owns_its_line() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        outer(rec, |rec| {
            let wrap = Widget::new().size((100.0, Sizing::HUG));
            rec.node("w", wrap, WrapStack::row().gap(10.0).line_gap(8.0), |rec| {
                cell(rec, "small", Size::new(50.0, 20.0));
                cell(rec, "wide", Size::new(200.0, 20.0));
                cell(rec, "tail", Size::new(50.0, 20.0));
            });
        });
    });
    // line 0: small alone (50+10+200 > 100, wide overflows → wraps)
    assert_eq!(rig.rect("small").min, Vec2::new(0.0, 0.0));
    assert_eq!(rig.rect("wide").min, Vec2::new(0.0, 28.0));
    assert_eq!(rig.rect("tail").min, Vec2::new(0.0, 56.0));
}

/// Pin: WrapVStack, same code via `Axis::Y`; children flow top-to-bottom and wrap to a new column.
/// `WrapStack::along(Axis::Y)` is the same layout.
#[test]
fn wrap_vstack_wraps_columns_when_main_overflows() {
    for layout in [WrapStack::col(), WrapStack::along(Axis::Y)] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            outer(rec, |rec| {
                let wrap = Widget::new().size((Sizing::HUG, 100.0));
                rec.node("w", wrap, layout.gap(10.0).line_gap(8.0), |rec| {
                    // 40+10+40+10+40 = 140 > 100 → c wraps
                    for id in ["a", "b", "c"] {
                        cell(rec, id, Size::new(20.0, 40.0));
                    }
                });
            });
        });
        assert_eq!(rig.rect("a").min, Vec2::new(0.0, 0.0));
        assert_eq!(rig.rect("b").min, Vec2::new(0.0, 50.0));
        assert_eq!(rig.rect("c").min, Vec2::new(28.0, 0.0));
    }
}

/// Pin: a Fixed-width Hug-height WrapHStack hugs to its packed cross extent: 4 cells of 60×20 in 200 → 3 on line 0, 1 on line 1, h = 20+8+20 = 48. A fully-Hug WrapHStack collapses to one line (intrinsic measure runs at `INF` main), so some ancestor must commit a finite main size.
#[test]
fn wrap_hstack_with_fixed_main_hugs_cross_to_packed_lines() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        outer(rec, |rec| {
            let wrap = Widget::new().size((200.0, Sizing::HUG));
            rec.node("w", wrap, WrapStack::row().gap(10.0).line_gap(8.0), |rec| {
                for id in ["a", "b", "c", "d"] {
                    cell(rec, id, Size::new(60.0, 20.0));
                }
            });
        });
    });
    let r = rig.rect("w");
    assert_eq!(r.size.w, 200.0, "Fixed main width is honored");
    assert_eq!(r.size.h, 48.0);
}

/// A wrap stack in another measures and places its children in a list of its own.
#[test]
fn nested_wrap_hstacks_do_not_trample_scratch() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(600.0, 400.0), |rec| {
        outer(rec, |rec| {
            let wrap = Widget::new().size((500.0, Sizing::HUG));
            rec.node(
                "outer-wrap",
                wrap,
                WrapStack::row().gap(10.0).line_gap(10.0),
                |rec| {
                    let card = Widget::new().size((120.0, Sizing::HUG));
                    rec.node("inner-card", card, WrapStack::row().gap(5.0), |rec| {
                        cell(rec, "ia", Size::new(50.0, 20.0));
                        cell(rec, "ib", Size::new(50.0, 20.0));
                    });
                    cell(rec, "ob", Size::new(100.0, 20.0));
                },
            );
        });
    });
    let ia = rig.rect("ia");
    let ib = rig.rect("ib");
    assert_eq!(ia.min.x, 0.0);
    assert_eq!(ib.min.x, 55.0);
    assert_eq!(ia.min.y, ib.min.y, "inner cells share a row");
    // The outer kept its first child's extent, though the inner measured in between.
    let inner_card_w = 120.0;
    assert_eq!(rig.rect("ob").min.x, inner_card_w + 10.0); // outer gap=10
}

/// A line breaks at the exact extent, warm as cold: two 50.0625-wide cells total 100.125, which
/// 100.0 does not hold and 100.25 does, as scale 4 makes of 400 and 401 px. A Hug stack arranged at
/// its own width keeps its line: with 1 px of padding a side, 126.4 comes back an f32 step short.
#[test]
fn a_line_breaks_at_the_exact_extent() {
    fn pair(width: f32, padding: f32) -> impl Fn(&mut NodeRecorder<'_>) {
        move |rec| {
            rec.node(
                "w",
                Widget::new().padding(padding),
                WrapStack::row(),
                |rec| {
                    cell(rec, "a", Size::new(width, 20.0));
                    cell(rec, "b", Size::new(width, 20.0));
                },
            );
        }
    }

    let mut warm = LayoutRig::new();
    for (surface, height) in [(100.0, 40.0), (100.25, 20.0), (100.0, 40.0)] {
        let mut cold = LayoutRig::new();
        for (rig, label) in [(&mut cold, "cold"), (&mut warm, "warm")] {
            rig.run(Size::new(surface, 75.0), pair(50.0625, 0.0));
            assert_eq!(rig.rect("w").size.h, height, "{label} at {surface}");
        }
    }

    for padding in [0.0, 1.0] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, pair(63.2, padding));
        assert_eq!(
            rig.rect("b").min.y,
            rig.rect("a").min.y,
            "{padding}: b beside a"
        );
    }
}

/// A child is offered the row's own width, so text wider than a line wraps or cuts there: 31 glyphs
/// of 8 px want 248, which a row of 200 breaks after 17, 136 wide on two lines, and a row of 260
/// holds. An ellipsis cuts to 24 glyphs and the marker, 200 wide.
#[test]
fn a_child_wider_than_the_row_wraps_or_cuts_in_it() {
    let run = |width: f32, wrap: TextWrap| {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            let row = Widget::new().size((width, Sizing::HUG));
            rec.node("w", row, WrapStack::row(), |rec| {
                let text = TextRun::new("aaaaaaaa bbbbbbbb ccccccccccccc", 16.0, wrap);
                rec.text_leaf("text", Widget::new(), text);
            });
        });
        assert_eq!(rig.rect("text").size, rig.shaped_text("text").extent.size);
        (rig.rect("text").size, rig.rect("w").size)
    };
    assert_eq!(
        run(200.0, TextWrap::Wrap),
        (Size::new(136.0, 32.0), Size::new(200.0, 32.0))
    );
    assert_eq!(
        run(260.0, TextWrap::Wrap),
        (Size::new(248.0, 16.0), Size::new(260.0, 16.0))
    );
    assert_eq!(run(200.0, TextWrap::Ellipsis).0, Size::new(200.0, 16.0));
}

/// A line is as long as it was at its longest, warm as cold: 100, a gap of 5 and an empty child make
/// 105, and a 10 wide one pulled 20 back after another gap leaves 100. A Hug stack holds 105 and keeps
/// its line in it; 102 holds the end of the line and not its middle, so it breaks after the 100.
#[test]
fn a_line_a_child_pulls_back_keeps_its_longest_extent() {
    let mut warm = LayoutRig::new();
    for (surface, width, second_y) in [(400.0, 105.0, 0.0), (102.0, 100.0, 20.0)] {
        let mut cold = LayoutRig::new();
        for (rig, label) in [(&mut cold, "cold"), (&mut warm, "warm")] {
            rig.run(Size::new(surface, 400.0), |rec| {
                rec.node("w", Widget::new(), WrapStack::row().gap(5.0), |rec| {
                    cell(rec, "wide", Size::new(100.0, 20.0));
                    cell(rec, "empty", Size::new(0.0, 20.0));
                    let back = Widget::new().size((10.0, 20.0));
                    rec.leaf("back", back.margin((-20.0, 0.0, 0.0, 0.0)));
                });
            });
            assert_eq!(rig.rect("w").size.w, width, "{label} at {surface}");
            assert_eq!(rig.rect("empty").min.y, second_y, "{label} at {surface}");
            let most = rig.intrinsic("w", Axis::X, LenReq::MaxContent);
            assert_eq!(most, 105.0, "{label} at {surface}");
        }
    }
}

/// A child longer than the offer makes the box that long, and the lines break against that from the
/// start: in a box 20 high, 14 and 10 share a column of 24 beside the text that wraps to 48, and the
/// stack is as wide as its two columns, 10 and the text's: 42. A stack held to the 20 by its own
/// maximum or size takes a column for each: 10 + 10 + 32 = 52.
#[test]
fn a_child_longer_than_the_offer_sets_the_length_lines_break_at() {
    let mut rig = LayoutRig::new();
    let wrap = Widget::new;
    let capped = wrap().max_size((f32::INFINITY, 20.0));
    let fixed = wrap().size((Sizing::HUG, 20.0));
    let (one, own) = (Vec2::new(0.0, 14.0), Vec2::new(10.0, 0.0));
    for (label, wrap, second, want) in [
        ("free", wrap(), one, Size::new(42.0, 48.0)),
        ("capped", capped, own, Size::new(52.0, 20.0)),
        ("fixed", fixed, own, Size::new(52.0, 20.0)),
    ] {
        rig.run(SURFACE, |rec| {
            let frame = Widget::new().size((60.0, 20.0));
            rec.node("frame", frame, Layers, |rec| {
                rec.node("w", wrap, WrapStack::col(), |rec| {
                    cell(rec, "a", Size::new(10.0, 14.0));
                    cell(rec, "b", Size::new(10.0, 10.0));
                    let words = TextRun::new("aaaa bbbb cccc", 16.0, TextWrap::Wrap);
                    let narrow = Widget::new().max_size((32.0, f32::INFINITY));
                    rec.text_leaf("text", narrow, words);
                });
            });
        });
        let text = rig.rect("text");
        assert_eq!(text.size, Size::new(32.0, 48.0), "{label}: premise");
        assert_eq!(rig.rect("b").min, second, "{label}");
        assert_eq!(text.min, Vec2::new(want.w - 32.0, 0.0), "{label}");
        assert_eq!(rig.rect("w").size, want, "{label}");
    }
}

/// A box of at most 100 with a padding of 10 has 80 for its lines, so 40 and 45 take one each
/// though the 90 beside them is longer. Its lines end at 10 + 80 = 90, where the 40 starts at 50
/// and the 45 at 45, but for the 90, which overflows from the start edge.
#[test]
fn a_line_longer_than_the_box_overflows_it_from_the_start() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let wrap = Widget::new().padding(10.0);
        outer(rec, |rec| {
            rec.node(
                "w",
                wrap.max_size((100.0, f32::INFINITY)),
                WrapStack::row().justify(Justify::End),
                |rec| {
                    for (id, width) in [("a", 90.0), ("b", 40.0), ("c", 45.0)] {
                        cell(rec, id, Size::new(width, 20.0));
                    }
                },
            );
        });
    });
    let starts = ["a", "b", "c"].map(|id| rig.rect(id).min);
    assert_eq!(
        starts,
        [(10.0, 10.0), (50.0, 30.0), (45.0, 50.0)].map(Vec2::from)
    );
}

/// A child of -10 pulls the 50 after it back to a line of 40, which is then the least the stack
/// takes, all it would like and its size. The 50 is still what its lines break at, so the 40 is
/// enough for it.
#[test]
fn a_line_pulled_back_is_as_long_as_it_measures() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        outer(rec, |rec| {
            rec.node("w", Widget::new(), WrapStack::row(), |rec| {
                let pulls = Widget::new().size((0.0, 20.0));
                rec.leaf("pulls", pulls.margin((-10.0, 0.0, 0.0, 0.0)));
                cell(rec, "b", Size::new(50.0, 20.0));
            });
        });
    });
    for req in [LenReq::MinContent, LenReq::MaxContent] {
        assert_eq!(rig.intrinsic("w", Axis::X, req), 40.0, "{req:?}");
    }
    assert_eq!(rig.rect("w").size, Size::new(40.0, 20.0));
    assert_eq!(rig.rect("b").min, Vec2::new(-10.0, 0.0));
}

/// A line of 60 and 30 with a gap of 10 keeps its measure while its 100 fit, and measures again at
/// the first room under it. Children on two lines measure again in any other room, and one alone in
/// none, as the room is never under its own length.
#[test]
fn a_wrap_holds_while_its_one_line_fits() {
    let pair: &[f32] = &[60.0, 30.0];
    for (extents, from, to, kept) in [
        (pair, 150.0, 200.0, true),
        (pair, 150.0, 100.0, true),
        (pair, 150.0, 99.0, false),
        (pair, 80.0, 81.0, false),
        (&[60.0], 50.0, 40.0, true),
        (&[60.0], 50.0, 200.0, true),
    ] {
        for axis in [Axis::X, Axis::Y] {
            let mut rig = LayoutRig::new();
            for along in [from, to] {
                rig.run(SURFACE, |rec| {
                    let room = axis::compose_size(axis, along, 100.0);
                    rec.node("room", Widget::new().size(room), Layers, |rec| {
                        let wrap = Widget::new().size(SizeSpec::FILL);
                        rec.node("wrap", wrap, WrapStack::along(axis).gap(10.0), |rec| {
                            for (idx, &extent) in extents.iter().enumerate() {
                                cell(
                                    rec,
                                    &format!("{idx}"),
                                    axis::compose_size(axis, extent, 20.0),
                                );
                            }
                        });
                    });
                });
            }
            let wrap = rig.tree(Layer::Main).records.widget_id()[rig.node("wrap").idx()];
            let hits = rig.engine().scratch.counters.cache_hits();
            assert_eq!(hits.contains(&wrap), kept, "{extents:?} {from} to {to}");
        }
    }
}
