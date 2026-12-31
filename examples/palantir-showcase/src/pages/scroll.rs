//! Scroll viewports in splitter panes. The outer horizontal splitter holds a vertical list; its
//! right half splits vertically into a horizontal strip and a two-axis grid of buttons that zooms
//! about the pointer, `Scroll::zoom_config`, its clicks hit-tested through the zoom.

use std::fmt::{self as std_fmt, Display, Formatter};

use palantir::glam::Vec2;
use palantir::{
    Border, Button, Chrome, Configure, DragValue, Panel, Scroll, SizeSpec, Sizing, SplitHalf,
    SplitSize, Splitter, Text, UiCommands, VAlign, WidgetId, ZoomConfig, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::kit::Kit;
use crate::scaffold::tokens::M;

const ITEMS: u32 = 40;
const SIDE: u32 = 24;

/// What a person asks of the viewports.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScrollAction {
    /// Scroll this item of the list into view.
    Reveal(u32),
    /// Put the grid back at its corner, unzoomed.
    ResetView,
}

impl ScrollAction {
    pub(crate) fn apply(self, commands: &mut UiCommands) {
        match self {
            Self::Reveal(item) => Scroll::reveal(commands, list_id(), item_id(item)),
            Self::ResetView => {
                Scroll::set_zoom(commands, grid_id(), 1.0);
                Scroll::set_offset(commands, grid_id(), Vec2::ZERO);
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct State {
    h: SplitSize,
    v: SplitSize,
    clicked: Option<Cell>,
    reveal: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            h: SplitSize::Ratio(0.45),
            v: SplitSize::HALF,
            clicked: None,
            reveal: 20,
        }
    }
}

fn list_id() -> WidgetId {
    WidgetId::from_hash("showcase::scroll::list")
}

fn item_id(n: u32) -> WidgetId {
    list_id().with(n)
}

fn grid_id() -> WidgetId {
    WidgetId::from_hash("showcase::scroll::grid")
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    row: u32,
    col: u32,
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    split_panes(ui, k, &app.pages.scroll);
}

fn split_panes(ui: &mut Ui, k: Kit, s: &State) {
    scaffold::row(ui, |ui| {
        DragValue::new(s.reveal)
            .range(0.0..=f64::from(ITEMS - 1))
            .size((64.0, Sizing::HUG))
            .show(ui)
            .on_change(ui, |v| Action::set(|pages| &mut pages.scroll.reveal, v));
        let n = u32::try_from(s.reveal).expect("the field's range holds an index");
        Button::new()
            .label("Reveal")
            .show(ui)
            .on_click(ui, move |_| Action::Scroll(ScrollAction::Reveal(n)));
    });
    Splitter::row(s.h)
        .min_pane(120.0)
        .show(ui, |ui, half| match half {
            SplitHalf::First => pane(ui, k, "vertical", |ui| {
                Scroll::vertical()
                    .id(list_id())
                    .size(SizeSpec::FILL)
                    .gap(M.space.xs)
                    .show(ui, |ui| {
                        for i in 0..ITEMS {
                            Item {
                                id: item_id(i),
                                number: i,
                                size: (Sizing::FILL, Sizing::fixed(28.0)),
                            }
                            .show(ui, k);
                        }
                    });
            }),
            SplitHalf::Second => {
                Splitter::col(s.v)
                    .min_pane(100.0)
                    .show(ui, |ui, half| match half {
                        SplitHalf::First => pane(ui, k, "horizontal", |ui| {
                            Scroll::horizontal()
                                .size(SizeSpec::FILL)
                                .gap(M.space.xs)
                                .show(ui, |ui| {
                                    for i in 0..ITEMS {
                                        Item {
                                            id: WidgetId::from_hash(("showcase::scroll::strip", i)),
                                            number: i,
                                            size: (Sizing::fixed(60.0), Sizing::FILL),
                                        }
                                        .show(ui, k);
                                    }
                                });
                        }),
                        SplitHalf::Second => pane(ui, k, "two-axis, zoomable", |ui| {
                            Scroll::both()
                                .id(grid_id())
                                .zoom_config(ZoomConfig::default())
                                .size(SizeSpec::FILL)
                                .show(ui, grid);
                        }),
                    })
                    .on_change(ui, |v| Action::set(|pages| &mut pages.scroll.v, v));
            }
        })
        .on_change(ui, |h| Action::set(|pages| &mut pages.scroll.h, h));

    let readouts = Panel::wrap_hstack()
        .id_salt("readouts")
        .size(SizeSpec::FILL_W)
        .gap(M.space.xl)
        .line_gap(M.space.xs)
        .child_align(VAlign::Center);
    readouts.show(ui, |ui| {
        let sizes = fmt!(ui, "row {}  column {}", Shown(s.h), Shown(s.v));
        scaffold::readout(ui, k, "split sizes", sizes);
        let click = match s.clicked {
            Some(Cell { row, col }) => fmt!(ui, "row {row}, column {col}"),
            None => ui.intern("— click a button to check hit-testing through the zoom"),
        };
        scaffold::readout(ui, k, "last click", click);
        let zoom = fmt!(ui, "{:.2}×", Scroll::zoom(ui, grid_id()));
        scaffold::readout(ui, k, "zoom", zoom);
        Button::new()
            .label("Reset view")
            .show(ui)
            .on_click(ui, |_| Action::Scroll(ScrollAction::ResetView));
    });
}

#[track_caller]
fn pane(ui: &mut Ui, k: Kit, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .auto_id()
        .size(SizeSpec::FILL)
        .padding(M.space.sm)
        .gap(M.space.xs)
        .chrome(k.t.card())
        .show(ui, |ui| {
            Text::new(label).style(&k.t.caption()).show(ui);
            body(ui);
        });
}

/// One numbered item of the list or the strip; the hairline keeps it apart from a light ground.
#[derive(Debug)]
struct Item {
    id: WidgetId,
    number: u32,
    size: (Sizing, Sizing),
}

impl Item {
    fn show(self, ui: &mut Ui, k: Kit) {
        let number = self.number;
        Panel::hstack()
            .id(self.id)
            .size(self.size)
            .padding((M.space.md, M.space.xs))
            .chrome(
                Chrome::rounded(k.t.raised, M.radius.control)
                    .with_border(Border::new(k.t.hairline, M.stroke.hairline)),
            )
            .show(ui, |ui| {
                Text::new(fmt!(ui, "{number:02}"))
                    .style(&k.t.body())
                    .show(ui);
            });
    }
}

/// A grid of stock buttons, wider and taller than the pane, so it pans on both axes.
fn grid(ui: &mut Ui) {
    Panel::vstack().gap(M.space.xs).show(ui, |ui| {
        for row in 0..SIDE {
            Panel::hstack().id_salt(row).gap(M.space.xs).show(ui, |ui| {
                for col in 0..SIDE {
                    // Formatted into the record arena, not a `String`, as this runs for every
                    // button every frame.
                    let label = fmt!(ui, "{row},{col}");
                    let cell = Cell { row, col };
                    Button::new()
                        .id_salt(col)
                        .label(label)
                        .size((56.0, 32.0))
                        .show(ui)
                        .on_click(ui, move |_| {
                            Action::set(|pages| &mut pages.scroll.clicked, Some(cell))
                        });
                }
            });
        }
    });
}

#[derive(Clone, Copy, Debug)]
struct Shown(SplitSize);

impl Display for Shown {
    fn fmt(&self, f: &mut Formatter<'_>) -> std_fmt::Result {
        match self.0 {
            SplitSize::Ratio(ratio) => write!(f, "{ratio:.2}"),
            SplitSize::Fixed { px, .. } => write!(f, "{px:.0} px"),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::{Harness, Metrics, Scroll};

    use crate::pages::scroll::list_id;
    use crate::shell::Shell;

    /// Reveal pans the list the least that shows item 20, the field's start: its end, at
    /// 20 × (28 + 4) + 28 = 668 px down the content, meets the viewport's bottom. Item 0, above
    /// the view after that, comes back to the top.
    #[test]
    fn reveal_brings_the_item_into_view() {
        assert_eq!(Metrics::DEFAULT.space.xs, 4.0);
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let page = Shell::page_idx("Scroll & zoom").unwrap();
        let mut shell = Shell::open(page, h.assets());
        h.frame_app(&mut shell);
        let offset = |h: &mut Harness<Action>| Scroll::offset(h.window(), list_id()).y;
        assert_eq!(offset(&mut h), 0.0);
        let view = h
            .shown()
            .response_for(list_id())
            .layout_rect
            .unwrap()
            .size
            .h;
        h.click("Reveal");
        h.frame_app(&mut shell);
        assert_eq!(offset(&mut h), 668.0 - view);

        shell.app.pages.scroll.reveal = 0;
        h.click("Reveal");
        h.frame_app(&mut shell);
        assert_eq!(offset(&mut h), 0.0);
    }
}
