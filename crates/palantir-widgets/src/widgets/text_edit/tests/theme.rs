use crate::tests_kit::panics;
use crate::widgets::button::Button;
use crate::widgets::menu::Menu;
use crate::widgets::text::Text;
use crate::widgets::text_edit::field_edit::Face;
use crate::widgets::text_edit::tests::*;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use palantir_core::widget::domain::EPS;
use palantir_core::{
    AnimationSpec, ClipMode, ColorScheme, GlyphFont, RgbaF32, SrgbaU8, TextShaper, TextStyle,
    TextStyleOverrides,
};
use palantir_render::DrawnFill;

const LENGTH_RULE: &str = "a length must be finite and not negative";

const ED: WidgetId = WidgetId::named("ed");

/// The stock field's theme whose looks at rest and with the focus override `text`.
fn reading(text: TextStyleOverrides) -> TextEditTheme {
    let mut theme = harness_kit::theme().widgets.text_edit;
    theme.looks.normal.text = text;
    theme.looks.active.text = text;
    theme
}

/// Two frames of a field over `buf`, a click between them that focuses it.
fn clicked(buf: &str, style: Option<&TextEditTheme>) -> Harness {
    let mut h = harness_kit::mono(NARROW);
    let mut record = |ui: &mut Ui| {
        let edit = TextEdit::new(buf).id(ED).style(style);
        edit.size((180.0, 40.0)).show(ui);
    };
    h.frame(&mut record);
    h.click(Vec2::new(20.0, 20.0));
    h.frame(&mut record);
    h
}

/// A label and a text read `theme.text`, 22 px leading 2 × 22 = 44, and a field its own look's
/// override of both, 24 px leading 3 × 24 = 72.
#[test]
fn each_text_widget_reads_its_own_theme_path() {
    let mut theme = harness_kit::theme();
    theme.base.text.font_size = 22.0;
    theme.base.text.line_height_factor = 2.0;
    theme.widgets.text_edit.looks.normal.text = TextStyleOverrides::NONE
        .with_font_size(24.0)
        .with_line_height_factor(3.0);
    let mut h: Harness = harness_kit::themed(UVec2::new(600, 200), theme);
    let [button, text] = ["btn", "text"].map(WidgetId::from_hash);
    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Button::new("hi").id(button).size((80.0, 40.0)).show(ui);
            Text::new("hi").id(text).show(ui);
            TextEdit::new("hi").id(ED).size((180.0, 40.0)).show(ui);
        });
    });
    for (label, id, want) in [
        ("button label", button, (22.0, 44.0)),
        ("text", text, (22.0, 44.0)),
        ("field", ED, (24.0, 72.0)),
    ] {
        let font = h.words(id).font;
        assert_eq!((font.font_size, font.line_height), want, "{label}");
    }
}

/// A text wears the theme's color, red, unless its own style names another, green.
#[test]
fn a_texts_own_color_wins_over_the_themes() {
    let red = RgbaF32::srgb(1.0, 0.0, 0.0);
    let green = TextStyle::stock(ColorScheme::Dark).with_color(RgbaF32::srgb(0.0, 1.0, 0.0));
    let mut theme = harness_kit::theme();
    theme.base.text.color = red;
    let mut h: Harness = harness_kit::themed(NARROW, theme);
    let [plain, styled] = ["plain", "styled"].map(WidgetId::from_hash);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Text::new("hi").id(plain).show(ui);
            Text::new("hi").id(styled).style(&green).show(ui);
        });
    });
    assert_eq!(h.words(plain).color, SrgbaU8::new(255, 0, 0, 255));
    assert_eq!(h.words(styled).color, SrgbaU8::new(0, 255, 0, 255));
}

