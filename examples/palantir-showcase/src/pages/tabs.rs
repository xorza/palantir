//! Tabs: a view that shows one page of many, and the strip alone.

use std::array;

use palantir::{
    Block, Button, Chrome, Configure, FontWeight, Panel, SizeSpec, Sizing, TabItem, TabKey,
    TabOperation, TabOverflow, TabStrip, TabbedView, Text,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, knob, note, readout};

const SOURCE: Source = Source {
    file: "pages/tabs.rs",
    text: include_str!("tabs.rs"),
};

/// The pages the view can hold. It opens on the first three.
const POOL: [&str; 6] = [
    "Color", "Geometry", "Metadata", "History", "Notes", "Export",
];
const MANY: [&str; 9] = [
    "Curves", "Levels", "Sharpen", "Denoise", "Rotate", "Crop", "Vignette", "Grain", "Export",
];

#[derive(Debug)]
pub(crate) struct State {
    pages: Vec<&'static str>,
    /// The one that shows, an index into `pages`.
    page: usize,
    tool: usize,
    width: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    /// What the view asks: to show a page, to close one, or to move one.
    Operate(TabOperation),
    Add(&'static str),
    Tool(usize),
    Width(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            pages: POOL[..3].to_vec(),
            page: 0,
            tool: 0,
            width: 340.0,
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit) {
        match edit {
            // The last page stays, so the view is never empty.
            Edit::Operate(TabOperation::Close(_)) if self.pages.len() == 1 => {}
            Edit::Operate(operation) => operation.apply(&mut self.page, &mut self.pages),
            Edit::Add(page) => {
                self.pages.push(page);
                self.page = self.pages.len() - 1;
            }
            Edit::Tool(tool) => self.tool = tool,
            Edit::Width(width) => self.width = width,
        }
    }
}

const VIEW: Demo = Demo::new("A view of tabs", SOURCE, "fn view")
    .about("Drag a tab to move it. The keys are the arrows, Home, End and Ctrl Tab.");
const STRIP: Demo = Demo::new("The strip alone", SOURCE, "fn strip")
    .about("Your code draws what each tab holds. Tabs that do not fit scroll, and the button at the end lists them all.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.tabs;
    VIEW.show_with(
        ui,
        app,
        |ui| view(ui, state),
        |ui| {
            let next = POOL.into_iter().find(|page| !state.pages.contains(page));
            let add = Button::new()
                .label("Add a page")
                .disabled(next.is_none())
                .show(ui);
            if let Some(page) = next {
                add.on_click(ui, move |_| Action::Tabs(Edit::Add(page)));
            }
        },
    );
    STRIP.show_with(
        ui,
        app,
        |ui| strip(ui, state),
        |ui| {
            knob(ui, "Width", state.width, 160.0..=360.0, " px", |v| {
                Action::Tabs(Edit::Width(v))
            });
            readout(ui, "Picked", MANY[state.tool]);
        },
    );
}

fn view(ui: &mut Ui, state: &State) {
    Panel::vstack().size((Sizing::FILL, 180.0)).show(ui, |ui| {
        TabbedView::new(state.page, &state.pages, |name| name)
            .closable(true)
            .show(ui, |ui, page| {
                Panel::vstack()
                    .size(SizeSpec::FILL)
                    .padding(16.0)
                    .gap(8.0)
                    .show(ui, |ui| {
                        Text::new(state.pages[page])
                            .weight(FontWeight::SEMI_BOLD)
                            .show(ui);
                        note(
                            ui,
                            "The app owns the list of pages, and the view asks it for each change.",
                        );
                    });
            })
            .response
            .on_event(ui, |operation| Action::Tabs(Edit::Operate(operation)));
    });
}

fn strip(ui: &mut Ui, state: &State) {
    let items: [TabItem; MANY.len()] =
        array::from_fn(|idx| TabItem::new(TabKey::of(idx), ui.intern(MANY[idx])));
    TabStrip::new(&items)
        .selected_idx(state.tool)
        .overflow(TabOverflow::Menu)
        .size((state.width, Sizing::HUG))
        .show(ui, |ui, chip| {
            chip.show_label(ui);
            if chip.idx % 2 == 0 {
                let dot = Chrome::rounded(chip.text.color, 3.0);
                Block::new()
                    .id(chip.id.with("dot"))
                    .size(6.0)
                    .chrome(dot)
                    .show(ui);
            }
        })
        .on_change(ui, |tool| Action::Tabs(Edit::Tool(tool)));
}

#[cfg(test)]
mod tests {
    use palantir::{TabMove, TabOperation};

    use crate::pages::tabs::{Edit, State};

    /// The view refuses the close of its last page, and carries out the rest.
    #[test]
    fn the_last_page_stays() {
        let mut state = State::default();
        state.update(Edit::Operate(TabOperation::Move(TabMove {
            from: 0,
            to: 2,
        })));
        assert_eq!(state.pages, ["Geometry", "Color", "Metadata"]);
        for _ in 0..3 {
            state.update(Edit::Operate(TabOperation::Close(0)));
        }
        assert_eq!(state.pages, ["Metadata"]);
        assert_eq!(state.page, 0);
    }
}
