//! What a pinch, a wheel and a modifier do to the scale.

use crate::tests_kit::harness_kit::{self, Ui};
use crate::tests_kit::panics;
use glam::{UVec2, Vec2};

use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::scroll::tests::support::{
    SURFACE, build, fixed_block, read_state, zoom_driven,
};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use palantir_core::{
    ColorScheme, Configure, InputEvent, Modifiers, Recording, Sense, TextStyle, WheelDelta,
    WidgetId, ZoomFactor,
};
use palantir_host::Harness;

#[test]
fn nested_non_zoom_scroll_routes_pinch_to_zoomable_ancestor() {
    let mut h = harness_kit::mono(UVec2::new(400, 400));
    let outer_id = WidgetId::from_hash("outer");
    let inner_id = WidgetId::from_hash("inner");
    let build = |ui: &mut Ui| {
        Scroll::both()
            .id(outer_id)
            .zoom_config(ZoomConfig::default())
            .size(300.0)
            .show(ui, |ui| {
                Scroll::vertical().id(inner_id).size(200.0).show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
                });
            });
    };
    h.frame(build);

    h.hover(Vec2::new(50.0, 50.0));
    assert!(
        h.on_input(InputEvent::Pinch(ZoomFactor::new(1.5).unwrap()))
            .repaint_requested
    );
    h.frame(build);

    let outer_zoom = h.state::<ScrollState>(outer_id).unwrap().zoom();
    let inner_zoom = h.state::<ScrollState>(inner_id).unwrap().zoom();
    assert_eq!(outer_zoom, 1.5);
    assert_eq!(inner_zoom, 1.0);

    // The wheel at the same point is the inner one's.
    let outer = Scroll::offset(h.window(), outer_id);
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 30.0))));
    h.frame(build);
    assert_eq!(Scroll::offset(h.window(), outer_id), outer);
    assert_eq!(Scroll::offset(h.window(), inner_id), Vec2::new(0.0, 30.0));
}

#[test]
fn pinch_zoom_keeps_point_under_cursor_fixed() {
    const OUTER_PAD: f32 = 16.0;
    const TEXT_GAP: f32 = 24.0;

    #[derive(Debug)]
    struct Case {
        label: &'static str,
        content_size: f32,
        pans: &'static [(f32, f32)],
        pointer: (f32, f32),
        pinches: &'static [f32],
    }
    let cases: &[Case] = &[
        Case {
            label: "zoom_in_overflow_single",
            content_size: 800.0,
            pans: &[(40.0, 60.0)],
            pointer: (OUTER_PAD + 50.0, OUTER_PAD + TEXT_GAP + 70.0),
            pinches: &[1.5],
        },
        Case {
            label: "zoom_out_overflow_single",
            content_size: 800.0,
            pans: &[(120.0, 90.0)],
            pointer: (OUTER_PAD + 30.0, OUTER_PAD + TEXT_GAP + 40.0),
            pinches: &[0.7],
        },
        Case {
            label: "zoom_out_underflow_single",
            content_size: 100.0,
            pans: &[],
            pointer: (OUTER_PAD + 50.0, OUTER_PAD + TEXT_GAP + 70.0),
            pinches: &[0.5],
        },
        Case {
            label: "zoom_in_continuous_many_small_steps",
            content_size: 800.0,
            pans: &[(40.0, 60.0)],
            pointer: (OUTER_PAD + 80.0, OUTER_PAD + TEXT_GAP + 110.0),
            pinches: &[1.02; 30],
        },
        Case {
            label: "zoom_out_continuous_through_underflow",
            content_size: 300.0,
            pans: &[],
            pointer: (OUTER_PAD + 60.0, OUTER_PAD + TEXT_GAP + 90.0),
            pinches: &[0.97; 40],
        },
    ];

    for case in cases {
        let Case {
            label,
            content_size,
            pans,
            pointer,
            pinches,
        } = *case;
        let mut h = harness_kit::mono(SURFACE);
        let build = |ui: &mut Ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .padding(OUTER_PAD)
                .show(ui, |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("topbar"))
                        .size((200.0, TEXT_GAP))
                        .show(ui);
                    Scroll::both()
                        .id(WidgetId::from_hash("xy"))
                        .zoom_config(ZoomConfig::default())
                        .size(200.0)
                        .show(ui, |ui| {
                            fixed_block(
                                ui,
                                WidgetId::from_hash("content"),
                                content_size,
                                content_size,
                            );
                        });
                });
        };

        h.frame(build);

        h.hover(Vec2::new(pointer.0, pointer.1));
        for &(px, py) in pans {
            h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(px, py))));
            h.frame(build);
        }

        let id = WidgetId::from_hash("xy");
        let before = *h.state::<ScrollState>(id).unwrap();
        let pivot_local = Vec2::new(pointer.0 - OUTER_PAD, pointer.1 - (OUTER_PAD + TEXT_GAP));
        let world_before = Vec2::new(
            (pivot_local.x + before.offset().x) / before.zoom(),
            (pivot_local.y + before.offset().y) / before.zoom(),
        );

        for &pinch in pinches {
            h.on_input(InputEvent::Pinch(ZoomFactor::new(pinch).unwrap()));
            h.frame(build);
        }

        let after = *h.state::<ScrollState>(id).unwrap();
        let world_after = Vec2::new(
            (pivot_local.x + after.offset().x) / after.zoom(),
            (pivot_local.y + after.offset().y) / after.zoom(),
        );

        let dx = (world_after.x - world_before.x).abs();
        let dy = (world_after.y - world_before.y).abs();
        assert!(
            dx < 1e-2 && dy < 1e-2,
            "case {label}: inner-local world point drifted \
             before=({:.3},{:.3}) after=({:.3},{:.3}) \
             (zoom {} → {}, offset {:?} → {:?})",
            world_before.x,
            world_before.y,
            world_after.x,
            world_after.y,
            before.zoom(),
            after.zoom(),
            before.offset(),
            after.offset(),
        );
        let zoomed = pinches
            .iter()
            .fold(before.zoom(), |zoom, pinch| zoom * pinch);
        assert_eq!(
            after.zoom(),
            zoomed,
            "case {label}: the product of its pinches"
        );
    }
}

