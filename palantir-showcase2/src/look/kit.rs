//! [`Kit`]: what a page paints with this frame, and the specimen swatches each scheme solves.

use palantir::{
    Border, ButtonTheme, Chrome, ColorCoords, ColorModel, ColorScheme, Corners, Palette, RgbaF32,
    StatefulLook, TextStyle, TextStyleOverrides, WidgetLook,
};

use crate::look::bisect;
use crate::look::per_scheme::PerScheme;
use crate::look::tokens::{M, Tokens};

/// What a page paints with this frame: the tour's tokens and the shown scheme's swatches.
/// Pages take it as a parameter. Refused: a kit in a state row or a static, which hides what a
/// page paints with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Kit {
    pub(crate) t: Tokens,
    pub(crate) swatch: Swatches,
}

impl Kit {
    /// A button for what cannot be undone: the red swatch under the swatch ink, which it holds
    /// 4.5:1 against; hovered and pressed it moves toward white, which only raises that contrast.
    pub(crate) fn danger_button(self, base: &ButtonTheme) -> ButtonTheme {
        let look = |toward_white: f32| {
            let red = self.swatch.red;
            let lift = |channel: f32| channel + (1.0 - channel) * toward_white;
            let fill = RgbaF32::new(lift(red.r), lift(red.g), lift(red.b), 1.0);
            WidgetLook {
                chrome: Chrome::rounded(fill, Corners::all(M.radius.control))
                    .with_border(Border::new(fill, M.stroke.hairline)),
                text: TextStyleOverrides::NONE.with_color(SWATCH_INK),
            }
        };
        ButtonTheme {
            unselected: StatefulLook {
                normal: look(0.0),
                hovered: look(0.12),
                active: look(0.24),
                disabled: base.unselected.disabled.clone(),
            },
            ..base.clone()
        }
    }
}

/// Both schemes' swatches, solved once, and the kit of whichever scheme shows.
#[derive(Debug)]
pub(crate) struct Kits {
    swatches: PerScheme<Swatches>,
}

impl Default for Kits {
    fn default() -> Self {
        Self {
            swatches: PerScheme::of(Swatches::solve),
        }
    }
}

impl Kits {
    /// The kit of `scheme`, over `palette`, the one its theme is built from.
    pub(crate) const fn kit(&self, scheme: ColorScheme, palette: &Palette) -> Kit {
        Kit {
            t: Tokens::of(palette),
            swatch: *self.swatches.get(scheme),
        }
    }
}

/// The ink on a swatch, in either scheme: [`Swatches::solve`] holds every
/// swatch to it.
const SWATCH_INK: RgbaF32 = RgbaF32::hex(0x14161a);

/// [`SWATCH_INK`] at the caption size, for a label on a swatch fill.
pub(crate) const fn on_swatch_style() -> TextStyle {
    TextStyle::stock(ColorScheme::Dark)
        .with_font_size(M.text.caption)
        .with_color(SWATCH_INK)
}

/// The specimen colors of one scheme: five hues at one saturation and one relative luminance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Swatches {
    pub(crate) teal: RgbaF32,
    pub(crate) orange: RgbaF32,
    pub(crate) lime: RgbaF32,
    pub(crate) violet: RgbaF32,
    pub(crate) red: RgbaF32,
}

/// What a scheme's swatches are solved to.
#[derive(Clone, Copy, Debug)]
struct Target {
    /// The Okhsv saturation every hue takes.
    saturation: f32,
    /// The relative luminance every swatch lands on.
    luminance: f32,
}

impl Target {
    /// Dark: the highest luminance every hue reaches at the saturation, as violet tops out at
    /// 0.368 there. Light: between the floor [`SWATCH_INK`] sets and
    /// the ceiling the light ground sets. The tests hold each swatch to 3:1 against its ground
    /// and 4.5:1 under [`SWATCH_INK`] (WCAG 1.4.11 and 1.4.3).
    const fn of(scheme: ColorScheme) -> Self {
        match scheme {
            ColorScheme::Dark => Self {
                saturation: 0.6,
                luminance: 0.35,
            },
            ColorScheme::Light => Self {
                saturation: 0.75,
                luminance: 0.25,
            },
        }
    }

    fn color(self, hue: f32) -> RgbaF32 {
        let at =
            |value| ColorCoords::new(ColorModel::Okhsv, hue, self.saturation, value).to_color();
        debug_assert!(
            at(1.0).luminance() >= self.luminance,
            "hue {hue} cannot reach the target luminance"
        );
        at(bisect(|value| at(value).luminance() >= self.luminance))
    }
}

