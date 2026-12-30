use glam::{UVec2, Vec2};
use palantir_core::widget::{Barrier, Leaf, OverlayScope, OverlaySpec, Widget};
use palantir_core::{
    Anchor, ClickOutside, Configure, Key, Layer, Layers, OverlayClose, Rect, Sense, SizeSpec, Ui,
    WidgetId,
};
use palantir_host::Harness;
use palantir_host::suite_internals::Taking;
use palantir_widgets::{Button, Modal, Panel, Popup};

/// An overlay of `click_outside` whose button closes it; whether it opens in this record.
fn overlay(ui: &mut Ui<OverlayClose>, click_outside: ClickOutside) -> bool {
    let mut root = Widget::new()
        .id(WidgetId::from_hash("test.overlay"))
        .size(SizeSpec::FILL)
        .sense(Sense::CLICK);
    let spec = OverlaySpec {
        layer: Layer::Modal,
        anchor: None,
        barrier: Barrier::Root(click_outside),
    };
    let scope = OverlayScope::claim(ui, spec, &mut root);
    let opened = scope.is_opening();
    scope
        .record(ui, |ui| {
            root.record(ui, None, Layers::new(), |ui| {
                let button = Button::new().id(WidgetId::from_hash("close")).size(20.0);
                button.show(ui).closes_overlay(ui);
            });
        })
        .response
        .on_close(ui, |how| how);
    opened
}

/// A widget of the body closes the overlay whatever its policy, Escape and a press on its barrier
/// under `Dismiss` alone, and nothing else. Only the first frame the overlay shows reads `opened`.
#[test]
fn an_overlay_closes_from_its_body_and_by_dismissal_under_its_policy() {
    type Do = fn(&mut Harness<OverlayClose>);
    let rest: Do = |_| {};
    let escape: Do = |h| {
        h.key(Key::Escape);
    };
    let press: Do = |h| {
        h.click(Vec2::new(150.0, 50.0));
    };
    let button: Do = |h| {
        h.click(WidgetId::from_hash("close"));
    };
    let [dismissed, requested] = [OverlayClose::Dismissed, OverlayClose::Requested];
    for (click_outside, input, act, want) in [
        (ClickOutside::Dismiss, "rest", rest, None),
        (ClickOutside::Dismiss, "Escape", escape, Some(dismissed)),
        (ClickOutside::Dismiss, "press", press, Some(dismissed)),
        (ClickOutside::Dismiss, "button", button, Some(requested)),
        (ClickOutside::Block, "Escape", escape, None),
        (ClickOutside::Block, "press", press, None),
        (ClickOutside::Block, "button", button, Some(requested)),
    ] {
        let mut h = Harness::acting(UVec2::new(200, 100));
        assert!(h.frame_value(|ui| overlay(ui, click_outside)), "opens");
        assert!(!h.frame_value(|ui| overlay(ui, click_outside)), "stays");
        act(&mut h);
        h.frame(|ui| {
            overlay(ui, click_outside);
        });
        let got = h.take_actions();
        assert_eq!(got, Vec::from_iter(want), "{click_outside:?} by {input}");
    }
}

/// The Escape that opens an overlay does not close it: the overlay has no scope to be granted it
/// yet. The next one does.
#[test]
fn the_escape_that_opens_an_overlay_does_not_close_it() {
    for popup in [false, true] {
        let id = WidgetId::from_hash("test.escaped");
        let mut app = Taking::replacing(false, move |ui, &open| {
            ui.on_shortcut(Key::Escape, |_| true);
            if open {
                let shown = if popup {
                    Popup::new().id(id).show(ui, |_| {})
                } else {
                    Modal::new().id(id).show(ui, |_| {})
                };
                shown.response.on_close(ui, |_| false);
            }
        });
        let mut h = Harness::acting(UVec2::new(200, 100));
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        for want in [true, false, true] {
            h.key(Key::Escape);
            h.frame_app(&mut app);
            assert_eq!(app.state, want, "popup {popup}: open after Escape");
            assert_eq!(h.rect(id).is_some(), want, "popup {popup}: shown");
        }
    }
}