/// Pivot zoom can leave `offset` outside the natural range; a wheel-pan must not snap it back.
#[test]
fn pan_after_pivot_zoom_does_not_snap_out_of_range_offset() {
    let mut h = harness_kit::mono(SURFACE);
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::both()
                    .id(WidgetId::from_hash("xy"))
                    .zoom_config(ZoomConfig::default())
                    .size(200.0)
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
                    });
            });
    };
    h.frame(build);

    let id = WidgetId::from_hash("xy");
    h.frame(|ui| {
        build(ui);
        ui.with_state::<ScrollState, _>(id, |_, row| {
            row.set_offset(Vec2::new(0.0, -50.0));
        });
    });

    h.scroll(
        Vec2::new(50.0, 50.0),
        WheelDelta::pixels(Vec2::new(0.0, 5.0)),
    );
    h.frame(build);

    let after = *h.state::<ScrollState>(id).unwrap();
    assert_eq!(
        after.offset().y,
        -45.0,
        "wheel pan from out-of-range offset snapped: -50 + 5 should be -45, got {}",
        after.offset().y
    );

    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, -5.0))));
    h.frame(build);
    let after2 = *h.state::<ScrollState>(id).unwrap();
    assert_eq!(
        after2.offset().y,
        -45.0,
        "pan further out-of-range should be blocked at current ({}), got {}",
        -45.0,
        after2.offset().y
    );
}

#[test]
fn pivot_zoom_preserves_underflow_pan_range() {
    let mut h = harness_kit::mono(SURFACE);
    let build = |ui: &mut Ui| {
        Scroll::both()
            .id(WidgetId::from_hash("scroll"))
            .zoom_config(ZoomConfig::default())
            .size(200.0)
            .show(ui, |ui| {
                fixed_block(ui, WidgetId::from_hash("content"), 100.0, 100.0);
            });
    };
    h.frame(build);
    h.pinch(Vec2::new(50.0, 50.0), ZoomFactor::new(0.5).unwrap());
    h.frame(build);

    let id = WidgetId::from_hash("scroll");
    let zoomed = *h.state::<ScrollState>(id).unwrap();
    let expected_zoomed_offset = f32::midpoint(0.0, 50.0) - 50.0;
    assert_eq!(zoomed.zoom(), 0.5);
    assert_eq!(zoomed.offset().y, expected_zoomed_offset);

    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        0.0, -10.0,
    ))));
    h.frame(build);
    let panned = *h.state::<ScrollState>(id).unwrap();
    assert_eq!(panned.offset().y, expected_zoomed_offset - 10.0);
    assert_ne!(panned.offset().y, zoomed.offset().y);
}

