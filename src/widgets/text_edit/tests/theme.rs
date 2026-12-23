use crate::animation::animation_spec::AnimationSpec;
use crate::shape::geometry::box_geometry::BoxGeometry;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::text_style::{LINE_HEIGHT_FACTOR, TextStyle};
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::widgets::menu::Menu;
use crate::widgets::text_edit::tests::*;

#[test]
fn each_text_widget_reads_its_own_theme_path_for_font_size() {
    use crate::shape::record::ShapeRecord;
    use crate::widgets::button::Button;
    use crate::widgets::text::Text;

    let mut h = Harness::mono(UVec2::new(600, 200));
    h.ui_mut().theme_mut().text.font_size = 22.0;
    h.ui_mut().theme_mut().text_edit.looks.normal.text =
        TextStyleOverrides::NONE.with_font_size(24.0);
    let mut buf = String::from("hi");

    let [btn_node, txt_node, ed_node] = h.frame_value(|ui| {
        Panel::vstack()
            .auto_id()
            .show(ui, |ui| {
                [
                    Button::new()
                        .id(WidgetId::from_hash("btn"))
                        .label("hi")
                        .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                        .show(ui)
                        .node(ui),
                    Text::new("hi").auto_id().show(ui).node(ui),
                    TextEdit::new(&mut buf)
                        .id(WidgetId::from_hash("ed"))
                        .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                        .show(ui)
                        .response
                        .node(ui),
                ]
            })
            .inner
    });
    let read_fs = |node: NodeId| -> f32 {
        painted_shapes(h.ui(), node)
            .find_map(|s| match s {
                ShapeRecord::Text { font, .. } => Some(font.font_size),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(
        read_fs(btn_node),
        22.0,
        "Button label falls back to theme.text"
    );
    assert_eq!(read_fs(txt_node), 22.0, "Text widget reads theme.text");
    assert_eq!(
        read_fs(ed_node),
        24.0,
        "TextEdit per-state override wins over theme.text"
    );
}

#[test]
fn theme_text_color_used_when_text_widget_does_not_override() {
    use crate::primitives::color::RgbaF32;
    use crate::shape::record::ShapeRecord;
    use crate::widgets::text::Text;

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
    use crate::primitives::color::RgbaF32;
    use crate::shape::record::ShapeRecord;
    use crate::widgets::text::Text;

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

#[test]
fn each_text_widget_reads_its_own_theme_path_for_line_height() {
    use crate::shape::record::ShapeRecord;
    use crate::widgets::button::Button;
    use crate::widgets::text::Text;

    let mut h = Harness::mono(UVec2::new(600, 200));
    h.ui_mut().theme_mut().text.line_height_factor = 2.0;
    h.ui_mut().theme_mut().text_edit.looks.normal.text =
        TextStyleOverrides::NONE.with_line_height_factor(3.0);
    let mut buf = String::from("hi");

    let [btn_node, txt_node, ed_node] = h.frame_value(|ui| {
        Panel::vstack()
            .auto_id()
            .show(ui, |ui| {
                [
                    Button::new()
                        .id(WidgetId::from_hash("btn"))
                        .label("hi")
                        .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                        .show(ui)
                        .node(ui),
                    Text::new("hi").auto_id().show(ui).node(ui),
                    TextEdit::new(&mut buf)
                        .id(WidgetId::from_hash("ed"))
                        .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                        .show(ui)
                        .response
                        .node(ui),
                ]
            })
            .inner
    });
    let read_lh = |node: NodeId| -> f32 {
        painted_shapes(h.ui(), node)
            .find_map(|s| match s {
                ShapeRecord::Text { font, .. } => Some(font.line_height),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(
        read_lh(btn_node),
        16.0 * 2.0,
        "Button label falls back to theme.text"
    );
    assert_eq!(read_lh(txt_node), 16.0 * 2.0, "Text reads theme.text");
    assert_eq!(
        read_lh(ed_node),
        16.0 * 3.0,
        "TextEdit per-state override wins over theme.text"
    );
}

#[test]
fn invalid_runtime_metrics_record_no_text_or_shaping_state() {
    use crate::primitives::math::domain::EPS;
    use crate::shape::record::ShapeRecord;
    use crate::widgets::text::Text;
    use crate::widgets::text_edit::TextEditState;

    let cases = [
        ("zero font", 0.0, 1.2),
        ("negative font", -1.0, 1.2),
        ("sub-epsilon font", EPS * 0.5, 1.2),
        ("epsilon font", EPS, 1.2),
        ("NaN font", f32::NAN, 1.2),
        ("infinite font", f32::INFINITY, 1.2),
        ("zero line height", 16.0, 0.0),
        ("negative line height", 16.0, -1.0),
        ("sub-epsilon line height", 16.0, EPS / 32.0),
        ("epsilon line height", 16.0, EPS / 16.0),
        ("NaN line height", 16.0, f32::NAN),
        ("infinite line height", 16.0, f32::INFINITY),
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
                TextEdit::new(&mut buf)
                    .id(editor_id)
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui);
            });
        });
        h.ui_mut()
            .with_state::<TextEditState, _>(editor_id, |_, st| {
                st.edit.caret = TextPos::downstream(4);
                st.edit.selection = Some(1);
            });

        h.ui_mut().theme_mut().text_edit.looks.normal.text = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_line_height_factor(line_height_factor);
        let calls = h.ui().shaper().measure_calls();

        let nodes = h.frame_value(|ui| {
            Panel::vstack()
                .auto_id()
                .show(ui, |ui| {
                    [
                        Text::new("label").style(&style).show(ui).node(ui),
                        TextEdit::new(&mut buf)
                            .id(editor_id)
                            .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                            .show(ui)
                            .response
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
        let st = h.state::<TextEditState>(editor_id);
        assert_eq!(
            st.unwrap().edit.caret.byte,
            4,
            "{label}: caret lost on the early return"
        );
        assert_eq!(
            st.unwrap().edit.selection,
            Some(1),
            "{label}: selection lost on the early return",
        );

        // It records no menu, so an open one is no session of its.
        for look in h.ui_mut().theme_mut().text_edit.looks.each_mut() {
            look.text = TextStyleOverrides::NONE
                .with_font_size(font_size)
                .with_line_height_factor(line_height_factor);
        }
        Menu::open_at(h.ui_mut(), editor_id, Vec2::ZERO);
        let edited = h.frame_value(|ui| TextEdit::new(&mut buf).id(editor_id).show(ui));
        assert!(!edited.response.focused, "{label}");
        assert!(!Menu::is_open(h.ui(), editor_id), "{label}");
    }
}

#[test]
fn textedit_style_override_replaces_default_theme() {
    use crate::shape::record::ShapeRecord;
    use crate::theme::look::WidgetLook;
    use crate::theme::look::stateful_look::StatefulLook;
    use crate::theme::text_edit::TextEditTheme;

    for (label, factor, expected_lh) in [
        ("mult_3x_override", 3.0_f32, 48.0_f32),
        ("mult_2x_override", 2.0_f32, 32.0_f32),
    ] {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::from("hi");
        let style = TextEditTheme {
            looks: StatefulLook {
                normal: WidgetLook {
                    text: TextStyleOverrides::NONE.with_line_height_factor(factor),
                    ..Theme::stock(ColorScheme::Dark).text_edit.looks.normal
                },
                ..Theme::stock(ColorScheme::Dark).text_edit.looks
            },
            ..Theme::stock(ColorScheme::Dark).text_edit
        };
        let leaf = h.frame_value(|ui| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    TextEdit::new(&mut buf)
                        .id(WidgetId::from_hash("ed"))
                        .style(&style)
                        .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                        .show(ui)
                        .response
                        .node(ui)
                })
                .inner
        });
        let lh = painted_shapes(h.ui(), leaf)
            .find_map(|s| match s {
                ShapeRecord::Text { font, .. } => Some(font.line_height),
                _ => None,
            })
            .unwrap();
        assert_eq!(lh, expected_lh, "case: {label}");
    }
}

#[test]
fn pushed_shape_carries_default_line_height_from_theme() {
    use crate::shape::record::ShapeRecord;
    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hi");
    let leaf_node = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::new(&mut buf)
                    .id(WidgetId::from_hash("ed"))
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui)
                    .response
                    .node(ui)
            })
            .inner
    });
    let text_shape = painted_shapes(h.ui(), leaf_node).find_map(|s| match s {
        ShapeRecord::Text { font, .. } => Some((font.font_size, font.line_height)),
        _ => None,
    });
    let (fs, lh) = text_shape.expect("TextEdit pushes a ShapeRecord::Text for non-empty buffer");
    assert_eq!(fs, 16.0);
    // 16 × 1.2 = 19.2 on the shaper's 1/64-px grid: 1228.8 64ths round to 1229.
    assert_eq!(
        lh,
        (16.0 * LINE_HEIGHT_FACTOR * 64.0).round() / 64.0,
        "default line_height is font_size * LINE_HEIGHT_FACTOR on the 1/64 grid, got {lh}"
    );
    assert_eq!(lh, 19.203125);
}

