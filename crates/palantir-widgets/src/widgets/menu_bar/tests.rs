use super::*;
use crate::tests_kit::harness_kit::{self, HarnessKit as _};
use glam::UVec2;

use crate::theme::Theme;
use crate::widgets::menu::menu_item::MenuItem;
use palantir_core::{
    ColorScheme, Engagement, InputEvent, KeyText, Palette, PressState, Reduction, Reductions, Size,
    Spacing,
};
use palantir_host::Harness;

type Ui = palantir_core::Ui<&'static str>;
type Rig = Harness<&'static str>;

const SURFACE: UVec2 = UVec2::new(600, 400);
const MENUS: [(&str, [&str; 2]); 3] = [
    ("File", ["New", "Quit"]),
    ("Edit", ["Undo", "Redo"]),
    ("View", ["Zoom", "Fit"]),
];

const BAR: WidgetId = WidgetId::named("bar");

fn title(idx: u16) -> WidgetId {
    MenuBar::title_id(BAR, MENUS[usize::from(idx)].0)
}

/// The three menus of [`MENUS`], each row giving its label.
fn build(ui: &mut Ui) {
    build_first(ui, MENUS.len());
}

/// The first `count` menus of [`MENUS`].
fn build_first(ui: &mut Ui, count: usize) {
    build_some(ui, &[0, 1, 2][..count]);
}

/// The menus of [`MENUS`] at `idxs`.
fn build_some(ui: &mut Ui, idxs: &[usize]) {
    MenuBar::new().id(BAR).show(ui, |menus| {
        for (label, rows) in idxs.iter().map(|&idx| MENUS[idx]) {
            menus.menu(label, |ui| {
                for row in rows {
                    MenuItem::new(row)
                        .id_salt(row)
                        .show(ui)
                        .on_click(ui, move |_| row);
                }
            });
        }
    });
}

fn frame(h: &mut Rig) {
    h.frame(build);
}

fn open(h: &Rig) -> Option<u16> {
    let open = h.state::<MenuBarRow>(BAR)?.open?;
    (0..MENUS.len() as u16).find(|&idx| title(idx) == open.title)
}

fn recorded(h: &Rig, idx: u16) -> bool {
    h.rect(Menu::menu_id(title(idx))).is_some()
}

/// One click opens a title's menu, one on another title moves to its menu, and one on the open
/// title closes it.
#[test]
fn a_click_opens_switches_and_closes() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    assert_eq!(open(&h), None);

    h.click(title(0));
    frame(&mut h);
    assert_eq!(open(&h), Some(0), "a click opens File");
    assert!(recorded(&h, 0));

    // The open menu's barrier lies over the titles, so aim by position.
    h.click(h.center(title(2)));
    frame(&mut h);
    assert_eq!(open(&h), Some(2), "one click on View moves to it");
    assert!(
        recorded(&h, 2) && !recorded(&h, 0),
        "only View's menu records"
    );

    h.click(h.center(title(2)));
    frame(&mut h);
    assert_eq!(open(&h), None, "a click on the open title closes it");
}

/// While a menu is open, moving onto another title opens that menu in the same frame; with none
/// open, a move opens nothing.
#[test]
fn a_move_onto_a_title_switches_only_while_a_menu_is_open() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.hover(title(1));
    frame(&mut h);
    assert_eq!(open(&h), None, "a hover opens nothing");

    h.click(title(0));
    frame(&mut h);
    h.hover(h.center(title(1)));
    frame(&mut h);
    assert_eq!(open(&h), Some(1));
    assert!(
        recorded(&h, 1) && !recorded(&h, 0),
        "Edit's menu records at once"
    );
    h.hover(h.center(title(2)));
    frame(&mut h);
    assert_eq!(open(&h), Some(2));
}

/// How the bar's open menu gives way to Edit's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Handover {
    Hover,
    Click,
    Drag,
    Open,
}

