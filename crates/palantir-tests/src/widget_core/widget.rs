//! What a widget of an app's own records: a material under its chrome, children it places itself.

use std::time::Duration;

use glam::{UVec2, Vec2};

use palantir_core::internals::Ui;
use palantir_core::parts::{PlacedBox, PlacedClosed};
use palantir_core::suite_internals::panic_probe;
use palantir_core::widget::{Layout, PlaceCtx, Selection, Widget};
use palantir_core::{
    AnimationSpec, Axis, ColorScheme, Configure, EffectName, Layer, Material, PointerButton,
    PressEffect, Recording as _, Rect, RgbaF32, Sense, Theme, WidgetId,
};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;

/// A press draws over the panel and its material, in the widget's box; with no chrome the material
/// shows alone, a shape of its own all the same.
#[test]
fn a_press_draws_over_a_material() {
    let id = WidgetId::from_hash("pane");
    let mut slot = Theme::stock(ColorScheme::Dark).button;
    slot.defaults.transition = AnimationSpec::SNAP;
    slot.defaults.press = Some(PressEffect {
        effect: EffectName::RIPPLE,
        color: RgbaF32::WHITE,
        highlight: RgbaF32::WHITE,
        enter: Duration::from_millis(225),
        exit: Duration::from_millis(150),
    });
    let material = Material::frosted(4.0);
    for with_chrome in [true, false] {
        let mut h = Harness::mono(UVec2::new(100, 100));
        let record = |ui: &mut Ui| {
            let mut widget = Widget::leaf()
                .id(id)
                .size((80.0, 30.0))
                .margin(0.0)
                .sense(Sense::CLICK);
            let response = widget.response(ui);
            let plan = slot.plan(&response, Selection::Unselected, ui.theme().text);
            let look = widget.wear(ui, plan);
            let chrome = with_chrome.then_some(&look.chrome);
            widget.record_material(ui, chrome, Some(&material), |_| {});
        };
        h.prime(2, record);
        let rest = h.encode_paint().calls.len();
        assert_eq!(h.rect(id), h.rect(id.with("frame")), "one box");
        h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
        h.frame(record);
        let paint = h.encode_paint();
        assert_eq!(paint.calls.len(), rest + 1, "the press alone is new");
        let Some(PaintCall::Effect(effect, _)) = paint.calls.last() else {
            panic!("the press is drawn last");
        };
        let PlacedClosed::Box(PlacedBox { rect, .. }) = effect.geometry else {
            panic!("the press covers a box");
        };
        assert_eq!(rect, Rect::new(0.0, 0.0, 80.0, 30.0));
    }
}

/// The one child over the leading share of the widget, and nowhere at a share of 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::NoUninit)]
struct Lead(f32);

impl Layout for Lead {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        if self.0 > 0.0 {
            let size = children.size;
            children.place(0, Rect::new(0.0, 0.0, size.w * self.0, size.h));
        }
    }
}

/// A child put over the leading half of 80 px takes a press at 30 and none at 50; put nowhere it
/// takes neither, at its corner too, and keeps the state it had.
#[test]
fn a_child_placed_nowhere_keeps_its_state_and_takes_no_press() {
    let (track, fill) = (WidgetId::from_hash("track"), WidgetId::from_hash("fill"));
    let mut h = Harness::mono(UVec2::new(100, 100));
    let record = |share: f32| {
        move |ui: &mut Ui| {
            let mut placed = Widget::placed().id(track).size((80.0, 30.0));
            placed.place_by(ui, None, Lead(share));
            placed.record(ui, None, |ui| {
                let child = Widget::leaf().id(fill).sense(Sense::CLICK);
                child.record(ui, None, |_| {});
                ui.with_state::<u32, _>(fill, |_, frames| *frames += 1);
            });
        }
    };
    h.prime(2, record(0.5));
    assert_eq!(h.rect(fill), Some(Rect::new(0.0, 0.0, 40.0, 30.0)));
    let frames = |h: &Harness| *h.ui().state::<u32>(fill).expect("the child records");
    let shown = frames(&h);
    for (share, x, pressed) in [(0.5, 30.0, true), (0.5, 50.0, false), (0.0, 0.0, false)] {
        h.prime(2, record(share));
        h.press(Vec2::new(x, 10.0), PointerButton::Left);
        h.frame(record(share));
        assert_eq!(
            h.ui().response_for(fill).is_pressed(),
            pressed,
            "{share} at {x}"
        );
        h.release(PointerButton::Left);
    }
    assert_eq!(h.rect(fill), Some(Rect::ZERO));
    assert!(frames(&h) > shown, "its state goes on from {shown}");
}

/// The viewport lies in the layer below, whose layout the widget does not read.
#[test]
fn a_placed_widget_and_its_viewport_share_a_layer() {
    let view = WidgetId::from_hash("view");
    panic_probe::assert_panics_with("record on one layer", || {
        Harness::mono(UVec2::new(100, 100)).frame(|ui: &mut Ui| {
            Widget::scroll(Axis::Y).id(view).record(ui, None, |_| {});
            ui.layer(Layer::Popup).show(|ui| {
                Widget::placed().place_by(ui, Some(view), Lead(1.0));
            });
        });
    });
}
