//! The showcase's shell: a grouped navigation rail and a titled page card, both driven by
//! the catalog.

pub(crate) mod appearance_panel;
mod rail;
mod shortcuts;

use crate::action::{Action, Ui};
use palantir::{
    App, Assets, Border, Button, Chrome, Commands, Configure, Corners, FocusPolicy, Frame,
    InternedStr, Panel, Scroll, Shortcut, SizeSpec, Text, TextWrap, VAlign, Window, WindowToken,
    fmt,
};
use std::vec;

use crate::app_state::{AppState, SECOND_WINDOW};
use crate::catalog;
use crate::demos::respond::windows;
use crate::entry::{Entry, PageKind};
use crate::job::Job;
use crate::look::kit::{Kit, Kits};
use crate::look::tokens::{M, Tokens};
use crate::page::Page;
use crate::shell::rail::Rail;

/// The widest a scrolling page's content runs, so a wide window does not strand its stages on
/// the left and stretch its rows to the right.
const COL: f32 = 1040.0;

#[derive(Debug)]
pub struct Shell {
    page: Page,
    pub(crate) app: AppState,
    kits: Kits,
    rail: Rail,
}

impl Shell {
    /// The tour on `page`, its item scrolled into view, in the stock look.
    pub fn open(page: Page, assets: Assets) -> Self {
        let mut rail = Rail::default();
        rail.reveal(page);
        Self {
            page,
            app: AppState::new(assets),
            kits: Kits::default(),
            rail,
        }
    }

    fn build(&mut self, ui: &mut Ui) {
        shortcuts::handle(ui, self.page, &mut self.rail, &mut self.app);
        self.follow_goto();
        let k = self.kit(ui);

        Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
            self.rail.show(ui, self.page, &mut self.app, k);
            // A pick in the rail opens its page now; the item it marks and its place in the list
            // follow in the frame asked for here, as a page's own link does whole.
            let picked = self.follow_goto();
            self.card(ui, k);
            if picked || self.app.wants_page() {
                ui.request_repaint();
            }
        });

        windows::intercept(ui, k, &mut self.app);
    }

    /// Record `window` whole under the settings it holds, for a bench or a test that draws around
    /// it.
    pub fn show(&mut self, window: WindowToken, ui: &mut Ui) {
        if let Some(job) = &mut self.app.job {
            job.take();
        }
        // palantir drops winit's default macOS menu, and with it the native ⌘Q.
        if ui.shortcut_pressed(Shortcut::ctrl('Q')) {
            windows::quit(ui);
        }
        match window {
            SECOND_WINDOW => {
                let k = self.kit(ui);
                Panel::vstack()
                    .padding(M.space.lg)
                    .gap(M.space.md)
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| windows::shared(ui, k, &mut self.app));
            }
            _ => self.build(ui),
        }
        // The next record shows it, which no input may otherwise wake.
        if self.app.appearance.is_edited() {
            ui.request_repaint();
        }
    }

    /// The kit of the shown scheme, over the palette the appearance built its theme from.
    fn kit(&self, ui: &Ui) -> Kit {
        let scheme = ui.color_scheme();
        self.kits.kit(scheme, self.app.appearance.palette(scheme))
    }

    /// Open the page asked for, if any; whether one was.
    const fn follow_goto(&mut self) -> bool {
        let Some(page) = self.app.take_goto() else {
            return false;
        };
        self.page = page;
        // The focus page picks one of its own.
        self.app.settings.focus_policy = FocusPolicy::ClearOnMiss;
        self.rail.reveal(page);
        true
    }

    /// The page, on the window's ground: its header, then its body.
    fn card(&mut self, ui: &mut Ui, k: Kit) {
        let entry = catalog::entry(self.page);
        if matches!(entry.kind, PageKind::Home) {
            (entry.show)(ui, &mut self.app, k);
            return;
        }
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(M.space.xl)
            .gap(M.space.lg)
            .show(ui, |ui| {
                header(ui, entry, &mut self.app, k);
                // Keyed by page so scroll offsets don't carry over.
                match entry.kind {
                    PageKind::Home | PageKind::Sample | PageKind::Feature(_) => {
                        (entry.show)(ui, &mut self.app, k);
                    }
                    PageKind::Checks => {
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
                }
            });
    }
}

impl App for Shell {
    type Action = Action;

    fn update(
        &mut self,
        _: &Window,
        actions: vec::Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        for action in actions {
            action.run(&mut self.app, commands);
        }
    }

    fn record(&mut self, frame: Frame<'_, Action>) {
        self.app.refresh();
        let window = frame.token();
        let ui = frame.begin(self.app.settings.clone());
        self.show(window, ui);
    }

