use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::scene::layer::Layer;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::record::ShapeRecord;
use crate::theme::modal::ModalTheme;
use crate::ui::Ui;
use crate::ui::overlay_close::OverlayClose;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widgets::button::Button;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;

#[test]
fn explicit_zero_padding_and_minimum_override_card_theme() {
    let mut h = Harness::mono(UVec2::new(400, 300));
    let root_id = WidgetId::from_hash("modal-explicit-zero");
    h.frame(|ui| {
        Modal::new()
            .id(root_id)
            .chrome(Chrome::NONE)
            .padding(Spacing::ZERO)
            .min_size(Size::ZERO)
            .show(ui, |_| {});
    });

    let panel_id = root_id.with("panel");
    let panel = h.node_of(panel_id).expect("modal panel node");
    assert_eq!(panel.plane.layer, Layer::Modal);
    let tree = h.ui().tree(Layer::Modal);
    assert_eq!(
        tree.records.layout()[panel.node.idx()].padding,
        Spacing::ZERO
    );
    assert_eq!(tree.bounds(panel.node).min_size, Size::ZERO);
}

/// A modal takes no placement, so its barrier covers the screen; the root paints the scrim. The
/// theme's dims in half-clear black with no material; a color passed in dims in that color; a
/// theme's scrim over a blurring material paints its fill over the window seen through the
/// material, a shape whose backdrop the root lists; under reduced transparency that shape draws
/// as a plain box of its fallback: the scrim's own dim, or a dimmer one it names.
#[test]
fn the_barrier_root_covers_the_whole_surface_in_the_scrim() {
    const SURFACE: UVec2 = UVec2::new(400, 300);
    let id = WidgetId::from_hash("modal-full-surface");
    let custom = RgbaF32::srgba(0.2, 0.4, 0.6, 0.5);
    let dimmer = RgbaF32::BLACK.with_alpha(0.75);
    let themed = Chrome::new(RgbaF32::BLACK.with_alpha8(128));
    let stock = Harness::mono(SURFACE).ui().theme().modal.clone();
    let blurred = |fallback: RgbaF32| ModalTheme {
        scrim: Chrome::new(custom),
        scrim_material: Some(Material::blur(8.0).with_fallback(fallback)),
        ..stock.clone()
    };
    // The scrim's fill, and whether it wears its material.
    for (label, scrim, style, reduced, fill, reads) in [
        (
            "themed",
            None,
            None,
            false,
            themed.paint.fill.clone(),
            false,
        ),
        (
            "a color",
            Some(Chrome::from(custom)),
            None,
            false,
            custom.into(),
            false,
        ),
        (
            "blurred",
            None,
            Some(blurred(custom)),
            false,
            custom.into(),
            true,
        ),
        (
            "blurred, reduced",
            None,
            Some(blurred(custom)),
            true,
            custom.into(),
            false,
        ),
        (
            "a dimmer fallback, reduced",
            None,
            Some(blurred(dimmer)),
            true,
            dimmer.into(),
            false,
        ),
    ] {
        let mut h = Harness::mono(SURFACE);
        h.set_system_reductions(Reductions {
            transparency: Reduction::of(reduced),
            ..Reductions::NONE
        });
        assert_eq!(h.ui().theme().modal.scrim, themed, "{label}");
        assert_eq!(h.ui().theme().modal.scrim_material, None, "{label}");
        h.frame(|ui| {
            let modal = Modal::new().id(id).style(style.as_ref());
            match &scrim {
                Some(scrim) => modal.scrim(scrim.clone()),
                None => modal,
            }
            .show(ui, |_| {});
        });

        let barrier = h.node_of(id).expect("modal barrier recorded");
        assert_eq!(barrier.plane.layer, Layer::Modal);
        assert_eq!(
            h.ui().plane_layout(Layer::Modal).rect[barrier.node.idx()],
            Rect::new(0.0, 0.0, SURFACE.x as f32, SURFACE.y as f32),
        );
        let tree = h.ui().tree(Layer::Modal);
        // A scrim over a material paints as the first shape of a frame around the root.
        let (painted, scrim_node) = if let Some(frame) = h.node_of(id.with("frame")) {
            assert!(style.is_some(), "{label}: a frame only over a material");
            let first = tree.records.shape_span()[frame.node.idx()].start;
            let ShapeRecord::Closed {
                paint: ClosedPaint::Fill(paint),
                ..
            } = &tree.shapes.records[first as usize]
            else {
                panic!("{label}: the scrim's shape is the frame's first");
            };
            (paint.fill, frame.node)
        } else {
            let row = tree
                .chrome(barrier.node)
                .expect("the barrier paints a scrim");
            (row.fill, barrier.node)
        };
        let want = fill.as_solid().expect("a solid scrim").to_f16();
        assert!(
            matches!(painted, LoweredBrush::Solid(fill) if fill == want),
            "{label}: scrim {painted:?}, want {want:?}",
        );
        let scrim_backdrops = tree
            .backdrops
            .iter()
            .filter(|entry| entry.node == scrim_node);
        assert_eq!(scrim_backdrops.count(), usize::from(reads), "{label}");
    }
}

