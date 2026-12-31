use glam::{UVec2, Vec2};

use crate::internals::size_trio::SizeTrio;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::bound_num::Numeric;
use crate::widgets::edit::Edit;
use crate::widgets::panel::Panel;
use crate::widgets::slider::{Slider, SliderRange};
use palantir_core::internals::Ui;
use palantir_core::parts::RgbaF16;
use palantir_core::suite_internals::panic_probe;
use palantir_core::{
    Configure, PointerButton, Size, Sizing, SystemScale, TranslateScale, Visibility, WidgetId,
};
use palantir_host::Harness;

/// The edits of a move that ends where it is.
const fn step<T: Copy>(value: T) -> [Edit<T>; 2] {
    [Edit::Changed(value), Edit::Committed(value)]
}

/// One frame of the slider `slider` makes over `value`, which follows its edits: these come back.
fn frame<'s, T: Numeric + Copy + 'static>(
    h: &mut Harness<Edit<T>>,
    value: &mut T,
    slider: impl Fn(T) -> Slider<'s, T>,
) -> Vec<Edit<T>> {
    h.frame_over(value, |ui, &value| {
        slider(value).show(ui).on_event(ui, |edit| edit);
    })
}

const fn range(min: f64, max: f64) -> SliderRange {
    SliderRange {
        min,
        max,
        step: None,
    }
}

/// Explicit `.size(...)` wins over the `Fill × knob_diameter` default; hugged, it is the knob alone.
#[test]
fn explicit_size_overrides_fill_default() {
    let v = 0.5_f64;
    let trio = SizeTrio::of((Sizing::fixed(120.0), Sizing::fixed(30.0)), |ui, size| {
        let mut slider = Slider::new(v, 0.0..=1.0);
        if let Some(size) = size {
            slider = slider.size(size);
        }
        slider.show(ui).node(ui)
    });
    assert_eq!(
        trio,
        SizeTrio {
            sized: Size::new(120.0, 30.0),
            hug: Size::new(18.0, 18.0),
            default: Size::new(400.0, 18.0),
        }
    );

    // The knob centers on the cross axis: in 40 px the 18 px of it start at `(40 - 18) / 2 = 11`.
    let id = WidgetId::from_hash("slider-align");
    let mut h = Harness::mono(UVec2::new(200, 100));
    h.frame(|ui| {
        Slider::new(v, 0.0..=1.0)
            .id(id)
            .size((200.0, 40.0))
            .show(ui);
    });
    let knob = h.layout_rect(id.with("knob"));
    assert_eq!(knob.unwrap().min.y - h.layout_rect(id).unwrap().min.y, 11.0);
}

/// An endpoint collapses one track segment to zero extent, and a NaN value lays out as the low end.
#[test]
fn endpoint_rails_collapse_without_invalid_fill_weights() {
    for (value, expected) in [
        (0.0, [0.0, 18.0, 102.0]),
        (1.0, [102.0, 18.0, 0.0]),
        (f64::NAN, [0.0, 18.0, 102.0]),
    ] {
        let mut h = Harness::mono(UVec2::new(120, 30));
        let root = h.frame_value(|ui| {
            Slider::new(value, 0.0..=1.0)
                .size((120.0, 18.0))
                .show(ui)
                .node(ui)
        });
        let widths: Vec<_> = h
            .main_child_rects(root)
            .into_iter()
            .map(|rect| rect.size.w)
            .collect();
        assert_eq!(widths, expected, "value {value}");
    }
}

