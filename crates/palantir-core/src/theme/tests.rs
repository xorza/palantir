use crate::internals::panic_probe;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::frosted_params::FrostedParams;
use crate::primitives::effect::lens::Lens;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::math::domain;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::material::ink_bound::fallback_alpha;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::float_material::FloatMaterial;
use crate::theme::focus_ring::FocusRingTheme;
use crate::theme::look::WidgetLook;
use crate::theme::look::animated_look::AnimatedLook;
use crate::theme::look::stateful_look::StatefulLook;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
use ron::ser;
use ron::ser::PrettyConfig;
use serde::Serialize;
use static_assertions::assert_impl_all;
use static_assertions::assert_not_impl_any;

assert_not_impl_any!(Palette: Copy);
assert_not_impl_any!(AnimatedLook: Copy);
assert_not_impl_any!(StatefulLook: Copy);
assert_not_impl_any!(WidgetLook: Copy);

// The one `Copy` theme type; it rides per-row and per-widget paths.
assert_impl_all!(TextStyle: Copy);

/// A theme value as RON text.
fn pretty<T: Serialize>(value: &T) -> String {
    ser::to_string_pretty(value, PrettyConfig::default()).expect("serialize")
}

/// The frosted material the tests dress floats in: σ 20 under a 0.6 fill.
const FROSTED: FloatMaterial = FloatMaterial {
    material: Material::frosted(20.0),
    fill_alpha: 0.6,
};

/// `each_mut` hands out every state's look once, in the order the fields declare them.
#[test]
fn each_mut_reaches_every_state_in_order() {
    let mut look = StatefulLook::default();
    for (size, state) in [1.0, 2.0, 3.0, 4.0].into_iter().zip(look.each_mut()) {
        state.text.font_size = Some(size);
    }
    assert_eq!(
        [&look.normal, &look.hovered, &look.active, &look.disabled]
            .map(|state| state.text.font_size),
        [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]
    );
}

/// The two built-in palettes are what `stock` hands out, and they differ.
#[test]
fn stock_picks_each_built_in_palette() {
    assert_eq!(*Palette::stock(ColorScheme::Dark), Palette::DARK);
    assert_eq!(*Palette::stock(ColorScheme::Light), Palette::LIGHT);
    assert_ne!(Palette::DARK, Palette::LIGHT);
}

/// A surface an app dresses itself is refused where the recipes leave one opaque: a gradient fill,
/// which has no one color to fill by, and a fill the material would not show through.
#[test]
fn dress_refuses_a_gradient_and_an_opaque_fill() {
    let solid = Chrome::new(RgbaF32::BLACK);
    let gradient = Chrome::new(Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]));
    for (panel, fill_alpha, rule) in [
        (gradient, 0.6, "must have a solid fill"),
        (solid, 1.0, "a fraction under 1"),
    ] {
        let float = FloatMaterial {
            fill_alpha,
            ..FROSTED
        };
        panic_probe::assert_panics_with(rule, || {
            float.dress(&mut panel.clone(), &mut None, RgbaF32::WHITE);
        });
    }
}

/// A dressed panel keeps its color at the float's alpha, over the float's material, which falls back
/// to the color at the least alpha that holds the ink over any page, and which is bound so the ink
/// holds on the fill: by a ceiling under a light ink and by a floor under a dark one.
#[test]
fn dress_binds_the_material_to_the_ink() {
    let light = (RgbaF32::hex(0x1b1d20), RgbaF32::hex(0xe8e8e8));
    let dark = (light.1, light.0);
    for (surface, ink) in [light, dark] {
        let (mut panel, mut material) = (Chrome::new(surface), None);
        FROSTED.dress(&mut panel, &mut material, ink);
        let fill = surface.with_alpha(0.6);
        assert_eq!(panel, Chrome::new(fill));
        let fallback = surface.with_alpha(fallback_alpha(ink, surface));
        let bare = Material::frosted(20.0).with_fallback(fallback);
        let want = if ink.luminance() > surface.luminance() {
            bare.with_max_luminance_for(ink, fill)
        } else {
            bare.with_min_luminance_for(ink, fill)
        };
        assert_eq!(material, Some(want), "{ink:?}");
    }
}

