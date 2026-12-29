//! What a handler reads of the window between two records.

use crate::ui::tests::support::SURFACE;
use palantir_core::{Configure, Size, Visibility, WidgetId};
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
                h.ui_mut().set_focus(focus);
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
