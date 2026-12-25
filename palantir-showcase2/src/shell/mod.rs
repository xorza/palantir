//! The showcase's shell: a grouped navigation rail and a titled page card, both driven by
//! the catalog.

mod appearance_panel;
mod rail;
mod shortcuts;

use palantir::{
    App, Configure, EditEnd, FocusPolicy, Key, Panel, Preference, Reduction, Scroll, Separator,
    Shortcut, ShortcutMods, SizeSpec, Text, TextEdit, TextWrap, Ui, UiPreferences, VAlign,
    WidgetId, WindowConfig, WindowToken, fmt,
};

use crate::app_state::AppState;
use crate::catalog;
use crate::entry::{Entry, Flow, PageKind};
use crate::job::Job;
use crate::look::kit::{Kit, Kits};
use crate::look::tokens::{M, MEASURE, Tokens};
use crate::page::Page;
use crate::pages;
use crate::scaffold::PAGE_GAP;
use crate::scaffold::chip::Chip;
use crate::shell::rail::Navigation;

pub const MAIN_WINDOW: WindowToken = WindowToken(0);
/// Optional second window mirroring the windows page's counter.
pub(crate) const INSPECTOR_WINDOW: WindowToken = WindowToken(1);

/// Open the inspector, or close it if up; the live window set decides.
pub(crate) fn toggle_inspector(ui: &mut Ui) {
    if ui.is_window_open(INSPECTOR_WINDOW) {
        ui.close_window(INSPECTOR_WINDOW);
    } else {
        ui.open_window(INSPECTOR_WINDOW, WindowConfig::new("inspector"));
    }
}

/// The rail's search field, which [`SEARCH_CHORD`] focuses.
const SEARCH: &str = "showcase::rail::search";
const SEARCH_CHORD: Shortcut = Shortcut::ctrl('K');
/// The rail's scrolling list, which an item scrolls into view in.
const LIST: &str = "showcase::rail::list";
/// The widest a scrolling page's content runs, so a wide window does not strand its stages on
/// the left and stretch its rows to the right.
const COL: f32 = 1040.0;

/// Which way an Alt+arrow steps through the pages.
#[derive(Clone, Copy, Debug)]
enum Step {
    Back,
    Forward,
}

#[derive(Debug)]
pub struct Shell {
    page: Page,
    app: AppState,
    kits: Kits,
    /// The rail's search: the pages it finds are the ones the rail lists.
    query: String,
    /// The open page was picked from the keyboard, so the rail scrolls its item into view.
    reveal: bool,
    /// Whether the main window's `Ui` took [`Self::PREFERENCES`] yet.
    preferences_set: bool,
}

impl Shell {
    /// The picks the tour opens with: full motion, transparency and power, so each page shows its
    /// effects whole; the scheme and frame rate follow the system. Set on the shell's first
    /// record, as an app sets the picks it saved.
    const PREFERENCES: UiPreferences = UiPreferences {
        scheme: Preference::System,
        motion: Preference::Fixed(Reduction::Unreduced),
        transparency: Preference::Fixed(Reduction::Unreduced),
        power: Preference::Fixed(Reduction::Unreduced),
        frame_rate: Preference::System,
    };

    /// The tour on `page`, its item scrolled into view, in the stock look.
    pub fn open(page: Page) -> Self {
        Self {
            page,
            app: AppState::new(),
            kits: Kits::default(),
            query: String::new(),
            reveal: true,
            preferences_set: false,
        }
    }

