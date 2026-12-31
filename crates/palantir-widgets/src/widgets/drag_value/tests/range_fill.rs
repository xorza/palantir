//! The share of its range a chip shows as a fill under its figures.

use glam::{UVec2, Vec2};

use crate::internals::given::Given;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::drag_value::DragValue;
use crate::widgets::drag_value::number_edit::DragValueState;
use crate::widgets::edit::Edit;
use crate::widgets::panel::Panel;
use palantir_core::parts::{LoweredBrush, RgbaF16};
use palantir_core::widget::Recorder;
use palantir_core::{Configure, Key, Layer, PointerButton, Response, TranslateScale, Ui, WidgetId};
use palantir_host::Harness;

/// A chip 100 px wide in the stock theme with 3 px of margin, with a range fill.
fn chip(
    ui: &mut Recorder,
    id: WidgetId,
    value: f64,
    range: std::ops::RangeInclusive<f64>,
) -> Response<Edit<f64>> {
    Panel::hstack()
        .id(WidgetId::from_hash("range-fill-row"))
        .show(ui, |ui| {
            DragValue::new(value)
                .range(range)
                .range_fill(true)
                .speed(0.01)
                .size((100.0, 30.0))
                .margin(3.0)
                .id(id)
                .show(ui)
        })
        .inner
}

/// 0.25 of [0, 1] fills a quarter of the chip, 25 px of its 100 from the left edge, the rest 75
/// px; the chip keeps the whole box the caller sized and placed, its margin outside it, also while
/// the editor is open.
#[test]
fn a_range_fill_covers_the_values_share() {
    let id = WidgetId::from_hash("range-fill");
    let mut h = Harness::mono(UVec2::new(300, 60));
    let value = 0.25;
    h.frame(|ui| {
        chip(ui, id, value, 0.0..=1.0);
    });
    h.frame(|ui| {
        chip(ui, id, value, 0.0..=1.0);
    });
    let chip_rect = h.rect(id).expect("the chip");
    let fill = h.rect(id.with("fill")).expect("the fill");
    let rest = h.rect(id.with("rest")).expect("the rest");
    assert_eq!((chip_rect.size.w, chip_rect.size.h), (100.0, 30.0));
    assert_eq!(
        chip_rect.min,
        Vec2::new(3.0, 3.0),
        "the margin outside the box"
    );
    assert_eq!(h.rect(id.with("range")), Some(chip_rect), "one box");
    assert_eq!(fill.min, chip_rect.min);
    assert_eq!((fill.size.w, fill.size.h), (25.0, 30.0));
    assert_eq!(rest.size.w, 75.0);
    assert_eq!(rest.max(), chip_rect.max());

    h.ui_mut().set_focus(id);
    h.key(Key::Enter);
    h.frame(|ui| {
        chip(ui, id, value, 0.0..=1.0);
    });
    assert!(
        matches!(
            h.state::<DragValueState>(id),
            Some(DragValueState::Editing { .. })
        ),
        "premise: the editor is open"
    );
    assert_eq!(h.rect(id), Some(chip_rect), "the editor keeps the box");
}

/// The fill follows a scrub as it is held, for an app that takes each number and for one that takes
/// the commit: 25 px right at 0.01 a pixel takes 0.25 to 0.5, half the chip's 100 px.
#[test]
fn the_fill_follows_a_held_scrub() {
    let id = WidgetId::from_hash("range-fill-scrub");
    for deferred in [false, true] {
        let mut h = Harness::acting(UVec2::new(300, 60));
        let mut value = 0.25;
        let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64| {
            let show = |ui: &mut Ui<Edit<f64>>, &value: &f64| {
                chip(ui, id, value, 0.0..=1.0).on_event(ui, |edit| edit);
            };
            if deferred {
                Given::deferred(h, value, show);
            } else {
                Given::live(h, value, show);
            }
            h.rect(id.with("fill")).unwrap().size.w
        };
        frame(&mut h, &mut value);
        assert_eq!(frame(&mut h, &mut value), 25.0);
        let center = h.rect(id).expect("the chip").center();
        h.press(center, PointerButton::Left);
        frame(&mut h, &mut value);
        h.drag_to(center + Vec2::new(25.0, 0.0));
        assert_eq!(frame(&mut h, &mut value), 50.0, "deferred: {deferred}");
        assert_eq!(value, if deferred { 0.25 } else { 0.5 });
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h, &mut value), 50.0, "deferred: {deferred}");
        assert_eq!(value, 0.5);
    }
}

