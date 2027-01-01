//! The style: the colors of each scheme, the theme palantir's widgets wear, the lit ground, and the
//! glass and the cards on it.

use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::{
    AnimationSpec, Border, Brush, ButtonTheme, Chrome, ColorScheme, Configure, Corners, Gradient,
    Material, Metrics, Paint, Palette, Panel, RgbaF32, Shadow, Shape, SizeSpec, Spacing,
    StatefulLook, TextStyleOverrides, Theme, Ui, WidgetLook, WidgetsTheme,
};

/// The colors the demos paint with, in either scheme. Each has 3:1 or more against the stage and
/// 4.5:1 under [`INK_ON_COLOR`], as WCAG asks of a shape and of its label.
pub(crate) const BLUE: RgbaF32 = RgbaF32::hex(0x3a93b0);
pub(crate) const ORANGE: RgbaF32 = RgbaF32::hex(0xb77d38);
pub(crate) const GREEN: RgbaF32 = RgbaF32::hex(0x7c9235);
pub(crate) const VIOLET: RgbaF32 = RgbaF32::hex(0xbb62e5);
pub(crate) const RED: RgbaF32 = RgbaF32::hex(0xdd644b);
pub(crate) const DEMO_COLORS: [RgbaF32; 5] = [BLUE, ORANGE, GREEN, VIOLET, RED];
pub(crate) const INK_ON_COLOR: RgbaF32 = RgbaF32::hex(0x14161a);
/// A ground on which a shadow shows, in either scheme.
pub(crate) const GREY: RgbaF32 = RgbaF32::hex(0x9aa0a8);

/// The colors of one scheme that palantir's own palette has no place for.
#[derive(Debug)]
pub(crate) struct Colors {
    pub(crate) ink: RgbaF32,
    /// What is read second.
    pub(crate) dim: RgbaF32,
    pub(crate) line: RgbaF32,
    ground: RgbaF32,
    /// The three lights on the ground, from the top right, the bottom left and the bottom right.
    lights: [RgbaF32; 3],
    pub(crate) rail: RgbaF32,
    card: RgbaF32,
    /// The light along a card's top edge.
    card_edge: RgbaF32,
    card_shadow: RgbaF32,
    /// Under the code of a demo.
    pub(crate) well: RgbaF32,
    /// Under a drawing: neutral, so the ground's light never colors it.
    pub(crate) stage: RgbaF32,
    /// Under the children of a panel, to show where it ends.
    pub(crate) tray: RgbaF32,
    glass: RgbaF32,
    glass_edge: RgbaF32,
    /// Behind what is picked, hovered and pressed.
    pick: RgbaF32,
}

const DARK: Colors = Colors {
    ink: RgbaF32::hex(0xf0f5f6),
    dim: RgbaF32::hex(0xd6e1e5),
    line: RgbaF32::WHITE.with_alpha(0.035),
    ground: RgbaF32::hex(0x17242b),
    lights: [
        RgbaF32::hex(0x4eb0de).with_alpha(0.26),
        RgbaF32::hex(0x54ce9e).with_alpha(0.17),
        RgbaF32::hex(0xde7ad0).with_alpha(0.17),
    ],
    rail: RgbaF32::WHITE.with_alpha(0.006),
    card: RgbaF32::WHITE.with_alpha(0.014),
    card_edge: RgbaF32::WHITE.with_alpha(0.06),
    card_shadow: RgbaF32::BLACK.with_alpha(0.34),
    well: RgbaF32::hex(0x060e12).with_alpha(0.76),
    stage: RgbaF32::hex(0x141619),
    tray: RgbaF32::hex(0x141619),
    glass: RgbaF32::hex(0x1e2c32).with_alpha(0.5),
    glass_edge: RgbaF32::WHITE.with_alpha(0.08),
    pick: RgbaF32::WHITE.with_alpha(0.03),
};

const LIGHT: Colors = Colors {
    ink: RgbaF32::hex(0x253036),
    dim: RgbaF32::hex(0x4f5d64),
    line: RgbaF32::hex(0x142832).with_alpha(0.2),
    ground: RgbaF32::hex(0xf3f8f9),
    lights: [
        RgbaF32::hex(0x60bee6).with_alpha(0.42),
        RgbaF32::hex(0x6ed6aa).with_alpha(0.34),
        RgbaF32::hex(0xec96dc).with_alpha(0.34),
    ],
    rail: RgbaF32::WHITE.with_alpha(0.45),
    card: RgbaF32::WHITE.with_alpha(0.72),
    card_edge: RgbaF32::WHITE,
    card_shadow: RgbaF32::hex(0x1e3c50).with_alpha(0.13),
    well: RgbaF32::hex(0xeef4f6).with_alpha(0.75),
    stage: RgbaF32::hex(0xfbfcfc),
    tray: RgbaF32::hex(0xe6edf0),
    glass: RgbaF32::WHITE.with_alpha(0.58),
    glass_edge: RgbaF32::WHITE.with_alpha(0.9),
    pick: RgbaF32::hex(0x142832).with_alpha(0.12),
};

