//! What a widget of an app's own records: a material under its chrome, children it places itself.

use std::time::Duration;

use glam::{BVec2, UVec2, Vec2};

use palantir_core::internals::Ui;
use palantir_core::parts::{PlacedBox, PlacedClosed};
use palantir_core::suite_internals::panic_probe;
use palantir_core::widget::{Layout, Leaf, MeasureCtx, Measured, PlaceCtx, Selection, Widget};
use palantir_core::{
    AnimationSpec, Border, Chrome, ColorScheme, Configure, EffectName, Layer, Layers, Material,
    PointerButton, PressEffect, Recording as _, Rect, RgbaF32, Sense, Size, SizeSpec, Sizing,
    WidgetId,
};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;
use palantir_widgets::{Button, CanvasLayout, GridCell, GridLayout, Stack, Text, Theme, Track};

/// A press draws over the panel and its material, in the widget's box; with no chrome the material
/// shows alone, a shape of its own all the same.
#[test]
fn a_press_draws_over_a_material() {
    let id = WidgetId::from_hash("pane");
    let mut slot = Theme::stock(ColorScheme::Dark).widgets.button;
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
            let mut widget = Widget::new()
                .id(id)
                .size((80.0, 30.0))
                .margin(0.0)
                .sense(Sense::CLICK);
            let response = widget.response(ui);
            let plan = slot.plan(&response, Selection::Unselected, ui.theme().text);
            let look = widget.wear(ui, plan);
            let chrome = with_chrome.then_some(&look.chrome);
            widget.record_material(ui, chrome, Some(&material), Leaf, |_| {});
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
            let size = ctx.size;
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
            let placed = Widget::new().id(track).size((80.0, 30.0));
            placed.record(ui, None, Lead(share), |ui| {
                let child = Widget::new().id(fill).sense(Sense::CLICK);
                child.record(ui, None, Leaf, |_| {});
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
fn a_layout_and_the_viewport_it_stands_beside_share_a_layer() {
    let view = WidgetId::from_hash("view");
    panic_probe::assert_panics_with("record on one layer", || {
        Harness::mono(UVec2::new(100, 100)).frame(|ui: &mut Ui| {
            Widget::new().pans(BVec2::new(false, true)).id(view).record(
                ui,
                None,
                Stack::col(),
                |_| {},
            );
            ui.layer(Layer::Popup).show(|ui| {
                Widget::new().record(ui, None, Lead(1.0).beside(view), |_| {});
            });
        });
    });
}

/// A widget with a grid and one with a layout of an app's own, made ahead of a layer and recorded
/// in it, after others of their kind, lay out by their own tracks and layout: the second cell at
/// 100 and not at 7, and the child over 0.75 of 40 px and not over a quarter.
#[test]
fn a_panel_made_outside_a_layer_records_in_it_by_its_own_definition() {
    let [near, far, small, large] = ["near", "far", "small", "large"].map(WidgetId::from_hash);
    let block = |id| Widget::new().id(id).size(5.0);
    let mut h = Harness::mono(UVec2::new(200, 100));
    h.frame(|ui: &mut Ui| {
        let wide = Widget::new().auto_id();
        let placed = Widget::new().auto_id().size((40.0, 10.0));
        ui.layer(Layer::Popup).show(|ui| {
            Widget::new()
                .auto_id()
                .record(ui, None, Stack::col(), |ui| {
                    for (grid, first, id) in
                        [(Widget::new().auto_id(), 7.0, near), (wide, 100.0, far)]
                    {
                        let cols = [Track::fixed(first), Track::HUG];
                        let grid_layout = GridLayout::new().tracks(&[Track::HUG], &cols);
                        grid.record(ui, None, grid_layout, |ui| {
                            ui.with_child_data(GridCell::at(0, 1), |ui| {
                                block(id).record(ui, None, Leaf, |_| {});
                            });
                        });
                    }
                    let other = Widget::new().auto_id().size((40.0, 10.0));
                    for (panel, share, id) in [(other, 0.25, small), (placed, 0.75, large)] {
                        panel.record(ui, None, Lead(share), |ui| {
                            block(id).record(ui, None, Leaf, |_| {});
                        });
                    }
                });
        });
    });
    let rect = |id| h.rect(id).expect("the cell is laid out");
    assert_eq!([near, far].map(|id| rect(id).min.x), [7.0, 100.0]);
    assert_eq!([small, large].map(|id| rect(id).size.w), [10.0, 30.0]);
}

/// Behind a frame split off it, each keeps its own layout, inside its padding of 5 and the margin
/// of 3 the frame took: the second cell at 3 + 5 + 50, and the child over a half of 40 - 2 * 5.
#[test]
fn a_grid_and_a_placed_widget_lay_out_behind_a_split_frame() {
    let [cell, half] = ["cell", "half"].map(WidgetId::from_hash);
    let block = |id| Widget::new().id(id).size(5.0);
    let mut h = Harness::mono(UVec2::new(200, 100));
    h.frame(|ui: &mut Ui| {
        Widget::new()
            .auto_id()
            .record(ui, None, Stack::col(), |ui| {
                let mut grid = Widget::new().auto_id().padding(5.0).margin(3.0);
                let frame = grid.configure().split_frame(WidgetId::from_hash("grid"));
                frame.record(ui, None, Layers::new(), |ui| {
                    let cols = [Track::fixed(50.0), Track::HUG];
                    let layout = GridLayout::new().tracks(&[Track::HUG], &cols);
                    grid.record(ui, None, layout, |ui| {
                        ui.with_child_data(GridCell::at(0, 1), |ui| {
                            block(cell).record(ui, None, Leaf, |_| {});
                        });
                    });
                });
                let placed = Widget::new().auto_id().size((40.0, 20.0));
                let mut placed = placed.padding(5.0).margin(3.0);
                let frame = placed
                    .configure()
                    .split_frame(WidgetId::from_hash("placed"));
                frame.record(ui, None, Layers::new(), |ui| {
                    placed.record(ui, None, Lead(0.5), |ui| {
                        block(half).record(ui, None, Leaf, |_| {});
                    });
                });
            });
    });
    let rect = |id| h.rect(id).expect("the child is laid out");
    assert_eq!(rect(cell).min, Vec2::new(58.0, 8.0));
    assert_eq!(rect(half).min.x, 8.0);
    assert_eq!(rect(half).size.w, 15.0);
}

/// Asks for half of the most its widget may be, 10 where that has no bound, and puts its one child
/// over all it got where the widget fills, else over the half of it.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::NoUninit)]
struct ByOwnSize;

impl Layout for ByOwnSize {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let half = |most: f32| if most.is_finite() { most / 2.0 } else { 10.0 };
        let max = ctx.own.max();
        Size::new(half(max.w), half(max.h)).into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let Size { w, h } = ctx.size;
        let share = if ctx.own.size().w().is_hug() {
            0.5
        } else {
            1.0
        };
        ctx.children.place(0, Rect::new(0.0, 0.0, w * share, h));
    }
}

/// An app's layout reads what its widget was set to be, the padding of 5 and the border of 2 off
/// its maximum: 100 x 80 leaves 86 x 66 inside, half of which is 43 x 33, and 14 more around. With
/// no maximum it takes 10. In a window of 200 a widget that fills has 200 - 14 inside.
#[test]
fn a_layout_reads_the_size_its_widget_was_set_to() {
    let [panel, child] = ["panel", "child"].map(WidgetId::from_hash);
    let chrome = Chrome::NONE.with_border(Border::new(RgbaF32::WHITE, 2.0));
    let unbounded = Size::new(f32::INFINITY, f32::INFINITY);
    for (size, max, own, inside) in [
        (
            SizeSpec::default(),
            Size::new(100.0, 80.0),
            (57.0, 47.0),
            21.5,
        ),
        (SizeSpec::default(), unbounded, (24.0, 24.0), 5.0),
        (
            SizeSpec::new(Sizing::FILL, Sizing::HUG),
            unbounded,
            (200.0, 24.0),
            186.0,
        ),
    ] {
        let mut h = Harness::mono(UVec2::new(200, 100));
        h.frame(|ui: &mut Ui| {
            let widget = Widget::new().id(panel).size(size).max_size(max);
            let widget = widget.padding(5.0);
            widget.record(ui, Some(&chrome), ByOwnSize, |ui| {
                Widget::new().id(child).record(ui, None, Leaf, |_| {});
            });
        });
        let rect = |id| h.rect(id).expect("laid out");
        assert_eq!(rect(panel).size, Size::from(own), "{size:?} up to {max:?}");
        assert_eq!(rect(child).min, Vec2::splat(7.0));
        assert_eq!(rect(child).size.w, inside, "{size:?} up to {max:?}");
    }
}

/// Child data is that of the widget recording and of the closure around: a child of a child stands
/// where its own parent puts it, an overlay raised in the closure where its layer does, the
/// innermost of two closures holds, and past a closure the one around it holds again.
#[test]
fn child_data_reaches_the_children_of_its_closure_alone() {
    let ids = ["child", "inner", "overlay", "nested", "after", "none"];
    let [child, inner, overlay, nested, after, none] = ids.map(WidgetId::from_hash);
    let canvas = |id| Widget::new().id(id).size(20.0);
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui: &mut Ui| {
        let root = Widget::new().auto_id().size(Sizing::FILL);
        root.record(ui, None, CanvasLayout, |ui| {
            ui.with_child_data(Vec2::new(30.0, 40.0), |ui| {
                canvas(child).record(ui, None, CanvasLayout, |ui| {
                    canvas(inner).record(ui, None, Leaf, |_| {});
                });
                ui.layer(Layer::Popup).at(Vec2::splat(9.0)).show(|ui| {
                    canvas(overlay).record(ui, None, Leaf, |_| {});
                });
                ui.with_child_data(Vec2::new(1.0, 2.0), |ui| {
                    canvas(nested).record(ui, None, Leaf, |_| {});
                });
                canvas(after).record(ui, None, Leaf, |_| {});
            });
            canvas(none).record(ui, None, Leaf, |_| {});
        });
    });
    let at = [child, inner, overlay, nested, after, none].map(|id| h.rect(id).unwrap().min);
    let given = Vec2::new(30.0, 40.0);
    let want = [
        given,
        given,
        Vec2::splat(9.0),
        Vec2::new(1.0, 2.0),
        given,
        Vec2::ZERO,
    ];
    assert_eq!(at, want);
}

/// A leaf holds shapes: a widget recorded in one is refused where it records, also in the body an app
/// hands a button. An overlay opened there is no child of it.
#[test]
fn a_leaf_refuses_a_child_and_takes_an_overlay() {
    let refused = "a widget is recorded into a `Leaf`, which holds shapes alone";
    let leaf = WidgetId::from_hash("leaf");
    panic_probe::assert_panics_with(refused, || {
        Harness::mono(UVec2::splat(100)).frame(|ui: &mut Ui| {
            Widget::new().id(leaf).record(ui, None, Leaf, |ui| {
                Widget::new()
                    .id_salt("child")
                    .record(ui, None, Leaf, |_| {});
            });
        });
    });
    panic_probe::assert_panics_with(refused, || {
        Harness::mono(UVec2::splat(100)).frame(|ui: &mut Ui| {
            Button::unlabeled().show_with(ui, |ui, _| _ = Text::new("child").show(ui));
        });
    });
    let mut h = Harness::mono(UVec2::splat(100));
    let inside = WidgetId::from_hash("inside");
    h.frame(|ui: &mut Ui| {
        Widget::new().id(leaf).record(ui, None, Leaf, |ui| {
            ui.layer(Layer::Tooltip).show(|ui| {
                Widget::new()
                    .id(inside)
                    .size(30.0)
                    .record(ui, None, Leaf, |_| {});
            });
        });
    });
    assert_eq!(h.rect(leaf).unwrap().size, Size::ZERO);
    assert_eq!(h.rect(inside).unwrap().size, Size::new(30.0, 30.0));
}

/// A cell that changes alone lays its grid out again: columns of 10 and 20 put the child at 0,
/// then at 10, and a change of nothing leaves it there.
#[test]
fn a_changed_cell_lays_its_grid_out_again() {
    let id = WidgetId::from_hash("cell");
    let mut h = Harness::mono(UVec2::new(100, 100));
    for (col, x, w) in [
        (0, 0.0, 10.0),
        (1, 10.0, 20.0),
        (1, 10.0, 20.0),
        (0, 0.0, 10.0),
    ] {
        h.frame(|ui: &mut Ui| {
            let cols = [Track::fixed(10.0), Track::fixed(20.0)];
            let layout = GridLayout::new().tracks(&[Track::HUG], &cols);
            Widget::new().auto_id().record(ui, None, layout, |ui| {
                ui.with_child_data(GridCell::at(0, col), |ui| {
                    let fills = Widget::new().id(id).size((Sizing::FILL, 5.0));
                    fills.record(ui, None, Leaf, |_| {});
                });
            });
        });
        assert_eq!(
            h.rect(id).unwrap(),
            Rect::new(x, 0.0, w, 5.0),
            "column {col}"
        );
    }
}