/// A transform the caller gives moves the figures alone, as [`Configure::transform`] says of any
/// widget: translated 10 px right, the box stays at 0 with a range fill and without, and under the
/// editor that opens in it, and the fill stays at its left edge.
#[test]
fn a_transform_leaves_the_box_and_the_fill_in_place() {
    let id = WidgetId::from_hash("range-fill-moved");
    for range_fill in [false, true] {
        let mut h = Harness::mono(UVec2::new(300, 60));
        let show = |ui: &mut Ui<_>| {
            DragValue::new(0.25)
                .range(0.0..=1.0)
                .range_fill(range_fill)
                .size((100.0, 30.0))
                .transform(TranslateScale::new(Vec2::new(10.0, 0.0), 1.0))
                .id(id)
                .show(ui);
        };
        h.frame(show);
        h.frame(show);
        let chip = h.rect(id).expect("the chip");
        assert_eq!(chip.min.x, 0.0, "range fill {range_fill}");
        if range_fill {
            let fill = h.rect(id.with("fill")).expect("the fill");
            assert_eq!(fill.min, chip.min);
            assert_eq!(fill.size.w, 25.0);
        }

        h.ui_mut().set_focus(id);
        h.key(Key::Enter);
        h.frame(show);
        assert!(
            matches!(
                h.state::<DragValueState>(id),
                Some(DragValueState::Editing { .. })
            ),
            "premise: the editor is open"
        );
        assert_eq!(h.rect(id), Some(chip), "range fill {range_fill}");
    }
}

/// No fill shows while the setter is off, while an end of the range is infinite, or while the
/// editor is open; the chip is then one node, as a plain drag value is.
#[test]
fn no_fill_shows_unbounded_off_or_typing() {
    let id = WidgetId::from_hash("range-fill-off");
    let mut h = Harness::mono(UVec2::new(300, 60));
    let value = 0.25;
    let show = |h: &mut Harness, fill: bool, max: f64| {
        h.frame(|ui| {
            DragValue::new(value)
                .range(0.0..=max)
                .range_fill(fill)
                .id(id)
                .show(ui);
        });
        h.frame(|ui| {
            DragValue::new(value)
                .range(0.0..=max)
                .range_fill(fill)
                .id(id)
                .show(ui);
        });
        h.rect(id.with("fill")).is_some()
    };
    assert!(show(&mut h, true, 1.0), "premise: a bounded fill shows");
    assert!(!show(&mut h, false, 1.0), "off");
    assert!(!show(&mut h, true, f64::INFINITY), "no ceiling");
    assert!(show(&mut h, true, 1.0));
    h.ui_mut().set_focus(id);
    h.key(Key::Enter);
    assert!(!show(&mut h, true, 1.0), "typing");
}

/// The fill wears the theme's range fill on a chip that takes input, and its disabled one on a
/// disabled chip.
#[test]
fn a_disabled_chip_wears_the_disabled_fill() {
    let id = WidgetId::from_hash("range-fill-disabled");
    for disabled in [false, true] {
        let mut h = Harness::mono(UVec2::new(300, 60));
        let value = 0.5;
        h.frame(|ui| {
            DragValue::new(value)
                .range(0.0..=1.0)
                .range_fill(true)
                .disabled(disabled)
                .id(id)
                .show(ui);
        });
        let theme = h.ui_mut().theme_part::<WidgetsTheme>().drag_value.clone();
        assert_ne!(theme.range_fill, theme.range_fill_disabled, "premise");
        let want = RgbaF16::of(if disabled {
            theme.range_fill_disabled
        } else {
            theme.range_fill
        });
        let node = h.node_of(id.with("fill")).expect("the fill").node;
        let fill = h
            .ui()
            .tree(Layer::Main)
            .chrome(node)
            .expect("the fill paints chrome")
            .fill;
        assert!(
            matches!(fill, LoweredBrush::Solid(got) if got == want),
            "disabled {disabled}: {fill:?}, want {want:?}"
        );
    }
}
