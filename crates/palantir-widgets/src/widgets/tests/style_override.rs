//! What every widget's `style` setter is: the `Option`-taking setter naming a theme slot.

use glam::UVec2;

use crate::tests_kit::field;
use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::theme::Theme;
use crate::widgets::button::Button;
use crate::widgets::button::button_theme::ButtonTheme;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::text::Text;
use crate::widgets::text_edit::TextEdit;
use palantir_core::{
    ColorScheme, Configure, FontSlant, FontWeight, RgbaF32, SlotDefaults, Spacing, TextStyle,
    WidgetId,
};
use palantir_host::Harness;

const SURFACE: UVec2 = UVec2::new(400, 200);

/// A styled and an unstyled instance side by side, the override passed as data (`Some(&theme)` or
/// `None`) through the same `.style(…)` call, the point of `impl Into<Option<&T>>`. Pinned on
/// padding, which lands in layout and reads back off the rect.
#[test]
fn style_takes_an_option_and_none_falls_back_to_the_slot() {
    let mut theme = Theme::stock(ColorScheme::Dark);
    theme.widgets.button.defaults.padding = Spacing::all(4.0);
    let wide = ButtonTheme {
        defaults: SlotDefaults {
            padding: Spacing::all(20.0),
            ..Theme::stock(ColorScheme::Dark).widgets.button.defaults
        },
        ..Theme::stock(ColorScheme::Dark).widgets.button
    };

    let styled_id = WidgetId::from_hash("style-override-styled");
    let plain_id = WidgetId::from_hash("style-override-plain");

    let mut h: Harness = harness_kit::themed(SURFACE, theme);
    h.frame(|ui| {
        for (id, style) in [(styled_id, Some(&wide)), (plain_id, None)] {
            Button::new("x").id(id).style(style).show(ui);
        }
    });

    let widths = |id: WidgetId| h.layout_rect(id).unwrap().size.w;
    // 20 px padding a side against 4: the styled button is 2 × (20 − 4) = 32 px wider.
    assert_eq!(
        widths(styled_id) - widths(plain_id),
        32.0,
        "`Some(&theme)` overrides padding, `None` inherits `WidgetsTheme::button`",
    );
}

/// `Text`'s slot is `BaseTheme::text`, not a per-widget bundle.
#[test]
fn text_style_none_inherits_the_ambient_text_style() {
    let mut theme = Theme::stock(ColorScheme::Dark);
    theme.base.text = TextStyle::stock(ColorScheme::Dark)
        .with_font_size(31.0)
        .with_color(RgbaF32::srgb(1.0, 0.0, 0.0));
    let big = TextStyle::stock(ColorScheme::Dark).with_font_size(62.0);

    let plain_id = WidgetId::from_hash("style-text-plain");
    let styled_id = WidgetId::from_hash("style-text-styled");

    let mut h: Harness = harness_kit::themed(SURFACE, theme);
    h.frame(|ui| {
        Text::new("m").id(plain_id).style(None).show(ui);
        Text::new("m").id(styled_id).style(Some(&big)).show(ui);
    });

    let height = |id: WidgetId| h.layout_rect(id).unwrap().size.h;
    // Twice the font size, twice the line height, each block rounded up to whole pixels: 31 × 1.2
    // is 37.203125 on the 1/64 grid, a 38 px block, and 62 × 1.2 is 74.40625, a 75 px one.
    assert_eq!(height(plain_id), 38.0);
    assert_eq!(height(styled_id), 75.0);
}

/// [`TextStyle::block_height`] is what a `Text` of that many lines measures, under the shaper
/// and the mono metric alike: 16 px at 1.2 leads at 19.203125, a 20 px line and a 39 px pair,
/// rounded once for the block; at 1.0 the lines are whole and stack exactly.
#[test]
fn a_text_block_is_as_high_as_its_style_says() {
    let fractional = TextStyle::stock(ColorScheme::Dark).with_font_size(16.0);
    assert_eq!(fractional.line_height(), 19.203_125);
    assert_eq!(
        [0, 1, 2].map(|n| fractional.block_height(n)),
        [0.0, 20.0, 39.0]
    );
    let whole = fractional.with_line_height_factor(1.0);
    assert_eq!([1, 2].map(|n| whole.block_height(n)), [16.0, 32.0]);
    for mono in [true, false] {
        let mut h = if mono {
            harness_kit::mono(SURFACE)
        } else {
            Harness::builder(SURFACE).build()
        };
        for style in [fractional, whole, fractional.with_line_height_factor(1.4)] {
            for (lines, text) in [(1, "m"), (2, "m\nm"), (3, "m\nm\nm")] {
                let id = WidgetId::from_hash(("block", text));
                h.frame(|ui| {
                    Text::new(text).id(id).style(&style).show(ui);
                });
                assert_eq!(
                    h.layout_rect(id).unwrap().size.h,
                    style.block_height(lines),
                    "mono {mono}, {} px lines, {lines} of them",
                    style.line_height()
                );
            }
        }
    }
}

