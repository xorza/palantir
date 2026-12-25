//! The scaffold's colors and type ramp.

use palantir::{
    Border, Chrome, ColorScheme, Corners, FontFamily, FontWeight, Metrics, Palette, RgbaF32,
    TextStyle,
};

/// The stock metrics, under the one short name the tour reads them by.
pub(crate) const M: Metrics = Metrics::DEFAULT;

/// A page's title: Fluent 2's Title 3, 24 px semibold, two steps over the 16 px subtitle
/// `Metrics` carries as its title (<https://fluent2.microsoft.design/typography>).
const PAGE_TITLE_PX: f32 = 24.0;

/// The longest line of prose, so a wide window does not stretch a paragraph past easy reading.
pub(crate) const MEASURE: f32 = 680.0;

/// The scaffold's colors this frame: roles of the palette the shown scheme wears, so a scheme
/// switch or an edit restyles the scaffold with palantir's widgets. A text style sets its ink
/// from here, as `TextStyle::stock` holds one scheme's ink whatever the window shows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tokens {
    pub(crate) ground: RgbaF32,
    pub(crate) surround: RgbaF32,
    pub(crate) raised: RgbaF32,
    /// Under the row a list has picked, and a knob's value in the code.
    pub(crate) picked: RgbaF32,
    pub(crate) border: RgbaF32,
    pub(crate) hairline: RgbaF32,
    pub(crate) ink: RgbaF32,
    pub(crate) ink_dim: RgbaF32,
    pub(crate) ink_faint: RgbaF32,
    pub(crate) accent: RgbaF32,
}

impl Tokens {
    pub(crate) const fn of(p: &Palette) -> Self {
        Self {
            ground: p.window_bg,
            surround: p.surround,
            raised: p.element,
            picked: p.element_mid,
            border: p.border_mid(),
            hairline: p.border_soft(),
            ink: p.text,
            ink_dim: p.text_muted,
            ink_faint: p.text_disabled,
            accent: p.accent,
        }
    }

    pub(crate) const fn title(self) -> TextStyle {
        TextStyle::stock(ColorScheme::Dark)
            .with_font_size(PAGE_TITLE_PX)
            .with_weight(FontWeight::SEMI_BOLD)
            .with_color(self.ink)
    }

    /// A part's title: `Metrics`' 16 px title, semibold, as Fluent 2's Subtitle 2.
    pub(crate) const fn subtitle(self) -> TextStyle {
        self.strong().with_font_size(M.text.title)
    }

    /// A small-caps group label: the caption size, semibold, in the faint ink.
    pub(crate) const fn heading(self) -> TextStyle {
        TextStyle::stock(ColorScheme::Dark)
            .with_font_size(M.text.caption)
            .with_weight(FontWeight::SEMI_BOLD)
            .with_color(self.ink_faint)
    }

    pub(crate) const fn body(self) -> TextStyle {
        TextStyle::stock(ColorScheme::Dark)
            .with_font_size(M.text.body)
            .with_color(self.ink)
    }

    pub(crate) const fn strong(self) -> TextStyle {
        self.body().with_weight(FontWeight::SEMI_BOLD)
    }

    pub(crate) const fn dim(self) -> TextStyle {
        self.body().with_color(self.ink_dim)
    }

    pub(crate) const fn caption(self) -> TextStyle {
        TextStyle::stock(ColorScheme::Dark)
            .with_font_size(M.text.caption)
            .with_color(self.ink_dim)
    }

    pub(crate) const fn mono(self, color: RgbaF32) -> TextStyle {
        TextStyle::stock(ColorScheme::Dark)
            .with_family(FontFamily::MONO)
            .with_font_size(M.text.caption)
            .with_color(color)
    }

    /// A plain part of a stage, raised off its card.
    pub(crate) fn raised_box(self) -> Chrome {
        Chrome::rounded(self.raised, Corners::all(M.radius.control))
            .with_border(Border::new(self.border, M.stroke.hairline))
    }

    /// A card's frame: the ground, the default edge, the card radius.
    pub(crate) fn card(self) -> Chrome {
        Chrome::rounded(self.ground, Corners::all(M.radius.card))
            .with_border(Border::new(self.border, M.stroke.hairline))
    }
}
