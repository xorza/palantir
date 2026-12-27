//! Splitter divider drag: pointer→ratio mapping, clamping at stops, pane re-layout, resize cursor.

use glam::{UVec2, Vec2};

use crate::common::content_hash::ContentHash;
use crate::host::harness::Harness;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::splitter::SplitterTheme;
use crate::ui::edit::Edit;
use crate::ui::edit::Edit::{Changed, Committed};
use crate::ui::edit::test_internals::Given;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::splitter::{Seam, SeamFloors, Splitter};
use crate::window::cursor_icon::CursorIcon;

const SURFACE: UVec2 = UVec2::new(500, 300);

fn split_id() -> WidgetId {
    WidgetId::from_hash("split")
}

type Splits = Harness<Edit<SplitSize>>;

/// One frame of the splitter `build` makes, with nothing in its panes, whose app takes each change.
fn frame_of(
    h: &mut Splits,
    size: &mut SplitSize,
    build: impl Fn(SplitSize) -> Splitter<'static>,
) -> Given<SplitSize> {
    h.frame_live(size, |ui, &size| {
        build(size)
            .id(split_id())
            .show(ui, |_, _| {})
            .on_event(ui, |edit| *edit);
    })
}

/// 401×100 at the origin, panes floored at 50; the 1 px rule leaves a 400 span, seam center at
/// ratio · 400 + 0.5, grab bar 6 px.
fn floored_row(size: SplitSize) -> Splitter<'static> {
    Splitter::row(size)
        .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
        .min_pane(50.0)
}

fn frame(h: &mut Splits, size: &mut SplitSize) -> Vec<Edit<SplitSize>> {
    frame_of(h, size, floored_row).0
}

fn started(size: &mut SplitSize) -> Splits {
    let mut h = Harness::acting(SURFACE);
    frame(&mut h, size);
    h
}

fn first_width(h: &Splits) -> f32 {
    h.layout_rect(split_id().with("first")).unwrap().size.w
}

const fn ratio(share: f32) -> SplitSize {
    SplitSize::Ratio(share)
}

const fn second_fixed(px: f32) -> SplitSize {
    SplitSize::Fixed {
        half: SplitHalf::Second,
        px,
    }
}

/// The size a drag reaches is the app's, and the panes', in the frame of its step: 100 px right of
/// the seam at 200.5 make the first pane 300 of 400, 0.75, and a pointer past the end the 350 that
/// leave the other its floor, 0.875. The release commits the last; a double click at the seam, now
/// at
/// 350.5, is a change to the center and its commit.
#[test]
fn a_divider_drag_moves_the_size_in_its_own_frame() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    assert_eq!(frame(&mut h, &mut size), [], "the press");
    for (x, first, at) in [(300.5, 300.0, 0.75), (999.0, 350.0, 0.875)] {
        h.drag_to(Vec2::new(x, 50.0));
        assert_eq!(frame(&mut h, &mut size), [Changed(ratio(at))], "{x}");
        assert_eq!((size, first_width(&h)), (ratio(at), first), "{x}");
    }
    h.drag_to(Vec2::new(998.0, 50.0));
    assert_eq!(frame(&mut h, &mut size), [], "still past the end");
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &mut size), [Committed(ratio(0.875))]);
    h.hover(Vec2::new(100.0, 50.0));
    assert_eq!(frame(&mut h, &mut size), [], "after it");

    h.double_click(Vec2::new(350.5, 50.0));
    assert_eq!(
        frame(&mut h, &mut size),
        [Changed(SplitSize::HALF), Committed(SplitSize::HALF)]
    );
    assert_eq!((size, first_width(&h)), (SplitSize::HALF, 200.0));
}

