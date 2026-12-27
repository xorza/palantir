//! [`Rail`]: the list the tour picks its pages from, on one inset grid: the band keeps every block
//! [`INSET`] from its edges, and an item's text sits [`INSET`] inside its pill, so every text of the
//! rail starts at twice the inset. The list's scrollbar paints in a gutter outside the pills
//! ([Apple HIG, Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)).

use crate::action::Ui;
use palantir::{
    Align, Axis, Button, ButtonTheme, Chrome, Configure, Corners, EditEnd, FontWeight, Panel,
    RgbaF32, Scroll, Separator, SizeSpec, Sizing, SlotDefaults, Spacing, StatefulLook, Text,
    TextEdit, TextStyleOverrides, Theme, WidgetId, WidgetLook, fmt,
};

use crate::app_state::AppState;
use crate::catalog;
use crate::entry::{Group, PageKind};
use crate::look::kit::Kit;
use crate::look::tokens::{M, Tokens};
use crate::page::Page;
use crate::shell::{appearance_panel, shortcuts};

const WIDTH: f32 = 232.0;
/// The inset of the rail's blocks from its edges, and of an item's text from its pill.
const INSET: f32 = M.space.md;
/// How much further in a page of a group stands than the group's row.
const NEST: f32 = M.space.lg;
/// An item's height: macOS's medium sidebar row.
const ROW: f32 = 28.0;

/// The rail's search field.
pub(super) const SEARCH: &str = "showcase::rail::search";
/// The rail's scrolling list, which an item scrolls into view in.
pub(super) const LIST: &str = "showcase::rail::list";

#[derive(Debug, Default)]
pub(super) struct Rail {
    /// The search: the pages it finds are the ones the rail lists.
    pub(super) query: String,
    /// The open page waits to be scrolled into view.
    reveal: bool,
    /// The groups a person has open, by `Group as usize`; a search lists its finds and leaves it.
    open: [bool; Group::COUNT],
}

impl Rail {
    pub(super) fn show(&mut self, ui: &mut Ui, page: Page, app: &mut AppState, k: Kit) {
        let look = RowLook::new(ui.theme(), k.t);
        let mut list = Scroll::vertical()
            .id(WidgetId::from_hash(LIST))
            .size(SizeSpec::FILL)
            .overlay_bars()
            // The gutter the scrollbar paints in, outside the pills.
            .padding((0.0, 0.0, INSET, 0.0))
            .gap(M.space.xxs)
            .arrow_focus(Axis::Y);
        if let Some(item) = self.reveal_target(ui, page) {
            list = list.reveal(item);
        }
        Panel::vstack()
            .id_salt("rail")
            .size((Sizing::fixed(WIDTH), Sizing::FILL))
            // The right edge has no inset, so the list's gutter reaches it.
            .padding((INSET, M.space.lg, 0.0, INSET))
            .gap(INSET)
            .chrome(Chrome::new(k.t.surround))
            .show(ui, |ui| {
                Text::new("palantir")
                    .style(
                        &k.t.body()
                            .with_font_size(M.text.title)
                            .with_weight(FontWeight::BOLD),
                    )
                    .margin((INSET, 0.0, 0.0, 0.0))
                    .show(ui);
                block("search", ui, |ui| self.search(ui, app));
                list.show(ui, |ui| self.items(ui, page, app, k, &look));
                block("foot", ui, |ui| {
                    Separator::horizontal().show(ui);
                    appearance_panel::show(ui, app, k, &look.theme);
                });
            });
    }

    /// Open the group of `page` and scroll its row into view.
    pub(super) const fn reveal(&mut self, page: Page) {
        self.reveal = true;
        if let PageKind::Feature(feature) = catalog::entry(page).kind {
            self.open[feature.group as usize] = true;
        }
    }

    /// Start a new search, empty and focused.
    pub(super) fn start_search(&mut self, ui: &mut Ui) {
        self.query.clear();
        ui.set_focus(WidgetId::from_hash(SEARCH));
    }