    /// A background job runs off the frame and wakes the window as it steps.
    fn is_busy(&self) -> bool {
        self.app.job.as_ref().is_some_and(Job::is_busy)
    }
}

/// The space between the parts of a scrolling page.
pub(crate) const PAGE_GAP: f32 = 2.0 * M.space.lg;

/// What the page is, where else it shows, and at the right what it answers to over where its
/// source is.
fn header(ui: &mut Ui, entry: &Entry, app: &mut AppState, k: Kit) {
    let t = k.t;
    let line = |salt: &'static str| {
        Panel::hstack()
            .id_salt(salt)
            .size(SizeSpec::FILL_W)
            .gap(M.space.lg)
            .child_align(VAlign::Center)
    };
    Panel::vstack()
        .id_salt(("header", entry.label))
        .size(SizeSpec::FILL_W)
        .gap(M.space.xs)
        .show(ui, |ui| {
            line("title").show(ui, |ui| {
                Text::new(entry.label)
                    .style(&t.title())
                    .size(SizeSpec::FILL_W)
                    .show(ui);
                for (idx, gesture) in entry.gestures.iter().enumerate() {
                    let label = fmt!(ui, "{gesture}");
                    keycap(ui, t, idx, label);
                }
                match entry.kind {
                    PageKind::Feature(feature) => seen_in(ui, app, k, feature.seen_in),
                    PageKind::Sample => {
                        let look = &app.appearance.quiet(ui.color_scheme()).preset;
                        let parts = Button::new().label("Show parts").style(look);
                        if parts.selected(app.shows_parts).show(ui).clicked() {
                            app.shows_parts = !app.shows_parts;
                        }
                    }
                    PageKind::Home | PageKind::Checks => {}
                }
            });
            line("blurb").show(ui, |ui| {
                Text::new(entry.blurb)
                    .style(&t.dim())
                    .size(SizeSpec::FILL_W)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
                Text::new(entry.source.path)
                    .style(&t.mono(t.ink_faint))
                    .show(ui);
            });
        });
}

/// A way to each sample a feature is a part of.
fn seen_in(ui: &mut Ui, app: &mut AppState, k: Kit, samples: &[Page]) {
    if samples.is_empty() {
        return;
    }
    Panel::hstack()
        .id_salt("seen in")
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new("Seen in").style(&k.t.caption()).show(ui);
            for &sample in samples {
                let look = &app.appearance.quiet(ui.color_scheme()).preset;
                let way = Button::new()
                    .id_salt(sample)
                    .label(catalog::entry(sample).label)
                    .style(look);
                if way.show(ui).clicked() {
                    app.goto(sample);
                }
            }
        });
}

