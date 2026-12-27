use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widget_core::overlay_response::OverlayResponse;
use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use glam::{UVec2, Vec2};

const SURFACE: UVec2 = UVec2::new(400, 300);

fn trigger_id() -> WidgetId {
    WidgetId::from_hash("popup-trigger")
}

fn scene(ui: &mut Ui, disabled: bool) -> Option<OverlayResponse<i32>> {
    let trigger = Button::new()
        .id(trigger_id())
        .label("open")
        .disabled(disabled)
        .show(ui);
    PopupTrigger::on(&trigger).show(ui, |_| 7)
}

fn trigger_center(h: &Harness) -> Vec2 {
    h.rect(trigger_id()).expect("trigger arranged").center()
}

/// A click opens the popup; a second lands outside and is a dismissal: the body runs once more,
/// the response reports `closed()`, the next frame records nothing.
#[test]
fn a_click_toggles_and_the_body_runs_only_while_open() {
    let mut h = Harness::mono(SURFACE);
    assert_eq!(h.frame_value(|ui| scene(ui, false)).map(|r| r.inner), None);
    assert!(!PopupTrigger::is_open(h.ui(), trigger_id()));

    let at = trigger_center(&h);
    h.click(at);
    let opened = h.frame_value(|ui| scene(ui, false));
    assert_eq!(opened.map(|r| r.inner), Some(7), "the click opens it");
    assert!(PopupTrigger::is_open(h.ui(), trigger_id()));

    assert_eq!(
        h.frame_value(|ui| scene(ui, false)).map(|r| r.inner),
        Some(7),
        "it stays open"
    );

    h.click(at);
    assert!(
        h.frame_value(|ui| scene(ui, false))
            .is_some_and(|r| r.closed()),
        "a second click closes it"
    );
    assert!(!PopupTrigger::is_open(h.ui(), trigger_id()));
    assert_eq!(h.frame_value(|ui| scene(ui, false)).map(|r| r.inner), None);
}

/// A programmatic open records next frame; a disabled trigger closes an open popup without
/// running its body.
#[test]
fn open_close_and_a_disabled_trigger() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        scene(ui, false);
    });

    PopupTrigger::open(h.ui_mut(), trigger_id());
    assert_eq!(
        h.frame_value(|ui| scene(ui, false)).map(|r| r.inner),
        Some(7)
    );

    assert_eq!(
        h.frame_value(|ui| scene(ui, true)).map(|r| r.inner),
        None,
        "disabled closes it"
    );
    assert!(!PopupTrigger::is_open(h.ui(), trigger_id()));
    assert_eq!(
        h.frame_value(|ui| scene(ui, false)).map(|r| r.inner),
        None,
        "and it stays closed once enabled again",
    );

    PopupTrigger::open(h.ui_mut(), trigger_id());
    PopupTrigger::close(h.ui_mut(), trigger_id());
    assert_eq!(h.frame_value(|ui| scene(ui, false)).map(|r| r.inner), None);
}

/// A keyboard-opened popup takes focus and returns it to the trigger on Escape; a click-opened
/// one leaves focus on the trigger.
#[test]
fn a_keyboard_open_moves_focus_in_and_a_click_open_does_not() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::widgets::block::Block;

    let item = WidgetId::from_hash("popup-item");
    let record = |ui: &mut Ui| {
        let trigger = Button::new().id(trigger_id()).label("open").show(ui);
        PopupTrigger::on(&trigger).show(ui, |ui| {
            Block::new().id(item).size(20.0).focusable(true).show(ui);
        });
    };

    let mut h = Harness::mono(SURFACE);
    h.frame(record);
    h.key(Key::Tab);
    h.frame(record);
    assert_eq!(h.ui().focused(), Some(trigger_id()));
    h.key(Key::Enter);
    h.frame(record);
    assert!(PopupTrigger::is_open(h.ui(), trigger_id()));
    assert_eq!(
        h.ui().focused(),
        Some(item),
        "the keyboard's open moves focus in"
    );
    h.key(Key::Escape);
    h.frame(record);
    h.frame(record);
    assert!(!PopupTrigger::is_open(h.ui(), trigger_id()));
    assert_eq!(
        h.ui().focused(),
        Some(trigger_id()),
        "closing gives it back"
    );

    let mut h = Harness::mono(SURFACE);
    h.frame(record);
    let at = trigger_center(&h);
    h.click(at);
    h.frame(record);
    assert!(PopupTrigger::is_open(h.ui(), trigger_id()));
    h.frame(record);
    assert_eq!(
        h.ui().focused(),
        Some(trigger_id()),
        "a click's open leaves focus"
    );
    // The focus a click gave shows no ring; the key that then opens the popup makes it show.
    h.key(Key::Escape);
    h.frame(record);
    h.frame(record);
    assert!(!PopupTrigger::is_open(h.ui(), trigger_id()));
    assert_eq!(h.ui().focused(), Some(trigger_id()));
    assert!(!h.ui().is_focus_visible(), "a click shows no ring");
    h.key(Key::Enter);
    h.frame(record);
    assert_eq!(
        h.ui().focused(),
        Some(item),
        "the key's open moves focus in"
    );
    assert!(h.ui().is_focus_visible(), "and its ring shows");
}