/// The colors of the scheme that shows.
pub(crate) fn colors(ui: &Recorder) -> &'static Colors {
    colors_of(ui.color_scheme())
}

const fn colors_of(scheme: ColorScheme) -> &'static Colors {
    match scheme {
        ColorScheme::Dark => &DARK,
        ColorScheme::Light => &LIGHT,
    }
}

/// What a person can have picked things and focus drawn in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Accent {
    pub(crate) name: &'static str,
    dark: RgbaF32,
    light: RgbaF32,
}

pub(crate) const ACCENTS: [Accent; 7] = [
    Accent::new("Lime", 0xd1ff02, 0xa66509),
    Accent::new("Blue", 0x6fb3ff, 0x2b6de0),
    Accent::new("Teal", 0x3fd8c2, 0x0b7f74),
    Accent::new("Green", 0x6fdc7c, 0x177f3a),
    Accent::new("Orange", 0xffa45c, 0xbd4e0a),
    Accent::new("Pink", 0xff94c2, 0xc93580),
    Accent::new("Violet", 0xbda4ff, 0x7b4df0),
];

impl Accent {
    const fn new(name: &'static str, dark: u32, light: u32) -> Self {
        Self {
            name,
            dark: RgbaF32::hex(dark),
            light: RgbaF32::hex(light),
        }
    }

    pub(crate) const fn color(self, scheme: ColorScheme) -> RgbaF32 {
        match scheme {
            ColorScheme::Dark => self.dark,
            ColorScheme::Light => self.light,
        }
    }
}

/// The colors palantir's own widgets wear.
pub(crate) const fn palette(scheme: ColorScheme, accent: Accent) -> Palette {
    let colors = colors_of(scheme);
    let stock = Palette::stock(scheme);
    let accent = accent.color(scheme);
    let surfaces = match scheme {
        ColorScheme::Dark => Palette {
            surround: RgbaF32::hex(0x1f2f37),
            element: RgbaF32::hex(0x2a3c45),
            element_mid: RgbaF32::WHITE.with_alpha(0.03),
            element_strong: RgbaF32::WHITE.with_alpha(0.07),
            text_disabled: RgbaF32::hex(0x87979f),
            ..*stock
        },
        ColorScheme::Light => Palette {
            surround: RgbaF32::hex(0xe6eef1),
            element: RgbaF32::WHITE,
            element_mid: RgbaF32::hex(0x142832).with_alpha(0.14),
            element_strong: RgbaF32::hex(0x142832).with_alpha(0.24),
            text_disabled: RgbaF32::hex(0x94a1a8),
            ..*stock
        },
    };
    Palette {
        text: colors.ink,
        text_muted: colors.dim,
        window_bg: colors.ground,
        accent,
        border_focused: accent,
        ..surfaces
    }
}

/// The sizes palantir's own widgets have.
pub(crate) const fn metrics() -> Metrics {
    let mut metrics = Metrics::DEFAULT;
    metrics.text.caption = 13.0;
    metrics.text.body = 15.0;
    metrics.radius.control = 9.0;
    metrics.radius.card = 9.0;
    metrics.radius.float = 14.0;
    metrics
}

/// The theme of palantir's own widgets: its recipes over our colors and sizes, then what those do not
/// give. A button stands on its card, a field is sunk into it, and the accent is kept for what is on.
pub(crate) fn theme(scheme: ColorScheme, accent: Accent, ring_width: f32) -> Theme {
    let palette = palette(scheme, accent);
    let mut theme = Theme::from_parts(&palette, &metrics());
    theme.base.focus_ring.width = ring_width;
    let widgets = &mut theme.widgets;

    let button = &mut widgets.button;
    button.defaults.padding = BUTTON_PADDING.into();
    let looks = &mut button.unselected;
    for (look, light) in [
        (&mut looks.normal, 1.0),
        (&mut looks.hovered, 1.5),
        (&mut looks.active, 0.7),
    ] {
        look.chrome = raise(look.chrome.clone(), scheme, light);
    }

    let field = &mut widgets.text_edit;
    field.defaults.padding = Spacing::xy(12.0, 8.0);
    let looks = &mut field.looks;
    for look in [&mut looks.normal, &mut looks.hovered, &mut looks.active] {
        look.chrome = sink(look.chrome.clone(), scheme);
    }

    widgets.switch.toggle.box_size = 24.0;
    let checkbox = &mut widgets.checkbox.toggle;
    for looks in [&mut checkbox.unchecked, &mut checkbox.checked] {
        for look in [
            &mut looks.normal,
            &mut looks.hovered,
            &mut looks.active,
            &mut looks.disabled,
        ] {
            look.chrome.corners = Corners::all(5.0);
        }
    }

    // The bars lie on glass, so they have no ground of their own that would end in square corners.
    let bar = Chrome::rounded(colors_of(scheme).pick, 9.0);
    widgets.menu_bar.bar = bar;
    let tabs = &mut widgets.tabs;
    tabs.strip = Chrome::NONE;
    tabs.rule = palette.element_strong;
    tabs.rule_thickness = 1.0;
    let picked = &mut tabs.selected;
    for look in [&mut picked.normal, &mut picked.hovered, &mut picked.active] {
        look.chrome.paint.fill = colors_of(scheme).pick.into();
    }

    let segments = &mut widgets.segmented;
    segments.pill = raise(segments.pill.clone(), scheme, 1.5);
    let picked = &mut segments.segment.selected;
    for look in [&mut picked.normal, &mut picked.hovered, &mut picked.active] {
        look.text.color = Some(palette.text);
    }
    theme
}