    fn build(&mut self, ui: &mut Ui) {
        if !self.preferences_set {
            ui.set_preferences(Self::PREFERENCES);
            self.preferences_set = true;
        }
        shortcuts::handle(ui);
        self.navigate(ui);
        self.follow_goto();
        // The focus page sets its own policy; every other page gets the default.
        ui.set_focus_policy(FocusPolicy::default());
        self.app.appearance.apply(ui);
        let k = self.kit(ui);

        Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
            self.rail(ui, k);
            // A pick in the rail opens its page now; the item it marks and its place in the list
            // follow in the frame asked for here, as a page's own link does whole.
            let picked = self.follow_goto();
            self.card(ui, k);
            if picked || self.app.wants_page() {
                ui.request_repaint();
            }
        });

        pages::windows::intercept(ui, k, &self.app.appearance);
        // An edit made in this frame builds its theme now; palantir asks for the frame that
        // shows it, which no input may otherwise wake.
        self.app.appearance.apply(ui);
    }

    /// The kit of the shown scheme, over the palette the appearance built its theme from.
    const fn kit(&self, ui: &Ui) -> Kit {
        let scheme = ui.color_scheme();
        self.kits.kit(scheme, self.app.appearance.palette(scheme))
    }

    /// Ctrl+K starts a new search, empty and focused; Alt+↑ and Alt+↓ step through the pages
    /// the search finds, as Storybook binds them.
    fn navigate(&mut self, ui: &mut Ui) {
        if ui.shortcut_pressed(SEARCH_CHORD) {
            self.query.clear();
            ui.set_focus(WidgetId::from_hash(SEARCH));
        }
        if ui.shortcut_pressed(Shortcut::new(ShortcutMods::ALT, Key::ArrowUp)) {
            self.step(Step::Back);
        }
        if ui.shortcut_pressed(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown)) {
            self.step(Step::Forward);
        }
    }

    /// Ask for the found page before or after the open one; nothing past either end.
    fn step(&mut self, step: Step) {
        let mut found = catalog::matching(&self.query);
        let open = self.page as usize;
        let next = match step {
            Step::Back => found.rev().find(|&page| (page as usize) < open),
            Step::Forward => found.find(|&page| page as usize > open),
        };
        if let Some(page) = next {
            self.app.goto(page);
        }
    }

    /// Open the page asked for, if any; whether one was.
    const fn follow_goto(&mut self) -> bool {
        let Some(page) = self.app.take_goto() else {
            return false;
        };
        self.page = page;
        self.reveal = true;
        true
    }

    /// The navigation rail: brand, search, the grouped pages it finds, and the appearance footer.
    fn rail(&mut self, ui: &mut Ui, k: Kit) {
        let navigation = Navigation::new(ui.theme(), k.t);
        let mut list = rail::list(WidgetId::from_hash(LIST));
        if let Some(item) = self.reveal_target(ui) {
            list = list.reveal(item);
        }
        rail::show(ui, k.t, |ui| {
            rail::brand(ui, k.t, "palantir", "widget tour");
            rail::block(ui, |ui| self.search(ui));
            list.show(ui, |ui| self.items(ui, k, &navigation));
            rail::block(ui, |ui| self.footer(ui, k));
        });
    }

    /// The search field: Enter opens the first page it finds and hands focus to its item, so
    /// the arrows walk the found list and Alt+arrows the pages, which the field would keep;
    /// Escape empties it.
    fn search(&mut self, ui: &mut Ui) {
        let response = TextEdit::new(&mut self.query)
            .id(WidgetId::from_hash(SEARCH))
            .placeholder(fmt!(ui, "Search pages  {}", SEARCH_CHORD))
            .size(SizeSpec::FILL_W)
            .show(ui);
        match response.ended {
            Some(EditEnd::Submitted) => {
                if let Some(page) = catalog::matching(&self.query).next() {
                    self.app.goto(page);
                    ui.set_focus(rail::item_id(page));
                }
            }
            Some(EditEnd::Canceled) => self.query.clear(),
            _ => {}
        }
    }

    fn items(&mut self, ui: &mut Ui, k: Kit, navigation: &Navigation) {
        let mut found = false;
        for page in catalog::matching(&self.query) {
            found = true;
            let label = catalog::entry(page).label;
            if navigation.item(ui, rail::item_id(page), label, page == self.page) {
                self.app.goto(page);
            }
        }
        if !found {
            Text::new("No page matches")
                .style(&k.t.caption())
                .margin((rail::INSET, 0.0, 0.0, 0.0))
                .show(ui);
        }
    }

    /// The open page's item while the keyboard's pick waits to come into view. [`Scroll::reveal`]
    /// pans to it once both laid out; until then each frame asks for the next.
    fn reveal_target(&mut self, ui: &mut Ui) -> Option<WidgetId> {
        if !self.reveal {
            return None;
        }
        let page = self.page;
        if !catalog::matching(&self.query).any(|found| found == page) {
            // The search hides the item, so there is nothing to bring into view.
            self.reveal = false;
            return None;
        }
        let item = rail::item_id(page);
        let laid_out = |id| ui.response_for(id).layout_rect.is_some();
        if laid_out(WidgetId::from_hash(LIST)) && laid_out(item) {
            self.reveal = false;
        } else {
            ui.request_repaint();
        }
        Some(item)
    }

    /// The tour's preferences, the accent and the UI scale, and the diagnostics behind one button.
    fn footer(&mut self, ui: &mut Ui, k: Kit) {
        Separator::horizontal().show(ui);
        rail::label(ui, k.t, "APPEARANCE");
        appearance_panel::preferences(ui, k.t);
        appearance_panel::accent_row(ui, k, &mut self.app.appearance);
        appearance_panel::ui_scale_row(ui, k);
        appearance_panel::diagnostics(ui);
    }

    /// The page, on the window's ground: its header, a rule, then the active page's body.
    fn card(&mut self, ui: &mut Ui, k: Kit) {
        let entry = catalog::entry(self.page);
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding((M.space.xl, M.space.xl, M.space.sm, M.space.lg))
            .gap(M.space.xl)
            .show(ui, |ui| {
                header(ui, entry, k.t);
                Separator::horizontal().show(ui);
                // Keyed by page so scroll offsets don't carry over.
                match entry.kind {
                    PageKind::Old(Flow::Scroll) => {
                        Scroll::vertical()
                            .id_salt(entry.label)
                            .size(SizeSpec::FILL)
                            .overlay_bars()
                            // Keeps the overlay bar off the page's right edge.
                            .padding((0.0, 0.0, M.space.lg, 0.0))
                            .show(ui, |ui| {
                                Panel::vstack()
                                    .size(SizeSpec::FILL_W)
                                    .max_size((COL, f32::INFINITY))
                                    .gap(PAGE_GAP)
                                    .show(ui, |ui| (entry.show)(ui, &mut self.app, k));
                            });
                    }
                    PageKind::Old(Flow::Fill) => {
                        Panel::vstack()
                            .id_salt(entry.label)
                            .size(SizeSpec::FILL)
                            .padding((0.0, 0.0, M.space.lg, 0.0))
                            .gap(PAGE_GAP)
                            .show(ui, |ui| (entry.show)(ui, &mut self.app, k));
                    }
                }
            });
    }
}

