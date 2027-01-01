use palantir_core::ColorScheme;
use ron::Value;

use super::{pretty, scaled};
use crate::theme::Theme;
use ron::ser;

/// The size a disabled button shapes its label at; the look names only color, so it is
/// `theme.text`'s.
fn disabled_size(theme: &Theme) -> f32 {
    theme
        .widgets
        .button
        .unselected
        .disabled
        .to_animated(theme.base.text)
        .text
        .font_size
}

/// The size the tooltip names for its text.
fn tooltip_size(theme: &Theme) -> f32 {
    theme
        .widgets
        .tooltip
        .text
        .font_size
        .expect("the tooltip overrides the size")
}

/// The size the picker's value chips name for themselves.
fn value_size(theme: &Theme) -> f32 {
    theme
        .widgets
        .color_picker
        .value
        .looks
        .normal
        .text
        .font_size
        .expect("the picker's value chips override the size")
}

#[test]
fn scale_text_is_relative_and_total() {
    let mut theme = Theme::stock(ColorScheme::Dark);
    let body = theme.base.text.font_size;
    let tooltip = tooltip_size(&theme);
    let value = value_size(&theme);
    assert_eq!(disabled_size(&theme), body);

    theme = scaled(&theme, 2.0);
    assert_eq!(theme.base.text.font_size, body * 2.0);
    assert_eq!(tooltip_size(&theme), tooltip * 2.0);
    assert_eq!(value_size(&theme), value * 2.0);
    assert_eq!(disabled_size(&theme), body * 2.0);

    // Composes: 2.0 × 0.75 = 1.5, not 0.75.
    theme = scaled(&theme, 0.75);
    assert_eq!(theme.base.text.font_size, body * 1.5);
    assert_eq!(tooltip_size(&theme), tooltip * 1.5);
    assert_eq!(value_size(&theme), value * 1.5);

    // Inverts to baseline: 1.5 × (1 / 1.5) = 1.0.
    theme = scaled(&theme, 1.0 / 1.5);
    assert_eq!(theme.base.text.font_size, body);
    assert_eq!(tooltip_size(&theme), tooltip);
    assert_eq!(value_size(&theme), value);
    assert_eq!(disabled_size(&theme), body);
}

#[test]
fn scale_text_reaches_every_font_size() {
    fn walk(path: &str, before: &Value, after: &Value) {
        match (before, after) {
            (Value::Map(before), Value::Map(after)) => {
                assert_eq!(
                    before.keys().collect::<Vec<_>>(),
                    after.keys().collect::<Vec<_>>(),
                    "key set changed at {path}"
                );
                for (key, value) in before.iter() {
                    let name = match key {
                        Value::String(name) => name.clone(),
                        other => format!("{other:?}"),
                    };
                    walk(&format!("{path}.{name}"), value, &after[key]);
                }
            }
            // A present `Option` is a node of its own, stepped through rather than compared whole.
            (Value::Option(Some(before)), Value::Option(Some(after))) => {
                walk(path, before, after);
            }
            (Value::Seq(before), Value::Seq(after)) => {
                assert_eq!(before.len(), after.len(), "seq len changed at {path}");
                for (idx, (before, after)) in before.iter().zip(after).enumerate() {
                    walk(&format!("{path}[{idx}]"), before, after);
                }
            }
            (Value::Number(before), Value::Number(after)) if path.ends_with("font_size") => {
                let (before, after) = (before.into_f64(), after.into_f64());
                assert_eq!(
                    after,
                    before * 2.0,
                    "{path}: {after} is not double {before}"
                );
            }
            _ => assert_eq!(before, after, "non-font value changed at {path}"),
        }
    }

    /// The theme as a generic tree. `Value` can't name an enum variant, but both sides flatten
    /// alike, so differences still show.
    fn tree(theme: &Theme) -> Value {
        ron::from_str(&ser::to_string(theme).expect("serialize")).expect("reparse")
    }

    let mut theme = Theme::stock(ColorScheme::Dark);
    let before = tree(&theme);
    theme = scaled(&theme, 2.0);
    walk("theme", &before, &tree(&theme));
}

