//! Scroll and zoom: a list, a wide board that zooms, and halves that resize.

use palantir::glam::Vec2;
use palantir::{
    Block, Button, Chrome, Commands, Configure, Panel, Scroll, SizeSpec, Sizing, SplitHalf,
    SplitSize, Splitter, Text, VAlign, WidgetId, ZoomConfig, fmt,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, knob, note, readout, tray};
use crate::style::BLUE;

const SOURCE: Source = Source {
    file: "pages/scroll.rs",
    text: include_str!("scroll.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    sought: i32,
    clicked: Option<Cell>,
    split: SplitSize,
}

/// A button of the board.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    row: u32,
    col: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    /// The item that [`Self::Reveal`] goes to.
    Sought(i32),
    Reveal,
    Click(Cell),
    /// Put the board back at its corner, at its own size.
    ResetBoard,
    Split(SplitSize),
}

impl Default for State {
    fn default() -> Self {
        Self {
            sought: 20,
            clicked: None,
            split: SplitSize::Ratio(0.4),
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit, commands: &mut Commands<Action>) {
        match edit {
            Edit::Sought(item) => self.sought = item,
            Edit::Reveal => Scroll::reveal(commands, list_id(), item_id(self.sought)),
            Edit::Click(cell) => self.clicked = Some(cell),
            Edit::ResetBoard => {
                Scroll::set_zoom(commands, board_id(), 1.0);
                Scroll::set_offset(commands, board_id(), Vec2::ZERO);
            }
            Edit::Split(split) => self.split = split,
        }
    }
}

const ITEMS: i32 = 40;

fn list_id() -> WidgetId {
    WidgetId::from_hash("showcase::scroll::list")
}

fn item_id(item: i32) -> WidgetId {
    list_id().with(item)
}

fn board_id() -> WidgetId {
    WidgetId::from_hash("showcase::scroll::board")
}

const LIST: Demo = Demo::new("A list", SOURCE, "fn list")
    .about("The button scrolls no more than it takes to bring the item into sight.");
const BOARD: Demo = Demo::new("Both ways, and closer", SOURCE, "fn board")
    .about("Pinch, or hold Ctrl or Cmd and turn the wheel: the board grows about the pointer. A click still lands on the button you see.")
    .whole(320.0);
const HALVES: Demo = Demo::new("Two halves", SOURCE, "fn halves")
    .about("Drag the line between them. At its left the items scroll sideways.")
    .whole(180.0);

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.scroll;
    LIST.show_with(ui, app, list, |ui| {
        let last = f64::from(ITEMS - 1);
        knob(ui, "Item", state.sought, 0.0..=last, "", |v| {
            Action::Scroll(Edit::Sought(v))
        });
        Button::new()
            .label("Bring it into sight")
            .show(ui)
            .on_click(ui, |_| Action::Scroll(Edit::Reveal));
    });
    BOARD.show_with(ui, app, board, |ui| {
        let zoom = fmt!(ui, "{:.2}×", Scroll::zoom(ui, board_id()));
        readout(ui, "Zoom", zoom);
        let clicked = match state.clicked {
            Some(Cell { row, col }) => fmt!(ui, "{row}, {col}"),
            None => ui.intern("none yet"),
        };
        readout(ui, "Last click", clicked);
        Button::new()
            .label("Back to the corner")
            .show(ui)
            .on_click(ui, |_| Action::Scroll(Edit::ResetBoard));
    });
    HALVES.show(ui, app, |ui| halves(ui, state));
}

fn list(ui: &mut Ui) {
    Scroll::vertical()
        .id(list_id())
        .size((Sizing::FILL, 240.0))
        .gap(4.0)
        .show(ui, |ui| {
            for item in 0..ITEMS {
                Panel::hstack()
                    .id(item_id(item))
                    .size((Sizing::FILL, 28.0))
                    .padding((12.0, 4.0))
                    .child_align(VAlign::Center)
                    .chrome(tray(ui))
                    .show(ui, |ui| {
                        Text::new(fmt!(ui, "Item {item}")).show(ui);
                    });
            }
        });
}

fn board(ui: &mut Ui) {
    Scroll::both()
        .id(board_id())
        .zoom_config(ZoomConfig::default())
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            Panel::vstack().gap(6.0).padding(16.0).show(ui, |ui| {
                for row in 0..24 {
                    Panel::hstack().id_salt(row).gap(6.0).show(ui, |ui| {
                        for col in 0..24 {
                            let label = fmt!(ui, "{row}, {col}");
                            Button::new()
                                .id_salt(col)
                                .label(label)
                                .size((72.0, 34.0))
                                .show(ui)
                                .on_click(ui, move |_| {
                                    Action::Scroll(Edit::Click(Cell { row, col }))
                                });
                        }
                    });
                }
            });
        });
}

fn halves(ui: &mut Ui, state: &State) {
    Splitter::row(state.split)
        .min_pane(120.0)
        .show(ui, |ui, half| match half {
            SplitHalf::First => {
                Scroll::horizontal()
                    .size(SizeSpec::FILL)
                    .gap(8.0)
                    .padding(16.0)
                    .show(ui, |ui| {
                        for item in 0..12 {
                            Block::new()
                                .id_salt(item)
                                .size((90.0, Sizing::FILL))
                                .chrome(Chrome::rounded(BLUE, 8.0))
                                .show(ui);
                        }
                    });
            }
            SplitHalf::Second => {
                Panel::vstack()
                    .size(SizeSpec::FILL)
                    .padding(16.0)
                    .show(ui, |ui| {
                        note(ui, "The app keeps the split, so it can save it and set it.");
                    });
            }
        })
        .on_change(ui, |split| Action::Scroll(Edit::Split(split)));
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{Harness, Scroll};

    use crate::app::{Action, Showcase};
    use crate::pages;
    use crate::pages::scroll::list_id;

    /// The button moves the list the least that shows item 20: its end, at 20 × (28 + 4) + 28 = 668
    /// px down, meets the end of the 240 px in view. Item 0, above them after that, comes back to the
    /// top.
    #[test]
    fn the_button_scrolls_no_more_than_it_takes() {
        let mut h = Harness::builder(UVec2::new(1000, 800))
            .mono()
            .actions()
            .build();
        let mut app = Showcase::open(pages::named("Scroll & zoom"), h.assets());
        h.frame_app(&mut app);
        let mut offset_after = |h: &mut Harness<Action>, item: i32| {
            app.pages.scroll.sought = item;
            h.frame_app(&mut app);
            h.click("Bring it into sight");
            h.frame_app(&mut app);
            Scroll::offset(h.window(), list_id()).y
        };
        assert_eq!(offset_after(&mut h, 20), 668.0 - 240.0);
        assert_eq!(offset_after(&mut h, 0), 0.0);
    }
}
