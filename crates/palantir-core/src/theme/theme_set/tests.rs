use crate::effect::effect_registry::EffectRegistry;
use crate::internals::panic_probe;
use crate::primitives::color::RgbaF32;
use crate::primitives::math::domain::EPS;
use crate::primitives::math::lerp::Lerp as _;
use crate::primitives::paint::error::PaintError;
use crate::primitives::value_check::BrokenNumber;
use crate::text::font_family::FontFamily;
use crate::theme::base_theme::BaseTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::error::ThemeError;
use crate::theme::metrics::TextSteps;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::theme::theme_part::ThemePart as _;
use crate::theme::theme_part::test_internals::{Badge, Hinge};
use crate::theme::theme_set::{SCALED_TEXT_METRICS_ERROR, TEXT_SCALE_ERROR, ThemeSet};
use crate::theme::theme_slots::ThemeSlot;
use crate::theme::theme_value_error::{BrokenValue, ThemeValueError};

const RED: RgbaF32 = RgbaF32::new(1.0, 0.0, 0.0, 1.0);

fn dark() -> ThemeSet {
    ThemeSet::new(BaseTheme::stock(ColorScheme::Dark))
}

fn badge() -> Badge {
    Badge::stock(ColorScheme::Dark)
}

/// Every text slot resolved over its set's ambient style, in walk order.
fn resolved_text(set: &ThemeSet) -> Vec<TextStyle> {
    let mut styles = Vec::new();
    set.each_slot(&mut |slot| match slot {
        ThemeSlot::Style(style) => styles.push(*style),
        ThemeSlot::Overrides(o) => styles.push(o.apply(&set.base().text)),
        ThemeSlot::Size(size) => styles.push(set.base().text.with_font_size(size)),
        ThemeSlot::Press(_) | ThemeSlot::Material(_) => {}
    });
    styles
}

/// A set holds one part of each type, the last one given, and sets are equal by their parts in any
/// order; a set reads no part it lacks.
#[test]
fn a_set_holds_one_part_of_each_type() {
    let wide = Badge {
        width: 9.0,
        ..badge()
    };
    let hinge = Hinge { width: 5.0 };
    let set = dark().with(badge()).with(hinge.clone()).with(wide.clone());
    assert_eq!(set.slots().len(), 2);
    assert_eq!(*set.part::<Badge>().unwrap(), wide);
    assert_eq!(*set.part::<Hinge>().unwrap(), hinge);
    assert!(dark().with(wide.clone()).part::<Hinge>().is_none());

    assert_eq!(set, dark().with(wide.clone()).with(hinge.clone()));
    assert_eq!(set, dark().with(hinge.clone()).with(wide.clone()));
    assert_ne!(set, dark().with(hinge.clone()).with(badge()));
    assert_ne!(set, dark().with(wide.clone()));
    assert_ne!(dark().with(wide), dark().with(hinge));
}

/// A scale reaches the base and each part, and leaves alone what is no font size and a set that
/// shares the parts.
#[test]
fn a_scale_reaches_the_text_of_every_part() {
    let mut named = badge();
    named.label.font_size = Some(10.0);
    let set = dark().with(named.clone());
    let mut scaled = set.clone();
    scaled.scale_text(2.0);
    // The stock ramp is 12, 14 and 16 px, the body its middle step.
    assert_eq!(scaled.base().text.font_size, 28.0);
    let part = scaled.part::<Badge>().unwrap();
    assert_eq!(part.label, named.label.with_font_size(20.0));
    assert_eq!(part.caption, named.caption.with_font_size(28.0));
    assert_eq!(
        part.steps,
        TextSteps {
            caption: 24.0,
            body: 28.0,
            title: 32.0,
        }
    );
    assert_eq!(part.width, named.width);
    assert_eq!(set, dark().with(named), "the set it was cloned from");
}

/// A look's override is checked as the face it folds into. The first overflows alone
/// (`f32::MAX / 2 × 4` is infinite; the ambient `14 × 4 = 56` is fine). The second is valid alone
/// and at 1× but at 1/1000 its leading `14 × 0.001 × 0.001 = 0.000014` px is under
/// `EPS = 0.0001`, while the ambient `0.014 × 1.2` is above.
#[test]
fn a_scale_no_face_takes_is_refused_before_a_write() {
    let big = TextStyleOverrides::NONE.with_font_size(f32::MAX / 2.0);
    let tight = TextStyleOverrides::NONE.with_line_height_factor(0.001);
    let plain = TextStyleOverrides::NONE;
    for (case, label, factor, expected) in [
        ("zero", plain, 0.0, TEXT_SCALE_ERROR),
        ("negative", plain, -1.0, TEXT_SCALE_ERROR),
        ("not a number", plain, f32::NAN, TEXT_SCALE_ERROR),
        ("infinite", plain, f32::INFINITY, TEXT_SCALE_ERROR),
        ("overflow", plain, f32::MAX, SCALED_TEXT_METRICS_ERROR),
        (
            "sub-epsilon result",
            plain,
            EPS / 32.0,
            SCALED_TEXT_METRICS_ERROR,
        ),
        (
            "override size overflow",
            big,
            4.0,
            SCALED_TEXT_METRICS_ERROR,
        ),
        ("override leading", tight, 0.001, SCALED_TEXT_METRICS_ERROR),
    ] {
        let before = dark().with(Badge { label, ..badge() });
        let mut set = before.clone();
        panic_probe::assert_panics_with(expected, || set.scale_text(factor));
        assert_eq!(set, before, "{case}: partially written");
    }
    let mut steps = badge().steps;
    steps.title = f32::MAX / 2.0;
    let before = dark().with(Badge { steps, ..badge() });
    let mut set = before.clone();
    panic_probe::assert_panics_with(SCALED_TEXT_METRICS_ERROR, || set.scale_text(4.0));
    assert_eq!(set, before, "a step: partially written");
    // The set takes both factors without the overrides, so they are what each refuses.
    for factor in [4.0, 0.001] {
        dark().with(badge()).scale_text(factor);
    }
}