/// The ring takes the palette's focus color, not its accent, and an inner hairline of the ink on
/// the accent.
#[test]
fn the_focus_ring_wears_the_focus_color() {
    let p = Palette {
        border_focused: RgbaF32::hex(0x2f6fd0),
        ..Palette::DARK
    };
    let ring = FocusRingTheme::from_parts(&p, &Metrics::DEFAULT);
    assert_eq!(
        (ring.color, ring.width, ring.inner),
        (p.border_focused, 2.0, Border::new(p.on_accent, 1.0))
    );
}

/// A text step is a font size: a file's `body: 0.0` is refused.
#[test]
fn a_text_step_is_a_font_size() {
    let valid = pretty(&Metrics::DEFAULT);
    let zero = valid.replacen("body: 14.0", "body: 0.0", 1);
    assert_ne!(zero, valid, "`body: 14.0` is not in the metrics");
    let error = ron::from_str::<Metrics>(&zero).expect_err("a zero body");
    assert!(
        error.to_string().contains(domain::FONT_LENGTH_RULE),
        "unexpected serde error: {error}"
    );
}

#[test]
fn widget_look_serde_roundtrip() {
    let cases = [
        WidgetLook::default(),
        WidgetLook {
            chrome: Chrome {
                corners: Corners::all(6.0),
                paint: Paint {
                    fill: RgbaF32::hex(0x336699).into(),
                    border: Border::new(RgbaF32::hex(0xffffff), 1.5),
                    shadow: Shadow::NONE,
                },
            },
            text: TextStyleOverrides::NONE.with_font_size(20.0),
        },
        WidgetLook {
            chrome: Chrome::NONE,
            text: TextStyleOverrides::NONE.with_color(RgbaF32::hex(0x808080)),
        },
        WidgetLook {
            chrome: Chrome::NONE,
            text: TextStyleOverrides {
                family: Some(FontFamily::MONO),
                weight: Some(FontWeight::BOLD),
                slant: Some(FontSlant::Italic),
                ..TextStyleOverrides::NONE
                    .with_font_size(13.0)
                    .with_line_height_factor(1.5)
            },
        },
    ];
    for look in cases {
        let serialized = pretty(&look);
        let parsed: WidgetLook = ron::from_str(&serialized).expect("parse");
        assert_eq!(look, parsed);
        // A file names only the axes a look overrides; an inheriting look writes no `text`.
        assert_eq!(
            serialized.contains("text:"),
            !look.text.is_empty(),
            "{serialized}"
        );
        assert!(!serialized.contains("None"), "{serialized}");
    }
}