/// Focus goes along when the open menu gives way to another, from a row the keyboard focused and
/// from the title a click did, so it never returns to the old title and reopens its menu.
#[test]
fn focus_follows_the_open_menu() {
    for by_keyboard in [false, true] {
        for handover in [
            Handover::Hover,
            Handover::Click,
            Handover::Drag,
            Handover::Open,
        ] {
            let label = format!("{handover:?}, keyboard {by_keyboard}");
            let mut h = harness_kit::acting(SURFACE);
            h.prime(2, build);
            h.hover(Vec2::new(500.0, 300.0));
            if by_keyboard {
                h.key(Key::Tab);
                frame(&mut h);
                h.key(Key::Enter);
            } else {
                h.click(title(0));
            }
            frame(&mut h);
            frame(&mut h);
            assert_eq!(open(&h), Some(0), "{label}: premise");
            let edit = h.center(title(1));
            match handover {
                Handover::Hover => {
                    h.hover(edit);
                }
                Handover::Click => {
                    h.click(edit);
                }
                Handover::Drag => {
                    h.press(Vec2::new(500.0, 300.0), PointerButton::Left);
                    frame(&mut h);
                    h.hover(edit);
                    frame(&mut h);
                    h.release(PointerButton::Left);
                }
                Handover::Open => h.command(|commands| MenuBar::open(commands, BAR, "Edit")),
            }
            for _ in 0..3 {
                frame(&mut h);
                assert_eq!(open(&h), Some(1), "{label}: Edit stays open");
            }
            let focus = h.window().focused();
            // With the ring showing, the new menu takes focus from its title.
            if h.window().is_focus_visible() {
                assert!(
                    h.window().is_focus_within(Menu::menu_id(title(1))),
                    "{label}"
                );
            } else {
                assert_eq!(focus, Some(title(1)), "{label}");
            }
            h.key(Key::Escape);
            frame(&mut h);
            frame(&mut h);
            assert_eq!(open(&h), None, "{label}: Escape");
            assert_eq!(h.window().focused(), Some(title(1)), "{label}: Escape");
        }
    }
}

/// `MenuBar::open` of a label the bar does not show leaves the focus where it is.
#[test]
fn opening_a_missing_menu_moves_no_focus() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.click(title(0));
    frame(&mut h);
    h.command(|commands| MenuBar::open(commands, BAR, "Help"));
    assert_eq!(h.window().focused(), Some(title(0)));
}

/// A menu the keyboard opens under a resting pointer stays open: only a move switches it.
#[test]
fn a_resting_pointer_over_another_title_does_not_switch() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.hover(title(1));
    frame(&mut h);
    h.focus(title(0));
    frame(&mut h);
    h.key(Key::Enter);
    frame(&mut h);
    assert_eq!(open(&h), Some(0), "Enter opens the focused title's menu");
    h.prime(2, build);
    assert_eq!(open(&h), Some(0), "the pointer did not move");
}

/// Right and Left move to the neighboring menu, wrapping: from File, Left reaches View. They do
/// from a focused title and from a row the keyboard focused in the open menu, which the next
/// menu's first row then takes.
#[test]
fn the_arrows_move_between_menus_and_wrap() {
    for opened_by in ["click", "keyboard"] {
        let mut h = harness_kit::acting(SURFACE);
        h.prime(2, build);
        if opened_by == "click" {
            h.click(title(0));
        } else {
            // Tab reaches the first title, so the menu takes focus.
            h.key(Key::Tab);
            frame(&mut h);
            assert_eq!(h.window().focused(), Some(title(0)));
            h.key(Key::Enter);
        }
        frame(&mut h);
        frame(&mut h);
        assert_eq!(open(&h), Some(0), "{opened_by}");
        let in_menu = h.window().focused().is_some_and(|focus| focus != title(0));
        assert_eq!(
            in_menu,
            opened_by == "keyboard",
            "{opened_by}: where focus is"
        );
        for (key, want) in [
            (Key::ArrowRight, 1),
            (Key::ArrowRight, 2),
            (Key::ArrowRight, 0),
            (Key::ArrowLeft, 2),
        ] {
            // One frame: its second pass records the next menu without a later frame.
            h.key(key);
            frame(&mut h);
            assert_eq!(open(&h), Some(want), "{opened_by} {key:?}");
            assert!(recorded(&h, want), "{opened_by} {key:?}: its menu records");
            if opened_by == "keyboard" {
                assert!(
                    h.window().is_focus_within(Menu::menu_id(title(want))),
                    "{opened_by} {key:?}: the menu's row takes focus"
                );
            }
        }
    }
}

