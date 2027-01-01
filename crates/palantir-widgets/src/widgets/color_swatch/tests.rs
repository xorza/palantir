use crate::tests_kit::face::Face;
use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::theme::Theme;
use crate::widgets::canvas::Canvas;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::panel::Panel;
use palantir_core::{
    AnimationSpec, Border, ColorScheme, Configure, Corners, EffectName, Key, KeyFilter,
    PointerButton, PressEffect, Rect, RgbaF32, Sense, WidgetId,
};
use palantir_host::Harness;
use palantir_render::{Drawn, DrawnPaint};

/// What the chip `id` drew, in paint order.
fn painted(h: &Harness, id: WidgetId) -> Vec<Drawn> {
    h.drawn_by(ColorSwatch::face_id(id))
}

/// A chip is a `swatch_size` square from the theme or the bundle `style` names. Opaque, it records
/// one shape, the color; translucent, the checker's ground and squares go behind it, two shapes at
/// any size. Every box takes the look's corners.
#[test]
fn a_chip_is_a_themed_square_with_a_checker_behind_translucency() {
    let id = WidgetId::from_hash("chip");
    let stock = Theme::stock(ColorScheme::Dark).widgets.color_picker;
    assert_eq!(stock.swatch_size, 18.0, "premise: the styles move the side");
    let styled = |swatch_size| {
        let mut style = stock.clone();
        style.swatch_size = swatch_size;
        style.chip.unselected.normal.chrome.corners = Corners::all(6.0);
        style
    };
    let (small, huge) = (styled(24.0), styled(8192.0));
    let opaque = RgbaF32::srgb(0.2, 0.4, 0.6);
    let clear = opaque.with_alpha(0.5);
    for (style, color, side, corners, shapes) in [
        (None, opaque, 18.0, Corners::ZERO, 1),
        (Some(&small), opaque, 24.0, Corners::all(6.0), 1),
        (Some(&small), clear, 24.0, Corners::all(6.0), 3),
        (Some(&huge), clear, 8192.0, Corners::all(6.0), 3),
    ] {
        let mut h = harness_kit::mono(UVec2::new(100, 100));
        h.frame(|ui| {
            Canvas::new().auto_id().show(ui, |canvas| {
                ColorSwatch::new(color)
                    .id(id)
                    .style(style)
                    .show(canvas.ui());
            });
        });
        let size = h.layout_rect(id).unwrap().size;
        assert_eq!((size.w, size.h), (side, side), "{color:?}");
        let painted = painted(&h, id);
        assert_eq!(painted.len(), shapes, "{side} {color:?}");
        for (idx, drawn) in painted.iter().enumerate() {
            assert_eq!(drawn.rect, h.layout_rect(id).unwrap(), "shape {idx}");
        }
        // The checker's squares are an image over its ground.
        let squares = painted.iter().position(|drawn| Face::read(drawn).is_none());
        assert_eq!(squares, (shapes == 3).then_some(1), "{side} {color:?}");
        let faces: Vec<Face> = painted.iter().filter_map(Face::read).collect();
        for face in &faces {
            assert_eq!(face.corners, corners, "{side} {color:?}");
        }
        assert_eq!(faces.last().unwrap().fill, color.to_srgba8(), "{side}");
    }
}

/// The ring of a focused chip rounds with the chip, though the chip's body paints its look.
#[test]
fn a_focused_chip_rounds_its_ring() {
    let id = WidgetId::from_hash("chip-ring");
    let mut style = Theme::stock(ColorScheme::Dark).widgets.color_picker;
    style.chip.unselected.normal.chrome.corners = Corners::all(6.0);
    let mut h = harness_kit::mono(UVec2::new(100, 100));
    let frame = |h: &mut Harness| {
        h.frame(|ui| {
            ColorSwatch::new(RgbaF32::WHITE)
                .id(id)
                .style(&style)
                .show(ui);
        });
    };
    frame(&mut h);
    h.key(Key::Tab);
    frame(&mut h);
    assert_eq!(h.ring(id), Some(Corners::all(6.0)));
}

/// A chip senses a click and writes nothing: the caller takes it.
#[test]
fn a_chip_reports_its_click() {
    let id = WidgetId::from_hash("chip-click");
    let mut h = harness_kit::acting(UVec2::new(100, 100));
    let record = |ui: &mut Ui<()>| {
        ColorSwatch::new(RgbaF32::WHITE)
            .id(id)
            .show(ui)
            .on_click(ui, |_| ());
    };
    h.frame(record);
    h.click(id);
    assert_eq!(h.frame_actions(record), [()], "the click lands");
    assert_eq!(h.frame_actions(record), [], "and is one-shot");
}

/// Without the click sense no key clicks a chip that holds focus, and Space and Enter reach the
/// scope around it; with the sense they click it and reach nothing else.
#[test]
fn a_chip_with_no_click_sense_leaves_its_keys_to_the_scope_around() {
    let id = WidgetId::from_hash("chip-keys");
    for (sense, takes) in [(Sense::NONE, "around"), (Sense::CLICK, "chip")] {
        for key in [Key::Char(' '), Key::Enter] {
            let mut h = harness_kit::acting(UVec2::new(100, 100));
            let record = |ui: &mut Ui<&'static str>| {
                Panel::vstack()
                    .id(WidgetId::from_hash("around"))
                    .input_scope(KeyFilter::ALL)
                    .show(ui, |ui| {
                        ui.on_key(key, |_| "around");
                        let chip = ColorSwatch::new(RgbaF32::WHITE).id(id).sense(sense);
                        let chip = chip.focusable(true).show(ui);
                        chip.on_click(ui, |_| "chip");
                    });
            };
            h.frame(record);
            h.focus(id);
            h.frame(record);
            h.key(key);
            assert_eq!(h.frame_actions(record), [takes], "{sense:?}, {key:?}");
        }
    }
}