/// A popup and a context menu on one trigger keep a row each, and a close from outside gives the
/// keys back at once: a key on the next frame reaches the main layer. A popup that merely
/// stopped recording would hold them one frame more.
#[test]
fn an_outside_close_gives_the_keys_back_and_each_kind_keeps_its_row() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::shortcut::Shortcut;
    use crate::widgets::menu::Menu;

    #[derive(Clone, Copy, Debug)]
    struct Drive {
        name: &'static str,
        open: fn(&mut Ui),
        close: fn(&mut Ui),
        is_open: fn(&Ui) -> bool,
    }
    let popup = Drive {
        name: "popup",
        open: |ui| PopupTrigger::open(ui, trigger_id()),
        close: |ui| PopupTrigger::close(ui, trigger_id()),
        is_open: |ui| PopupTrigger::is_open(ui, trigger_id()),
    };
    let menu = Drive {
        name: "menu",
        open: |ui| Menu::open_at(ui, trigger_id(), Vec2::new(200.0, 150.0)),
        close: |ui| Menu::close(ui, trigger_id()),
        is_open: |ui| Menu::is_open(ui, trigger_id()),
    };
    let x = Shortcut::key(Key::Char('x'));
    let record = |ui: &mut Ui| {
        let main_read = ui.shortcut_pressed(x);
        let trigger = Button::new().id(trigger_id()).label("open").show(ui);
        PopupTrigger::on(&trigger).show(ui, |_| ());
        Menu::context(&trigger).show(ui, |_| ());
        main_read
    };

    for (this, other) in [(popup, menu), (menu, popup)] {
        let name = this.name;
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            record(ui);
        });
        (this.open)(h.ui_mut());
        h.frame(|ui| {
            record(ui);
        });
        assert!((this.is_open)(h.ui()), "{name}: open");
        assert!(
            !(other.is_open)(h.ui()),
            "{name}: the other kind's row stays closed"
        );

        h.key(Key::Char('x'));
        assert!(
            !h.frame_value(record),
            "{name}: premise, the open overlay holds the keys"
        );

        (this.close)(h.ui_mut());
        assert!(!(this.is_open)(h.ui()), "{name}: closed");
        h.key(Key::Char('x'));
        assert!(
            h.frame_value(record),
            "{name}: the next key reaches the main layer"
        );
    }
}

/// A `close` from inside the body stands, on the frame the popup opens and on a later one: it reads
/// closed at once, and the keys it held reach `Main` on the next frame. The body reads it open
/// while it runs, its opening frame included.
#[test]
fn a_close_from_the_body_stands() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::shortcut::Shortcut;
    use crate::widgets::menu::Menu;

    #[derive(Clone, Copy, Debug)]
    enum Kind {
        Popup,
        Menu,
    }
    /// The frame the body closes on: one a click opens on, which records twice, one a call opens
    /// on, which records once, and one after the opening.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Case {
        Click,
        Program,
        Steady,
    }
    let id = trigger_id();
    let x = Shortcut::key(Key::Char('x'));
    for kind in [Kind::Popup, Kind::Menu] {
        let is_open = move |ui: &Ui| match kind {
            Kind::Popup => PopupTrigger::is_open(ui, id),
            Kind::Menu => Menu::is_open(ui, id),
        };
        // Whether `Main` read `x`, and whether the body read the popup open.
        let record = |ui: &mut Ui, close: bool| {
            let main_read = ui.shortcut_pressed(x);
            let trigger = Button::new().id(id).label("open").show(ui);
            let body = |ui: &mut Ui| {
                let open = is_open(ui);
                match kind {
                    Kind::Popup if close => PopupTrigger::close(ui, id),
                    Kind::Menu if close => Menu::close(ui, id),
                    Kind::Popup | Kind::Menu => {}
                }
                open
            };
            let shown = match kind {
                Kind::Popup => PopupTrigger::on(&trigger).show(ui, body),
                Kind::Menu => Menu::below(&trigger).show(ui, body),
            };
            (main_read, shown.map(|shown| shown.inner))
        };
        for case in [Case::Click, Case::Program, Case::Steady] {
            let label = format!("{kind:?}, {case:?}");
            let mut h = Harness::mono(SURFACE);
            h.frame(|ui| {
                record(ui, false);
            });
            match (case, kind) {
                (Case::Program, Kind::Popup) => PopupTrigger::open(h.ui_mut(), id),
                (Case::Program, Kind::Menu) => Menu::open(h.ui_mut(), id),
                (Case::Click | Case::Steady, _) => {
                    h.click(id);
                }
            }
            if case == Case::Steady {
                h.prime(2, |ui| {
                    record(ui, false);
                });
                h.key(Key::Char('x'));
                let held = h.frame_value(|ui| record(ui, false));
                assert_eq!(held, (false, Some(true)), "{label}: premise");
            }
            let closing = h.frame_value(|ui| record(ui, true));
            assert_eq!(closing, (false, Some(true)), "{label}: reads open");
            assert!(!is_open(h.ui()), "{label}");
            h.key(Key::Char('x'));
            let after = h.frame_value(|ui| record(ui, false));
            assert_eq!(after, (true, None), "{label}: the frame after");
        }
    }
}

