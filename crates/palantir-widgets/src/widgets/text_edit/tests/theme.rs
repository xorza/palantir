use palantir_core::internals::domain;
use palantir_core::suite_internals::panic_probe;
use palantir_core::{AnimationSpec, Recording};

use crate::theme::Theme;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::menu::Menu;
use crate::widgets::text_edit::field_edit::Face;
use crate::widgets::text_edit::tests::*;
use palantir_core::internals::{BoxGeometry, ClosedGeometry, LINE_HEIGHT_FACTOR};
use palantir_core::parts::{ClosedPaint, LoweredPaint};
use palantir_core::{ColorScheme, GlyphFont, TextStyle, TextStyleOverrides};

/// A label and a text read `theme.text`, 22 px leading 2 × 22 = 44, and a field its own look's
/// override of both, 24 px leading 3 × 24 = 72.
#[test]
fn each_text_widget_reads_its_own_theme_path() {
    use crate::widgets::button::Button;
    use crate::widgets::text::Text;
    use palantir_core::parts::ShapeRecord;

    let mut h = Harness::mono(UVec2::new(600, 200));
    let theme = h.ui_mut().theme_mut();
    theme.text.font_size = 22.0;
    theme.text.line_height_factor = 2.0;
    let theme = h.ui_mut().theme_part_mut::<WidgetsTheme>();
    theme.text_edit.looks.normal.text = TextStyleOverrides::NONE
        .with_font_size(24.0)
        .with_line_height_factor(3.0);
    let mut buf = String::from("hi");

    let [button_node, text_node, edit_node] = h.frame_value(|ui| {
        Panel::vstack()
            .auto_id()
            .show(ui, |ui| {
                [
                    Button::new()
                        .id(WidgetId::from_hash("btn"))
                        .label("hi")
                        .size((80.0, 40.0))
                        .show(ui)
                        .node(ui),
                    Text::new("hi").auto_id().show(ui).node(ui),
                    TextEdit::live(ui, WidgetId::from_hash("ed"), &mut buf)
                        .size((180.0, 40.0))
                        .show(ui)
                        .node(ui),
                ]
            })
            .inner
    });
    for (label, node, want) in [
        ("button label", button_node, (22.0, 44.0)),
        ("text", text_node, (22.0, 44.0)),
        ("field", edit_node, (24.0, 72.0)),
    ] {
        let metrics = painted_shapes(h.ui(), node).find_map(|s| match s {
            ShapeRecord::Text { font, .. } => Some((font.font_size, font.line_height)),
            _ => None,
        });
        assert_eq!(metrics, Some(want), "{label}");
    }
}

#[test]
fn theme_text_color_used_when_text_widget_does_not_override() {
    use crate::widgets::text::Text;
    use palantir_core::RgbaF32;
    use palantir_core::parts::ShapeRecord;

    let mut h = Harness::mono(NARROW);
    h.ui_mut().theme_mut().text.color = RgbaF32::srgb(1.0, 0.0, 0.0);

    let node = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| Text::new("hi").auto_id().show(ui).node(ui))
            .inner
    });
    let color = painted_shapes(h.ui(), node)
        .find_map(|s| match s {
            ShapeRecord::Text { color, .. } => Some(*color),
            _ => None,
        })
        .unwrap();
    assert_eq!(RgbaF32::from(color), RgbaF32::srgb(1.0, 0.0, 0.0));
}

#[test]
fn text_widget_color_override_wins_over_theme() {
    use crate::widgets::text::Text;
    use palantir_core::RgbaF32;
    use palantir_core::parts::ShapeRecord;

    let mut h = Harness::mono(NARROW);
    h.ui_mut().theme_mut().text.color = RgbaF32::srgb(1.0, 0.0, 0.0);

    let node = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                Text::new("hi")
                    .auto_id()
                    .style(
                        &TextStyle::stock(ColorScheme::Dark)
                            .with_color(RgbaF32::srgb(0.0, 1.0, 0.0)),
                    )
                    .show(ui)
                    .node(ui)
            })
            .inner
    });
    let color = painted_shapes(h.ui(), node)
        .find_map(|s| match s {
            ShapeRecord::Text { color, .. } => Some(*color),
            _ => None,
        })
        .unwrap();
    assert_eq!(RgbaF32::from(color), RgbaF32::srgb(0.0, 1.0, 0.0));
}