/// What core says of a font size a theme file cannot hold.
const FONT_LENGTH_RULE: &str = "font size and line height must be finite and above the UI epsilon";
const FILE_LENGTH_RULE: &str = "a length in a file must be finite, not negative, and at most 8192";

#[test]
fn theme_deserialization_rejects_invalid_text_metrics() {
    let valid = pretty(&Theme::stock(ColorScheme::Dark));
    let cases = [
        ("zero font", "font_size: 14.0", "font_size: 0.0"),
        ("negative font", "font_size: 14.0", "font_size: -1.0"),
        ("sub-epsilon font", "font_size: 14.0", "font_size: 0.00005"),
        ("epsilon font", "font_size: 14.0", "font_size: 0.0001"),
        ("NaN font", "font_size: 14.0", "font_size: NaN"),
        ("infinite font", "font_size: 14.0", "font_size: inf"),
        (
            "zero line height",
            "line_height_factor: 1.2",
            "line_height_factor: 0.0",
        ),
        (
            "negative line height",
            "line_height_factor: 1.2",
            "line_height_factor: -1.0",
        ),
        (
            "sub-epsilon line height",
            "line_height_factor: 1.2",
            "line_height_factor: 0.000001",
        ),
        (
            "epsilon line height",
            "line_height_factor: 1.2",
            "line_height_factor: 0.00000625",
        ),
        (
            "NaN line height",
            "line_height_factor: 1.2",
            "line_height_factor: NaN",
        ),
        (
            "infinite line height",
            "line_height_factor: 1.2",
            "line_height_factor: inf",
        ),
        (
            "zero override font",
            "font_size: Some(12.0)",
            "font_size: Some(0.0)",
        ),
        (
            "NaN override font",
            "font_size: Some(12.0)",
            "font_size: Some(NaN)",
        ),
    ];

    for (label, from, to) in cases {
        let invalid = valid.replacen(from, to, 1);
        assert_ne!(invalid, valid, "{label}: `{from}` is not in the theme");
        let error = ron::from_str::<Theme>(&invalid).expect_err(label);
        assert!(
            error.to_string().contains(FONT_LENGTH_RULE),
            "{label}: unexpected serde error: {error}",
        );
    }

    // A font size in a file is a length there: 8192 loads, past it is refused, as the base size
    // and as an override.
    for (from, at, past) in [
        ("font_size: 14.0", "font_size: 8192.0", "font_size: 8192.5"),
        (
            "font_size: Some(12.0)",
            "font_size: Some(8192.0)",
            "font_size: Some(8192.5)",
        ),
    ] {
        assert!(
            ron::from_str::<Theme>(&valid.replacen(from, at, 1)).is_ok(),
            "{at}"
        );
        let error = ron::from_str::<Theme>(&valid.replacen(from, past, 1)).expect_err(past);
        assert!(
            error.to_string().contains(FILE_LENGTH_RULE),
            "{past}: {error}"
        );
    }
}

/// A scaled theme is just a theme with bigger fonts: a TOML round-trip reproduces it exactly and a
/// further scale composes off the parsed sizes.
#[test]
fn scaled_theme_survives_a_serde_roundtrip() {
    let baseline = Theme::stock(ColorScheme::Dark);
    let body_font_size = baseline.base.text.font_size;
    let tooltip_font_size = tooltip_size(&baseline);
    let value_font_size = value_size(&baseline);
    let scaled_up = scaled(&baseline, 2.0);

    let serialized = pretty(&scaled_up);
    let mut parsed = ron::from_str::<Theme>(&serialized).expect("parse scaled theme");
    assert_eq!(parsed.base.text.font_size, body_font_size * 2.0);
    assert_eq!(tooltip_size(&parsed), tooltip_font_size * 2.0);
    assert_eq!(value_size(&parsed), value_font_size * 2.0);

    parsed = scaled(&parsed, 0.75);
    assert_eq!(parsed.base.text.font_size, body_font_size * 1.5);
    assert_eq!(tooltip_size(&parsed), tooltip_font_size * 1.5);
    assert_eq!(value_size(&parsed), value_font_size * 1.5);
}
