//! The two tab widgets: a page view bound to an index, and the strip on its own with content of
//! the app's, close buttons and overflow.

use palantir::{
    Block, Button, Chrome, Configure, Corners, Panel, SizeSpec, Sizing, TabChip, TabItem, TabKey,
    TabOperation, TabOverflow, TabStrip, TabbedView, Text, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

/// The pages the view may hold; it opens on the first three, and "+" adds the next missing.
const POOL: [&str; 6] = [
    "Color", "Geometry", "Metadata", "History", "Notes", "Export",
];

const MANY: [&str; 9] = [
    "curves", "levels", "sharpen", "denoise", "rotate", "crop", "vignette", "grain", "export",
];

#[derive(Clone, Copy, Debug)]
enum Edit {
    Added(&'static str),
    Closed(&'static str),
    Moved { page: &'static str, to: usize },
}

#[derive(Debug)]
struct State {
    page: usize,
    /// The view's pages, in their order, which a close, a drag and "+" change.
    pages: Vec<&'static str>,
    last: Option<Edit>,
    picked: usize,
    overflowing: usize,
    /// Chips the strip demo has closed, so a close reads as a real removal.
    open: Vec<u64>,
    /// The frame's chips, rebuilt every frame since labels are interned per frame, into this
    /// buffer to keep its capacity.
    items: Vec<TabItem>,
}

impl State {
    /// Do as the view asks with the page list; the last page stays, so the view is never empty.
    fn operate(&mut self, operation: TabOperation) {
        let edit = match operation {
            TabOperation::Activate(_) => None,
            TabOperation::Close(_) if self.pages.len() == 1 => return,
            TabOperation::Close(idx) => Some(Edit::Closed(self.pages[idx])),
            TabOperation::Move(moved) => Some(Edit::Moved {
                page: self.pages[moved.from],
                to: moved.landing(),
            }),
        };
        self.last = edit.or(self.last);
        operation.apply(&mut self.page, &mut self.pages);
    }

    /// Do as the strip asks with its chips, of which the last stays.
    fn operate_layers(&mut self, operation: TabOperation) {
        if matches!(operation, TabOperation::Close(_)) && self.open.len() == 1 {
            return;
        }
        operation.apply(&mut self.picked, &mut self.open);
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            page: 0,
            pages: POOL[..3].to_vec(),
            last: None,
            picked: 1,
            overflowing: 0,
            open: (0..4).collect(),
            items: Vec::with_capacity(MANY.len()),
        }
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    app.with_page::<State, _>(|_, s| {
        Section::new("Tabbed view")
            .apis(&[api!(type TabbedView)])
            .show(ui, k, |ui| {
                scaffold::note(
                    ui,
                    k,
                    "A strip over a content area. Click a chip, or focus the strip and move with the \
                     arrow keys, Home and End. Drag a chip to reorder, close one with its button; \
                     the view names each of them, and the page applies it to its own list.",
                );
                Panel::vstack()
                    .size((Sizing::FILL, Sizing::fixed(180.0)))
                    .padding(M.space.md)
                    .chrome(k.t.card())
                    .show(ui, |ui| tabbed_view(ui, k, s));
                scaffold::row(ui, |ui| {
                    let next = POOL.into_iter().find(|page| !s.pages.contains(page));
                    let add = Button::new()
                        .label("+ Add page")
                        .disabled(next.is_none())
                        .show(ui);
                    if let Some(page) = next {
                        add.on_click(ui, move |_| {
                            Action::page(move |s: &mut State| {
                                s.pages.push(page);
                                s.page = s.pages.len() - 1;
                                s.last = Some(Edit::Added(page));
                            })
                        });
                    }
                    let last = match s.last {
                        None => ui.intern("—"),
                        Some(Edit::Added(page)) => fmt!(ui, "added {page}"),
                        Some(Edit::Closed(page)) => fmt!(ui, "closed {page}"),
                        Some(Edit::Moved { page, to }) => fmt!(ui, "moved {page} to slot {to}"),
                    };
                    scaffold::readout(ui, k, "last edit", last);
                });
            });

        Section::new("The strip alone")
            .apis(&[api!(TabStrip::new), api!(TabChip::show_label)])
            .show(ui, k, |ui| {
                scaffold::note(
                    ui,
                    k,
                    "TabStrip draws each chip's frame and close button, and the app records what \
                     the chip shows: here the label and, on the even layers, a dot in the \
                     chip's ink. Close a chip with its button.",
                );
                strip_demo(ui, k, s);
            });

        Section::new("Overflow")
            .apis(&[api!(TabOverflow::Menu)])
            .show(ui, k, |ui| {
                scaffold::note(
                    ui,
                    k,
                    "More chips than room. They pan under the wheel, and the trailing button lists \
                 every tab so one that scrolled out is still reachable.",
                );
                Panel::vstack()
                    .size((Sizing::fixed(320.0), Sizing::HUG))
                    .padding(M.space.md)
                    .chrome(k.t.card())
                    .show(ui, |ui| {
                        s.items.clear();
                        for (i, label) in MANY.iter().enumerate() {
                            s.items.push(TabItem::new(TabKey::of(i), ui.intern(*label)));
                        }
                        TabStrip::new(&s.items)
                            .selected_idx(s.overflowing)
                            .overflow(TabOverflow::Menu)
                            .show(ui, |ui, chip| chip.show_label(ui))
                            .on_activate(ui, |i| {
                                Action::set(|s: &mut State| &mut s.overflowing, i)
                            });
                    });
                scaffold::readout(ui, k, "showing", MANY[s.overflowing]);
            });
    });
}

fn strip_demo(ui: &mut Ui, k: Kit, s: &mut State) {
    scaffold::well(ui, k, |ui| {
        s.items.clear();
        for &key in &s.open {
            s.items.push(TabItem {
                closable: true,
                ..TabItem::new(TabKey::of(key), fmt!(ui, "layer {key}"))
            });
        }
        let open = &s.open;
        TabStrip::new(&s.items)
            .selected_idx(s.picked)
            .show(ui, |ui, chip| layer_chip(ui, chip, open[chip.idx]))
            .on_operation(ui, |operation| {
                Action::page(move |s: &mut State| s.operate_layers(operation))
            });
    });
    let line = fmt!(ui, "{} open, slot {} selected", s.open.len(), s.picked);
    scaffold::readout(ui, k, "chips", line);
}

fn layer_chip(ui: &mut Ui, chip: &TabChip, layer: u64) {
    chip.show_label(ui);
    if layer.is_multiple_of(2) {
        Block::new()
            .id(chip.id.with("dot"))
            .size((Sizing::fixed(6.0), Sizing::fixed(6.0)))
            .chrome(Chrome::rounded(chip.text.color, Corners::all(3.0)))
            .show(ui);
    }
}

/// The view over the page's own list.
fn tabbed_view(ui: &mut Ui, k: Kit, s: &State) {
    TabbedView::new(s.page, &s.pages)
        .closable(true)
        .show(ui, |ui, page| {
            Panel::vstack()
                .size(SizeSpec::FILL)
                .padding(M.space.md)
                .gap(M.space.sm)
                .show(ui, |ui| {
                    Text::new(s.pages[page]).style(&k.t.body()).show(ui);
                    let line = fmt!(ui, "page index {page}");
                    Text::new(line).style(&k.t.caption()).show(ui);
                });
        })
        .response
        .on_operation(ui, |operation| {
            Action::page(move |s: &mut State| s.operate(operation))
        });
}

#[cfg(test)]
mod tests {
    use palantir::{TabMove, TabOperation};

    use crate::pages::tabs::State;

    /// The page and the strip each refuse the close of their last tab, and carry out the rest.
    #[test]
    fn the_last_tab_stays() {
        let mut s = State::default();
        s.operate(TabOperation::Move(TabMove { from: 0, to: 2 }));
        assert_eq!(s.pages, ["Geometry", "Color", "Metadata"]);
        for _ in 0..3 {
            s.operate(TabOperation::Close(0));
        }
        assert_eq!(s.pages, ["Metadata"]);
        assert_eq!(s.page, 0);

        assert_eq!(s.open, [0, 1, 2, 3]);
        for _ in 0..4 {
            s.operate_layers(TabOperation::Close(0));
        }
        assert_eq!(s.open, [3]);
        assert_eq!(s.picked, 0);
    }
}