/// A click on the barrier and Esc each dismiss the modal under `Dismiss`, the default, and
/// neither does under `Block`; the button under it hears nothing either way.
#[test]
fn a_barrier_click_or_escape_dismisses_unless_blocked() {
    for (click_outside, want) in [
        (ClickOutside::Dismiss, &["Dismissed"][..]),
        (ClickOutside::Block, &[]),
    ] {
        for by_escape in [false, true] {
            let under = WidgetId::from_hash("under-the-modal");
            let mut record = |ui: &mut Ui<&'static str>| {
                Button::new()
                    .id(under)
                    .label("under")
                    .show(ui)
                    .on_click(ui, |_| "under");
                Modal::new()
                    .id(WidgetId::from_hash("modal"))
                    .click_outside(click_outside)
                    .show(ui, |_| {})
                    .response
                    .on_close(ui, |how| match how {
                        OverlayClose::Dismissed => "Dismissed",
                        OverlayClose::Requested => "Requested",
                    });
            };
            let mut h = Harness::acting(UVec2::new(400, 300));
            h.frame(&mut record);
            if by_escape {
                h.key(Key::Escape);
            } else {
                let at = h.center_of(under);
                h.click(at);
            }
            h.frame(&mut record);
            let got = h.take_actions();
            assert_eq!(got, want, "{click_outside:?}, escape {by_escape}");
        }
    }
}

/// One overlay acts on a given Escape, the topmost: a modal paints above every popup, whose claim of
/// the keys does not silence it, and the popup beneath hears nothing.
#[test]
fn escape_closes_only_the_topmost_overlay() {
    for with_popup in [false, true] {
        let scene = |ui: &mut Ui<&'static str>| {
            if with_popup {
                Popup::new()
                    .anchor(Anchor::at_point(Vec2::ZERO))
                    .id(WidgetId::from_hash("under-modal"))
                    .show(ui, |_| {})
                    .response
                    .on_close(ui, |_| "popup");
            }
            Modal::new()
                .id(WidgetId::from_hash("over-popup"))
                .show(ui, |_| {})
                .response
                .on_close(ui, |_| "modal");
        };
        let mut h = Harness::acting(UVec2::new(400, 300));
        h.frame(scene);
        h.key(Key::Escape);
        h.frame(scene);
        assert_eq!(h.take_actions(), ["modal"], "with a popup: {with_popup}");
    }
}

/// The stock `modal.min_width` (280) is a default, so an authored `max_size` below it wins.
#[test]
fn an_authored_max_below_the_themed_min_width_wins() {
    let mut h = Harness::mono(UVec2::new(400, 300));
    let root_id = WidgetId::from_hash("narrow-modal");
    assert!(
        h.ui().theme().modal.min_width > 240.0,
        "fixture: the stock floor is above 240"
    );
    h.prime(2, |ui| {
        Modal::new()
            .id(root_id)
            .max_size((240.0, 400.0))
            .show(ui, |_| {});
    });
    let panel = h.layout_rect(root_id.with("panel"));
    assert_eq!(panel.unwrap().size.w, 240.0);
}

/// What a scene of the cancel tests shows.
#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    menu: bool,
    blocking: bool,
    modal: bool,
    /// The modal is recorded ahead of the menu.
    modal_first: bool,
    /// A popup in the modal's body.
    inner: bool,
}