/// The splitter shows where a drag got to though the app takes the commit alone, and the app's own
/// size once it is disabled under the drag.
#[test]
fn a_live_drag_shows_the_size_it_reached() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    let mut held = |h: &mut Splits, disabled: bool| {
        h.frame_deferred(&mut size, |ui, &size| {
            floored_row(size)
                .id(split_id())
                .disabled(disabled)
                .show(ui, |_, _| {})
                .on_event(ui, |edit| *edit);
        });
        (size, first_width(h))
    };
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(300.5, 50.0));
    assert_eq!(held(&mut h, false), (SplitSize::HALF, 300.0));
    assert_eq!(held(&mut h, false), (SplitSize::HALF, 300.0), "held still");
    assert_eq!(held(&mut h, true), (SplitSize::HALF, 200.0), "disabled");
}

/// A press off the seam's center keeps its grab offset: pressed 2 px right of the center at
/// 200.5 and dragged 100 px, the seam moves the 100 px to 300.5, ratio 0.75, where a seam that
/// jumped to the pointer would sit at 302.5, ratio 0.755.
#[test]
fn a_divider_drag_keeps_the_grab_offset() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    h.press(Vec2::new(202.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(302.5, 50.0));
    assert_eq!(frame(&mut h, &mut size), [Changed(ratio(0.75))]);
}

#[test]
fn divider_drag_is_scale_invariant() {
    for scale in [0.5, 1.0, 2.0] {
        let mut h = Harness::acting(UVec2::new(1_000, 400));
        let mut size = SplitSize::HALF;
        let frame = |h: &mut Splits, size: &mut SplitSize| {
            h.frame_live(size, |ui, &size| {
                Panel::zstack()
                    .id(WidgetId::from_hash("scaled-split-parent"))
                    .transform(TranslateScale::from_scale(scale))
                    .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                    .show(ui, |ui| {
                        floored_row(size)
                            .id(split_id())
                            .show(ui, |_, _| {})
                            .on_event(ui, |edit| *edit);
                    });
            });
        };
        frame(&mut h, &mut size);
        h.press(split_id().with("divider"), PointerButton::Left);
        // Drag targets along the splitter's x, read before the drag.
        let layout = h.layout_rect(split_id());
        let transform = h.transform(split_id());
        let target = |x: f32| transform.apply_point(layout.unwrap().min + Vec2::new(x, 50.0));
        for (x, want) in [(300.5, 0.75), (380.0, 0.875)] {
            h.hover(target(x));
            frame(&mut h, &mut size);
            assert_eq!(size, ratio(want), "to {x} at {scale}x");
        }
        assert_eq!(first_width(&h), 350.0, "the second pane's 50 at {scale}x");
    }
}

/// A pane's content holds the divider where it holds the pane, in the frame of the drag, on either
/// axis: a rigid 180 px of 400 stop the first pane at 180, 0.45, and the second at 220, 0.55.
#[test]
fn divider_and_pane_stop_together_when_content_is_rigid() {
    for (axis, rigid_half, want) in [
        (Axis::X, SplitHalf::First, 0.45),
        (Axis::X, SplitHalf::Second, 0.55),
        (Axis::Y, SplitHalf::First, 0.45),
        (Axis::Y, SplitHalf::Second, 0.55),
    ] {
        let label = format!("{axis:?} {rigid_half:?}");
        let along = |main: f32| axis.compose_point(main, 50.0);
        let extent = |main: Sizing, cross: Sizing| match axis {
            Axis::X => (main, cross),
            Axis::Y => (cross, main),
        };
        let mut h = Harness::acting(SURFACE.with_y(500));
        let mut size = SplitSize::HALF;
        let frame = |h: &mut Splits, size: &mut SplitSize| {
            h.frame_live(size, |ui, &size| {
                Splitter::along(axis, size)
                    .id(split_id())
                    .size(extent(Sizing::fixed(401.0), Sizing::fixed(100.0)))
                    .min_pane(50.0)
                    .show(ui, |ui, half| {
                        if half == rigid_half {
                            Block::new()
                                .id(split_id().with("rigid"))
                                .size(extent(Sizing::fixed(180.0), Sizing::FILL))
                                .show(ui);
                        }
                    })
                    .on_event(ui, |edit| *edit);
            })
            .0
        };
        frame(&mut h, &mut size);
        h.press(along(200.5), PointerButton::Left);
        let past = match rigid_half {
            SplitHalf::First => -100.0,
            SplitHalf::Second => 500.0,
        };
        h.hover(along(past));
        assert_eq!(frame(&mut h, &mut size), [Changed(ratio(want))], "{label}");
        let main_of = |id: WidgetId| axis.main(h.layout_rect(id).unwrap().size);
        let shrinking = match rigid_half {
            SplitHalf::First => "first",
            SplitHalf::Second => "second",
        };
        assert_eq!(main_of(split_id().with(shrinking)), 180.0, "{label}");
        assert_eq!(main_of(split_id().with("rigid")), 180.0, "{label}");
        let divider = h.rect(split_id().with("divider")).unwrap();
        assert_eq!(
            axis.main_v(divider.center()),
            want * 400.0 + 0.5,
            "{label}: the divider stands on the pane's edge"
        );
        h.hover(along(past * 1.1));
        assert_eq!(frame(&mut h, &mut size), [], "{label}: further out");
    }
}