impl App for Shell {
    fn record(&mut self, win: WindowToken, ui: &mut Ui) {
        match win {
            INSPECTOR_WINDOW => {
                self.app.appearance.apply(ui);
                let k = self.kit(ui);
                Panel::vstack()
                    .padding(M.space.lg)
                    .gap(M.space.md)
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| pages::windows::shared(ui, k, &mut self.app));
            }
            _ => self.build(ui),
        }
    }

    /// A background job runs off the frame and wakes the window as it steps.
    fn is_busy(&self) -> bool {
        self.app.job.as_ref().is_some_and(Job::is_running)
    }
}

/// What the page is, what it answers to, and where its source is.
fn header(ui: &mut Ui, entry: &Entry, t: Tokens) {
    Panel::vstack()
        .id_salt(("header", entry.label))
        .size(SizeSpec::FILL_W)
        .gap(M.space.sm)
        .show(ui, |ui| {
            Text::new(entry.label).style(&t.title()).show(ui);
            Text::new(entry.blurb)
                .style(&t.dim())
                .size(SizeSpec::FILL_W)
                .max_size((MEASURE, f32::INFINITY))
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
            if !entry.gestures.is_empty() {
                Panel::wrap_hstack()
                    .id_salt("keys")
                    .size(SizeSpec::FILL_W)
                    .gap(M.space.xs)
                    .line_gap(M.space.xs)
                    .child_align(VAlign::Center)
                    .show(ui, |ui| {
                        Text::new("keys")
                            .style(&t.caption())
                            .margin((0.0, 0.0, M.space.xxs, 0.0))
                            .show(ui);
                        for (idx, gesture) in entry.gestures.iter().enumerate() {
                            let label = fmt!(ui, "{gesture}");
                            Chip::Key.show(ui, t, idx, label);
                        }
                    });
            }
            Text::new(entry.source.path)
                .id_salt("source")
                .style(&t.mono(t.ink_faint))
                .show(ui);
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{
        AgentWindow, ColorScheme, Harness, Key, Locator, Preference, Reduction, Scroll, Shortcut,
        ShortcutMods, UiPreferences, WidgetId,
    };

    use crate::look::appearance::{SEEDS, accent_for};
    use crate::page::Page;
    use crate::shell::appearance_panel::accent_id;
    use crate::shell::{LIST, SEARCH, Shell, rail};

    /// Ctrl+K starts a search; typing narrows the pages Alt+↑ and Alt+↓ step through, which stop
    /// at either end; Enter opens the first found; Escape empties the search.
    #[test]
    fn the_keyboard_searches_and_steps_through_the_pages() {
        let mut h = Harness::builder(UVec2::new(1280, 800)).mono().build();
        let mut shell = Shell::open(Page::Controls);
        let settle = |h: &mut Harness, shell: &mut Shell| {
            h.session(shell).settle().expect("the frames settle");
        };
        settle(&mut h, &mut shell);
        let alt = |key| Shortcut::new(ShortcutMods::ALT, key);

        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::Colors);
        h.key(alt(Key::ArrowUp));
        h.key(alt(Key::ArrowUp));
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::Controls, "nothing before the first page");

        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        assert_eq!(h.ui().focus(), Some(WidgetId::from_hash(SEARCH)));
        h.type_text("image");
        h.key(Key::Enter);
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::Images, "Enter opens the first page found");
        assert_eq!(
            h.ui().focus(),
            Some(rail::item_id(Page::Images)),
            "and focuses its item"
        );
        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::GpuView, "the next found, past the rest");
        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::GpuView, "nothing past the last found");

        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        assert_eq!(
            h.ui().focus(),
            Some(WidgetId::from_hash(SEARCH)),
            "Ctrl+K from the list"
        );
        assert_eq!(shell.query, "", "a new search");
        h.type_text("grad");
        settle(&mut h, &mut shell);
        h.key(Key::Escape);
        settle(&mut h, &mut shell);
        assert_eq!(shell.query, "");
    }

    /// The tour opens on its own picks, each preference row sets only its own, and the arrows
    /// step within one track.
    #[test]
    fn a_pressed_segment_sets_its_rows_preference() {
        let mut h = Harness::builder(UVec2::new(1280, 800)).mono().build();
        let mut shell = Shell::open(Page::Controls);
        h.session(&mut shell).settle().expect("the frames settle");
        let preferences = |h: &Harness| h.ui().preferences();
        assert_eq!(
            preferences(&h),
            Shell::PREFERENCES,
            "the tour's picks, set on its first record"
        );

        h.click("Dark");
        h.session(&mut shell).settle().expect("the frames settle");
        // "Less" is on the motion row, then the transparency row.
        h.click(Locator::from("Less").nth(1));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&h),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                transparency: Preference::Fixed(Reduction::Reduced),
                ..Shell::PREFERENCES
            }
        );

        // The motion row's "Full", then one arrow right, which moves the pick to its "Less".
        h.click(Locator::from("Full").nth(0));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            h.ui().preferences().motion,
            Preference::Fixed(Reduction::Unreduced)
        );
        h.key(Key::ArrowRight);
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&h),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                motion: Preference::Fixed(Reduction::Reduced),
                transparency: Preference::Fixed(Reduction::Reduced),
                ..Shell::PREFERENCES
            }
        );
    }

    /// A click on an accent swatch asks for the frame that builds the theme, with no other input
    /// to wake one: the ring the theme draws takes the seed as the shown scheme solves it.
    #[test]
    fn a_picked_accent_reaches_the_theme() {
        let mut h = Harness::builder(UVec2::new(1280, 800)).mono().build();
        let mut shell = Shell::open(Page::Controls);
        h.session(&mut shell).settle().expect("the frames settle");
        h.click(accent_id(1));
        let report = h.frame_app(&mut shell);
        assert!(
            report.repaint_requested,
            "the edit asks for the frame that builds its theme"
        );
        h.session(&mut shell).settle().expect("the frames settle");
        let scheme = h.ui().color_scheme();
        assert_eq!(shell.app.appearance.seed(), Some(SEEDS[0]));
        assert_eq!(
            h.ui().theme().focus_ring.color,
            accent_for(SEEDS[0], scheme)
        );
    }

    /// A scheme pick blends in, on a fresh tour, whose first build snapped, and after a live edit:
    /// the frame that adopts the scheme does not yet show its theme, and the frames settle on it.
    #[test]
    fn a_scheme_pick_blends_after_an_edit() {
        let mut h = Harness::builder(UVec2::new(1280, 800)).mono().build();
        let mut shell = Shell::open(Page::Controls);
        h.session(&mut shell).settle().expect("the frames settle");
        let pick_the_other_scheme = |h: &mut Harness, shell: &mut Shell| {
            let (target, label) = match h.ui().color_scheme() {
                ColorScheme::Light => (ColorScheme::Dark, "Dark"),
                ColorScheme::Dark => (ColorScheme::Light, "Light"),
            };
            h.click(label);
            // The click is delivered on one frame, and the next adopts the scheme.
            h.frame_app(shell);
            h.frame_app(shell);
            assert_eq!(h.ui().color_scheme(), target);
            assert_ne!(
                **h.ui().theme(),
                **h.ui().scheme_theme(target),
                "{label} blends in",
            );
            h.session(shell).settle().expect("the frames settle");
            assert_eq!(**h.ui().theme(), **h.ui().scheme_theme(target));
        };
        pick_the_other_scheme(&mut h, &mut shell);

        shell.app.appearance.set_ring_width(4.0);
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(h.ui().theme().focus_ring.width, 4.0);
        pick_the_other_scheme(&mut h, &mut shell);
    }

    /// A page opened from the keyboard far down the list scrolls its item into view: on a short
    /// window the last item starts out of view, and after Alt+↓ steps onto it the list has moved
    /// so the whole 28 px item shows.
    #[test]
    fn a_page_opened_from_the_keyboard_scrolls_into_view() {
        let mut h = Harness::builder(UVec2::new(1280, 480)).mono().build();
        let mut shell = Shell::open(Page::GpuView);
        h.session(&mut shell).settle().expect("the frames settle");
        let item = rail::item_id(Page::Windows);
        let list = WidgetId::from_hash(LIST);
        let shown = |h: &mut Harness| h.ui().response_for(item).rect.map(|rect| rect.size.h);
        assert_ne!(
            shown(&mut h),
            Some(28.0),
            "the last item starts out of full view"
        );
        let before = Scroll::offset(h.ui(), list).y;
        h.key(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(shell.page, Page::Windows);
        assert!(Scroll::offset(h.ui(), list).y > before, "the list scrolled");
        assert_eq!(shown(&mut h), Some(28.0), "the whole item shows");
    }
}
