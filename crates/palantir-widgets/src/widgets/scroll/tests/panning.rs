//! What moves the offset, and where it is clamped.

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use glam::{BVec2, UVec2, Vec2};
use palantir_core::widget::{HandlerCtx, On, Widget, WidgetInput, WidgetLayout};
use palantir_core::{Axis, KeyFilter, Layers, Recording as _, Response, Sense};
use std::convert::Infallible;

use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::bars::BarMode;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::scroll::tests::support::{
    SURFACE, build, driven, fixed_block, read_state, scroll_content, scroll_viewport,
};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use palantir_core::{
    Align, Configure, InputEvent, Key, PointerButton, Size, SizeSpec, Sizing, Spacing, SystemScale,
    TextShaper, TranslateScale, Visibility, WheelDelta, WidgetId,
};
use palantir_host::Harness;

/// Wheel delta accumulates into the offset, clamped to `[0, content - viewport]`; content that
/// fits stays at zero.
#[test]
fn wheel_delta_advances_offset_with_clamp() {
    let cases: &[(&str, f32, f32, &[f32], f32)] = &[
        ("single_push_accumulates", 200.0, 800.0, &[50.0], 50.0),
        (
            "second_push_accumulates_and_clamps_at_max",
            200.0,
            800.0,
            &[50.0, 9_999.0],
            600.0,
        ),
        (
            "non_overflowing_positive_wheel_stays_zero",
            300.0,
            100.0,
            &[500.0],
            0.0,
        ),
        (
            "non_overflowing_negative_wheel_stays_zero",
            300.0,
            100.0,
            &[-500.0],
            0.0,
        ),
    ];
    for (label, viewport_h, content_h, pushes, expected) in cases {
        let mut h = harness_kit::mono(SURFACE);
        h.frame(|ui| build(ui, *viewport_h, *content_h));
        // The rows that overflow prove the aim: one that fits takes no wheel to miss.
        h.on_input(InputEvent::PointerMoved(Vec2::new(50.0, 50.0)));
        for wheel_y in *pushes {
            h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
                0.0, *wheel_y,
            ))));
            h.frame(|ui| build(ui, *viewport_h, *content_h));
        }

        assert_eq!(read_state(&h).offset().y, *expected, "case: {label}");
    }
}

/// `content_margin` shifts the offset range: a left/top margin `m` opens a `[-m, 0)` band to pan
/// past the origin, and the right/bottom margin raises the upper bound by `m`.
#[test]
fn content_margin_allows_negative_pan_into_left_top_band() {
    let mut h = harness_kit::mono(SURFACE);
    let m = 100.0;
    let build_m = |ui: &mut Ui| {
        Scroll::both()
            .id(WidgetId::from_hash("scroll"))
            .size(200.0)
            .bar_mode(BarMode::Hidden)
            .content_margin(m)
            .show(ui, |ui| {
                fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
            });
    };
    h.frame(build_m);
    h.hover(Vec2::new(50.0, 50.0));
    // Pan left/up: a large negative delta clamps at `-m` on both axes.
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        -9_999.0, -9_999.0,
    ))));
    h.frame(build_m);
    assert_eq!(read_state(&h).offset(), Vec2::new(-m, -m));
    // Pan back: clamp at `raw_slack + m` = (400 - 200) + 100 = 300.
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        9_999.0, 9_999.0,
    ))));
    h.frame(build_m);
    let raw_slack = 400.0 - 200.0;
    assert_eq!(
        read_state(&h).offset(),
        Vec2::new(raw_slack + m, raw_slack + m)
    );
}

/// A wheel pans only the axes a scroll pans, and a scroll disabled on the wheel's frame pans
/// nothing, though its response read the wheel a frame before the cascade knew. A panned axis
/// loses the Reserved gutter's `theme.thickness + theme.gap = 12` px, so `both`'s 200 px box
/// shows 188.
#[test]
fn a_wheel_pans_only_the_scrolled_axes() {
    #[derive(Debug)]
    struct Case {
        label: &'static str,
        scroll: fn(&mut Ui, &Self),
        size: Vec2,
        disabled: bool,
        offset: Vec2,
        viewport: Size,
    }
    fn record<L: WidgetLayout>(ui: &mut Ui, scroll: Scroll<'_, L>, case: &Case) {
        scroll
            .id(WidgetId::from_hash("scrolled"))
            .size((case.size.x, case.size.y))
            .disabled(case.disabled)
            .show(ui, |ui| {
                fixed_block(ui, WidgetId::from_hash("content"), 800.0, 800.0);
            });
    }
    let cases = [
        Case {
            label: "horizontal",
            scroll: |ui, case| record(ui, Scroll::horizontal(), case),
            size: Vec2::new(200.0, 40.0),
            disabled: false,
            offset: Vec2::new(75.0, 0.0),
            viewport: Size::new(200.0, 28.0),
        },
        Case {
            label: "both",
            scroll: |ui, case| record(ui, Scroll::both(), case),
            size: Vec2::new(200.0, 200.0),
            disabled: false,
            offset: Vec2::new(75.0, 200.0),
            viewport: Size::new(188.0, 188.0),
        },
        Case {
            label: "both, disabled",
            scroll: |ui, case| record(ui, Scroll::both(), case),
            size: Vec2::new(200.0, 200.0),
            disabled: true,
            offset: Vec2::ZERO,
            viewport: Size::new(188.0, 188.0),
        },
    ];
    let id = WidgetId::from_hash("scrolled");
    for case in cases {
        let build = |ui: &mut Ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |ui| (case.scroll)(ui, &case));
        };
        let mut h = harness_kit::mono(SURFACE);
        h.frame(build);
        h.scroll(
            Vec2::new(50.0, 20.0),
            WheelDelta::pixels(Vec2::new(75.0, 200.0)),
        );
        h.frame(build);
        assert_eq!(
            h.state::<ScrollState>(id).unwrap().offset(),
            case.offset,
            "{}",
            case.label
        );
        assert_eq!(scroll_viewport(&h, id), case.viewport, "{}", case.label);
    }
}

/// Press on the V thumb and drag down: `ScrollState.offset().y` moves
/// `delta * (content - viewport) / (track - thumb)`, clamped to `[0, content - viewport]`.
#[test]
fn drag_thumb_pans_proportionally() {
    for scale in [0.5, 1.0, 2.0] {
        let mut h = harness_kit::mono(SURFACE);
        let build = |ui: &mut Ui| {
            Panel::zstack()
                .id(WidgetId::from_hash("scaled-scrollbar-parent"))
                .transform(TranslateScale::from_scale(scale))
                .size(200.0)
                .show(ui, |ui| {
                    Scroll::vertical()
                        .id(WidgetId::from_hash("scroll"))
                        .size(200.0)
                        .show(ui, |ui| {
                            fixed_block(ui, WidgetId::from_hash("tall"), 180.0, 800.0);
                        });
                });
        };
        h.prime(2, build);

        let outer_id = WidgetId::from_hash("scroll");
        let scroll_id = outer_id.with("viewport");
        let thumb_id = scroll_id.with("vthumb");
        let press = h.center(thumb_id);
        h.press(thumb_id, PointerButton::Left);
        h.hover(press + Vec2::new(0.0, 30.0 * scale));
        h.frame(build);

        // viewport = 200, content = 800 ⇒ max_offset = 600.
        // thumb_size = 200 * 200/800 = 50 ⇒ travel = 200 - 50 = 150.
        // factor = 600 / 150 = 4.0 ⇒ offset.y = 30 * 4.0 = 120.
        let offset_y = h.state::<ScrollState>(outer_id).unwrap().offset().y;
        assert_eq!(
            offset_y, 120.0,
            "30 logical px at {scale}× should produce offset 120, got {offset_y}"
        );

        h.hover(press + Vec2::new(0.0, 9_999.0 * scale));
        h.frame(build);
        assert_eq!(
            h.state::<ScrollState>(outer_id).unwrap().offset().y,
            600.0,
            "drag past end at {scale}× clamps to max offset",
        );
    }
}