    /// The search field: Enter opens the first page it finds and hands focus to its item, so
    /// the arrows walk the found list and Alt+arrows the pages, which the field would keep;
    /// Escape empties it.
    fn search(&mut self, ui: &mut Ui, app: &mut AppState) {
        let hint = fmt!(ui, "Find a page or an API  {}", shortcuts::SEARCH);
        let response = TextEdit::new(&mut self.query)
            .id(WidgetId::from_hash(SEARCH))
            .placeholder(hint)
            .size(SizeSpec::FILL_W)
            .show(ui);
        match response.ended {
            Some(EditEnd::Submitted) => {
                if let Some(page) = catalog::matching(&self.query).next() {
                    app.goto(page);
                    ui.set_focus(item_id(page));
                }
            }
            Some(EditEnd::Canceled) => self.query.clear(),
            _ => {}
        }
    }

    fn items(&mut self, ui: &mut Ui, page: Page, app: &mut AppState, k: Kit, look: &RowLook) {
        let searching = !self.query.is_empty();
        let mut above = None;
        for found in catalog::matching(&self.query) {
            let entry = catalog::entry(found);
            let row = Row {
                label: entry.label,
                nest: 0.0,
                picked: found == page,
            };
            let section = Section::of(entry.kind);
            if above != Some(section) {
                if let Some(title) = section.title()
                    && above.and_then(Section::title) != Some(title)
                {
                    heading(ui, k.t, title);
                }
                if let Section::Features(group) = section {
                    let open = searching || self.open[group as usize];
                    if group_row(ui, k, look, group, open, &self.query) && !searching {
                        self.open[group as usize] = !open;
                    }
                }
                above = Some(section);
            }
            let row = match section {
                Section::Features(group) => {
                    if !searching && !self.open[group as usize] {
                        continue;
                    }
                    Row { nest: NEST, ..row }
                }
                Section::Home | Section::Samples | Section::Checks => row,
            };
            if look.row(ui, item_id(found), row) {
                app.goto(found);
            }
        }
        if above.is_none() {
            Text::new("No page matches")
                .style(&k.t.caption())
                .margin((INSET, 0.0, 0.0, 0.0))
                .show(ui);
        }
    }

    /// The open page's item while it waits to come into view. [`Scroll::reveal`] pans to it once
    /// both laid out; until then each frame asks for the next.
    fn reveal_target(&mut self, ui: &mut Ui, page: Page) -> Option<WidgetId> {
        if !self.reveal {
            return None;
        }
        if !catalog::matching(&self.query).any(|found| found == page) {
            // The search hides the item, so there is nothing to bring into view.
            self.reveal = false;
            return None;
        }
        let item = item_id(page);
        let laid_out = |id| ui.response_for(id).layout_rect.is_some();
        if laid_out(WidgetId::from_hash(LIST)) && laid_out(item) {
            self.reveal = false;
        } else {
            ui.request_repaint();
        }
        Some(item)
    }
}

/// The run of the list a page stands in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Section {
    Home,
    Samples,
    Features(Group),
    Checks,
}

impl Section {
    const fn of(kind: PageKind) -> Self {
        match kind {
            PageKind::Home => Self::Home,
            PageKind::Sample => Self::Samples,
            PageKind::Feature(feature) => Self::Features(feature.group),
            PageKind::Checks => Self::Checks,
        }
    }

    /// What stands over its rows; Home, one row at the top, needs nothing.
    const fn title(self) -> Option<&'static str> {
        match self {
            Self::Home => None,
            Self::Samples => Some("Samples"),
            Self::Features(_) => Some("Features"),
            Self::Checks => Some("By hand"),
        }
    }
}

/// The list's item of `page`.
pub(super) fn item_id(page: Page) -> WidgetId {
    WidgetId::from_hash(("showcase::rail", page))
}

/// The list's row of `group`.
fn group_id(group: Group) -> WidgetId {
    WidgetId::from_hash(("showcase::rail::group", group as u8))
}

/// A block of the rail outside the list, held off the right edge as the list's pills are.
fn block(salt: &'static str, ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt(salt)
        .size(SizeSpec::FILL_W)
        .margin((0.0, 0.0, INSET, 0.0))
        .gap(M.space.sm)
        .show(ui, body);
}

fn heading(ui: &mut Ui, t: Tokens, title: &'static str) {
    Text::new(title)
        .id_salt(title)
        .style(&t.heading())
        .margin((INSET, M.space.md, 0.0, M.space.xs))
        .show(ui);
}