#[test]
fn no_selection_paints_no_highlight_rect() {
    use crate::shape::record::ShapeRecord;

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello");
    let body = |ui: &mut Ui, buf: &mut String| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::new(buf)
                    .id(WidgetId::from_hash("ed"))
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui)
                    .response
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
    use crate::shape::record::ShapeRecord;

    let mut h = Harness::mono(NARROW);
    let mut buf = String::from("hello");
    let body = |ui: &mut Ui, buf: &mut String| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::new(buf)
                    .id(WidgetId::from_hash("ed"))
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui)
                    .response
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
    let widths: Vec<f32> = rects.iter().map(|r| r.size.w).collect();
    let max_w = widths.iter().copied().fold(0.0_f32, f32::max);
    assert!(
        max_w >= 40.0 - 1e-3,
        "selection wash spans buffer, got {max_w}"
    );
}

#[test]
fn line_height_override_changes_caret_rect_height() {
    // Caret height tracks the theme `text` style's leading.
    use crate::shape::record::ShapeRecord;
    use crate::theme::look::WidgetLook;
    use crate::theme::look::stateful_look::StatefulLook;
    use crate::theme::text_edit::TextEditTheme;

    fn caret_height(style: Option<&TextEditTheme>) -> f32 {
        let mut h = Harness::mono(NARROW);
        let mut buf = String::new();
        let body = |ui: &mut Ui, buf: &mut String, style: Option<&TextEditTheme>| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    let mut e = TextEdit::new(buf)
                        .id(WidgetId::from_hash("ed"))
                        .size((Sizing::fixed(180.0), Sizing::fixed(40.0)));
                    if let Some(s) = style {
                        e = e.style(s);
                    }
                    e.show(ui).response.node(ui)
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
                ..Theme::stock(ColorScheme::Dark).text_edit.looks.active
            },
            ..Theme::stock(ColorScheme::Dark).text_edit.looks
        },
        ..Theme::stock(ColorScheme::Dark).text_edit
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
    let theme = &mut h.ui_mut().theme_mut().text_edit;
    theme.looks.normal.text = TextStyleOverrides::NONE.with_font_size(24.0);
    theme.looks.active.text = TextStyleOverrides::NONE.with_font_size(30.0);
    theme.defaults.transition = AnimationSpec::FAST;
    let id = WidgetId::from_hash("ed");
    let mut buf = String::from("hi");

    let (focused, node) = h.frame_value(|ui| {
        let focused = ui.focus() == Some(id);
        let response = TextEdit::new(&mut buf).id(id).show(ui).response;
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
