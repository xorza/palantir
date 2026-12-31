//! The tour's look a person sets: the accent, and the focus page's ring, over the stock palettes,
//! built into the windows' themes once an edit.

use std::mem;

use palantir::{
    Assets, ButtonTheme, ColorCoords, ColorModel, ColorScheme, FocusRingTheme, Palette, RgbaF32,
    Theme, WindowSettings,
};

use crate::scaffold;
use crate::scaffold::per_scheme::PerScheme;
use crate::scaffold::tokens::M;

/// The accent seeds the rail offers: Tailwind's 500 step of blue, teal, green, orange, pink and
/// violet (<https://tailwindcss.com/docs/colors>).
pub(crate) const SEEDS: [RgbaF32; 6] = [
    RgbaF32::hex(0x3b82f6),
    RgbaF32::hex(0x14b8a6),
    RgbaF32::hex(0x22c55e),
    RgbaF32::hex(0xf97316),
    RgbaF32::hex(0xec4899),
    RgbaF32::hex(0x8b5cf6),
];

/// The palettes the tour's themes are built from, the edits that made them, and whether the
/// themes stand for them yet.
/// What a person does to the look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AppearanceAction {
    /// Accent the tour with a seed, or with each palette's own.
    SetSeed(Option<RgbaF32>),
    SetRingWidth(f32),
    SetRingColor(RgbaF32),
    /// The ring as the palettes have it.
    ResetRing,
}

#[derive(Debug)]
pub(crate) struct Appearance {
    /// The accent's seed; `None` is each palette's own accent.
    seed: Option<RgbaF32>,
    /// The focus page's ring: its outer band's color, `None` for the palette's, and its width.
    ring_color: Option<RgbaF32>,
    ring_width: f32,
    palettes: PerScheme<Palette>,
    /// Each seed of [`SEEDS`] solved for each scheme, once, for the rail to show.
    seed_accents: PerScheme<[RgbaF32; SEEDS.len()]>,
    /// Whether an edit waits for [`Self::apply`].
    is_edited: bool,
}

impl Appearance {
    /// The stock look, not yet applied.
    pub(crate) fn new() -> Self {
        Self {
            seed: None,
            ring_color: None,
            ring_width: M.stroke.line,
            palettes: PerScheme::of(|scheme| Palette::stock(scheme).clone()),
            seed_accents: PerScheme::of(|scheme| SEEDS.map(|seed| accent_for(seed, scheme))),
            is_edited: true,
        }
    }

    pub(crate) fn update(&mut self, action: AppearanceAction) {
        match action {
            AppearanceAction::SetSeed(seed) => self.set_seed(seed),
            AppearanceAction::SetRingWidth(width) => self.set_ring_width(width),
            AppearanceAction::SetRingColor(color) => self.set_ring_color(color),
            AppearanceAction::ResetRing => self.reset_ring(),
        }
    }

    pub(crate) const fn palette(&self, scheme: ColorScheme) -> &Palette {
        self.palettes.get(scheme)
    }

    pub(crate) const fn seed(&self) -> Option<RgbaF32> {
        self.seed
    }

    pub(crate) const fn seed_accents(&self, scheme: ColorScheme) -> &[RgbaF32; SEEDS.len()] {
        self.seed_accents.get(scheme)
    }

    /// Accent the tour with `seed`, or with each palette's own for `None`.
    pub(crate) fn set_seed(&mut self, seed: Option<RgbaF32>) {
        if seed == self.seed {
            return;
        }
        self.seed = seed;
        for scheme in ColorScheme::ALL {
            let stock = Palette::stock(scheme);
            let accent = seed.map_or(stock.accent, |seed| accent_for(seed, scheme));
            let palette = self.palettes.get_mut(scheme);
            palette.accent = accent;
            palette.border_focused = accent;
        }
        self.edited();
    }

    pub(crate) fn ring(&self, scheme: ColorScheme) -> FocusRingTheme {
        let stock = FocusRingTheme::from_parts(self.palette(scheme), &M);
        FocusRingTheme {
            color: self.ring_color.unwrap_or(stock.color),
            width: self.ring_width,
            ..stock
        }
    }

    fn set_ring_color(&mut self, color: RgbaF32) {
        if self.ring_color != Some(color) {
            self.ring_color = Some(color);
            self.edited();
        }
    }