/// A size or leading of a theme's own that is no length stops the frame that reads it, in a label
/// and in a field.
#[test]
fn a_face_that_is_no_length_panics() {
    use crate::widgets::text::Text;

    for (font_size, line_height_factor) in [
        (-1.0, 1.2),
        (f32::NAN, 1.2),
        (f32::INFINITY, 1.2),
        (16.0, -1.0),
        (16.0, f32::NAN),
        (16.0, f32::INFINITY),
    ] {
        let style = TextStyle {
            font_size,
            line_height_factor,
            ..TextStyle::stock(ColorScheme::Dark)
        };
        panic_probe::assert_panics_with(domain::LENGTH_RULE, || {
            Harness::mono(NARROW).frame(|ui| {
                Text::new("label").auto_id().style(&style).show(ui);
            });
        });
        panic_probe::assert_panics_with(domain::LENGTH_RULE, || {
            let mut h = Harness::mono(NARROW);
            h.ui_mut().theme_mut().text = style;
            h.frame(|ui| {
                TextEdit::new("").auto_id().show(ui);
            });
        });
    }
}

#[test]
fn a_face_too_small_to_draw_records_no_text_or_shaping_state() {
    use crate::widgets::text::Text;
    use crate::widgets::text_edit::TextEditState;
    use palantir_core::parts::ShapeRecord;
    use palantir_core::widget::domain::EPS;

    let cases = [
        ("zero font", 0.0, 1.2),
        ("sub-epsilon font", EPS * 0.5, 1.2),
        ("epsilon font", EPS, 1.2),
        ("zero line height", 16.0, 0.0),
        ("sub-epsilon line height", 16.0, EPS / 32.0),
        ("epsilon line height", 16.0, EPS / 16.0),
    ];

    for (label, font_size, line_height_factor) in cases {
        let style = TextStyle {
            font_size,
            line_height_factor,
            ..TextStyle::stock(ColorScheme::Dark)
        };
        let editor_id = WidgetId::from_hash("invalid editor");
        let mut h = Harness::mono(UVec2::new(600, 200));
        let mut buf = String::from("editable");

        // One renderable frame first, so the unrenderable one has state to lose.
        h.frame(|ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                TextEdit::live(ui, editor_id, &mut buf)
                    .size((180.0, 40.0))
                    .show(ui);
            });
        });
        h.ui_mut()
            .with_state::<TextEditState, _>(editor_id, |_, state| {
                state.edit.caret = TextPos::downstream(4);
                state.edit.selection = Some(1);
            });

        h.ui_mut()
            .theme_part_mut::<WidgetsTheme>()
            .text_edit
            .looks
            .normal
            .text = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_line_height_factor(line_height_factor);
        let calls = h.ui().shaper().measure_calls();

        let nodes = h.frame_value(|ui| {
            Panel::vstack()
                .auto_id()
                .show(ui, |ui| {
                    [
                        Text::new("label").style(&style).show(ui).node(ui),
                        TextEdit::live(ui, editor_id, &mut buf)
                            .size((180.0, 40.0))
                            .show(ui)
                            .node(ui),
                    ]
                })
                .inner
        });

        for node in nodes {
            assert!(
                painted_shapes(h.ui(), node)
                    .all(|shape| !matches!(shape, ShapeRecord::Text { .. })),
                "{label}: invalid text entered the recorded shape stream",
            );
        }
        assert_eq!(
            h.ui().shaper().measure_calls(),
            calls,
            "{label}: invalid text reached the shaper",
        );
        // `show` moves the state row out and back; this is its only early return and must hand
        // the row back, not `Default`.
        let state = h.state::<TextEditState>(editor_id);
        assert_eq!(
            state.unwrap().edit.caret.byte,
            4,
            "{label}: caret lost on the early return"
        );
        assert_eq!(
            state.unwrap().edit.selection,
            Some(1),
            "{label}: selection lost on the early return",
        );

        // It records no menu, so an open one is no session of its.
        for look in h
            .ui_mut()
            .theme_part_mut::<WidgetsTheme>()
            .text_edit
            .looks
            .each_mut()
        {
            look.text = TextStyleOverrides::NONE
                .with_font_size(font_size)
                .with_line_height_factor(line_height_factor);
        }
        h.command(|commands| Menu::open_at(commands, editor_id, Vec2::ZERO));
        let edited = h.frame_value(|ui| TextEdit::live(ui, editor_id, &mut buf).show(ui));
        assert!(!edited.focused, "{label}");
        assert!(!Menu::is_open(h.ui(), editor_id), "{label}");
    }
}

