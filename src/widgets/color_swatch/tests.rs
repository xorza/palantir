use crate::animation::animation_spec::AnimationSpec;
use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::paint::border::Border;
use crate::scene::layer::Layer;
use crate::shape::geometry::box_geometry::BoxOutline;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::record::ShapeRecord;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::widget_core::configure::Configure;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::panel::Panel;
use glam::UVec2;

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
        assert_eq!(h.ui().focus() == Some(id), stop, "{sense:?} {focusable:?}");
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