#[test]
fn divider_requests_the_resize_cursor() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    assert_eq!(h.ui().cursor(), CursorIcon::Default, "idle");

    h.hover(split_id().with("divider"));
    frame(&mut h, &mut size);
    assert_eq!(h.ui().cursor(), CursorIcon::EwResize, "over the grab bar");

    h.press(split_id().with("divider"), PointerButton::Left);
    h.drag_to(Vec2::new(320.0, 50.0));
    frame(&mut h, &mut size);
    assert_eq!(h.ui().cursor(), CursorIcon::EwResize, "a drag off the bar");

    h.release(PointerButton::Left);
    h.hover(Vec2::new(50.0, 50.0));
    frame(&mut h, &mut size);
    assert_eq!(h.ui().cursor(), CursorIcon::Default, "let go over a pane");

    // A vertical splitter's divider asks for the other axis.
    let mut h = Harness::acting(SURFACE);
    let mut size = SplitSize::HALF;
    let column = |size| Splitter::col(size).size((Sizing::fixed(100.0), Sizing::fixed(201.0)));
    frame_of(&mut h, &mut size, column);
    h.hover(split_id().with("divider"));
    frame_of(&mut h, &mut size, column);
    assert_eq!(h.ui().cursor(), CursorIcon::NsResize, "a column");

    for (grab_thickness, rule_thickness) in [(3.0, 9.0), (6.0, 0.0)] {
        let style = SplitterTheme {
            grab_thickness,
            rule_thickness,
            ..Theme::stock(ColorScheme::Dark).splitter
        };
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Splitter::row(SplitSize::HALF)
                .id(split_id())
                .size((Sizing::fixed(401.0), Sizing::fixed(100.0)))
                .style(&style)
                .show(ui, |_, _| {});
        });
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
/// resize cursor, the pointer stops steering, the panes hold the 0.75 the app has, and the
/// release commits nothing. Enabled again under the held press, the drag is over.
#[test]
fn a_splitter_disabled_mid_drag_lets_go() {
    let frame = |h: &mut Splits, size: &mut SplitSize, disabled: bool| {
        frame_of(h, size, |size| floored_row(size).disabled(disabled)).0
    };
    let fill = |h: &Splits| {
        let divider = h.node_of(split_id().with("divider"));
        let node = divider.expect("the divider records").node;
        h.ui().tree(Layer::Main).chrome(node).is_some()
    };
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(300.5, 50.0));
    frame(&mut h, &mut size, false);
    assert_eq!(size, ratio(0.75));
    assert!(fill(&h), "premise: the live drag paints the divider");

    assert_eq!(frame(&mut h, &mut size, true), []);
    assert!(!fill(&h), "a disabled divider paints no drag fill");
    assert_eq!(h.ui().cursor(), CursorIcon::Default);
    h.drag_to(Vec2::new(350.5, 50.0));
    assert_eq!(frame(&mut h, &mut size, true), [], "the pointer moved on");
    assert_eq!((size, first_width(&h)), (ratio(0.75), 300.0));

    for disabled in [false, false] {
        assert_eq!(frame(&mut h, &mut size, disabled), [], "enabled again");
    }
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &mut size, false), [], "the release");
    assert_eq!((size, first_width(&h)), (ratio(0.75), 300.0));
}