/// A size or leading of a style that is no length stops the frame that reads it, in a label
/// and in a field.
#[test]
fn a_face_that_is_no_length_panics() {
    const SIZE: &str = "a length must be finite, not negative, and at most 8192";
    const LEADING: &str =
        "a line height factor must not be negative, and finite over the largest font size";
    for (rule, font_size, line_height_factor) in [
        (SIZE, -1.0, 1.2),
        (SIZE, f32::NAN, 1.2),
        (SIZE, f32::INFINITY, 1.2),
        (SIZE, 8193.0, 1.2),
        (LEADING, 16.0, -1.0),
        (LEADING, 16.0, f32::NAN),
        (LEADING, 16.0, f32::INFINITY),
    ] {
        let style = TextStyle {
            font_size,
            line_height_factor,
            ..TextStyle::stock(ColorScheme::Dark)
        };
        panics::assert_with(rule, || {
            harness_kit::mono(NARROW).frame(|ui| {
                Text::new("label").auto_id().style(&style).show(ui);
            });
        });
        let overrides = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_line_height_factor(line_height_factor);
        let style = reading(overrides);
        panics::assert_with(rule, || {
            harness_kit::mono(NARROW).frame(|ui| {
                TextEdit::new("").auto_id().style(&style).show(ui);
            });
        });
    }
}

#[test]
fn a_face_too_small_to_draw_records_no_text_and_keeps_its_state() {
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
        let overrides = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_line_height_factor(line_height_factor);
        let unread = reading(overrides);
        let text_id = WidgetId::from_hash("label");
        let mut h = harness_kit::mono(UVec2::new(600, 200));

        // One renderable frame first, so the unrenderable one has state to lose.
        h.frame(|ui| {
            TextEdit::new("editable").id(ED).show(ui);
        });
        assert_eq!(h.words(ED).text, "editable", "{label}: premise");
        select(&mut h, ED, 1, 4);

        h.frame(|ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                Text::new("label").id(text_id).style(&style).show(ui);
                TextEdit::new("editable").id(ED).style(&unread).show(ui);
            });
        });
        for id in [text_id, ED] {
            assert_eq!(shown_text(&h, id), None, "{label}");
        }
        // `show` moves the state row out and back; this is its only early return and must hand
        // the row back, not `Default`.
        let edit = &h.state::<TextEditState>(ED).unwrap().edit;
        assert_eq!((edit.caret.byte, edit.selection), (4, Some(1)), "{label}");

        // It records no menu, so an open one is no session of its.
        h.command(|commands| Menu::open_at(commands, ED, Vec2::ZERO));
        let edited = h.record_value(|ui| TextEdit::new("editable").id(ED).style(&unread).show(ui));
        assert!(!edited.focused, "{label}");
        assert!(!Menu::is_open(h.window(), ED), "{label}");
    }
}

/// A field's own style sets its leading, a multiple of its 16 px.
#[test]
fn textedit_style_override_replaces_default_theme() {
    for (factor, line_height) in [(3.0, 48.0), (2.0, 32.0)] {
        let style = reading(TextStyleOverrides::NONE.with_line_height_factor(factor));
        let mut h = harness_kit::mono(NARROW);
        h.frame(|ui| {
            TextEdit::new("hi").id(ED).style(&style).show(ui);
        });
        assert_eq!(h.words(ED).font.line_height, line_height, "{factor}");
    }
}

/// The stock leading is 16 × 1.2 = 19.2 on the shaper's 1/64-px grid: 1228.8 64ths round to 1229.
#[test]
fn a_field_leads_by_the_themes_factor() {
    let mut h = harness_kit::mono(NARROW);
    h.frame(|ui| {
        TextEdit::new("hi").id(ED).show(ui);
    });
    let font = h.words(ED).font;
    assert_eq!((font.font_size, font.line_height), (16.0, 1229.0 / 64.0));
}

#[test]
fn no_selection_paints_no_highlight_rect() {
    let h = clicked("hello", None);
    assert_eq!(boxes(&h, ED).len(), 1, "the caret alone");
}

/// The wash of a whole selection spans its five glyphs of 8 px.
#[test]
fn shift_end_paints_selection_highlight() {
    let mut h = clicked("hello", None);
    let mut record = |ui: &mut Ui| {
        TextEdit::new("hello").id(ED).size((180.0, 40.0)).show(ui);
    };
    h.key(Key::Home);
    h.frame(&mut record);
    h.hold_modifiers(Modifiers::SHIFT);
    h.key(Key::End);
    h.frame(&mut record);
    let [wash, caret] = boxes(&h, ED)[..] else {
        panic!("a wash and a caret");
    };
    assert_eq!((wash.size.w, caret.size.w), (40.0, 1.5));
}