#[test]
fn ctrl_touchpad_pixel_scroll_zooms_at_same_rate_as_wheel_lines() {
    use palantir_core::Modifiers;

    // Touchpad pixels under ctrl zoom: two lines' worth is two notches.
    let mut h = harness_kit::mono(SURFACE);
    let build_zoom = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::both()
                    .id(WidgetId::from_hash("zoomy"))
                    .zoom_config(ZoomConfig::default())
                    .size(200.0)
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("content"), 800.0, 800.0);
                    });
            });
    };
    h.frame(build_zoom);

    let scroll_id = WidgetId::from_hash("zoomy");
    let before_zoom = h.state::<ScrollState>(scroll_id).unwrap().zoom();

    // 1.03^-2 ≈ 0.9426.
    h.hover(scroll_id);
    h.hold_modifiers(Modifiers::CTRL);
    let line_px = TextStyle::stock(ColorScheme::Dark)
        .with_font_size(16.0)
        .line_height();
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        0.0,
        2.0 * line_px,
    ))));
    h.frame(build_zoom);

    let after_zoom = h.state::<ScrollState>(scroll_id).unwrap().zoom();
    let expected = before_zoom / (1.03_f32 * 1.03);
    assert_eq!(
        after_zoom, expected,
        "ctrl+touchpad zoom: expected {expected}, got {after_zoom}"
    );
}

#[test]
fn wheel_zoom_step_is_font_independent() {
    // One wheel line is one zoom notch regardless of font size.
    let expected = 1.0 / 1.03_f32;
    for font_size in [12.0_f32, 16.0, 24.0] {
        use palantir_core::Modifiers;

        let mut theme = harness_kit::theme();
        theme.base.text.font_size = font_size;
        let mut h: Harness = harness_kit::themed(SURFACE, theme);
        let build_zoom = |ui: &mut Ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |ui| {
                    Scroll::both()
                        .id(WidgetId::from_hash("fz"))
                        .zoom_config(ZoomConfig::default())
                        .size(200.0)
                        .show(ui, |ui| {
                            fixed_block(ui, WidgetId::from_hash("content"), 800.0, 800.0);
                        });
                });
        };
        h.frame(build_zoom);

        h.hover(WidgetId::from_hash("fz"));
        h.hold_modifiers(Modifiers::CTRL);
        h.on_input(InputEvent::Scroll(WheelDelta::notches(Vec2::new(0.0, 1.0))));
        h.frame(build_zoom);

        let scroll_id = WidgetId::from_hash("fz");
        let zoom = h.state::<ScrollState>(scroll_id).unwrap().zoom();
        assert_eq!(
            zoom, expected,
            "one wheel line is one zoom step at font_size {font_size}: expected {expected}, got {zoom}"
        );
    }
}

/// A person's setting of three lines per notch moves a wheel's pan to three lines and leaves its
/// zoom at one step, and a page per notch pans a page of the viewport.
#[test]
fn a_scroll_setting_moves_the_pan_and_not_the_zoom() {
    let turn = |lines: f32, pages: f32| {
        InputEvent::Scroll(WheelDelta {
            notches: Vec2::new(0.0, 1.0),
            lines: Vec2::new(0.0, lines),
            pages: Vec2::new(0.0, pages),
            ..WheelDelta::ZERO
        })
    };
    let id = WidgetId::from_hash("fz");
    let build_zoom = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Scroll::both()
                    .id(id)
                    .zoom_config(ZoomConfig::default())
                    .size(200.0)
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("content"), 800.0, 800.0);
                    });
            });
    };
    let run = |mods: Modifiers, event: InputEvent<'static>| {
        let mut h = harness_kit::mono(SURFACE);
        h.frame(build_zoom);
        h.hover(id);
        h.hold_modifiers(mods);
        h.on_input(event);
        h.frame(build_zoom);
        *h.state::<ScrollState>(id).unwrap()
    };

    let one_line = run(Modifiers::NONE, turn(1.0, 0.0)).offset().y;
    let three_lines = run(Modifiers::NONE, turn(3.0, 0.0)).offset().y;
    assert_eq!(three_lines, one_line * 3.0, "the pan reads the lines");
    // The bars' 12 px gutter leaves a viewport of 188 px: 0.875 × 188 = 164.5 against
    // 188 − 40 = 148.
    assert_eq!(run(Modifiers::NONE, turn(0.0, 1.0)).offset().y, 164.5);

    let one_step = run(Modifiers::CTRL, turn(1.0, 0.0)).zoom();
    assert_ne!(one_step, 1.0, "a notch zooms");
    assert_eq!(
        run(Modifiers::CTRL, turn(3.0, 0.0)).zoom(),
        one_step,
        "the zoom reads the notches"
    );
}