/// Enter held on a title opens its menu and picks nothing: its repeats reach the first row, which
/// they do not activate.
#[test]
fn a_held_enter_opens_a_menu_and_picks_nothing() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.key(Key::Tab);
    frame(&mut h);
    h.key_down(Key::Enter);
    frame(&mut h);
    for _ in 0..2 {
        h.on_input(InputEvent::KeyDown {
            key: Key::Enter,
            repeat: true,
            physical: Key::Enter,
            text: KeyText::EMPTY,
        });
        frame(&mut h);
    }
    assert_eq!(open(&h), Some(0), "the menu stays open");
    assert_eq!(h.take_actions(), [""; 0]);
    assert!(
        h.window().is_focus_within(Menu::menu_id(title(0))),
        "premise"
    );
    h.key_up(Key::Enter);
    h.key(Key::Enter);
    frame(&mut h);
    assert_eq!(h.take_actions(), ["New"], "a press of its own picks");
}

/// On a focused title, Down opens its menu on the first row and Up on the last, as the APG
/// menubar does: "Quit", where Up lands, sits below "New", where Down lands.
#[test]
fn down_and_up_open_a_title_on_its_first_and_last_row() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.key(Key::Tab);
    frame(&mut h);
    assert_eq!(h.window().focused(), Some(title(0)));
    let mut landed = Vec::new();
    for key in [Key::ArrowDown, Key::ArrowUp] {
        h.key(key);
        frame(&mut h);
        frame(&mut h);
        assert_eq!(open(&h), Some(0), "{key:?} opens the menu");
        let row = h.window().focused().expect("a row takes focus");
        assert!(
            h.window().is_focus_within(Menu::menu_id(title(0))),
            "{key:?}: focus is in the menu"
        );
        landed.push(h.rect(row).expect("the row is arranged").min.y);
        h.key(Key::Escape);
        frame(&mut h);
        frame(&mut h);
        assert_eq!(open(&h), None, "{key:?}: Escape closes");
        assert_eq!(
            h.window().focused(),
            Some(title(0)),
            "{key:?}: focus returns"
        );
    }
    assert!(landed[1] > landed[0], "Up lands below Down: {landed:?}");
}

/// A picked row reports and closes the menu; Esc and a click outside close it too.
#[test]
fn a_pick_escape_or_an_outside_click_closes_the_menu() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.click(title(1));
    frame(&mut h);
    let mut listed = Vec::new();
    h.shown().inspect(&mut listed);
    let redo = listed
        .iter()
        .find(|widget| widget.text == "Redo")
        .expect("Edit's menu shows Redo")
        .id;
    h.click(redo);
    frame(&mut h);
    assert_eq!(h.take_actions(), ["Redo"]);
    assert_eq!(open(&h), None, "a pick closes the menu");

    for how in ["escape", "outside"] {
        h.click(title(1));
        frame(&mut h);
        assert_eq!(open(&h), Some(1), "{how}");
        match how {
            "escape" => h.key(Key::Escape),
            _ => h.click(Vec2::new(500.0, 350.0)),
        };
        frame(&mut h);
        assert_eq!(open(&h), None, "{how} closes the menu");
    }
}

