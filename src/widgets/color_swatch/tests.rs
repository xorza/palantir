use crate::animation::animation_spec::AnimationSpec;
use crate::host::harness::Harness;
use crate::internals::paint_capture::PaintCall;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::paint::border::Border;
use crate::scene::layer::Layer;
use crate::shape::geometry::box_geometry::{BoxOutline, PlacedBox};
use crate::shape::geometry::closed_geometry::{ClosedGeometry, PlacedClosed};
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::record::ShapeRecord;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::look::press_effect::PressEffect;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::panel::Panel;
use glam::{UVec2, Vec2};
use std::time::Duration;

/// The paint of each shape the chip `id` recorded, in paint order: its corners, and its fill and
/// border, `None` for the checker's image.
fn painted(h: &Harness, id: WidgetId) -> Vec<(Corners, Option<(RgbaF16, LoweredBorder)>)> {
    let node = h.node_of(id).expect("the chip recorded").node;
    h.ui()
        .tree(Layer::Main)
        .shapes_of(node)
        .map(|record| {
            let ShapeRecord::Closed {
                geometry: ClosedGeometry::Box(geometry),
                paint,
            } = record
            else {
                panic!("a chip draws boxes alone: {record:?}");
            };
            assert_eq!(geometry.local_rect, None, "it follows the chip's own rect");
            let BoxOutline::Rect(corners) = geometry.outline else {
                panic!("a chip draws rects alone: {record:?}");
            };
            let fill = match paint {
                ClosedPaint::Fill(LoweredPaint {
                    fill: LoweredBrush::Solid(color),
                    border,
                    ..
                }) => Some((*color, *border)),
                _ => None,
            };
            (corners, fill)
        })
        .collect()
}

/// A chip is a `swatch_size` square from the theme or the bundle `style` names. Opaque, it records
/// one shape, the color; translucent, the checker's ground and squares go behind it, two shapes at
/// any size. Every shape takes the look's corners.
#[test]
fn a_chip_is_a_themed_square_with_a_checker_behind_translucency() {
    let id = WidgetId::from_hash("chip");
    let stock = Theme::stock(ColorScheme::Dark).color_picker;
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
        let mut h = Harness::mono(UVec2::new(100, 100));
        h.frame(|ui| {
            Panel::canvas().auto_id().show(ui, |ui| {
                ColorSwatch::new(color).id(id).style(style).show(ui);
            });
        });
        let size = h.layout_rect(id).unwrap().size;
        assert_eq!((size.w, size.h), (side, side), "{color:?}");
        let painted = painted(&h, id);
        assert_eq!(painted.len(), shapes, "{side} {color:?}");
        for (idx, (got, _)) in painted.iter().enumerate() {
            assert_eq!(*got, corners, "{side} {color:?}: shape {idx}");
        }
        let (_, last) = painted.last().unwrap();
        let (fill, _) = last.expect("the color is a fill");
        assert_eq!(fill, color.to_f16(), "{side}");
    }
}

/// The ring of a focused chip rounds with the chip, though the chip's body paints its look.
#[test]
fn a_focused_chip_rounds_its_ring() {
    let id = WidgetId::from_hash("chip-ring");
    let mut style = Theme::stock(ColorScheme::Dark).color_picker;
    style.chip.unselected.normal.chrome.corners = Corners::all(6.0);
    let mut h = Harness::mono(UVec2::new(100, 100));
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
    let node = h.node_of(id).expect("recorded").node;
    let row = *h.ui().tree(Layer::Main).chrome(node).expect("a ring's row");
    assert!(row.ring);
    assert_eq!(row.corners, Corners::all(6.0));
}

/// A chip senses a click and writes nothing — the caller reads it.
#[test]
fn a_chip_reports_its_click() {
    let id = WidgetId::from_hash("chip-click");
    let mut h = Harness::mono(UVec2::new(100, 100));
    let record = |h: &mut Harness| {
        h.frame_value(|ui| {
            ColorSwatch::new(RgbaF32::WHITE)
                .id(id)
                .show(ui)
                .left
                .clicked()
        })
    };
    assert!(!record(&mut h));
    h.click(id);
    assert!(record(&mut h), "the click lands");
    assert!(!record(&mut h), "and is one-shot");
}