#[test]
fn line_wheel_step_scales_with_theme_font_size() {
    // One line pans `font_size * line_height_factor` on the 1/64-px grid: 16 × 1.2 = 19.203125.
    let cases: &[(&str, f32, f32, f32)] = &[
        ("default_16px_text", 16.0, 1.2, 1229.0 / 64.0),
        ("larger_24px_text", 24.0, 1.5, 36.0),
    ];
    for (label, font_size, line_height_factor, expected_px) in cases {
        let mut theme = harness_kit::theme();
        theme.base.text.font_size = *font_size;
        theme.base.text.line_height_factor = *line_height_factor;
        let mut h: Harness = harness_kit::themed(SURFACE, theme);
        let build_v = |ui: &mut Ui| build(ui, 200.0, 800.0);
        h.frame(build_v);
        h.scroll(
            Vec2::new(50.0, 50.0),
            WheelDelta::notches(Vec2::new(0.0, 1.0)),
        );
        h.frame(build_v);

        let scroll_id = WidgetId::from_hash("scroll");
        let offset_y = h.state::<ScrollState>(scroll_id).unwrap().offset().y;
        assert_eq!(
            offset_y, *expected_px,
            "case: {label} — expected {expected_px} px after 1 line wheel, got {offset_y}"
        );
    }
}

/// `Scroll::zoom_by` clamps like a pinch.
#[test]
fn zoom_by_scales_and_clamps_into_the_configured_range() {
    let config = ZoomConfig::default();
    let (min_zoom, max_zoom) = (config.min(), config.max());
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| zoom_driven(ui, &[1.0]));
    assert_eq!(
        read_state(&h).zoom(),
        1.0,
        "premise: an identity request is a no-op",
    );

    h.frame(|ui| zoom_driven(ui, &[1.5]));
    assert_eq!(read_state(&h).zoom(), 1.5, "the factor multiplies the zoom");

    h.frame(|ui| zoom_driven(ui, &[2.0]));
    assert_eq!(
        read_state(&h).zoom(),
        3.0,
        "and multiplies again, from where the last frame left it",
    );

    for _ in 0..40 {
        h.frame(|ui| zoom_driven(ui, &[2.0]));
    }
    assert_eq!(read_state(&h).zoom(), max_zoom, "clamped at the top");

    for _ in 0..80 {
        h.frame(|ui| zoom_driven(ui, &[0.5]));
    }
    assert_eq!(read_state(&h).zoom(), min_zoom, "and at the bottom");
}

#[test]
fn zoom_by_composes_across_calls() {
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| zoom_driven(ui, &[1.0]));
    h.frame(|ui| zoom_driven(ui, &[1.5, 2.0]));
    assert_eq!(
        read_state(&h).zoom(),
        3.0,
        "1.5 then 2.0 is one factor of 3"
    );
}

/// Zoom needs both axes to pan.
#[test]
fn zoomable_needs_both_axes() {
    for scroll in [Scroll::vertical, Scroll::horizontal] {
        panics::assert_with("a zoomable scroll must pan on both axes", || {
            let _ = scroll().zoom_config(ZoomConfig::default());
        });
        panics::assert_with("a zoomable scroll must pan on both axes", || {
            let _ = scroll().zoom_config(ZoomConfig::default());
        });
    }
}

