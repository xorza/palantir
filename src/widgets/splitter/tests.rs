//! Splitter divider drag: pointer→ratio mapping, clamping at stops, pane re-layout, resize cursor.

use crate::host::harness::Harness;
use crate::host::harness::test_internals::Passes;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::splitter::SplitterTheme;
use crate::ui::frame_report::FrameProcessing;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::splitter::{Seam, Splitter};
use crate::window::cursor_icon::CursorIcon;
use glam::{UVec2, Vec2};

const SURFACE: UVec2 = UVec2::new(500, 300);

fn split_id() -> WidgetId {
    WidgetId::from_hash("split")
}

/// One frame: a 401×100 row splitter at the origin; the 1 px rule leaves a 400 span, seam center at
/// ratio · 400 + 0.5, grab bar 6 px.
///
/// One response per record pass: action input records twice, signals fire on pass A.
fn frame_with(h: &mut Harness, ratio: &mut SplitSize) -> Passes<ValueResponse> {
    h.frame_passes(|ui| {
        Splitter::row(ratio)
            .id(split_id())
            .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
            .min_pane(50.0)
            .show(ui, |_, _| {})
    })
}

#[test]
fn divider_drag_maps_pointer_to_ratio_without_relayout() {
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame_with(&mut h, &mut ratio);
    frame_with(&mut h, &mut ratio);

    // Ratio 0.5: grab bar [197.5, 203.5). Drag 100 px right: pointer 300.5 → first = 300 → 0.75.
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(300.5, 50.0));
    let moved = frame_with(&mut h, &mut ratio);
    assert_eq!(
        ratio,
        SplitSize::Ratio(0.75),
        "pointer 300.5 over span 400 → 0.75, got {ratio:?}"
    );
    // Pass A lays panes out at the pointer; the binding takes the arranged ratio on pass B.
    moved.a().assert_signals(false, false, "pass A");
    moved
        .b()
        .expect("pass B")
        .assert_signals(true, false, "pass B");

    // A later drag movement records once; the caller gets the prior ratio until the next record.
    h.drag_to(Vec2::new(999.0, 50.0));
    let held = frame_with(&mut h, &mut ratio);
    assert_eq!(held.len(), 1);
    assert_eq!(
        ratio,
        SplitSize::Ratio(0.75),
        "model holds the prior arranged ratio for one record, got {ratio:?}"
    );
    held.a()
        .assert_signals(false, false, "the binding did not move this frame");
    let rect = h.layout_rect(split_id().with("first"));
    assert_eq!(
        rect.unwrap().size.w,
        350.0,
        "min_pane(50) stops the current layout at 350 px, got {}",
        rect.unwrap().size.w
    );

    h.drag_to(Vec2::new(998.0, 50.0));
    let caught_up = frame_with(&mut h, &mut ratio);
    assert_eq!(caught_up.len(), 1);
    assert_eq!(
        ratio,
        SplitSize::Ratio(0.875),
        "the next record writes back the arranged 350/400 ratio, got {ratio:?}"
    );
    caught_up.a().assert_signals(true, false, "caught up");

    // Release commits the held ratio.
    h.release(PointerButton::Left);
    let released = frame_with(&mut h, &mut ratio);
    assert_eq!(
        ratio,
        SplitSize::Ratio(0.875),
        "ratio holds after release, got {ratio:?}"
    );
    released
        .a()
        .assert_signals(false, true, "the release commits the held ratio");
    released
        .b()
        .expect("pass B")
        .assert_signals(false, false, "pass B");
    h.hover(Vec2::new(100.0, 50.0));
    let after = frame_with(&mut h, &mut ratio);
    assert_eq!(after.len(), 1);
    after.a().assert_signals(false, false, "after");

    // Double-click (seam at 350.5) resets to the center: layout takes 0.5 on pass A, the binding commits on pass B.
    let seam = Vec2::new(350.5, 50.0);
    h.double_click(seam);
    let reset = frame_with(&mut h, &mut ratio);
    assert_eq!(reset.len(), 2, "premise: a double-click records twice");
    assert_eq!(
        ratio,
        SplitSize::Ratio(0.5),
        "the reset writes the center, got {ratio:?}"
    );
    reset.a().assert_signals(false, false, "the reset's pass A");
    reset
        .b()
        .expect("pass B")
        .assert_signals(true, true, "the reset's pass B");
    let settled = frame_with(&mut h, &mut ratio);
    assert_eq!(settled.len(), 1);
    settled.a().assert_signals(false, false, "settled");
}