#[test]
fn click_on_track_before_thumb_pages_back_after_pages_forward() {
    // Both axes share a code path; pin both so the symmetric helper can't drift.
    // Click the far end of the track to page forward as Page Down does, by the larger of 87.5 % of
    // the 200 px view and 200 − 40, so 175; the near end to page back.
    #[derive(Debug)]
    enum AxisCase {
        V,
        H,
    }
    let cases: &[(&str, AxisCase, &str, &str, f32)] = &[
        ("vertical", AxisCase::V, "scroll", "vtrack", 175.0),
        ("horizontal", AxisCase::H, "hscroll", "htrack", 175.0),
    ];
    for scale in [0.5, 1.0, 2.0] {
        for (label, axis, scroll_key, track_suffix, page_step) in cases {
            let mut h = harness_kit::mono(SURFACE);
            let build_axis = |ui: &mut Ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("scaled-track-parent"))
                    .transform(TranslateScale::from_scale(scale))
                    .size(200.0)
                    .show(ui, |ui| match axis {
                        AxisCase::V => build(ui, 200.0, 800.0),
                        AxisCase::H => {
                            Panel::vstack()
                                .id(WidgetId::from_hash("root"))
                                .show(ui, |ui| {
                                    Scroll::horizontal()
                                        .id(WidgetId::from_hash("hscroll"))
                                        .size((200.0, 40.0))
                                        .show(ui, |ui| {
                                            fixed_block(
                                                ui,
                                                WidgetId::from_hash("hcontent"),
                                                800.0,
                                                40.0,
                                            );
                                        });
                                });
                        }
                    });
            };
            h.frame(build_axis);

            let outer_id = WidgetId::from_hash(*scroll_key);
            let scroll_id = outer_id.with("viewport");
            let track_id = scroll_id.with(*track_suffix);
            let (forward_local, back_local) = match axis {
                AxisCase::V => (Vec2::new(6.0, 196.0), Vec2::new(6.0, 4.0)),
                AxisCase::H => (Vec2::new(196.0, 6.0), Vec2::new(4.0, 6.0)),
            };
            let forward_press = h.point_in(track_id, forward_local);

            h.press(forward_press, PointerButton::Left);
            h.release(PointerButton::Left);
            h.frame(build_axis);
            let offset = h.state::<ScrollState>(outer_id).unwrap().offset();
            let forward = match axis {
                AxisCase::V => offset.y,
                AxisCase::H => offset.x,
            };
            assert_eq!(
                forward, *page_step,
                "case: {label} at {scale}× — click past thumb pages forward",
            );

            // Aimed after the forward page; before it the thumb sat over this end.
            let back_press = h.point_in(track_id, back_local);
            h.press(back_press, PointerButton::Left);
            h.release(PointerButton::Left);
            h.frame(build_axis);
            let offset = h.state::<ScrollState>(outer_id).unwrap().offset();
            let back = match axis {
                AxisCase::V => offset.y,
                AxisCase::H => offset.x,
            };
            assert_eq!(
                back, 0.0,
                "case: {label} at {scale}× — click before thumb pages back",
            );
        }
    }
}

/// Content that fits its viewport rests at offset zero even when a leading `content_margin` opens
/// a band below it. The margin only widens the pannable range, never moves content at rest, and
/// stays out of the recorded content size so bars track real content.
#[test]
fn content_margin_does_not_shift_content_that_fits() {
    let mut h = harness_kit::mono(SURFACE);
    let m = 100.0;
    let build = |ui: &mut Ui| {
        Scroll::both()
            .id(WidgetId::from_hash("scroll"))
            .size(200.0)
            .bar_mode(BarMode::Hidden)
            .content_margin(m)
            .show(ui, |ui| {
                // Smaller than the 200x200 viewport: no overflow, so rest offset must be zero.
                Block::new()
                    .id(WidgetId::from_hash("content"))
                    .size(80.0)
                    .show(ui);
            });
    };
    h.prime(2, build);
    assert_eq!(
        read_state(&h).offset(),
        Vec2::ZERO,
        "fitting content must rest at the origin, not at the leading margin",
    );
    assert_eq!(
        scroll_content(&h, WidgetId::from_hash("scroll")),
        Size::new(80.0, 80.0),
        "the margin stays out of the content size",
    );

    // The margin still opens its band: the user can pan into it and back out to rest.
    h.hover(Vec2::new(50.0, 50.0));
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        -9_999.0, -9_999.0,
    ))));
    h.frame(build);
    assert_eq!(
        read_state(&h).offset(),
        Vec2::new(-m, -m),
        "the leading band is still reachable for content that fits",
    );
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        9_999.0, 9_999.0,
    ))));
    h.frame(build);
    assert_eq!(
        read_state(&h).offset(),
        Vec2::new(m, m),
        "and so is the trailing band",
    );
}

/// [`Scroll::pan_by`] takes the step a wheel of that distance takes, through the same clamp, with
/// no pointer over the viewport. 200 of viewport over 800 of content: offset reaches 600, no
/// more.
#[test]
fn pan_by_pans_without_a_pointer_and_clamps() {
    let drive = |ui: &mut Ui, delta: f32| driven(ui, 200.0, 800.0, Vec2::new(0.0, delta));
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| drive(ui, 0.0));
    assert_eq!(
        read_state(&h).offset().y,
        0.0,
        "premise: the viewport starts at the top",
    );

    h.frame(|ui| drive(ui, 50.0));
    assert_eq!(read_state(&h).offset().y, 50.0, "one request, one step");

    h.frame(|ui| drive(ui, 50.0));
    assert_eq!(
        read_state(&h).offset().y,
        100.0,
        "and the steps accumulate, as a wheel's do",
    );

    h.frame(|ui| drive(ui, 9_999.0));
    assert_eq!(
        read_state(&h).offset().y,
        600.0,
        "clamped at content minus viewport, like every other pan",
    );
}