/// `group`'s row, with the count of its pages that `query` finds while it is closed; whether it was
/// clicked.
fn group_row(ui: &mut Ui, k: Kit, look: &RowLook, group: Group, open: bool, query: &str) -> bool {
    Panel::zstack()
        .id_salt(("group", group as u8))
        .size(SizeSpec::FILL_W)
        .show(ui, |ui| {
            let row = Row {
                label: group.label(),
                nest: 0.0,
                picked: false,
            };
            let clicked = look.row(ui, group_id(group), row);
            if !open {
                let count = catalog::matching(query)
                    .filter(|&page| {
                        Section::of(catalog::entry(page).kind) == Section::Features(group)
                    })
                    .count();
                let count = fmt!(ui, "{count}");
                Text::new(count)
                    .style(&k.t.caption())
                    .align(Align::RIGHT)
                    .margin((0.0, 0.0, INSET, 0.0))
                    .show(ui);
            }
            clicked
        })
        .inner
}

#[derive(Clone, Copy, Debug)]
struct Row {
    label: &'static str,
    nest: f32,
    picked: bool,
}

/// How the list's rows look: the menu bar's flat titles at rest, and the open page on a pill in the
/// ink, with no accent, which marks what a person changed.
#[derive(Debug)]
struct RowLook {
    theme: ButtonTheme,
}

impl RowLook {
    fn new(theme: &Theme, t: Tokens) -> Self {
        let pill = |fill: RgbaF32| WidgetLook {
            chrome: Chrome::rounded(fill, Corners::all(M.radius.control)),
            text: TextStyleOverrides::NONE
                .with_color(t.ink)
                .with_weight(FontWeight::SEMI_BOLD),
        };
        let unselected = theme.menu_bar.title.unselected.clone();
        Self {
            theme: ButtonTheme {
                selected: StatefulLook {
                    normal: pill(t.picked),
                    hovered: pill(t.picked),
                    active: pill(t.picked),
                    disabled: unselected.disabled.clone(),
                },
                unselected,
                defaults: SlotDefaults {
                    padding: Spacing::xy(INSET, 0.0),
                    ..theme.menu_bar.title.defaults
                },
            },
        }
    }

    /// `row` under `id`; whether it was clicked.
    fn row(&self, ui: &mut Ui, id: WidgetId, row: Row) -> bool {
        Button::new()
            .id(id)
            .label(row.label)
            .style(&self.theme)
            .selected(row.picked)
            .text_align(Align::LEFT)
            .padding((INSET + row.nest, 0.0, INSET, 0.0))
            .size((Sizing::FILL, Sizing::fixed(ROW)))
            .show(ui)
            .clicked()
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, Key, Shortcut};

    use crate::entry::Group;
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::shell::rail::{group_id, item_id};

    fn settle(h: &mut Harness<Action>, shell: &mut Shell) {
        h.session(shell).settle().expect("the frames settle");
    }

    fn listed(h: &Harness<Action>, page: Page) -> bool {
        h.ui().response_for(item_id(page)).layout_rect.is_some()
    }

    /// The tour opens with the open page's group alone; a click on a group's row opens it in place
    /// and leaves the page, and a second one closes it. A jump to a page opens its group, and
    /// closes none.
    #[test]
    fn a_group_opens_by_a_click_and_by_a_jump() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Sizing, h.assets());
        settle(&mut h, &mut shell);
        assert!(listed(&h, Page::Sizing));
        assert!(!listed(&h, Page::Shadows));

        h.click(group_id(Group::Paint));
        settle(&mut h, &mut shell);
        assert!(listed(&h, Page::Shadows));
        assert_eq!(shell.page, Page::Sizing);
        h.click(group_id(Group::Paint));
        settle(&mut h, &mut shell);
        assert!(!listed(&h, Page::Shadows));

        shell.app.goto(Page::Shadows);
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::Shadows);
        assert!(listed(&h, Page::Shadows));
        assert!(listed(&h, Page::Sizing));
    }

    /// A search lists what it finds in a closed group, and the group is closed again after it.
    #[test]
    fn a_search_looks_into_closed_groups() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Sizing, h.assets());
        settle(&mut h, &mut shell);
        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        h.type_text("kind::ins");
        settle(&mut h, &mut shell);
        assert!(listed(&h, Page::Shadows));
        assert!(!listed(&h, Page::Sizing));
        h.key(Key::Escape);
        settle(&mut h, &mut shell);
        assert!(!listed(&h, Page::Shadows));
        assert!(listed(&h, Page::Sizing));
    }
}