/// A press off the seam's center keeps its grab offset: pressed 2 px right of the center at
/// 200.5 and dragged 100 px, the seam moves the 100 px to 300.5, ratio 0.75, where a seam that
/// jumped to the pointer would sit at 302.5, ratio 0.755.
#[test]
fn a_divider_drag_keeps_the_grab_offset() {
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame_with(&mut h, &mut ratio);
    frame_with(&mut h, &mut ratio);
    h.press(Vec2::new(202.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(302.5, 50.0));
    frame_with(&mut h, &mut ratio);
    assert_eq!(ratio, SplitSize::Ratio(0.75));
}

#[test]
fn divider_drag_is_scale_invariant() {
    for scale in [0.5, 1.0, 2.0] {
        let mut h = Harness::mono(UVec2::new(1_000, 400));
        let mut ratio = SplitSize::HALF;
        let frame = |h: &mut Harness, ratio: &mut SplitSize| {
            h.frame(|ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("scaled-split-parent"))
                    .transform(TranslateScale::from_scale(scale))
                    .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                    .show(ui, |ui| {
                        Splitter::row(ratio)
                            .id(split_id())
                            .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                            .min_pane(50.0)
                            .show(ui, |_, _| {});
                    });
            });
        };
        frame(&mut h, &mut ratio);
        frame(&mut h, &mut ratio);

        h.press(split_id().with("divider"), PointerButton::Left);
        // Drag targets along the splitter's x, read before the drag.
        let layout = h.layout_rect(split_id());
        let transform = h.transform(split_id());
        let target = |x: f32| transform.apply_point(layout.unwrap().min + Vec2::new(x, 50.0));
        h.hover(target(300.5));
        frame(&mut h, &mut ratio);

        assert_eq!(
            ratio,
            SplitSize::Ratio(0.75),
            "logical pointer 300.5 over span 400 at {scale}× produced {ratio:?}"
        );

        h.hover(target(380.0));
        frame(&mut h, &mut ratio);
        assert_eq!(
            h.layout_rect(split_id().with("first")).unwrap().size.w,
            350.0,
            "50 px second-pane minimum at {scale}×",
        );

        h.hover(target(381.0));
        frame(&mut h, &mut ratio);
        assert_eq!(
            ratio,
            SplitSize::Ratio(0.875),
            "minimum-pane ratio at {scale}× produced {ratio:?}"
        );
    }
}

#[test]
fn divider_and_pane_stop_together_when_content_is_rigid() {
    for (row, rigid_half, expected_ratio) in [
        (true, SplitHalf::First, 0.45),
        (true, SplitHalf::Second, 0.55),
        (false, SplitHalf::First, 0.45),
        (false, SplitHalf::Second, 0.55),
    ] {
        let mut h = Harness::mono(SURFACE);
        let mut ratio = SplitSize::HALF;
        let frame = |h: &mut Harness, ratio: &mut SplitSize| {
            h.frame_recorded(|ui| {
                let splitter = if row {
                    Splitter::row(ratio)
                } else {
                    Splitter::col(ratio)
                };
                splitter
                    .id(split_id())
                    .size(if row {
                        (Sizing::fixed(401.0), Sizing::fixed(100.0))
                    } else {
                        (Sizing::fixed(100.0), Sizing::fixed(401.0))
                    })
                    .min_pane(50.0)
                    .show(ui, |ui, half| {
                        if half == rigid_half {
                            Block::new()
                                .id(split_id().with("rigid"))
                                .size(if row {
                                    (Sizing::fixed(180.0), Sizing::FILL)
                                } else {
                                    (Sizing::FILL, Sizing::fixed(180.0))
                                })
                                .show(ui);
                        }
                    });
            })
            .processing
        };
        frame(&mut h, &mut ratio);
        frame(&mut h, &mut ratio);

        h.press(
            if row {
                Vec2::new(200.5, 50.0)
            } else {
                Vec2::new(50.0, 200.5)
            },
            PointerButton::Left,
        );
        let activation_main = 210.5;
        h.hover(if row {
            Vec2::new(activation_main, 50.0)
        } else {
            Vec2::new(50.0, activation_main)
        });
        frame(&mut h, &mut ratio);

        let pointer_main = if rigid_half == SplitHalf::First {
            -100.0
        } else {
            500.0
        };
        h.hover(if row {
            Vec2::new(pointer_main, 50.0)
        } else {
            Vec2::new(50.0, pointer_main)
        });
        assert_eq!(
            frame(&mut h, &mut ratio),
            FrameProcessing::SingleLayout,
            "active drag movement must not request a second layout"
        );

        assert_eq!(
            ratio,
            SplitSize::Ratio(0.525),
            "model keeps the prior arranged ratio for one record"
        );
        let shrinking = h.node_for_widget_id(split_id().with(match rigid_half {
            SplitHalf::First => "first",
            SplitHalf::Second => "second",
        }));
        let shrinking_rect = h.ui().arranged_rect(Layer::Main, shrinking);
        assert_eq!(
            if row {
                shrinking_rect.size.w
            } else {
                shrinking_rect.size.h
            },
            180.0,
            "{rigid_half:?} pane stops at its rigid content floor"
        );
        let rigid_rect = h.layout_rect(split_id().with("rigid"));
        assert_eq!(
            if row {
                rigid_rect.unwrap().size.w
            } else {
                rigid_rect.unwrap().size.h
            },
            180.0,
            "rigid content remains laid out"
        );
        let first_rect = h.layout_rect(split_id().with("first"));
        let divider_rect = h
            .rect(split_id().with("divider"))
            .expect("divider arranged");
        let divider_center = if row {
            divider_rect.center().x
        } else {
            divider_rect.center().y
        };
        let first_edge = if row {
            first_rect.unwrap().max().x
        } else {
            first_rect.unwrap().max().y
        };
        assert_eq!(
            divider_center,
            first_edge + 0.5,
            "{rigid_half:?} divider center stays on the arranged pane edge"
        );

        let next_pointer = if rigid_half == SplitHalf::First {
            -101.0
        } else {
            501.0
        };
        h.hover(if row {
            Vec2::new(next_pointer, 50.0)
        } else {
            Vec2::new(50.0, next_pointer)
        });
        assert_eq!(frame(&mut h, &mut ratio), FrameProcessing::SingleLayout);
        assert_eq!(
            ratio,
            SplitSize::Ratio(expected_ratio),
            "{rigid_half:?} next record writes back its content floor"
        );
    }
}