/// Everything asking to pan one frame contributes to one step: two builder requests plus a
/// wheel; none replaces another.
#[test]
fn pan_by_composes_with_a_wheel_and_with_itself() {
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| driven(ui, 200.0, 800.0, Vec2::ZERO));
    h.hover(Vec2::new(50.0, 50.0));

    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 30.0))));
    for pan in [12.0, 8.0] {
        h.command(|commands| {
            Scroll::pan_by(commands, WidgetId::from_hash("scroll"), Vec2::new(0.0, pan));
        });
    }
    h.frame(|ui| build(ui, 200.0, 800.0));
    assert_eq!(
        read_state(&h).offset().y,
        50.0,
        "30 px of wheel and two requests of 12 and 8 are 50 px of pan",
    );
}

/// A viewport senses the wheel only on axes it can pan, so the other axis reaches the container
/// behind, from the frame that first shows it. A zoomable one always claims both (its wheel zooms).
/// A row of its wheel hears what it takes and takes no more.
///
/// The container is a scroll that pans both ways, so it moves by 30 on each axis left to it.
#[test]
fn a_viewport_senses_the_wheel_only_on_the_axes_it_can_pan() {
    type Case = (
        &'static str,
        fn(&mut Ui<()>, (f32, f32)) -> Response<Infallible>,
        (f32, f32),
        [bool; 2],
    );
    fn sensing<L: WidgetLayout>(
        ui: &mut Ui<()>,
        scroll: Scroll<'_, L>,
        content: (f32, f32),
    ) -> Response<Infallible> {
        let scroll = scroll.id(WidgetId::from_hash("sensing")).size(200.0);
        scroll.show(ui, |ui| {
            let block = Block::new().id(WidgetId::from_hash("content"));
            block.size(content).show(ui);
        })
    }
    let id = WidgetId::from_hash("sensing");
    let behind = WidgetId::from_hash("behind");
    let both = [true, true];
    let x_only = [true, false];
    let y_only = [false, true];
    let none = [false, false];
    // (case, the viewport, its content, the axes it claims)
    let cases: [Case; 6] = [
        (
            "vertical, overflowing",
            |ui, content| sensing(ui, Scroll::vertical(), content),
            (100.0, 800.0),
            y_only,
        ),
        (
            "vertical, fitting",
            |ui, content| sensing(ui, Scroll::vertical(), content),
            (100.0, 100.0),
            none,
        ),
        (
            "both, wide content",
            |ui, content| sensing(ui, Scroll::both(), content),
            (800.0, 100.0),
            x_only,
        ),
        (
            "both, tall content",
            |ui, content| sensing(ui, Scroll::both(), content),
            (100.0, 800.0),
            y_only,
        ),
        (
            "both, fitting",
            |ui, content| sensing(ui, Scroll::both(), content),
            (100.0, 100.0),
            none,
        ),
        (
            "zoomable, fitting",
            |ui, content| {
                let scroll = Scroll::both().zoom_config(ZoomConfig::default());
                sensing(ui, scroll, content)
            },
            (100.0, 100.0),
            both,
        ),
    ];
    let moved = |by: [bool; 2]| Vec2::from(by.map(|moves| if moves { 30.0 } else { 0.0 }));
    for (label, scroll, (w, h_content), claims) in cases {
        for frames in [1, 2] {
            for has_row in [false, true] {
                let build = |ui: &mut Ui<()>| {
                    Scroll::both().id(behind).size(300.0).show(ui, |ui| {
                        Block::new().id_salt("far").size(2000.0).show(ui);
                        let shown = scroll(ui, (w, h_content));
                        if has_row {
                            shown.on_scroll(ui, |_| ());
                        }
                    });
                };
                let case = format!("{label}, row {has_row}, after {frames}");
                let mut h: Harness<()> = harness_kit::acting(SURFACE);
                h.prime(frames, build);
                h.scroll(
                    Vec2::new(50.0, 50.0),
                    WheelDelta::pixels(Vec2::new(30.0, 30.0)),
                );
                let heard = h.frame_actions(build);
                let left = claims.map(|claimed| !claimed);
                assert_eq!(Scroll::offset(h.window(), behind), moved(left), "{case}");
                let pans = [claims[0] && w > 200.0, claims[1] && h_content > 200.0];
                assert_eq!(Scroll::offset(h.window(), id), moved(pans), "{case}");
                let hears = has_row && claims != none;
                assert_eq!(heard.len(), usize::from(hears), "{case}");
            }
        }
    }
}

/// [`Scroll::reveal`] pans by the least distance that shows a row: ten 20 px rows in a 50 px
/// viewport. Row 5 (100..120) below the view lands at its bottom, offset 120 - 50 = 70; row 4
/// (80..100) is then in view and moves nothing; row 1 (20..40) above it lands at its top,
/// offset 20. An 80 px row at 30, taller than the view, lands with its start at the top.
#[test]
fn reveal_pans_the_least_that_shows_a_child() {
    let row = |idx: usize| WidgetId::from_hash(("row", idx));
    let scroll = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui, heights: &[f32]| {
        let scroll = Scroll::vertical().id(scroll).size((200.0, 50.0));
        scroll.show(ui, |ui| {
            Panel::vstack().id_salt("rows").show(ui, |ui| {
                for (idx, h) in heights.iter().enumerate() {
                    fixed_block(ui, row(idx), 200.0, *h);
                }
            });
        });
    };
    let rows = [20.0; 10];
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| scene(ui, &rows));
    for (reveal, offset, why) in [
        (5, 70.0, "a row below lands at the bottom"),
        (4, 70.0, "a row in view moves nothing"),
        (1, 20.0, "a row above lands at the top"),
    ] {
        h.command(|commands| Scroll::reveal(commands, scroll, row(reveal)));
        h.frame(|ui| scene(ui, &rows));
        assert_eq!(read_state(&h).offset().y, offset, "row {reveal}: {why}");
    }

    let tall = [30.0, 80.0, 30.0];
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| scene(ui, &tall));
    h.command(|commands| Scroll::reveal(commands, scroll, row(1)));
    h.frame(|ui| scene(ui, &tall));
    assert_eq!(
        read_state(&h).offset().y,
        30.0,
        "a row taller than the view shows its start"
    );

    // Row 9 comes with the ask, at 180..200: the frame that first records it shows it.
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| scene(ui, &rows[..9]));
    h.command(|commands| Scroll::reveal(commands, scroll, row(9)));
    h.frame(|ui| scene(ui, &rows));
    assert_eq!(
        read_state(&h).offset().y,
        150.0,
        "a row that comes with the ask"
    );

    // One that never records is dropped: it does not wait for a later frame.
    h.command(|commands| Scroll::reveal(commands, scroll, row(10)));
    h.frame(|ui| scene(ui, &rows));
    h.frame(|ui| scene(ui, &[20.0; 11]));
    h.frame(|ui| scene(ui, &[20.0; 11]));
    assert_eq!(read_state(&h).offset().y, 150.0, "no row to show");
}