/// A menu whose title the bar stops recording closes with it.
#[test]
fn a_menu_the_bar_drops_closes() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.click(title(2));
    frame(&mut h);
    assert_eq!(open(&h), Some(2));
    h.frame(|ui| {
        build_first(ui, 2);
    });
    assert_eq!(open(&h), None, "View's title is gone");
}

/// A title is keyed by its label, not its place: with File dropped before it, View keeps its open
/// menu.
#[test]
fn a_menu_dropped_before_the_open_one_leaves_it_open() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    h.click(title(2));
    frame(&mut h);
    assert_eq!(open(&h), Some(2));
    h.frame(|ui| {
        build_some(ui, &[1, 2]);
    });
    assert_eq!(open(&h), Some(2), "View stays open");
    assert!(recorded(&h, 2));
    h.key(Key::ArrowRight);
    h.frame(|ui| {
        build_some(ui, &[1, 2]);
    });
    assert_eq!(
        open(&h),
        Some(1),
        "Right from View wraps to Edit, past the dropped File"
    );
}

/// The open title wears the hovered look of a closed one whatever the pointer does; a closed
/// title picks from its unselected pack by state.
#[test]
fn the_open_title_wears_the_open_look() {
    let theme = Theme::stock(ColorScheme::Dark).widgets.menu_bar.title;
    let hovered = &theme.unselected.hovered;
    let mut pressed = Response::idle(WidgetId::from_hash("probe"));
    pressed.pointer_over = true;
    pressed.left = PressState::Held;
    assert!(pressed.is_pressed(), "premise");
    let mut disabled = Response::idle(WidgetId::from_hash("probe"));
    disabled.disabled = true;
    for (label, state) in [
        ("rest", Response::idle(WidgetId::from_hash("probe"))),
        ("pressed", pressed),
        ("disabled", disabled),
    ] {
        assert_eq!(
            theme.selected.pick(&state, Engagement::Pressed),
            hovered,
            "{label}"
        );
    }
    let rest = Response::idle(WidgetId::from_hash("probe"));
    assert_eq!(
        theme.unselected.pick(&rest, Engagement::Pressed),
        &theme.unselected.normal
    );
    assert_ne!(hovered, &theme.unselected.normal);
}

/// Unset, the bar spans its parent on the theme's band, its first title inset by the band's
/// padding: on the 600 px surface, x = 0 to 600, the first title at `bar_padding.left`.
#[test]
fn the_bar_spans_its_parent_on_the_band() {
    let mut h = harness_kit::acting(SURFACE);
    frame(&mut h);
    let theme = harness_kit::theme().widgets.menu_bar;
    let band = h.rect(BAR).expect("the bar arranged");
    assert_eq!((band.min.x, band.size.w), (0.0, 600.0));
    let first = h.rect(title(0)).expect("the first title arranged");
    let [left, top, ..] = theme.bar_padding.to_array();
    assert_eq!((first.min.x, first.min.y), (left, top));
    let fill = h.face(BAR).expect("the bar paints its band").fill;
    assert_eq!(fill, Palette::DARK.surround.to_srgba8());
}

/// `menu_style` restyles the menus the titles drop: a padding 9 px wider on each edge makes the
/// open menu 2 × 9 taller than the theme's.
#[test]
fn menu_style_restyles_the_menus() {
    let height = |styled: bool| {
        let mut menu = Theme::stock(ColorScheme::Dark).widgets.menu;
        menu.padding = menu.padding + Spacing::all(9.0);
        let mut scene = |ui: &mut palantir_core::Ui<!>| {
            MenuBar::new()
                .id(BAR)
                .menu_style(styled.then_some(&menu))
                .show(ui, |menus| {
                    menus.menu("File", |ui| {
                        MenuItem::new("New").show(ui);
                    });
                });
        };
        let mut h = harness_kit::mono(SURFACE);
        h.frame(&mut scene);
        let at = h.center(title(0));
        h.click(at);
        h.frame(&mut scene);
        h.rect(Menu::menu_id(title(0)))
            .expect("the menu is open")
            .size
            .h
    };
    assert_eq!(height(true) - height(false), 2.0 * 9.0);
}