    pub(crate) fn set_ring_width(&mut self, width: f32) {
        if self.ring_width != width {
            self.ring_width = width;
            self.edited();
        }
    }

    fn reset_ring(&mut self) {
        let width = self.ring_width != M.stroke.line;
        self.ring_width = M.stroke.line;
        if self.ring_color.take().is_some() || width {
            self.edited();
        }
    }

    const fn edited(&mut self) {
        self.is_edited = true;
    }

    pub(crate) fn accent_button(&self, scheme: ColorScheme) -> ButtonTheme {
        ButtonTheme::accent(self.palette(scheme), &M)
    }

    /// Put both themes into `settings` when an edit moved them since the last call, so a theme is
    /// never built per frame.
    pub(crate) fn apply(&mut self, assets: &mut Assets, settings: &mut WindowSettings) {
        if !mem::take(&mut self.is_edited) {
            return;
        }
        for scheme in ColorScheme::ALL {
            let mut theme = Theme::from_parts(self.palette(scheme), &M);
            theme.base.focus_ring = self.ring(scheme);
            *settings.theme_mut(scheme) = assets
                .load_theme(theme)
                .expect("a theme built from parts names no press effect");
        }
    }
}

/// The floors an accent holds on `scheme`'s stock palette, read as an 8-bit target stores it:
/// WCAG 1.4.3's 4.5:1 under `on_accent` (a check mark, a switch knob) and WCAG 1.4.11's 3:1 as the
/// focus ring on the ground, the band and a field's fill.
fn holds_floors(accent: RgbaF32, p: &Palette) -> bool {
    let stored = RgbaF32::from_srgba8(accent.to_srgba8());
    stored.contrast_ratio(p.on_accent) >= 4.5
        && [p.window_bg, p.surround, p.element_mid]
            .into_iter()
            .all(|ground| stored.contrast_ratio(ground) >= 3.0)
}