/// A held view shows its offset and zoom in the frame that asks, whatever the wheel did, and lets
/// go with the frame that stops asking: the wheel then moves from there. Content of 400 px at zoom
/// 2 in 200 px: 200 + 50 px of wheel is 250.
#[test]
fn a_held_view_takes_no_wheel() {
    let id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui, held: bool| {
        let mut scroll = Scroll::both()
            .id(id)
            .zoom_config(ZoomConfig::default())
            .bar_mode(BarMode::Hidden)
            .size(200.0);
        if held {
            scroll = scroll.held_at(Vec2::new(0.0, 200.0), 2.0);
        }
        scroll.show(ui, |ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
        });
    };
    let mut h = harness_kit::mono(SURFACE);
    let at = Vec2::new(50.0, 50.0);
    for _ in 0..2 {
        h.scroll(at, WheelDelta::pixels(Vec2::new(0.0, 50.0)));
        h.frame(|ui| scene(ui, true));
        assert_eq!(read_state(&h).offset(), Vec2::new(0.0, 200.0));
        assert_eq!(read_state(&h).zoom(), 2.0);
    }
    h.scroll(at, WheelDelta::pixels(Vec2::new(0.0, 50.0)));
    h.frame(|ui| scene(ui, false));
    assert_eq!(read_state(&h).offset(), Vec2::new(0.0, 250.0));
    assert_eq!(read_state(&h).zoom(), 2.0);
}

/// A pan lands on whole physical px where the display snaps: offset 10.3 at scale 1.5 is 15.45
/// px, which paints at 15, a translation of −15 / 1.5 = −10; 10.4 is 15.6 px, which paints at 16,
/// −16 / 1.5. At scale 1 both paint at −10. With the snap off the pan is the offset itself. The
/// offset keeps its value, for the bars and the next wheel step.
#[test]
fn a_pan_lands_on_whole_physical_pixels() {
    let display = |scale: f32, snaps: bool| {
        let window = Harness::builder(UVec2::new(400, 400));
        let mut h = window.pixel_snap(snaps).build();
        h.set_system_scale(SystemScale::new(scale).unwrap());
        h.record_value(|ui| ui.display())
    };
    let at = |scale: f32| display(scale, true);
    let unsnapped = display(1.5, false);
    let mut state = ScrollState::default();
    for (offset, display, want) in [
        (10.3, at(1.5), -15.0 / 1.5),
        (10.4, at(1.5), -16.0 / 1.5),
        (10.3, at(1.0), -10.0),
        (10.4, at(1.0), -10.0),
        (10.3, unsnapped, -10.3),
    ] {
        state.set_offset(Vec2::new(0.0, offset));
        let transform = state.transform(Vec2::ZERO, display);
        assert_eq!(
            transform.translation(),
            Vec2::new(0.0, want),
            "{offset} under {display:?}"
        );
        assert_eq!(state.offset().y, offset);
    }
}

/// Ten 30 px buttons in a 100 px vertical viewport: 300 of content, so the offset runs to 200.
fn buttons(ui: &mut Ui) {
    buttons_in(ui, Scroll::vertical());
}

/// [`buttons`] in `scroll`, given its id and size here.
fn buttons_in<L: WidgetLayout>(ui: &mut Ui, scroll: Scroll<'_, L>) {
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            scroll
                .id(WidgetId::from_hash("scroll"))
                .size((200.0, 100.0))
                .show(ui, |ui| {
                    Panel::vstack().id_salt("rows").show(ui, |ui| {
                        for i in 0..10 {
                            Button::unlabeled()
                                .id(WidgetId::from_hash(("row", i)))
                                .size((180.0, 30.0))
                                .show(ui);
                        }
                    });
                });
        });
}

/// With focus on a button inside, or on the viewport itself, the keys a button does not take scroll
/// the viewport: Down a line, the theme's line height; Page Down a page, the larger of 87.5 % of
/// 100 and 100 − 40, so 87.5; End to the last offset, 200; Home back to 0; Page Up at the top
/// stays.
#[test]
fn the_keys_scroll_a_viewport_with_focus_within() {
    let focusable = |ui: &mut Ui| buttons_in(ui, Scroll::vertical().focusable(true));
    for focused in [
        WidgetId::from_hash(("row", 0)),
        WidgetId::from_hash("scroll"),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, focusable);
        h.focus(focused);
        h.prime(2, focusable);
        assert_eq!(h.window().focused(), Some(focused), "premise");
        let line = h.window().theme().text.font().line_height;
        for (key, want) in [
            (Key::ArrowDown, line),
            (Key::PageDown, line + 87.5),
            (Key::End, 200.0),
            (Key::Home, 0.0),
            (Key::PageUp, 0.0),
        ] {
            h.key(key);
            h.prime(2, focusable);
            assert_eq!(read_state(&h).offset().y, want, "{key:?} on {focused:?}");
        }
    }
}

/// End and Home reach the ends of a zoomed range: at zoom 10, content of 400 with a margin of 100
/// on each side runs from −100 · 10 = −1000 to 400 · 10 + 1000 − 400 of view = 4600.
#[test]
fn the_end_keys_reach_past_zoomed_margins() {
    let id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui| {
        Scroll::both()
            .id(id)
            .zoom_config(ZoomConfig::default())
            .focusable(true)
            .bar_mode(BarMode::Hidden)
            .content_margin(100.0)
            .size(400.0)
            .show(ui, |ui| {
                fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
            });
    };
    let mut h = harness_kit::mono(SURFACE);
    h.prime(2, scene);
    h.focus(id);
    h.command(|commands| Scroll::set_zoom(commands, id, 10.0));
    h.prime(2, scene);
    assert_eq!(read_state(&h).zoom(), 10.0, "premise");
    for (key, want) in [
        (Key::Home, -1000.0),
        (Key::End, 4600.0),
        (Key::Home, -1000.0),
    ] {
        h.key(key);
        h.prime(2, scene);
        assert_eq!(read_state(&h).offset().y, want, "{key:?}");
    }
}

/// An offset set before there is a box to clamp it in holds until there is one: over 800 of content
/// in a 200 view, 400 stays and 9999 comes to 600, and 100 of content leaves 0, all on the first
/// frame, which records again where the offset moves. The farthest offset there is comes to 600 as
/// well, on a display of scale 2.
#[test]
fn an_offset_set_before_the_first_frame_holds() {
    for (content, set, want, passes) in [
        (800.0, 400.0, 400.0, 1),
        (800.0, 9999.0, 600.0, 2),
        (800.0, f32::MAX, 600.0, 2),
        (100.0, 400.0, 0.0, 2),
        (800.0, 0.0, 0.0, 1),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        h.set_system_scale(SystemScale::new(2.0).unwrap());
        h.command(|commands| {
            Scroll::set_offset(commands, WidgetId::from_hash("scroll"), Vec2::new(0.0, set));
        });
        let mut recorded = 0;
        h.frame(|ui| {
            recorded += 1;
            build(ui, 200.0, content);
        });
        assert_eq!(read_state(&h).offset().y, want, "{set} over {content}");
        assert_eq!(recorded, passes, "{set} over {content}");
    }
}