/// `open`, `close` and `is_open` drive the bar from outside: `open` moves the bar's one open menu
/// by label, a label the bar does not show opens nothing, and `close` closes it.
#[test]
fn open_close_and_is_open_drive_the_bar_from_outside() {
    let mut h = harness_kit::acting(SURFACE);
    h.prime(2, build);
    assert!(!MenuBar::is_open(h.window(), BAR));
    h.command(|commands| MenuBar::open(commands, BAR, "Edit"));
    frame(&mut h);
    assert_eq!(open(&h), Some(1));
    assert!(recorded(&h, 1) && MenuBar::is_open(h.window(), BAR));
    h.command(|commands| MenuBar::open(commands, BAR, "View"));
    frame(&mut h);
    assert_eq!(open(&h), Some(2));
    assert!(!recorded(&h, 1) && recorded(&h, 2));
    h.command(|commands| MenuBar::close(commands, BAR));
    frame(&mut h);
    assert_eq!(open(&h), None);
    assert!(!recorded(&h, 2) && !MenuBar::is_open(h.window(), BAR));
    h.command(|commands| MenuBar::open(commands, BAR, "Help"));
    frame(&mut h);
    assert_eq!(open(&h), None, "a label the bar does not show");
}

/// The title a click left the focus on does not claim the menu another way opens: with the focus
/// still on File, `open` of View shows View's, and `open` of a label the bar does not show closes
/// the one open and shows none.
#[test]
fn a_focus_that_rests_on_a_title_opens_no_menu() {
    for (label, escape, want) in [("View", true, Some(2)), ("Help", false, None)] {
        let mut h = harness_kit::acting(SURFACE);
        h.prime(2, build);
        h.click(title(0));
        frame(&mut h);
        assert_eq!(open(&h), Some(0), "premise");
        if escape {
            h.key(Key::Escape);
            frame(&mut h);
            frame(&mut h);
        }
        assert_eq!(h.window().focused(), Some(title(0)), "premise");
        h.command(|commands| MenuBar::open(commands, BAR, label));
        for _ in 0..2 {
            frame(&mut h);
            assert_eq!(open(&h), want, "{label}");
        }
    }
}

/// A modal that opens with no press closes the open menu in its own frame, before the title
/// records: the bar holds no open menu, and the title paints the closed look. A modal recorded
/// after the bar takes two passes for it, one recorded ahead of the bar takes one.
#[test]
fn an_opening_modal_closes_the_menu_and_its_open_look_in_its_frame() {
    use crate::widgets::modal::Modal;

    let title_fill = |h: &Rig| h.face(title(1)).map(|face| face.fill);
    for (modal_first, want_passes) in [(false, 2), (true, 1)] {
        // Reduced motion snaps the title's look, so each frame paints the look its state picks.
        let mut h = harness_kit::acting(SURFACE);
        h.set_system_reductions(Reductions {
            motion: Reduction::Reduced,
            ..Reductions::NONE
        });
        h.prime(2, build);
        let closed = title_fill(&h);
        h.command(|commands| MenuBar::open(commands, BAR, "Edit"));
        frame(&mut h);
        assert!(recorded(&h, 1));
        assert_ne!(title_fill(&h), closed, "the open look");

        let mut passes = 0;
        h.frame(|ui| {
            passes += 1;
            if modal_first {
                Modal::new().id_salt("modal").show(ui, |_| {});
            }
            build(ui);
            if !modal_first {
                Modal::new().id_salt("modal").show(ui, |_| {});
            }
        });
        assert_eq!(passes, want_passes, "modal first: {modal_first}");
        assert_eq!(open(&h), None);
        let menu = h.rect(Menu::menu_id(title(1))).expect("recorded collapsed");
        assert_eq!(menu.size, Size::ZERO, "gone from the frame's last pass");
        assert_eq!(title_fill(&h), closed, "the closed look");
    }
}