/// `seed` as `scheme`'s accent: itself when it holds the floors, else the nearest color at its
/// Okhsv hue and saturation that does, so a vivid seed stays vivid. Under the dark palette's dark
/// ink the floors bound the luminance from below and the value rises; a hue too dark at full
/// value gives up saturation instead, toward white. Under the light palette's white ink they
/// bound it from above and the value falls. Material 3 derives its tones from one seed alike.
/// Refused: one luminance per scheme, which paled every seed under the dark palette's lime;
/// presets alone, as GNOME and macOS offer, which drop "Use as accent"; a failing seed as given,
/// as Windows' custom accent, which can leave the tour unreadable.
pub(crate) fn accent_for(seed: RgbaF32, scheme: ColorScheme) -> RgbaF32 {
    // An accent paints opaque, whatever alpha the picker gave the seed.
    let seed = seed.with_alpha(1.0);
    let p = Palette::stock(scheme);
    let holds = |color| holds_floors(color, p);
    if holds(seed) {
        return seed;
    }
    let axes = ColorCoords::from_color(seed, ColorModel::Okhsv, 0.0);
    let (s, v) = (axes.saturation(), axes.value());
    let at = |s, v| axes.with_saturation(s).with_value(v).to_color();
    if p.on_accent.luminance() < p.accent.luminance() {
        if holds(at(s, 1.0)) {
            let rise = |x: f32| v + (1.0 - v) * x;
            at(s, rise(scaffold::bisect(|x| holds(at(s, rise(x))))))
        } else {
            let cut = |x: f32| s * (1.0 - x);
            at(cut(scaffold::bisect(|x| holds(at(cut(x), 1.0)))), 1.0)
        }
    } else {
        let fall = |x: f32| v * (1.0 - x);
        at(s, fall(scaffold::bisect(|x| holds(at(s, fall(x))))))
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{
        ColorCoords, ColorModel, ColorScheme, Harness, Metrics, Palette, RgbaF32, Theme,
        WidgetsTheme,
    };

    use crate::appearance::{Appearance, SEEDS, accent_for, holds_floors};

    /// Any seed, solved for a scheme, holds the floors and keeps its hue; one that holds them
    /// stays as given, and one that does not moves no further than the floors ask (a thousandth
    /// of the value back toward the seed misses them). Pure blue cannot hold the dark floors at
    /// its saturation, so it gives up saturation.
    #[test]
    fn any_seed_holds_the_floors_nearest_to_itself() {
        let extra = [0x0000ff, 0xffff00, 0x808080, 0x000000, 0xffffff].map(RgbaF32::hex);
        for scheme in ColorScheme::ALL {
            let p = Palette::stock(scheme);
            for seed in SEEDS.into_iter().chain(extra) {
                let accent = accent_for(seed, scheme);
                assert!(holds_floors(accent, p), "{scheme:?} {seed:?}");
                if holds_floors(seed, p) {
                    assert_eq!(accent, seed, "{scheme:?}: a seed that holds stays");
                    continue;
                }
                let seed_hsv = ColorCoords::from_color(seed, ColorModel::Okhsv, 0.0);
                let got = ColorCoords::from_color(accent, ColorModel::Okhsv, 0.0);
                if seed_hsv.saturation() > 0.0 {
                    // The round trip through linear RGB holds the hue to a few f32 steps.
                    assert!(
                        (got.hue() - seed_hsv.hue()).abs() < 1e-4,
                        "{scheme:?} {seed:?}"
                    );
                }
                let back = (seed_hsv.value() - got.value()).signum() * 1e-3;
                if (got.saturation() - seed_hsv.saturation()).abs() < 1e-4 && back != 0.0 {
                    let nearer = got.with_value(got.value() + back).to_color();
                    assert!(
                        !holds_floors(nearer, p),
                        "{scheme:?} {seed:?}: not the nearest"
                    );
                }
            }
        }
        // Tailwind's blue 500 reads 2.61:1 on the dark field's fill, under 3:1, so it lightens;
        // its teal 500 reads 7.40:1 under the ink and 3.85:1 on the fill, so it stays.
        assert_ne!(accent_for(SEEDS[0], ColorScheme::Dark), SEEDS[0]);
        assert_eq!(accent_for(SEEDS[1], ColorScheme::Dark), SEEDS[1]);
        assert_eq!(
            accent_for(SEEDS[1].with_alpha(0.25), ColorScheme::Dark),
            SEEDS[1],
            "a translucent seed paints opaque"
        );
        let okhsv = |color| ColorCoords::from_color(color, ColorModel::Okhsv, 0.0);
        let blue = okhsv(accent_for(RgbaF32::hex(0x0000ff), ColorScheme::Dark));
        assert!(blue.saturation() < okhsv(RgbaF32::hex(0x0000ff)).saturation());
    }

    /// A seed or a ring edit builds both themes once; the ring follows the accent until a color of its own is set.
    #[test]
    fn an_edit_builds_the_themes_once() {
        let mut h = Harness::builder(UVec2::new(64, 64)).mono().build();
        let mut assets = h.assets();
        let mut look = Appearance::new();
        let scheme = h.window().color_scheme();
        let mut apply = |look: &mut Appearance| {
            assert!(look.is_edited);
            h.edit_settings(|settings| look.apply(&mut assets, settings));
            assert!(!look.is_edited);
            h.frame(|_| {});
            h.window().scheme_theme(scheme).clone()
        };
        let theme = apply(&mut look);
        assert_eq!(theme.base().focus_ring, look.ring(scheme));
        assert_eq!(theme.base().focus_ring.color, Palette::stock(scheme).accent);

        look.set_seed(Some(SEEDS[0]));
        let theme = apply(&mut look);
        let accent = accent_for(SEEDS[0], scheme);
        assert_eq!(look.palette(scheme).accent, accent);
        assert_eq!(look.palette(scheme).border_focused, accent);
        assert_eq!(theme.base().focus_ring.color, accent);

        let red = RgbaF32::hex(0xff0000);
        look.set_ring_color(red);
        look.set_ring_width(3.0);
        let theme = apply(&mut look);
        assert_eq!(theme.base().focus_ring.color, red);
        assert_eq!(theme.base().focus_ring.width, 3.0);

        look.reset_ring();
        look.set_seed(None);
        let theme = apply(&mut look);
        assert_eq!(theme.base().focus_ring, look.ring(scheme));
        assert_eq!(*look.palette(scheme), *Palette::stock(scheme));

        let stock = Theme::from_parts(Palette::stock(scheme), &Metrics::DEFAULT);
        assert!(stock.widgets.menu.material.is_some());
        let menu = &theme.part::<WidgetsTheme>().unwrap().menu;
        assert_eq!(menu.panel, stock.widgets.menu.panel);
        assert_eq!(menu.material, stock.widgets.menu.material);
    }
}