/// A frame that leaves less to scroll shows its own farthest offset, in a second pass: from 600 over
/// 800 in a 200 view, content of 300 leaves 100 and a view of 400 leaves 400. A 40 px margin past
/// the end adds its own. A zoomable scroll holds what it had in one pass while a row of its content
/// shows, one of 601 from 600; none of 600, 400 or 100 does, which leaves the overflow of the first
/// two, 400 and 200, and the third at its start.
#[test]
fn a_layout_that_leaves_less_to_scroll_is_clamped_in_its_own_frame() {
    let id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui, zoomable: bool, margin: f32, view: f32, content: f32| {
        let body = |ui: &mut Ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 200.0, content);
        };
        if zoomable {
            let scroll = Scroll::both().zoom_config(ZoomConfig::default());
            let scroll = scroll.bar_mode(BarMode::Hidden);
            scroll.id(id).size((200.0, view)).show(ui, body);
        } else {
            let scroll = Scroll::vertical().content_margin((0.0, 0.0, 0.0, margin));
            scroll.id(id).size((200.0, view)).show(ui, body);
        }
    };
    for (zoomable, margin, view, content, want, passes) in [
        (false, 0.0, 200.0, 300.0, 100.0, 2),
        (false, 0.0, 400.0, 800.0, 400.0, 2),
        (false, 40.0, 200.0, 300.0, 140.0, 2),
        (false, 0.0, 200.0, 800.0, 600.0, 1),
        (true, 0.0, 400.0, 800.0, 600.0, 1),
        (true, 0.0, 200.0, 601.0, 600.0, 1),
        (true, 0.0, 200.0, 600.0, 400.0, 2),
        (true, 0.0, 200.0, 400.0, 200.0, 2),
        (true, 0.0, 200.0, 100.0, 0.0, 2),
    ] {
        let label = format!("zoomable {zoomable}, margin {margin}, {content} in {view}");
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| scene(ui, zoomable, margin, 200.0, 800.0));
        h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(0.0, 600.0)));
        h.prime(2, |ui| scene(ui, zoomable, margin, 200.0, 800.0));
        assert_eq!(read_state(&h).offset().y, 600.0, "premise, {label}");
        for passes in [passes, 1] {
            let mut recorded = 0;
            let report = h.frame(|ui| {
                recorded += 1;
                scene(ui, zoomable, margin, view, content);
            });
            assert_eq!(read_state(&h).offset().y, want, "{label}");
            assert_eq!(recorded, passes, "{label}");
            assert!(!report.repaint_requested, "{label}");
        }
    }
}

/// A collapsed scroll holds its offset, and asks for no second pass while it has no box.
#[test]
fn a_collapsed_scroll_holds_its_offset() {
    let scene = |ui: &mut Ui, visibility: Visibility| {
        Panel::vstack()
            .id(WidgetId::from_hash("pane"))
            .visibility(visibility)
            .show(ui, |ui| build(ui, 200.0, 800.0));
    };
    let mut h = harness_kit::mono(SURFACE);
    h.prime(2, |ui| scene(ui, Visibility::Visible));
    h.command(|commands| {
        Scroll::set_offset(
            commands,
            WidgetId::from_hash("scroll"),
            Vec2::new(0.0, 400.0),
        );
    });
    h.frame(|ui| scene(ui, Visibility::Visible));
    for visibility in [
        Visibility::Collapsed,
        Visibility::Collapsed,
        Visibility::Collapsed,
        Visibility::Visible,
        Visibility::Visible,
    ] {
        let mut recorded = 0;
        h.frame(|ui| {
            recorded += 1;
            scene(ui, visibility);
        });
        assert_eq!(read_state(&h).offset().y, 400.0, "{visibility:?}");
        assert_eq!(recorded, 1, "{visibility:?}");
    }
}

/// A pan past any content, asked every frame to hold the end, holds it from the first frame with a
/// size, 800 − 200 = 600, however many frames went before with none. It moves the panned axis
/// alone.
#[test]
fn a_pan_to_the_end_outlasts_a_collapsed_scroll() {
    let scene = |ui: &mut Ui, visibility: Visibility| {
        Panel::vstack()
            .id(WidgetId::from_hash("pane"))
            .visibility(visibility)
            .show(ui, |ui| {
                Scroll::vertical()
                    .id(WidgetId::from_hash("scroll"))
                    .size(200.0)
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("content"), 100.0, 800.0);
                    });
            });
    };
    let mut h = harness_kit::mono(SURFACE);
    let scroll = WidgetId::from_hash("scroll");
    let mut frames = |count: usize, visibility: Visibility| {
        for _ in 0..count {
            h.command(|commands| Scroll::pan_by(commands, scroll, Vec2::new(30.0, f32::MAX)));
            h.frame(|ui| scene(ui, visibility));
        }
        read_state(&h).offset()
    };
    assert_eq!(frames(4, Visibility::Collapsed).x, 0.0);
    frames(2, Visibility::Visible);
    assert_eq!(read_state(&h).offset().y, 600.0);
}

/// Keyboard focus that moves to a button out of view reveals it once: Tab walks to the eighth
/// row, 210..240, and the offset follows to 140, where its end meets the view's; Home then
/// scrolls away, and the offset stays at 0 while focus holds still. A click that focuses the
/// fourth row, 90..120 and half out of view, moves nothing.
#[test]
fn keyboard_focus_that_moves_in_reveals_its_widget_once() {
    let mut h = harness_kit::mono(SURFACE);
    h.prime(2, buttons);
    for _ in 0..8 {
        h.key(Key::Tab);
        h.prime(2, buttons);
    }
    assert_eq!(h.window().focused(), Some(WidgetId::from_hash(("row", 7))));
    assert_eq!(read_state(&h).offset().y, 140.0, "revealed");
    h.key(Key::Home);
    h.prime(3, buttons);
    assert_eq!(read_state(&h).offset().y, 0.0, "a scroll away stays");

    let mut h = harness_kit::mono(SURFACE);
    h.prime(2, buttons);
    h.click(WidgetId::from_hash(("row", 3)));
    h.prime(2, buttons);
    assert_eq!(h.window().focused(), Some(WidgetId::from_hash(("row", 3))));
    assert_eq!(read_state(&h).offset().y, 0.0, "a click reveals nothing");
}

/// Of two nested scrolls, the inner one around focus takes the keys: Down moves the inner offset
/// a line and leaves the outer at 0.
#[test]
fn the_innermost_scroll_around_focus_takes_the_keys() {
    let nested = |ui: &mut Ui| {
        Scroll::vertical()
            .id(WidgetId::from_hash("outer"))
            .size((220.0, 120.0))
            .show(ui, |ui| {
                buttons(ui);
                fixed_block(ui, WidgetId::from_hash("below"), 200.0, 300.0);
            });
    };
    let mut h = harness_kit::mono(SURFACE);
    h.prime(2, nested);
    h.focus(WidgetId::from_hash(("row", 0)));
    h.prime(2, nested);
    h.key(Key::ArrowDown);
    h.prime(2, nested);
    let line = h.window().theme().text.font().line_height;
    assert_eq!(read_state(&h).offset().y, line, "the inner scroll");
    let outer = h
        .state::<ScrollState>(WidgetId::from_hash("outer"))
        .map_or(Vec2::ZERO, ScrollState::offset);
    assert_eq!(outer.y, 0.0, "the outer holds");
}