/// Over 120 px a knob of 18 travels 102. From the middle of the range, whose knob has its own middle at
/// 60, the fill runs to the knob on either side and hides under it near there; from an end it runs
/// from the end of the track, and so it does from a value past the range or a NaN. The parts are given
/// as `[lead, fill, knob, rest]`, whose fill comes after the knob where it is over it.
#[test]
fn a_fill_runs_from_inside_the_range() {
    let id = WidgetId::from_hash("slider-from");
    for (value, from, lead, fill, knob, rest) in [
        (0.0, 0.0, 51.0, 0.0, 51.0, 51.0),
        (0.5, 0.0, 60.0, 16.5, 76.5, 25.5),
        (-0.5, 0.0, 25.5, 16.5, 25.5, 60.0),
        (1.0, 0.0, 60.0, 42.0, 102.0, 0.0),
        (-1.0, 0.0, 0.0, 42.0, 0.0, 60.0),
        (0.5, -1.0, 0.0, 76.5, 76.5, 25.5),
        (0.5, f64::NAN, 0.0, 76.5, 76.5, 25.5),
        (0.5, 1.0, 76.5, 25.5, 76.5, 0.0),
        (0.5, 7.0, 76.5, 25.5, 76.5, 0.0),
    ] {
        let mut h = Harness::mono(UVec2::new(200, 30));
        h.frame(|ui| {
            Slider::new(value, -1.0..=1.0)
                .fill_from(from)
                .id(id)
                .size((120.0, 18.0))
                .show(ui);
        });
        let part = |name| h.layout_rect(id.with(name)).unwrap();
        let widths = ["lead", "fill", "rest"].map(|name| part(name).size.w);
        assert_eq!(widths, [lead, fill, rest], "{value} from {from}");
        assert_eq!(part("knob").min.x, knob, "{value} from {from}");
        let is_after = part("fill").min.x > knob;
        assert_eq!(
            is_after,
            value < from.clamp(-1.0, 1.0),
            "{value} from {from}"
        );
    }
}

#[test]
fn fraction_of_maps_and_clamps() {
    let cases = [
        (50.0, 0.0, 100.0, 0.5),
        (0.0, 0.0, 100.0, 0.0),
        (100.0, 0.0, 100.0, 1.0),
        (150.0, 0.0, 100.0, 1.0), // above clamps
        (-10.0, 0.0, 100.0, 0.0), // below clamps
        (15.0, 10.0, 20.0, 0.5),  // offset range
        (5.0, 3.0, 3.0, 0.0),     // degenerate
        (5e-6, 0.0, 1e-5, 0.5),
        (5e99, 0.0, 1e100, 0.5),
        (2.5e-7, 0.0, 1e-5, 0.025),
        (1e300, 0.0, 1.0, 1.0),
        (-1e300, 0.0, 1.0, 0.0),
        (1.0, 0.0, 1e-300, 1.0),
        (50.0, 100.0, 0.0, 0.5),
        (100.0, 100.0, 0.0, 0.0),
        (0.0, 100.0, 0.0, 1.0),
    ];
    for (v, min, max, want) in cases {
        let got = range(min, max).fraction_of(v);
        assert_eq!(got, want, "v2f({v},{min},{max})={got} want {want}");
    }
    for (v, min, max) in [
        (f64::NAN, 0.0, 100.0),
        (50.0, f64::NAN, 100.0),
        (50.0, 0.0, f64::NAN),
    ] {
        assert_eq!(
            range(min, max).fraction_of(v),
            0.0,
            "v2f({v},{min},{max}) must read as the low end",
        );
    }
}

#[test]
fn value_at_inverts_fraction_of() {
    for &v in &[10.0_f64, 12.5, 15.0, 17.5, 20.0] {
        let f = range(10.0, 20.0).fraction_of(v);
        let back = range(10.0, 20.0).value_at(f);
        assert_eq!(back, v, "roundtrip {v} -> {f} -> {back}");
    }
    assert_eq!(range(10.0, 20.0).value_at(0.25), 12.5);
    let f = range(100.0, 0.0).fraction_of(75.0);
    assert_eq!(f, 0.25, "reversed fraction {f}");
    assert_eq!(range(100.0, 0.0).value_at(f), 75.0);
    assert_eq!(range(0.0, 100.0).value_at(1.5), 100.0);
}