/// Without the click sense no key clicks a chip that holds focus, and Space and Enter reach the
/// scope around it; with the sense they click it and reach nothing else.
#[test]
fn a_chip_with_no_click_sense_leaves_its_keys_to_the_scope_around() {
    let id = WidgetId::from_hash("chip-keys");
    for (sense, clicks) in [(Sense::NONE, false), (Sense::CLICK, true)] {
        for key in [Key::Char(' '), Key::Enter] {
            let mut h = Harness::mono(UVec2::new(100, 100));
            let mut record = |ui: &mut Ui| {
                Panel::vstack()
                    .id(WidgetId::from_hash("around"))
                    .input_scope(KeyFilter::ALL)
                    .show(ui, |ui| {
                        let around = ui.key_pressed(key);
                        let chip = ColorSwatch::new(RgbaF32::WHITE)
                            .id(id)
                            .sense(sense)
                            .focusable(true)
                            .show(ui);
                        (chip.clicked(), around)
                    })
                    .inner
            };
            h.frame_value(&mut record);
            h.ui_mut().set_focus(id);
            h.frame_value(&mut record);
            h.key(key);
            let got = h.frame_value(&mut record);
            assert_eq!(got, (clicks, !clicks), "{sense:?}, {key:?}");
        }
    }
}

/// A pressed chip draws the theme's press effect over its color and inside its corners, once; a
/// theme with none draws none.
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
    for (press, kinds) in [(Some(ripple), &["Fill", "Effect"][..]), (None, &["Fill"])] {
        let mut style = Theme::stock(ColorScheme::Dark).color_picker;
        style.chip.defaults.press = press;
        style.chip.defaults.transition = AnimationSpec::SNAP;
        for look in style.chip.unselected.each_mut() {
            look.chrome.corners = Corners::all(6.0);
        }
        let mut h = Harness::mono(UVec2::new(100, 100));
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
        assert_eq!(h.encode_paint().kinds(), ["Fill"], "at rest");
        h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
        h.frame(record);
        let paint = h.encode_paint();
        assert_eq!(paint.kinds(), kinds);
        if press.is_some() {
            let Some(PaintCall::Effect(effect, _)) = paint.calls.last() else {
                panic!("the effect is drawn last");
            };
            assert_eq!(
                effect.geometry,
                PlacedClosed::Box(PlacedBox {
                    rect: Rect::new(0.0, 0.0, 80.0, 30.0),
                    corners: Corners::all(6.0),
                })
            );
        }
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
        let mut h = Harness::mono(UVec2::new(100, 100));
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
            h.ui().focused() == Some(id),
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
    let mut style = Theme::stock(ColorScheme::Dark).color_picker;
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
    let mut h = Harness::mono(UVec2::new(100, 100));
    let frame = |h: &mut Harness, disabled: bool| {
        h.frame(|ui| {
            ColorSwatch::new(RgbaF32::WHITE)
                .id(id)
                .style(&style)
                .disabled(disabled)
                .show(ui);
        });
        let painted = painted(h, id);
        let [(_, Some(paint))] = painted[..] else {
            panic!("one fill: {painted:?}");
        };
        paint
    };
    let want = |ring: Border, fill: RgbaF32| (fill.to_f16(), LoweredBorder::lower(ring));
    let white = RgbaF32::WHITE;
    assert_eq!(frame(&mut h, false), want(rings[0], white), "at rest");
    h.hover(id);
    assert_eq!(frame(&mut h, false), want(rings[1], white), "hovered");
    h.press(id, PointerButton::Left);
    assert_eq!(frame(&mut h, false), want(rings[2], white), "pressed");
    h.release(PointerButton::Left);
    frame(&mut h, false);
    let veiled = style.disabled_veil.over(white);
    assert_ne!(veiled, white, "premise: the veil shows");
    assert_eq!(frame(&mut h, true), want(rings[3], veiled), "disabled");
}