/// A per-axis setter reaches the shaper and outranks the bundle beneath it, for [`Text`] and
/// [`TextEdit`](crate::TextEdit) (which resolves its face through an animated look).
#[test]
fn per_axis_setters_outrank_the_style_bundle() {
    const AMBIENT: f32 = 20.0;
    const BUNDLE: f32 = 40.0;
    const PER_AXIS: f32 = 32.0;
    let ambient_color = RgbaF32::srgb(1.0, 0.0, 0.0);
    let axis_color = RgbaF32::srgb(0.0, 1.0, 0.0);
    let mut theme = Theme::stock(ColorScheme::Dark);
    theme.base.text = TextStyle::stock(ColorScheme::Dark)
        .with_font_size(AMBIENT)
        .with_color(ambient_color);
    let bundle = TextStyle::stock(ColorScheme::Dark).with_font_size(BUNDLE);

    let plain = WidgetId::from_hash("axis-plain");
    let axes = WidgetId::from_hash("axis-set");
    let over_bundle = WidgetId::from_hash("axis-over-bundle");
    let edit_plain = WidgetId::from_hash("axis-edit-plain");
    let edit_axes = WidgetId::from_hash("axis-edit-set");

    let mut h: Harness = harness_kit::themed(SURFACE, theme);
    let mut plain_buf = String::from("m");
    let mut axes_buf = String::from("m");
    h.frame(|ui| {
        Text::new("m").id(plain).show(ui);
        Text::new("m")
            .id(axes)
            .font_size(PER_AXIS)
            .color(axis_color)
            .weight(FontWeight::BOLD)
            .slant(FontSlant::Italic)
            .line_height_factor(2.0)
            .show(ui);
        Text::new("m")
            .id(over_bundle)
            .style(&bundle)
            .font_size(PER_AXIS)
            .show(ui);
        field::live(ui, edit_plain, &mut plain_buf).show(ui);
        field::live(ui, edit_axes, &mut axes_buf)
            .font_size(PER_AXIS)
            .color(axis_color)
            .show(ui);
    });

    // Unset axes keep the ambient value; a set axis replaces it.
    let face = h.words(plain);
    assert_eq!(face.font.font_size, AMBIENT);
    assert_eq!(face.font.weight, FontWeight::REGULAR);
    assert_eq!(face.color, ambient_color.to_srgba8());

    let face = h.words(axes);
    assert_eq!(face.font.font_size, PER_AXIS);
    // `line_height_factor(2.0)` multiplies the overridden size.
    assert_eq!(face.font.line_height, PER_AXIS * 2.0);
    assert_eq!(face.font.weight, FontWeight::BOLD);
    assert_eq!(face.font.slant, FontSlant::Italic);
    assert_eq!(face.color, axis_color.to_srgba8());

    assert_eq!(
        h.words(over_bundle).font.font_size,
        PER_AXIS,
        "a per-axis setter wins over the bundle `style` supplied",
    );

    let plain_face = h.words(edit_plain);
    assert_eq!(plain_face.font.font_size, AMBIENT);
    let axes_face = h.words(edit_axes);
    assert_eq!(axes_face.font.font_size, PER_AXIS);
    assert_eq!(axes_face.color, axis_color.to_srgba8());
}

/// `bold` and `italic` each set their own axis and leave the other, alone and together, on each
/// widget that shows text of its caller's.
#[test]
fn bold_and_italic_each_set_their_axis() {
    type Show = fn(&mut Ui, WidgetId, bool, bool);
    let shows: [(&str, Show); 3] = [
        ("text", |ui, id, bold, italic| {
            let text = Text::new("m").id(id);
            let text = if bold { text.bold() } else { text };
            let text = if italic { text.italic() } else { text };
            text.show(ui);
        }),
        ("label", |ui, id, bold, italic| {
            let label = EditableLabel::new("m").id(id);
            let label = if bold { label.bold() } else { label };
            let label = if italic { label.italic() } else { label };
            label.show(ui);
        }),
        ("field", |ui, id, bold, italic| {
            let field = TextEdit::new("m").id(id);
            let field = if bold { field.bold() } else { field };
            let field = if italic { field.italic() } else { field };
            field.show(ui);
        }),
    ];
    let id = WidgetId::from_hash("weight-and-slant");
    let (regular, upright) = (FontWeight::REGULAR, FontSlant::Normal);
    for (name, show) in shows {
        for (bold, italic, weight, slant) in [
            (false, false, regular, upright),
            (true, false, FontWeight::BOLD, upright),
            (false, true, regular, FontSlant::Italic),
            (true, true, FontWeight::BOLD, FontSlant::Italic),
        ] {
            let mut h = harness_kit::mono(SURFACE);
            h.frame(|ui| show(ui, id, bold, italic));
            let font = h.words(id).font;
            assert_eq!((font.weight, font.slant), (weight, slant), "{name}");
        }
    }
}