/// A scroll around focus that cannot move along a key's axis leaves it to the one behind, as it
/// leaves the wheel. In a 220 × 120 vertical scroll:
/// - Around a horizontal inner one, Page Down pages the outer, max(0.875 · 120, 120 − 40) = 105,
///   Right moves the inner a line, and End goes to the outer's end and not sideways. With the outer
///   content fitting, nothing moves up and down, and End goes to the inner's end: 600 − 200 = 400.
/// - Around a vertical inner one whose content fits, Down moves the outer a line.
#[test]
fn a_scroll_that_cannot_move_leaves_its_keys_to_the_one_behind() {
    let (outer, inner) = (WidgetId::from_hash("outer"), WidgetId::from_hash("scroll"));
    let inside = WidgetId::from_hash("inside");
    let scene = |ui: &mut Ui, wide: bool, below: f32| {
        Scroll::vertical()
            .id(outer)
            .bar_mode(BarMode::Hidden)
            .size((220.0, 120.0))
            .show(ui, |ui| {
                let scroll = if wide {
                    Scroll::horizontal()
                } else {
                    Scroll::vertical()
                };
                scroll
                    .id(inner)
                    .bar_mode(BarMode::Hidden)
                    .size((200.0, 40.0))
                    .show(ui, |ui| {
                        Block::new()
                            .id(inside)
                            .focusable(true)
                            .size((if wide { 600.0 } else { 200.0 }, 40.0))
                            .show(ui);
                    });
                fixed_block(ui, WidgetId::from_hash("below"), 200.0, below);
            });
    };
    let line = harness_kit::mono(SURFACE)
        .window()
        .theme()
        .text
        .font()
        .line_height;
    for (wide, below, key, want) in [
        (
            true,
            500.0,
            Key::PageDown,
            [Vec2::ZERO, Vec2::new(0.0, 105.0)],
        ),
        (
            true,
            500.0,
            Key::ArrowRight,
            [Vec2::new(line, 0.0), Vec2::ZERO],
        ),
        (true, 500.0, Key::End, [Vec2::ZERO, Vec2::new(0.0, 420.0)]),
        (true, 20.0, Key::End, [Vec2::new(400.0, 0.0), Vec2::ZERO]),
        (
            false,
            500.0,
            Key::ArrowDown,
            [Vec2::ZERO, Vec2::new(0.0, line)],
        ),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| scene(ui, wide, below));
        h.focus(inside);
        h.prime(2, |ui| scene(ui, wide, below));
        h.key(key);
        h.prime(2, |ui| scene(ui, wide, below));
        assert_eq!(
            [inner, outer].map(|id| Scroll::offset(h.window(), id)),
            want,
            "{key:?}, wide {wide}, below {below}"
        );
    }
}

/// An app's own scroller in a `Scroll`, a widget that pans and takes the wheel, is found as a stock
/// one is: with focus in it, Page Down moves it alone, and with no room along the axis it leaves the
/// key to the scroll around it, a page of max(0.875 · 120, 120 − 40) = 105. A canvas between them
/// that takes the wheel and pans nothing takes no key.
#[test]
fn an_apps_own_scroller_in_a_scroll_takes_its_keys() {
    fn page(
        id: &mut WidgetId,
        pages: &mut u32,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Infallible>,
    ) {
        if matches!(input, WidgetInput::Key(press) if press.key == Key::PageDown)
            && ctx.window.scroll_key_target(Axis::Y) == Some(*id)
        {
            *pages += 1;
        }
    }
    let [outer, own, inside] = ["outer", "own", "inside"].map(WidgetId::from_hash);
    let scene = |ui: &mut Ui, room: bool| {
        let outer = Scroll::vertical().id(outer).bar_mode(BarMode::Hidden);
        outer.size((220.0, 120.0)).show(ui, |ui| {
            let canvas = Widget::new().id_salt("canvas").sense(Sense::SCROLL);
            canvas.show(ui, None, Layers::new(), |ui| {
                let mut list = Widget::new()
                    .id(own)
                    .pans(BVec2::new(false, true))
                    .sense(Sense::SCROLL);
                let response = list.response(ui.recorder());
                response.handle(ui.recorder(), On::Within(KeyFilter::PAGE, own), own, page);
                if !room {
                    list.limit_scroll(Sense::NONE);
                }
                list.record(ui, None, Layers::new(), |ui| {
                    let row = Block::new().id(inside).focusable(true);
                    row.size((200.0, 40.0)).show(ui);
                });
            });
            fixed_block(ui, WidgetId::from_hash("below"), 200.0, 500.0);
        });
    };
    for (room, pages, offset) in [(true, 1, 0.0), (false, 0, 105.0)] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| scene(ui, room));
        h.focus(inside);
        h.prime(2, |ui| scene(ui, room));
        h.key(Key::PageDown);
        h.prime(2, |ui| scene(ui, room));
        assert_eq!(h.state::<u32>(own).copied().unwrap_or_default(), pages);
        assert_eq!(Scroll::offset(h.window(), outer).y, offset, "room {room}");
    }
}

/// A scroll whose content fits leaves the wheel and the keys to the page from the frame that first
/// shows it, as its layout says there is nowhere to go.
#[test]
fn a_new_scroll_that_cannot_move_takes_nothing() {
    let (outer, inside) = (WidgetId::from_hash("outer"), WidgetId::from_hash("inside"));
    let scene = |ui: &mut Ui, shown: bool| {
        let outer = Scroll::vertical().id(outer).bar_mode(BarMode::Hidden);
        outer.size((220.0, 120.0)).show(ui, |ui| {
            if shown {
                let inner = Scroll::vertical().id_salt("inner").size((200.0, 60.0));
                inner.show(ui, |ui| {
                    let row = Block::new().id(inside).focusable(true).autofocus(true);
                    row.size((180.0, 40.0)).show(ui);
                });
            }
            fixed_block(ui, WidgetId::from_hash("below"), 200.0, 500.0);
        });
    };
    for wheel in [false, true] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| scene(ui, false));
        h.frame(|ui| scene(ui, true));
        let want = if wheel {
            h.scroll(
                Vec2::new(50.0, 20.0),
                WheelDelta::pixels(Vec2::new(0.0, 30.0)),
            );
            30.0
        } else {
            h.key(Key::PageDown);
            105.0
        };
        h.frame(|ui| scene(ui, true));
        assert_eq!(Scroll::offset(h.window(), outer).y, want, "wheel {wheel}");
    }
}

