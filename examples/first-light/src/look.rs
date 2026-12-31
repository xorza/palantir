//! The look: the colors, the text and the frosted glass every control lies on.

use palantir::{
    Align, Block, Border, Chrome, ColorScheme, Configure, FontWeight, InternedStr, Material,
    Metrics, Paint, Palette, Panel, RgbaF32, Shape, SizeSpec, Sizing, SliderColors, SliderTheme,
    Text, TextStyle, Theme, ThemeSet, VAlign,
};

use crate::action::Ui;
use crate::plan::Filter;

/// What is read, and what is read second.
pub(crate) const INK: RgbaF32 = RgbaF32::hex(0xf4f1ea);
pub(crate) const DIM: RgbaF32 = RgbaF32::hex(0xcfcbc3);
/// What is set or picked, and the target's path.
pub(crate) const GOLD: RgbaF32 = RgbaF32::hex(0xf3c98b);
/// The window with no picture in it.
pub(crate) const NIGHT: RgbaF32 = RgbaF32::hex(0x07080b);
pub(crate) const GLASS: RgbaF32 = RgbaF32::hex(0x15161a).with_alpha(0.46);
pub(crate) const GLASS_EDGE: RgbaF32 = RgbaF32::WHITE.with_alpha(0.14);

/// The color a filter's frames and wires have.
pub(crate) const fn filter(filter: Filter) -> RgbaF32 {
    match filter {
        Filter::Luminance => RgbaF32::hex(0xe9e6df),
        Filter::Red => RgbaF32::hex(0xff8a75),
        Filter::Green => RgbaF32::hex(0x8fd694),
        Filter::Blue => RgbaF32::hex(0x7db8ff),
    }
}

pub(crate) const BODY: TextStyle = TextStyle::stock(ColorScheme::Dark)
    .with_font_size(15.0)
    .with_color(INK);
pub(crate) const SMALL: TextStyle = BODY.with_font_size(13.0).with_color(DIM);
pub(crate) const HEAD: TextStyle = BODY.with_font_size(17.0).with_weight(FontWeight::BOLD);
pub(crate) const LARGE: TextStyle = HEAD.with_font_size(26.0);
pub(crate) const TITLE: TextStyle = HEAD.with_font_size(44.0);

/// The colors palantir's own widgets wear.
const fn palette() -> Palette {
    Palette {
        text: INK,
        text_muted: DIM,
        window_bg: NIGHT,
        surround: RgbaF32::hex(0x15161a),
        element: RgbaF32::hex(0x1f2026),
        element_mid: RgbaF32::WHITE.with_alpha(0.06),
        element_strong: RgbaF32::WHITE.with_alpha(0.13),
        border_focused: GOLD,
        accent: GOLD,
        on_accent: RgbaF32::hex(0x15161a),
        ..Palette::DARK
    }
}

pub(crate) fn theme() -> ThemeSet {
    let palette = palette();
    let mut metrics = Metrics::DEFAULT;
    // Half the height of the tallest control, so all have round ends.
    metrics.radius.control = 24.0;
    ThemeSet::from(Theme::from_parts(&palette, &metrics))
}

/// A slider with no colors, to lie over a drawing and take the drag and the arrow keys: what it stands
/// at is drawn there already.
pub(crate) const fn unseen(knob_diameter: f32) -> SliderTheme {
    const NONE: SliderColors = SliderColors {
        track: RgbaF32::TRANSPARENT,
        fill: RgbaF32::TRANSPARENT,
        knob: RgbaF32::TRANSPARENT,
    };
    SliderTheme {
        enabled: NONE,
        disabled: NONE,
        knob_diameter,
        track_thickness: 0.0,
    }
}

/// A pane of frosted glass over the picture, with `body` in a column on it.
pub(crate) fn glass(
    ui: &mut Ui,
    id: &'static str,
    size: impl Into<SizeSpec>,
    body: impl FnOnce(&mut Ui),
) {
    // Holds the picture under it dark enough to read the text by, however bright it is there.
    let frost = Material::frosted(22.0).with_max_luminance_for(DIM, GLASS);
    let paint = Paint::from(GLASS)
        .with_border(Border::new(GLASS_EDGE, 1.0))
        .with_material(frost);
    Panel::zstack().id_salt(id).size(size).show(ui, |ui| {
        ui.add_shape(Shape::rect().corners(18.0), paint);
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(16.0)
            .gap(10.0)
            .show(ui, body);
    });
}

/// The head of a pane: what it is about, and how that stands.
pub(crate) fn heading(ui: &mut Ui, title: &'static str, value: InternedStr) {
    Panel::hstack()
        .id_salt("heading")
        .size(SizeSpec::FILL_W)
        .show(ui, |ui| {
            Text::new(title)
                .style(&BODY.with_color(DIM))
                .size(SizeSpec::FILL_W)
                .show(ui);
            Text::new(value).style(&HEAD).show(ui);
        });
}

/// `text` after a dot of the filter's color.
pub(crate) fn filter_name(ui: &mut Ui, of: Filter, text: InternedStr, width: Sizing) {
    Panel::hstack()
        .id_salt((of, "name"))
        .size((width, Sizing::HUG))
        .gap(8.0)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let dot = Chrome::rounded(filter(of), 5.0);
            Block::new().size(10.0).chrome(dot).show(ui);
            Text::new(text).style(&SMALL).show(ui);
        });
}

/// A control between its name and its value, so those of a column line up.
pub(crate) fn row(
    ui: &mut Ui,
    name: &'static str,
    value: InternedStr,
    control: impl FnOnce(&mut Ui),
) {
    Panel::hstack()
        .id_salt(name)
        .size(SizeSpec::FILL_W)
        .gap(12.0)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(name)
                .style(&SMALL)
                .size((84.0, Sizing::HUG))
                .show(ui);
            control(ui);
            Text::new(value)
                .style(&SMALL.with_color(INK))
                .size((44.0, Sizing::HUG))
                .text_align(Align::RIGHT)
                .show(ui);
        });
}