/// A pressed chip draws the theme's press effect over its color, once; a theme with none draws none.
#[test]
fn a_press_effect_lies_over_the_color() {
    let id = WidgetId::from_hash("chip-press");
    let ripple = PressEffect {
        effect: EffectName::RIPPLE,
        color: RgbaF32::WHITE,
        highlight: RgbaF32::WHITE,
        enter: Duration::from_millis(225),
        exit: Duration::from_millis(150),
    };
    for press in [Some(ripple), None] {
        let mut style = Theme::stock(ColorScheme::Dark).widgets.color_picker;
        style.chip.defaults.press = press;
        style.chip.defaults.transition = AnimationSpec::SNAP;
        for look in style.chip.unselected.each_mut() {
            look.chrome.corners = Corners::all(6.0);
        }
        let mut h = harness_kit::mono(UVec2::new(100, 100));
        let record = |ui: &mut Ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                ColorSwatch::new(RgbaF32::srgb(0.2, 0.4, 0.6))
                    .id(id)
                    .style(&style)
                    .size((80.0, 30.0))
                    .show(ui);
            });
        };
        h.prime(2, record);
        let kinds = |h: &Harness| {
            let drawn = h.drawn(ColorSwatch::face_id(id)).into_iter();
            let kinds = drawn.map(|drawn| match drawn.paint {
                DrawnPaint::Effect { .. } => ("effect", drawn.rect),
                DrawnPaint::Box { .. } => ("box", drawn.rect),
                other => panic!("a chip draws no {other:?}"),
            });
            kinds.collect::<Vec<_>>()
        };
        let all = Rect::new(0.0, 0.0, 80.0, 30.0);
        assert_eq!(kinds(&h), [("box", all)], "at rest");
        h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
        h.frame(record);
        let want = [("box", all), ("effect", all)];
        let count = if press.is_some() { 2 } else { 1 };
        assert_eq!(kinds(&h), want[..count], "pressed");
    }
}

/// Tab reaches a chip exactly when the caller leaves it focusable: removing the click sense
/// alone keeps the Tab stop a caller set, and `focusable(false)` takes it away.
#[test]
fn a_chip_is_a_tab_stop_while_the_caller_keeps_it_one() {
    let id = WidgetId::from_hash("chip-tab");
    for (sense, focusable, stop) in [
        (Sense::CLICK, None, true),
        (Sense::NONE, Some(true), true),
        (Sense::NONE, Some(false), false),
        (Sense::CLICK, Some(false), false),
    ] {
        let mut h = harness_kit::mono(UVec2::new(100, 100));
        let record = |h: &mut Harness| {
            h.frame(|ui| {
                let chip = ColorSwatch::new(RgbaF32::WHITE).id(id).sense(sense);
                match focusable {
                    Some(focusable) => chip.focusable(focusable),
                    None => chip,
                }
                .show(ui);
            });
        };
        record(&mut h);
        h.key(Key::Tab);
        record(&mut h);
        assert_eq!(
            h.window().focused() == Some(id),
            stop,
            "{sense:?} {focusable:?}"
        );
    }
}

/// A chip frames its color in the chip look of its state, as a button does: its ring at rest,
/// under the pointer and pressed; disabled, the disabled ring around the veil over the color, one
/// shape in every state.
#[test]
fn a_chip_wears_its_state_and_a_disabled_one_the_veil() {
    let id = WidgetId::from_hash("chip-states");
    let mut style = Theme::stock(ColorScheme::Dark).widgets.color_picker;
    style.chip.defaults.transition = AnimationSpec::SNAP;
    let looks = style.chip.unselected.clone();
    let rings = [
        &looks.normal,
        &looks.hovered,
        &looks.active,
        &looks.disabled,
    ]
    .map(|look| look.chrome.paint.border);
    for (i, a) in rings.iter().enumerate() {
        for b in &rings[i + 1..] {
            assert_ne!(a, b, "premise: each state rings apart");
        }
    }
    let color = RgbaF32::hex(0x336699);
    let mut h = harness_kit::mono(UVec2::new(100, 100));
    let frame = |h: &mut Harness, disabled: bool| {
        h.frame(|ui| {
            ColorSwatch::new(color)
                .id(id)
                .style(&style)
                .disabled(disabled)
                .show(ui);
        });
        let painted = painted(h, id);
        let [only] = &*painted else {
            panic!("one box: {painted:?}");
        };
        Face::read(only).expect("one color")
    };
    let corners = looks.normal.chrome.corners;
    let want = |ring: Border, fill: RgbaF32| Face::new(corners, fill, ring);
    assert_eq!(frame(&mut h, false), want(rings[0], color), "at rest");
    h.hover(id);
    assert_eq!(frame(&mut h, false), want(rings[1], color), "hovered");
    h.press(id, PointerButton::Left);
    assert_eq!(frame(&mut h, false), want(rings[2], color), "pressed");
    h.release(PointerButton::Left);
    frame(&mut h, false);
    let veiled = style.disabled_veil.over(color);
    assert_ne!(veiled, color, "premise: the veil shows");
    assert_eq!(frame(&mut h, true), want(rings[3], veiled), "disabled");
}