const BUTTON_PADDING: (f32, f32) = (16.0, 8.0);

fn raise(chrome: Chrome, scheme: ColorScheme, light: f32) -> Chrome {
    let shadow = Shadow::drop(RgbaF32::BLACK.with_alpha(0.22), Vec2::new(0.0, 2.0), 2.5);
    let fill = match scheme {
        ColorScheme::Dark => Brush::from(Gradient::vertical([
            RgbaF32::WHITE.with_alpha(0.07 * light),
            RgbaF32::WHITE.with_alpha(0.03 * light),
        ])),
        ColorScheme::Light if light > 1.0 => Brush::from(RgbaF32::hex(0xf1f7f9)),
        ColorScheme::Light if light < 1.0 => Brush::from(RgbaF32::hex(0xe3ecef)),
        ColorScheme::Light => Brush::from(RgbaF32::WHITE),
    };
    chrome.with_fill(fill).with_shadow(shadow)
}

fn sink(chrome: Chrome, scheme: ColorScheme) -> Chrome {
    let (fill, shadow) = match scheme {
        ColorScheme::Dark => (RgbaF32::hex(0x060e12).with_alpha(0.55), 0.4),
        ColorScheme::Light => (RgbaF32::WHITE, 0.12),
    };
    let shadow = Shadow::inset(RgbaF32::BLACK.with_alpha(shadow), Vec2::new(0.0, 1.0), 1.5);
    chrome.with_fill(fill).with_shadow(shadow)
}

/// The accent's button: the one thing on a page to press first.
pub(crate) fn accent_button(palette: &Palette) -> ButtonTheme {
    let mut theme = ButtonTheme::accent(palette, &metrics());
    theme.defaults.padding = BUTTON_PADDING.into();
    theme
}

/// A button with no box of its own until it is hovered, its label in the ink and in `text`.
pub(crate) fn flat_button(
    ui: &mut Recorder,
    corners: f32,
    text: TextStyleOverrides,
) -> ButtonTheme {
    let colors = colors(ui);
    let look = |fill: RgbaF32| WidgetLook {
        chrome: Chrome::rounded(fill, corners),
        text: text.with_color(colors.ink),
    };
    let clear = RgbaF32::TRANSPARENT;
    let mut theme = ButtonTheme {
        unselected: StatefulLook {
            normal: look(clear),
            hovered: look(colors.pick),
            active: look(colors.pick.with_alpha(colors.pick.a * 1.6)),
            disabled: look(clear),
        },
        selected: StatefulLook {
            normal: look(colors.pick.with_alpha(colors.pick.a * 1.5)),
            hovered: look(colors.pick.with_alpha(colors.pick.a * 1.8)),
            active: look(colors.pick.with_alpha(colors.pick.a * 2.0)),
            disabled: look(clear),
        },
        ..ui.theme_part::<WidgetsTheme>().button.clone()
    };
    theme.defaults.transition = AnimationSpec::FAST;
    theme.defaults.padding = (12.0, 4.0).into();
    theme
}

/// The ground under everything: one color, and three soft lights that fall on it. They hold still,
/// so a window in which nothing happens paints nothing.
pub(crate) fn ground(ui: &mut Recorder) {
    let colors = colors(ui);
    ui.add_shape(Shape::rect(), colors.ground);
    for (light, color) in LIGHTS.into_iter().zip(colors.lights) {
        let ramp = [color, color.with_alpha(0.0)];
        ui.add_shape(
            Shape::rect(),
            Gradient::radial(light.center, light.radius, ramp),
        );
    }
}

/// Where a light falls, in parts of the window.
#[derive(Clone, Copy, Debug)]
struct Light {
    center: Vec2,
    radius: Vec2,
}