/// The titles track the pointer only where it is over the open menu's barrier: a dialog the menu
/// opened lies over them, so a move onto a title below it leaves the menu, and the dialog with it.
#[test]
fn a_title_under_a_dialog_the_menu_opened_switches_nothing() {
    use crate::widgets::modal::Modal;

    let dialog = WidgetId::from_hash("dialog");
    let record = |ui: &mut Ui, shows: bool| {
        MenuBar::new().id(BAR).show(ui, |menus| {
            for (label, _) in MENUS {
                menus.menu(label, |ui| {
                    if shows && label == MENUS[0].0 {
                        Modal::new().id(dialog).show(ui, |_| {});
                    }
                });
            }
        });
    };
    for shows in [true, false] {
        let mut h = harness_kit::acting(SURFACE);
        h.prime(2, |ui| record(ui, shows));
        h.click(title(0));
        h.prime(2, |ui| record(ui, shows));
        assert_eq!(open(&h), Some(0), "premise: File is open");
        let edit = h.center(title(1));
        for step in 0..2_u8 {
            h.hover(edit + Vec2::new(f32::from(step), 0.0));
            h.prime(2, |ui| record(ui, shows));
        }
        assert_eq!(open(&h), Some(u16::from(!shows)), "a dialog {shows}");
        assert_eq!(h.rect(dialog).is_some(), shows);
    }
}

/// Left and Right in a bar of one title go nowhere: focus stays on the row it is on, and Escape in
/// the next frame closes the menu.
#[test]
fn an_arrow_in_a_bar_of_one_title_keeps_focus_in_its_menu() {
    for arrow in [Key::ArrowLeft, Key::ArrowRight] {
        let mut h = harness_kit::acting(SURFACE);
        let frame = |h: &mut Rig| {
            h.frame(|ui| {
                build_first(ui, 1);
            });
        };
        frame(&mut h);
        h.key(Key::Tab);
        frame(&mut h);
        h.key(Key::Enter);
        frame(&mut h);
        frame(&mut h);
        let row = h.window().focused();
        assert!(
            h.window().is_focus_within(Menu::menu_id(title(0))),
            "premise"
        );
        h.key(arrow);
        frame(&mut h);
        assert_eq!(h.window().focused(), row, "{arrow:?}");
        assert_eq!(open(&h), Some(0), "{arrow:?}");
        h.key(Key::Escape);
        frame(&mut h);
        assert_eq!(open(&h), None, "{arrow:?}");
    }
}

/// The bar answers what its own record says, in the frame it is disabled and in the one it is enabled
/// again, as every widget does.
#[test]
fn the_bar_answers_for_the_frame_it_is_recorded_in() {
    let mut h = harness_kit::mono(SURFACE);
    for disabled in [false, true, true, false] {
        h.frame(|ui| {
            let bar = MenuBar::new().disabled(disabled).show(ui, |_| {});
            assert_eq!(bar.disabled, disabled);
        });
    }
}

/// In a bar taller than its titles they stand in the middle of what the padding leaves.
#[test]
fn a_taller_bar_centers_its_titles() {
    let mut h = harness_kit::acting(SURFACE);
    h.frame(|ui: &mut Ui| {
        let bar = MenuBar::new().id(BAR).size((Sizing::FILL, 60.0));
        bar.padding(Spacing::new(0.0, 10.0, 0.0, 4.0))
            .show(ui, |menus| {
                menus.menu(MENUS[0].0, |_| {});
            });
    });
    let first = h.rect(title(0)).expect("the title arranged");
    assert!(first.size.h < 46.0);
    assert_eq!(first.min.y, 10.0 + (46.0 - first.size.h) / 2.0);
}
