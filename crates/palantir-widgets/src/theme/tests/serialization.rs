use crate::theme::Theme;
use palantir_core::{AnimationSpec, ColorScheme, Metrics, Palette};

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
        let mut theme = Theme::stock(ColorScheme::Dark);
        theme.base.transition = transition;
        let file = pretty(&theme);
        assert_ne!(file, serialized);
        let loaded: Theme = ron::from_str(&file).expect("parse");
        assert_eq!(loaded.base.transition, transition);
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