#[test]
fn divider_requests_the_resize_cursor() {
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame_with(&mut h, &mut ratio);
    frame_with(&mut h, &mut ratio);
    assert_eq!(
        h.ui().window_requests().levels.cursor,
        CursorIcon::Default,
        "idle frame keeps the arrow"
    );

    // Hovering the grab bar requests the horizontal-resize cursor.
    h.hover(split_id().with("divider"));
    frame_with(&mut h, &mut ratio);
    assert_eq!(
        h.ui().window_requests().levels.cursor,
        CursorIcon::EwResize,
        "hover shows resize"
    );

    // Mid-drag the cursor holds after the pointer leaves the bar.
    h.press(split_id().with("divider"), PointerButton::Left);
    h.drag_to(Vec2::new(320.0, 50.0));
    frame_with(&mut h, &mut ratio);
    assert_eq!(
        h.ui().window_requests().levels.cursor,
        CursorIcon::EwResize,
        "drag holds resize off-bar"
    );

    // Release over a pane resets the cursor to the arrow.
    h.release(PointerButton::Left);
    h.hover(Vec2::new(50.0, 50.0));
    frame_with(&mut h, &mut ratio);
    assert_eq!(
        h.ui().window_requests().levels.cursor,
        CursorIcon::Default,
        "leave resets to the arrow"
    );

    // A vertical splitter's divider asks for the other axis.
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    let frame = |h: &mut Harness, ratio: &mut SplitSize| {
        h.frame(|ui| {
            Splitter::col(ratio)
                .id(split_id())
                .size((Sizing::fixed(100.0), Sizing::fixed(201.0)))
                .show(ui, |_, _| {});
        });
    };
    frame(&mut h, &mut ratio);
    frame(&mut h, &mut ratio);
    // Free span 200 at ratio 0.5 → grab bar rows [97.5, 103.5).
    h.hover(split_id().with("divider"));
    frame(&mut h, &mut ratio);
    assert_eq!(
        h.ui().window_requests().levels.cursor,
        CursorIcon::NsResize,
        "column split resizes vertically"
    );

    for (grab_thickness, rule_thickness) in [(3.0, 9.0), (6.0, 0.0)] {
        let mut h = Harness::mono(SURFACE);
        let mut ratio = SplitSize::HALF;
        let frame = |h: &mut Harness, ratio: &mut SplitSize| {
            h.frame(|ui| {
                let style = SplitterTheme {
                    grab_thickness,
                    rule_thickness,
                    ..Theme::stock(ColorScheme::Dark).splitter
                };
                Splitter::row(ratio)
                    .id(split_id())
                    .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                    .style(&style)
                    .show(ui, |_, _| {});
            });
        };
        frame(&mut h, &mut ratio);
        frame(&mut h, &mut ratio);

        let first_rect = h.layout_rect(split_id().with("first"));
        let divider_rect = h
            .rect(split_id().with("divider"))
            .expect("divider arranged");
        assert_eq!(divider_rect.size.w, grab_thickness);
        assert_eq!(
            divider_rect.center().x,
            first_rect.unwrap().max().x + rule_thickness * 0.5,
            "grab bar stays centered whether narrower or wider than the rule"
        );
    }
}