/// Each part of a field paints in its own color of the theme: the placeholder, the text, the wash
/// of a selection, the caret.
#[test]
fn each_part_of_a_field_wears_its_own_color() {
    let [placeholder, text, selection, caret] =
        [0xff_00_00, 0x00_ff_00, 0x00_00_ff, 0xff_ff_00].map(RgbaF32::hex);
    let style = TextEditTheme {
        placeholder,
        caret,
        selection,
        ..reading(TextStyleOverrides::NONE.with_color(text))
    };
    let shown = |buf: &str| {
        let mut h = harness_kit::mono(NARROW);
        h.focus(ED);
        h.prime(2, |ui| {
            let edit = TextEdit::new(buf).id(ED).style(&style);
            edit.placeholder("none").size((180.0, 40.0)).show(ui);
        });
        select(&mut h, ED, 0, buf.len());
        h.frame(|ui| {
            let edit = TextEdit::new(buf).id(ED).style(&style);
            edit.placeholder("none").size((180.0, 40.0)).show(ui);
        });
        let drawn = h.drawn_by(FieldEdit::block_id(ED));
        let colors = drawn.iter().map(|draw| match &draw.paint {
            DrawnPaint::Box {
                fill: DrawnFill::Solid(color),
                ..
            }
            | DrawnPaint::Text { color, .. } => color.to_srgba8(),
            other => panic!("{other:?}"),
        });
        colors.collect::<Vec<_>>()
    };
    let [placeholder, text, selection, caret] =
        [placeholder, text, selection, caret].map(RgbaF32::to_srgba8);
    assert_eq!(shown(""), [placeholder, caret]);
    assert_eq!(shown("hi"), [selection, text, caret]);
}

/// A field clips what it paints to its rect unless its caller names another clip: of three selected
/// lines, each 19.2 px from 5 px down, a 40 px field shows the wash of two.
#[test]
fn a_field_clips_to_its_rect_unless_told() {
    for (clip, washes) in [(None, 2), (Some(ClipMode::None), 3)] {
        let text = "one\ntwo\nsix";
        let mut h = Harness::new(UVec2::new(300, 200));
        let mut record = |ui: &mut Ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                let mut edit = TextEdit::new(text).id(ED).multiline(true);
                if let Some(clip) = clip {
                    edit = edit.clip(clip);
                }
                edit.size((180.0, 40.0)).show(ui);
            });
        };
        h.focus(ED);
        h.frame(&mut record);
        select(&mut h, ED, text.len(), 0);
        h.frame(&mut record);
        assert_eq!(boxes(&h, ED).len(), washes + 1, "{clip:?}, with the caret");
    }
}

/// The caret is as tall as a line: 1229/64 px by the stock factor, and 2 × 16 by one of 2.
#[test]
fn line_height_override_changes_caret_rect_height() {
    let caret_height = |style: Option<&TextEditTheme>| {
        let h = clicked("", style);
        let [caret] = boxes(&h, ED)[..] else {
            panic!("the caret alone");
        };
        caret.size.h
    };
    let doubled = reading(TextStyleOverrides::NONE.with_line_height_factor(2.0));
    assert_eq!(caret_height(None), 1229.0 / 64.0);
    assert_eq!(caret_height(Some(&doubled)), 32.0);
}

/// A field focused as it appears wears the focused look at once: its first pass wears the normal
/// one, its second the focused, and no frame showed the first, so nothing fades. The normal look
/// is 24 px and the focused 30.
#[test]
fn a_field_focused_as_it_appears_wears_the_focused_look() {
    let mut theme = harness_kit::theme();
    let edit = &mut theme.widgets.text_edit;
    edit.looks.normal.text = TextStyleOverrides::NONE.with_font_size(24.0);
    edit.looks.active.text = TextStyleOverrides::NONE.with_font_size(30.0);
    edit.defaults.transition = AnimationSpec::FAST;
    let cold = Harness::builder(NARROW)
        .shaper(TextShaper::mono())
        .cold(true);
    let mut h = harness_kit::dressed(cold.build(), theme);

    let focused = h.record_value(|ui| {
        let focused = ui.focused() == Some(ED);
        TextEdit::new("hi").id(ED).show(ui);
        if !focused {
            ui.focus(ED);
        }
        focused
    });
    assert!(focused, "the pass shown is the focused one");
    assert_eq!(h.words(ED).font.font_size, 30.0);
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
        panics::assert_with(LENGTH_RULE, || drawn(font_size, line_height));
    }
}