#[test]
fn pointer_mapping_is_scale_invariant() {
    let id = WidgetId::from_hash("scaled-slider");
    for scale in [0.5, 1.0, 2.0] {
        for (local_x, expected) in [(9.0, 0.0), (34.5, 0.25), (111.0, 1.0)] {
            let mut h = Harness::acting(UVec2::new(300, 100));
            let mut value = 0.5_f64;
            let build = |ui: &mut Ui<Edit<f64>>, value: &f64| {
                Panel::zstack()
                    .id(WidgetId::from_hash("scaled-slider-parent"))
                    .transform(TranslateScale::from_scale(scale))
                    .size((120.0, 18.0))
                    .show(ui, |ui| {
                        Slider::new(*value, 0.0..=1.0)
                            .id(id)
                            .size((120.0, 18.0))
                            .show(ui)
                            .on_event(ui, |edit| edit);
                    });
            };
            h.frame_over(&mut value, build);

            h.press(h.point_in(id, Vec2::new(local_x, 9.0)), PointerButton::Left);
            h.frame_over(&mut value, build);

            assert_eq!(
                value, expected,
                "logical x={local_x} at {scale}× produced {value}, expected {expected}"
            );
        }
    }
}

/// `None` is the only "off"; a step that cannot snap is refused.
#[test]
fn step_rejects_a_value_that_cannot_snap() {
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        panic_probe::assert_panics_with("a positive value must be finite and above zero", || {
            let _ = Slider::new(0.5, 0.0..=1.0).step(bad);
        });
    }
}

/// An infinite or NaN end is refused at build: a click would store `+inf` or `NaN`.
#[test]
fn new_rejects_an_infinite_range() {
    for (lo, hi) in [
        (0.0, f64::INFINITY),
        (f64::NEG_INFINITY, 1.0),
        (f64::NAN, 1.0),
    ] {
        panic_probe::assert_panics_with("a range must have finite ends", || {
            let _ = Slider::new(0.5, lo..=hi);
        });
    }
}

/// An integer lands on whole values: on `0..=10`, x = 34 is 2.5, rounding away from zero to 3.
#[test]
fn an_integer_lands_on_whole_values() {
    let slider = |value: i64| {
        Slider::new(value, 0.0..=10.0)
            .size((118.0, 18.0))
            .id(WidgetId::from_hash("slider-int"))
    };
    let mut h = Harness::acting(UVec2::new(118, 18));
    let mut value = 0;
    frame(&mut h, &mut value, slider);

    h.press(Vec2::new(89.0, 9.0), PointerButton::Left);
    assert_eq!(frame(&mut h, &mut value, slider), [Edit::Changed(8)]);

    h.drag_to(Vec2::new(34.0, 9.0));
    assert_eq!(frame(&mut h, &mut value, slider), [Edit::Changed(3)]);
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &mut value, slider), [Edit::Committed(3)]);
}