/// A splitter disabled mid-drag lets go at once: the divider drops its active fill and the
/// resize cursor, the pointer stops steering, the panes hold the last arranged 0.75, and the
/// release commits nothing.
#[test]
fn a_splitter_disabled_mid_drag_lets_go() {
    let frame = |h: &mut Harness, ratio: &mut SplitSize, disabled: bool| {
        h.frame_passes(|ui| {
            Splitter::row(ratio)
                .id(split_id())
                .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                .disabled(disabled)
                .show(ui, |_, _| {})
        })
    };
    let divider = split_id().with("divider");
    let fill = |h: &Harness| {
        let node = h.node_of(divider).expect("the divider records").node;
        h.ui().tree(Layer::Main).chrome(node).is_some()
    };
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame(&mut h, &mut ratio, false);
    frame(&mut h, &mut ratio, false);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(300.5, 50.0));
    frame(&mut h, &mut ratio, false);
    assert_eq!(ratio, SplitSize::Ratio(0.75));
    assert!(fill(&h), "premise: the live drag paints the divider");

    h.drag_to(Vec2::new(350.5, 50.0));
    let disabled = frame(&mut h, &mut ratio, true);
    assert!(!fill(&h), "a disabled divider paints no drag fill");
    assert_eq!(h.ui().window_requests().levels.cursor, CursorIcon::Default);
    assert_eq!(
        ratio,
        SplitSize::Ratio(0.75),
        "the pointer no longer steers"
    );
    assert_eq!(
        h.layout_rect(split_id().with("first")).unwrap().size.w,
        300.0
    );
    assert_eq!(
        disabled.count_where(|e| e.changed || e.committed),
        0,
        "{disabled:?}"
    );

    h.release(PointerButton::Left);
    let released = frame(&mut h, &mut ratio, true);
    assert_eq!(
        released.count_where(|e| e.changed || e.committed),
        0,
        "no commit: {released:?}"
    );
    assert_eq!(ratio, SplitSize::Ratio(0.75));
}

#[test]
fn a_seam_sizes_the_first_pane_within_the_floors() {
    // Of a 400 span: the first pane asked for, the two floors, and the extent it gets.
    let cases = [
        (200.0, 0.0, 0.0, 200.0),
        (0.0, 0.0, 0.0, 0.0),
        (400.0, 0.0, 0.0, 400.0),
        (-50.0, 0.0, 0.0, 0.0), // past the ends clamps
        (999.0, 0.0, 0.0, 400.0),
        (7.0, 50.0, 0.0, 50.0),    // min_pane floors first
        (392.0, 50.0, 0.0, 350.0), // …and second: 400 − 50
        (7.0, 0.0, 0.25, 100.0),   // min_ratio floors first: 0.25 · 400
        (392.0, 0.0, 0.25, 300.0), // …and second
        (7.0, 150.0, 0.25, 150.0), // the larger floor wins
        (7.0, 20.0, 0.25, 100.0),
        (7.0, 300.0, 0.0, 200.0), // floors that cannot both hold meet at the center
    ];
    for (first, min_pane, min_ratio, want) in cases {
        let seam = Seam {
            first: 0.0,
            span: 400.0,
            min_pane,
            min_ratio,
        };
        let label = format!("{first} of 400, floors {min_pane} and {min_ratio}");
        assert_eq!(
            seam.size_at(SplitSize::HALF, first),
            SplitSize::Ratio(want / 400.0),
            "{label}"
        );
        let fixed = |px| SplitSize::Fixed {
            half: SplitHalf::Second,
            px,
        };
        assert_eq!(
            seam.size_at(fixed(1.0), first),
            fixed(400.0 - want),
            "{label}"
        );
    }
}