impl Shown {
    /// Each overlay gives its name as it closes, and the modal's button its own as it is clicked.
    fn record(self, ui: &mut Ui<&'static str>) {
        if self.modal_first {
            self.modal(ui);
        }
        if self.menu {
            Self::popup("menu", Vec2::new(300.0, 10.0))
                .layer(Layer::Menu)
                .show(ui, |ui| {
                    Button::new()
                        .id(WidgetId::from_hash("row"))
                        .label("Row")
                        .show(ui);
                })
                .response
                .on_close(ui, |_| "menu");
        }
        if self.blocking {
            Self::popup("blocking", Vec2::new(10.0, 260.0))
                .click_outside(ClickOutside::Block)
                .show(ui, |_| {})
                .response
                .on_close(ui, |_| "blocking");
        }
        if !self.modal_first {
            self.modal(ui);
        }
    }

    fn popup(name: &str, at: Vec2) -> Popup<'static> {
        Popup::new()
            .anchor(Anchor::at_point(at))
            .id(WidgetId::from_hash(name))
    }

    fn modal(self, ui: &mut Ui<&'static str>) {
        if !self.modal {
            return;
        }
        Modal::new()
            .id(WidgetId::from_hash("modal"))
            .show(ui, |ui| {
                let button = Button::new().id(WidgetId::from_hash("button"));
                button.label("Save").show(ui).on_click(ui, |_| "button");
                if self.inner {
                    Self::popup("inner", Vec2::new(200.0, 200.0))
                        .show(ui, |_| {})
                        .response
                        .on_close(ui, |_| "inner");
                }
            })
            .response
            .on_close(ui, |_| "modal");
    }
}

/// A modal that opens with no press dismisses the light-dismiss overlays open before it, as their
/// barriers would: a menu on [`Layer::Menu`], above the modal's scrim, is gone from the modal's own
/// frame and its owner is told in the next, and the first click on the modal's button then reaches
/// it. A popup that blocks outside presses stays open beside it. A popup that opens inside the modal
/// later stays open, and so does a popup the modal is recorded inside. A frame with no modal opening
/// dismisses nothing.
#[test]
fn an_opening_modal_dismisses_the_popups_open_before_it() {
    const SURFACE: UVec2 = UVec2::new(400, 300);
    let [menu, button, row] = ["menu", "button", "row"].map(WidgetId::from_hash);
    let open = Shown {
        menu: true,
        blocking: true,
        ..Shown::default()
    };

    let mut h = Harness::acting(SURFACE);
    h.prime(2, |ui| open.record(ui));
    assert_eq!(h.take_actions(), [""; 0], "no modal, no cancel");
    // The modal opens with no input: its frame takes a second pass, which drops the menu.
    let with_modal = Shown {
        modal: true,
        ..open
    };
    let mut passes = 0;
    let report = h.step(|ui| {
        passes += 1;
        with_modal.record(ui);
    });
    assert_eq!(passes, 2, "the modal's frame records twice");
    assert_eq!(
        h.ui().response_for(menu).rect,
        Some(Rect::new(300.0, 10.0, 0.0, 0.0)),
        "collapsed at its anchor, so it paints nothing"
    );
    assert!(report.repaint_requested, "its owner is told");
    assert_eq!(h.take_actions(), [""; 0], "in the next frame");
    let after = Shown {
        menu: false,
        ..with_modal
    };
    h.frame(|ui| after.record(ui));
    assert_eq!(h.take_actions(), ["menu"], "a popup that blocks stays");
    h.click(button);
    h.frame(|ui| after.record(ui));
    assert_eq!(h.take_actions(), ["button"], "the first click reaches it");
    let inside = Shown {
        inner: true,
        ..after
    };
    h.prime(2, |ui| inside.record(ui));
    assert_eq!(h.take_actions(), [""; 0], "a popup inside the modal stays");

    // A modal recorded ahead of the menu closes it in its one pass: no second pass, and no
    // barrier, as the menu records collapsed. With no overlay open, one pass too.
    for menu in [true, false] {
        let mut h = Harness::acting(SURFACE);
        let before = Shown {
            menu,
            modal_first: true,
            ..Shown::default()
        };
        h.prime(2, |ui| before.record(ui));
        let opening = Shown {
            modal: true,
            ..before
        };
        let mut passes = 0;
        h.frame(|ui| {
            passes += 1;
            opening.record(ui);
        });
        assert_eq!(passes, 1, "menu open {menu}");
        h.frame(|ui| opening.record(ui));
        let want = menu.then_some("menu");
        assert_eq!(h.take_actions(), Vec::from_iter(want), "menu open {menu}");
    }

    // The focus on a row of the menu goes to the modal's first Tab stop, in either order.
    for modal_first in [true, false] {
        let mut h = Harness::acting(SURFACE);
        let before = Shown {
            menu: true,
            modal_first,
            ..Shown::default()
        };
        h.prime(2, |ui| before.record(ui));
        h.ui_mut().set_focus(row);
        h.frame(|ui| before.record(ui));
        assert_eq!(h.ui().focused(), Some(row), "modal first: {modal_first}");
        let opening = Shown {
            modal: true,
            ..before
        };
        h.frame(|ui| opening.record(ui));
        assert_eq!(h.ui().focused(), Some(button), "modal first: {modal_first}");
    }

    // A modal recorded inside a popup's body keeps that popup.
    let mut h = Harness::acting(SURFACE);
    for modal in [false, true, true] {
        let body = Shown {
            modal,
            ..Shown::default()
        };
        h.frame(|ui| {
            Shown::popup("container", Vec2::new(10.0, 10.0))
                .show(ui, |ui| body.record(ui))
                .response
                .on_close(ui, |_| "container");
        });
    }
    assert_eq!(h.take_actions(), [""; 0]);
}