/// A focused slider walks by key: arrows a hundredth of the range, Shift ten of those, page keys a
/// tenth, Home/End to the ends. A step snaps, End to the last grid value inside the range; every
/// key is a whole edit; unfocused or disabled, keys move nothing.
#[test]
fn a_focused_slider_walks_by_key() {
    use palantir_core::{Key, Modifiers};

    /// Modifiers, key, range, step, and where 5.0 lands.
    type Case = (Modifiers, Key, (f64, f64), Option<f64>, f64);
    let id = WidgetId::from_hash("slider-keys");
    let cases: [Case; 12] = [
        (Modifiers::NONE, Key::End, (0.0, 10.0), Some(4.0), 8.0),
        (Modifiers::NONE, Key::ArrowRight, (0.0, 10.0), None, 5.1),
        (Modifiers::NONE, Key::ArrowUp, (0.0, 10.0), None, 5.1),
        (Modifiers::NONE, Key::ArrowLeft, (0.0, 10.0), None, 4.9),
        (Modifiers::SHIFT, Key::ArrowRight, (0.0, 10.0), None, 6.0),
        (Modifiers::NONE, Key::PageUp, (0.0, 10.0), None, 6.0),
        (Modifiers::NONE, Key::PageDown, (0.0, 10.0), None, 4.0),
        (Modifiers::NONE, Key::Home, (0.0, 10.0), None, 0.0),
        (Modifiers::NONE, Key::End, (0.0, 10.0), None, 10.0),
        (
            Modifiers::NONE,
            Key::ArrowRight,
            (0.0, 10.0),
            Some(0.5),
            5.5,
        ),
        (Modifiers::NONE, Key::ArrowRight, (10.0, 0.0), None, 4.9),
        (Modifiers::NONE, Key::End, (10.0, 0.0), None, 0.0),
    ];
    for (mods, key, (min, max), snap, want) in cases {
        let mut h = Harness::acting(UVec2::new(200, 40));
        let mut value = 5.0_f64;
        let slider = |value: f64| {
            let slider = Slider::new(value, min..=max).id(id);
            match snap {
                Some(snap) => slider.step(snap),
                None => slider,
            }
        };
        frame(&mut h, &mut value, slider);
        h.ui_mut().set_focus(id);
        h.hold_modifiers(mods);
        h.key(key);
        assert_eq!(
            frame(&mut h, &mut value, slider),
            step(want),
            "{mods:?} {key:?} over {min}..={max}"
        );
    }

    let mut h = Harness::acting(UVec2::new(200, 40));
    let mut value = 5.0_f64;
    for (focused, disabled) in [(false, false), (true, true)] {
        if focused {
            h.ui_mut().set_focus(id);
        }
        let slider = |value| Slider::new(value, 0.0..=10.0).id(id).disabled(disabled);
        frame(&mut h, &mut value, slider);
        h.key(Key::ArrowRight);
        let edits = frame(&mut h, &mut value, slider);
        assert_eq!(edits, [], "focused {focused}, disabled {disabled}");
    }
}

/// Each press of a frame steps, repeats too: at 50 of 0..=100, a step 1, an arrow and two repeats
/// end at 53, a Shift+arrow ahead of them at 50 + 10 + 3 = 63, a Page Up and its repeat at
/// 50 + 2 × 10 = 70, and an arrow each way at 50.
#[test]
fn every_press_of_a_frame_steps() {
    use palantir_core::{InputEvent, Key, KeyText, Modifiers};

    let id = WidgetId::from_hash("slider-repeats");
    let shift = Modifiers::SHIFT;
    let none = Modifiers::NONE;
    let right = Key::ArrowRight;
    for (presses, want) in [
        (
            &[
                (none, right, false),
                (none, right, true),
                (none, right, true),
            ][..],
            53.0,
        ),
        (
            &[
                (shift, right, false),
                (none, right, false),
                (none, right, true),
                (none, right, true),
            ],
            63.0,
        ),
        (
            &[(none, Key::PageUp, false), (none, Key::PageUp, true)],
            70.0,
        ),
        (&[(none, right, false), (none, Key::ArrowLeft, false)], 50.0),
    ] {
        let mut h = Harness::acting(UVec2::new(200, 40));
        let mut value = 50.0_f64;
        let slider = |value: f64| Slider::new(value, 0.0..=100.0).id(id);
        frame(&mut h, &mut value, slider);
        h.ui_mut().set_focus(id);
        for &(mods, key, repeat) in presses {
            h.on_input(InputEvent::ModifiersChanged(mods));
            h.on_input(InputEvent::KeyDown {
                key,
                repeat,
                physical: key,
                text: KeyText::EMPTY,
            });
        }
        frame(&mut h, &mut value, slider);
        assert_eq!(value, want, "{presses:?}");
    }
}