/// A reveal aligns as CSSOM's `nearest` does, over a view 0..100 at offset 0: a span inside it
/// and one covering it move nothing; a span crossing one edge aligns that edge when it fits,
/// and its other edge when it is longer than the view, so what shows is nearest where the view
/// was.
#[test]
fn a_reveal_aligns_the_nearest_edge() {
    use crate::widgets::scroll::scroll_state::reveal_pan;

    let cases = [
        ("inside", 10.0..90.0, 0.0),
        ("covering", -20.0..130.0, 0.0),
        // Its start, -30 before the view's, aligns: pan by -30.
        ("before, fitting", -30.0..40.0, -30.0),
        // 150 long, crossing the start: its end aligns with the view's, 20 − 100 = −80.
        ("before, longer", -130.0..20.0, -80.0),
        // Its end, 30 past the view's, aligns: pan by 30.
        ("after, fitting", 60.0..130.0, 30.0),
        // 150 long, crossing the end: its start aligns with the view's.
        ("after, longer", 40.0..190.0, 40.0),
    ];
    for (label, span, want) in cases {
        assert_eq!(reveal_pan(span, 0.0, 100.0), want, "{label}");
    }
    // The offset matters: over a view 50..150, 60..130 is inside, and 10..60 crosses its start,
    // which aligns: 10 − 50 = −40.
    assert_eq!(reveal_pan(60.0..130.0, 50.0, 100.0), 0.0);
    assert_eq!(reveal_pan(10.0..60.0, 50.0, 100.0), -40.0);
}

/// Ten 30 px rows in a 100 px view whose top 20 and bottom 10 something covers: the first row stands
/// at 20, the content is 300 + 30 long, and the offset runs to 330 − 100 = 230. Row `i` spans
/// 20 + 30 i and shows clear while it is in `offset + 20 .. offset + 90`. A page is 87.5 % of the 70
/// clear, 61.25. The bar's track keeps to the same part.
#[test]
fn an_inset_keeps_what_is_shown_clear() {
    let inset = Spacing::new(0.0, 20.0, 0.0, 10.0);
    let scene = |ui: &mut Ui| buttons_in(ui, Scroll::vertical().inset(inset));
    let row = |i: usize| WidgetId::from_hash(("row", i));
    let scroll = WidgetId::from_hash("scroll");

    let mut h = harness_kit::mono(SURFACE);
    h.prime(2, scene);
    let top = h.layout_rect(scroll).unwrap().min.y;
    assert_eq!(h.layout_rect(row(0)).unwrap().min.y - top, 20.0);
    assert_eq!(scroll_content(&h, scroll).h, 330.0);
    let track = h
        .layout_rect(scroll.with("viewport").with("vtrack"))
        .unwrap();
    assert_eq!((track.min.y - top, track.size.h), (20.0, 70.0));

    // Row 2 is 80..110 and ends 20 past 90; row 9 is 290..320, whose end aligns at 320 − 90 = 230;
    // row 8 is 260..290, in 250..320; row 0 aligns its start, 20 − 20 = 0.
    for (i, want) in [(2, 20.0), (9, 230.0), (8, 230.0), (0, 0.0)] {
        h.command(|commands| Scroll::reveal(commands, scroll, row(i)));
        h.prime(2, scene);
        assert_eq!(read_state(&h).offset().y, want, "a reveal of row {i}");
    }

    h.focus(row(1));
    h.prime(2, scene);
    h.key(Key::Tab);
    h.prime(2, scene);
    assert_eq!(h.window().focused(), Some(row(2)), "premise");
    assert_eq!(read_state(&h).offset().y, 20.0, "Tab shows the row clear");

    for (key, want) in [
        (Key::Home, 0.0),
        (Key::PageDown, 61.25),
        (Key::End, 230.0),
        (Key::Home, 0.0),
    ] {
        h.key(key);
        h.prime(2, scene);
        assert_eq!(read_state(&h).offset().y, want, "{key:?}");
    }
}

/// An inset lays its content out as the bare viewport would the part it leaves: a child that fills
/// takes that part across, and one centered in content that fits stands in its middle.
#[test]
fn an_inset_lays_out_in_the_part_it_leaves() {
    fn place<L: WidgetLayout>(
        scroll_of: fn() -> Scroll<'static, L>,
        size: SizeSpec,
    ) -> (Vec2, Size) {
        let inset = Spacing::new(30.0, 40.0, 10.0, 20.0);
        let child = WidgetId::from_hash("child");
        let scroll = WidgetId::from_hash("scroll");
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui: &mut Ui| {
            let scroll = scroll_of().id(scroll).bar_mode(BarMode::Hidden);
            scroll.size(200.0).inset(inset).show(ui, |ui| {
                Block::new().id(child).size(size).show(ui);
            });
        });
        let at = h.layout_rect(child).unwrap();
        (at.min - h.layout_rect(scroll).unwrap().min, at.size)
    }
    // Across, 200 − 30 − 10 = 160.
    assert_eq!(
        place(Scroll::vertical, SizeSpec::from((Sizing::FILL, 50.0))),
        (Vec2::new(30.0, 40.0), Size::new(160.0, 50.0))
    );
    // Centered in 160 × 140 from (30, 40): (30 + 50, 40 + 40).
    assert_eq!(
        place(
            || Scroll::both().child_align(Align::CENTER),
            SizeSpec::from(60.0)
        ),
        (Vec2::new(80.0, 80.0), Size::new(60.0, 60.0))
    );
}

/// Showing the eighth row, 210..240 of a scroll nested in a 120 px one, pans the inner scroll and
/// then the outer to where that leaves the row, for keyboard focus and an explicit reveal alike.
///
/// The inner scroll, 100 high, pans to 240 − 100 = 140, which shows the row at its 70..100. At the
/// top of the outer content that is in view; 150 down it is 220..250, and the outer pans to
/// 250 − 120 = 130. At zoom 2 the row is 420..480, the inner pans to 380, and it shows at 40..100
/// or 190..250: 0 and 130 again.
#[test]
fn a_reveal_pans_every_scroll_around_the_widget() {
    let row = WidgetId::from_hash(("row", 7));
    let outer = WidgetId::from_hash("outer");
    let inner = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui, above: f32, zoom: f32, shown: bool| {
        let scroll = Scroll::vertical().id(outer).size((220.0, 120.0));
        scroll.show(ui, |ui| {
            fixed_block(ui, WidgetId::from_hash("above"), 200.0, above);
            if shown {
                if zoom == 1.0 {
                    buttons_in(ui, Scroll::vertical());
                } else {
                    let zoomed = Scroll::both().zoom_config(ZoomConfig::default());
                    buttons_in(ui, zoomed.bar_mode(BarMode::Hidden));
                }
            }
            fixed_block(ui, WidgetId::from_hash("below"), 200.0, 300.0);
        });
    };
    let offsets = |h: &Harness| {
        [
            Scroll::offset(h.window(), inner),
            Scroll::offset(h.window(), outer),
        ]
    };
    for (above, zoom, want) in [
        (0.0, 1.0, [140.0, 0.0]),
        (150.0, 1.0, [140.0, 130.0]),
        (0.0, 2.0, [380.0, 0.0]),
        (150.0, 2.0, [380.0, 130.0]),
    ] {
        let want = want.map(|y| Vec2::new(0.0, y));
        let label = format!("{above} above, zoom {zoom}");

        // An inner scroll of one frame reveals as one that stood for ten, each recorded twice.
        for frames in [1, 10] {
            let mut h = harness_kit::mono(SURFACE);
            h.prime(3, |ui| scene(ui, above, zoom, false));
            h.command(|commands| Scroll::set_zoom(commands, inner, zoom));
            for frame in 0..frames {
                // A block read for its size, which each frame of the ten changes.
                let pulse = WidgetId::from_hash("pulse");
                let passes = h.count_passes(|ui| {
                    if frames == 10 {
                        ui.tracked_size(pulse);
                        fixed_block(ui, pulse, 1.0, 1.0 + (frame % 2) as f32);
                    }
                    scene(ui, above, zoom, true);
                });
                if frames == 10 {
                    assert_eq!(passes, 2, "premise, {label}");
                }
            }
            h.command(|commands| Scroll::reveal(commands, outer, row));
            h.frame(|ui| scene(ui, above, zoom, true));
            assert_eq!(offsets(&h), want, "a reveal after {frames}, {label}");
            h.command(|commands| Scroll::reveal(commands, outer, row));
            h.frame(|ui| scene(ui, above, zoom, true));
            assert_eq!(offsets(&h), want, "it settles, {label}");
        }

        // Mounted with a reveal, which takes the pass that has the row's rect.
        let mut h = harness_kit::mono(SURFACE);
        h.prime(3, |ui| scene(ui, above, zoom, false));
        h.command(|commands| Scroll::set_zoom(commands, inner, zoom));
        h.command(|commands| Scroll::reveal(commands, outer, row));
        h.frame(|ui| scene(ui, above, zoom, true));
        assert_eq!(offsets(&h), want, "mounted with a reveal, {label}");

        let mut h = harness_kit::mono(SURFACE);
        h.command(|commands| Scroll::set_zoom(commands, inner, zoom));
        h.prime(2, |ui| scene(ui, above, zoom, true));
        h.focus(WidgetId::from_hash(("row", 6)));
        h.prime(1, |ui| scene(ui, above, zoom, true));
        h.command(|commands| Scroll::set_offset(commands, inner, Vec2::ZERO));
        h.command(|commands| Scroll::set_offset(commands, outer, Vec2::ZERO));
        h.key(Key::Tab);
        h.prime(2, |ui| scene(ui, above, zoom, true));
        assert_eq!(h.window().focused(), Some(row), "premise");
        assert_eq!(offsets(&h), want, "focus, {label}");
    }
}