/// Of a 400 span, floors as a length and a share, the panes' content, and the first pane asked for:
/// what a ratio gives it, what a fixed second pane does, and what a fixed first.
#[test]
fn a_seam_sizes_the_first_pane_within_the_floors() {
    let first_fixed = |px| SplitSize::Fixed {
        half: SplitHalf::First,
        px,
    };
    let none = [0.0, 0.0];
    for (first, pane, share, content, want) in [
        (200.0, 0.0, 0.0, none, [200.0; 3]),
        (0.0, 0.0, 0.0, none, [0.0; 3]),
        (400.0, 0.0, 0.0, none, [400.0; 3]),
        // Past the ends.
        (-50.0, 0.0, 0.0, none, [0.0; 3]),
        (999.0, 0.0, 0.0, none, [400.0; 3]),
        // The length floors the first pane, and the second: 400 - 50.
        (7.0, 50.0, 0.0, none, [50.0; 3]),
        (392.0, 50.0, 0.0, none, [350.0; 3]),
        // So does the share, 0.25 · 400, and the larger of the two wins.
        (7.0, 0.0, 0.25, none, [100.0; 3]),
        (392.0, 0.0, 0.25, none, [300.0; 3]),
        (7.0, 150.0, 0.25, none, [150.0; 3]),
        (7.0, 20.0, 0.25, none, [100.0; 3]),
        // Floors that cannot both hold meet at the center.
        (7.0, 300.0, 0.0, none, [200.0; 3]),
        // The content of a pane the layout grows around it; a fixed one goes under its own.
        (7.0, 50.0, 0.0, [180.0, 0.0], [180.0, 180.0, 50.0]),
        (392.0, 50.0, 0.0, [0.0, 180.0], [220.0, 350.0, 220.0]),
        // Content wins over floors that meet at the center.
        (7.0, 300.0, 0.0, [250.0, 20.0], [250.0, 250.0, 200.0]),
    ] {
        let seam = Seam {
            first: 0.0,
            span: 400.0,
            floors: SeamFloors { pane, ratio: share },
            content,
        };
        assert_eq!(
            [
                seam.size_at(SplitSize::HALF, first),
                seam.size_at(second_fixed(1.0), first),
                seam.size_at(first_fixed(1.0), first),
            ],
            [
                ratio(want[0] / 400.0),
                second_fixed(400.0 - want[1]),
                first_fixed(want[2]),
            ],
            "{first} of 400, floors {pane} and {share}, content {content:?}"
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
    let padded = |size| {
        Splitter::row(size)
            .size((Sizing::fixed(421.0), Sizing::fixed(100.0)))
            .padding(10.0)
    };
    for (start, from, to, first, want) in [
        (SplitSize::HALF, 210.5, 220.5, 210.0, ratio(0.525)),
        (
            second_fixed(100.0),
            310.5,
            300.5,
            290.0,
            second_fixed(110.0),
        ),
    ] {
        let mut h = Harness::acting(SURFACE);
        let mut size = start;
        frame_of(&mut h, &mut size, padded);
        h.press(Vec2::new(from, 50.0), PointerButton::Left);
        h.drag_to(Vec2::new(to, 50.0));
        frame_of(&mut h, &mut size, padded);
        // A `Fill` pair splits the span by two rounded shares, so a hair off the whole pixel.
        assert_eq!(first_width(&h).round(), first, "{start:?}");
        assert!(!size.differs(want), "{size:?} != {want:?}");
    }

    let mut h = Harness::acting(SURFACE);
    let mut size = second_fixed(100.0);
    frame_of(&mut h, &mut size, padded);
    h.double_click(Vec2::new(310.5, 50.0));
    frame_of(&mut h, &mut size, padded);
    assert_eq!(size, second_fixed(200.0), "a reset");
    h.command(|commands| commands.focus(split_id().with("divider")));
    h.key(Key::End);
    frame_of(&mut h, &mut size, padded);
    assert_eq!(size, second_fixed(0.0), "End");
}

/// A splitter with no extent to share keeps its size through a drag, and the drag goes on from its
/// press once there is one: 100 px of travel from `HALF` of 400 is 300, 0.75. One let go over such
/// a frame commits what it had reached, and shows the app's size after it.
#[test]
fn a_drag_through_a_collapsed_frame_goes_on_from_its_press() {
    let wide = |size| Splitter::row(size).size((Sizing::fixed(401.0), Sizing::fixed(100.0)));
    let collapsed = |size| Splitter::row(size).size((Sizing::fixed(1.0), Sizing::fixed(100.0)));
    let drag = |h: &mut Splits, size: &mut SplitSize| {
        frame_of(h, size, wide);
        h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
        h.drag_to(Vec2::new(250.5, 50.0));
        frame_of(h, size, wide);
        for travel in [260.5, 270.5] {
            h.drag_to(Vec2::new(travel, 50.0));
            frame_of(h, size, collapsed);
        }
    };
    let mut h = Harness::acting(SURFACE);
    let mut size = SplitSize::HALF;
    drag(&mut h, &mut size);
    for travel in [280.5, 290.5, 300.5] {
        h.drag_to(Vec2::new(travel, 50.0));
        frame_of(&mut h, &mut size, wide);
    }
    assert_eq!(size, ratio(0.75));
    h.release(PointerButton::Left);
    assert_eq!(
        frame_of(&mut h, &mut size, wide).0,
        [Committed(ratio(0.75))]
    );

    let mut h = Harness::acting(SURFACE);
    let mut size = SplitSize::HALF;
    drag(&mut h, &mut size);
    let reached = size;
    h.release(PointerButton::Left);
    assert_eq!(
        frame_of(&mut h, &mut size, collapsed).0,
        [Committed(reached)]
    );
    size = SplitSize::HALF;
    frame_of(&mut h, &mut size, wide);
    assert_eq!(first_width(&h), 200.0, "the drag is over");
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
    assert_eq!(second_fixed(120.0).sanitized(), second_fixed(120.0));
    for px in [f32::NAN, f32::INFINITY, -3.0] {
        assert_eq!(second_fixed(px).sanitized(), second_fixed(0.0), "{px}");
    }
}

/// A ratio at an end collapses one pane whole, on the axis the splitter lays them along: a
/// 401 px square gives the first pane all 400 px past the 1 px rule, along X across and along Y
/// down, the other axis full.
#[test]
fn endpoint_ratios_collapse_exactly_one_pane() {
    for (ratio, expected) in [(0.0, [0.0, 400.0]), (1.0, [400.0, 0.0])] {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Splitter::row(SplitSize::Ratio(ratio))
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
            "ratio {ratio}",
        );
    }

    for (axis, first_size, second_size) in [
        (Axis::X, Vec2::new(400.0, 401.0), Vec2::new(0.0, 401.0)),
        (Axis::Y, Vec2::new(401.0, 400.0), Vec2::new(401.0, 0.0)),
    ] {
        let mut h = Harness::mono(UVec2::new(500, 500));
        h.frame(|ui| {
            Splitter::along(axis, SplitSize::Ratio(1.0))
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
/// those, 0.25; End holds at 1 - 50 / 400 = 0.875; Home at 0.125. A key that moves the seam is a
/// change and its commit, in the frame of the press, and a second End or Home nothing.
#[test]
fn a_focused_divider_moves_by_the_keys_within_the_floors() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    h.command(|commands| commands.focus(split_id().with("divider")));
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
        let given = frame_of(&mut h, &mut size, floored_row);
        given.assert_signals(moved, moved, &format!("{key:?}"));
        assert!(!size.differs(ratio(want)), "{key:?}: {size:?} != {want}");
    }
    // Presses of one frame add up, 10 px each from 0.375.
    h.hold_modifiers(Modifiers::NONE);
    for key in [
        Key::ArrowRight,
        Key::ArrowRight,
        Key::ArrowLeft,
        Key::ArrowRight,
    ] {
        h.key(key);
    }
    frame(&mut h, &mut size);
    assert!(!size.differs(ratio(0.425)), "{size:?}");

    // Stacked panes take Up and Down.
    let column = |size| Splitter::col(size).size((Sizing::fixed(100.0), Sizing::fixed(401.0)));
    let mut h = Harness::acting(SURFACE);
    let mut size = SplitSize::HALF;
    frame_of(&mut h, &mut size, column);
    h.command(|commands| commands.focus(split_id().with("divider")));
    for (key, want) in [(Key::ArrowRight, 0.5), (Key::ArrowDown, 0.525)] {
        h.key(key);
        frame_of(&mut h, &mut size, column);
        assert!(!size.differs(ratio(want)), "{key:?}: {size:?}");
    }
}

/// The builder sets nothing the caller did not: the fill and the clip are defaults `show` lays
/// under the caller's choice, so `authored()` reads only what the caller set.
#[test]
fn a_new_splitter_has_no_authored_size_or_clip() {
    let splitter = Splitter::row(SplitSize::HALF);
    assert_eq!(splitter.widget.authored().size(), None);
    assert_eq!(splitter.widget.authored().clip(), None);
}

/// A row splitter `width` px wide, 100 tall, its panes floored at 50, split as `size`; the
/// two panes' arranged widths.
fn fixed_frame(h: &mut Splits, size: &mut SplitSize, width: f32) -> [f32; 2] {
    frame_of(h, size, |size| {
        floored_row(size).size((Sizing::fixed(width), Sizing::fixed(100.0)))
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
/// - 401 again: 250 and 150, the size never moved.
#[test]
fn a_fixed_pane_keeps_its_pixels_and_gives_way_only_to_the_floor() {
    let mut h = Harness::acting(SURFACE);
    let mut size = second_fixed(150.0);
    for (width, panes) in [
        (401.0, [250.0, 150.0]),
        (601.0, [450.0, 150.0]),
        (181.0, [50.0, 130.0]),
        (81.0, [50.0, 50.0]),
        (401.0, [250.0, 150.0]),
    ] {
        assert_eq!(fixed_frame(&mut h, &mut size, width), panes, "{width}");
        assert_eq!(size, second_fixed(150.0), "{width}: a resize edits nothing");
    }
    let mut first = SplitSize::Fixed {
        half: SplitHalf::First,
        px: 150.0,
    };
    assert_eq!(
        fixed_frame(&mut h, &mut first, 601.0),
        [150.0, 450.0],
        "the first half keeps it too"
    );
}

/// A drag keeps a fixed split fixed: the seam of `Fixed { Second, 150 }` in a 401 px splitter sits
/// at 250.5; dragged 100 px left to 150.5, the second pane reads 400 - 150 = 250. A double-click
/// sets it to half the 400 px span.
#[test]
fn a_drag_and_a_reset_keep_a_fixed_split_fixed() {
    let mut size = second_fixed(150.0);
    let mut h = started(&mut size);
    h.press(Vec2::new(250.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(150.5, 50.0));
    assert_eq!(frame(&mut h, &mut size), [Changed(second_fixed(250.0))]);
    assert_eq!(first_width(&h), 150.0);
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &mut size), [Committed(second_fixed(250.0))]);

    h.hover(Vec2::new(10.0, 50.0));
    frame(&mut h, &mut size);
    h.double_click(Vec2::new(150.5, 50.0));
    frame(&mut h, &mut size);
    assert_eq!(size, second_fixed(200.0));
}

/// A divider drag that loses the surface's focus commits the seam where it got to: 100 px of the
/// 400 px split, once.
#[test]
fn a_divider_drag_cut_off_commits() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.hover(Vec2::new(300.5, 50.0));
    assert_eq!(frame(&mut h, &mut size), [Changed(ratio(0.75))]);
    h.on_input(InputEvent::SurfaceFocusLost);
    assert_eq!(frame(&mut h, &mut size), [Committed(ratio(0.75))]);
}

/// A gesture that ends where it began commits nothing: the seam dragged 100 px out and back, and a
/// double-click on a split already at half.
#[test]
fn a_gesture_back_to_its_start_commits_nothing() {
    let mut size = SplitSize::HALF;
    let mut h = started(&mut size);
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    for (x, at) in [(300.5, 0.75), (250.5, 0.625), (200.5, 0.5)] {
        h.hover(Vec2::new(x, 50.0));
        assert_eq!(frame(&mut h, &mut size), [Changed(ratio(at))], "{x}");
    }
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &mut size), [], "out and back");
    h.double_click(Vec2::new(200.5, 50.0));
    assert_eq!(frame(&mut h, &mut size), [], "a reset at half");
}

/// A drag that began on one split does not go on for another under the same ids: named anew, the
/// splitter shows and keeps that one's size.
#[test]
fn a_drag_ends_with_the_split_it_began_on() {
    let named = |name: u8| move |size| floored_row(size).split_key(ContentHash::of(name));
    let mut h = Harness::acting(SURFACE);
    let mut size = SplitSize::HALF;
    frame_of(&mut h, &mut size, named(1));
    h.press(Vec2::new(200.5, 50.0), PointerButton::Left);
    h.drag_to(Vec2::new(300.5, 50.0));
    frame_of(&mut h, &mut size, named(1));
    assert_eq!(size, ratio(0.75), "premise");
    let mut other = ratio(0.25);
    frame_of(&mut h, &mut other, named(2));
    assert_eq!(first_width(&h), 100.0);
    h.drag_to(Vec2::new(350.5, 50.0));
    assert_eq!(frame_of(&mut h, &mut other, named(2)).0, [], "a step");
    h.release(PointerButton::Left);
    assert_eq!(frame_of(&mut h, &mut other, named(2)).0, [], "the end");
}

/// A seam a content floor holds moves from where it is drawn, not from where the app's size would
/// put it. A rigid 300 px first pane in 1001 px draws `Ratio(0.1)` at 300.5: 50 px of drag make it
/// 350 of 1000, and a key step 310. In 401 px it draws `Fixed { Second, 150 }` at 300.5 as well,
/// the fixed pane at the 100 px left, and 50 px of drag leave that pane 50.
#[test]
fn a_seam_held_by_content_moves_from_where_it_is_drawn() {
    for (start, width, key, first, want) in [
        (ratio(0.1), 1001.0, false, 350.0, ratio(0.35)),
        (ratio(0.1), 1001.0, true, 310.0, ratio(0.31)),
        (second_fixed(150.0), 401.0, false, 350.0, second_fixed(50.0)),
    ] {
        let label = format!("{start:?}, key {key}");
        let mut h = Harness::acting(UVec2::new(1100, 200));
        let mut size = start;
        let frame = |h: &mut Splits, size: &mut SplitSize| {
            h.frame_live(size, |ui, &size| {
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
                    })
                    .on_event(ui, |edit| *edit);
            });
            first_width(h)
        };
        assert_eq!(frame(&mut h, &mut size), 300.0, "{label}: premise");
        if key {
            h.command(|commands| commands.focus(split_id().with("divider")));
            h.key(Key::ArrowRight);
        } else {
            h.press(Vec2::new(300.5, 50.0), PointerButton::Left);
            h.drag_to(Vec2::new(350.5, 50.0));
        }
        assert_eq!(frame(&mut h, &mut size), first, "{label}");
        assert!(!size.differs(want), "{label}: {size:?} != {want:?}");
    }
}