#[test]
fn textedit_style_override_replaces_default_theme() {
    use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
    use palantir_core::parts::ShapeRecord;
    use palantir_core::{StatefulLook, WidgetLook};

    for (label, factor, expected_line_height) in [
        ("mult_3x_override", 3.0_f32, 48.0_f32),
        ("mult_2x_override", 2.0_f32, 32.0_f32),
    ] {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("hi");
        let style = TextEditTheme {
            looks: StatefulLook {
                normal: WidgetLook {
                    text: TextStyleOverrides::NONE.with_line_height_factor(factor),
                    ..Theme::stock(ColorScheme::Dark)
                        .widgets
                        .text_edit
                        .looks
                        .normal
                },
                ..Theme::stock(ColorScheme::Dark).widgets.text_edit.looks
            },
            ..Theme::stock(ColorScheme::Dark).widgets.text_edit
        };
        let leaf = h.frame_value(|ui| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    TextEdit::live(ui, WidgetId::from_hash("ed"), &mut buf)
                        .style(&style)
                        .size((180.0, 40.0))
                        .show(ui)
                        .node(ui)
                })
                .inner
        });
        let line_height = painted_shapes(h.ui(), leaf)
            .find_map(|s| match s {
                ShapeRecord::Text { font, .. } => Some(font.line_height),
                _ => None,
            })
            .unwrap();
        assert_eq!(line_height, expected_line_height, "case: {label}");
    }
}

#[test]
fn pushed_shape_carries_default_line_height_from_theme() {
    use palantir_core::parts::ShapeRecord;
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hi");
    let leaf_node = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::live(ui, WidgetId::from_hash("ed"), &mut buf)
                    .size((180.0, 40.0))
                    .show(ui)
                    .node(ui)
            })
            .inner
    });
    let text_shape = painted_shapes(h.ui(), leaf_node).find_map(|s| match s {
        ShapeRecord::Text { font, .. } => Some((font.font_size, font.line_height)),
        _ => None,
    });
    let (font_size, line_height) =
        text_shape.expect("TextEdit pushes a ShapeRecord::Text for non-empty buffer");
    assert_eq!(font_size, 16.0);
    // 16 × 1.2 = 19.2 on the shaper's 1/64-px grid: 1228.8 64ths round to 1229.
    assert_eq!(
        line_height,
        (16.0 * LINE_HEIGHT_FACTOR * 64.0).round() / 64.0,
        "default line_height is font_size * LINE_HEIGHT_FACTOR on the 1/64 grid, got {line_height}"
    );
    assert_eq!(line_height, 19.203125);
}

#[test]
fn no_selection_paints_no_highlight_rect() {
    use palantir_core::parts::ShapeRecord;

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello");
    let body = |ui: &mut Ui, buf: &mut String| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::live(ui, WidgetId::from_hash("ed"), buf)
                    .size((180.0, 40.0))
                    .show(ui)
                    .node(ui)
            })
            .inner
    };
    h.frame(|ui| {
        body(ui, &mut buf);
    });
    h.click(Vec2::new(20.0, 20.0));
    let leaf = h.frame_value(|ui| body(ui, &mut buf));

    let rects: usize = painted_shapes(h.ui(), leaf)
        .filter(|s| {
            matches!(
                s,
                ShapeRecord::Closed {
                    geometry: ClosedGeometry::Box(BoxGeometry { .. }),
                    paint: ClosedPaint::Fill(LoweredPaint { .. })
                }
            )
        })
        .count();
    assert_eq!(rects, 1, "only caret should paint without selection");
}

#[test]
fn shift_end_paints_selection_highlight() {
    use palantir_core::parts::ShapeRecord;

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello");
    let body = |ui: &mut Ui, buf: &mut String| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::live(ui, WidgetId::from_hash("ed"), buf)
                    .size((180.0, 40.0))
                    .show(ui)
                    .node(ui)
            })
            .inner
    };
    h.frame(|ui| {
        body(ui, &mut buf);
    });
    h.click(Vec2::new(20.0, 20.0));
    h.key(Key::Home);
    h.frame(|ui| {
        body(ui, &mut buf);
    });
    h.hold_modifiers(Modifiers::SHIFT);
    h.key(Key::End);
    let leaf = h.frame_value(|ui| body(ui, &mut buf));

    let rects: Vec<_> = painted_shapes(h.ui(), leaf)
        .filter_map(|s| match s {
            ShapeRecord::Closed {
                geometry:
                    ClosedGeometry::Box(BoxGeometry {
                        local_rect: Some(r),
                        ..
                    }),
                paint: ClosedPaint::Fill(LoweredPaint { .. }),
            } => Some(*r),
            _ => None,
        })
        .collect();
    assert_eq!(rects.len(), 2, "expect selection wash + caret rect");
    let widest = rects.iter().map(|r| r.size.w).fold(0.0_f32, f32::max);
    // Five glyphs of 8 px.
    assert_eq!(widest, 40.0, "the wash spans the buffer");
}

