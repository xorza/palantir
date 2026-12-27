//! An overlay opened inside another overlay's body records above it and works there: the
//! dropdown in a dialog, in a popup and in a context menu, and a dialog in a dialog.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::SizeSpec;
use crate::ui::edit::Edit;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::combo_box::{ComboBox, ComboBoxList};
use crate::widgets::menu::Menu;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;

static OPTIONS: [&str; 3] = ["One", "Two", "Three"];

fn combo() -> WidgetId {
    WidgetId::from_hash("nested-combo")
}

fn menu_trigger() -> WidgetId {
    WidgetId::from_hash("menu-trigger")
}

#[derive(Clone, Copy, Debug)]
enum Opener {
    Modal,
    Popup,
    Menu,
    ModalInModal,
}

type Picking = Edit<&'static str>;

fn dropdown(ui: &mut Ui<Picking>, selected: &&'static str) {
    ComboBox::new(selected, OPTIONS, |text| *text)
        .id(combo())
        .show(ui)
        .on_event(ui, |edit| edit);
}

fn record(ui: &mut Ui<Picking>, opener: Opener, selected: &&'static str) {
    Panel::vstack()
        .id(menu_trigger())
        .size(SizeSpec::FILL)
        .show(ui, |ui| match opener {
            Opener::Modal => {
                Modal::new().auto_id().show(ui, |ui| dropdown(ui, selected));
            }
            Opener::Popup => {
                Popup::new()
                    .anchor(Anchor::at_point(Vec2::new(20.0, 20.0)))
                    .auto_id()
                    .show(ui, |ui| dropdown(ui, selected));
            }
            Opener::Menu => {
                Menu::for_id(menu_trigger()).show(ui, |ui| dropdown(ui, selected));
            }
            Opener::ModalInModal => {
                Modal::new().auto_id().show(ui, |ui| {
                    Modal::new().auto_id().show(ui, |ui| dropdown(ui, selected));
                });
            }
        });
}

/// Each opener holds a dropdown: a click opens its list above the opener's plane, the list takes
/// the pointer where it covers the opener, and a click on its last row picks it and closes it,
/// with the opener still open.
#[test]
fn a_dropdown_opens_and_picks_inside_every_overlay() {
    for opener in [
        Opener::Modal,
        Opener::Popup,
        Opener::Menu,
        Opener::ModalInModal,
    ] {
        let mut selected = OPTIONS[0];
        let mut h = Harness::acting(UVec2::new(400, 300));
        if matches!(opener, Opener::Menu) {
            h.command(|commands| Menu::open_at(commands, menu_trigger(), Vec2::new(20.0, 20.0)));
        }
        h.frame_over(&mut selected, |ui, selected| record(ui, opener, selected));
        h.frame_over(&mut selected, |ui, selected| record(ui, opener, selected));
        h.click(combo());
        h.frame_over(&mut selected, |ui, selected| record(ui, opener, selected));

        let list = ComboBoxList::menu_id(combo());
        let rows = h
            .rect(list)
            .unwrap_or_else(|| panic!("{opener:?}: the list opened"));
        let cascade = h.ui().cascade();
        let (trigger_at, list_at) = (
            cascade.endpoint(combo()).expect("the trigger recorded"),
            cascade.endpoint(list).expect("the list recorded"),
        );
        assert!(
            list_at.plane > trigger_at.plane,
            "{opener:?}: the list {:?} paints above its opener {:?}",
            list_at.plane,
            trigger_at.plane,
        );
        // Four fifths down the list is inside its last of three rows, past the bottom padding.
        let last_row = Vec2::new(
            rows.min.x + rows.size.w * 0.5,
            rows.min.y + rows.size.h * 0.8,
        );
        h.click(last_row);
        h.frame_over(&mut selected, |ui, selected| record(ui, opener, selected));
        assert_eq!(selected, "Three", "{opener:?}: the last row was picked");
        assert!(
            h.rect(list).is_none(),
            "{opener:?}: the pick closed the list"
        );
        assert!(
            h.rect(combo()).is_some(),
            "{opener:?}: the opener stays open"
        );
    }
}