/// The offset band reaches both ends of zoomed content inside padding (200×200 viewport, padding
/// 10, content 400×400, zoom 2).
#[test]
fn zoomed_padding_keeps_both_content_ends_reachable() {
    let scroll_id = WidgetId::from_hash("scroll");
    let content_id = WidgetId::from_hash("content");
    let show = |ui: &mut Ui| {
        Scroll::both()
            .id(scroll_id)
            .zoom_config(ZoomConfig::default())
            .padding(10.0)
            .size(200.0)
            .show(ui, |ui| fixed_block(ui, content_id, 400.0, 400.0));
    };
    let mut h = harness_kit::mono(SURFACE);
    h.frame(show);
    let twice = ZoomFactor::new(2.0).unwrap();
    h.command(|commands| Scroll::zoom_by(commands, scroll_id, twice));
    h.frame(show);
    let gutter = 200.0 - 2.0 * 10.0 - h.rect(content_id).unwrap().size.w;
    let shown = 200.0 - gutter - 2.0 * 10.0;

    for (pan, offset, edge) in [
        (Vec2::splat(-1e4), 0.0, 10.0),
        (Vec2::splat(1e4), 800.0 - shown, 10.0 + shown),
    ] {
        h.command(|commands| Scroll::pan_by(commands, scroll_id, pan));
        h.frame(show);
        h.frame(show);
        assert_eq!(
            h.state::<ScrollState>(scroll_id).unwrap().offset(),
            Vec2::splat(offset)
        );
        let laid = h.layout_rect(content_id);
        let transform = h.window().response_for(content_id).transform;
        let start = transform.apply_point(laid.unwrap().min);
        let end = transform.apply_point(laid.unwrap().max());
        let reached = if offset == 0.0 { start } else { end };
        assert_eq!(reached, Vec2::splat(edge), "panned by {pan:?}");
    }
}

#[test]
fn zoom_config_clamps_to_its_own_range() {
    let id = WidgetId::from_hash("ranged");
    for (config, want) in [
        (ZoomConfig::default(), 0.25),
        (ZoomConfig::new(0.5..=2.0, 1.25), 0.5),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        let build = |ui: &mut Ui| {
            Scroll::both()
                .id(id)
                .zoom_config(config)
                .size(200.0)
                .show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("ranged-content"), 100.0, 100.0);
                });
        };
        h.frame(build);
        h.pinch(Vec2::new(50.0, 50.0), ZoomFactor::new(0.25).unwrap());
        h.frame(build);
        assert_eq!(h.state::<ScrollState>(id).unwrap().zoom(), want);
    }
}

/// `Ctrl` zooms only the Ctrl wheel, `Always` both, `PinchOnly` neither.
#[test]
fn zoom_modifier_picks_which_wheel_zooms() {
    use crate::widgets::scroll::zoom_config::ZoomModifier;
    use palantir_core::Modifiers;

    let id = WidgetId::from_hash("modded");
    let step = 1.0 / 1.03_f32;
    for (modifier, bare, ctrl) in [
        (ZoomModifier::Ctrl, 1.0, step),
        (ZoomModifier::Always, step, step),
        (ZoomModifier::PinchOnly, 1.0, 1.0),
    ] {
        let ctrl_held = Modifiers::CTRL;
        for (held, want) in [(Modifiers::NONE, bare), (ctrl_held, ctrl)] {
            let mut h = harness_kit::mono(SURFACE);
            let config = ZoomConfig::default().with_modifier(modifier);
            let build = |ui: &mut Ui| {
                Scroll::both()
                    .id(id)
                    .zoom_config(config)
                    .size(200.0)
                    .show(ui, |ui| {
                        fixed_block(ui, WidgetId::from_hash("modded-content"), 800.0, 800.0);
                    });
            };
            h.frame(build);
            h.hover(id);
            h.hold_modifiers(held);
            h.on_input(InputEvent::Scroll(WheelDelta::notches(Vec2::new(0.0, 1.0))));
            h.frame(build);
            assert_eq!(
                h.state::<ScrollState>(id).unwrap().zoom(),
                want,
                "{modifier:?} with {held:?}",
            );
        }
    }
}