/// The farthest offset there is, set before a zoomable scroll has a box, stays finite on a display
/// of scale 2 and comes back to where the content shows, 400 less the 188 of the view its bar
/// leaves. One set past the start comes back to 0, and one that shows content holds.
#[test]
fn a_zoomable_scroll_comes_back_from_the_farthest_offset() {
    let id = WidgetId::from_hash("scroll");
    let mut h = harness_kit::mono(SURFACE);
    h.set_system_scale(SystemScale::new(2.0).unwrap());
    for (set, want) in [(f32::MAX, 212.0), (-f32::MAX, 0.0), (40.0, 40.0)] {
        h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(0.0, set)));
        h.prime(2, |ui| {
            Scroll::both()
                .id(id)
                .zoom_config(ZoomConfig::default())
                .size(200.0)
                .show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
                });
        });
        assert_eq!(read_state(&h).offset().y, want, "set {set}");
    }
}

/// An offset goes with the axis it was on: (300, 100) under both axes is (0, 100) once the same
/// scroll pans up and down alone, whatever its content's width.
#[test]
fn an_axis_a_scroll_no_longer_pans_holds_no_offset() {
    let id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui, both: bool| {
        let body = |ui: &mut Ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 800.0, 800.0);
        };
        if both {
            Scroll::both().id(id).size(200.0).show(ui, body);
        } else {
            Scroll::vertical().id(id).size(200.0).show(ui, body);
        }
    };
    let mut h = harness_kit::mono(SURFACE);
    h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(300.0, 100.0)));
    h.prime(2, |ui| scene(ui, true));
    assert_eq!(read_state(&h).offset(), Vec2::new(300.0, 100.0), "premise");
    h.frame(|ui| scene(ui, false));
    assert_eq!(read_state(&h).offset(), Vec2::new(0.0, 100.0));
}

/// A `Hug` scroll is as high as its content and its padding, 60.2 + 16, and its view comes back
/// through the padding a rounding step short: it has no bar and leaves the wheel to the page.
#[test]
fn a_scroll_that_hugs_its_content_leaves_the_wheel_to_the_page() {
    let (page, id) = (WidgetId::from_hash("page"), WidgetId::from_hash("scroll"));
    let build = |ui: &mut Ui| {
        Scroll::vertical()
            .id(page)
            .size((200.0, 200.0))
            .show(ui, |ui| {
                Scroll::vertical()
                    .id(id)
                    .width(180.0)
                    .padding(8.0)
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("content"), 100.0, 60.2);
                    });
                fixed_block(ui, WidgetId::from_hash("rest"), 100.0, 800.0);
            });
    };
    let mut h = Harness::builder(SURFACE)
        .shaper(TextShaper::mono())
        .pixel_snap(false)
        .build();
    h.prime(2, build);
    // The padding is 8 above and below the content.
    let view = scroll_viewport(&h, id).h - 16.0;
    assert!(view < 60.2, "premise: a step short, {view}");
    let thumb = h
        .rect(id.with("viewport").with("vthumb"))
        .expect("the leaf");
    assert_eq!(thumb.size, Size::ZERO, "no bar");
    h.scroll(
        Vec2::new(50.0, 40.0),
        WheelDelta::pixels(Vec2::new(0.0, 30.0)),
    );
    h.frame(build);
    let offsets = [id, page].map(|id| Scroll::offset(h.window(), id).y);
    assert_eq!(offsets, [0.0, 30.0], "the wheel reaches the page");
}

/// A thumb held while the window's scale changes keeps the scroll where it is, and drags on from
/// there. Content of 800 fills a window of 200: 600 to scroll over 150 of travel is 4 a px, so 5 px
/// from 400 is 420. At scale 2 the window is 100 and the thumb its least, 24: 700 over 76, so 7.6 px
/// is 70.
#[test]
fn a_held_thumb_keeps_its_scroll_over_a_scale_change() {
    let id = WidgetId::from_hash("scroll");
    let build = |ui: &mut Ui| {
        Scroll::vertical().id(id).size(Sizing::FILL).show(ui, |ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 50.0, 800.0);
        });
    };
    let mut h = harness_kit::mono(UVec2::new(200, 200));
    h.frame(build);
    h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(0.0, 400.0)));
    h.prime(2, build);
    let x = h.center(id.with("viewport").with("vthumb")).x;
    let offset = |h: &mut Harness| {
        h.frame(build);
        Scroll::offset(h.window(), id).y
    };
    h.press(Vec2::new(x, 125.0), PointerButton::Left);
    assert_eq!(offset(&mut h), 400.0);
    h.drag_to(Vec2::new(x, 130.0));
    assert_eq!(offset(&mut h), 420.0);
    h.set_system_scale(SystemScale::new(2.0).unwrap());
    for _ in 0..2 {
        assert_eq!(offset(&mut h), 420.0, "at 2");
    }
    h.drag_to(Vec2::new(x / 2.0, 72.6));
    assert_eq!(offset(&mut h).round(), 490.0, "7.6 px more");
}
