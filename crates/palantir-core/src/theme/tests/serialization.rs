use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::frosted_params::FrostedParams;
use crate::primitives::effect::lens::Lens;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::math::domain;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::look::WidgetLook;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::text_style_overrides::TextStyleOverrides;

use super::pretty;

/// The default theme saves and loads back to the same value, and every color it holds is on the
/// 8-bit grid, so its file is all hex.
#[test]
fn default_theme_roundtrips_through_ron() {
    let serialized = pretty(&Theme::stock(ColorScheme::Dark));
    let loaded: Theme = ron::from_str(&serialized).expect("parse");
    assert_eq!(loaded, Theme::stock(ColorScheme::Dark));
    assert_eq!(pretty(&loaded), serialized);
    assert!(!serialized.contains("color("), "an off-grid default color");
    // A material costs a capture and a blur each frame what lies under it repaints, so only what
    // floats over content wears one. A file omits a chrome's absent material.
    assert_eq!(serialized.matches("material:").count(), 5);
    let opaque = Metrics {
        float_material: None,
        ..Metrics::DEFAULT
    };
    let opaque = pretty(&Theme::from_parts(&Palette::DARK, &opaque));
    assert_eq!(opaque.matches("material:").count(), 0);

    // A theme's transition is its own value in the file, a duration or a spring.
    for transition in [AnimationSpec::SNAP, AnimationSpec::spring(300.0, 10.0)] {
        let theme = Theme {
            transition,
            ..Theme::stock(ColorScheme::Dark)
        };
        let file = pretty(&theme);
        assert_ne!(file, serialized);
        let loaded: Theme = ron::from_str(&file).expect("parse");
        assert_eq!(loaded.transition, transition);
    }
}

/// A theme file's field no theme type names fails the load and names itself, in every struct a
/// theme file reaches, as each derives `#[serde(deny_unknown_fields)]`: the stock dark theme with
/// one unknown field put into one struct body at a time. A renamed field, `blur` for a material's
/// `backdrop_blur`, fails the same way.
#[test]
fn an_unknown_field_fails_the_load_in_every_struct() {
    let file = pretty(&Theme::stock(ColorScheme::Dark));
    let lines: Vec<&str> = file.lines().collect();
    let names_field = |line: &str| {
        let line = line.trim_start();
        line.split_once(':').is_some_and(|(name, _)| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
    };
    let mut swept = Vec::new();
    for (at, pair) in lines.windows(2).enumerate() {
        if !(pair[0].trim_end().ends_with('(') && names_field(pair[1])) {
            continue;
        }
        let indent = &pair[1][..pair[1].len() - pair[1].trim_start().len()];
        let mut edited = lines.clone();
        let unknown = format!("{indent}unknown_field_xyz: 0,");
        edited.insert(at + 1, &unknown);
        let error = ron::from_str::<Theme>(&edited.join("\n"))
            .err()
            .unwrap_or_else(|| panic!("an unknown field below line {} loaded", at + 1))
            .to_string();
        assert!(
            error.contains("unknown_field_xyz"),
            "line {}: {error}",
            at + 1
        );
        swept.push(pair[0].trim());
    }
    for widget in [
        "button: (",
        "checkbox: (",
        "radio: (",
        "switch: (",
        "toggle: (",
        "tabs: (",
        "text_edit: (",
        "menu_bar: (",
        "drag_value: (",
        "expander: (",
        "item: (",
        "defaults: (",
    ] {
        assert!(swept.contains(&widget), "{widget} swept");
    }

    let renamed = file.replacen("backdrop_blur:", "blur:", 1);
    assert_ne!(renamed, file, "the stock theme holds a material");
    let error = ron::from_str::<Theme>(&renamed).expect_err("a renamed field loaded");
    assert!(error.to_string().contains("`blur`"), "{error}");

    // A setting of one toggle is no setting of another.
    let radio = file.replacen("dot_inset:", "check_points:", 1);
    assert_ne!(radio, file, "the stock radio holds a dot");
    let error = ron::from_str::<Theme>(&radio).expect_err("a radio's tick loaded");
    assert!(error.to_string().contains("`check_points`"), "{error}");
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