/// A modal that first records in a frame's last pass arms its cancel past that pass, so the
/// frame asks for the next one, whose first pass closes the menu; a quiet frame asks for none.
#[test]
fn a_modal_first_recorded_in_the_last_pass_asks_the_next_frame() {
    let menu = WidgetId::from_hash("menu");
    let mut h = Harness::acting(UVec2::new(400, 300));
    let quiet = Shown {
        menu: true,
        ..Shown::default()
    };
    let modal = Shown {
        modal: true,
        ..quiet
    };
    h.prime(2, |ui| quiet.record(ui));
    let report = h.step(|ui| quiet.record(ui));
    assert!(!report.repaint_requested, "a quiet frame");

    // Pass A asks a second pass and shows no modal; pass B shows it first.
    let mut passes = 0;
    let report = h.step(|ui| {
        passes += 1;
        if passes == 1 {
            ui.request_relayout();
            quiet.record(ui);
        } else {
            modal.record(ui);
        }
    });
    assert_eq!(passes, 2);
    let shown = h.rect(menu).expect("both passes keep the menu").size;
    assert_ne!(shown, Size::ZERO);
    assert!(report.repaint_requested, "the cancel needs the next frame");
    h.step(|ui| modal.record(ui));
    assert_eq!(h.rect(menu).expect("collapsed").size, Size::ZERO);
    h.step(|ui| modal.record(ui));
    assert_eq!(h.take_actions(), ["menu"]);
}

/// A dialog that opens over a menu with focus on its row closes the menu, and gives focus back to
/// the menu's trigger, which outlives the row it was opened from.
#[test]
fn a_dialog_over_a_menu_gives_focus_back_to_the_menus_trigger() {
    use crate::widgets::menu::Menu;
    use crate::widgets::menu::menu_item::MenuItem;

    let [trigger, row, button] = ["trigger", "row", "button"].map(WidgetId::from_hash);
    let mut h = Harness::mono(UVec2::new(400, 300));
    let scene = |ui: &mut Ui<!>, dialog: bool| {
        let shown = Button::new().id(trigger).label("menu").show(ui);
        Menu::below(&shown).show(ui, |ui| {
            MenuItem::new("Row").id(row).show(ui);
        });
        if dialog {
            Modal::new()
                .id(WidgetId::from_hash("dialog"))
                .show(ui, |ui| {
                    Button::new().id(button).label("OK").show(ui);
                });
        }
    };
    h.prime(2, |ui| scene(ui, false));
    h.key(Key::Tab);
    h.frame(|ui| scene(ui, false));
    h.key(Key::Enter);
    h.prime(2, |ui| scene(ui, false));
    assert_eq!(h.ui().focused(), Some(row), "premise: the menu has focus");

    h.prime(2, |ui| scene(ui, true));
    assert!(!Menu::is_open(h.ui(), trigger));
    assert_eq!(h.ui().focused(), Some(button), "the dialog takes focus");
    h.prime(2, |ui| scene(ui, false));
    assert_eq!(h.ui().focused(), Some(trigger));
}
