use super::pretty;
use crate::theme::Theme;
use crate::widgets::spinner::spinner_theme::SpinnerTheme;
use crate::widgets::tooltip::tooltip_theme::TooltipTheme;
use palantir_core::ColorScheme;
use std::time::Duration;

#[test]
fn tooltip_theme_defaults() {
    let theme = Theme::stock(ColorScheme::Dark).widgets.tooltip;
    assert_eq!(theme.delay, Duration::from_millis(500));
    assert_eq!(theme.warmup, Duration::from_secs(1));
    assert_eq!(theme.max_size.w, 280.0);
    assert!(theme.max_size.h.is_infinite());
    assert_eq!(theme.gap, 8.0);
}

#[test]
fn tooltip_timing_serde_stays_scalar_and_rejects_invalid_seconds() {
    let serialized = pretty(&Theme::stock(ColorScheme::Dark).widgets.tooltip);
    assert!(serialized.contains("delay: 0.5"));
    assert!(serialized.contains("warmup: 1.0"));

    for (field, valid, invalid) in [
        ("delay", "0.5", "-0.1"),
        ("delay", "0.5", "NaN"),
        ("delay", "0.5", "inf"),
        ("delay", "0.5", "3.4028235e38"),
        ("warmup", "1.0", "-0.1"),
        ("warmup", "1.0", "NaN"),
        ("warmup", "1.0", "inf"),
    ] {
        let input =
            serialized.replace(&format!("{field}: {valid}"), &format!("{field}: {invalid}"));
        let error = ron::from_str::<TooltipTheme>(&input).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("a duration must be finite, not negative, and representable"),
            "{field}={invalid}: {error}",
        );
    }

    let zeroed = serialized
        .replace("delay: 0.5", "delay: 0.0")
        .replace("warmup: 1.0", "warmup: 0.0");
    let parsed = ron::from_str::<TooltipTheme>(&zeroed).expect("zero timing");
    assert_eq!(parsed.delay, Duration::ZERO);
    assert_eq!(parsed.warmup, Duration::ZERO);
}

/// Seconds travel as `f64`, so 300 ms reads back to the nanosecond, and a spinner's period of
/// zero, which holds its arc still, reads back as zero.
#[test]
fn durations_read_back_exactly() {
    let stock = Theme::stock(ColorScheme::Dark);
    let tooltip = TooltipTheme {
        delay: Duration::from_millis(300),
        ..stock.widgets.tooltip
    };
    let parsed = ron::from_str::<TooltipTheme>(&pretty(&tooltip)).expect("parse");
    assert_eq!(parsed.delay, Duration::from_millis(300));

    for period in [Duration::from_millis(1400), Duration::ZERO] {
        let spinner = SpinnerTheme {
            period,
            ..stock.widgets.spinner.clone()
        };
        let parsed = ron::from_str::<SpinnerTheme>(&pretty(&spinner)).expect("parse");
        assert_eq!(parsed, spinner);
    }
}