/// A 2× pinch at (50, 50) over 200×200: offset 50 under `Pointer`, and under `Center` the center of
/// the viewport, which a gutter of 12 leaves 188 of: 94. Padding of 20 around leaves 148, and the
/// offset is the 74 from where the content starts.
#[test]
fn zoom_pivot_picks_the_point_a_step_holds() {
    use crate::widgets::scroll::zoom_config::ZoomPivot;

    let id = WidgetId::from_hash("pivoted");
    for (pivot, padding, want) in [
        (ZoomPivot::Pointer, 0.0, 50.0),
        (ZoomPivot::Center, 0.0, 94.0),
        (ZoomPivot::Center, 20.0, 74.0),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        let config = ZoomConfig::default().with_pivot(pivot);
        let build = |ui: &mut Ui| {
            Scroll::both()
                .id(id)
                .zoom_config(config)
                .padding(padding)
                .size(200.0)
                .show(ui, |ui| {
                    fixed_block(ui, WidgetId::from_hash("pivoted-content"), 800.0, 800.0);
                });
        };
        h.frame(build);
        h.pinch(Vec2::new(50.0, 50.0), ZoomFactor::new(2.0).unwrap());
        h.frame(build);
        let state = h.state::<ScrollState>(id);
        assert_eq!(state.unwrap().zoom(), 2.0, "{pivot:?}");
        assert_eq!(state.unwrap().offset(), Vec2::splat(want), "{pivot:?}");
    }
}

/// Scroll state read and written from outside, and a stored zoom outliving the config it was set
/// under: a narrowed range pulls it in and a scroll that stops zooming returns to 1, each holding
/// the content point at the viewport's corner, so the offset scales with it: (120, 80) at zoom 2
/// is (90, 60) at 1.5 and (60, 40) at 1. A zoom set from outside holds that point too: (60, 40)
/// at 1 is (240, 160) at 4, which a 0.5..=3 range clamps to (180, 120) at 3.
#[test]
fn a_narrowed_or_dropped_config_coerces_the_stored_zoom() {
    let id = WidgetId::from_hash("scroll");
    let record = |ui: &mut Ui, config: Option<ZoomConfig>| {
        let mut scroll = Scroll::both().id(id).size(200.0);
        if let Some(config) = config {
            scroll = scroll.zoom_config(config);
        }
        scroll.show(ui, |ui| {
            fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
        });
    };
    let mut h = harness_kit::mono(SURFACE);
    assert_eq!(
        (Scroll::offset(h.window(), id), Scroll::zoom(h.window(), id)),
        (Vec2::ZERO, 1.0),
        "before the first frame",
    );
    h.frame(|ui| zoom_driven(ui, &[1.0]));
    h.frame(|ui| zoom_driven(ui, &[2.0]));
    h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(120.0, 80.0)));
    assert_eq!(
        (Scroll::offset(h.window(), id), Scroll::zoom(h.window(), id)),
        (Vec2::new(120.0, 80.0), 2.0),
    );

    h.frame(|ui| record(ui, Some(ZoomConfig::new(0.5..=1.5, 1.03))));
    assert_eq!(
        (Scroll::offset(h.window(), id), Scroll::zoom(h.window(), id)),
        (Vec2::new(90.0, 60.0), 1.5),
        "the narrowed range",
    );
    h.frame(|ui| record(ui, None));
    assert_eq!(
        (Scroll::offset(h.window(), id), Scroll::zoom(h.window(), id)),
        (Vec2::new(60.0, 40.0), 1.0),
        "no config",
    );

    h.command(|commands| Scroll::set_zoom(commands, id, 4.0));
    assert_eq!(
        (Scroll::offset(h.window(), id), Scroll::zoom(h.window(), id)),
        (Vec2::new(240.0, 160.0), 4.0),
        "set from outside",
    );
    h.frame(|ui| record(ui, Some(ZoomConfig::new(0.5..=3.0, 1.03))));
    assert_eq!(
        (Scroll::offset(h.window(), id), Scroll::zoom(h.window(), id)),
        (Vec2::new(180.0, 120.0), 3.0),
        "clamped by its range",
    );
}