/// A splitter's own padding is no part of what its panes share: 421 wide with a padding of 10 and
/// a 1 px rule leaves 400, the panes from 10. `HALF` draws its seam at 210.5, and 10 px of drag
/// make the first pane 210, 210 / 400 = 0.525. `Fixed { Second, 100 }` draws it at 310.5, and 10
/// px to the left make the pane 110. A double-click sets a fixed pane to half of the 400, and End
/// gives the first pane all of it.
#[test]
fn a_padded_splitter_drags_by_the_pointers_travel() {
    use crate::primitives::input::keyboard::key::Key;

    let fixed = |px| SplitSize::Fixed {
        half: SplitHalf::Second,
        px,
    };
    let frame = |h: &mut Harness, size: &mut SplitSize| {
        h.frame(|ui| {
            Splitter::row(size)
                .id(split_id())
                .size((Sizing::fixed(421.0), Sizing::fixed(100.0)))
                .padding(10.0)
                .show(ui, |_, _| {});
        });
        h.layout_rect(split_id().with("first")).unwrap().size.w
    };
    for (start, from, to, first, want) in [
        (
            SplitSize::HALF,
            210.5,
            220.5,
            210.0,
            SplitSize::Ratio(0.525),
        ),
        (fixed(100.0), 310.5, 300.5, 290.0, fixed(110.0)),
    ] {
        let mut h = Harness::mono(SURFACE);
        let mut size = start;
        frame(&mut h, &mut size);
        frame(&mut h, &mut size);
        h.press(Vec2::new(from, 50.0), PointerButton::Left);
        h.drag_to(Vec2::new(to, 50.0));
        // A `Fill` pair splits the span by two rounded shares, so a hair off the whole pixel.
        assert_eq!(frame(&mut h, &mut size).round(), first, "{start:?}");
        h.release(PointerButton::Left);
        frame(&mut h, &mut size);
        assert!(!size.differs(want), "{size:?} != {want:?}");
    }

    let mut h = Harness::mono(SURFACE);
    let mut size = fixed(100.0);
    frame(&mut h, &mut size);
    frame(&mut h, &mut size);
    h.double_click(Vec2::new(310.5, 50.0));
    frame(&mut h, &mut size);
    frame(&mut h, &mut size);
    assert_eq!(size, fixed(200.0), "a reset");
    h.ui_mut().set_focus(split_id().with("divider"));
    h.key(Key::End);
    frame(&mut h, &mut size);
    frame(&mut h, &mut size);
    assert_eq!(size, fixed(0.0), "End");
}

/// A splitter with no extent to share keeps its size through a drag, and the drag goes on from its
/// press once there is one: 100 px of travel from `HALF` of 400 is 300, 0.75.
#[test]
fn a_drag_through_a_collapsed_frame_goes_on_from_its_press() {
    let mut h = Harness::mono(SURFACE);
    let mut size = SplitSize::HALF;
    let frame = |h: &mut Harness, size: &mut SplitSize, width: f32| {
        h.frame(|ui| {
            Splitter::row(size)
                .id(split_id())
                .size((Sizing::fixed(width), Sizing::fixed(100.0)))
                .show(ui, |_, _| {});
        });
    };
    frame(&mut h, &mut size, 401.0);
    frame(&mut h, &mut size, 401.0);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(250.5, 50.0));
    frame(&mut h, &mut size, 401.0);
    for travel in [260.5, 270.5] {
        h.drag_to(Vec2::new(travel, 50.0));
        frame(&mut h, &mut size, 1.0);
    }
    for travel in [280.5, 290.5, 300.5] {
        h.drag_to(Vec2::new(travel, 50.0));
        frame(&mut h, &mut size, 401.0);
    }
    h.release(PointerButton::Left);
    frame(&mut h, &mut size, 401.0);
    assert_eq!(size, SplitSize::Ratio(0.75));
}

/// A ratio sanitizes to a share, centered when not finite; pixels to a length, zero when not one.
#[test]
fn a_split_size_sanitizes_its_number() {
    let ratio = |r| SplitSize::Ratio(r).sanitized();
    assert_eq!(ratio(0.3), SplitSize::Ratio(0.3));
    assert_eq!(ratio(-0.2), SplitSize::Ratio(0.0));
    assert_eq!(ratio(1.5), SplitSize::Ratio(1.0));
    assert_eq!(ratio(f32::NAN), SplitSize::HALF);
    assert_eq!(ratio(f32::INFINITY), SplitSize::HALF);
    let fixed = |px| SplitSize::Fixed {
        half: SplitHalf::Second,
        px,
    };
    assert_eq!(fixed(120.0).sanitized(), fixed(120.0));
    for px in [f32::NAN, f32::INFINITY, -3.0] {
        assert_eq!(fixed(px).sanitized(), fixed(0.0), "{px}");
    }
}