/// An arrow steps at least one unit of the bound number's last digit: an integer over 0..=10
/// moves 5 → 6, where a hundredth of the range (0.1) rounded back to 5 and the key did nothing;
/// a float at `decimals(0)` does the same. Without a snap step the step adds to the stored
/// integer exactly: past 2^53, `2^53 + 1` and a step of `1e18 / 100 = 1e16` land on
/// `2^53 + 1 + 1e16`, where a round trip through `f64` dropped the 1.
#[test]
fn an_arrow_steps_at_least_one_unit_of_the_bound_number() {
    use palantir_core::Key;

    /// Where `key` takes `value`.
    fn walked<'s, T: Numeric + Copy + 'static>(
        mut value: T,
        key: Key,
        slider: impl Fn(T) -> Slider<'s, T>,
    ) -> T {
        let id = WidgetId::from_hash("slider-unit");
        let slider = |value: T| slider(value).id(id);
        let mut h = Harness::acting(UVec2::new(200, 40));
        frame(&mut h, &mut value, slider);
        h.ui_mut().set_focus(id);
        h.key(key);
        frame(&mut h, &mut value, slider);
        value
    }
    let right = Key::ArrowRight;

    assert_eq!(walked(5_i64, right, |v| Slider::new(v, 0.0..=10.0)), 6);
    let whole = walked(5.0, right, |v| Slider::new(v, 0.0..=10.0).decimals(0));
    assert_eq!(whole, 6.0);
    let large = (1_i64 << 53) + 1;
    assert_eq!(
        walked(large, right, |v| Slider::new(v, 0.0..=1e18)),
        large + 10_000_000_000_000_000
    );

    // Decimals past what an `f64` holds are coerced to 15, so the unit over a span of `1e-14`
    // is `1e-15`, not the hundredth `1e-16`.
    let fine = walked(0.0, right, |v| {
        Slider::new(v, 0.0..=1e-14).decimals(usize::MAX)
    });
    assert_eq!(fine, 1e-15);

    // A half step on an integer steps a whole one each way: 5 + 0.5 rounds to 6, but 6 - 0.5
    // rounds back to 6, so the unit is at least 1.
    for (from, key, want) in [(5_i64, right, 6), (6, Key::ArrowLeft, 5)] {
        let halves = walked(from, key, |v| Slider::new(v, 0.0..=10.0).step(0.5));
        assert_eq!(halves, want, "{key:?} on a half step");
    }

    // A step finer than the two decimals is still the step.
    for (step, want) in [(0.001, 0.501), (0.005, 0.505)] {
        let fine = walked(0.5, right, |v| Slider::new(v, 0.0..=1.0).step(step));
        assert_eq!(fine, want, "by {step}");
    }
}

/// A slider wears the theme's enabled colors on its fill, track and knob, and its disabled ones
/// while disabled.
#[test]
fn a_disabled_slider_wears_the_disabled_colors() {
    use palantir_core::Layer;
    use palantir_core::parts::LoweredBrush;

    let id = WidgetId::from_hash("slider-colors");
    for disabled in [false, true] {
        let mut h = Harness::mono(UVec2::new(200, 40));
        h.frame(|ui| {
            Slider::new(0.5, 0.0..=1.0)
                .id(id)
                .disabled(disabled)
                .show(ui);
        });
        let theme = h.ui_mut().theme_part::<WidgetsTheme>().slider.clone();
        assert_ne!(theme.enabled, theme.disabled, "premise: the states differ");
        let want = if disabled {
            theme.disabled
        } else {
            theme.enabled
        };
        for (part, color) in [
            ("fill", want.fill),
            ("rest", want.track),
            ("knob", want.knob),
        ] {
            let node = h.node_of(id.with(part)).expect("part recorded").node;
            let fill = h
                .ui()
                .tree(Layer::Main)
                .chrome(node)
                .expect("the part paints chrome")
                .fill;
            let color = RgbaF16::of(color);
            assert!(
                matches!(fill, LoweredBrush::Solid(got) if got == color),
                "disabled {disabled}, {part}: {fill:?}, want {color:?}",
            );
        }
    }
}

