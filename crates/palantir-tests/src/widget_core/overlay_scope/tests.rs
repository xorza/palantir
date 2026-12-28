use glam::{UVec2, Vec2};
use palantir_core::widget::{Barrier, OverlayScope, OverlaySpec, Widget};
use palantir_core::{
    ClickOutside, Configure, Key, Layer, OverlayClose, Sense, SizeSpec, Ui, WidgetId,
};
use palantir_host::Harness;
use palantir_host::suite_internals::Taking;
use palantir_widgets::{Button, Modal, Panel, Popup};

/// An overlay of `click_outside` whose button closes it; whether it opens in this record.
fn overlay(ui: &mut Ui<OverlayClose>, click_outside: ClickOutside) -> bool {
    let mut root = Widget::zstack()
        .id(WidgetId::from_hash("test.overlay"))
        .size(SizeSpec::FILL)
        .sense(Sense::CLICK);
    let spec = OverlaySpec {
        layer: Layer::Modal,
        anchor: None,
        barrier: Barrier::Root(click_outside),
    };
    let scope = OverlayScope::claim(ui, spec, &mut root);
    let opened = scope.opened();
    scope
        .record(ui, |ui| {
            root.record(ui, None, |ui| {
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
                        let root = Widget::zstack().id(root_id).sense(Sense::CLICK);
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
                            .record(ui, |ui| root.record(ui, None, |_| {}))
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