/// A pointer that leaves right behind a pinch leaves the zoom its pivot, whether a frame ran between
/// the two or not: doubled about (5, 5) from offset 0, the view moves by 5 * 2 - 5 = 5.
#[test]
fn a_pointer_that_leaves_behind_a_pinch_keeps_the_pivot() {
    for frame_between in [false, true] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| zoom_driven(ui, &[]));
        h.hover(Vec2::splat(5.0));
        h.frame(|ui| zoom_driven(ui, &[]));
        h.on_input(InputEvent::Pinch(ZoomFactor::new(2.0).unwrap()));
        if frame_between {
            h.frame(|ui| zoom_driven(ui, &[]));
        }
        h.on_input(InputEvent::PointerLeft);
        h.frame(|ui| zoom_driven(ui, &[]));
        let state = read_state(&h);
        assert_eq!(state.zoom(), 2.0);
        assert_eq!(state.offset(), Vec2::splat(5.0), "between: {frame_between}");
    }
}

/// A zoom the pointer does not make over the scroll holds the view's center: doubled from a toolbar
/// at (300, 100), beside a scroll of 200 whose gutter of 12 leaves 188, it pans by 94, where a pivot
/// at the pointer panned by 300. With the pointer over the scroll it holds the point there.
#[test]
fn a_zoom_asked_from_beside_the_scroll_holds_its_center() {
    for (pointer, want) in [
        (Some((300.0, 100.0)), Vec2::splat(94.0)),
        (Some((50.0, 50.0)), Vec2::splat(50.0)),
        (None, Vec2::splat(94.0)),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| zoom_driven(ui, &[]));
        if let Some(pointer) = pointer {
            h.hover(Vec2::from(pointer));
        }
        h.frame(|ui| zoom_driven(ui, &[2.0]));
        assert_eq!(read_state(&h).zoom(), 2.0);
        assert_eq!(read_state(&h).offset(), want, "{pointer:?}");
    }
}

/// The largest zoom an `f32` holds is a zoom to the end of the range: from 0.5 at offset 0 it stays
/// there, where 0 times an infinite ratio was no number, and from 1 at 100 the range's 10 restates
/// it as 1000.
#[test]
fn a_zoom_past_every_range_lands_on_its_end() {
    let id = WidgetId::from_hash("scroll");
    for (zoom, offset, want) in [(0.5, 0.0, 0.0), (1.0, 100.0, 1000.0)] {
        let mut h = harness_kit::mono(SURFACE);
        h.prime(2, |ui| zoom_driven(ui, &[]));
        h.command(|commands| Scroll::set_zoom(commands, id, zoom));
        h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(offset, 0.0)));
        h.frame(|ui| zoom_driven(ui, &[]));
        h.command(|commands| Scroll::set_zoom(commands, id, f32::MAX));
        h.frame(|ui| zoom_driven(ui, &[]));
        assert_eq!(read_state(&h).zoom(), 10.0);
        assert_eq!(read_state(&h).offset(), Vec2::new(want, 0.0), "from {zoom}");
    }
}

/// A scroll that zooms takes a pinch whatever `sense` its caller set, before the zoom or after it.
/// A pinch by 1.5 from a zoom of 1 is 1.5.
#[test]
fn a_sense_set_after_the_zoom_keeps_the_pinch() {
    let id = WidgetId::from_hash("zoomed");
    let setters: [fn(Scroll<'static>) -> Scroll<'static>; 2] = [
        |scroll| {
            scroll
                .sense(Sense::CLICK)
                .zoom_config(ZoomConfig::default())
        },
        |scroll| {
            scroll
                .zoom_config(ZoomConfig::default())
                .sense(Sense::CLICK)
        },
    ];
    for (idx, set) in setters.into_iter().enumerate() {
        let mut h = harness_kit::mono(UVec2::new(400, 400));
        let record = |ui: &mut Ui| {
            set(Scroll::both().id(id).size(200.0)).show(ui, |ui| {
                fixed_block(ui, WidgetId::from_hash("content"), 400.0, 400.0);
            });
        };
        h.frame(record);
        h.hover(Vec2::new(50.0, 50.0));
        h.on_input(InputEvent::Pinch(ZoomFactor::new(1.5).unwrap()));
        h.frame(record);
        assert_eq!(Scroll::zoom(h.window(), id), 1.5, "order {idx}");
    }
}