/// `Menu::open_at` from a clicked row moves the menu there, though the row's click closes it.
#[test]
fn a_menu_reopened_by_its_own_row_stands() {
    use crate::widgets::menu::Menu;
    use crate::widgets::menu::menu_item::MenuItem;

    let id = trigger_id();
    let row = WidgetId::from_hash("move-row");
    let point = Vec2::new(100.0, 150.0);
    let mut h = Harness::mono(SURFACE);
    let record = |ui: &mut Ui| {
        let trigger = Button::new().id(id).label("open").show(ui);
        Menu::below(&trigger).show(ui, |ui| {
            if MenuItem::new("Move").id(row).show(ui).clicked() {
                Menu::open_at(ui, id, point);
            }
        });
    };
    h.frame(record);
    h.click(id);
    h.prime(2, record);
    let below = h.rect(Menu::menu_id(id)).expect("premise: open").min;
    assert_ne!(below, point);
    h.click(row);
    for frame in 0..3 {
        h.frame(record);
        let menu = h.rect(Menu::menu_id(id)).map(|rect| rect.min);
        assert_eq!(menu, Some(point), "frame {frame}");
    }

    // By the keyboard, the frame that reopens it is the last before the next key: the menu still
    // holds the keys, and the first Escape closes it.
    let mut h = Harness::mono(SURFACE);
    h.prime(2, record);
    h.key(Key::Tab);
    h.frame(record);
    h.key(Key::Enter);
    h.prime(2, record);
    assert_eq!(h.ui().focused(), Some(row), "premise: on its row");
    h.key(Key::Enter);
    h.frame(record);
    let menu = h.rect(Menu::menu_id(id)).map(|rect| rect.min);
    assert_eq!(menu, Some(point), "premise: reopened");
    h.key(Key::Escape);
    h.frame(record);
    assert!(!Menu::is_open(h.ui(), id));
}

/// An overlay hangs from where its trigger is in the frame's own layout: a trigger at the right edge
/// of a surface that narrows from 400 to 300 holds the popup where a fresh window of 300 puts it, in
/// a second pass. A trigger that stands still takes one, and a popup open before its trigger has a
/// rect shows in that frame.
#[test]
fn a_popup_follows_its_trigger_in_the_frame_that_moves_it() {
    let body = WidgetId::from_hash("popup-body");
    let scene = |ui: &mut Ui| {
        Panel::hstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
            Block::new().auto_id().size((Sizing::FILL, 10.0)).show(ui);
            let trigger = Button::new().id(trigger_id()).size((40.0, 20.0)).show(ui);
            PopupTrigger::on(&trigger).show(ui, |ui| {
                Block::new().id(body).size((30.0, 30.0)).show(ui);
            });
        });
    };
    let passes = |h: &mut Harness| {
        let mut passes = 0;
        let report = h.step(|ui| {
            passes += 1;
            scene(ui);
        });
        assert!(!report.repaint_requested);
        passes
    };
    let narrow = UVec2::new(300, 300);
    let mut fresh = Harness::mono(narrow);
    PopupTrigger::open(fresh.ui_mut(), trigger_id());
    assert_eq!(passes(&mut fresh), 2, "the trigger got its first rect");
    let want = fresh.rect(body).expect("the popup shows at once");
    assert_eq!(passes(&mut fresh), 1);
    assert_eq!(fresh.rect(body), Some(want));

    let mut h = Harness::mono(SURFACE);
    passes(&mut h);
    PopupTrigger::open(h.ui_mut(), trigger_id());
    assert_eq!(passes(&mut h), 1);
    assert_eq!(h.rect(body).unwrap().min.x, want.min.x + 100.0);
    h.resize(narrow);
    assert_eq!(passes(&mut h), 2);
    assert_eq!(h.rect(body), Some(want));
}

/// A trigger whose rect no layout gives, here a copy an app moved, asks for no pass.
#[test]
fn a_trigger_rect_of_the_apps_own_asks_for_no_pass() {
    let mut h = Harness::mono(SURFACE);
    let mut passes = 0;
    let mut scene = |ui: &mut Ui| {
        passes += 1;
        let mut trigger = Button::new().id(trigger_id()).size((40.0, 20.0)).show(ui);
        trigger.rect = Some(Rect::new(200.0, 100.0, 10.0, 10.0));
        PopupTrigger::on(&trigger).show(ui, |ui| {
            Block::new().auto_id().size((30.0, 30.0)).show(ui);
        });
    };
    h.frame(&mut scene);
    PopupTrigger::open(h.ui_mut(), trigger_id());
    for _ in 0..3 {
        assert!(!h.step(&mut scene).repaint_requested);
    }
    assert_eq!(passes, 4);
}