const LIGHTS: [Light; 3] = [
    Light {
        center: Vec2::new(0.88, -0.1),
        radius: Vec2::new(0.62, 0.72),
    },
    Light {
        center: Vec2::new(0.18, 1.12),
        radius: Vec2::new(0.58, 0.66),
    },
    Light {
        center: Vec2::new(1.06, 1.04),
        radius: Vec2::new(0.45, 0.61),
    },
];

/// A pane that lies on the ground: clear, lit along its top edge, over its shadow.
pub(crate) fn card<A>(
    ui: &mut Ui<A>,
    id: &'static str,
    size: impl Into<SizeSpec>,
    corners: f32,
    body: impl FnOnce(&mut Ui<A>),
) {
    let colors = colors(ui);
    let paint = Paint::from(colors.card)
        .with_border(Border::new(colors.line, 1.0))
        .with_shadow(Shadow::drop(colors.card_shadow, Vec2::new(0.0, 12.0), 15.0));
    Panel::vstack().id_salt(id).size(size).show(ui, |ui| {
        let pane = Shape::rect().corners(corners);
        ui.add_shape(pane, paint);
        body(ui);
        ui.add_shape(
            pane,
            Shadow::inset(colors.card_edge, Vec2::new(0.0, 1.0), 0.0),
        );
    });
}

/// A pane that floats: glass, which blurs what is under it. It holds its backdrop dark or light
/// enough to read the dim text by, whatever passes under it.
pub(crate) fn glass<A>(
    ui: &mut Ui<A>,
    id: &'static str,
    size: impl Into<SizeSpec>,
    corners: impl Into<Corners>,
    body: impl FnOnce(&mut Ui<A>),
) {
    let colors = colors(ui);
    let frost = Material::blur(22.0);
    let frost = match ui.color_scheme() {
        ColorScheme::Dark => frost.with_max_luminance_for(colors.dim, colors.glass),
        ColorScheme::Light => frost.with_min_luminance_for(colors.dim, colors.glass),
    };
    let shadow = Shadow::drop(colors.card_shadow, Vec2::new(0.0, 12.0), 16.0);
    let paint = Paint::from(colors.glass)
        .with_border(Border::new(colors.glass_edge, 1.0))
        .with_shadow(shadow)
        .with_material(frost);
    let pane = Shape::rect().corners(corners.into());
    Panel::zstack().id_salt(id).size(size).show(ui, |ui| {
        ui.add_shape(pane, paint);
        body(ui);
    });
}

#[cfg(test)]
mod tests {
    use palantir::{ColorScheme, Palette, RgbaF32};

    use crate::style::{self, ACCENTS, DEMO_COLORS, INK_ON_COLOR};

    /// WCAG asks 3:1 of a shape and 4.5:1 of a text.
    const SHAPE: f32 = 3.0;
    const TEXT: f32 = 4.5;

    #[track_caller]
    fn reads(over: RgbaF32, under: RgbaF32, least: f32, what: &str) {
        let ratio = over.contrast_ratio(under);
        assert!(ratio >= least, "{what}: {ratio}, under {least}");
    }

    #[test]
    fn a_demo_color_reads_on_both_stages_and_under_its_label() {
        for color in DEMO_COLORS {
            for scheme in ColorScheme::ALL {
                let stage = style::colors_of(scheme).stage;
                reads(color, stage, SHAPE, &format!("{color:?} in {scheme:?}"));
            }
            reads(INK_ON_COLOR, color, TEXT, &format!("ink on {color:?}"));
        }
    }

    #[test]
    fn an_accent_reads_on_the_ground_and_under_its_ink() {
        for accent in ACCENTS {
            for scheme in ColorScheme::ALL {
                let what = format!("{} in {scheme:?}", accent.name);
                let color = accent.color(scheme);
                reads(color, style::colors_of(scheme).ground, SHAPE, &what);
                reads(Palette::stock(scheme).on_accent, color, TEXT, &what);
            }
        }
    }

    /// The text that is read second keeps its contrast where a light is at its full strength, on the
    /// ground, on a card, on the rail and under the code.
    #[test]
    fn the_dim_text_reads_wherever_a_light_falls() {
        for scheme in ColorScheme::ALL {
            let colors = style::colors_of(scheme);
            for light in colors.lights {
                let lit = light.over(colors.ground);
                let card = colors.card.over(lit);
                for (what, under) in [
                    ("the ground", lit),
                    ("a card", card),
                    ("the rail", colors.rail.over(lit)),
                    ("the code", colors.well.over(card)),
                    ("the bar", colors.glass.over(lit)),
                ] {
                    reads(colors.dim, under, TEXT, &format!("{what} in {scheme:?}"));
                }
            }
        }
    }
}