/// A disabled overlay still closes by Escape and by a press outside where its policy says so,
/// for both kinds of barrier: the way out is not what disabling takes.
#[test]
fn a_disabled_overlay_keeps_its_way_out() {
    #[derive(Clone, Copy, Debug)]
    enum Way {
        Escape,
        Press,
    }
    let [root_id, barrier_id] = ["test.overlay", "test.barrier"].map(WidgetId::from_hash);
    for policy in [ClickOutside::Dismiss, ClickOutside::Block] {
        for barrier in [Barrier::Root(policy), Barrier::Surface(barrier_id, policy)] {
            for way in [Way::Escape, Way::Press] {
                let record = |ui: &mut Ui<OverlayClose>| {
                    Panel::vstack().auto_id().disabled(true).show(ui, |ui| {
                        let root = Widget::new().id(root_id).sense(Sense::CLICK);
                        let mut root = match barrier {
                            Barrier::Root(_) => root.size(SizeSpec::FILL),
                            _ => root.size(10.0),
                        };
                        let spec = OverlaySpec {
                            layer: Layer::Modal,
                            anchor: None,
                            barrier,
                        };
                        OverlayScope::claim(ui, spec, &mut root)
                            .record(ui, |ui| root.record(ui, None, Leaf, |_| {}))
                            .response
                            .on_close(ui, |how| how);
                    });
                };
                let mut h = Harness::acting(UVec2::new(200, 100));
                h.prime(2, record);
                assert_eq!(h.take_actions(), [], "{barrier:?}: at rest");
                match way {
                    Way::Escape => h.key(Key::Escape),
                    Way::Press => h.click(Vec2::new(100.0, 50.0)),
                };
                h.frame(record);
                let want = (policy == ClickOutside::Dismiss).then_some(OverlayClose::Dismissed);
                let got = h.take_actions();
                assert_eq!(got, Vec::from_iter(want), "{barrier:?} by {way:?}");
            }
        }
    }
}

/// The root that is its own barrier takes every pointer interaction but a drag, though it senses
/// nothing by itself, and as it opens it closes the popup open before it, which one with no barrier
/// does not.
#[test]
fn a_root_that_is_the_barrier_covers_the_page_and_closes_what_stood_over_it() {
    let [root_id, popup_id] = ["test.overlay", "test.popup"].map(WidgetId::from_hash);
    let block = ClickOutside::Block;
    for (barrier, closes) in [(Barrier::Root(block), true), (Barrier::None, false)] {
        let record = |ui: &mut Ui<OverlayClose>, open: bool| {
            Popup::new()
                .id(popup_id)
                .size(10.0)
                .show(ui, |_| {})
                .response
                .on_close(ui, |how| how);
            if open {
                let mut root = Widget::new().id(root_id).size(SizeSpec::FILL);
                let spec = OverlaySpec {
                    layer: Layer::Modal,
                    anchor: None,
                    barrier,
                };
                OverlayScope::claim(ui, spec, &mut root)
                    .record(ui, |ui| root.record(ui, None, Layers::new(), |_| {}));
            }
        };
        let mut h = Harness::acting(UVec2::new(200, 100));
        h.prime(2, |ui| record(ui, false));
        h.frame(|ui| record(ui, true));
        h.frame(|ui| record(ui, true));
        let want = closes.then_some(OverlayClose::Dismissed);
        assert_eq!(h.take_actions(), Vec::from_iter(want), "{barrier:?}");
        h.hover(Vec2::new(100.0, 50.0));
        h.frame(|ui| record(ui, true));
        let over = h.ui().response_for(root_id).pointer_over;
        assert_eq!(over, closes, "{barrier:?}");
    }
}

/// An overlay asked for at a point stands where its first frame landed it while its body grows, and
/// moves as it is asked elsewhere: 20 wide at 190 of 200, it lands at 180, and shrunk to 5 stays
/// there. One below a rect is placed each frame.
#[test]
fn an_overlay_at_a_point_stays_where_it_landed() {
    let id = WidgetId::from_hash("test.overlay");
    let record = |ui: &mut Ui<OverlayClose>, anchor: Anchor, width: f32| {
        let mut root = Widget::new().id(id).size((width, 10.0));
        let spec = OverlaySpec {
            layer: Layer::Popup,
            anchor: Some(anchor),
            barrier: Barrier::None,
        };
        OverlayScope::claim(ui, spec, &mut root)
            .record(ui, |ui| root.record(ui, None, Layers::new(), |_| {}));
    };
    let point = |x: f32| Anchor::at_point(Vec2::new(x, 20.0));
    let rect = Anchor::below(Rect::new(190.0, 20.0, 0.0, 0.0));
    for (shown, lefts) in [
        (
            [
                (point(190.0), 20.0),
                (point(190.0), 5.0),
                (point(50.0), 5.0),
            ],
            [180.0, 180.0, 50.0],
        ),
        (
            [(rect, 20.0), (rect, 5.0), (rect, 20.0)],
            [180.0, 190.0, 180.0],
        ),
    ] {
        let mut h = Harness::acting(UVec2::new(200, 100));
        for ((anchor, width), left) in shown.into_iter().zip(lefts) {
            h.frame(|ui| record(ui, anchor, width));
            h.frame(|ui| record(ui, anchor, width));
            assert_eq!(h.rect(id).unwrap().min.x, left, "{anchor:?}, {width} wide");
        }
    }
}