/// With no step an arrow is a hundredth of the range in whole units of the last decimal, and a page
/// a tenth, so one back ends where the first began: over 0..=1.5 at two decimals 0.015 is 0.02, and
/// 0.5 goes to 0.52 and back, where a step of 0.015 came back to 0.505, stored as 0.51; over
/// 0..=0.55 a page of 0.055 is 0.06, and 0.3 goes to 0.36 and back.
#[test]
fn an_arrow_back_ends_where_the_first_began() {
    use palantir_core::Key;

    let id = WidgetId::from_hash("slider-back");
    for (max, from, keys) in [
        (1.5, 0.5, [(Key::ArrowRight, 0.52), (Key::ArrowLeft, 0.5)]),
        (0.55, 0.3, [(Key::PageUp, 0.36), (Key::PageDown, 0.3)]),
    ] {
        let mut h = Harness::acting(UVec2::new(200, 40));
        let mut value = from;
        let slider = |value: f64| Slider::new(value, 0.0..=max).id(id);
        frame(&mut h, &mut value, slider);
        h.ui_mut().set_focus(id);
        for (key, want) in keys {
            h.key(key);
            assert_eq!(
                frame(&mut h, &mut value, slider),
                step(want),
                "0..={max}, {key:?}"
            );
        }
    }
}

/// A NaN is a value like another: a click at the left end stores 0 over it and commits once, where
/// the comparison read the NaN as the 0 it draws at and reported no commit.
#[test]
fn a_click_over_nan_commits() {
    let mut h = Harness::acting(UVec2::new(118, 18));
    let mut value = f64::NAN;
    let slider = |value: f64| {
        Slider::new(value, 0.0..=1.0)
            .size((118.0, 18.0))
            .id(WidgetId::from_hash("slider-nan"))
    };
    frame(&mut h, &mut value, slider);
    h.press(Vec2::new(2.0, 9.0), PointerButton::Left);
    assert_eq!(frame(&mut h, &mut value, slider), [Edit::Changed(0.0)]);
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &mut value, slider), [Edit::Committed(0.0)]);
}

/// A page moves at least one step: a tenth of `0..=1` is under half a step of 0.25 and rounded back
/// to 0.5, and a tenth of `0..=4` is under half a unit of an integer.
#[test]
fn a_page_moves_at_least_one_step() {
    use palantir_core::Key;

    let id = WidgetId::from_hash("slider-page");
    for (key, stepped, whole) in [(Key::PageUp, 0.75, 3), (Key::PageDown, 0.25, 1)] {
        let mut h = Harness::acting(UVec2::new(200, 40));
        let slider = |value: f64| Slider::new(value, 0.0..=1.0).id(id).step(0.25);
        let mut value = 0.5;
        frame(&mut h, &mut value, slider);
        h.ui_mut().set_focus(id);
        h.key(key);
        assert_eq!(frame(&mut h, &mut value, slider), step(stepped), "{key:?}");

        let mut h = Harness::acting(UVec2::new(200, 40));
        let slider = |count: i64| Slider::new(count, 0.0..=4.0).id(id);
        let mut count = 2;
        frame(&mut h, &mut count, slider);
        h.ui_mut().set_focus(id);
        h.key(key);
        assert_eq!(frame(&mut h, &mut count, slider), step(whole), "{key:?}");
    }
}

/// Text recorded ahead of a slider shows its new value in the frame of the move, and two arrows one
/// frame holds move it two steps, the second from where the first left it: 50 to 51 to 52.
#[test]
fn a_move_shows_in_its_own_frame_everywhere() {
    use crate::widgets::text::Text;
    use palantir_core::Key;

    let id = WidgetId::from_hash("slider-own-frame");
    let text = |value: f64| WidgetId::from_hash(("text", value.to_bits()));
    let mut h = Harness::acting::<Edit<f64>>(UVec2::new(200, 80));
    let mut value = 50.0;
    let mut frame = |h: &mut Harness<Edit<f64>>| {
        let edits = h.frame_over(&mut value, |ui, &value| {
            Panel::vstack().auto_id().show(ui, |ui| {
                Text::new(value.to_string()).id(text(value)).show(ui);
                Slider::new(value, 0.0..=100.0)
                    .id(id)
                    .show(ui)
                    .on_event(ui, |edit| edit);
            });
        });
        let shown = [50.0, 51.0, 52.0].map(|value| h.rect(text(value)).is_some());
        (edits, shown)
    };
    assert_eq!(frame(&mut h), (vec![], [true, false, false]));
    h.ui_mut().set_focus(id);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowRight);
    let steps = [step(51.0), step(52.0)].concat();
    assert_eq!(frame(&mut h), (steps, [false, false, true]));
}