/// A material in a file names its effect with its parameters, the lanes its effect declares in
/// order, and its fallback, and only what differs from its defaults; each field is checked by its
/// kind: a blur a length, a luminance ceiling a factor, at most 8 finite parameters. An effect is
/// a name a file cannot leave out, which the theme's set checks against the loaded effects, with
/// the count of its lanes. What loads writes back to the same text.
#[test]
fn materials_load_by_their_kinds() {
    let blur = |rest: &str| {
        format!(
            "(effect: (name: \"palantir.frosted\", params: [1.0, 0.0]), fallback: Brush(Solid(\"#000000\")){rest})"
        )
    };
    for (label, ron, want) in [
        (
            "blur alone",
            blur(", backdrop_blur: 8.0"),
            Some(Material::blur(8.0).with_fallback(RgbaF32::BLACK)),
        ),
        (
            "frosted, its parameters in order",
            "(effect: (name: \"palantir.frosted\", params: [0.0, 0.04]), backdrop_blur: 20.0)".to_owned(),
            Some(
                Material::new(
                    EffectName::FROSTED,
                    FrostedParams {
                        saturation: 0.0,
                        noise: 0.04,
                    },
                )
                .with_backdrop_blur(20.0),
            ),
        ),
        (
            "window glass",
            "(effect: (name: \"palantir.glass\", params: [1.0, 0.0, 24.0, 16.0, 1.5, 0.06, 0.6]))"
                .to_owned(),
            Some(Material::glass(Lens::WINDOW_GLASS)),
        ),
        (
            "the theme's fallback",
            "(effect: (name: \"palantir.frosted\", params: [1.0, 0.0]), backdrop_blur: 8.0)".to_owned(),
            Some(Material::blur(8.0)),
        ),
        (
            "named the theme's",
            "(effect: (name: \"palantir.frosted\", params: [1.0, 0.0]), fallback: ThemeSurface)".to_owned(),
            Some(Material::blur(0.0)),
        ),
        (
            "no effect",
            "(fallback: Brush(Solid(\"#000000\")), backdrop_blur: 8.0)".to_owned(),
            None,
        ),
        ("negative blur", blur(", backdrop_blur: -1.0"), None),
        ("a NaN parameter", "(effect: (name: \"palantir.frosted\", params: [NaN]))".to_owned(), None),
        ("an infinite parameter", "(effect: (name: \"palantir.frosted\", params: [inf]))".to_owned(), None),
        (
            "nine parameters",
            "(effect: (name: \"palantir.frosted\", params: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]))"
                .to_owned(),
            None,
        ),
        (
            "ceiling",
            blur(", max_luminance: Some(0.05)"),
            Some(
                Material::blur(0.0)
                    .with_fallback(RgbaF32::BLACK)
                    .with_max_luminance(0.05),
            ),
        ),
        (
            "no ceiling",
            blur(", max_luminance: None"),
            Some(Material::blur(0.0).with_fallback(RgbaF32::BLACK)),
        ),
        (
            "negative ceiling",
            blur(", max_luminance: Some(-0.1)"),
            None,
        ),
        ("NaN ceiling", blur(", max_luminance: Some(NaN)"), None),
        ("infinite ceiling", blur(", max_luminance: Some(inf)"), None),
    ] {
        let got = ron::from_str::<Material>(&ron).ok();
        assert_eq!(got, want, "{label}");
        if let Some(want) = want {
            let written = ron::to_string(&want).expect(label);
            assert_eq!(
                ron::from_str::<Material>(&written).ok(),
                Some(want),
                "{label}"
            );
        }
    }
    assert_eq!(
        ron::to_string(&Material::frosted(20.0)).unwrap(),
        "(effect:(name:\"palantir.frosted\",params:[1.8,0.04]),backdrop_blur:20.0)"
    );
}

/// An override is checked as far as the axes it names reach: a size or leading alone, both
/// together as the face they make. `16 × 0.000001 = 0.000016` is under EPS = 0.0001 though each
/// half is valid alone.
#[test]
fn text_overrides_reject_invalid_metrics_on_load() {
    for (label, ron, ok) in [
        ("empty", "()", true),
        ("color only", "(color: Some(\"#ff0000\"))", true),
        ("size", "(font_size: Some(13.0))", true),
        ("zero size", "(font_size: Some(0.0))", false),
        ("NaN size", "(font_size: Some(NaN))", false),
        ("sub-epsilon size", "(font_size: Some(0.00005))", false),
        ("leading", "(line_height_factor: Some(0.5))", true),
        (
            "tiny leading alone",
            "(line_height_factor: Some(0.000001))",
            true,
        ),
        ("zero leading", "(line_height_factor: Some(0.0))", false),
        (
            "negative leading",
            "(line_height_factor: Some(-1.0))",
            false,
        ),
        ("infinite leading", "(line_height_factor: Some(inf))", false),
        (
            "sub-epsilon face",
            "(font_size: Some(16.0), line_height_factor: Some(0.000001))",
            false,
        ),
        (
            "valid face",
            "(font_size: Some(16.0), line_height_factor: Some(1.5))",
            true,
        ),
    ] {
        match ron::from_str::<TextStyleOverrides>(ron) {
            Ok(_) => assert!(ok, "{label}: loaded"),
            Err(error) => {
                assert!(!ok, "{label}: rejected: {error}");
                assert!(
                    error.to_string().contains(domain::FONT_LENGTH_RULE),
                    "{label}: unexpected serde error: {error}",
                );
            }
        }
    }
}

#[test]
fn animated_look_line_height_delegates_to_text_style() {
    let look = AnimatedLook {
        chrome: Chrome::default(),
        text: TextStyle {
            font_size: 16.0,
            color: RgbaF32::TRANSPARENT,
            line_height_factor: 1.5,
            family: FontFamily::SANS,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Normal,
        },
    };
    assert_eq!(look.text.font().line_height, 24.0);
}