/// A key or a gesture, filled and edged as a keyboard's cap.
fn keycap(ui: &mut Ui, t: Tokens, idx: usize, text: InternedStr) {
    let cap = Chrome::rounded(t.raised, Corners::all(M.radius.control))
        .with_border(Border::new(t.border, M.stroke.hairline));
    Panel::hstack()
        .id_salt(idx)
        .padding((M.space.sm, M.space.xxs))
        .chrome(cap)
        .show(ui, |ui| {
            Text::new(text).style(&t.mono(t.ink)).show(ui);
        });
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::action::{Action, Ui};
    use palantir::{App, Commands, Frame, Harness, Window};
    use std::vec;

    use crate::shell::Shell;

    struct Driven<'a, F> {
        shell: &'a mut Shell,
        record: F,
    }

    impl<F: FnMut(&mut Shell, &mut Ui)> App for Driven<'_, F> {
        type Action = Action;

        fn update(
            &mut self,
            window: &Window,
            actions: vec::Drain<'_, Action>,
            commands: &mut Commands<Action>,
        ) {
            self.shell.update(window, actions, commands);
        }

        fn record(&mut self, frame: Frame<'_, Action>) {
            self.shell.app.refresh();
            let ui = frame.begin(self.shell.app.settings.clone());
            (self.record)(self.shell, ui);
        }
    }

    impl Shell {
        /// One frame under the shell's settings that `record` fills, which calls
        /// [`Shell::show`] among what it does.
        pub(crate) fn frame(
            &mut self,
            h: &mut Harness<Action>,
            record: impl FnMut(&mut Self, &mut Ui),
        ) {
            h.frame_app(&mut Driven {
                shell: self,
                record,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use crate::app_state::AppState;
    use palantir::glam::UVec2;
    use palantir::{
        AgentWindow, ColorScheme, Harness, Key, Locator, Preference, Reduction, Scroll, Shortcut,
        ShortcutMods, UiPreferences, WidgetId,
    };

    use crate::catalog;
    use crate::look::appearance::{SEEDS, accent_for};
    use crate::page::Page;
    use crate::shell::appearance_panel::accent_id;
    use crate::shell::rail::{self, LIST, SEARCH};
    use crate::shell::{Shell, appearance_panel};

    fn open_appearance(h: &mut Harness<Action>, shell: &mut Shell) {
        h.click(appearance_panel::row_id());
        h.session(shell).settle().expect("the frames settle");
    }

    /// Ctrl+K starts a search; typing narrows the pages Alt+↑ and Alt+↓ step through, which stop
    /// at either end; Enter opens the first found; Escape empties the search.
    #[test]
    fn the_keyboard_searches_and_steps_through_the_pages() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::ALL[0], h.assets());
        let settle = |h: &mut Harness<Action>, shell: &mut Shell| {
            h.session(shell).settle().expect("the frames settle");
        };
        settle(&mut h, &mut shell);
        let alt = |key| Shortcut::new(ShortcutMods::ALT, key);

        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::ALL[1]);
        h.key(alt(Key::ArrowUp));
        h.key(alt(Key::ArrowUp));
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, Page::ALL[0], "nothing before the first page");

        let found: Vec<Page> = catalog::matching("color").collect();
        assert!(found.len() > 1);
        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        assert_eq!(h.ui().focused(), Some(WidgetId::from_hash(SEARCH)));
        h.type_text("color");
        h.key(Key::Enter);
        settle(&mut h, &mut shell);
        assert_eq!(shell.page, found[0], "Enter opens the first page found");
        assert_eq!(
            h.ui().focused(),
            Some(rail::item_id(found[0])),
            "and focuses its item"
        );
        for &next in &found[1..] {
            h.key(alt(Key::ArrowDown));
            settle(&mut h, &mut shell);
            assert_eq!(shell.page, next, "the next found, past the rest");
        }
        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(Some(&shell.page), found.last(), "nothing past the last");

        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        assert_eq!(
            h.ui().focused(),
            Some(WidgetId::from_hash(SEARCH)),
            "Ctrl+K from the list"
        );
        assert_eq!(shell.rail.query, "", "a new search");
        h.type_text("grad");
        settle(&mut h, &mut shell);
        h.key(Key::Escape);
        settle(&mut h, &mut shell);
        assert_eq!(shell.rail.query, "");
    }

    /// The tour opens on its own picks, each preference row sets only its own, and the arrows
    /// step within one track.
    #[test]
    fn a_pressed_segment_sets_its_rows_preference() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Settings, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        let preferences = |shell: &Shell| shell.app.settings.preferences;
        assert_eq!(
            preferences(&shell),
            AppState::PREFERENCES,
            "the tour's picks"
        );
        open_appearance(&mut h, &mut shell);

        h.click("Dark");
        h.session(&mut shell).settle().expect("the frames settle");
        // "Less" is on the motion row, then the transparency row.
        h.click(Locator::from("Less").nth(1));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                transparency: Preference::Fixed(Reduction::Reduced),
                ..AppState::PREFERENCES
            }
        );

        // The motion row's "Full", then one arrow right, which moves the pick to its "Less".
        h.click(Locator::from("Full").nth(0));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell).motion,
            Preference::Fixed(Reduction::Unreduced)
        );
        h.key(Key::ArrowRight);
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                motion: Preference::Fixed(Reduction::Reduced),
                transparency: Preference::Fixed(Reduction::Reduced),
                ..AppState::PREFERENCES
            }
        );
    }

    /// A click on an accent swatch asks for the frame that builds the theme, with no other input
    /// to wake one: the ring the theme draws takes the seed as the shown scheme solves it.
    #[test]
    fn a_picked_accent_reaches_the_theme() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Settings, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        open_appearance(&mut h, &mut shell);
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
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Settings, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        open_appearance(&mut h, &mut shell);
        let pick_the_other_scheme = |h: &mut Harness<Action>, shell: &mut Shell| {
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
        let mut h = Harness::builder(UVec2::new(1280, 480))
            .mono()
            .actions()
            .build();
        let [.., before_last, last] = Page::ALL;
        let mut shell = Shell::open(before_last, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        let item = rail::item_id(last);
        let list = WidgetId::from_hash(LIST);
        let shown =
            |h: &mut Harness<Action>| h.ui().response_for(item).rect.map(|rect| rect.size.h);
        assert_ne!(
            shown(&mut h),
            Some(28.0),
            "the last item starts out of full view"
        );
        let before = Scroll::offset(h.ui(), list).y;
        h.key(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(shell.page, last);
        assert!(Scroll::offset(h.ui(), list).y > before, "the list scrolled");
        assert_eq!(shown(&mut h), Some(28.0), "the whole item shows");
    }
}