/// A slider collapsed while it is held keeps its value: the press ends cut off, with the one commit
/// of what it wrote. On 218 px the 18 px knob leaves 200, so x 159 is `(159 - 9) / 200`, 75.
#[test]
fn a_slider_collapsed_under_a_press_keeps_its_value() {
    let id = WidgetId::from_hash("collapsed-slider");
    for drag in [false, true] {
        let mut h = Harness::acting(UVec2::new(300, 40));
        let mut value = 20.0_f64;
        let mut commits = 0;
        let mut frame = |h: &mut Harness<Edit<f64>>, visibility| {
            let edits = frame(h, &mut value, |value| {
                Slider::new(value, 0.0..=100.0)
                    .id(id)
                    .size((218.0, 18.0))
                    .visibility(visibility)
            });
            commits += edits
                .iter()
                .filter(|edit| matches!(edit, Edit::Committed(_)))
                .count();
            (value, commits)
        };
        frame(&mut h, Visibility::Visible);
        h.press(
            Vec2::new(if drag { 100.0 } else { 159.0 }, 9.0),
            PointerButton::Left,
        );
        frame(&mut h, Visibility::Visible);
        if drag {
            h.drag_to(Vec2::new(159.0, 9.0));
            frame(&mut h, Visibility::Visible);
        }
        for (step, visibility) in [
            ("collapsed", Visibility::Collapsed),
            ("cut", Visibility::Collapsed),
            ("back", Visibility::Visible),
        ] {
            let commits = usize::from(step != "collapsed");
            assert_eq!(
                frame(&mut h, visibility),
                (75.0, commits),
                "{step}, drag {drag}"
            );
        }
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h, Visibility::Visible), (75.0, 1), "drag {drag}");
    }
}

/// A slider that fills its window, held at its middle, reads the middle at every scale.
#[test]
fn a_held_slider_keeps_its_value_over_a_scale_change() {
    let mut h = Harness::acting(UVec2::new(400, 100));
    let mut value = 0.0_f64;
    let mut frame = |h: &mut Harness<Edit<f64>>| {
        frame(h, &mut value, |value| {
            Slider::new(value, 0.0..=1.0).auto_id()
        });
        value
    };
    frame(&mut h);
    h.press(Vec2::new(200.0, 9.0), PointerButton::Left);
    assert_eq!(frame(&mut h), 0.5);
    for scale in [2.0, 0.5, 1.0] {
        h.set_system_scale(SystemScale::new(scale).unwrap());
        for _ in 0..2 {
            assert_eq!(frame(&mut h), 0.5, "at {scale}");
        }
    }
}

/// A press maps over the box the parts have, whatever padding is asked for: 160 wide, the knob's middle
/// travels from 9 to 151, so 80 is the middle of the range.
#[test]
fn a_press_on_a_padded_slider_lands_under_the_pointer() {
    let id = WidgetId::from_hash("slider-padded-press");
    let slider = |value| {
        Slider::new(value, -1.0..=1.0)
            .fill_from(0.0)
            .id(id)
            .padding((20.0, 0.0))
            .size((160.0, 18.0))
    };
    for (x, want) in [(9.0, -1.0), (44.5, -0.5), (80.0, 0.0), (151.0, 1.0)] {
        let mut h = Harness::acting(UVec2::new(200, 18));
        let mut value = 0.3;
        frame(&mut h, &mut value, slider);
        h.press(Vec2::new(x, 9.0), PointerButton::Left);
        frame(&mut h, &mut value, slider);
        assert_eq!(value, want, "at {x}");
        let knob = h.layout_rect(id.with("knob")).unwrap();
        assert!((knob.center().x - x).abs() < 1e-3, "{knob:?} at {x}");
    }
}