/// The check names the first face, in slot order, that the shaper refuses: a font size of 0 in the
/// base, and a part's leading that is valid alone and leads the ambient 14 px by 1.4e-5 px, under
/// the `EPS` of 1e-4.
#[test]
fn a_check_names_the_face_it_refuses() {
    let effects = EffectRegistry::default();
    assert_eq!(dark().with(badge()).check(&effects), Ok(()));
    let tight = Badge {
        label: TextStyleOverrides::NONE.with_line_height_factor(0.000001),
        ..badge()
    };
    let refused = ThemeError::Face {
        font_size: 14.0,
        line_height_factor: 0.000001,
    };
    assert_eq!(dark().with(tight.clone()).check(&effects), Err(refused));
    let mut base = BaseTheme::stock(ColorScheme::Dark);
    base.text.font_size = 0.0;
    assert_eq!(
        ThemeSet::new(base).with(tight).check(&effects),
        Err(ThemeError::Face {
            font_size: 0.0,
            line_height_factor: 1.2,
        })
    );
}

/// An override axis one end names and the other leaves to its ambient style blends from what
/// each end shows: the absent side's ambient value. A face, with no blend, switches from the
/// ambient one. The ends themselves show what they did. On its own a set of overrides has no
/// ambient, so the axis switches halfway.
#[test]
fn a_text_axis_one_end_leaves_to_the_ambient_blends_from_it() {
    let end = |color, font_size, label| {
        let mut base = BaseTheme::stock(ColorScheme::Dark);
        base.text.color = color;
        base.text.font_size = font_size;
        ThemeSet::new(base).with(Badge { label, ..badge() })
    };
    let named = TextStyleOverrides {
        color: Some(RED),
        font_size: Some(20.0),
        family: Some(FontFamily::MONO),
        ..TextStyleOverrides::NONE
    };
    let bare = end(RgbaF32::WHITE, 14.0, TextStyleOverrides::NONE);
    let full = end(RgbaF32::BLACK, 18.0, named);
    let label = |from, to, t| {
        ThemeSet::blend_of(from, to, t)
            .part::<Badge>()
            .unwrap()
            .label
    };

    let mid = label(&bare, &full, 0.5);
    // 14 + (20 − 14)·½ = 17.
    assert_eq!(mid.font_size, Some(17.0));
    assert_eq!(mid.color, Some(RgbaF32::lerp(&RgbaF32::WHITE, &RED, 0.5)));
    assert_eq!(mid.family, Some(FontFamily::MONO));
    assert_eq!(label(&bare, &full, 0.49).family, Some(FontFamily::SANS));
    let bare = end(RgbaF32::BLACK, 18.0, TextStyleOverrides::NONE);
    let full = end(RgbaF32::WHITE, 14.0, named);
    // 20 + (18 − 20)·½ = 19.
    assert_eq!(label(&full, &bare, 0.5).font_size, Some(19.0));

    let (mut from, mut to) = (full.clone(), bare.clone());
    ThemeSet::share_text_axes(&mut from, &mut to, &mut Vec::new());
    assert_eq!(from, full, "one end named every axis the other does");
    assert_ne!(to, bare);
    assert_eq!(resolved_text(&to), resolved_text(&bare));

    assert_eq!(
        TextStyleOverrides::lerp(&TextStyleOverrides::NONE, &named, 0.49),
        TextStyleOverrides::NONE
    );
    assert_eq!(
        TextStyleOverrides::lerp(&TextStyleOverrides::NONE, &named, 0.5),
        named
    );
}

/// A theme built in code is read by no file reader, so its load checks each value: the base's, then
/// the parts', each named by its field.
#[test]
fn a_check_names_the_value_that_breaks_its_kind() {
    let effects = EffectRegistry::default();
    let mut base = BaseTheme::stock(ColorScheme::Dark);
    base.focus_ring.width = -1.0;
    let red = TextStyleOverrides::NONE.with_color(RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0));
    let part = Badge {
        label: red,
        ..badge()
    };
    let value = |field, broken| {
        Err(ThemeError::Value(ThemeValueError {
            field: Some(field),
            broken,
        }))
    };
    assert_eq!(
        ThemeSet::new(base).with(part.clone()).check(&effects),
        value("width", BrokenValue::Number(BrokenNumber::Length))
    );
    let refused = dark().with(part).check(&effects);
    assert_eq!(
        refused,
        value("label", BrokenValue::Paint(PaintError::Color))
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        format!("the theme's `label`: {}", PaintError::Color)
    );
}
