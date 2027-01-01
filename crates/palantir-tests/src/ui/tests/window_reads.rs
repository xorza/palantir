//! What a handler reads of the window between two records.

use crate::ui::tests::support::SURFACE;
use palantir_core::internals::{PressEdge, response};
use palantir_core::{
    Configure, Layer, PointerButton, PressState, Recording, Sense, Size, Visibility, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Block, Modal, Panel};

/// A widget is shown, or disabled, by itself and by what is around it; one not recorded is neither,
/// and has no scroll content, where one that is no viewport has an empty one.
#[test]
fn a_widget_is_shown_and_disabled_with_what_is_around_it() {
    let (outer, inner) = (WidgetId::from_hash("outer"), WidgetId::from_hash("inner"));
    let absent = WidgetId::from_hash("absent");
    let plain = (Visibility::Visible, false);
    for (panel, block, shown, disabled) in [
        (plain, plain, true, false),
        ((Visibility::Hidden, false), plain, false, false),
        ((Visibility::Collapsed, false), plain, false, false),
        (plain, (Visibility::Hidden, false), false, false),
        ((Visibility::Visible, true), plain, true, true),
        (plain, (Visibility::Visible, true), true, true),
    ] {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Panel::vstack()
                .id(outer)
                .visibility(panel.0)
                .disabled(panel.1)
                .show(ui, |ui| {
                    Block::new()
                        .id(inner)
                        .size(10.0)
                        .visibility(block.0)
                        .disabled(block.1)
                        .show(ui);
                });
        });
        let window = h.window();
        assert_eq!(window.is_shown(inner), shown, "{panel:?} {block:?}");
        assert_eq!(
            window.response_for(inner).disabled,
            disabled,
            "{panel:?} {block:?}"
        );
        assert!(!window.is_shown(absent));
        assert!(!window.response_for(absent).disabled);
        assert_eq!(window.scroll_content(absent), None);
        assert_eq!(window.scroll_content(inner), Some(Size::ZERO));
    }
}

/// The focus of a dialog is lent by what lies under it and not by what is in it; with no dialog, it
/// is lent by nobody, on a widget or on none.
#[test]
fn the_focus_is_lent_to_an_overlay_alone() {
    let ids @ [under, over, dialog] = ["under", "over", "dialog"].map(WidgetId::from_hash);
    let mut h = Harness::mono(SURFACE);
    for (focus, open, lent) in [
        (None, false, [false, false]),
        (Some(under), false, [false, false]),
        (Some(over), true, [true, false]),
    ] {
        for _ in 0..2 {
            h.frame(|ui| {
                Block::new().id(under).size(10.0).focusable(true).show(ui);
                if open {
                    Modal::new().id(dialog).show(ui, |ui| {
                        Block::new().id(over).size(10.0).focusable(true).show(ui);
                    });
                }
            });
            if let Some(focus) = focus {
                h.ui_mut().focus(focus);
            }
        }
        let window = h.window();
        assert_eq!(window.focused(), focus);
        assert_eq!(
            [under, over].map(|id| window.is_focus_lent(id)),
            lent,
            "{focus:?} of {ids:?}"
        );
    }
}

/// An overlay whose press took the focus lends it from the widget it gives it back to as it closes,
/// and from no widget that could not take it back: one disabled since, or gone. A focus outside
/// each overlay is lent by none, also not by a widget in one.
#[test]
fn a_widget_that_cannot_take_the_focus_back_lends_none() {
    let [field, over] = ["field", "over"].map(WidgetId::from_hash);
    for (field_then, lent) in [(Some(false), true), (Some(true), false), (None, false)] {
        let mut h = Harness::mono(SURFACE);
        let frame = |h: &mut Harness, disabled: Option<bool>| {
            h.frame(|ui| {
                if let Some(disabled) = disabled {
                    Block::new()
                        .id(field)
                        .size(10.0)
                        .focusable(true)
                        .disabled(disabled)
                        .show(ui);
                }
                ui.layer(Layer::Popup).at((50.0, 0.0)).show(|ui| {
                    Block::new()
                        .id(over)
                        .size(10.0)
                        .sense(Sense::CLICK)
                        .show(ui);
                });
            });
        };
        frame(&mut h, Some(false));
        h.ui_mut().focus(field);
        frame(&mut h, Some(false));
        assert_eq!(h.window().focused(), Some(field));
        for id in [field, over] {
            assert!(!h.window().is_focus_lent(id), "{id:?}: no overlay has it");
        }
        h.press(over, PointerButton::Left);
        frame(&mut h, field_then);
        assert_eq!(h.window().focused(), None, "{field_then:?}");
        assert_eq!(h.window().is_focus_lent(field), lent, "{field_then:?}");
    }
}

/// A widget disabled while it is held shows no press to a record in its scope, to its own record or
/// to a handler, and still says where the pointer is. Enabled again, its own record shows the press
/// at once, and a reader that goes by the last frame shows it one frame later.
#[test]
fn a_widget_disabled_while_held_shows_no_press() {
    let id = WidgetId::from_hash("held");
    let mut h = Harness::mono(SURFACE);
    let frame = |h: &mut Harness, disabled: bool| {
        let mut reads = None;
        h.frame(|ui| {
            Panel::vstack().auto_id().disabled(disabled).show(ui, |ui| {
                let scope = ui.response_for(id);
                let own = Block::new().id(id).size(10.0).sense(Sense::CLICK).show(ui);
                reads.get_or_insert([scope.left, own.left]);
            });
        });
        reads.unwrap()
    };
    frame(&mut h, false);
    h.press(id, PointerButton::Left);
    let (held, none) = (PressState::Held, PressState::None);
    for (step, (disabled, [scope, own], window)) in [
        (false, [held, held], held),
        (true, [none, none], none),
        (true, [none, none], none),
        (false, [none, held], held),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(frame(&mut h, disabled), [scope, own], "{step}");
        let shown = h.window().response_for(id);
        assert_eq!(shown.left, window, "{step}");
        assert_eq!(shown.disabled, disabled, "{step}");
        assert_eq!(shown.is_hovered(), !disabled, "{step}");
        assert!(shown.pointer_over, "{step}");
        assert!(shown.pointer_local.is_some(), "{step}");
        let edge = if disabled {
            PressEdge::Idle
        } else {
            PressEdge::Held
        };
        assert_eq!(response::press(&shown), edge, "{step}");
    }
}

/// In the record that focuses a widget no frame has shown, the focus is within that widget and lent
/// by it to none, and not yet within what is around it.
#[test]
fn a_new_widget_is_within_itself_before_a_frame_shows_it() {
    let (outer, inner) = (WidgetId::from_hash("outer"), WidgetId::from_hash("inner"));
    let mut h = Harness::mono(SURFACE);
    h.frame(|_| {});
    let mut first = None;
    h.frame(|ui| {
        Panel::vstack().id(outer).show(ui, |ui| {
            ui.recorder().focus(inner);
            first.get_or_insert_with(|| {
                (
                    ui.response_for(inner).focused,
                    [inner, outer].map(|around| ui.is_focus_within(around)),
                    [inner, outer].map(|around| ui.is_within(inner, around)),
                    [inner, outer].map(|around| ui.is_focus_lent(around)),
                )
            });
            Block::new().id(inner).size(10.0).focusable(true).show(ui);
        });
    });
    assert_eq!(
        first,
        Some((true, [true, false], [true, false], [false, true]))
    );
    let window = h.window();
    assert!(window.is_focus_within(inner));
    assert!(window.is_focus_within(outer));
}
