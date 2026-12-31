//! The look: the colors, the text and the frosted glass every control lies on.

pub(crate) mod rescale;
mod swatches;

use palantir::widget::{Lerp, ThemePart, ThemeSlots};
use palantir::{
    Border, ButtonTheme, Chrome, ColorScheme, Configure, FontFamily, FontWeight, InternedStr,
    Material, Metrics, Paint, Palette, Panel, RgbaF32, Shape, SizeSpec, StatefulLook, Text,
    TextStyle, TextStyleOverrides, Theme, ThemeSet, WidgetLook,
};

use crate::action::Ui;
use crate::look::swatches::{SWATCH_INK, Swatches};
use crate::settings::config::Filter;

/// What is read, and what is read second.
pub(crate) const INK: RgbaF32 = RgbaF32::hex(0xf4f1ea);
pub(crate) const DIM: RgbaF32 = RgbaF32::hex(0xcfcbc3);
/// What is set or picked, and the target's path.
pub(crate) const GOLD: RgbaF32 = RgbaF32::hex(0xf3c98b);
/// The window with no picture in it.
pub(crate) const NIGHT: RgbaF32 = RgbaF32::hex(0x07080b);
const GLASS: RgbaF32 = RgbaF32::hex(0x15161a).with_alpha(0.46);
const GLASS_EDGE: RgbaF32 = RgbaF32::WHITE.with_alpha(0.14);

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
        .with(Look::new(ColorScheme::Dark, &palette))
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

/// The stock metrics, under the one short name the app reads them by.
pub(crate) const M: Metrics = Metrics::DEFAULT;

/// The largest text: Fluent 2's Title 3, 24 px semibold, two steps over the 16 px subtitle
/// `Metrics` carries as its title (<https://fluent2.microsoft.design/typography>).
const TITLE_PX: f32 = 24.0;

/// What the app paints with past palantir's own widgets. It is a part of the window's theme, so it
/// fades with them as the scheme or the accent changes; a view reads it by
/// [`theme_part`](palantir::widget::Recorder::theme_part).
#[derive(Clone, Debug, Lerp, PartialEq, ThemeSlots)]
pub(crate) struct Look {
    pub(crate) ground: RgbaF32,
    pub(crate) surround: RgbaF32,
    pub(crate) raised: RgbaF32,
    pub(crate) border: RgbaF32,
    pub(crate) hairline: RgbaF32,
    pub(crate) ink: RgbaF32,
    pub(crate) ink_dim: RgbaF32,
    pub(crate) ink_faint: RgbaF32,
    pub(crate) swatch: Swatches,
    pub(crate) text: TextRamp,
    /// A card's frame: the ground, the default edge, the card radius.
    pub(crate) card: Chrome,
    /// The button a dialog or a page is there for.
    pub(crate) accent_button: ButtonTheme,
    /// A button for what cannot be undone.
    pub(crate) danger_button: ButtonTheme,
}

#[derive(Clone, Debug, Lerp, PartialEq, ThemeSlots)]
pub(crate) struct TextRamp {
    pub(crate) title: TextStyle,
    /// A part's title: `Metrics`' 16 px title, semibold, as Fluent 2's Subtitle 2.
    pub(crate) subtitle: TextStyle,
    pub(crate) body: TextStyle,
    pub(crate) strong: TextStyle,
    pub(crate) dim: TextStyle,
    pub(crate) caption: TextStyle,
    pub(crate) mono: TextStyle,
}

impl ThemePart for Look {
    fn stock(scheme: ColorScheme) -> Self {
        Self::new(scheme, Palette::stock(scheme))
    }
}

impl Look {
    /// The look over `p`, a palette of `scheme`.
    pub(crate) fn new(scheme: ColorScheme, p: &Palette) -> Self {
        let swatch = Swatches::solve(scheme);
        let border = p.border_mid();
        Self {
            ground: p.window_bg,
            surround: p.surround,
            raised: p.element,
            border,
            hairline: p.border_soft(),
            ink: p.text,
            ink_dim: p.text_muted,
            ink_faint: p.text_disabled,
            text: TextRamp::new(p),
            card: Chrome::rounded(p.window_bg, M.radius.card)
                .with_border(Border::new(border, M.stroke.hairline)),
            accent_button: ButtonTheme::accent(p, &M),
            danger_button: danger_button(swatch.red, p),
            swatch,
        }
    }
}

impl TextRamp {
    const fn new(p: &Palette) -> Self {
        let body = TextStyle::from_parts(p, &M);
        let strong = body.with_weight(FontWeight::SEMI_BOLD);
        let caption = body.with_font_size(M.text.caption);
        Self {
            title: strong.with_font_size(TITLE_PX),
            subtitle: strong.with_font_size(M.text.title),
            body,
            strong,
            dim: body.with_color(p.text_muted),
            caption: caption.with_color(p.text_muted),
            mono: caption.with_family(FontFamily::MONO),
        }
    }
}

/// `red` under the swatch ink, which it holds 4.5:1 against; hovered and pressed it moves toward
/// white, which only raises that contrast.
fn danger_button(red: RgbaF32, p: &Palette) -> ButtonTheme {
    let look = |toward_white: f32| {
        let lift = |channel: f32| channel + (1.0 - channel) * toward_white;
        let fill = RgbaF32::new(lift(red.r), lift(red.g), lift(red.b), 1.0);
        WidgetLook {
            chrome: Chrome::rounded(fill, M.radius.control)
                .with_border(Border::new(fill, M.stroke.hairline)),
            text: TextStyleOverrides::NONE.with_color(SWATCH_INK),
        }
    };
    let base = ButtonTheme::from_parts(p, &M);
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(0.0),
            hovered: look(0.12),
            active: look(0.24),
            disabled: base.unselected.disabled.clone(),
        },
        ..base
    }
}

/// The least `x` in `0..=1` that `reaches` holds for, `reaches` turning true once as `x` rises
/// and holding at 1: 24 halvings, as many as an f32 mantissa holds bits.
pub(crate) fn bisect(reaches: impl Fn(f32) -> bool) -> f32 {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = f32::midpoint(lo, hi);
        if reaches(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}