/// A ratio at an end collapses one pane whole, on the axis the splitter lays them along: a
/// 401 px square gives the first pane all 400 px past the 1 px rule, along X across and along Y
/// down, the other axis full.
#[test]
fn endpoint_ratios_collapse_exactly_one_pane() {
    for (ratio, expected) in [(0.0, [0.0, 400.0]), (1.0, [400.0, 0.0])] {
        let mut h = Harness::mono(SURFACE);
        let mut ratio = SplitSize::Ratio(ratio);
        h.frame(|ui| {
            Splitter::row(&mut ratio)
                .id(split_id())
                .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                .show(ui, |_, _| {});
        });
        let first = h.node_for_widget_id(split_id().with("first"));
        let second = h.node_for_widget_id(split_id().with("second"));
        let rects = &h.ui().plane_layout(Layer::Main).rect;
        assert_eq!(
            [rects[first.idx()].size.w, rects[second.idx()].size.w],
            expected,
            "ratio {ratio:?}",
        );
    }

    for (axis, first_size, second_size) in [
        (Axis::X, Vec2::new(400.0, 401.0), Vec2::new(0.0, 401.0)),
        (Axis::Y, Vec2::new(401.0, 400.0), Vec2::new(401.0, 0.0)),
    ] {
        let mut h = Harness::mono(UVec2::new(500, 500));
        let mut ratio = SplitSize::Ratio(1.0);
        h.frame(|ui| {
            Splitter::along(axis, &mut ratio)
                .id(split_id())
                .size((Sizing::fixed(401.0), Sizing::fixed(401.0)))
                .show(ui, |_, _| {});
        });
        let first = h.node_for_widget_id(split_id().with("first"));
        let second = h.node_for_widget_id(split_id().with("second"));
        let rects = &h.ui().plane_layout(Layer::Main).rect;
        let size = |idx: usize| Vec2::new(rects[idx].size.w, rects[idx].size.h);
        assert_eq!(size(first.idx()), first_size, "{axis:?}: first");
        assert_eq!(size(second.idx()), second_size, "{axis:?}: second");
    }
}

/// A focused divider takes the window splitter's keys through the drag's mapping, held by
/// `min_pane`. Seam at `400 r + 0.5`: an arrow moves `r` by 10 / 400 = 0.025, and with Shift ten of
/// those, 0.25; End holds at 1 − 50 / 400 = 0.875; Home at 0.125. A key that moves the seam
/// commits once, and a second End or Home nothing.
#[test]
fn a_focused_divider_moves_by_the_keys_within_the_floors() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::modifiers::Modifiers;

    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame_with(&mut h, &mut ratio);
    frame_with(&mut h, &mut ratio);
    h.ui_mut().set_focus(split_id().with("divider"));
    frame_with(&mut h, &mut ratio);
    for (mods, key, want, moved) in [
        (Modifiers::NONE, Key::ArrowRight, 0.525, true),
        (Modifiers::NONE, Key::ArrowLeft, 0.5, true),
        (Modifiers::NONE, Key::ArrowDown, 0.5, false),
        (Modifiers::NONE, Key::End, 0.875, true),
        (Modifiers::NONE, Key::End, 0.875, false),
        (Modifiers::NONE, Key::Home, 0.125, true),
        (Modifiers::NONE, Key::Home, 0.125, false),
        (Modifiers::SHIFT, Key::ArrowRight, 0.375, true),
    ] {
        h.hold_modifiers(mods);
        h.key(key);
        let first = frame_with(&mut h, &mut ratio);
        let second = frame_with(&mut h, &mut ratio);
        assert!(
            !ratio.differs(SplitSize::Ratio(want)),
            "{key:?}: {ratio:?} != {want}"
        );
        let commits = [&first, &second]
            .iter()
            .map(|passes| passes.count_where(|edges| edges.committed))
            .sum::<usize>();
        assert_eq!(commits, usize::from(moved), "{key:?}: commits");
    }

    // Stacked panes take Up and Down.
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    let frame = |h: &mut Harness, ratio: &mut SplitSize| {
        h.frame(|ui| {
            Splitter::col(ratio)
                .id(split_id())
                .size((Sizing::fixed(100.0), Sizing::fixed(401.0)))
                .show(ui, |_, _| {});
        });
    };
    frame(&mut h, &mut ratio);
    h.ui_mut().set_focus(split_id().with("divider"));
    for key in [Key::ArrowRight, Key::ArrowDown] {
        h.key(key);
        frame(&mut h, &mut ratio);
        frame(&mut h, &mut ratio);
    }
    assert!(
        !ratio.differs(SplitSize::Ratio(0.525)),
        "Down alone moved it: {ratio:?}"
    );
}

/// The builder sets nothing the caller did not: the fill and the clip are defaults `show` lays
/// under the caller's choice, so `authored()` reads only what the caller set.
#[test]
fn a_new_splitter_has_no_authored_size_or_clip() {
    let mut ratio = SplitSize::HALF;
    let splitter = Splitter::row(&mut ratio);
    assert_eq!(splitter.widget.authored().size(), None);
    assert_eq!(splitter.widget.authored().clip(), None);
}