impl Swatches {
    /// The Okhsv hues of the tour's first, neon set, in turns: teal, orange, lime, violet, red.
    const HUES: [f32; 5] = [0.62, 0.18, 0.34, 0.87, 0.09];

    /// Each hue at the scheme's saturation, its value solved by bisection to the scheme's
    /// luminance, so every swatch has one contrast against the ground and under
    /// [`SWATCH_INK`], as WCAG measures it. Refused: one Oklab
    /// lightness, which leaves the contrast per hue; hand-picked hex, which a palette change
    /// leaves behind.
    pub(crate) fn solve(scheme: ColorScheme) -> Self {
        let target = Target::of(scheme);
        let [teal, orange, lime, violet, red] = Self::HUES.map(|hue| target.color(hue));
        Self {
            teal,
            orange,
            lime,
            violet,
            red,
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::{ColorCoords, ColorModel, ColorScheme, Palette, RgbaF32, SrgbaU8};

    use crate::look::kit::{Swatches, on_swatch_style};

    /// Each scheme's swatches land on its luminance (dark 0.35, light 0.25), keep their hue (teal
    /// 0.62, orange 0.18, lime 0.34, violet 0.87, red 0.09 turns) and their scheme's saturation (dark
    /// 0.6, light 0.75), and so read at one contrast: 7.02:1 on the dark ground `#141414`
    /// (`(0.35 + 0.05) / (0.006995 + 0.05)`) and 3.41:1 on the light `#fcfcfc`
    /// (`(0.973445 + 0.05) / (0.25 + 0.05)`), over the 3:1 WCAG 1.4.11 asks; and 6.90:1 and 5.17:1
    /// under the swatch ink `#14161a`, over the 4.5:1 of WCAG 1.4.3. The bytes pin the solve.
    #[test]
    fn the_swatches_hold_their_luminance_hue_and_floors() {
        let rgb = |r, g, b| SrgbaU8::rgb(r, g, b);
        for (scheme, luminance, saturation, ground_ratio, ink_ratio, bytes) in [
            (
                ColorScheme::Dark,
                0.35,
                0.6,
                7.0181,
                6.9000,
                [
                    rgb(87, 170, 199),
                    rgb(208, 147, 86),
                    rgb(144, 169, 76),
                    rgb(203, 130, 242),
                    rgb(241, 127, 105),
                ],
            ),
            (
                ColorScheme::Light,
                0.25,
                0.75,
                3.4115,
                5.1750,
                [
                    rgb(56, 147, 177),
                    rgb(187, 123, 55),
                    rgb(121, 146, 47),
                    rgb(189, 95, 234),
                    rgb(227, 95, 71),
                ],
            ),
        ] {
            let ground = Palette::stock(scheme).window_bg;
            let ink = on_swatch_style().color;
            let solved = Swatches::solve(scheme);
            let swatches = [
                solved.teal,
                solved.orange,
                solved.lime,
                solved.violet,
                solved.red,
            ];
            for ((swatch, hue), want) in swatches
                .into_iter()
                .zip([0.62, 0.18, 0.34, 0.87, 0.09])
                .zip(bytes)
            {
                assert_eq!(swatch.to_srgba8(), want, "{scheme:?}");
                // The solve stops at a value at or over the luminance; 24 halvings leave it within
                // 2^-24 of the crossing, under ten f32 steps of luminance at these levels.
                let over = swatch.luminance() - luminance;
                assert!((0.0..3e-7).contains(&over), "{scheme:?} {swatch:?}: {over}");
                // Okhsv's round trip through linear RGB holds each axis to a few f32 steps.
                let axes = ColorCoords::from_color(swatch, ColorModel::Okhsv, 0.0);
                assert!(
                    (axes.hue() - hue).abs() < 1e-6,
                    "{scheme:?} hue {}",
                    axes.hue()
                );
                assert!(
                    (axes.saturation() - saturation).abs() < 2e-6,
                    "{scheme:?} sat {}",
                    axes.saturation()
                );
                // The ratios to four places.
                assert!((swatch.contrast_ratio(ground) - ground_ratio).abs() < 1e-4);
                assert!((ink.contrast_ratio(swatch) - ink_ratio).abs() < 1e-4);
            }
        }
        assert_ne!(
            Swatches::solve(ColorScheme::Dark),
            Swatches::solve(ColorScheme::Light),
            "each scheme solves its own set"
        );
        assert_eq!(on_swatch_style().color, RgbaF32::hex(0x14161a));
    }
}