#[test]
fn line_height_override_changes_caret_rect_height() {
    // Caret height tracks the theme `text` style's leading.
    use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
    use palantir_core::parts::ShapeRecord;
    use palantir_core::{StatefulLook, WidgetLook};

    fn caret_height(style: Option<&TextEditTheme>) -> f32 {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::new();
        let body = |ui: &mut Ui, buf: &mut String, style: Option<&TextEditTheme>| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    let mut e =
                        TextEdit::live(ui, WidgetId::from_hash("ed"), buf).size((180.0, 40.0));
                    if let Some(s) = style {
                        e = e.style(s);
                    }
                    e.show(ui).node(ui)
                })
                .inner
        };
        h.frame(|ui| {
            body(ui, &mut buf, style);
        });
        h.click(Vec2::new(20.0, 20.0));
        let leaf = h.frame_value(|ui| body(ui, &mut buf, style));
        painted_shapes(h.ui(), leaf)
            .find_map(|s| match s {
                ShapeRecord::Closed {
                    geometry:
                        ClosedGeometry::Box(BoxGeometry {
                            local_rect: Some(rect),
                            ..
                        }),
                    paint: ClosedPaint::Fill(LoweredPaint { .. }),
                } => Some(rect.size.h),
                _ => None,
            })
            .expect("focused TextEdit pushes a caret Overlay")
    }

    let default = caret_height(None);
    let doubled = caret_height(Some(&TextEditTheme {
        looks: StatefulLook {
            active: WidgetLook {
                text: TextStyleOverrides::NONE.with_line_height_factor(2.0),
                ..Theme::stock(ColorScheme::Dark)
                    .widgets
                    .text_edit
                    .looks
                    .active
            },
            ..Theme::stock(ColorScheme::Dark).widgets.text_edit.looks
        },
        ..Theme::stock(ColorScheme::Dark).widgets.text_edit
    }));
    let canonical_default: f32 = (16.0 * LINE_HEIGHT_FACTOR * 64.0).round() / 64.0;
    assert_eq!(
        default, canonical_default,
        "default caret height = canonical font_size * LINE_HEIGHT_FACTOR, got {default}"
    );
    assert_eq!(
        doubled, 32.0,
        "2.0 multiplier yields 32 px caret, got {doubled}"
    );
}

/// A field focused as it appears wears the focused look at once: its first pass wears the normal
/// one, its second the focused, and no frame showed the first, so nothing fades. The normal look
/// is 24 px and the focused 30.
#[test]
fn a_field_focused_as_it_appears_wears_the_focused_look() {
    let mut h = Harness::cold(NARROW);
    let theme = &mut h.ui_mut().theme_part_mut::<WidgetsTheme>().text_edit;
    theme.looks.normal.text = TextStyleOverrides::NONE.with_font_size(24.0);
    theme.looks.active.text = TextStyleOverrides::NONE.with_font_size(30.0);
    theme.defaults.transition = AnimationSpec::FAST;
    let id = WidgetId::from_hash("ed");
    let mut buf = String::from("hi");

    let (focused, node) = h.frame_value(|ui| {
        let focused = ui.focused() == Some(id);
        let response = TextEdit::live(ui, id, &mut buf).show(ui);
        if !focused {
            ui.set_focus(id);
        }
        (focused, response.node(ui))
    });
    assert!(focused, "the pass shown is the focused one");
    let font_size = painted_shapes(h.ui(), node).find_map(|shape| match shape {
        ShapeRecord::Text { font, .. } => Some(font.font_size),
        _ => None,
    });
    assert_eq!(font_size, Some(30.0));
}

/// A size and a line height must be lengths, and draw only above `EPS`, 0.0001: at it, or at 0, the
/// field has no face.
#[test]
fn a_face_too_small_to_draw_is_none() {
    let drawn = |font_size, line_height| {
        Face {
            font: GlyphFont::new(font_size).with_line_height(line_height),
            padding: Spacing::ZERO,
            caret_width: 1.0,
            text_align: None,
        }
        .drawn()
        .is_some()
    };
    for (font_size, line_height, want) in [
        (16.0, 20.0, true),
        (0.0002, 0.0002, true),
        (0.0001, 20.0, false),
        (16.0, 0.0001, false),
        (0.0, 0.0, false),
    ] {
        assert_eq!(
            drawn(font_size, line_height),
            want,
            "{font_size} / {line_height}"
        );
    }
    for (font_size, line_height) in [(f32::NAN, 20.0), (16.0, -1.0), (f32::INFINITY, 20.0)] {
        panic_probe::assert_panics_with(domain::LENGTH_RULE, || drawn(font_size, line_height));
    }
}