/// A row splitter `width` px wide, 100 tall, its panes floored at 50, split as `size`; the
/// two panes' arranged widths.
fn fixed_frame(h: &mut Harness, size: &mut SplitSize, width: f32) -> [f32; 2] {
    h.frame(|ui| {
        Splitter::row(size)
            .id(split_id())
            .size((Sizing::fixed(width), Sizing::fixed(100.0)))
            .min_pane(50.0)
            .show(ui, |_, _| {});
    });
    ["first", "second"].map(|pane| h.layout_rect(split_id().with(pane)).unwrap().size.w)
}

/// A fixed pane keeps its pixels as the splitter grows, the other pane taking the change; it gives
/// way toward the floor only when the splitter cannot also hold the other pane at it, and keeps
/// its pixels for when it grows back. `Fixed { Second, 150 }`, panes floored at 50, a 1 px rule:
/// - 401 wide, 400 past the rule: 250 and 150.
/// - 601 wide: 450 and 150.
/// - 181 wide, 180 past the rule: the first pane at its 50, the second the 130 left.
/// - 81 wide: both at 50, 20 over.
/// - 401 again: 250 and 150, the binding never moved.
#[test]
fn a_fixed_pane_keeps_its_pixels_and_gives_way_only_to_the_floor() {
    let mut h = Harness::mono(SURFACE);
    let sidebar = SplitSize::Fixed {
        half: SplitHalf::Second,
        px: 150.0,
    };
    let mut size = sidebar;
    for (width, panes) in [
        (401.0, [250.0, 150.0]),
        (601.0, [450.0, 150.0]),
        (181.0, [50.0, 130.0]),
        (81.0, [50.0, 50.0]),
        (401.0, [250.0, 150.0]),
    ] {
        fixed_frame(&mut h, &mut size, width);
        assert_eq!(fixed_frame(&mut h, &mut size, width), panes, "{width}");
        assert_eq!(size, sidebar, "{width}: a resize writes nothing back");
    }
    let mut first = SplitSize::Fixed {
        half: SplitHalf::First,
        px: 150.0,
    };
    fixed_frame(&mut h, &mut first, 601.0);
    assert_eq!(
        fixed_frame(&mut h, &mut first, 601.0),
        [150.0, 450.0],
        "the first half keeps it too"
    );
}

/// A drag keeps a fixed split fixed: the seam of `Fixed { Second, 150 }` in a 401 px splitter sits
/// at 250.5; dragged 100 px left to 150.5, the second pane reads 400 − 150 = 250 and the binding
/// takes `Fixed { Second, 250 }` on the next record, committed on the release. A double-click sets
/// it to half the 400 px span.
#[test]
fn a_drag_and_a_reset_keep_a_fixed_split_fixed() {
    let mut h = Harness::mono(SURFACE);
    let mut size = SplitSize::Fixed {
        half: SplitHalf::Second,
        px: 150.0,
    };
    fixed_frame(&mut h, &mut size, 401.0);
    fixed_frame(&mut h, &mut size, 401.0);
    h.press(Vec2::new(250.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(150.5, 50.0));
    assert_eq!(fixed_frame(&mut h, &mut size, 401.0), [150.0, 250.0]);
    h.release(PointerButton::Left);
    fixed_frame(&mut h, &mut size, 401.0);
    assert_eq!(
        size,
        SplitSize::Fixed {
            half: SplitHalf::Second,
            px: 250.0,
        }
    );

    h.hover(Vec2::new(10.0, 50.0));
    fixed_frame(&mut h, &mut size, 401.0);
    h.double_click(Vec2::new(150.5, 50.0));
    fixed_frame(&mut h, &mut size, 401.0);
    fixed_frame(&mut h, &mut size, 401.0);
    assert_eq!(
        size,
        SplitSize::Fixed {
            half: SplitHalf::Second,
            px: 200.0,
        }
    );
}

/// A divider drag that loses the surface's focus commits the seam where it got to: 100 px of the
/// 400 px split, once.
#[test]
fn a_divider_drag_cut_off_commits() {
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame_with(&mut h, &mut ratio);
    frame_with(&mut h, &mut ratio);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.hover(Vec2::new(300.5, 50.0));
    let held = frame_with(&mut h, &mut ratio).count_where(|e| e.committed);
    h.on_input(InputEvent::SurfaceFocusLost);
    let cut = frame_with(&mut h, &mut ratio).count_where(|e| e.committed);
    assert_eq!((ratio, held, cut), (SplitSize::Ratio(0.75), 0, 1));
}

/// A gesture that ends where it began commits nothing: the seam dragged 100 px out and back, and a
/// double-click on a split already at half.
#[test]
fn a_gesture_back_to_its_start_commits_nothing() {
    let mut h = Harness::mono(SURFACE);
    let mut ratio = SplitSize::HALF;
    frame_with(&mut h, &mut ratio);
    frame_with(&mut h, &mut ratio);
    let mut commits = 0;
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    for x in [300.5, 250.5, 200.5] {
        h.hover(Vec2::new(x, 50.0));
        commits += frame_with(&mut h, &mut ratio).count_where(|e| e.committed);
        if x == 300.5 {
            assert_eq!(ratio, SplitSize::Ratio(0.75), "premise: the drag moved it");
        }
    }
    h.release(PointerButton::Left);
    for _ in 0..2 {
        commits += frame_with(&mut h, &mut ratio).count_where(|e| e.committed);
    }
    assert_eq!((ratio, commits), (SplitSize::HALF, 0), "out and back");

    h.double_click(Vec2::new(200.5, 50.0));
    for _ in 0..3 {
        commits += frame_with(&mut h, &mut ratio).count_where(|e| e.committed);
    }
    assert_eq!((ratio, commits), (SplitSize::HALF, 0), "a reset at half");
}

/// A seam a content floor holds moves from where it is drawn, not from where the bound size would
/// put it. A rigid 300 px first pane in 1001 px draws `Ratio(0.1)` at 300.5: 50 px of drag make it
/// 350 of 1000, and a key step 310. In 401 px it draws `Fixed { Second, 150 }` at 300.5 as well,
/// the fixed pane at the 100 px left, and 50 px of drag leave that pane 50.
#[test]
fn a_seam_held_by_content_moves_from_where_it_is_drawn() {
    use crate::primitives::input::keyboard::key::Key;

    let fixed = |px| SplitSize::Fixed {
        half: SplitHalf::Second,
        px,
    };
    for (start, width, key, first, want) in [
        (
            SplitSize::Ratio(0.1),
            1001.0,
            false,
            350.0,
            SplitSize::Ratio(0.35),
        ),
        (
            SplitSize::Ratio(0.1),
            1001.0,
            true,
            310.0,
            SplitSize::Ratio(0.31),
        ),
        (fixed(150.0), 401.0, false, 350.0, fixed(50.0)),
    ] {
        let label = format!("{start:?}, key {key}");
        let mut h = Harness::mono(UVec2::new(1100, 200));
        let mut size = start;
        let frame = |h: &mut Harness, size: &mut SplitSize| {
            h.frame(|ui| {
                Splitter::row(size)
                    .id(split_id())
                    .size((Sizing::fixed(width), Sizing::fixed(100.0)))
                    .show(ui, |ui, half| {
                        if half == SplitHalf::First {
                            Block::new()
                                .id(split_id().with("rigid"))
                                .size((Sizing::fixed(300.0), Sizing::FILL))
                                .show(ui);
                        }
                    });
            });
            h.layout_rect(split_id().with("first")).unwrap().size.w
        };
        frame(&mut h, &mut size);
        assert_eq!(frame(&mut h, &mut size), 300.0, "{label}: premise");
        if key {
            h.ui_mut().set_focus(split_id().with("divider"));
            h.key(Key::ArrowRight);
        } else {
            h.press(Vec2::new(300.5, 50.0), PointerButton::Left);
            h.drag_to(Vec2::new(350.5, 50.0));
        }
        assert_eq!(frame(&mut h, &mut size), first, "{label}");
        frame(&mut h, &mut size);
        assert!(!size.differs(want), "{label}: {size:?} != {want:?}");
    }
}

/// A drag whose splitter was disabled is over: enabled again under the held press, the seam stays
/// at the 300 of 400 the drag had moved it to.
#[test]
fn a_drag_does_not_come_back_with_the_splitter() {
    let mut h = Harness::mono(SURFACE);
    let mut size = SplitSize::HALF;
    let mut frame = |h: &mut Harness, disabled: bool| {
        h.frame(|ui| {
            Splitter::row(&mut size)
                .id(split_id())
                .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                .disabled(disabled)
                .show(ui, |_, _| {});
        });
        size
    };
    frame(&mut h, false);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(300.5, 50.0));
    frame(&mut h, false);
    for disabled in [true, true, false, false, false] {
        frame(&mut h, disabled);
    }
    assert_eq!(frame(&mut h, false), SplitSize::Ratio(0.75));
}
